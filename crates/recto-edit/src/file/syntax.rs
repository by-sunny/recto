use crate::file::encryption::Encryption;
use crate::file::object::{Body, Dictionary, Value};
use recto_document::hayro_syntax::object::ObjectIdentifier;
use std::borrow::Cow;

const LARGEST_REAL: f64 = 1e9;
const SMALLEST_REAL: f64 = 1e-9;

pub(crate) struct Protection<'a> {
    pub encryption: &'a Encryption,
    pub owner: ObjectIdentifier,
}

pub(crate) fn write_body(output: &mut Vec<u8>, body: &Body, protection: Option<&Protection<'_>>) {
    match body {
        Body::Value(value) => write_value(output, value, protection),
        Body::Stream(stream) => {
            let data = match protection {
                Some(protection) => Cow::Owned(
                    protection
                        .encryption
                        .encrypt_stream(protection.owner, &stream.data),
                ),
                None => Cow::Borrowed(stream.data.as_slice()),
            };
            let mut dictionary = stream.dictionary.clone();
            dictionary.set("Length", Value::Integer(data.len() as i64));
            write_dictionary(output, &dictionary, protection);
            output.extend_from_slice(b"\nstream\n");
            output.extend_from_slice(&data);
            output.extend_from_slice(b"\nendstream");
        }
    }
}

pub(crate) fn write_value(
    output: &mut Vec<u8>,
    value: &Value,
    protection: Option<&Protection<'_>>,
) {
    match value {
        Value::Null => output.extend_from_slice(b"null"),
        Value::Boolean(true) => output.extend_from_slice(b"true"),
        Value::Boolean(false) => output.extend_from_slice(b"false"),
        Value::Integer(number) => output.extend_from_slice(number.to_string().as_bytes()),
        Value::Real(number) => output.extend_from_slice(format_exact(*number).as_bytes()),
        Value::String(bytes) => match protection {
            Some(protection) => write_string(
                output,
                &protection
                    .encryption
                    .encrypt_string(protection.owner, bytes),
            ),
            None => write_string(output, bytes),
        },
        Value::Name(name) => write_name(output, name),
        Value::Array(items) => {
            output.push(b'[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    output.push(b' ');
                }
                write_value(output, item, protection);
            }
            output.push(b']');
        }
        Value::Dictionary(dictionary) => write_dictionary(output, dictionary, protection),
        Value::Reference(id) => {
            output.extend_from_slice(format!("{} {} R", id.obj_number, id.gen_number).as_bytes())
        }
    }
}

pub(crate) fn write_dictionary(
    output: &mut Vec<u8>,
    dictionary: &Dictionary,
    protection: Option<&Protection<'_>>,
) {
    output.extend_from_slice(b"<<");
    for (key, value) in dictionary.entries() {
        output.push(b' ');
        write_name(output, key);
        output.push(b' ');
        write_value(output, value, protection);
    }
    output.extend_from_slice(b" >>");
}

pub(crate) fn write_name(output: &mut Vec<u8>, name: &[u8]) {
    output.push(b'/');
    for &byte in name {
        let regular = byte.is_ascii_graphic()
            && !matches!(
                byte,
                b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%' | b'#'
            );
        if regular {
            output.push(byte);
        } else {
            output.extend_from_slice(format!("#{byte:02X}").as_bytes());
        }
    }
}

pub(crate) fn write_string(output: &mut Vec<u8>, bytes: &[u8]) {
    if bytes.iter().all(|byte| matches!(byte, b' '..=b'~')) {
        output.push(b'(');
        for &byte in bytes {
            if matches!(byte, b'(' | b')' | b'\\') {
                output.push(b'\\');
            }
            output.push(byte);
        }
        output.push(b')');
    } else {
        output.push(b'<');
        for byte in bytes {
            output.extend_from_slice(format!("{byte:02X}").as_bytes());
        }
        output.push(b'>');
    }
}

fn format_exact(number: f64) -> String {
    if number.is_finite() && number.abs() >= SMALLEST_REAL {
        number.to_string()
    } else {
        format_real(number)
    }
}

pub(crate) fn format_real(number: f64) -> String {
    if !number.is_finite() {
        return "0".to_owned();
    }
    let bounded = number.clamp(-LARGEST_REAL, LARGEST_REAL);
    let text = format!("{bounded:.5}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_document::hayro_syntax::object::{Dict, FromBytes};

    fn written(value: &Value) -> String {
        let mut output = Vec::new();
        write_value(&mut output, value, None);
        String::from_utf8(output).unwrap()
    }

    #[test]
    fn numbers_have_no_exponent_and_no_trailing_zeros() {
        assert_eq!(format_real(0.000_000_1), "0");
        assert_eq!(format_real(-0.000_000_1), "0");
        assert_eq!(format_real(12.0), "12");
        assert_eq!(format_real(100.0), "100");
        assert_eq!(format_real(-3.25), "-3.25");
        assert_eq!(format_real(f64::NAN), "0");
        assert_eq!(format_real(1e300), "1000000000");
    }

    #[test]
    fn copied_numbers_keep_their_precision() {
        assert_eq!(written(&Value::Real(0.000_123_456_7)), "0.0001234567");
        assert_eq!(written(&Value::Real(-841.889_763_779)), "-841.889763779");
        assert_eq!(written(&Value::Real(1e21)), "1000000000000000000000");
        assert_eq!(written(&Value::Real(0.0)), "0");
        assert_eq!(written(&Value::Real(f64::INFINITY)), "0");
    }

    #[test]
    fn strings_and_names_cannot_leave_their_syntax() {
        let dictionary = Dictionary::new()
            .with("A", Value::String(b") >> endobj (\\".to_vec()))
            .with("B", Value::Name(b"x /Y (z) #41\0\xFF".to_vec()))
            .with("C", Value::String(b"line\r\nbreak \xFE".to_vec()));
        let text = written(&Value::Dictionary(dictionary.clone()));
        let parsed = Dict::from_bytes(text.as_bytes()).unwrap();
        assert_eq!(parsed.data().len(), text.len());
        assert_eq!(Dictionary::copy_of(&parsed).unwrap(), dictionary);
    }
}
