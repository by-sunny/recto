const PDF_DOC_LOW: [char; 8] = [
    '\u{02D8}', '\u{02C7}', '\u{02C6}', '\u{02D9}', '\u{02DD}', '\u{02DB}', '\u{02DA}', '\u{02DC}',
];

const PDF_DOC_HIGH: [char; 33] = [
    '\u{2022}', '\u{2020}', '\u{2021}', '\u{2026}', '\u{2014}', '\u{2013}', '\u{0192}', '\u{2044}',
    '\u{2039}', '\u{203A}', '\u{2212}', '\u{2030}', '\u{201E}', '\u{201C}', '\u{201D}', '\u{2018}',
    '\u{2019}', '\u{201A}', '\u{2122}', '\u{FB01}', '\u{FB02}', '\u{0141}', '\u{0152}', '\u{0160}',
    '\u{0178}', '\u{017D}', '\u{0131}', '\u{0142}', '\u{0153}', '\u{0161}', '\u{017E}', '\u{FFFD}',
    '\u{20AC}',
];

const LANGUAGE_ESCAPE: char = '\u{001B}';
const LONGEST_CHARACTER: usize = 4;
const ROOM_FOR_MARKS: usize = 256;

pub(crate) fn decode_text_start(bytes: &[u8], most_characters: usize) -> String {
    let needed = most_characters.saturating_mul(LONGEST_CHARACTER) + ROOM_FOR_MARKS;
    let mut text = decode_text_string(&bytes[..bytes.len().min(needed)]);
    if let Some((end, _)) = text.char_indices().nth(most_characters) {
        text.truncate(end);
    }
    text
}

pub fn decode_text_string(bytes: &[u8]) -> String {
    match bytes {
        [0xFE, 0xFF, rest @ ..] => decode_utf16(rest, u16::from_be_bytes),
        [0xFF, 0xFE, rest @ ..] => decode_utf16(rest, u16::from_le_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes.iter().copied().map(decode_pdf_doc_byte).collect(),
    }
}

fn decode_utf16(bytes: &[u8], to_unit: fn([u8; 2]) -> u16) -> String {
    let units = bytes.as_chunks::<2>().0.iter().copied().map(to_unit);
    let decoded = char::decode_utf16(units).map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER));
    without_language_escapes(decoded)
}

fn without_language_escapes(characters: impl Iterator<Item = char>) -> String {
    let mut inside_escape = false;
    characters
        .filter(|&character| {
            if character == LANGUAGE_ESCAPE {
                inside_escape = !inside_escape;
                return false;
            }
            !inside_escape
        })
        .collect()
}

fn decode_pdf_doc_byte(byte: u8) -> char {
    match byte {
        0x18..=0x1F => PDF_DOC_LOW[usize::from(byte - 0x18)],
        0x80..=0xA0 => PDF_DOC_HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_big_and_little_endian_utf16() {
        assert_eq!(decode_text_string(b"\xFE\xFF\x00\xDC\x00b"), "Üb");
        assert_eq!(decode_text_string(b"\xFF\xFE\xDC\x00b\x00"), "Üb");
    }

    #[test]
    fn decodes_utf8_with_marker() {
        assert_eq!(decode_text_string("\u{FEFF}Größe".as_bytes()), "Größe");
    }

    #[test]
    fn decodes_pdf_doc_encoding() {
        assert_eq!(
            decode_text_string(b"\x8Cquote\x8D \xA0 5 \xFC"),
            "„quote“ € 5 ü"
        );
    }

    #[test]
    fn only_the_wanted_start_is_decoded() {
        let long = "Größe ".repeat(100_000);
        let utf8 = [b"\xEF\xBB\xBF", long.as_bytes()].concat();
        assert_eq!(decode_text_start(&utf8, 9), "Größe Grö");
        let mut utf16 = vec![0xFE, 0xFF];
        utf16.extend(long.encode_utf16().flat_map(u16::to_be_bytes));
        assert_eq!(decode_text_start(&utf16, 9), "Größe Grö");
        assert_eq!(decode_text_start(b"short", 9), "short");
        assert_eq!(decode_text_start(b"short", 0), "");
        assert!(decode_text_start(&[b'a'; 1_000_000], 10).capacity() < 10_000);
    }

    #[test]
    fn drops_language_escapes() {
        let bytes = b"\xFE\xFF\x00\x1B\x00d\x00e\x00\x1B\x00J\x00a";
        assert_eq!(decode_text_string(bytes), "Ja");
    }
}
