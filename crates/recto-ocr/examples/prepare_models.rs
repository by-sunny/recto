use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const EXPECTED: &str = include_str!("../models.sha256");
const SOURCE: &str = "https://huggingface.co/PaddlePaddle";
const FINDER_FILE: Source = Source {
    path: "PP-OCRv6_tiny_det_onnx/resolve/2ba1506c0380b8f0b03dd142459aac66d4421f6c/inference.onnx",
    name: "PP-OCRv6_tiny_det_onnx/inference.onnx",
    digest: "193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8",
};
const READER_FILE: Source = Source {
    path: "PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.onnx",
    name: "PP-OCRv6_small_rec_onnx/inference.onnx",
    digest: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
};
const DESCRIPTION_FILE: Source = Source {
    path: "PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.yml",
    name: "PP-OCRv6_small_rec_onnx/inference.yml",
    digest: "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1",
};

const KEPT_CHARACTERS: [(char, char); 14] = [
    (' ', '~'),
    ('\u{00A1}', '\u{024F}'),
    ('\u{0370}', '\u{03FF}'),
    ('\u{1E00}', '\u{1EFF}'),
    ('\u{2010}', '\u{2027}'),
    ('\u{2030}', '\u{2044}'),
    ('\u{2070}', '\u{209F}'),
    ('\u{20A0}', '\u{20BF}'),
    ('\u{2100}', '\u{214F}'),
    ('\u{2150}', '\u{215F}'),
    ('\u{2190}', '\u{21FF}'),
    ('\u{2200}', '\u{22FF}'),
    ('\u{2713}', '\u{2717}'),
    ('\u{27F5}', '\u{27FF}'),
];

const FLOAT: u64 = 1;
const HALF: u64 = 10;
const FEWEST_VALUES_TO_HALVE: usize = 64;

struct Source {
    path: &'static str,
    name: &'static str,
    digest: &'static str,
}

fn main() {
    let mut arguments = std::env::args().skip(1).map(PathBuf::from);
    let target = arguments
        .next()
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("models"));
    let downloads = arguments.next().unwrap_or_else(|| target.join("downloads"));

    let finder = obtain(&FINDER_FILE, &downloads);
    let reader = obtain(&READER_FILE, &downloads);
    let description = obtain(&DESCRIPTION_FILE, &downloads);
    let description = String::from_utf8(description).expect("the description is text");
    let characters = characters_in(&description);
    let kept: Vec<usize> = (0..characters.len())
        .filter(|&index| is_kept(&characters[index]))
        .collect();
    let space = characters.len() + 1;
    let classes: Vec<usize> = [0]
        .into_iter()
        .chain(kept.iter().map(|index| index + 1))
        .chain([space])
        .collect();
    let alphabet: Vec<&str> = kept
        .iter()
        .map(|&index| characters[index].as_str())
        .collect();
    println!("{} of {} characters kept", alphabet.len(), characters.len());

    fs::create_dir_all(&target).expect("the target folder can be created");
    let results = [
        ("finder.onnx", smaller_model(&finder, None)),
        (
            "reader.onnx",
            smaller_model(&reader, Some((space + 1, &classes))),
        ),
        ("alphabet.txt", alphabet.join("\n").into_bytes()),
    ];
    for (name, content) in results {
        let digest = digest_of(&content);
        println!("{digest}  {name}, {} bytes", content.len());
        assert!(
            EXPECTED.contains(&format!("{digest}  {name}")),
            "{name} differs from the file named in models.sha256"
        );
        fs::write(target.join(name), content).expect("the target folder is writable");
    }
}

fn digest_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn obtain(source: &Source, downloads: &Path) -> Vec<u8> {
    let path = downloads.join(source.name);
    if !path.exists() {
        let folder = path.parent().expect("the name has a folder");
        fs::create_dir_all(folder).expect("the download folder can be created");
        let address = format!("{SOURCE}/{}", source.path);
        let status = Command::new("curl")
            .args([
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--output",
            ])
            .arg(&path)
            .arg(&address)
            .status()
            .expect("curl is installed");
        assert!(status.success(), "{address} could not be downloaded");
    }
    let bytes = fs::read(&path).expect("the download is readable");
    let digest = digest_of(&bytes);
    assert_eq!(
        digest,
        source.digest,
        "{} is not the expected file, delete it and try again",
        path.display()
    );
    bytes
}

