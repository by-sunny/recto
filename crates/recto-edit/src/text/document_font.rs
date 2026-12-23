use crate::text::bundled::{FontFamily, face};
use crate::text::encoding::{CharacterTable, character_table, windows_character};
use crate::text::standard_widths::{SANS_BOLD, SERIF_BOLD, SERIF_BOLD_ITALIC, SERIF_ITALIC};
use recto_document::hayro_syntax::object::{Array, Dict, Name, Number, Stream};
use recto_document::unpack_within;
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::collections::HashMap;

const FIXED_PITCH: u32 = 1;
const SERIF: u32 = 1 << 1;
const SYMBOL_OFFSET: u32 = 0xF000;
const LARGEST_FONT: usize = 64 << 20;

#[derive(Debug, Clone)]
pub(crate) struct DocumentFont {
    pub family: FontFamily,
    pub ascent: f64,
    pub descent: f64,
    codes: HashMap<char, (u8, f64)>,
}

struct FontStyle {
    family: FontFamily,
    bold: bool,
    italic: bool,
}

impl DocumentFont {
    pub fn load(font: &Dict<'_>) -> Option<Self> {
        let is_simple = matches!(
            font.get::<Name<'_>>("Subtype").as_deref(),
            Some(b"Type1" | b"TrueType" | b"MMType1")
        );
        let base_name = font.get::<Name<'_>>("BaseFont")?;
        let base_name = std::str::from_utf8(&base_name).ok()?;
        if !is_simple || is_symbolic(base_name) {
            return None;
        }
        let descriptor = font.get::<Dict<'_>>("FontDescriptor").unwrap_or_default();
        let embedded = ["FontFile", "FontFile2", "FontFile3"]
            .iter()
            .any(|key| descriptor.contains_key(key));
        let characters = character_table(font, embedded)?;
        let style = FontStyle::guess(base_name, &descriptor);
        let widths = font
            .get::<Array<'_>>("Widths")
            .map(|widths| read_widths(font, &widths));
        if embedded && (widths.is_none() || is_subset(base_name)) {
            return None;
        }
        let program = match descriptor.get::<Stream<'_>>("FontFile2") {
            Some(program) => Some(unpack_within(&program, LARGEST_FONT)?),
            None => None,
        };
        let program = match &program {
            Some(program) => Some(FontRef::new(program).ok()?),
            None => None,
        };
        let characters = characters.map(|character| {
            character.filter(|character| {
                program
                    .as_ref()
                    .is_none_or(|program| has_glyph(program, *character))
            })
        });
        let (ascent, descent) = vertical_extent(&descriptor, style.family);
        Some(Self {
            family: style.family,
            ascent,
            descent,
            codes: codes(
                &characters,
                &widths.unwrap_or([None; 256]),
                &style,
                embedded,
            ),
        })
    }

    pub fn standard(name: &str) -> Self {
        let style = FontStyle::from_name(name);
        let characters = std::array::from_fn(|code| windows_character(code as u8));
        let (ascent, descent) = vertical_extent(&Dict::empty(), style.family);
        Self {
            family: style.family,
            ascent,
            descent,
            codes: codes(&characters, &[None; 256], &style, false),
        }
    }

    pub fn can_write(&self, text: &str) -> bool {
        text.chars()
            .all(|character| character == '\n' || self.codes.contains_key(&character))
    }

    pub fn advance(&self, character: char) -> f64 {
        self.codes
            .get(&character)
            .map_or(0.0, |(_, advance)| *advance)
    }

    pub fn encode(&self, text: &str) -> Vec<u8> {
        text.chars()
            .filter_map(|character| self.codes.get(&character).map(|(code, _)| *code))
            .collect()
    }
}

impl FontStyle {
    fn guess(name: &str, descriptor: &Dict<'_>) -> Self {
        let mut style = Self::from_name(name);
        let flags = descriptor.get::<u32>("Flags").unwrap_or_default();
        if style.family == FontFamily::Sans {
            if flags & FIXED_PITCH != 0 {
                style.family = FontFamily::Monospace;
            } else if flags & SERIF != 0 {
                style.family = FontFamily::Serif;
            }
        }
        style
    }

    fn from_name(name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        let contains = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
        let family = if contains(&["courier", "mono", "consol", "typewriter"]) || name == "cour" {
            FontFamily::Monospace
        } else if contains(&[
            "times", "georgia", "garamond", "cambria", "roman", "palatino",
        ]) || matches!(&*name, "tiro" | "tibo" | "tiit" | "tibi")
        {
            FontFamily::Serif
        } else {
            FontFamily::Sans
        };
        Self {
            family,
            bold: contains(&["bold", "black", "heavy"])
                || matches!(&*name, "hebo" | "tibo" | "tibi"),
            italic: contains(&["italic", "oblique"]) || matches!(&*name, "tiit" | "tibi"),
        }
    }

