use crate::motion::{Beat, Spring};
use crate::session::Picture;
use gpui::{Bounds, Corners, Pixels, Point, RenderImage, Rgba, Window, point, px, size};
use image::{Frame, RgbaImage};
use std::ops::Range;
use std::sync::Arc;

const RESPONSE: f32 = 0.42;
const LANDING_RESPONSE: f32 = 0.2;
const DEGREES: f32 = 0.05;
const PIXELS_PER_FRAME: f32 = 340_000.0;
const FRACTION: i64 = 1 << 16;
const BANDS: usize = 10;

struct Flat {
    page: usize,
    columns: usize,
    rows: usize,
    pixels: Vec<u32>,
    border: [u8; 4],
}

#[derive(Clone)]
pub struct Band {
    pub seen: Bounds<Pixels>,
    pub whole: Bounds<Pixels>,
    pub picture: Picture,
}

type Pictures = Vec<(Bounds<Pixels>, Picture)>;

pub struct Unturned {
    view: Bounds<Pixels>,
    paper: Rgba,
    pages: Vec<(usize, Bounds<Pixels>, Pictures)>,
}

impl Unturned {
    pub fn new(view: Bounds<Pixels>, paper: Rgba) -> Self {
        Self {
            view,
            paper,
            pages: Vec::new(),
        }
    }

    pub fn add(&mut self, page: usize, whole: Bounds<Pixels>, pictures: Pictures) {
        self.pages.push((page, whole, pictures));
    }

    fn density(&self) -> f32 {
        let area = |bounds: Bounds<Pixels>| {
            (bounds.size.width.as_f32() * bounds.size.height.as_f32()).max(0.0)
        };
        let seen: f32 = self
            .pages
            .iter()
            .map(|(_, whole, _)| area(whole.intersect(&self.view)))
            .sum();
        (PIXELS_PER_FRAME / seen.max(1.0)).sqrt().min(1.0)
    }

    pub fn flattened(self) -> Whirl {
        let density = self.density();
        let flats = self
            .pages
            .iter()
            .filter_map(|(page, whole, pictures)| {
                Flat::of(*page, *whole, density, self.paper, pictures)
            })
            .collect();
        Whirl {
            angle: Spring::with_tolerance(0.0, RESPONSE, DEGREES),
            density,
            flats,
        }
    }
}

pub struct Whirl {
    angle: Spring,
    density: f32,
    flats: Vec<Flat>,
}

fn bytes_of(color: Rgba) -> [u8; 4] {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    [byte(color.b), byte(color.g), byte(color.r), 255]
}

