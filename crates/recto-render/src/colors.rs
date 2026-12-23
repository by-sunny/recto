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

    pub fn recolored(&self, color: Rgb) -> Rgb {
        if color.red == color.green && color.green == color.blue {
            let [red, green, blue] = self.gray(f32::from(color.red) / 255.0).map(to_level);
            return Rgb { red, green, blue };
        }
        let source = color.channels().map(|channel| f32::from(channel) / 255.0);
        let [red, green, blue] = Palette::new(*self).recolor(source).map(to_level);
        Rgb { red, green, blue }
    }

    pub(crate) fn darkens(&self) -> bool {
        lightness(self.paper) < lightness(self.ink)
    }

    fn gray(&self, share: f32) -> [f32; 3] {
        let (paper, ink) = (self.paper.channels(), self.ink.channels());
        std::array::from_fn(|channel| {
            let (paper, ink) = (f32::from(paper[channel]), f32::from(ink[channel]));
            (ink + (paper - ink) * share) / 255.0
        })
    }
}

fn to_level(value: f32) -> u8 {
    (value * 255.0).round() as u8
}

const VIVID_CHROMA: f32 = 0.2;
const VIVID_LIGHTNESS: f32 = 0.62;
const VIVID_SHARE: f32 = 0.55;
const COLORED_CHROMA: f32 = 0.05;
const CONTRAST_OF_AREAS: f32 = 1.7;
const CONTRAST_OF_TEXT: f32 = 3.0;
const READABLE_CONTRAST: f32 = 4.6;
const FLARE: f32 = 0.05;
const SEARCH_STEPS: usize = 12;
const LEVELS: usize = 33;
const STEP: usize = 256 / (LEVELS - 1);
const FRACTION: f32 = 16.0;

struct Palette {
    colors: ReadingColors,
    darkens: bool,
    paper_luminance: f32,
}

impl Palette {
    fn new(colors: ReadingColors) -> Self {
        Self {
            colors,
            darkens: colors.darkens(),
            paper_luminance: luminance(colors.gray(1.0).map(to_linear)),
        }
    }

    fn recolor(&self, source: [f32; 3]) -> [f32; 3] {
        let source = source.map(to_linear);
        let [source_lightness, green_red, blue_yellow] = linear_to_oklab(source);
        let gray_level = to_gamma(source_lightness.powi(3)).clamp(0.0, 1.0);
        let [mut lightness, base_green_red, base_blue_yellow] =
            to_oklab(self.colors.gray(gray_level));
        let chroma = green_red.hypot(blue_yellow);
        let shade = |lightness: f32| {
            most_vivid(|share| {
                oklab_to_linear([
                    lightness,
                    base_green_red + green_red * share,
                    base_blue_yellow + blue_yellow * share,
                ])
            })
        };
        if !self.darkens {
            return finished(shade(lightness));
        }
        let vividness = (chroma / VIVID_CHROMA).min(1.0);
        lightness += (VIVID_LIGHTNESS - lightness).max(0.0) * vividness * VIVID_SHARE;
        let color = shade(lightness);
        let wanted = self.paper_luminance * wanted_contrast(luminance(source), chroma);
        if luminance(color) >= wanted {
            return finished(color);
        }
        let (mut too_dark, mut readable) = (lightness, 1.0);
        for _ in 0..SEARCH_STEPS {
            let middle = (too_dark + readable) / 2.0;
            if luminance(shade(middle)) < wanted {
                too_dark = middle;
            } else {
                readable = middle;
            }
        }
        finished(shade(readable))
    }
}

fn wanted_contrast(luminance_on_white: f32, chroma: f32) -> f32 {
    let on_white = (1.0 + FLARE) / luminance_on_white;
    let likeness_to_text =
        ((on_white - CONTRAST_OF_AREAS) / (CONTRAST_OF_TEXT - CONTRAST_OF_AREAS)).clamp(0.0, 1.0);
    let likeness_to_text = likeness_to_text * likeness_to_text * (3.0 - 2.0 * likeness_to_text);
    let colorfulness = (chroma / COLORED_CHROMA).min(1.0);
    1.0 + (READABLE_CONTRAST - 1.0) * likeness_to_text * colorfulness
}

