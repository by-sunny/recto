use crate::layout::Size;

const SAME_SIZE: f64 = 6.0;
const POINTS_PER_MILLIMETRE: f64 = 72.0 / 25.4;
const MILLIMETRES_PER_INCH: f64 = 25.4;
const LONGEST_EDGE: f64 = 20_000.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Margins {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Paper {
    pub id: String,
    pub name: Option<String>,
    pub borderless: bool,
    pub loaded: bool,
    pub width: f64,
    pub height: f64,
    pub margins: Margins,
}

const KNOWN_NAMES: &[(&str, &str)] = &[
    ("na_letter", "Letter"),
    ("na_legal", "Legal"),
    ("na_ledger", "Tabloid"),
    ("na_tabloid", "Tabloid"),
    ("na_executive", "Executive"),
    ("na_invoice", "Statement"),
    ("na_foolscap", "Folio"),
    ("na_super-b", "Super B"),
    ("na_arch-a", "Arch A"),
    ("na_arch-b", "Arch B"),
    ("na_arch-c", "Arch C"),
    ("na_arch-d", "Arch D"),
    ("na_arch-e", "Arch E"),
    ("na_index-3x5", "3 × 5 in"),
    ("na_index-4x6", "4 × 6 in"),
    ("na_index-5x8", "5 × 8 in"),
    ("na_5x7", "5 × 7 in"),
    ("na_govt-letter", "8 × 10 in"),
    ("na_number-9", "Envelope #9"),
    ("na_number-10", "Envelope #10"),
    ("na_number-11", "Envelope #11"),
    ("na_monarch", "Monarch"),
    ("na_a2", "Envelope A2"),
    ("na_personal", "Envelope #6¾"),
    ("iso_dl", "DL"),
    ("jpn_hagaki", "Hagaki"),
    ("jpn_oufuku", "Oufuku Hagaki"),
    ("jpn_chou3", "Chou 3"),
    ("jpn_chou4", "Chou 4"),
    ("jpn_you4", "You 4"),
    ("om_folio", "Folio"),
];

impl Paper {
    pub fn new(id: impl Into<String>, width: f64, height: f64) -> Self {
        Self {
            id: id.into(),
            name: None,
            borderless: false,
            loaded: false,
            width,
            height,
            margins: Margins::default(),
        }
    }

    pub fn a4() -> Self {
        Self {
            name: Some("A4".to_owned()),
            ..Self::new("iso_a4_210x297mm", 210.0, 297.0)
        }
    }

    pub fn from_standard_name(id: &str) -> Option<Self> {
        let mut parts = id.split('_');
        let class = parts.next()?;
        let name = parts.next()?;
        let size = parts.next()?;
        let (width, height) = parse_size(size.split('.').next()?).or_else(|| parse_size(size))?;
        Some(Self {
            name: friendly_name(class, name),
            borderless: id.to_ascii_lowercase().contains("borderless"),
            ..Self::new(id, width, height)
        })
    }

    pub(crate) fn has_size_of(&self, page: Size) -> bool {
        let is_near = |edge: f64, other: f64| (points(edge) - other).abs() < SAME_SIZE;
        let upright = is_near(self.width, page.width) && is_near(self.height, page.height);
        let turned = is_near(self.width, page.height) && is_near(self.height, page.width);
        upright || turned
    }

    pub fn with_margins(mut self, margins: Margins) -> Self {
        let sensible = |margin: f64, edge: f64| {
            if margin.is_finite() && margin > 0.0 && margin * 2.0 < edge {
                margin
            } else {
                0.0
            }
        };
        self.margins = Margins {
            left: sensible(margins.left, self.width),
            right: sensible(margins.right, self.width),
            top: sensible(margins.top, self.height),
            bottom: sensible(margins.bottom, self.height),
        };
        self
    }
}

pub(crate) fn points(millimetres: f64) -> f64 {
    millimetres * POINTS_PER_MILLIMETRE
}

fn parse_size(text: &str) -> Option<(f64, f64)> {
    let (numbers, factor) = if let Some(numbers) = text.strip_suffix("mm") {
        (numbers, 1.0)
    } else {
        (text.strip_suffix("in")?, MILLIMETRES_PER_INCH)
    };
    let (width, height) = numbers.split_once('x')?;
    let edge = |text: &str| {
        text.parse::<f64>()
            .ok()
            .map(|edge| edge * factor)
            .filter(|edge| *edge > 0.0 && *edge <= LONGEST_EDGE)
    };
    Some((edge(width)?, edge(height)?))
}

fn friendly_name(class: &str, name: &str) -> Option<String> {
    let full = format!("{class}_{name}");
    if let Some((_, known)) = KNOWN_NAMES.iter().find(|(known, _)| *known == full) {
        return Some((*known).to_owned());
    }
    let mut characters = name.chars();
    let series = characters.next()?;
    let number = characters.as_str();
    let is_series = matches!(series, 'a' | 'b' | 'c')
        && !number.is_empty()
        && number.len() <= 2
        && number.bytes().all(|byte| byte.is_ascii_digit());
    match class {
        "iso" if is_series => Some(format!("{}{number}", series.to_ascii_uppercase())),
        "jis" if is_series => Some(format!("{}{number} (JIS)", series.to_ascii_uppercase())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(id: &str) -> (Option<String>, i64, i64) {
        let paper = Paper::from_standard_name(id).unwrap();
        (
            paper.name,
            (paper.width * 10.0).round() as i64,
            (paper.height * 10.0).round() as i64,
        )
    }

    #[test]
    fn reads_the_names_printers_use() {
        let named = |name: &str, width, height| (Some(name.to_owned()), width, height);
        assert_eq!(read("iso_a4_210x297mm"), named("A4", 2100, 2970));
        assert_eq!(read("na_letter_8.5x11in"), named("Letter", 2159, 2794));
        assert_eq!(read("jis_b5_182x257mm"), named("B5 (JIS)", 1820, 2570));
        assert_eq!(read("na_index-4x6_4x6in"), named("4 × 6 in", 1016, 1524));
        assert_eq!(read("om_small-photo_100x150mm"), (None, 1000, 1500));
        assert_eq!(read("custom_a4.borderless_210x297mm"), (None, 2100, 2970));
    }

    #[test]
    fn refuses_names_without_a_usable_size() {
        for id in [
            "",
            "a4",
            "iso_a4",
            "iso_a4_x297mm",
            "iso_a4_-1x297mm",
            "iso_a4_NaNx297mm",
            "iso_a4_1e9x297mm",
            "iso_a4_210x297pt",
        ] {
            assert_eq!(Paper::from_standard_name(id), None, "{id}");
        }
    }

    #[test]
    fn ignores_margins_that_leave_no_room() {
        let margins = Margins {
            left: 4.2,
            top: 150.0,
            right: -1.0,
            bottom: f64::NAN,
        };
        let paper = Paper::a4().with_margins(margins);
        assert_eq!(
            paper.margins,
            Margins {
                left: 4.2,
                ..Margins::default()
            }
        );
    }

    #[test]
    fn recognises_borderless_paper() {
        assert!(!Paper::a4().borderless);
        let paper = Paper::from_standard_name("iso_a4_210x297mm.Borderless").unwrap();
        assert!(paper.borderless);
        assert_eq!(paper.name.as_deref(), Some("A4"));
    }
}
