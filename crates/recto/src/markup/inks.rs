use crate::chrome::{Shade, Tool};
use crate::theme::DARK;
use gpui::Rgba;
use recto_edit::{AnnotationContent, Color, MarkupStyle};
use recto_render::{ReadingColors, Rgb};

pub const DARK_INK: Rgb = Rgb::new(0xde, 0xde, 0xe0);

const SAME_COLOR: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Inkwell {
    Marker,
    Pen,
}

const fn hex(value: u32) -> Color {
    Color::new((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

const MARKER: [Color; 4] = [hex(0xffe27a), hex(0xb9ecae), hex(0xffc2d8), hex(0xb7d9ff)];
const PEN: [Color; 4] = [hex(0x1a1a1a), hex(0x1c8a3f), hex(0xd6332a), hex(0x0b6fe8)];

impl Inkwell {
    pub fn of_tool(tool: Tool) -> Self {
        match tool {
            Tool::Highlight | Tool::Note => Self::Marker,
            Tool::Underline | Tool::Draw | Tool::Text | Tool::Signature => Self::Pen,
        }
    }

    pub fn of_content(content: &AnnotationContent) -> Self {
        match content {
            AnnotationContent::Markup {
                style: MarkupStyle::Highlight,
                ..
            }
            | AnnotationContent::Note { .. } => Self::Marker,
            _ => Self::Pen,
        }
    }

    pub fn color(self, shade: Shade) -> Color {
        match self {
            Self::Marker => MARKER[shade.index()],
            Self::Pen => PEN[shade.index()],
        }
    }

    pub fn shade_of(self, color: Color) -> Option<Shade> {
        let near = |own: u8, other: u8| (i32::from(own) - i32::from(other)).abs() <= SAME_COLOR;
        Shade::ALL.into_iter().find(|shade| {
            let own = self.color(*shade);
            near(own.red, color.red) && near(own.green, color.green) && near(own.blue, color.blue)
        })
    }
}

pub fn plain(color: Color) -> Rgba {
    Rgba {
        r: f32::from(color.red) / 255.0,
        g: f32::from(color.green) / 255.0,
        b: f32::from(color.blue) / 255.0,
        a: 1.0,
    }
}

pub fn dark_page() -> ReadingColors {
    let level = |value: f32| (value * 255.0).round() as u8;
    ReadingColors {
        paper: Rgb::new(
            level(DARK.paper.r),
            level(DARK.paper.g),
            level(DARK.paper.b),
        ),
        ink: DARK_INK,
    }
}

pub fn on_page(color: Color, dark: bool) -> Rgba {
    plain(if dark { on_dark_page(color) } else { color })
}

fn on_dark_page(color: Color) -> Color {
    let Rgb { red, green, blue } =
        dark_page().recolored(Rgb::new(color.red, color.green, color.blue));
    Color::new(red, green, blue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_leads_back_to_its_shade() {
        for inkwell in [Inkwell::Marker, Inkwell::Pen] {
            for shade in Shade::ALL {
                assert_eq!(inkwell.shade_of(inkwell.color(shade)), Some(shade));
            }
        }
        assert_eq!(Inkwell::Pen.shade_of(Color::new(120, 0, 200)), None);
    }

    #[test]
    fn dark_pages_turn_black_ink_light_and_keep_the_hue() {
        let black = on_page(Color::BLACK, true);
        assert!((black.r - f32::from(0xde_u8) / 255.0).abs() < 0.01);
        let blue = on_page(Inkwell::Pen.color(Shade::Blue), true);
        assert!(blue.b > blue.g && blue.g > blue.r);
        let yellow = on_page(Inkwell::Marker.color(Shade::Yellow), true);
        assert!(yellow.r < 0.6 && yellow.r > yellow.b);
    }
}