impl Flat {
    fn of(
        page: usize,
        whole: Bounds<Pixels>,
        density: f32,
        paper: Rgba,
        pictures: &[(Bounds<Pixels>, Picture)],
    ) -> Option<Self> {
        let (width, height) = (whole.size.width.as_f32(), whole.size.height.as_f32());
        if width < 1.0 || height < 1.0 {
            return None;
        }
        let scale = density.min((4.0 * PIXELS_PER_FRAME / (width * height)).sqrt());
        let columns = ((width * scale).round() as usize).max(1);
        let rows = ((height * scale).round() as usize).max(1);
        let mut pixels = vec![bytes_of(paper); columns * rows];
        let (across, down) = (columns as f32 / width, rows as f32 / height);
        for (place, picture) in pictures {
            let left = (place.left() - whole.left()).as_f32() * across;
            let top = (place.top() - whole.top()).as_f32() * down;
            let right = (place.right() - whole.left()).as_f32() * across;
            let bottom = (place.bottom() - whole.top()).as_f32() * down;
            let from = picture.size(0);
            let from_columns = usize::try_from(from.width.0).unwrap_or(0);
            let from_rows = usize::try_from(from.height.0).unwrap_or(0);
            let (bytes, _) = picture.as_bytes(0).unwrap_or_default().as_chunks::<4>();
            let is_whole = from_columns > 0 && bytes.len() >= from_columns * from_rows;
            if right <= left || bottom <= top || left >= columns as f32 || !is_whole {
                continue;
            }
            let step_x = from_columns as f32 / (right - left);
            let step_y = from_rows as f32 / (bottom - top);
            let columns_seen =
                left.max(0.0).round() as usize..(right.round() as usize).min(columns);
            let near = |at: f32, start: f32, step: f32, last: usize| {
                (((at - start) * step).max(0.0) as usize).min(last)
            };
            let (last_column, last_row) =
                (from_columns.saturating_sub(1), from_rows.saturating_sub(1));
            let halves: Vec<[usize; 2]> = columns_seen
                .clone()
                .map(|column| {
                    [0.25, 0.75].map(|part| near(column as f32 + part, left, step_x, last_column))
                })
                .collect();
            for row in top.max(0.0).round() as usize..(bottom.round() as usize).min(rows) {
                let lines = [0.25, 0.75]
                    .map(|part| near(row as f32 + part, top, step_y, last_row) * from_columns);
                let line = &mut pixels[row * columns + columns_seen.start..][..halves.len()];
                for (pixel, places) in line.iter_mut().zip(&halves) {
                    let samples = [
                        bytes[lines[0] + places[0]],
                        bytes[lines[0] + places[1]],
                        bytes[lines[1] + places[0]],
                        bytes[lines[1] + places[1]],
                    ];
                    *pixel = std::array::from_fn(|channel| {
                        let sum: u16 = samples
                            .iter()
                            .map(|sample| u16::from(sample[channel]))
                            .sum();
                        (sum / 4) as u8
                    });
                }
            }
        }
        let stride = columns + 2;
        let [blue, green, red, _] = bytes_of(paper);
        let border = [blue, green, red, 0];
        let mut bordered = vec![u32::from_ne_bytes(border); stride * (rows + 2)];
        for (row, line) in pixels.chunks_exact(columns).enumerate() {
            let start = (row + 1) * stride + 1;
            for (to, from) in bordered[start..start + columns].iter_mut().zip(line) {
                *to = u32::from_ne_bytes(*from);
            }
        }
        Some(Self {
            page,
            columns,
            rows,
            pixels: bordered,
            border,
        })
    }

    fn turned(
        &self,
        center: (f32, f32),
        across: f32,
        (angle, density): (f32, f32),
        view: Bounds<Pixels>,
    ) -> Vec<Band> {
        let down = across * self.rows as f32 / self.columns as f32;
        let (sine, cosine) = angle.to_radians().sin_cos();
        let half_width = (across * cosine.abs() + down * sine.abs()) / 2.0 + 1.0;
        let half_height = (across * sine.abs() + down * cosine.abs()) / 2.0 + 1.0;
        let area = Bounds {
            origin: point(px(center.0 - half_width), px(center.1 - half_height)),
            size: size(px(half_width * 2.0), px(half_height * 2.0)),
        }
        .intersect(&view);
        let (width, height) = (area.size.width.as_f32(), area.size.height.as_f32());
        if width < 1.0 || height < 1.0 {
            return Vec::new();
        }
        let columns = ((width * density).ceil() as usize).max(1);
        let rows = ((height * density).ceil() as usize).max(1);
        let (cell_x, cell_y) = (width / columns as f32, height / rows as f32);
        let per_flat = self.columns as f32 / across;
        let step = (
            fixed(cosine * cell_x * per_flat),
            fixed(-sine * cell_x * per_flat),
        );
        let lines: Vec<Line> = (0..rows + 2)
            .map(|row| {
                let dx = area.left().as_f32() - 0.5 * cell_x - center.0;
                let dy = area.top().as_f32() + (row as f32 - 0.5) * cell_y - center.1;
                let x = (dx * cosine + dy * sine) * per_flat + self.columns as f32 / 2.0 + 0.5;
                let y = (dy * cosine - dx * sine) * per_flat + self.rows as f32 / 2.0 + 0.5;
                self.line((fixed(x), fixed(y)), step, columns + 2)
            })
            .collect();
        let height_of_band = rows.div_ceil(BANDS);
        let starts: Vec<_> = (0..rows).step_by(height_of_band).collect();
        let place = |first: usize| {
            let end = (first + height_of_band).min(rows);
            let band = &lines[first..end + 2];
            let from = band.iter().filter_map(Line::start).min()?.max(1) - 1;
            let to = band.iter().map(|line| line.seen.end).max()? + 1;
            let to = to.min(columns + 2);
            let picture = self.band(band, from..to)?;
            let at = |column: usize, row: usize| {
                let x = px((column as f32 - 1.0) * cell_x);
                area.origin + point(x, px((row as f32 - 1.0) * cell_y))
            };
            Some(Band {
                seen: Bounds::from_corners(
                    at((from + 1).min(to), first + 1),
                    at((to - 1).max(from), end + 1),
                ),
                whole: Bounds::from_corners(at(from, first), at(to, end + 2)),
                picture,
            })
        };
        let (upper, lower) = starts.split_at(starts.len() / 2);
        let place_all =
            |starts: &[usize]| starts.iter().filter_map(|first| place(*first)).collect();
        std::thread::scope(|scope| {
            let helper = scope.spawn(|| -> Vec<_> { place_all(upper) });
            let own: Vec<_> = place_all(lower);
            let mut placed = helper.join().unwrap_or_default();
            placed.extend(own);
            placed
        })
    }