fn characters_in(description: &str) -> Vec<String> {
    description
        .lines()
        .skip_while(|line| line.trim() != "character_dict:")
        .skip(1)
        .map_while(|line| line.strip_prefix("  - "))
        .map(unquoted)
        .collect()
}

fn unquoted(text: &str) -> String {
    let inside = |quote: char| {
        text.strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
    };
    if let Some(inside) = inside('\'') {
        return inside.replace("''", "'");
    }
    assert!(
        inside('"').is_none(),
        "{text} uses a kind of quotes nobody expected"
    );
    text.to_owned()
}

fn is_kept(character: &str) -> bool {
    let mut letters = character.chars();
    match (letters.next(), letters.next()) {
        (Some(letter), None) => KEPT_CHARACTERS
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&letter)),
        _ => false,
    }
}

enum Value<'v> {
    Number(u64),
    Fixed(&'v [u8]),
    Bytes(&'v [u8]),
}

struct Field<'v> {
    number: u64,
    value: Value<'v>,
}

fn take_number(bytes: &mut &[u8]) -> u64 {
    let mut number = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first().expect("the model is complete");
        *bytes = rest;
        number |= u64::from(byte & 0x7F) << shift;
        if byte < 0x80 {
            break;
        }
    }
    number
}

fn take<'v>(bytes: &mut &'v [u8], length: usize) -> &'v [u8] {
    let (taken, rest) = bytes
        .split_at_checked(length)
        .expect("the model is complete");
    *bytes = rest;
    taken
}

fn fields_of(mut bytes: &[u8]) -> Vec<Field<'_>> {
    let mut fields = Vec::new();
    while !bytes.is_empty() {
        let key = take_number(&mut bytes);
        let value = match key & 7 {
            0 => Value::Number(take_number(&mut bytes)),
            1 => Value::Fixed(take(&mut bytes, 8)),
            2 => {
                let length = take_number(&mut bytes) as usize;
                Value::Bytes(take(&mut bytes, length))
            }
            5 => Value::Fixed(take(&mut bytes, 4)),
            kind => panic!("the model has a field of the unknown kind {kind}"),
        };
        fields.push(Field {
            number: key >> 3,
            value,
        });
    }
    fields
}

fn put_number(output: &mut Vec<u8>, mut number: u64) {
    while number >= 0x80 {
        output.push(number as u8 | 0x80);
        number >>= 7;
    }
    output.push(number as u8);
}

fn put_field(output: &mut Vec<u8>, field: &Field<'_>) {
    let kind = match field.value {
        Value::Number(_) => 0,
        Value::Fixed(bytes) if bytes.len() == 8 => 1,
        Value::Bytes(_) => 2,
        Value::Fixed(_) => 5,
    };
    put_number(output, field.number << 3 | kind);
    match field.value {
        Value::Number(number) => put_number(output, number),
        Value::Fixed(bytes) => output.extend(bytes),
        Value::Bytes(bytes) => {
            put_number(output, bytes.len() as u64);
            output.extend(bytes);
        }
    }
}

fn rewritten(bytes: &[u8], change: impl Fn(u64, &[u8]) -> Option<Vec<u8>>) -> Vec<u8> {
    let mut output = Vec::with_capacity(bytes.len());
    for field in fields_of(bytes) {
        let changed = match field.value {
            Value::Bytes(content) => change(field.number, content),
            _ => None,
        };
        match changed {
            Some(content) => put_field(
                &mut output,
                &Field {
                    number: field.number,
                    value: Value::Bytes(&content),
                },
            ),
            None => put_field(&mut output, &field),
        }
    }
    output
}

type Selection<'s> = Option<(usize, &'s [usize])>;