    fn advance(&self, character: char) -> f64 {
        let table = match (self.family, self.bold, self.italic) {
            (FontFamily::Sans, true, _) => &SANS_BOLD,
            (FontFamily::Serif, true, false) => &SERIF_BOLD,
            (FontFamily::Serif, false, true) => &SERIF_ITALIC,
            (FontFamily::Serif, true, true) => &SERIF_BOLD_ITALIC,
            _ => return face(self.family).advance(character),
        };
        (0x20..=u8::MAX)
            .find(|code| windows_character(*code) == Some(character))
            .and_then(|code| table.get(usize::from(code - 0x20)))
            .map_or_else(
                || face(self.family).advance(character),
                |width| f64::from(*width) / 1000.0,
            )
    }
}

fn is_symbolic(base_name: &str) -> bool {
    ["Symbol", "ZapfDingbats", "Wingdings", "Webdings"]
        .iter()
        .any(|symbolic| base_name.contains(symbolic))
}

fn is_subset(base_name: &str) -> bool {
    base_name
        .split_once('+')
        .is_some_and(|(tag, _)| tag.len() == 6 && tag.bytes().all(|byte| byte.is_ascii_uppercase()))
}

fn has_glyph(program: &FontRef<'_>, character: char) -> bool {
    let charmap = program.charmap();
    if !charmap.has_map() {
        return false;
    }
    let symbol = u32::from(character)
        .checked_add(SYMBOL_OFFSET)
        .filter(|_| charmap.is_symbol());
    charmap
        .map(character)
        .or_else(|| charmap.map(symbol?))
        .is_some_and(|glyph| glyph != GlyphId::NOTDEF)
}

fn read_widths(font: &Dict<'_>, widths: &Array<'_>) -> [Option<f64>; 256] {
    let mut table = [None; 256];
    let first = font
        .get::<i32>("FirstChar")
        .and_then(|first| usize::try_from(first).ok())
        .unwrap_or_default();
    for (slot, width) in table.iter_mut().skip(first).zip(widths.iter::<Number>()) {
        let width = width.as_f64() / 1000.0;
        *slot = Some(if width.is_finite() {
            width.clamp(0.0, 10.0)
        } else {
            0.0
        });
    }
    table
}

fn codes(
    characters: &CharacterTable,
    widths: &[Option<f64>; 256],
    style: &FontStyle,
    embedded: bool,
) -> HashMap<char, (u8, f64)> {
    let mut codes = HashMap::new();
    for code in (0x20..=u8::MAX).chain(0..0x20) {
        let Some(character) = characters[usize::from(code)] else {
            continue;
        };
        let advance = match widths[usize::from(code)] {
            Some(width) => width,
            None if embedded => 0.0,
            None => style.advance(character),
        };
        if advance > 0.0 {
            codes.entry(character).or_insert((code, advance));
        }
    }
    if let Some(space) = codes.get(&' ').copied() {
        codes.entry('\u{A0}').or_insert(space);
    }
    codes
}

fn vertical_extent(descriptor: &Dict<'_>, family: FontFamily) -> (f64, f64) {
    let (ascent, descent) = match family {
        FontFamily::Sans => (0.75, 0.21),
        FontFamily::Serif => (0.75, 0.22),
        FontFamily::Monospace => (0.7, 0.2),
    };
    let read = |key: &str, range: std::ops::RangeInclusive<f64>| {
        descriptor
            .get::<f64>(key)
            .map(|value| value.abs() / 1000.0)
            .filter(|value| range.contains(value))
    };
    (
        read("Ascent", 0.5..=1.2).unwrap_or(ascent),
        read("Descent", 0.1..=0.5).unwrap_or(descent),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_document::hayro_syntax::object::FromBytes;

    fn load(source: &[u8]) -> Option<DocumentFont> {
        DocumentFont::load(&Dict::from_bytes(source).unwrap())
    }

    #[test]
    fn uses_standard_metrics_without_widths() {
        let font =
            load(b"<< /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>")
                .unwrap();
        assert!((font.advance('A') - 0.722).abs() < 0.001);
        assert!(font.can_write("Grüße €"));
        assert!(!font.can_write("Łódź"));
        assert_eq!(font.encode("ü€"), [0xFC, 0x80]);
    }

    #[test]
    fn treats_missing_and_zero_widths_as_missing_glyphs() {
        let font = load(
            b"<< /Subtype /Type1 /BaseFont /Some /Encoding /WinAnsiEncoding /FirstChar 65 /Widths [500 0 600] /FontDescriptor << /FontFile 9 0 R /MissingWidth 500 /Flags 34 /Ascent 900 /Descent -200 >> >>",
        )
        .unwrap();
        assert!(font.can_write("ACCA"));
        assert!(!font.can_write("ABC") && !font.can_write("D"));
        assert_eq!(font.family, FontFamily::Serif);
        assert_eq!((font.ascent, font.descent), (0.9, 0.2));
    }

    #[test]
    fn never_writes_with_an_embedded_subset() {
        let source = b"<< /Subtype /TrueType /BaseFont /ABCDEF+Arial /Encoding /WinAnsiEncoding /FirstChar 65 /Widths [500 600] /FontDescriptor << /FontFile2 9 0 R >> >>";
        assert!(load(source).is_none());
    }

    #[test]
    fn leaves_composite_and_symbol_fonts_to_the_bundled_ones() {
        assert!(load(b"<< /Subtype /Type0 /BaseFont /Arial >>").is_none());
        assert!(load(b"<< /Subtype /Type1 /BaseFont /ZapfDingbats >>").is_none());
    }
}