    fn line(&self, start: (i64, i64), step: (i64, i64), columns: usize) -> Line {
        let across = inside(start.0, step.0, self.columns, columns);
        let down = inside(start.1, step.1, self.rows, columns);
        Line {
            start,
            step,
            seen: across.start.max(down.start)..across.end.min(down.end),
        }
    }

    fn band(&self, lines: &[Line], columns: Range<usize>) -> Option<Picture> {
        let count = Some(columns.len()).filter(|count| *count > 0)?;
        let mut bytes = self.border.repeat(count * lines.len());
        let (pixels, _) = bytes.as_chunks_mut::<4>();
        for (line, row) in lines.iter().zip(pixels.chunks_exact_mut(count)) {
            if !line.seen.is_empty() {
                let from = line.seen.start - columns.start;
                self.fill(line, &mut row[from..from + line.seen.len()]);
            }
        }
        let (width, height) = (u32::try_from(count).ok()?, u32::try_from(lines.len()).ok()?);
        let buffer = RgbaImage::from_raw(width, height, bytes)?;
        Some(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
    }

    fn fill(&self, line: &Line, row: &mut [[u8; 4]]) {
        let stride = self.columns + 2;
        let skipped = line.seen.start as i64;
        let (mut x, mut y) = (
            line.start.0 + line.step.0 * skipped,
            line.start.1 + line.step.1 * skipped,
        );
        for pixel in row {
            let at = (y >> 16) as usize * stride + (x >> 16) as usize;
            let (along, below) = ((x & 0xffff) as u32 >> 8, (y & 0xffff) as u32 >> 8);
            let upper = &self.pixels[at..at + 2];
            let lower = &self.pixels[at + stride..at + stride + 2];
            let blended = mixed(
                mixed(upper[0], upper[1], along),
                mixed(lower[0], lower[1], along),
                below,
            );
            *pixel = blended.to_ne_bytes();
            x += line.step.0;
            y += line.step.1;
        }
    }
}

struct Line {
    start: (i64, i64),
    step: (i64, i64),
    seen: Range<usize>,
}

impl Line {
    fn start(&self) -> Option<usize> {
        (!self.seen.is_empty()).then_some(self.seen.start)
    }
}

fn fixed(value: f32) -> i64 {
    (f64::from(value) * FRACTION as f64) as i64
}

fn inside(start: i64, step: i64, cells: usize, count: usize) -> Range<usize> {
    let limit = (cells as i64 + 1) << 16;
    let (from, to) = match step {
        0 if (0..limit).contains(&start) => (0, count as i64),
        0 => (0, 0),
        1.. => (
            (-start).div_euclid(step) + 1,
            (limit - 1 - start).div_euclid(step) + 1,
        ),
        _ => (
            (start - limit).div_euclid(-step) + 1,
            start.div_euclid(-step) + 1,
        ),
    };
    let within = |value: i64| value.clamp(0, count as i64) as usize;
    within(from)..within(to)
}

fn mixed(one: u32, other: u32, share: u32) -> u32 {
    const EVEN: u32 = 0x00ff_00ff;
    let rest = 256 - share;
    let low = (((one & EVEN) * rest + (other & EVEN) * share) >> 8) & EVEN;
    let high = (((one >> 8) & EVEN) * rest + ((other >> 8) & EVEN) * share) & !EVEN;
    low | high
}

impl Whirl {
    pub fn go_on(&mut self, to_the_right: bool) {
        let quarter = if to_the_right { 90.0 } else { -90.0 };
        self.angle.aim(self.angle.target() + quarter);
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        self.angle.advance(beat);
        self.angle.is_moving()
    }

