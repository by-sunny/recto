use crate::colors::Rgb;
use crate::pixels::BYTES_PER_PIXEL;
use crate::plan::PageArea;
use crate::raster::{PixelRect, Raster, touched};
use kurbo::Affine;
use recto_document::{PageRect, PageSize};

const SCREEN_PIXELS_PER_PIXEL: f64 = 2.0;
const TILE_WIDTH: u32 = 1024;
const TILE_HEIGHT: u32 = 256;
const LARGEST_REDUCTION: u32 = 8;
const SMALLEST_REDUCED_DEVIATION: f64 = 2.0;
const STRONGEST_BLUR: f32 = 256.0;
const BLUR_STEPS: f32 = 16.0;
const MOST_SATURATION: f32 = 10.0;
const REACH_IN_DEVIATIONS: f64 = 3.0;
const ENLARGING_VARIANCE: f64 = 1.0 / 3.0 + 1.0 / 12.0;
const SPLINE_SUPPORT: i64 = 2;
const MOST_DRAWN_PIXELS: u64 = 1 << 24;

#[derive(Debug, Clone, PartialEq)]
pub struct Glass {
    pub behind: Vec<PageArea>,
    pub upcoming: Vec<PageArea>,
    pub canvas: Rgb,
    pub blur_pixels: f32,
    pub saturation: f32,
}

impl Default for Glass {
    fn default() -> Self {
        Self {
            behind: Vec::new(),
            upcoming: Vec::new(),
            canvas: Rgb::new(236, 236, 238),
            blur_pixels: 20.0,
            saturation: 1.0,
        }
    }
}

