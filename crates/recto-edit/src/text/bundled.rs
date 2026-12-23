use crate::file::{Body, Dictionary, NewObjects, StreamObject, Value};
use kurbo::{Affine, BezPath};
use miniz_oxide::deflate::compress_to_vec_zlib;
use recto_document::hayro_syntax::object::ObjectIdentifier;
use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::{GlyphMetrics, Metrics};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::LazyLock;
use subsetter::GlyphRemapper;

const COMPRESSION_LEVEL: u8 = 6;
const CHARACTERS_PER_BLOCK: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum FontFamily {
    #[default]
    Sans,
    Serif,
    Monospace,
}

static SANS_FILE: &[u8] = include_bytes!("../../assets/fonts/LiberationSans-Regular.ttf");
static SERIF_FILE: &[u8] = include_bytes!("../../assets/fonts/LiberationSerif-Regular.ttf");
static MONOSPACE_FILE: &[u8] = include_bytes!("../../assets/fonts/LiberationMono-Regular.ttf");

impl FontFamily {
    #[inline(never)]
    pub fn font_file(self) -> &'static [u8] {
        match self {
            Self::Sans => SANS_FILE,
            Self::Serif => SERIF_FILE,
            Self::Monospace => MONOSPACE_FILE,
        }
    }
}

pub(crate) struct Face {
    data: &'static [u8],
    name: &'static str,
    font: FontRef<'static>,
    advances: GlyphMetrics<'static>,
    metrics: Metrics,
    units_per_em: f64,
}

static SANS: LazyLock<Face> =
    LazyLock::new(|| Face::load("LiberationSans", FontFamily::Sans.font_file()));
static SERIF: LazyLock<Face> =
    LazyLock::new(|| Face::load("LiberationSerif", FontFamily::Serif.font_file()));
static MONOSPACE: LazyLock<Face> =
    LazyLock::new(|| Face::load("LiberationMono", FontFamily::Monospace.font_file()));

pub(crate) fn face(family: FontFamily) -> &'static Face {
    match family {
        FontFamily::Sans => &SANS,
        FontFamily::Serif => &SERIF,
        FontFamily::Monospace => &MONOSPACE,
    }
}

pub fn unsupported_characters(text: &str) -> Vec<char> {
    let face = face(FontFamily::Sans);
    let mut missing: Vec<char> = text
        .chars()
        .filter(|character| !character.is_control() && !face.covers(*character))
        .collect();
    missing.sort_unstable();
    missing.dedup();
    missing
}

impl Face {
    fn load(name: &'static str, data: &'static [u8]) -> Self {
        let font = FontRef::new(data).expect("the bundled fonts are valid");
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        Self {
            data,
            name,
            advances: font.glyph_metrics(Size::unscaled(), LocationRef::default()),
            units_per_em: f64::from(metrics.units_per_em.max(1)),
            metrics,
            font,
        }
    }

    pub fn covers(&self, character: char) -> bool {
        self.font.charmap().map(character).is_some()
    }

    pub fn ascent(&self) -> f64 {
        f64::from(self.metrics.ascent) / self.units_per_em
    }

    pub fn descent(&self) -> f64 {
        f64::from(self.metrics.descent).abs() / self.units_per_em
    }

    pub fn advance(&self, character: char) -> f64 {
        self.glyph_advance(self.glyph(character))
    }

    pub fn outline(&self, character: char) -> BezPath {
        let mut pen = PathPen::default();
        if let Some(outline) = self.font.outline_glyphs().get(self.glyph(character)) {
            let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
            if outline.draw(settings, &mut pen).is_err() {
                return BezPath::new();
            }
        }
        pen.0.apply_affine(Affine::scale(1.0 / self.units_per_em));
        pen.0
    }

    fn glyph(&self, character: char) -> GlyphId {
        self.font
            .charmap()
            .map(character)
            .unwrap_or(GlyphId::NOTDEF)
    }

    fn glyph_advance(&self, glyph: GlyphId) -> f64 {
        f64::from(self.advances.advance_width(glyph).unwrap_or_default()) / self.units_per_em
    }
}

#[derive(Default)]
struct PathPen(BezPath);

impl OutlinePen for PathPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), f64::from(y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), f64::from(y)));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0
            .quad_to((f64::from(cx), f64::from(cy)), (f64::from(x), f64::from(y)));
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.curve_to(
            (f64::from(ax), f64::from(ay)),
            (f64::from(bx), f64::from(by)),
            (f64::from(x), f64::from(y)),
        );
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

#[derive(Default)]
pub(crate) struct FontUsage(BTreeMap<FontFamily, UsedFont>);

struct UsedFont {
    id: ObjectIdentifier,
    glyphs: GlyphRemapper,
    characters: BTreeMap<u16, char>,
}

impl FontUsage {
    pub fn reference(&mut self, family: FontFamily, objects: &mut NewObjects) -> ObjectIdentifier {
        self.used(family, objects).id
    }

    pub fn encode(&mut self, family: FontFamily, text: &str, objects: &mut NewObjects) -> Vec<u8> {
        let face = face(family);
        let used = self.used(family, objects);
        text.chars()
            .flat_map(|character| {
                let glyph = u16::try_from(face.glyph(character).to_u32()).unwrap_or_default();
                let code = used.glyphs.remap(glyph);
                if code != 0 {
                    used.characters.entry(code).or_insert(character);
                }
                code.to_be_bytes()
            })
            .collect()
    }

    fn used(&mut self, family: FontFamily, objects: &mut NewObjects) -> &mut UsedFont {
        self.0.entry(family).or_insert_with(|| UsedFont {
            id: objects.reserve(),
            glyphs: GlyphRemapper::new(),
            characters: BTreeMap::new(),
        })
    }