    pub fn concerns(&self, page: usize) -> bool {
        self.flats.iter().any(|flat| flat.page == page)
    }

    pub fn pictures_of(
        &self,
        page: usize,
        shown: Bounds<Pixels>,
        view: Bounds<Pixels>,
    ) -> Vec<Band> {
        let Some(flat) = self.flats.iter().find(|flat| flat.page == page) else {
            return Vec::new();
        };
        let lies = (self.angle.target() / 90.0).round() as i64 % 2 != 0;
        let across = if lies {
            shown.size.height
        } else {
            shown.size.width
        };
        let center = shown.center();
        flat.turned(
            (center.x.as_f32(), center.y.as_f32()),
            across.as_f32().max(1.0),
            (self.angle.value(), self.density),
            view,
        )
    }
}

struct LastSight {
    page: usize,
    center: Point<Pixels>,
    bands: Vec<Band>,
}

pub struct Landing {
    share: Spring,
    sights: Vec<LastSight>,
}

impl Default for Landing {
    fn default() -> Self {
        Self {
            share: Spring::share(0.0, LANDING_RESPONSE),
            sights: Vec::new(),
        }
    }
}

impl Landing {
    pub fn keep(&mut self, page: usize, center: Point<Pixels>, bands: &[Band]) {
        self.sights.push(LastSight {
            page,
            center,
            bands: bands.to_vec(),
        });
    }

    pub fn begin(&mut self) {
        self.share.jump(1.0);
        self.share.aim(0.0);
    }

    pub fn stop(&mut self) {
        self.share.jump(0.0);
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        self.share.advance(beat)
    }

    pub fn share(&self) -> f32 {
        self.share.value().clamp(0.0, 1.0)
    }

    pub fn share_of(&self, page: usize) -> f32 {
        if self.sights.iter().any(|sight| sight.page == page) {
            self.share()
        } else {
            0.0
        }
    }

    pub fn take_unused(&mut self) -> Vec<Picture> {
        if self.share.is_moving() {
            return Vec::new();
        }
        self.sights
            .drain(..)
            .flat_map(|sight| sight.bands)
            .map(|band| band.picture)
            .collect()
    }

    pub fn bands_at(&self, page: usize, center: Point<Pixels>) -> Vec<Band> {
        let moved = |sight: &LastSight, bounds: Bounds<Pixels>| Bounds {
            origin: bounds.origin + (center - sight.center),
            size: bounds.size,
        };
        self.sights
            .iter()
            .filter(|sight| sight.page == page)
            .flat_map(|sight| {
                sight.bands.iter().map(|band| Band {
                    seen: moved(sight, band.seen),
                    whole: moved(sight, band.whole),
                    picture: band.picture.clone(),
                })
            })
            .collect()
    }
}

pub fn paint_bands(bands: &[Band], window: &mut Window) {
    for band in bands {
        let picture = band.picture.clone();
        let square = Corners::default();
        let _ = window.paint_image(band.seen, band.whole, square, picture, 0, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(width), px(height)),
        }
    }

