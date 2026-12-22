use crate::chrome::{Shade, Tool};
use crate::theme::DARK;
use gpui::Rgba;
use recto_edit::{AnnotationContent, Color, MarkupStyle};
use recto_render::Rgb;

pub const DARK_INK: Rgb = Rgb::new(0xde, 0xde, 0xe0);

const VIVID_CHROMA: f32 = 0.2;
const VIVID_LIGHTNESS: f32 = 0.62;
const VIVID_SHARE: f32 = 0.55;
const SEARCH_STEPS: usize = 12;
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

pub fn on_page(color: Color, dark: bool) -> Rgba {
    if dark {
        on_dark_page(plain(color))
    } else {
        plain(color)
    }
}

fn on_dark_page(color: Rgba) -> Rgba {
    let ink = [DARK_INK.red, DARK_INK.green, DARK_INK.blue].map(|value| f32::from(value) / 255.0);
    let paper = [DARK.paper.r, DARK.paper.g, DARK.paper.b];
    let gray_at = |share: f32| -> [f32; 3] {
        std::array::from_fn(|channel| ink[channel] + (paper[channel] - ink[channel]) * share)
    };
    let [source_lightness, green_red, blue_yellow] = to_oklab([color.r, color.g, color.b]);
    let gray_level = to_gamma(source_lightness.powi(3)).clamp(0.0, 1.0);
    let [mut lightness, base_green_red, base_blue_yellow] = to_oklab(gray_at(gray_level));
    let vividness = (green_red.hypot(blue_yellow) / VIVID_CHROMA).min(1.0);
    lightness += (VIVID_LIGHTNESS - lightness).max(0.0) * vividness * VIVID_SHARE;
    let with_chroma = |share: f32| {
        from_oklab([
            lightness,
            base_green_red + green_red * share,
            base_blue_yellow + blue_yellow * share,
        ])
    };
    let fits = |color: &[f32; 3]| color.iter().all(|value| (-0.0005..=1.0005).contains(value));
    let mut inside = 1.0;
    if !fits(&with_chroma(1.0)) {
        let mut outside = 1.0;
        inside = 0.0;
        for _ in 0..SEARCH_STEPS {
            let middle = (inside + outside) / 2.0;
            if fits(&with_chroma(middle)) {
                inside = middle;
            } else {
                outside = middle;
            }
        }
    }
    let [r, g, b] = with_chroma(inside).map(|value| value.clamp(0.0, 1.0));
    Rgba { r, g, b, a: 1.0 }
}

fn to_oklab(color: [f32; 3]) -> [f32; 3] {
    let [red, green, blue] = color.map(to_linear);
    let long = (0.412_221_46 * red + 0.536_332_55 * green + 0.051_445_995 * blue).cbrt();
    let medium = (0.211_903_5 * red + 0.680_699_5 * green + 0.107_396_96 * blue).cbrt();
    let short = (0.088_302_46 * red + 0.281_718_85 * green + 0.629_978_7 * blue).cbrt();
    [
        0.210_454_26 * long + 0.793_617_8 * medium - 0.004_072_047 * short,
        1.977_998_5 * long - 2.428_592_2 * medium + 0.450_593_7 * short,
        0.025_904_037 * long + 0.782_771_77 * medium - 0.808_675_77 * short,
    ]
}

fn from_oklab([lightness, green_red, blue_yellow]: [f32; 3]) -> [f32; 3] {
    let long = (lightness + 0.396_337_78 * green_red + 0.215_803_76 * blue_yellow).powi(3);
    let medium = (lightness - 0.105_561_346 * green_red - 0.063_854_17 * blue_yellow).powi(3);
    let short = (lightness - 0.089_484_18 * green_red - 1.291_485_5 * blue_yellow).powi(3);
    [
        4.076_741_7 * long - 3.307_711_6 * medium + 0.230_969_94 * short,
        -1.268_438 * long + 2.609_757_4 * medium - 0.341_319_4 * short,
        -0.004_196_086_3 * long - 0.703_418_6 * medium + 1.707_614_7 * short,
    ]
    .map(to_gamma)
}

fn to_linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn to_gamma(value: f32) -> f32 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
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