fn smaller_model(model: &[u8], selection: Selection<'_>) -> Vec<u8> {
    const GRAPH: u64 = 7;
    const NODE: u64 = 1;
    const INITIALIZER: u64 = 5;
    const OUTPUT: u64 = 12;
    const ATTRIBUTE: u64 = 5;
    const TENSOR: u64 = 5;
    rewritten(model, |number, graph| {
        (number == GRAPH).then(|| {
            rewritten(graph, |number, content| match number {
                INITIALIZER => Some(smaller_tensor(content, selection)),
                NODE => Some(rewritten(content, |number, attribute| {
                    (number == ATTRIBUTE).then(|| {
                        rewritten(attribute, |number, tensor| {
                            (number == TENSOR).then(|| smaller_tensor(tensor, None))
                        })
                    })
                })),
                OUTPUT => Some(only_name(content)),
                _ => None,
            })
        })
    })
}

fn only_name(description: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    for field in fields_of(description) {
        if field.number == 1 {
            put_field(&mut output, &field);
        }
    }
    output
}

fn smaller_tensor(tensor: &[u8], selection: Selection<'_>) -> Vec<u8> {
    const DIMENSIONS: u64 = 1;
    const TYPE: u64 = 2;
    const RAW: u64 = 9;
    let fields = fields_of(tensor);
    let mut dimensions: Vec<usize> = Vec::new();
    let mut kind = 0;
    let mut raw: Option<&[u8]> = None;
    for field in &fields {
        match (field.number, &field.value) {
            (DIMENSIONS, Value::Number(length)) => dimensions.push(*length as usize),
            (DIMENSIONS, Value::Bytes(packed)) => {
                let mut packed = *packed;
                while !packed.is_empty() {
                    dimensions.push(take_number(&mut packed) as usize);
                }
            }
            (TYPE, Value::Number(number)) => kind = *number,
            (RAW, Value::Bytes(bytes)) => raw = Some(bytes),
            _ => {}
        }
    }
    let (Some(raw), FLOAT) = (raw, kind) else {
        return tensor.to_vec();
    };
    let mut values: Vec<f32> = raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect();
    if let Some((classes, kept)) = selection
        && dimensions.last() == Some(&classes)
    {
        values = values
            .chunks_exact(classes)
            .flat_map(|row| kept.iter().map(|&class| row[class]))
            .collect();
        if let Some(last) = dimensions.last_mut() {
            *last = kept.len();
        }
    }
    let is_halved = values.len() >= FEWEST_VALUES_TO_HALVE;
    let raw: Vec<u8> = if is_halved {
        values
            .iter()
            .flat_map(|&value| half(value).to_le_bytes())
            .collect()
    } else {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    };
    let mut output = Vec::with_capacity(raw.len() + 64);
    for length in dimensions {
        put_field(
            &mut output,
            &Field {
                number: DIMENSIONS,
                value: Value::Number(length as u64),
            },
        );
    }
    for field in fields {
        let changed = match field.number {
            DIMENSIONS => continue,
            TYPE => Value::Number(if is_halved { HALF } else { FLOAT }),
            RAW => Value::Bytes(&raw),
            _ => field.value,
        };
        put_field(
            &mut output,
            &Field {
                number: field.number,
                value: changed,
            },
        );
    }
    output
}

fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let exponent = (bits >> 23 & 0xFF) as i32 - 127 + 15;
    let fraction = bits & 0x007F_FFFF;
    assert!(exponent < 31, "{value} does not fit into half the space");
    if exponent < -10 {
        return sign;
    }
    let (kept, shift) = if exponent > 0 {
        ((exponent as u32) << 23 | fraction, 13)
    } else {
        (fraction | 0x0080_0000, 14 - exponent as u32)
    };
    let rounded = kept >> shift;
    let rest = kept & ((1 << shift) - 1);
    let middle = 1 << (shift - 1);
    let goes_up = rest > middle || rest == middle && rounded & 1 == 1;
    sign | (rounded + u32::from(goes_up)) as u16
}