    fn half_red(width: u32, height: u32) -> Picture {
        let buffer = RgbaImage::from_fn(width, height, |x, _| {
            image::Rgba(if x < width / 2 {
                [0, 0, 255, 255]
            } else {
                [255, 255, 255, 255]
            })
        });
        Arc::new(RenderImage::new(vec![Frame::new(buffer)]))
    }

    fn pixel(bands: &[Band], x: f32, y: f32) -> Option<[u8; 4]> {
        let spot = point(px(x), px(y));
        let band = bands.iter().find(|band| band.seen.contains(&spot))?;
        let size = band.picture.size(0);
        let share =
            |at: Pixels, start: Pixels, length: Pixels| (at - start).as_f32() / length.as_f32();
        let whole = band.whole;
        let column = share(spot.x, whole.left(), whole.size.width) * size.width.0 as f32;
        let row = share(spot.y, whole.top(), whole.size.height) * size.height.0 as f32;
        let (pixels, _) = band.picture.as_bytes(0)?.as_chunks::<4>();
        pixels
            .get(row as usize * size.width.0 as usize + column as usize)
            .copied()
            .filter(|pixel| pixel[3] > 0)
    }

    const RED: Option<[u8; 4]> = Some([0, 0, 255, 255]);
    const WHITE: Option<[u8; 4]> = Some([255, 255, 255, 255]);

    #[test]
    fn a_page_turns_around_its_middle() {
        let whole = area(100.0, 50.0, 60.0, 80.0);
        let pictures = [(whole, half_red(60, 80))];
        let flat = Flat::of(0, whole, 1.0, gpui::rgb(0xffffff), &pictures).expect("a flat");
        let view = area(0.0, 0.0, 400.0, 400.0);
        let at = |angle: f32| flat.turned((130.0, 90.0), 60.0, (angle, 1.0), view);
        let upright = at(0.0);
        assert_eq!(pixel(&upright, 110.0, 90.0), RED);
        assert_eq!(pixel(&upright, 150.0, 60.0), WHITE);
        assert_eq!(pixel(&upright, 165.0, 90.0), None);
        let turned = at(90.0);
        assert_eq!(pixel(&turned, 130.0, 70.0), RED);
        assert_eq!(pixel(&turned, 160.0, 110.0), WHITE);
        assert_eq!(pixel(&turned, 130.0, 125.0), None);
        let slanted = at(45.0);
        assert_eq!(pixel(&slanted, 122.0, 82.0), RED);
        let outside = pixel(&slanted, 85.0, 45.0);
        assert_eq!(outside, None);
    }

    #[test]
    fn only_places_on_the_page_are_read() {
        for step in [-70_000, -65_536, -3, 0, 1, 40_000, 65_536, 90_000] {
            for start in [
                -900_000, -1, 0, 1, 65_535, 300_000, 655_359, 655_360, 900_000,
            ] {
                let found = inside(start, step, 9, 40);
                for index in 0..40 {
                    let place = start + step * index as i64;
                    let is_on_page = (0..10 << 16).contains(&place);
                    let is_found = found.contains(&index);
                    let is_at_the_border = place == 0 || place == 10 << 16;
                    assert!(
                        is_found == is_on_page || is_at_the_border && !is_found,
                        "{start} {step} {index}"
                    );
                }
            }
        }
    }

    #[test]
    fn nothing_is_drawn_outside_of_the_view() {
        let whole = area(0.0, 0.0, 600.0, 800.0);
        let flat = Flat::of(0, whole, 1.0, gpui::rgb(0xffffff), &[]).expect("a flat");
        let view = area(0.0, 0.0, 300.0, 200.0);
        let bands = flat.turned((300.0, 400.0), 600.0, (30.0, 1.0), view);
        assert!(!bands.is_empty());
        for Band { seen, picture, .. } in &bands {
            assert!(seen.right() <= view.right() + px(0.1));
            assert!(seen.bottom() <= view.bottom() + px(0.1));
            assert!(picture.size(0).width.0 <= 302);
        }
        let away = flat.turned((-900.0, -900.0), 600.0, (30.0, 1.0), view);
        assert!(away.is_empty());
    }
}
