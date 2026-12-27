use super::beads::LETTER_SIZES;
use super::inks::Inkwell;
use super::pen::Thickness;
use crate::chrome::{Shade, Tool};
use recto_edit::{FontFamily, MarkupStyle};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Letters {
    pub family: FontFamily,
    pub size: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pens {
    pub shades: [Shade; Tool::ALL.len()],
    pub line: MarkupStyle,
    pub thickness: Thickness,
    pub letters: Letters,
}

impl Default for Pens {
    fn default() -> Self {
        Self {
            shades: Tool::ALL.map(|tool| match Inkwell::of_tool(tool) {
                Inkwell::Marker => Shade::Yellow,
                Inkwell::Pen => Shade::Blue,
            }),
            line: MarkupStyle::Underline,
            thickness: Thickness::default(),
            letters: Letters {
                family: FontFamily::Sans,
                size: 14.0,
            },
        }
    }
}

pub const LINES: [MarkupStyle; 3] = [
    MarkupStyle::Underline,
    MarkupStyle::StrikeOut,
    MarkupStyle::Squiggly,
];

pub const FAMILIES: [FontFamily; 3] = [FontFamily::Sans, FontFamily::Serif, FontFamily::Monospace];

pub fn tag_of_line(line: MarkupStyle) -> &'static str {
    match line {
        MarkupStyle::Highlight => "highlight",
        MarkupStyle::Underline => "underline",
        MarkupStyle::StrikeOut => "strike-out",
        MarkupStyle::Squiggly => "squiggly",
    }
}

pub fn tag_of_family(family: FontFamily) -> &'static str {
    match family {
        FontFamily::Sans => "sans",
        FontFamily::Serif => "serif",
        FontFamily::Monospace => "monospace",
    }
}

pub fn known_size(wanted: f64) -> Option<f32> {
    LETTER_SIZES
        .into_iter()
        .find(|size| f64::from(*size) == wanted)
}

impl Inkwell {
    pub fn tag(self, shade: Shade) -> &'static str {
        match (self, shade) {
            (Self::Marker, Shade::Yellow) => "yellow",
            (Self::Pen, Shade::Yellow) => "black",
            (_, Shade::Green) => "green",
            (Self::Marker, Shade::Pink) => "pink",
            (Self::Pen, Shade::Pink) => "red",
            (_, Shade::Blue) => "blue",
        }
    }
}

impl Thickness {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Medium => "medium",
            Self::Thick => "thick",
        }
    }
}
