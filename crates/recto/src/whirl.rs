use crate::motion::{Beat, Spring};
use crate::session::Picture;
use gpui::{Bounds, Pixels, RenderImage, Rgba, point, px, size};
use image::{Frame, RgbaImage};
use std::ops::Range;
use std::sync::Arc;

const RESPONSE: f32 = 0.42;
const DEGREES: f32 = 0.05;
const PIXELS_PER_FRAME: f32 = 640_000.0;
const FRACTION: i64 = 1 << 16;

pub struct Flat {
    pub page: usize,
    columns: usize,
    rows: usize,
    pixels: Vec<u32>,
}

pub fn density_for(view: Bounds<Pixels>) -> f32 {
    let area = view.size.width.as_f32() * view.size.height.as_f32();
    (PIXELS_PER_FRAME / area.max(1.0)).sqrt().min(1.0)
}

pub struct Whirl {
    angle: Spring,
    flats: Vec<Flat>,
}

fn bytes_of(color: Rgba) -> [u8; 4] {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    [byte(color.b), byte(color.g), byte(color.r), 255]
}

impl Flat {
    pub fn of(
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
        let mut bordered = vec![0_u32; stride * (rows + 2)];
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
        })
    }

    fn turned(
        &self,
        center: (f32, f32),
        across: f32,
        angle: f32,
        view: Bounds<Pixels>,
    ) -> Option<(Bounds<Pixels>, Picture)> {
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
            return None;
        }
        let scale = density_for(view);
        let columns = ((width * scale).ceil() as usize).max(1);
        let rows = ((height * scale).ceil() as usize).max(1);
        let (step_x, step_y) = (width / columns as f32, height / rows as f32);
        let per_flat = self.columns as f32 / across;
        let start = |row: usize| {
            let dx = area.left().as_f32() + 0.5 * step_x - center.0;
            let dy = area.top().as_f32() + (row as f32 + 0.5) * step_y - center.1;
            let x = (dx * cosine + dy * sine) * per_flat + self.columns as f32 / 2.0 + 0.5;
            let y = (dy * cosine - dx * sine) * per_flat + self.rows as f32 / 2.0 + 0.5;
            (fixed(x), fixed(y))
        };
        let step = (
            fixed(cosine * step_x * per_flat),
            fixed(-sine * step_x * per_flat),
        );
        let mut bytes = vec![0_u8; columns * rows * 4];
        let half = rows.div_ceil(2);
        let (upper, lower) = bytes.split_at_mut(half * columns * 4);
        std::thread::scope(|scope| {
            scope.spawn(|| self.fill_lines(upper, columns, step, start));
            self.fill_lines(lower, columns, step, |row| start(row + half));
        });
        let (columns, rows) = (u32::try_from(columns).ok()?, u32::try_from(rows).ok()?);
        let buffer = RgbaImage::from_raw(columns, rows, bytes)?;
        let picture = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
        Some((area, picture))
    }

    fn fill_lines(
        &self,
        bytes: &mut [u8],
        columns: usize,
        step: (i64, i64),
        start: impl Fn(usize) -> (i64, i64),
    ) {
        let stride = self.columns + 2;
        let (pixels, _) = bytes.as_chunks_mut::<4>();
        for (row, line) in pixels.chunks_exact_mut(columns).enumerate() {
            let (left, top) = start(row);
            let across = inside(left, step.0, self.columns, columns);
            let down = inside(top, step.1, self.rows, columns);
            let (from, to) = (across.start.max(down.start), across.end.min(down.end));
            if from >= to {
                continue;
            }
            let (mut x, mut y) = (left + step.0 * from as i64, top + step.1 * from as i64);
            for pixel in &mut line[from..to] {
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
                x += step.0;
                y += step.1;
            }
        }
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
    pub fn new(flats: Vec<Flat>, to_the_right: bool) -> Self {
        let mut whirl = Self {
            angle: Spring::with_tolerance(0.0, RESPONSE, DEGREES),
            flats,
        };
        whirl.go_on(to_the_right);
        whirl
    }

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

    pub fn picture_of(
        &self,
        page: usize,
        shown: Bounds<Pixels>,
        view: Bounds<Pixels>,
    ) -> Option<(Bounds<Pixels>, Picture)> {
        let flat = self.flats.iter().find(|flat| flat.page == page)?;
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
            self.angle.value(),
            view,
        )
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

    fn pixel(picture: &RenderImage, x: f32, y: f32) -> [u8; 4] {
        let size = picture.size(0);
        let (width, height) = (size.width.0 as f32, size.height.0 as f32);
        let (column, row) = ((x * width) as usize, (y * height) as usize);
        let (pixels, _) = picture.as_bytes(0).unwrap_or_default().as_chunks::<4>();
        pixels[row * size.width.0 as usize + column]
    }

    #[test]
    fn a_page_turns_around_its_middle() {
        let whole = area(100.0, 50.0, 60.0, 80.0);
        let pictures = [(whole, half_red(60, 80))];
        let flat = Flat::of(0, whole, 1.0, gpui::rgb(0xffffff), &pictures).expect("a flat");
        let view = area(0.0, 0.0, 400.0, 400.0);
        let (at, upright) = flat
            .turned((130.0, 90.0), 60.0, 0.0, view)
            .expect("a picture");
        assert!((at.size.width.as_f32() - 62.0).abs() < 0.1);
        assert_eq!(pixel(&upright, 0.25, 0.5), [0, 0, 255, 255]);
        assert_eq!(pixel(&upright, 0.75, 0.5), [255, 255, 255, 255]);
        let (at, turned) = flat
            .turned((130.0, 90.0), 60.0, 90.0, view)
            .expect("a picture");
        assert!((at.size.width.as_f32() - 82.0).abs() < 0.1);
        assert_eq!(pixel(&turned, 0.5, 0.25), [0, 0, 255, 255]);
        assert_eq!(pixel(&turned, 0.5, 0.75), [255, 255, 255, 255]);
        let (_, slanted) = flat
            .turned((130.0, 90.0), 60.0, 45.0, view)
            .expect("a picture");
        assert_eq!(pixel(&slanted, 0.02, 0.02)[3], 0);
        assert_eq!(pixel(&slanted, 0.5, 0.5)[3], 255);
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
        let (at, picture) = flat
            .turned((300.0, 400.0), 600.0, 30.0, view)
            .expect("a picture");
        assert!(at.right() <= view.right() && at.bottom() <= view.bottom());
        assert!(picture.size(0).width.0 <= 300);
        assert!(flat.turned((-900.0, -900.0), 600.0, 30.0, view).is_none());
    }
}
