mod canvas;
mod picture;

use kurbo::BezPath;
use recto_document::PageRect;

pub(crate) use canvas::{Assets, Canvas, Ink, TextRun, TextSource};
pub use picture::{Picture, PictureError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Element {
    Fill {
        path: BezPath,
        color: Color,
        opacity: f32,
        blend: Blend,
    },
    Stroke {
        path: BezPath,
        color: Color,
        width: f32,
        opacity: f32,
        blend: Blend,
    },
    Picture {
        picture: Picture,
        area: PageRect,
        opacity: f32,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawing {
    pub elements: Vec<Element>,
}

impl Color {
    pub const BLACK: Self = Self::new(0, 0, 0);
    pub const WHITE: Self = Self::new(255, 255, 255);
    pub const YELLOW: Self = Self::new(255, 221, 51);

    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    pub(crate) fn components(self) -> [f64; 3] {
        [self.red, self.green, self.blue].map(|value| f64::from(value) / 255.0)
    }

    pub(crate) fn from_components(components: &[f64]) -> Option<Self> {
        let channel = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        match *components {
            [gray] => {
                let gray = channel(gray);
                Some(Self::new(gray, gray, gray))
            }
            [red, green, blue] => Some(Self::new(channel(red), channel(green), channel(blue))),
            [cyan, magenta, yellow, black] => {
                let mixed = |ink: f64| channel((1.0 - ink.clamp(0.0, 1.0)) * (1.0 - black));
                Some(Self::new(mixed(cyan), mixed(magenta), mixed(yellow)))
            }
            _ => None,
        }
    }

    pub(crate) fn mixed_with(self, other: Self, share: f64) -> Self {
        let mix = |own: u8, other: u8| {
            (f64::from(own) * (1.0 - share) + f64::from(other) * share).round() as u8
        };
        Self::new(
            mix(self.red, other.red),
            mix(self.green, other.green),
            mix(self.blue, other.blue),
        )
    }
}
