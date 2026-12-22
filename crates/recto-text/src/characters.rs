use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::{canonical_combining_class, compose};

pub(crate) const HYPHEN: char = '-';
pub(crate) const SOFT_HYPHEN: char = '\u{00AD}';

const WINDOWS_1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}', '\u{017D}', '\u{FFFD}',
    '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
];

pub(crate) fn from_windows_1252(code: u8) -> char {
    match code {
        0x80..=0x9F => WINDOWS_1252_HIGH[usize::from(code - 0x80)],
        _ => char::from(code),
    }
}

pub(crate) fn push_readable(character: char, output: &mut String) {
    match character {
        '\u{0020}'..='\u{007E}' => output.push(character),
        '\t'
        | '\n'
        | '\u{000B}'
        | '\u{000C}'
        | '\r'
        | '\u{0085}'
        | '\u{00A0}'
        | '\u{1680}'
        | '\u{2000}'..='\u{200A}'
        | '\u{2028}'
        | '\u{2029}'
        | '\u{202F}'
        | '\u{205F}'
        | '\u{3000}' => output.push(' '),
        '\u{0080}'..='\u{009F}' => output.push(from_windows_1252(character as u8)),
        '\u{200B}'
        | '\u{200E}'
        | '\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'
        | '\u{2066}'..='\u{2069}'
        | '\u{FEFF}' => {}
        '\u{FB00}'..='\u{FB4F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFE}' => {
            output.extend(std::iter::once(character).nfkc());
        }
        '\u{F0B7}' => output.push('\u{2022}'),
        '\u{F0A7}' => output.push('\u{25AA}'),
        '\u{F0D8}' => output.push('\u{27A2}'),
        '\u{F0E0}' => output.push('\u{2192}'),
        '\u{F0FC}' => output.push('\u{2713}'),
        _ if character.is_control() => output.push(char::REPLACEMENT_CHARACTER),
        _ => output.push(character),
    }
}

pub(crate) fn is_combining_mark(character: char) -> bool {
    character >= '\u{0300}'
        && (canonical_combining_class(character) != 0
            || unicode_normalization::char::is_combining_mark(character))
}

fn combining_form(accent: char) -> Option<char> {
    Some(match accent {
        '\u{0060}' | '\u{02CB}' => '\u{0300}',
        '\u{00B4}' | '\u{02CA}' => '\u{0301}',
        '\u{02C6}' | '^' => '\u{0302}',
        '\u{02DC}' | '~' => '\u{0303}',
        '\u{00AF}' | '\u{02C9}' => '\u{0304}',
        '\u{02D8}' => '\u{0306}',
        '\u{02D9}' => '\u{0307}',
        '\u{00A8}' => '\u{0308}',
        '\u{02DA}' => '\u{030A}',
        '\u{02DD}' => '\u{030B}',
        '\u{02C7}' => '\u{030C}',
        '\u{00B8}' => '\u{0327}',
        '\u{02DB}' => '\u{0328}',
        _ => return None,
    })
}

pub(crate) fn is_accent(character: char) -> bool {
    combining_form(character).is_some() || is_combining_mark(character)
}

pub(crate) fn accented(base: char, accent: char) -> Option<char> {
    let mark = combining_form(accent).or_else(|| is_combining_mark(accent).then_some(accent))?;
    let base = match base {
        '\u{0131}' => 'i',
        '\u{0237}' => 'j',
        _ => base,
    };
    base.is_alphabetic().then(|| compose(base, mark)).flatten()
}

pub(crate) fn is_hyphen(character: char) -> bool {
    matches!(
        character,
        HYPHEN | SOFT_HYPHEN | '\u{2010}' | '\u{2011}' | '\u{2043}'
    )
}

pub(crate) fn is_right_to_left(character: char) -> bool {
    matches!(
        character,
        '\u{0590}'..='\u{08FF}'
            | '\u{FB1D}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFE}'
            | '\u{10800}'..='\u{10FFF}'
            | '\u{1E800}'..='\u{1EFFF}'
    )
}

pub(crate) fn is_ideographic(character: char) -> bool {
    matches!(
        character,
        '\u{2E80}'..='\u{2FDF}'
            | '\u{3001}'..='\u{30FF}'
            | '\u{3100}'..='\u{312F}'
            | '\u{31A0}'..='\u{31FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FF01}'..='\u{FF9F}'
            | '\u{20000}'..='\u{3FFFF}'
    )
}

pub(crate) fn is_bullet(character: char) -> bool {
    matches!(
        character,
        '\u{2022}'
            | '\u{2023}'
            | '\u{2043}'
            | '\u{2219}'
            | '\u{25AA}'
            | '\u{25AB}'
            | '\u{25A0}'
            | '\u{25A1}'
            | '\u{25CB}'
            | '\u{25CF}'
            | '\u{25E6}'
            | '\u{25B6}'
            | '\u{27A2}'
            | '\u{2713}'
            | '\u{2192}'
            | '\u{2013}'
            | '\u{2014}'
            | '\u{00B7}'
            | '*'
            | '-'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn readable(character: char) -> String {
        let mut output = String::new();
        push_readable(character, &mut output);
        output
    }

    #[test]
    fn resolves_ligatures_and_symbol_font_bullets() {
        assert_eq!(readable('\u{FB03}'), "ffi");
        assert_eq!(readable('\u{FB05}'), "st");
        assert_eq!(readable('\u{F0B7}'), "\u{2022}");
        assert_eq!(readable('\u{00A0}'), " ");
        assert_eq!(readable('\u{0092}'), "\u{2019}");
        assert_eq!(readable('\u{200B}'), "");
        assert_eq!(readable('\u{0003}'), "\u{FFFD}");
    }

    #[test]
    fn combines_letters_with_separate_accents() {
        assert_eq!(accented('u', '\u{00A8}'), Some('ü'));
        assert_eq!(accented('\u{0131}', '\u{00B4}'), Some('í'));
        assert_eq!(accented('c', '\u{0327}'), Some('ç'));
        assert_eq!(accented('q', '\u{00A8}'), None);
        assert_eq!(accented('1', '^'), None);
    }
}
