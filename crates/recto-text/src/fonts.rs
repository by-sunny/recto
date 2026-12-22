use crate::glyphs::PageGlyphs;
use hayro_interpret::font::{Glyph as FontGlyph, OutlineGlyph, PositionedGlyph};
use skrifa::{FontRef, GlyphNames, MetadataProvider};
use std::collections::HashMap;

const TYPE3_FONT: u128 = 0;
const DEFAULT_ASCENT: f32 = 0.75;
const DEFAULT_DESCENT: f32 = 0.22;
const MOST_MAPPINGS: usize = 70_000;
const ASCENDING: &str = "bdfhklABDEFHIKLMNPRTXZ";
const DESCENDING: &str = "gpqyj";

#[derive(Default)]
struct Font {
    key: u128,
    ascent: Option<f32>,
    descent: Option<f32>,
    characters: Option<HashMap<u32, char>>,
    stretched: bool,
    unknown_letters: u32,
    unknown_codes: u32,
}

#[derive(Default)]
pub(crate) struct Fonts {
    fonts: Vec<Font>,
    by_key: HashMap<u128, u32>,
}

impl Fonts {
    pub(crate) fn index_of(&mut self, glyph: &PositionedGlyph<'_>) -> u32 {
        let key = match &**glyph {
            FontGlyph::Outline(outline) => outline.identifier().font_key(),
            FontGlyph::Type3(_) => TYPE3_FONT,
        };
        *self.by_key.entry(key).or_insert_with(|| {
            self.fonts.push(Font {
                key,
                ..Font::default()
            });
            self.fonts.len() as u32 - 1
        })
    }

    pub(crate) fn mark_stretched(&mut self, font: u32) {
        self.fonts[font as usize].stretched = true;
    }

    pub(crate) fn is_stretched(&self, font: u32) -> bool {
        self.fonts[font as usize].stretched
    }

    pub(crate) fn sample(&mut self, font: u32, character: char, outline: &OutlineGlyph) {
        let font = &mut self.fonts[font as usize];
        if font.ascent.is_none() && ASCENDING.contains(character) {
            let top = outline.outline().control_box().y1 as f32 / 1000.0;
            font.ascent = Some(top);
        } else if font.descent.is_none() && DESCENDING.contains(character) {
            let bottom = outline.outline().control_box().y0 as f32 / 1000.0;
            font.descent = Some(-bottom);
        }
    }

    pub(crate) fn count_unknown(&mut self, font: u32, code: u32) {
        let font = &mut self.fonts[font as usize];
        font.unknown_codes += 1;
        if u8::try_from(code).is_ok_and(|code| code.is_ascii_lowercase()) {
            font.unknown_letters += 1;
        }
    }

    pub(crate) fn character_of(&mut self, font: u32, outline: &OutlineGlyph) -> Option<char> {
        self.fonts[font as usize]
            .characters
            .get_or_insert_with(|| characters_by_glyph(outline))
            .get(&outline.glyph_id().to_u32())
            .copied()
    }

    pub(crate) fn finish(&self, page: &mut PageGlyphs) {
        page.resolve_unknown(|font| {
            let font = &self.fonts[font as usize];
            font.unknown_letters * 5 >= font.unknown_codes * 2
        });
        page.set_font_heights(|font| {
            let font = &self.fonts[font as usize];
            let ascent = font.ascent.filter(|_| font.key != TYPE3_FONT);
            (
                ascent.unwrap_or(DEFAULT_ASCENT).clamp(0.6, 1.0) + 0.04,
                font.descent.unwrap_or(DEFAULT_DESCENT).clamp(0.15, 0.4) + 0.02,
            )
        });
    }
}

fn characters_by_glyph(outline: &OutlineGlyph) -> HashMap<u32, char> {
    let mut characters = HashMap::new();
    let Some(program) = outline.font_data() else {
        return characters;
    };
    let Ok(font) = FontRef::from_index(program.data.as_ref().as_ref(), 0) else {
        return characters;
    };
    for (code, glyph) in font.charmap().mappings().take(MOST_MAPPINGS) {
        let code = match code {
            0xF020..=0xF0FF if font.charmap().is_symbol() => code - 0xF000,
            _ => code,
        };
        if let Some(character) = char::from_u32(code) {
            characters.entry(glyph.to_u32()).or_insert(character);
        }
    }
    if characters.is_empty() {
        for (glyph, name) in GlyphNames::new(&font).iter().take(MOST_MAPPINGS) {
            if let Some(character) = character_from_name(name.as_str()) {
                characters.insert(glyph.to_u32(), character);
            }
        }
    }
    characters
}

fn character_from_name(name: &str) -> Option<char> {
    let mut letters = name.chars();
    if let (Some(only), None) = (letters.next(), letters.next()) {
        return Some(only);
    }
    let digits = name
        .strip_prefix("uni")
        .or_else(|| name.strip_prefix('u'))?;
    (4..=6)
        .contains(&digits.len())
        .then(|| u32::from_str_radix(digits, 16).ok())
        .flatten()
        .and_then(char::from_u32)
}
