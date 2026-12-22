const DARKEST_SHARE: f32 = 0.03;
const PAPER_SHARE: f32 = 0.5;
const BRIGHTEST_SHARE: f32 = 0.97;
const WEAKEST_CONTRAST: f32 = 30.0;
const WASHED_OUT: f32 = 0.3;
const INK_SHARE: f32 = 0.35;
const RULED_ROW: f32 = 0.7;
const OUTER_ROWS: usize = 24;
const DENSE_ROWS: usize = 6;
const SHARE_IN_BODY: f32 = 0.55;

pub(crate) struct Ink {
    columns: Vec<u16>,
    rows: Vec<u32>,
}

struct Tones {
    dark: f32,
    paper: f32,
    bright: f32,
}

impl Tones {
    fn of(pixels: &[[f32; 3]]) -> Self {
        let mut counts = [0_usize; 256];
        for pixel in pixels {
            counts[brightness(pixel) as usize] += 1;
        }
        let at = |share: f32| {
            let mut left = (pixels.len() as f32 * share) as usize;
            let tone = counts.iter().position(|&count| {
                let is_reached = count > left;
                left = left.saturating_sub(count);
                is_reached
            });
            tone.unwrap_or(255) as f32
        };
        Self {
            dark: at(DARKEST_SHARE),
            paper: at(PAPER_SHARE),
            bright: at(BRIGHTEST_SHARE),
        }
    }

    fn is_dark_on_light(&self) -> bool {
        self.paper - self.dark >= self.bright - self.paper
    }

    fn contrast(&self) -> f32 {
        (self.paper - self.dark).max(self.bright - self.paper)
    }
}

fn brightness(pixel: &[f32; 3]) -> f32 {
    (pixel[0] * 0.3 + pixel[1] * 0.59 + pixel[2] * 0.11).clamp(0.0, 255.0)
}

pub(crate) fn separate_from_paper(pixels: &mut [[f32; 3]], width: usize) -> Ink {
    let tones = Tones::of(pixels);
    let height = pixels.len() / width.max(1);
    let mut ink = Ink {
        columns: vec![0; width],
        rows: vec![0; height],
    };
    if tones.contrast() < WEAKEST_CONTRAST {
        return ink;
    }
    let least = tones.contrast() * INK_SHARE;
    for (at, pixel) in pixels.iter().enumerate() {
        if (brightness(pixel) - tones.paper).abs() > least {
            ink.rows[at / width] += 1;
        }
    }
    let ruled: Vec<bool> = ink
        .rows
        .iter()
        .map(|&count| count as f32 > width as f32 * RULED_ROW)
        .collect();
    for (at, pixel) in pixels.iter().enumerate() {
        if !ruled[at / width] && (brightness(pixel) - tones.paper).abs() > least {
            ink.columns[at % width] += 1;
        }
    }
    for (count, is_ruled) in ink.rows.iter_mut().zip(ruled) {
        if is_ruled {
            *count = 0;
        }
    }
    if tones.is_dark_on_light() {
        wash_out(pixels, &tones);
    }
    ink
}

fn wash_out(pixels: &mut [[f32; 3]], tones: &Tones) {
    let white = tones.paper - (tones.paper - tones.dark) * WASHED_OUT;
    let range = (white - tones.dark).max(1.0);
    for pixel in pixels {
        let share = ((brightness(pixel) - tones.dark) / range).clamp(0.0, 1.0);
        for value in pixel {
            *value += (255.0 - *value) * share * share;
        }
    }
}

impl Ink {
    pub(crate) fn thinnest_near(&self, middle: f32, reach: f32) -> f32 {
        let last = self.columns.len().saturating_sub(1);
        let first = (middle - reach).max(0.0) as usize;
        let end = ((middle + reach) as usize).min(last);
        (first.min(end)..=end)
            .min_by(|&a, &b| {
                let distance = |x: usize| (x as f32 + 0.5 - middle).abs();
                self.at(a)
                    .cmp(&self.at(b))
                    .then(distance(a).total_cmp(&distance(b)))
            })
            .map_or(middle, |x| x as f32 + 0.5)
    }

    fn at(&self, column: usize) -> u16 {
        self.columns.get(column).copied().unwrap_or(0)
    }

    pub(crate) fn widest_gap(&self, from: f32, to: f32) -> Option<(f32, f32)> {
        let end = (to.max(0.0) as usize).min(self.columns.len());
        let start = (from.max(0.0) as usize).min(end);
        let least = self.columns[start..end].iter().min()?;
        let mut widest: Option<(usize, usize)> = None;
        let mut opened = None;
        for x in start..=end {
            let is_free = x < end && self.at(x) <= *least + 1;
            match (is_free, opened) {
                (true, None) => opened = Some(x),
                (false, Some(first)) => {
                    if widest.is_none_or(|(a, b)| x - first > b - a) {
                        widest = Some((first, x));
                    }
                    opened = None;
                }
                _ => {}
            }
        }
        widest.map(|(first, last)| (first as f32, last as f32))
    }

