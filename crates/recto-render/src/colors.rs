use crate::pixels::BYTES_PER_PIXEL;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Rgb {
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    fn channels(self) -> [u8; 3] {
        [self.red, self.green, self.blue]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReadingColors {
    pub paper: Rgb,
    pub ink: Rgb,
}

impl ReadingColors {
    pub const DARK: Self = Self {
        paper: Rgb::new(28, 28, 30),
        ink: Rgb::new(229, 229, 234),
    };
    pub const SEPIA: Self = Self {
        paper: Rgb::new(248, 241, 227),
        ink: Rgb::new(79, 50, 28),
    };

    pub(crate) fn darkens(&self) -> bool {
        lightness(self.paper) < lightness(self.ink)
    }
}

const VIVID_CHROMA: f32 = 0.2;
const VIVID_LIGHTNESS: f32 = 0.62;
const VIVID_SHARE: f32 = 0.55;
const LEVELS: usize = 33;
const STEP: usize = 256 / (LEVELS - 1);

pub(crate) struct Recoloring {
    colors: ReadingColors,
    grays: [[u8; 3]; 256],
    lattice: Vec<[i32; 3]>,
}

impl Recoloring {
    pub fn new(colors: ReadingColors) -> Self {
        let paper = colors.paper.channels().map(f32::from);
        let ink = colors.ink.channels().map(f32::from);
        let blend = |share: f32| {
            let mut mixed = [0.0; 3];
            for channel in 0..3 {
                mixed[channel] = ink[channel] + (paper[channel] - ink[channel]) * share;
            }
            mixed
        };
        let grays = std::array::from_fn(|level| {
            blend(level as f32 / 255.0).map(|value| value.round() as u8)
        });
        let mut lattice = Vec::with_capacity(LEVELS * LEVELS * LEVELS);
        for red in 0..LEVELS {
            for green in 0..LEVELS {
                for blue in 0..LEVELS {
                    let source =
                        [red, green, blue].map(|index| (index * STEP).min(255) as f32 / 255.0);
                    let target = recolor(source, colors.darkens(), |share| {
                        blend(share).map(|value| value / 255.0)
                    });
                    lattice.push(target.map(|value| (value * 255.0 * 16.0).round() as i32));
                }
            }
        }
        Self {
            colors,
            grays,
            lattice,
        }
    }

    pub fn colors(&self) -> ReadingColors {
        self.colors
    }

    pub fn paper(&self) -> [u8; 3] {
        self.grays[255]
    }

    pub fn map(&self, [red, green, blue]: [u8; 3]) -> [u8; 3] {
        if red == green && green == blue {
            return self.grays[usize::from(red)];
        }
        let cell = |value: u8| {
            let value = usize::from(value) + usize::from(value >> 7);
            let index = (value / STEP).min(LEVELS - 2);
            (index, (value - index * STEP) as i32)
        };
        let (r, r_rest) = cell(red);
        let (g, g_rest) = cell(green);
        let (b, b_rest) = cell(blue);
        let corner = |dr: usize, dg: usize, db: usize| {
            &self.lattice[((r + dr) * LEVELS + g + dg) * LEVELS + b + db]
        };
        let step = STEP as i32;
        let mut mapped = [0; 3];
        for (channel, target) in mapped.iter_mut().enumerate() {
            let along_blue = |dr: usize, dg: usize| {
                corner(dr, dg, 0)[channel] * (step - b_rest) + corner(dr, dg, 1)[channel] * b_rest
            };
            let along_green =
                |dr: usize| along_blue(dr, 0) * (step - g_rest) + along_blue(dr, 1) * g_rest;
            let sum = along_green(0) * (step - r_rest) + along_green(1) * r_rest;
            *target = ((sum / (step * step * step) + 8) >> 4).clamp(0, 255) as u8;
        }
        mapped
    }

    pub fn apply(&self, rgba: &mut [u8]) {
        let mut last_source = [255; 3];
        let mut last_target = self.paper();
        for pixel in rgba.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
            let source = [pixel[0], pixel[1], pixel[2]];
            if source != last_source {
                last_source = source;
                last_target = self.map(source);
            }
            [pixel[0], pixel[1], pixel[2]] = last_target;
        }
    }

    pub fn apply_except(&self, rgba: &mut [u8], kept: &[u8]) {
        let paper = self.paper().map(i32::from);
        let pixels = rgba.as_chunks_mut::<BYTES_PER_PIXEL>().0;
        for (pixel, kept) in pixels.iter_mut().zip(kept.as_chunks::<BYTES_PER_PIXEL>().0) {
            let source = [pixel[0], pixel[1], pixel[2]];
            let target = match kept[3] {
                0 => self.map(source),
                255 => source,
                share => {
                    let shining_through = 255 - i32::from(share);
                    std::array::from_fn(|channel| {
                        let removed = (255 - paper[channel]) * shining_through / 255;
                        (i32::from(source[channel]) - removed).clamp(0, 255) as u8
                    })
                }
            };
            [pixel[0], pixel[1], pixel[2]] = target;
        }
    }
}

fn recolor(
    source: [f32; 3],
    lift_vivid_colors: bool,
    gray_at: impl Fn(f32) -> [f32; 3],
) -> [f32; 3] {
    let [source_lightness, green_red, blue_yellow] = to_oklab(source);
    let gray_level = to_gamma(source_lightness.powi(3)).clamp(0.0, 1.0);
    let [mut lightness, base_green_red, base_blue_yellow] = to_oklab(gray_at(gray_level));
    if lift_vivid_colors {
        let vividness = (green_red.hypot(blue_yellow) / VIVID_CHROMA).min(1.0);
        lightness += (VIVID_LIGHTNESS - lightness).max(0.0) * vividness * VIVID_SHARE;
    }
    let with_chroma = |share: f32| {
        from_oklab([
            lightness,
            base_green_red + green_red * share,
            base_blue_yellow + blue_yellow * share,
        ])
    };
    let fits = |color: &[f32; 3]| {
        color
            .iter()
            .all(|channel| (-0.0005..=1.0005).contains(channel))
    };
    let full = with_chroma(1.0);
    if fits(&full) {
        return full.map(|channel| channel.clamp(0.0, 1.0));
    }
    let (mut inside, mut outside) = (0.0, 1.0);
    for _ in 0..12 {
        let middle = (inside + outside) / 2.0;
        if fits(&with_chroma(middle)) {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    with_chroma(inside).map(|channel| channel.clamp(0.0, 1.0))
}

pub(crate) fn lightness(color: Rgb) -> f32 {
    to_oklab(color.channels().map(|channel| f32::from(channel) / 255.0))[0]
}

pub(crate) fn to_oklab(color: [f32; 3]) -> [f32; 3] {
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

    fn hue(color: [u8; 3]) -> f32 {
        let [_, green_red, blue_yellow] = to_oklab(color.map(|value| f32::from(value) / 255.0));
        blue_yellow.atan2(green_red).to_degrees()
    }

    fn contrast_with_paper(recoloring: &Recoloring, color: [u8; 3]) -> f32 {
        let luminance = |color: [u8; 3]| {
            let [red, green, blue] = color.map(|value| to_linear(f32::from(value) / 255.0));
            0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05
        };
        luminance(color) / luminance(recoloring.paper())
    }

    #[test]
    fn paper_and_ink_are_exact() {
        for colors in [ReadingColors::DARK, ReadingColors::SEPIA] {
            let recoloring = Recoloring::new(colors);
            assert_eq!(recoloring.map([255; 3]), colors.paper.channels());
            assert_eq!(recoloring.map([0; 3]), colors.ink.channels());
        }
    }

    #[test]
    fn dark_mode_keeps_hues_and_makes_them_readable() {
        let recoloring = Recoloring::new(ReadingColors::DARK);
        for color in [
            [0, 0, 255],
            [200, 0, 0],
            [0, 110, 0],
            [120, 0, 140],
            [0, 90, 160],
        ] {
            let mapped = recoloring.map(color);
            let turned = (hue(mapped) - hue(color) + 540.0).rem_euclid(360.0) - 180.0;
            assert!(turned.abs() < 12.0, "{color:?} {mapped:?} {turned}");
            assert!(
                contrast_with_paper(&recoloring, mapped) > 4.0,
                "{color:?} {mapped:?}"
            );
        }
    }

    #[test]
    fn highlights_stay_visible_and_carry_light_text() {
        let recoloring = Recoloring::new(ReadingColors::DARK);
        let ink = contrast_with_paper(&recoloring, recoloring.map([0; 3]));
        for highlight in [[255, 255, 0], [0, 255, 255], [120, 255, 120]] {
            let against_paper = contrast_with_paper(&recoloring, recoloring.map(highlight));
            assert!(against_paper > 1.6, "{highlight:?} {against_paper}");
            assert!(
                ink / against_paper > 4.5,
                "{highlight:?} {}",
                ink / against_paper
            );
        }
    }

    #[test]
    fn neighbouring_colors_stay_neighbours() {
        let recoloring = Recoloring::new(ReadingColors::DARK);
        for level in 0..255u8 {
            let gray = recoloring.map([level; 3]);
            let tinted = recoloring.map([level, level, level + 1]);
            for channel in 0..3 {
                assert!(
                    gray[channel].abs_diff(tinted[channel]) <= 6,
                    "{level} {gray:?} {tinted:?}"
                );
            }
        }
    }

    #[test]
    fn kept_areas_are_untouched() {
        let recoloring = Recoloring::new(ReadingColors::DARK);
        let mut pixels = vec![255, 255, 255, 255, 90, 60, 30, 255];
        recoloring.apply_except(&mut pixels, &[0, 0, 0, 0, 255, 255, 255, 255]);
        assert_eq!(pixels, vec![28, 28, 30, 255, 90, 60, 30, 255]);
    }
}
