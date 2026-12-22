use crate::engine::Failure;
use crate::picture::{Picture, Window};
use crate::shape::{Place, Slab, direction_of, hull_of, skew_of, slab_along, tightest_slab};
use rten::{Model, RunOptions};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

const STEP: usize = 32;
const LARGEST_TILE: usize = 1600;
const TILE_OVERLAP: usize = 128;
const INK: f32 = 0.2;
const CERTAIN_ENOUGH: f32 = 0.45;
const SMALLEST_AREA: usize = 12;
const GROWTH: f32 = 1.6;

const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const DEVIATION: [f32; 3] = [0.229, 0.224, 0.225];
const MOST_SPOTS: usize = 2_000;
const TELLS_DIRECTION: f32 = 4.0;
const OWN_DIRECTION: f32 = 2.5;
const SAME_DIRECTION: f32 = 0.035;
const EDGE_DOUBT: f32 = 3.0;
const LONG_LINE: f32 = 120.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spot {
    pub(crate) slab: Slab,
    pub(crate) score: f32,
}

pub(crate) struct Heat {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

pub(crate) fn find_text(
    model: &Model,
    options: &RunOptions,
    picture: &Picture,
    scale: f32,
    keep_going: &dyn Fn() -> bool,
) -> Result<Vec<Spot>, Failure> {
    let side =
        |length: usize| ((length as f32 * scale / STEP as f32).round() as usize).max(1) * STEP;
    let (width, height) = (side(picture.width()), side(picture.height()));
    let mut heat = Heat {
        width,
        height,
        values: vec![0.0; width * height],
    };
    for (row, next_row) in tiles(height) {
        for (column, next_column) in tiles(width) {
            if !keep_going() {
                return Err(Failure::Cancelled);
            }
            let tile = Tile {
                columns: column,
                rows: row,
                kept_columns: next_column,
                kept_rows: next_row,
            };
            tile.fill(model, options, picture, &mut heat)?;
        }
    }
    let across = picture.width() as f32 / width as f32;
    let down = picture.height() as f32 / height as f32;
    Ok(spots_in(&heat)
        .into_iter()
        .map(|spot| Spot {
            slab: spot.slab.scaled(across, down),
            ..spot
        })
        .collect())
}

type Span = (usize, usize);

fn tiles(length: usize) -> Vec<(Span, Span)> {
    if length <= LARGEST_TILE {
        return vec![((0, length), (0, length))];
    }
    let stride = LARGEST_TILE - TILE_OVERLAP;
    let count = (length - TILE_OVERLAP).div_ceil(stride);
    (0..count)
        .map(|index| {
            let start = (index * stride).min(length - LARGEST_TILE);
            let end = start + LARGEST_TILE;
            let kept_start = if index == 0 {
                0
            } else {
                index * stride + TILE_OVERLAP / 2
            };
            let kept_end = if index + 1 == count {
                length
            } else {
                (index + 1) * stride + TILE_OVERLAP / 2
            };
            ((start, end), (kept_start, kept_end))
        })
        .collect()
}

struct Tile {
    columns: Span,
    rows: Span,
    kept_columns: Span,
    kept_rows: Span,
}

impl Tile {
    fn fill(
        &self,
        model: &Model,
        options: &RunOptions,
        picture: &Picture,
        heat: &mut Heat,
    ) -> Result<(), Failure> {
        let (width, height) = (self.columns.1 - self.columns.0, self.rows.1 - self.rows.0);
        let scale_x = picture.width() as f32 / heat.width as f32;
        let scale_y = picture.height() as f32 / heat.height as f32;
        let left = (self.columns.0 as f32 * scale_x) as usize;
        let top = (self.rows.0 as f32 * scale_y) as usize;
        let window = Window {
            left,
            top,
            width: ((width as f32 * scale_x).round() as usize).clamp(1, picture.width() - left),
            height: ((height as f32 * scale_y).round() as usize).clamp(1, picture.height() - top),
        };
        let pixels = picture.scaled(window, width, height);
        let mut values = Vec::with_capacity(3 * width * height);
        for (channel, source) in [2, 1, 0].into_iter().enumerate() {
            let (mean, deviation) = (MEAN[channel], DEVIATION[channel]);
            values.extend(
                pixels
                    .iter()
                    .map(|pixel| (pixel[source] / 255.0 - mean) / deviation),
            );
        }
        let input = NdTensor::from_data([1, 3, height, width], values);
        let output: NdTensor<f32, 4> = model
            .run_one(input.view().into(), Some(options.clone()))?
            .try_into()
            .map_err(|_| Failure::UnexpectedModel)?;
        if output.shape() != [1, 1, height, width] {
            return Err(Failure::UnexpectedModel);
        }
        let output = output.to_vec();
        for y in self.kept_rows.0..self.kept_rows.1 {
            let from = (y - self.rows.0) * width + self.kept_columns.0 - self.columns.0;
            let to = y * heat.width + self.kept_columns.0;
            let count = self.kept_columns.1 - self.kept_columns.0;
            heat.values[to..to + count].copy_from_slice(&output[from..from + count]);
        }
        Ok(())
    }
}

struct Blob {
    hull: Vec<Place>,
    score: f32,
}

fn spots_in(heat: &Heat) -> Vec<Spot> {
    let blobs = blobs_in(heat);
    let slabs: Vec<Option<Slab>> = blobs.iter().map(|blob| tightest_slab(&blob.hull)).collect();
    let page_skew = common_skew(slabs.iter().flatten());
    let mut spots: Vec<Spot> = blobs
        .iter()
        .zip(slabs)
        .filter_map(|(blob, slab)| {
            let slab = straightened(&blob.hull, slab?, page_skew);
            let growth = GROWTH * slab.length * slab.height / (2.0 * (slab.length + slab.height));
            Some(Spot {
                slab: slab.grown(growth),
                score: blob.score,
            })
        })
        .collect();
    if spots.len() > MOST_SPOTS {
        spots.sort_by(|a, b| b.score.total_cmp(&a.score));
        spots.truncate(MOST_SPOTS);
    }
    spots
}

fn straightened(hull: &[Place], slab: Slab, page_skew: f32) -> Slab {
    let own_skew = skew_of(slab.angle());
    let doubt = SAME_DIRECTION.max(EDGE_DOUBT / slab.length.max(1.0));
    let is_like_the_page = (own_skew - page_skew).abs() < doubt;
    if slab.elongation() >= OWN_DIRECTION && !is_like_the_page {
        return slab;
    }
    let is_long = slab.elongation() >= TELLS_DIRECTION && slab.length >= LONG_LINE;
    let skew = if is_long { own_skew } else { page_skew };
    let level = slab_along(hull, direction_of(skew));
    if level.height > level.length {
        let upright = level.turned(3);
        if upright.along.1 < 0.0 {
            return upright.turned(2);
        }
        return upright;
    }
    level
}

fn common_skew<'s>(slabs: impl Iterator<Item = &'s Slab>) -> f32 {
    let mut skews: Vec<(f32, f32)> = slabs
        .filter(|slab| slab.elongation() >= TELLS_DIRECTION && slab.length >= LONG_LINE)
        .map(|slab| (skew_of(slab.angle()), slab.length))
        .collect();
    skews.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = skews.iter().map(|(_, weight)| weight).sum::<f32>() / 2.0;
    let mut passed = 0.0;
    for (skew, weight) in skews {
        passed += weight;
        if passed >= half {
            return skew;
        }
    }
    0.0
}

