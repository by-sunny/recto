use crate::pixels::BYTES_PER_PIXEL;
use recto_document::{PageRect, PageSize};

const TILE_WIDTH_LIMIT: u32 = 1024;
const TILE_HEIGHT_LIMIT: u32 = 512;
const RASTER_EDGE_LIMIT: f64 = 16_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Raster {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PixelRect {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

impl PixelRect {
    pub fn right(&self) -> u32 {
        self.left + self.width
    }

    pub fn bottom(&self) -> u32 {
        self.top + self.height
    }

    pub fn union(&self, other: &Self) -> Self {
        let left = self.left.min(other.left);
        let top = self.top.min(other.top);
        Self {
            left,
            top,
            width: self.right().max(other.right()) - left,
            height: self.bottom().max(other.bottom()) - top,
        }
    }

    pub fn byte_count(&self) -> usize {
        self.width as usize * self.height as usize * BYTES_PER_PIXEL
    }
}

impl Raster {
    pub fn at_scale(size: PageSize, scale: f32) -> Self {
        let edge = |points: f32| {
            let pixels = f64::from(points) * f64::from(scale);
            if pixels.is_finite() {
                pixels.round().clamp(1.0, RASTER_EDGE_LIMIT) as u32
            } else {
                1
            }
        };
        Self {
            width: edge(size.width),
            height: edge(size.height),
        }
    }

    pub fn fitting(size: PageSize, longest_edge: u32) -> Self {
        Self::at_scale(size, longest_edge as f32 / size.width.max(size.height))
    }

    pub fn whole(&self) -> PixelRect {
        PixelRect {
            left: 0,
            top: 0,
            width: self.width,
            height: self.height,
        }
    }

    pub fn horizontal_scale(&self, size: PageSize) -> f64 {
        f64::from(self.width) / f64::from(size.width)
    }

    pub fn vertical_scale(&self, size: PageSize) -> f64 {
        f64::from(self.height) / f64::from(size.height)
    }

    pub fn page_area(&self, region: PixelRect, size: PageSize) -> PageRect {
        let horizontal = self.horizontal_scale(size);
        let vertical = self.vertical_scale(size);
        PageRect {
            left: (f64::from(region.left) / horizontal) as f32,
            top: (f64::from(region.top) / vertical) as f32,
            right: (f64::from(region.right()) / horizontal) as f32,
            bottom: (f64::from(region.bottom()) / vertical) as f32,
        }
    }

    pub fn tiles_touching(
        &self,
        area: PageRect,
        size: PageSize,
    ) -> impl Iterator<Item = PixelRect> + use<> {
        let raster = *self;
        let tile_width = tile_edge(self.width, TILE_WIDTH_LIMIT);
        let tile_height = tile_edge(self.height, TILE_HEIGHT_LIMIT);
        let columns = touched(
            f64::from(area.left) * self.horizontal_scale(size),
            f64::from(area.right) * self.horizontal_scale(size),
            self.width,
            tile_width,
        );
        let rows = touched(
            f64::from(area.top) * self.vertical_scale(size),
            f64::from(area.bottom) * self.vertical_scale(size),
            self.height,
            tile_height,
        );
        rows.flat_map(move |row| {
            columns.clone().map(move |column| {
                let left = column * tile_width;
                let top = row * tile_height;
                PixelRect {
                    left,
                    top,
                    width: tile_width.min(raster.width - left),
                    height: tile_height.min(raster.height - top),
                }
            })
        })
    }

    pub fn bands(&self, height_limit: u32) -> impl Iterator<Item = PixelRect> + use<> {
        let raster = *self;
        (0..raster.height.div_ceil(height_limit)).map(move |index| {
            let top = index * height_limit;
            PixelRect {
                left: 0,
                top,
                width: raster.width,
                height: height_limit.min(raster.height - top),
            }
        })
    }
}

fn tile_edge(raster_edge: u32, limit: u32) -> u32 {
    raster_edge.div_ceil(raster_edge.div_ceil(limit))
}

pub(crate) fn touched(
    start: f64,
    end: f64,
    raster_edge: u32,
    tile_edge: u32,
) -> std::ops::Range<u32> {
    const TOLERANCE: f64 = 0.01;
    let limit = f64::from(raster_edge);
    let first = (start + TOLERANCE).floor().clamp(0.0, limit) as u32;
    let last = (end - TOLERANCE).ceil().clamp(0.0, limit) as u32;
    if first >= last {
        return 0..0;
    }
    first / tile_edge..last.div_ceil(tile_edge)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: PageSize = PageSize {
        width: 595.0,
        height: 842.0,
    };

    const EVERYTHING: PageRect = PageRect {
        left: 0.0,
        top: 0.0,
        right: 595.0,
        bottom: 842.0,
    };

    #[test]
    fn tiles_cover_the_page_exactly_once() {
        for scale in [0.1, 1.0, 2.0, 4.84, 7.3] {
            let raster = Raster::at_scale(A4, scale);
            let tiles: Vec<_> = raster.tiles_touching(EVERYTHING, A4).collect();
            let covered: u64 = tiles
                .iter()
                .map(|tile| u64::from(tile.width) * u64::from(tile.height))
                .sum();
            assert_eq!(
                covered,
                u64::from(raster.width) * u64::from(raster.height),
                "{scale}"
            );
            for (index, tile) in tiles.iter().enumerate() {
                assert!(tile.width <= TILE_WIDTH_LIMIT && tile.height <= TILE_HEIGHT_LIMIT);
                assert!(!tiles[..index].contains(tile));
            }
        }
    }

    #[test]
    fn only_touched_tiles_are_listed() {
        let raster = Raster::at_scale(A4, 64.0);
        let area = PageRect {
            left: 300.0,
            top: 400.0,
            right: 330.0,
            bottom: 420.0,
        };
        let tiles: Vec<_> = raster.tiles_touching(area, A4).collect();
        assert!((4..=16).contains(&tiles.len()), "{}", tiles.len());
        let union = tiles.iter().copied().reduce(|a, b| a.union(&b)).unwrap();
        let covered = raster.page_area(union, A4);
        assert!(covered.left <= area.left && covered.right >= area.right);
        assert!(covered.top <= area.top && covered.bottom >= area.bottom);
    }

    #[test]
    fn hopeless_sizes_and_areas_stay_harmless() {
        let endless = PageSize {
            width: f32::MAX,
            height: 1.0,
        };
        let raster = Raster::at_scale(endless, 100.0);
        assert!(raster.width >= 1 && raster.height >= 1);
        let outside = PageRect {
            left: -50.0,
            top: -50.0,
            right: -10.0,
            bottom: -10.0,
        };
        assert_eq!(
            Raster::at_scale(A4, 1.0)
                .tiles_touching(outside, A4)
                .count(),
            0
        );
        let nonsense = PageRect {
            left: f32::NAN,
            top: f32::NAN,
            right: f32::NAN,
            bottom: f32::NAN,
        };
        assert_eq!(
            Raster::at_scale(A4, 1.0)
                .tiles_touching(nonsense, A4)
                .count(),
            0
        );
    }

    #[test]
    fn bands_cover_the_height() {
        let raster = Raster {
            width: 100,
            height: 2500,
        };
        let bands: Vec<_> = raster.bands(1024).collect();
        assert_eq!(bands.len(), 3);
        assert_eq!(bands[2].top, 2048);
        assert_eq!(bands[2].bottom(), 2500);
    }
}