    pub(crate) fn edge_before(&self, column: f32, reach: f32) -> f32 {
        let first = (column - reach).max(0.0) as usize;
        let inked = (first..column.max(0.0) as usize).find(|&x| self.at(x) > 0);
        inked.map_or(column, |x| x as f32)
    }

    pub(crate) fn edge_after(&self, column: f32, reach: f32) -> f32 {
        let end = ((column + reach) as usize).min(self.columns.len());
        let inked = (column.max(0.0) as usize..end)
            .rev()
            .find(|&x| self.at(x) > 0);
        inked.map_or(column, |x| x as f32 + 1.0)
    }

    pub(crate) fn body(&self) -> Option<(f32, f32)> {
        let mut counts = self.rows.clone();
        counts.sort_unstable();
        let dense = counts.get(counts.len().checked_sub(DENSE_ROWS)?).copied()?;
        let least = ((dense as f32 * SHARE_IN_BODY) as u32).max(1);
        let is_dense = |&count: &u32| count >= least;
        let top = self.rows.iter().position(is_dense)?;
        let bottom = self.rows.iter().rposition(is_dense)? + 1;
        let part = |outside: usize, inside: usize| {
            let (outside, inside) = (self.rows[outside] as f32, self.rows[inside] as f32);
            (outside / inside.max(1.0)).min(1.0)
        };
        let above = if top > 0 { part(top - 1, top) } else { 0.0 };
        let below = if bottom < self.rows.len() {
            part(bottom, bottom - 1)
        } else {
            0.0
        };
        Some((top as f32 - above, bottom as f32 + below))
    }

    pub(crate) fn vertical_extent(&self) -> Option<(f32, f32)> {
        let margin = self.rows.len() / OUTER_ROWS;
        let inner = margin..self.rows.len().saturating_sub(margin);
        let least = (self.columns.len() as u32 / 100).max(1);
        let is_inked = |&row: &usize| self.rows[row] > least;
        let top = inner.clone().find(is_inked)?;
        let bottom = inner.rev().find(is_inked)?;
        Some((top as f32, bottom as f32 + 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEIGHT: usize = 48;

    fn drawn(width: usize, tone: impl Fn(usize, usize) -> f32) -> Vec<[f32; 3]> {
        (0..width * HEIGHT)
            .map(|at| [tone(at % width, at / width); 3])
            .collect()
    }

    fn two_words(x: usize, y: usize) -> bool {
        (10..38).contains(&y) && ((8..30).contains(&x) || (60..90).contains(&x))
    }

    #[test]
    fn pale_grid_lines_disappear_and_ink_stays() {
        let mut pixels = drawn(100, |x, y| match (x, y) {
            _ if two_words(x, y) => 20.0,
            (45, _) | (_, 24) => 200.0,
            _ => 250.0,
        });
        let ink = separate_from_paper(&mut pixels, 100);
        assert!(
            pixels[24 * 100 + 45][0] > 252.0,
            "{:?}",
            pixels[24 * 100 + 45]
        );
        assert!(pixels[24 * 100 + 20][0] < 25.0);
        let gap = ink.widest_gap(20.0, 75.0);
        assert_eq!(gap, Some((30.0, 60.0)));
        assert_eq!(ink.vertical_extent(), Some((10.0, 38.0)));
        assert_eq!(ink.edge_before(20.0, 40.0), 8.0);
        assert_eq!(ink.edge_after(70.0, 40.0), 90.0);
    }

    #[test]
    fn an_underline_does_not_count_as_ink() {
        let mut pixels = drawn(100, |x, y| {
            if two_words(x, y) || (41..43).contains(&y) {
                0.0
            } else {
                255.0
            }
        });
        let ink = separate_from_paper(&mut pixels, 100);
        assert_eq!(ink.vertical_extent(), Some((10.0, 38.0)));
        assert_eq!(ink.widest_gap(20.0, 75.0), Some((30.0, 60.0)));
        assert!((ink.thinnest_near(28.0, 10.0) - 30.5).abs() < 0.01);
    }

    #[test]
    fn light_writing_on_dark_ground_is_left_alone() {
        let mut pixels = drawn(100, |x, y| if two_words(x, y) { 240.0 } else { 20.0 });
        let before = pixels.clone();
        let ink = separate_from_paper(&mut pixels, 100);
        assert_eq!(pixels, before);
        assert_eq!(ink.vertical_extent(), Some((10.0, 38.0)));
    }

    #[test]
    fn an_even_area_holds_no_ink() {
        let mut pixels = drawn(40, |_, _| 128.0);
        let ink = separate_from_paper(&mut pixels, 40);
        assert_eq!(ink.vertical_extent(), None);
        assert_eq!(ink.edge_before(20.0, 10.0), 20.0);
    }
}