fn blobs_in(heat: &Heat) -> Vec<Blob> {
    let (width, height) = (heat.width, heat.height);
    let mut seen = vec![false; heat.values.len()];
    let mut blobs = Vec::new();
    let mut waiting = Vec::new();
    for start in 0..heat.values.len() {
        if seen[start] || heat.values[start] < INK {
            continue;
        }
        seen[start] = true;
        waiting.push(start);
        let (mut sum, mut count) = (0.0_f64, 0_usize);
        let mut rows: Vec<(usize, usize, usize)> = Vec::new();
        let first_row = start / width;
        while let Some(at) = waiting.pop() {
            let (x, y) = (at % width, at / width);
            sum += f64::from(heat.values[at]);
            count += 1;
            let row = y - first_row;
            if row >= rows.len() {
                rows.resize(row + 1, (usize::MAX, 0, first_row));
            }
            let extent = &mut rows[row];
            *extent = (extent.0.min(x), extent.1.max(x), y);
            let mut visit = |next: usize| {
                if !seen[next] && heat.values[next] >= INK {
                    seen[next] = true;
                    waiting.push(next);
                }
            };
            if x > 0 {
                visit(at - 1);
            }
            if x + 1 < width {
                visit(at + 1);
            }
            if y > 0 {
                visit(at - width);
            }
            if y + 1 < height {
                visit(at + width);
            }
        }
        let score = (sum / count as f64) as f32;
        if count < SMALLEST_AREA || score < CERTAIN_ENOUGH {
            continue;
        }
        let outline = rows
            .into_iter()
            .filter(|(first, ..)| *first != usize::MAX)
            .flat_map(|(first, last, y)| {
                let (top, bottom) = (y as f32, y as f32 + 1.0);
                let (left, right) = (first as f32, last as f32 + 1.0);
                [(left, top), (left, bottom), (right, top), (right, bottom)]
            })
            .collect();
        blobs.push(Blob {
            hull: hull_of(outline),
            score,
        });
    }
    blobs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heat_of(width: usize, height: usize, is_hot: impl Fn(usize, usize) -> bool) -> Heat {
        let values = (0..width * height)
            .map(|at| {
                if is_hot(at % width, at / width) {
                    0.9
                } else {
                    0.0
                }
            })
            .collect();
        Heat {
            width,
            height,
            values,
        }
    }

    #[test]
    fn tiles_cover_every_pixel_once() {
        for length in [32, 1600, 1632, 3000, 3072, 3104, 9000] {
            let tiles = tiles(length);
            let mut next = 0;
            for ((start, end), (kept_start, kept_end)) in tiles {
                assert_eq!(kept_start, next, "{length}");
                assert!(start <= kept_start && kept_end <= end, "{length}");
                assert!(end - start <= LARGEST_TILE && end <= length);
                next = kept_end;
            }
            assert_eq!(next, length);
        }
    }

    #[test]
    fn separate_areas_become_separate_spots() {
        let heat = heat_of(200, 100, |x, y| {
            (20..120).contains(&x) && ((10..18).contains(&y) || (40..48).contains(&y))
        });
        let spots = spots_in(&heat);
        assert_eq!(spots.len(), 2);
        assert!((spots[0].slab.center.0 - 70.0).abs() < 0.01);
        assert!((spots[0].slab.center.1 - 14.0).abs() < 0.01);
        assert!(spots[0].slab.height > 16.0 && spots[0].slab.height < 20.0);
        assert!((spots[0].score - 0.9).abs() < 0.001);
    }

    #[test]
    fn short_marks_follow_the_tilt_of_the_page() {
        let slope = 0.1;
        let heat = heat_of(400, 200, |x, y| {
            let level = y as f32 - x as f32 * slope;
            let is_line = (30.0..40.0).contains(&level) && (20..300).contains(&x);
            let is_mark = (70.0..80.0).contains(&level) && (20..34).contains(&x);
            is_line || is_mark
        });
        let spots = spots_in(&heat);
        assert_eq!(spots.len(), 2);
        for spot in spots {
            assert!((spot.slab.angle() - slope.atan()).abs() < 0.02, "{spot:?}");
        }
    }

    #[test]
    fn a_fully_hot_picture_is_one_spot() {
        let spots = spots_in(&heat_of(320, 320, |_, _| true));
        assert_eq!(spots.len(), 1);
    }
}