fn most_vivid(with_chroma: impl Fn(f32) -> [f32; 3]) -> [f32; 3] {
    let full = with_chroma(1.0);
    if is_displayable(&full) {
        return full;
    }
    let (mut inside, mut outside) = (0.0, 1.0);
    for _ in 0..SEARCH_STEPS {
        let middle = (inside + outside) / 2.0;
        if is_displayable(&with_chroma(middle)) {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    with_chroma(inside)
}

fn is_displayable(linear: &[f32; 3]) -> bool {
    linear
        .iter()
        .all(|channel| (-0.000_04..=1.001_1).contains(channel))
}

fn finished(linear: [f32; 3]) -> [f32; 3] {
    linear.map(|channel| to_gamma(channel).clamp(0.0, 1.0))
}

fn luminance([red, green, blue]: [f32; 3]) -> f32 {
    0.2126 * red + 0.7152 * green + 0.0722 * blue + FLARE
}

type Node = [u16; 3];

const UNKNOWN: Node = [0; 3];

pub(crate) struct Recoloring {
    palette: Palette,
    grays: [[u8; 3]; 256],
    lattice: Vec<Node>,
}

impl Recoloring {
    pub fn new(colors: ReadingColors) -> Self {
        Self {
            palette: Palette::new(colors),
            grays: std::array::from_fn(|level| colors.gray(level as f32 / 255.0).map(to_level)),
            lattice: vec![UNKNOWN; LEVELS * LEVELS * LEVELS],
        }
    }

    pub fn colors(&self) -> ReadingColors {
        self.palette.colors
    }

    pub fn paper(&self) -> [u8; 3] {
        self.grays[255]
    }

    fn node(&mut self, [red, green, blue]: [usize; 3]) -> [i32; 3] {
        let place = (red * LEVELS + green) * LEVELS + blue;
        if self.lattice[place] == UNKNOWN {
            let source = [red, green, blue].map(|index| (index * STEP).min(255) as f32 / 255.0);
            let target = self.palette.recolor(source);
            self.lattice[place] = target.map(|value| (value * 255.0 * FRACTION).round() as u16 + 1);
        }
        self.lattice[place].map(|value| i32::from(value) - 1)
    }

    pub fn map(&mut self, [red, green, blue]: [u8; 3]) -> [u8; 3] {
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
        let step = STEP as i32;
        let mut sums = [0; 3];
        for (dr, r_share) in [step - r_rest, r_rest].into_iter().enumerate() {
            for (dg, g_share) in [step - g_rest, g_rest].into_iter().enumerate() {
                for (db, b_share) in [step - b_rest, b_rest].into_iter().enumerate() {
                    let share = r_share * g_share * b_share;
                    if share > 0 {
                        let node = self.node([r + dr, g + dg, b + db]);
                        for (sum, value) in sums.iter_mut().zip(node) {
                            *sum += value * share;
                        }
                    }
                }
            }
        }
        sums.map(|sum| ((sum / (step * step * step) + 8) >> 4).clamp(0, 255) as u8)
    }

    pub fn apply(&mut self, rgba: &mut [u8]) {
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

    pub fn apply_except(&mut self, rgba: &mut [u8], kept: &[u8]) {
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

pub(crate) fn lightness(color: Rgb) -> f32 {
    to_oklab(color.channels().map(|channel| f32::from(channel) / 255.0))[0]
}

pub(crate) fn to_oklab(color: [f32; 3]) -> [f32; 3] {
    linear_to_oklab(color.map(to_linear))
}

fn linear_to_oklab([red, green, blue]: [f32; 3]) -> [f32; 3] {
    let long = (0.412_221_46 * red + 0.536_332_55 * green + 0.051_445_995 * blue).cbrt();
    let medium = (0.211_903_5 * red + 0.680_699_5 * green + 0.107_396_96 * blue).cbrt();
    let short = (0.088_302_46 * red + 0.281_718_85 * green + 0.629_978_7 * blue).cbrt();
    [
        0.210_454_26 * long + 0.793_617_8 * medium - 0.004_072_047 * short,
        1.977_998_5 * long - 2.428_592_2 * medium + 0.450_593_7 * short,
        0.025_904_037 * long + 0.782_771_77 * medium - 0.808_675_77 * short,
    ]
}

fn oklab_to_linear([lightness, green_red, blue_yellow]: [f32; 3]) -> [f32; 3] {
    let long = (lightness + 0.396_337_78 * green_red + 0.215_803_76 * blue_yellow).powi(3);
    let medium = (lightness - 0.105_561_346 * green_red - 0.063_854_17 * blue_yellow).powi(3);
    let short = (lightness - 0.089_484_18 * green_red - 1.291_485_5 * blue_yellow).powi(3);
    [
        4.076_741_7 * long - 3.307_711_6 * medium + 0.230_969_94 * short,
        -1.268_438 * long + 2.609_757_4 * medium - 0.341_319_4 * short,
        -0.004_196_086_3 * long - 0.703_418_6 * medium + 1.707_614_7 * short,
    ]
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

    fn luminance_of(color: [u8; 3]) -> f32 {
        luminance(color.map(|value| to_linear(f32::from(value) / 255.0)))
    }

    fn contrast_with_paper(recoloring: &Recoloring, color: [u8; 3]) -> f32 {
        luminance_of(color) / luminance_of(recoloring.paper())
    }

    fn text_colors() -> impl Iterator<Item = [u8; 3]> {
        let levels = || (0..=255u8).step_by(15);
        levels()
            .flat_map(move |red| {
                levels().flat_map(move |green| levels().map(move |blue| [red, green, blue]))
            })
            .filter(|color| 1.05 / luminance_of(*color) >= CONTRAST_OF_TEXT)
            .filter(|color| {
                let [_, green_red, blue_yellow] =
                    to_oklab(color.map(|value| f32::from(value) / 255.0));
                green_red.hypot(blue_yellow) >= COLORED_CHROMA
            })
    }

    #[test]
    fn text_of_every_hue_is_readable_on_dark_paper() {
        let mut recoloring = Recoloring::new(ReadingColors::DARK);
        let mut count = 0;
        for color in text_colors() {
            let mapped = recoloring.map(color);
            let contrast = contrast_with_paper(&recoloring, mapped);
            assert!(contrast >= 4.5, "{color:?} {mapped:?} {contrast}");
            count += 1;
        }
        assert!(count > 1_500, "{count}");
    }

    #[test]
    fn single_colors_and_pages_are_recolored_alike() {
        for colors in [ReadingColors::DARK, ReadingColors::SEPIA] {
            let mut recoloring = Recoloring::new(colors);
            for color in text_colors().chain([[255; 3], [0; 3], [120; 3], [255, 226, 122]]) {
                let Rgb { red, green, blue } =
                    colors.recolored(Rgb::new(color[0], color[1], color[2]));
                let on_page = recoloring.map(color);
                for (single, on_page) in [red, green, blue].into_iter().zip(on_page) {
                    assert!(
                        single.abs_diff(on_page) <= 12,
                        "{color:?} {single} {on_page}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_page_in_black_and_white_prepares_no_colors() {
        let mut recoloring = Recoloring::new(ReadingColors::DARK);
        let mut page: Vec<u8> = (0..=255)
            .flat_map(|level| [level, level, level, 255])
            .collect();
        recoloring.apply(&mut page);
        let known = |recoloring: &Recoloring| {
            recoloring
                .lattice
                .iter()
                .filter(|node| **node != UNKNOWN)
                .count()
        };
        assert_eq!(known(&recoloring), 0);
        recoloring.apply(&mut [200, 10, 20, 255]);
        assert!((1..=8).contains(&known(&recoloring)));
    }

    #[test]
    fn paper_and_ink_are_exact() {
        for colors in [ReadingColors::DARK, ReadingColors::SEPIA] {
            let mut recoloring = Recoloring::new(colors);
            assert_eq!(recoloring.map([255; 3]), colors.paper.channels());
            assert_eq!(recoloring.map([0; 3]), colors.ink.channels());
        }
    }

    #[test]
    fn dark_mode_keeps_hues_and_makes_them_readable() {
        let mut recoloring = Recoloring::new(ReadingColors::DARK);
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
        let mut recoloring = Recoloring::new(ReadingColors::DARK);
        let black = recoloring.map([0; 3]);
        let ink = contrast_with_paper(&recoloring, black);
        for highlight in [[255, 255, 0], [0, 255, 255], [120, 255, 120]] {
            let mapped = recoloring.map(highlight);
            let against_paper = contrast_with_paper(&recoloring, mapped);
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
        let mut recoloring = Recoloring::new(ReadingColors::DARK);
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
        let mut recoloring = Recoloring::new(ReadingColors::DARK);
        let mut pixels = vec![255, 255, 255, 255, 90, 60, 30, 255];
        recoloring.apply_except(&mut pixels, &[0, 0, 0, 0, 255, 255, 255, 255]);
        assert_eq!(pixels, vec![28, 28, 30, 255, 90, 60, 30, 255]);
    }
}
