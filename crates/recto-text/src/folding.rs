use crate::characters::is_combining_mark;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::decompose_compatible;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Folding {
    pub(crate) keep_case: bool,
    pub(crate) keep_accents: bool,
}

#[derive(Default)]
pub(crate) struct Folded {
    pub(crate) text: String,
    pub(crate) sources: Vec<u32>,
    records_sources: bool,
}

impl Folded {
    pub(crate) fn with_sources() -> Self {
        Self {
            records_sources: true,
            ..Self::default()
        }
    }

    pub(crate) fn push(&mut self, character: char, source: usize, folding: Folding) {
        if character.is_ascii() {
            self.push_plain(plain_ascii(character, folding), source);
        } else {
            self.push_unicode(character, source, folding);
        }
        if self.records_sources {
            self.sources.resize(self.text.len(), source as u32);
        }
    }

    fn push_plain(&mut self, character: char, _: usize) {
        if character != ' ' || !(self.text.is_empty() || self.text.ends_with(' ')) {
            self.text.push(character);
        }
    }

    fn push_unicode(&mut self, character: char, source: usize, folding: Folding) {
        if character.is_whitespace() {
            self.push_plain(' ', source);
            return;
        }
        if let Some(plain) = plain_punctuation(character) {
            self.text.push_str(plain);
            return;
        }
        if folding.keep_accents {
            self.push_cased(character, folding);
            return;
        }
        decompose_compatible(character, |part| {
            if is_combining_mark(part) {
                return;
            }
            match unaccented(part) {
                Some(letters) => {
                    for letter in letters.chars() {
                        self.push_cased(letter, folding);
                    }
                }
                None => self.push_cased(part, folding),
            }
        });
    }

    fn push_cased(&mut self, character: char, folding: Folding) {
        if folding.keep_case {
            self.text.push(character);
        } else if character == 'ς' {
            self.text.push('σ');
        } else {
            self.text.extend(character.to_lowercase());
        }
    }
}

fn plain_ascii(character: char, folding: Folding) -> char {
    match character {
        '\t' | '\n' | '\r' | '\u{000B}' | '\u{000C}' => ' ',
        _ if folding.keep_case => character,
        _ => character.to_ascii_lowercase(),
    }
}

fn plain_punctuation(character: char) -> Option<&'static str> {
    Some(match character {
        '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' | '\u{2032}' | '\u{2039}'
        | '\u{203A}' | '\u{00B4}' | '\u{02BC}' => "'",
        '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' | '\u{2033}' | '\u{00AB}'
        | '\u{00BB}' => "\"",
        '\u{2010}'..='\u{2015}' | '\u{2212}' | '\u{FE58}' | '\u{FE63}' | '\u{FF0D}' => "-",
        '\u{2044}' | '\u{2215}' => "/",
        '\u{2026}' => "...",
        '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{2060}' | '\u{FEFF}' => "",
        _ => return None,
    })
}

fn unaccented(character: char) -> Option<&'static str> {
    Some(match character {
        'ß' => "ss",
        'ẞ' => "SS",
        'æ' => "ae",
        'Æ' => "AE",
        'œ' => "oe",
        'Œ' => "OE",
        'ø' => "o",
        'Ø' => "O",
        'ł' => "l",
        'Ł' => "L",
        'đ' => "d",
        'Đ' => "D",
        'ı' => "i",
        'ħ' => "h",
        'Ħ' => "H",
        '\u{2044}' => "/",
        _ => return None,
    })
}

pub(crate) fn fold(text: &str, folding: Folding) -> String {
    let mut folded = Folded::default();
    if folding.keep_accents {
        for character in text.nfc() {
            folded.push(character, 0, folding);
        }
    } else {
        for character in text.chars() {
            folded.push(character, 0, folding);
        }
    }
    folded.text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loose(text: &str) -> String {
        fold(text, Folding::default())
    }

    #[test]
    fn german_letters_have_plain_forms() {
        assert_eq!(loose("Straße"), "strasse");
        assert_eq!(loose("STRASSE"), "strasse");
        assert_eq!(loose("STRAẞE"), "strasse");
        assert_eq!(loose("Übergröße"), "ubergrosse");
        assert_eq!(loose("u\u{0308}ber"), "uber");
    }

    #[test]
    fn letters_of_the_other_interface_languages_have_plain_forms() {
        assert_eq!(loose("Łódź"), "lodz");
        assert_eq!(loose("çığır İstanbul"), "cigir istanbul");
        assert_eq!(loose("cœur naïf"), "coeur naif");
        assert_eq!(loose("São señor"), "sao senor");
    }

    #[test]
    fn spaces_and_punctuation_are_simplified() {
        assert_eq!(loose("  a \n\t b\u{00A0}c"), "a b c");
        assert_eq!(loose("don’t „so“ 1–2 …"), "don't \"so\" 1-2 ...");
        assert_eq!(loose("Schiff\u{00AD}fahrt"), "schifffahrt");
    }

    #[test]
    fn case_and_accents_can_be_kept() {
        let exact = Folding {
            keep_case: true,
            keep_accents: true,
        };
        assert_eq!(fold("Größe", exact), "Größe");
        assert_eq!(fold("Gro\u{0308}ße", exact), "Größe");
        let cased = Folding {
            keep_case: true,
            keep_accents: false,
        };
        assert_eq!(fold("Größe", cased), "Grosse");
    }
}