impl Glass {
    pub(crate) fn frost(&self) -> Frost {
        let steps = |value: f32, most: f32, per_unit: f32| {
            if value.is_finite() {
                (value.clamp(0.0, most) * per_unit).round() as u16
            } else {
                0
            }
        };
        Frost {
            canvas: self.canvas,
            blur_steps: steps(self.blur_pixels, STRONGEST_BLUR, BLUR_STEPS).max(1),
            saturation_percent: steps(self.saturation, MOST_SATURATION, 100.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Frost {
    pub canvas: Rgb,
    pub blur_steps: u16,
    pub saturation_percent: u16,
}

pub(crate) struct FrostLayout {
    raster: Raster,
    deviation: f64,
    reduction: u32,
    margin: u32,
    width: u32,
    height: u32,
}

impl FrostLayout {
    pub fn of(raster: Raster, frost: Frost) -> Self {
        let deviation =
            f64::from(frost.blur_steps) / f64::from(BLUR_STEPS) / SCREEN_PIXELS_PER_PIXEL;
        let mut reduction = LARGEST_REDUCTION;
        while reduction > 1 && deviation / f64::from(reduction) < SMALLEST_REDUCED_DEVIATION {
            reduction /= 2;
        }
        let margin = ((deviation * REACH_IN_DEVIATIONS).ceil() as u32 + 1)
            .next_multiple_of(LARGEST_REDUCTION);
        let edge = |screen_pixels: u32| {
            (screen_pixels.div_ceil(SCREEN_PIXELS_PER_PIXEL as u32) + 2 * margin)
                .next_multiple_of(LARGEST_REDUCTION)
        };
        Self {
            raster,
            deviation,
            reduction,
            margin,
            width: edge(raster.width),
            height: edge(raster.height),
        }
    }

    pub fn tiles_touching(
        &self,
        area: PageRect,
        size: PageSize,
    ) -> impl Iterator<Item = PixelRect> + use<> {
        let (total_width, total_height) = (self.width, self.height);
        let horizontal = self.raster.horizontal_scale(size) / SCREEN_PIXELS_PER_PIXEL;
        let vertical = self.raster.vertical_scale(size) / SCREEN_PIXELS_PER_PIXEL;
        let margin = f64::from(self.margin);
        let columns = touched(
            f64::from(area.left) * horizontal + margin,
            f64::from(area.right) * horizontal + margin,
            self.width,
            TILE_WIDTH,
        );
        let rows = touched(
            f64::from(area.top) * vertical + margin,
            f64::from(area.bottom) * vertical + margin,
            self.height,
            TILE_HEIGHT,
        );
        rows.flat_map(move |row| {
            columns.clone().map(move |column| {
                let left = column * TILE_WIDTH;
                let top = row * TILE_HEIGHT;
                PixelRect {
                    left,
                    top,
                    width: TILE_WIDTH.min(total_width - left),
                    height: TILE_HEIGHT.min(total_height - top),
                }
            })
        })
    }

    pub fn page_area(&self, region: PixelRect, size: PageSize) -> PageRect {
        let points = |pixels: u32, scale: f64| {
            ((f64::from(pixels) - f64::from(self.margin)) * SCREEN_PIXELS_PER_PIXEL / scale) as f32
        };
        let horizontal = self.raster.horizontal_scale(size);
        let vertical = self.raster.vertical_scale(size);
        PageRect {
            left: points(region.left, horizontal),
            top: points(region.top, vertical),
            right: points(region.right(), horizontal),
            bottom: points(region.bottom(), vertical),
        }
    }

    pub fn sketch(&self, extent: PixelRect) -> Sketch {
        let reduction = self.reduction;
        let variance = (self.deviation / f64::from(reduction)).powi(2) - ENLARGING_VARIANCE;
        let kernel = gaussian(variance.max(0.01).sqrt());
        let border = kernel.len() as i64 - 1 + SPLINE_SUPPORT;
        let per_pixel = SCREEN_PIXELS_PER_PIXEL * f64::from(reduction);
        let left = i64::from(extent.left / reduction) - border;
        let top = i64::from(extent.top / reduction) - border;
        let offset = f64::from(self.margin / reduction);
        let width = extent.width.div_ceil(reduction) + 2 * border as u32;
        let height = extent.height.div_ceil(reduction) + 2 * border as u32;
        let mut detail = per_pixel as u32;
        while detail > 1 && drawn_pixels(width, height, detail) > MOST_DRAWN_PIXELS {
            detail /= 2;
        }
        Sketch {
            width,
            height,
            detail,
            left,
            top,
            reduction,
            kernel,
            page_left: offset - left as f64,
            page_top: offset - top as f64,
            page_width: f64::from(self.raster.width) / per_pixel,
            page_height: f64::from(self.raster.height) / per_pixel,
        }
    }
}

pub(crate) struct Sketch {
    width: u32,
    height: u32,
    detail: u32,
    left: i64,
    top: i64,
    reduction: u32,
    kernel: Vec<f32>,
    page_left: f64,
    page_top: f64,
    page_width: f64,
    page_height: f64,
}

type Sample = [f32; 4];

impl Sketch {
    pub fn drawn_extent(&self) -> PixelRect {
        PixelRect {
            left: 0,
            top: 0,
            width: self.width * self.detail,
            height: self.height * self.detail,
        }
    }

    pub fn page_placement(&self, size: PageSize) -> Affine {
        Affine::scale(f64::from(self.detail))
            * Affine::translate((self.page_left, self.page_top))
            * Affine::scale_non_uniform(
                self.page_width / f64::from(size.width),
                self.page_height / f64::from(size.height),
            )
    }

    pub fn averaged(&self, drawn: &[u8]) -> Vec<Sample> {
        let detail = self.detail as usize;
        let width = self.width as usize;
        let share = 1.0 / (detail * detail) as f32;
        let mut samples = Vec::with_capacity(width * self.height as usize);
        let mut sums = vec![[0_u32; BYTES_PER_PIXEL]; width];
        for rows in drawn.chunks_exact(width * detail * detail * BYTES_PER_PIXEL) {
            sums.fill([0; BYTES_PER_PIXEL]);
            for row in rows.chunks_exact(width * detail * BYTES_PER_PIXEL) {
                let blocks = row.chunks_exact(detail * BYTES_PER_PIXEL);
                for (sum, block) in sums.iter_mut().zip(blocks) {
                    for pixel in block.as_chunks::<BYTES_PER_PIXEL>().0 {
                        for (total, channel) in sum.iter_mut().zip(pixel) {
                            *total += u32::from(*channel);
                        }
                    }
                }
            }
            samples.extend(sums.iter().map(|sum| sum.map(|total| total as f32 * share)));
        }
        samples
    }

    pub fn blur(self, page: &[Sample], frost: Frost) -> BlurredSketch {
        let canvas = [frost.canvas.red, frost.canvas.green, frost.canvas.blue].map(f32::from);
        let covered_columns = coverage(self.width, self.page_left, self.page_width);
        let covered_rows = coverage(self.height, self.page_top, self.page_height);
        let width = self.width as usize;
        let mut samples: Vec<Sample> = Vec::with_capacity(width * self.height as usize);
        for (row, by_row) in page.chunks_exact(width).zip(&covered_rows) {
            samples.extend(row.iter().zip(&covered_columns).map(|(pixel, by_column)| {
                let share = by_row * by_column;
                let mix =
                    |channel: usize| canvas[channel] + (pixel[channel] - canvas[channel]) * share;
                [mix(0), mix(1), mix(2), 255.0]
            }));
        }
        let across = blur_rows(&samples, width, &self.kernel);
        let mut bgra = blur_columns(&across, width, &self.kernel);
        let saturation = f32::from(frost.saturation_percent) / 100.0;
        for sample in &mut bgra {
            let [red, green, blue, alpha] = *sample;
            let gray = 0.213 * red + 0.715 * green + 0.072 * blue;
            let saturated = |channel: f32| gray + (channel - gray) * saturation;
            *sample = [saturated(blue), saturated(green), saturated(red), alpha];
        }
        BlurredSketch {
            width,
            left: self.left,
            top: self.top,
            reduction: self.reduction as usize,
            bgra,
        }
    }
}

pub(crate) struct BlurredSketch {
    width: usize,
    left: i64,
    top: i64,
    reduction: usize,
    bgra: Vec<Sample>,
}

impl BlurredSketch {
    pub fn enlarge(&self, region: PixelRect, bgra: &mut Vec<u8>) {
        let phases = spline_phases(self.reduction);
        let mut row = vec![[0.0; 4]; self.width];
        bgra.resize(region.byte_count(), 0);
        let line_bytes = region.width as usize * BYTES_PER_PIXEL;
        for (y, line) in (region.top as usize..).zip(bgra.chunks_exact_mut(line_bytes)) {
            let (shift, weights) = &phases[y % self.reduction];
            let first_row = self.position(y, self.top, *shift);
            row.fill([0.0; 4]);
            for (source, weight) in self
                .bgra
                .chunks_exact(self.width)
                .skip(first_row)
                .zip(weights)
            {
                add_weighted(&mut row, source, *weight);
            }
            self.enlarge_row(&row, region, &phases, line);
        }
    }

    fn enlarge_row(
        &self,
        row: &[Sample],
        region: PixelRect,
        phases: &[(i64, [f32; 4])],
        line: &mut [u8],
    ) {
        for (phase, (shift, weights)) in phases.iter().enumerate() {
            let first = self.position(region.left as usize, self.left, *shift);
            let windows = row.get(first..).unwrap_or_default().windows(4);
            let targets = line.as_chunks_mut::<BYTES_PER_PIXEL>().0;
            for (window, target) in
                windows.zip(targets.iter_mut().skip(phase).step_by(self.reduction))
            {
                let mut color = [0.5_f32; 4];
                for (sample, weight) in window.iter().zip(weights) {
                    for channel in 0..4 {
                        color[channel] += sample[channel] * weight;
                    }
                }
                *target = color.map(|channel| channel as u8);
            }
        }
    }

    fn position(&self, pixel: usize, origin: i64, shift: i64) -> usize {
        usize::try_from((pixel / self.reduction) as i64 - origin + shift).unwrap_or(0)
    }
}

fn add_weighted(targets: &mut [Sample], sources: &[Sample], weight: f32) {
    for (target, source) in targets
        .as_flattened_mut()
        .iter_mut()
        .zip(sources.as_flattened())
    {
        *target += source * weight;
    }
}

fn drawn_pixels(width: u32, height: u32, detail: u32) -> u64 {
    u64::from(width) * u64::from(height) * u64::from(detail).pow(2)
}

fn spline_phases(reduction: usize) -> Vec<(i64, [f32; 4])> {
    (0..reduction)
        .map(|phase| {
            let position = (phase as f64 + 0.5) / reduction as f64 - 0.5;
            let base = position.floor();
            let t = position - base;
            let weights = [
                (1.0 - t).powi(3) / 6.0,
                (3.0 * t.powi(3) - 6.0 * t.powi(2) + 4.0) / 6.0,
                (-3.0 * t.powi(3) + 3.0 * t.powi(2) + 3.0 * t + 1.0) / 6.0,
                t.powi(3) / 6.0,
            ];
            (base as i64 - 1, weights.map(|weight| weight as f32))
        })
        .collect()
}

fn coverage(count: u32, start: f64, length: f64) -> Vec<f32> {
    (0..count)
        .map(|index| {
            let pixel = f64::from(index);
            ((pixel + 1.0).min(start + length) - pixel.max(start)).clamp(0.0, 1.0) as f32
        })
        .collect()
}

fn gaussian(deviation: f64) -> Vec<f32> {
    let reach = (deviation * REACH_IN_DEVIATIONS).ceil() as i32;
    let weights: Vec<f64> = (0..=reach)
        .map(|distance| (-0.5 * (f64::from(distance) / deviation).powi(2)).exp())
        .collect();
    let sum = weights[0] + 2.0 * weights[1..].iter().sum::<f64>();
    weights.iter().map(|weight| (weight / sum) as f32).collect()
}

fn blur_rows(samples: &[Sample], width: usize, kernel: &[f32]) -> Vec<Sample> {
    let mut blurred = vec![[0.0; 4]; samples.len()];
    for (source, target) in samples
        .chunks_exact(width)
        .zip(blurred.chunks_exact_mut(width))
    {
        for (distance, weight) in kernel.iter().enumerate() {
            let distance = distance.min(width);
            add_weighted(
                &mut target[distance..],
                &source[..width - distance],
                *weight,
            );
            if distance > 0 {
                add_weighted(target, &source[distance..], *weight);
            }
        }
    }
    blurred
}

fn blur_columns(samples: &[Sample], width: usize, kernel: &[f32]) -> Vec<Sample> {
    let height = samples.len() / width.max(1);
    let mut blurred = vec![[0.0; 4]; samples.len()];
    for (y, target) in blurred.chunks_exact_mut(width).enumerate() {
        for (distance, weight) in kernel.iter().enumerate() {
            let above = y.checked_sub(distance);
            let below = (distance > 0 && y + distance < height).then_some(y + distance);
            for row in above.into_iter().chain(below) {
                add_weighted(target, &samples[row * width..], *weight);
            }
        }
    }
    blurred
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: PageSize = PageSize {
        width: 600.0,
        height: 800.0,
    };
    const EVERYWHERE: PageRect = PageRect {
        left: -500.0,
        top: -500.0,
        right: 1100.0,
        bottom: 1300.0,
    };

    fn frost(blur_pixels: f32) -> Frost {
        Glass {
            canvas: Rgb::new(100, 100, 100),
            blur_pixels,
            ..Glass::default()
        }
        .frost()
    }

    fn frosted(raster: Raster, frost: Frost, region: PixelRect) -> Vec<u8> {
        let sketch = FrostLayout::of(raster, frost).sketch(region);
        let white = sketch.averaged(&vec![255; sketch.drawn_extent().byte_count()]);
        let mut bgra = Vec::new();
        sketch.blur(&white, frost).enlarge(region, &mut bgra);
        bgra
    }

    #[test]
    fn the_page_edge_is_blurred_like_an_exact_gaussian() {
        let raster = Raster::at_scale(SIZE, 2.0);
        for blur in [3.0_f32, 8.0, 25.0, 60.0] {
            let frost = frost(blur);
            let layout = FrostLayout::of(raster, frost);
            let region = PixelRect {
                left: 0,
                top: layout.height / 2,
                width: layout.width,
                height: 8,
            };
            let bgra = frosted(raster, frost, region);
            for x in 0..layout.width as usize {
                let from_edge = (x as f64 + 0.5 - f64::from(layout.margin))
                    * SCREEN_PIXELS_PER_PIXEL
                    / f64::from(blur);
                let share = 0.5 * (1.0 + error_function(from_edge / std::f64::consts::SQRT_2));
                let expected = 100.0 + 155.0 * share;
                let found = f64::from(bgra[x * 4]);
                if x < layout.width as usize / 2 {
                    assert!(
                        (found - expected).abs() < 2.5,
                        "blur {blur} at {x}: {found} instead of {expected}"
                    );
                }
            }
        }
    }

    fn error_function(x: f64) -> f64 {
        let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
        let polynomial = t
            * (0.254_829_592
                + t * (-0.284_496_736
                    + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
        x.signum() * (1.0 - polynomial * (-x * x).exp())
    }

    #[test]
    fn the_outer_edge_is_plain_canvas() {
        let raster = Raster::at_scale(SIZE, 1.3);
        let frost = frost(25.0);
        let layout = FrostLayout::of(raster, frost);
        let bgra = frosted(
            raster,
            frost,
            PixelRect {
                left: 0,
                top: 0,
                width: 8,
                height: layout.height,
            },
        );
        assert!(
            bgra.as_chunks::<4>()
                .0
                .iter()
                .step_by(8)
                .all(|pixel| pixel[0].abs_diff(100) <= 1)
        );
    }

    #[test]
    fn tiles_match_one_large_picture() {
        let raster = Raster::at_scale(SIZE, 4.0);
        let frost = frost(25.0);
        let layout = FrostLayout::of(raster, frost);
        let whole = PixelRect {
            left: 0,
            top: 0,
            width: layout.width,
            height: layout.height,
        };
        let expected = frosted(raster, frost, whole);
        let tiles: Vec<_> = layout.tiles_touching(EVERYWHERE, SIZE).collect();
        assert!(tiles.len() > 4);
        for tile in tiles {
            let found = frosted(raster, frost, tile);
            for (row, line) in found.chunks_exact(tile.width as usize * 4).enumerate() {
                let start =
                    ((tile.top as usize + row) * layout.width as usize + tile.left as usize) * 4;
                let largest = line
                    .iter()
                    .zip(&expected[start..start + line.len()])
                    .map(|(a, b)| a.abs_diff(*b))
                    .max();
                assert!(largest <= Some(1), "{tile:?} row {row}: {largest:?}");
            }
        }
    }

    #[test]
    fn areas_line_up_with_the_page() {
        let raster = Raster::at_scale(SIZE, 2.0);
        let layout = FrostLayout::of(raster, frost(25.0));
        let area = PageRect {
            left: 100.0,
            top: 300.0,
            right: 500.0,
            bottom: 330.0,
        };
        let covered = layout
            .tiles_touching(area, SIZE)
            .map(|tile| layout.page_area(tile, SIZE))
            .reduce(|a, b| a.union(&b))
            .unwrap();
        assert!(covered.left <= area.left && covered.right >= area.right);
        assert!(covered.top <= area.top && covered.bottom >= area.bottom);
        assert!(covered.left < 0.0 && covered.right > SIZE.width);
    }

    #[test]
    fn strange_values_are_tamed() {
        for (blur_pixels, saturation) in [
            (f32::NAN, f32::NAN),
            (-3.0, -1.0),
            (f32::INFINITY, 1e9),
            (0.0, 0.0),
        ] {
            let frost = Glass {
                blur_pixels,
                saturation,
                ..Glass::default()
            }
            .frost();
            let raster = Raster::at_scale(SIZE, 0.5);
            let region = PixelRect {
                left: 0,
                top: 0,
                width: 16,
                height: 16,
            };
            assert_eq!(frosted(raster, frost, region).len(), 16 * 16 * 4);
        }
    }
}
