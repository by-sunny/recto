use hayro_syntax::object::{Array, Dict, Name, Object, Stream};
use std::borrow::Cow;
use zlib_rs::{Inflate, InflateFlush, Status};

const WINDOW: usize = 32 * 1024;
const WINDOW_BITS: u8 = 15;
const LARGEST_LZW_TABLE: usize = 4096;
const FIRST_LZW_CODE: usize = 258;
const CLEAR_LZW_TABLE: usize = 256;
const END_OF_LZW_DATA: usize = 257;

pub fn unpack_within<'a>(stream: &Stream<'a>, limit: usize) -> Option<Cow<'a, [u8]>> {
    if !stays_within(stream.raw_data(), &layers_of(stream), limit) {
        return None;
    }
    let unpacked = stream.decoded_data().ok()?;
    (unpacked.len() <= limit).then_some(unpacked)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Packing {
    Flate,
    Lzw { widens_late: bool },
    RunLength,
    Ascii85,
    AsciiHex,
    None,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Layer {
    packing: Packing,
    is_predicted: bool,
}

fn layers_of(stream: &Stream<'_>) -> Vec<Layer> {
    let dictionary = stream.dict();
    let name = dictionary
        .get::<Name<'_>>("F")
        .or_else(|| dictionary.get::<Name<'_>>("Filter"));
    let names = dictionary
        .get::<Array<'_>>("F")
        .or_else(|| dictionary.get::<Array<'_>>("Filter"));
    let filters = stream.filters();
    let (count, parameters) = match (name, names) {
        (Some(_), None) => {
            let own = dictionary
                .get::<Dict<'_>>("DP")
                .or_else(|| dictionary.get::<Dict<'_>>("DecodeParms"));
            (1, vec![own])
        }
        (None, Some(names)) => {
            let all = dictionary
                .get::<Array<'_>>("DP")
                .or_else(|| dictionary.get::<Array<'_>>("DecodeParms"));
            let all = all.map(|all| all.iter::<Object<'_>>().map(Object::into_dict).collect());
            (names.iter::<Name<'_>>().count(), all.unwrap_or_default())
        }
        _ => (0, Vec::new()),
    };
    let are_aligned = count == filters.len();
    let is_predicted = |parameters: &Dict<'_>| {
        parameters
            .get::<Object<'_>>("Predictor")
            .is_some_and(|_| parameters.get::<u32>("Predictor") != Some(1))
    };
    let widens_late = |parameters: &Dict<'_>| {
        parameters
            .get::<u8>("EarlyChange")
            .is_some_and(|early| early == 0)
    };
    filters
        .iter()
        .enumerate()
        .map(|(index, filter)| {
            let own = parameters.get(index).and_then(Option::as_ref);
            let packing = Packing::named(&format!("{filter:?}"), own.is_some_and(widens_late));
            Layer {
                packing: if are_aligned {
                    packing
                } else {
                    Packing::Unknown
                },
                is_predicted: own.is_some_and(is_predicted),
            }
        })
        .collect()
}

impl Packing {
    fn named(name: &str, widens_late: bool) -> Self {
        match name {
            "FlateDecode" => Self::Flate,
            "LzwDecode" => Self::Lzw { widens_late },
            "RunLengthDecode" => Self::RunLength,
            "Ascii85Decode" => Self::Ascii85,
            "AsciiHexDecode" => Self::AsciiHex,
            "Crypt" => Self::None,
            _ => Self::Unknown,
        }
    }

    fn largest_growth(self) -> usize {
        match self {
            Self::Flate => 1040,
            Self::Lzw { .. } => LARGEST_LZW_TABLE,
            Self::RunLength => 64,
            Self::Ascii85 => 4,
            Self::AsciiHex | Self::None => 1,
            Self::Unknown => usize::MAX,
        }
    }

    fn unpack(self, data: &[u8], limit: usize) -> Option<Vec<u8>> {
        match self {
            Self::Flate => inflate(data, limit),
            Self::Lzw { widens_late } => unpack_lzw(data, widens_late, limit),
            Self::RunLength => unpack_runs(data, limit),
            Self::Ascii85 => unpack_ascii_85(data, limit),
            Self::AsciiHex => Some(unpack_ascii_hex(data)),
            Self::None => Some(data.to_vec()),
            Self::Unknown => None,
        }
    }
}

fn stays_within(raw: Cow<'_, [u8]>, layers: &[Layer], limit: usize) -> bool {
    let mut data = raw;
    for (index, layer) in layers.iter().enumerate() {
        let largest = layers[index..].iter().fold(data.len(), |size, layer| {
            size.saturating_mul(layer.packing.largest_growth())
        });
        if largest <= limit {
            return true;
        }
        let is_last = index + 1 == layers.len();
        if layer.is_predicted && !is_last {
            return false;
        }
        match layer.packing.unpack(&data, limit) {
            Some(unpacked) => data = Cow::Owned(unpacked),
            None => return false,
        }
    }
    data.len() <= limit
}

fn inflate(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let body = match data {
        [method, flags, body @ ..]
            if method & 0x0F == 8
                && (u16::from(*method) << 8 | u16::from(*flags)).is_multiple_of(31)
                && flags & 0x20 == 0 =>
        {
            body
        }
        _ => data,
    };
    match inflate_after(None, body, limit)? {
        (unpacked, true) => Some(unpacked),
        (_, false) => inflate_after(Some(&[0; WINDOW]), body, limit).map(|(unpacked, _)| unpacked),
    }
}

fn inflate_after(blank: Option<&[u8]>, mut data: &[u8], limit: usize) -> Option<(Vec<u8>, bool)> {
    let mut inflate = Inflate::new(false, WINDOW_BITS);
    if let Some(blank) = blank {
        inflate.set_dictionary(blank).ok();
    }
    let mut unpacked = Vec::new();
    let mut end = 0;
    loop {
        let room = (unpacked.len() * 2).max(data.len().clamp(512, WINDOW));
        unpacked.resize(room.min(limit + 1), 0);
        let (total_in, total_out) = (inflate.total_in(), inflate.total_out());
        let result = inflate.decompress(data, &mut unpacked[end..], InflateFlush::Finish);
        let consumed = (inflate.total_in() - total_in) as usize;
        let produced = (inflate.total_out() - total_out) as usize;
        end += produced;
        data = data.get(consumed..).unwrap_or_default();
        if end > limit {
            return None;
        }
        match result {
            Ok(Status::Ok | Status::BufError) if consumed != 0 || produced != 0 => {}
            _ => {
                unpacked.truncate(end);
                return Some((unpacked, result.is_ok()));
            }
        }
    }
}

fn unpack_lzw(data: &[u8], widens_late: bool, limit: usize) -> Option<Vec<u8>> {
    let mut unpacked: Vec<u8> = Vec::new();
    let mut entries: Vec<(usize, usize)> = Vec::new();
    let mut former: Option<(usize, usize)> = None;
    let (mut bits, mut bit_count) = (0_u32, 0);
    let mut width = 9;
    for byte in data {
        bits = bits << 8 | u32::from(*byte);
        bit_count += 8;
        if bit_count < width {
            continue;
        }
        bit_count -= width;
        let code = (bits >> bit_count) as usize & ((1 << width) - 1);
        match code {
            CLEAR_LZW_TABLE => {
                entries.clear();
                former = None;
                width = 9;
                continue;
            }
            END_OF_LZW_DATA => break,
            _ => {}
        }
        let start = unpacked.len();
        if let Ok(byte) = u8::try_from(code) {
            unpacked.push(byte);
        } else if let Some((from, length)) = entries.get(code - FIRST_LZW_CODE).copied() {
            unpacked.extend_from_within(from..from + length);
        } else if let Some((from, length)) = former {
            unpacked.extend_from_within(from..from + length);
            unpacked.push(unpacked[from]);
        } else {
            break;
        }
        if unpacked.len() > limit {
            return None;
        }
        if let Some((from, length)) = former
            && entries.len() + FIRST_LZW_CODE < LARGEST_LZW_TABLE
        {
            entries.push((from, length + 1));
        }
        former = Some((start, unpacked.len() - start));
        width = match entries.len() + FIRST_LZW_CODE + usize::from(!widens_late) {
            2048.. => 12,
            1024.. => 11,
            512.. => 10,
            _ => 9,
        };
    }
    Some(unpacked)
}

fn unpack_runs(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut unpacked = Vec::new();
    let mut rest = data;
    while let [length, following @ ..] = rest {
        match length {
            128 => break,
            0..=127 => {
                let count = (usize::from(*length) + 1).min(following.len());
                unpacked.extend_from_slice(&following[..count]);
                rest = &following[count..];
            }
            _ => {
                let Some((value, after)) = following.split_first() else {
                    break;
                };
                unpacked.resize(unpacked.len() + 257 - usize::from(*length), *value);
                rest = after;
            }
        }
        if unpacked.len() > limit {
            return None;
        }
    }
    Some(unpacked)
}

fn unpack_ascii_85(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut unpacked = Vec::new();
    let mut group = Vec::with_capacity(5);
    let flush = |group: &mut Vec<u8>, unpacked: &mut Vec<u8>| {
        let kept = group.len().saturating_sub(1);
        group.resize(5, b'u');
        let value = group.iter().fold(0_u32, |value, digit| {
            value.wrapping_mul(85).wrapping_add(u32::from(digit - b'!'))
        });
        unpacked.extend_from_slice(&value.to_be_bytes()[..kept]);
        group.clear();
    };
    for byte in data {
        match byte {
            b'!'..=b'u' => {
                group.push(*byte);
                if group.len() == 5 {
                    flush(&mut group, &mut unpacked);
                }
            }
            b'z' => {
                flush(&mut group, &mut unpacked);
                unpacked.extend_from_slice(&[0; 4]);
            }
            b'~' => break,
            _ => {}
        }
        if unpacked.len() > limit {
            return None;
        }
    }
    flush(&mut group, &mut unpacked);
    Some(unpacked)
}

fn unpack_ascii_hex(data: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = data
        .iter()
        .take_while(|byte| **byte != b'>')
        .filter_map(|byte| char::from(*byte).to_digit(16))
        .map(|digit| digit as u8)
        .collect();
    digits
        .chunks(2)
        .map(|pair| pair[0] << 4 | pair.get(1).copied().unwrap_or(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use hayro_syntax::object::ObjectIdentifier;
    use miniz_oxide::deflate::{compress_to_vec, compress_to_vec_zlib};

    const MEGABYTE: usize = 1024 * 1024;

    fn holding(filters: &str, data: &[u8]) -> Document {
        let mut file = b"%PDF-1.7\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
            2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n\
            3 0 obj << /Type /Page /Parent 2 0 R >> endobj\n"
            .to_vec();
        file.extend(
            format!(
                "4 0 obj << /Filter [{filters}] /Length {} >>\nstream\n",
                data.len()
            )
            .bytes(),
        );
        file.extend_from_slice(data);
        file.extend_from_slice(b"\nendstream endobj\ntrailer << /Root 1 0 R >>\n");
        Document::from_bytes(file, None).expect("the sample opens")
    }

    fn unpacked(filters: &str, data: &[u8], limit: usize) -> Option<Vec<u8>> {
        let document = holding(filters, data);
        let stream = document
            .pdf()
            .xref()
            .get::<Stream<'_>>(ObjectIdentifier::new(4, 0))
            .expect("the stream is there");
        let unpacked = unpack_within(&stream, limit).map(Cow::into_owned);
        let is_allowed = stays_within(stream.raw_data(), &layers_of(&stream), limit);
        assert_eq!(is_allowed, unpacked.is_some(), "counted before unpacking");
        unpacked
    }

    fn pack_lzw(data: &[u8]) -> Vec<u8> {
        pack_lzw_widening(data, false)
    }

    fn pack_lzw_widening(data: &[u8], widens_late: bool) -> Vec<u8> {
        let mut table: std::collections::HashMap<Vec<u8>, usize> = (0..=255_u8)
            .map(|byte| (vec![byte], usize::from(byte)))
            .collect();
        let (mut packed, mut bits, mut bit_count) = (Vec::new(), 0_u64, 0);
        let (mut next, mut width) = (FIRST_LZW_CODE, 9);
        let mut put = |code: usize, width: usize| {
            bits = bits << width | code as u64;
            bit_count += width;
            while bit_count >= 8 {
                bit_count -= 8;
                packed.push((bits >> bit_count) as u8);
            }
            bits &= (1 << bit_count) - 1;
        };
        put(CLEAR_LZW_TABLE, width);
        let mut current = Vec::new();
        for byte in data {
            let mut longer = current.clone();
            longer.push(*byte);
            if table.contains_key(&longer) {
                current = longer;
                continue;
            }
            put(table[&current], width);
            if next < LARGEST_LZW_TABLE {
                table.insert(longer, next);
                next += 1;
            }
            width = match next - usize::from(widens_late) {
                2048.. => 12,
                1024.. => 11,
                512.. => 10,
                _ => 9,
            };
            current = vec![*byte];
        }
        put(table[&current], width);
        put(END_OF_LZW_DATA, width);
        put(0, 7);
        packed
    }

    #[test]
    fn ordinary_streams_are_unpacked_whole() {
        let data: Vec<u8> = (0..200_000_u32)
            .map(|at| (at.wrapping_mul(at) % 251) as u8)
            .collect();
        let limit = data.len();
        let zlib = compress_to_vec_zlib(&data, 6);
        assert_eq!(unpacked("/FlateDecode", &zlib, limit), Some(data.clone()));
        let bare = compress_to_vec(&data, 6);
        assert_eq!(unpacked("/FlateDecode", &bare, limit), Some(data.clone()));
        assert_eq!(
            unpacked("/LZWDecode", &pack_lzw(&data), limit),
            Some(data.clone())
        );
        let hex: String = zlib.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(
            unpacked("/ASCIIHexDecode /FlateDecode", hex.as_bytes(), limit),
            Some(data.clone())
        );
        let twice = compress_to_vec_zlib(&zlib, 6);
        assert_eq!(
            unpacked("/FlateDecode /FlateDecode", &twice, limit),
            Some(data)
        );
        assert_eq!(unpacked("", b"plain", 5), Some(b"plain".to_vec()));
        assert_eq!(unpacked("", b"plain", 4), None);
        assert_eq!(
            unpacked("/ASCII85Decode", b"87cURD]j7BEbo80~>", 100),
            Some(b"Hello world!".to_vec())
        );
        assert_eq!(unpacked("/ASCII85Decode", b"87cURD]j7BEbo80~>", 11), None);
    }

    fn matches_before_the_start(count: usize) -> Vec<u8> {
        let head = [1, 1, 0];
        let longest_match_one_back = [1, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0];
        let end = [0; 7];
        let bits = [head.as_slice(), &longest_match_one_back.repeat(count), &end].concat();
        bits.chunks(8)
            .map(|bits| bits.iter().rev().fold(0, |byte, bit| byte << 1 | bit))
            .collect()
    }

    #[test]
    fn data_that_refers_to_before_its_start_is_counted_too() {
        const LONGEST_MATCH: usize = 258;
        let packed = matches_before_the_start(40_000);
        let size = 40_000 * LONGEST_MATCH;
        assert_eq!(unpacked("/FlateDecode", &packed, size - 1), None);
        let whole = unpacked("/FlateDecode", &packed, size).map(|data| data.len());
        assert_eq!(whole, Some(size));
    }

    #[test]
    fn late_lzw_codes_are_counted_wherever_their_parameters_stand() {
        let data: Vec<u8> = (0..60_000_u32).map(|at| (at * at % 7) as u8).collect();
        let late = pack_lzw_widening(&data, true);
        let hex: String = late.iter().map(|byte| format!("{byte:02x}")).collect();
        let parameters = "<< /EarlyChange 0 >>";
        for (filters, packed) in [
            (format!("/LZWDecode] /DecodeParms [{parameters}"), &late),
            (
                format!("/ASCIIHexDecode /LZWDecode] /DecodeParms [null {parameters}"),
                &hex.into_bytes(),
            ),
        ] {
            assert_eq!(unpacked(&filters, packed, data.len()), Some(data.clone()));
            assert_eq!(unpacked(&filters, packed, data.len() - 1), None);
        }
    }

    #[test]
    fn a_prediction_before_another_layer_is_not_trusted() {
        let bomb = compress_to_vec_zlib(&vec![b' '; 20 * MEGABYTE], 9);
        let predicted = [&[7], bomb.as_slice()].concat();
        let packed = compress_to_vec_zlib(&predicted, 9);
        let filters = "/FlateDecode /FlateDecode] /DecodeParms \
            [<< /Predictor 12 /Columns 100000000 >> null";
        assert_eq!(unpacked(filters, &packed, 2 * MEGABYTE), None);
    }

    #[test]
    fn blanks_inside_a_group_of_ascii_85_end_the_group() {
        let filters = "/ASCII85Decode";
        let of_library = unpacked(filters, b"87cz87cUR~>", 100);
        assert_eq!(of_library, Some(b"He\0\0\0\0Hell".to_vec()));
        assert_eq!(unpack_ascii_85(b"87cz87cUR~>", 100), of_library);
    }

    #[test]
    fn whatever_grows_too_much_is_refused() {
        let blank = vec![b' '; 20 * MEGABYTE];
        let flate = compress_to_vec_zlib(&blank, 9);
        let runs = [[129, b' '].repeat(20 * MEGABYTE / 128), vec![128]].concat();
        let lzw = pack_lzw(&blank[..3 * MEGABYTE]);
        let twice = compress_to_vec_zlib(&flate, 9);
        for (filters, data, size) in [
            ("/FlateDecode", &flate, 20 * MEGABYTE),
            ("/RunLengthDecode", &runs, 20 * MEGABYTE),
            ("/LZWDecode", &lzw, 3 * MEGABYTE),
            ("/FlateDecode /FlateDecode", &twice, 20 * MEGABYTE),
        ] {
            assert_eq!(unpacked(filters, data, size - 1), None, "{filters}");
            let whole = unpacked(filters, data, size).map(|data| data.len());
            assert_eq!(whole, Some(size), "{filters}");
        }
    }

    #[test]
    fn every_filter_of_the_library_is_known() {
        for (name, packing) in [
            ("FlateDecode", Packing::Flate),
            ("LZWDecode", Packing::Lzw { widens_late: false }),
            ("RunLengthDecode", Packing::RunLength),
            ("ASCII85Decode", Packing::Ascii85),
            ("ASCIIHexDecode", Packing::AsciiHex),
        ] {
            let document = holding(&format!("/{name}"), b"x");
            let stream = document
                .pdf()
                .xref()
                .get::<Stream<'_>>(ObjectIdentifier::new(4, 0))
                .expect("the stream is there");
            assert_eq!(layers_of(&stream)[0].packing, packing);
        }
        assert_eq!(Packing::named("Surprise", false), Packing::Unknown);
    }
}