    pub fn embed(self, objects: &mut NewObjects) -> Result<(), subsetter::Error> {
        for (family, used) in self.0 {
            embed_font(face(family), used, objects)?;
        }
        Ok(())
    }
}

fn embed_font(
    face: &Face,
    used: UsedFont,
    objects: &mut NewObjects,
) -> Result<(), subsetter::Error> {
    let program = subsetter::subset(face.data, 0, &used.glyphs)?;
    let name = format!("{}+{}", subset_tag(&program), face.name);
    let per_mille = |value: f64| Value::number((value * 1000.0).round());
    let bounds = face.metrics.bounds.unwrap_or_default();
    let bounds = [bounds.x_min, bounds.y_min, bounds.x_max, bounds.y_max]
        .map(|value| (f64::from(value) * 1000.0 / face.units_per_em).round());

    let program = objects.add(compressed(
        Dictionary::new().with("Length1", Value::Integer(program.len() as i64)),
        &program,
    ));
    let descriptor = objects.add(Body::Value(
        Dictionary::typed("FontDescriptor")
            .with("FontName", Value::name(&name))
            .with("Flags", Value::Integer(4))
            .with("FontBBox", Value::numbers(bounds))
            .with("ItalicAngle", Value::Integer(0))
            .with("Ascent", per_mille(face.ascent()))
            .with("Descent", per_mille(-face.descent()))
            .with(
                "CapHeight",
                per_mille(
                    f64::from(face.metrics.cap_height.unwrap_or_default()) / face.units_per_em,
                ),
            )
            .with("StemV", Value::Integer(80))
            .with("FontFile2", program)
            .into(),
    ));
    let widths = used
        .glyphs
        .remapped_gids()
        .map(|glyph| per_mille(face.glyph_advance(GlyphId::from(glyph))))
        .collect();
    let descendant = objects.add(Body::Value(
        Dictionary::typed("Font")
            .with("Subtype", Value::name("CIDFontType2"))
            .with("BaseFont", Value::name(&name))
            .with(
                "CIDSystemInfo",
                Dictionary::new()
                    .with("Registry", Value::String(b"Adobe".to_vec()))
                    .with("Ordering", Value::String(b"Identity".to_vec()))
                    .with("Supplement", Value::Integer(0)),
            )
            .with("FontDescriptor", descriptor)
            .with(
                "W",
                Value::Array(vec![Value::Integer(0), Value::Array(widths)]),
            )
            .with("CIDToGIDMap", Value::name("Identity"))
            .into(),
    ));
    let unicode = objects.add(compressed(
        Dictionary::new(),
        unicode_map(&used.characters).as_bytes(),
    ));
    objects.set(
        used.id,
        Body::Value(
            Dictionary::typed("Font")
                .with("Subtype", Value::name("Type0"))
                .with("BaseFont", Value::name(&name))
                .with("Encoding", Value::name("Identity-H"))
                .with(
                    "DescendantFonts",
                    Value::Array(vec![Value::Reference(descendant)]),
                )
                .with("ToUnicode", unicode)
                .into(),
        ),
    );
    Ok(())
}

pub(crate) fn compressed(dictionary: Dictionary, data: &[u8]) -> Body {
    Body::Stream(StreamObject {
        dictionary: dictionary.with("Filter", Value::name("FlateDecode")),
        data: compress_to_vec_zlib(data, COMPRESSION_LEVEL),
    })
}

fn subset_tag(program: &[u8]) -> String {
    let mut hash = program
        .iter()
        .fold(0xCBF2_9CE4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01B3)
        });
    (0..6)
        .map(|_| {
            let letter = b'A' + (hash % 26) as u8;
            hash /= 26;
            char::from(letter)
        })
        .collect()
}

fn unicode_map(characters: &BTreeMap<u16, char>) -> String {
    let mut map = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let characters: Vec<_> = characters.iter().collect();
    for block in characters.chunks(CHARACTERS_PER_BLOCK) {
        let _ = writeln!(map, "{} beginbfchar", block.len());
        for (code, character) in block {
            let _ = write!(map, "<{code:04X}> <");
            for unit in character.encode_utf16(&mut [0; 2]) {
                let _ = write!(map, "{unit:04X}");
            }
            map.push_str(">\n");
        }
        map.push_str("endbfchar\n");
    }
    map.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_font_covers_the_interface_languages() {
        let letters = "äöüßÄÖÜ éèêëçàùœŒ ñ¿¡áíóú ãõâ ąćęłńóśźżĄĆĘŁŃÓŚŹŻ ğĞıİşŞ „“”‘’–…€";
        for family in [FontFamily::Sans, FontFamily::Serif, FontFamily::Monospace] {
            for letter in letters.chars() {
                assert!(face(family).covers(letter), "{family:?} lacks {letter}");
            }
            assert!(face(family).ascent() > 0.7 && face(family).descent() > 0.15);
            assert!(!face(family).outline('ł').is_empty());
        }
    }

    #[test]
    fn reports_characters_without_a_glyph() {
        assert_eq!(unsupported_characters("Łódź 漢 a\n漢😀"), ['漢', '😀']);
    }

    #[test]
    fn glyph_codes_stay_the_same_while_a_font_is_in_use() {
        let mut objects = NewObjects::starting_at(1);
        let mut usage = FontUsage::default();
        let first = usage.encode(FontFamily::Sans, "Aa", &mut objects);
        let second = usage.encode(FontFamily::Sans, "aAb", &mut objects);
        assert_eq!(first, [0, 1, 0, 2]);
        assert_eq!(second, [0, 2, 0, 1, 0, 3]);
        assert!(usage.embed(&mut objects).is_ok());
    }
}
