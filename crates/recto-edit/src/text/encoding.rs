use recto_document::decode_text_string;
use recto_document::hayro_syntax::object::{Array, Dict, Name, Object};
use skrifa::raw::ps::PredefinedEncoding;
use skrifa::raw::ps::agl::name_to_char;

const WINDOWS_HIGH: [char; 32] = [
    '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0', '‘',
    '’', '“', '”', '•', '–', '\u{2014}', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
];

const MACINTOSH_HIGH: [char; 128] = [
    'Ä', 'Å', 'Ç', 'É', 'Ñ', 'Ö', 'Ü', 'á', 'à', 'â', 'ä', 'ã', 'å', 'ç', 'é', 'è', 'ê', 'ë', 'í',
    'ì', 'î', 'ï', 'ñ', 'ó', 'ò', 'ô', 'ö', 'õ', 'ú', 'ù', 'û', 'ü', '†', '°', '¢', '£', '§', '•',
    '¶', 'ß', '®', '©', '™', '´', '¨', '\0', 'Æ', 'Ø', '\0', '±', '\0', '\0', '¥', 'µ', '\0', '\0',
    '\0', '\0', '\0', 'ª', 'º', '\0', 'æ', 'ø', '¿', '¡', '¬', '\0', 'ƒ', '\0', '\0', '«', '»',
    '…', '\u{A0}', 'À', 'Ã', 'Õ', 'Œ', 'œ', '–', '\u{2014}', '“', '”', '‘', '’', '÷', '\0', 'ÿ',
    'Ÿ', '⁄', '€', '‹', '›', 'ﬁ', 'ﬂ', '‡', '·', '‚', '„', '‰', 'Â', 'Ê', 'Á', 'Ë', 'È', 'Í', 'Î',
    'Ï', 'Ì', 'Ó', 'Ô', '\0', 'Ò', 'Ú', 'Û', 'Ù', 'ı', 'ˆ', '˜', '¯', '˘', '˙', '˚', '¸', '˝', '˛',
    'ˇ',
];

pub(super) type CharacterTable = [Option<char>; 256];

pub(super) fn windows_character(code: u8) -> Option<char> {
    match code {
        0x20..=0x7E | 0xA0..=0xFF => Some(char::from(code)),
        0x80..=0x9F => Some(WINDOWS_HIGH[usize::from(code - 0x80)]).filter(|value| *value != '\0'),
        _ => None,
    }
}

fn macintosh_character(code: u8) -> Option<char> {
    match code {
        0x20..=0x7E => Some(char::from(code)),
        0x80..=0xFF => {
            Some(MACINTOSH_HIGH[usize::from(code - 0x80)]).filter(|value| *value != '\0')
        }
        _ => None,
    }
}

fn standard_character(code: u8) -> Option<char> {
    name_to_char(PredefinedEncoding::Standard.name(code))
}

fn document_character(code: u8) -> Option<char> {
    let decoded = decode_text_string(&[code]).chars().next()?;
    (code >= 0x18 && decoded != char::REPLACEMENT_CHARACTER).then_some(decoded)
}

pub(super) fn character_table(font: &Dict<'_>, has_own_encoding: bool) -> Option<CharacterTable> {
    let default: fn(u8) -> Option<char> =
        if font.get::<Name<'_>>("Subtype").as_deref() == Some(b"TrueType") {
            windows_character
        } else {
            standard_character
        };
    let named = |name: &[u8]| -> Option<fn(u8) -> Option<char>> {
        match name {
            b"WinAnsiEncoding" => Some(windows_character),
            b"MacRomanEncoding" => Some(macintosh_character),
            b"StandardEncoding" => Some(standard_character),
            b"PDFDocEncoding" => Some(document_character),
            _ => None,
        }
    };
    let build =
        |characters: fn(u8) -> Option<char>| std::array::from_fn(|code| characters(code as u8));
    match font.get::<Object<'_>>("Encoding") {
        Some(Object::Name(name)) => Some(build(named(&name)?)),
        Some(Object::Dict(encoding)) => {
            let base = encoding.get::<Name<'_>>("BaseEncoding");
            let mut table = match base.and_then(|name| named(&name)) {
                Some(characters) => build(characters),
                None if has_own_encoding => [None; 256],
                None => build(default),
            };
            if let Some(differences) = encoding.get::<Array<'_>>("Differences") {
                apply_differences(&mut table, &differences);
            }
            Some(table)
        }
        _ if has_own_encoding => None,
        _ => Some(build(default)),
    }
}

fn apply_differences(table: &mut CharacterTable, differences: &Array<'_>) {
    let mut code = 0_usize;
    for entry in differences.iter::<Object<'_>>() {
        match entry {
            Object::Number(number) => code = usize::try_from(number.as_i64()).unwrap_or(256),
            Object::Name(name) => {
                if let Some(slot) = table.get_mut(code) {
                    *slot = std::str::from_utf8(&name).ok().and_then(name_to_char);
                }
                code = code.saturating_add(1);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_document::hayro_syntax::object::FromBytes;

    fn table(font: &[u8]) -> CharacterTable {
        character_table(&Dict::from_bytes(font).unwrap(), false).unwrap()
    }

    #[test]
    fn reads_named_encodings() {
        let windows = table(b"<< /Encoding /WinAnsiEncoding >>");
        assert_eq!(windows[0x80], Some('€'));
        assert_eq!(windows[0xFC], Some('ü'));
        assert_eq!(windows[0x81], None);
        let macintosh = table(b"<< /Encoding /MacRomanEncoding >>");
        assert_eq!(macintosh[0x9F], Some('ü'));
        assert_eq!(macintosh[0xFF], Some('ˇ'));
        let document = table(b"<< /Encoding /PDFDocEncoding >>");
        assert_eq!(document[0xA0], Some('€'));
        assert_eq!(table(b"<< >>")[0x27], Some('’'));
    }

    #[test]
    fn applies_differences() {
        let source = b"<< /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [1 /Lslash /uni017A 300 /A -5 /B 65 /aogonek] >> >>";
        let table = table(source);
        assert_eq!(table[1], Some('Ł'));
        assert_eq!(table[2], Some('ź'));
        assert_eq!(table[65], Some('ą'));
        assert_eq!(table[66], Some('B'));
    }
}
