use crate::session::Picture;
use gpui::{
    App, Bounds, Corners, DevicePixels, Pixels, RenderImage, Rgba, Size, Window, point, px, size,
};
use image::{Frame, RgbaImage};
use std::collections::HashMap;
use std::sync::Arc;

const MOST_PATCHES: usize = 6000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inks {
    pub paper: Rgba,
    pub ink: Rgba,
    pub surface: Rgba,
    pub text: Rgba,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    image: usize,
    region: (u32, u32, u32, u32),
    surface: u32,
}

struct Patch {
    image: Picture,
    used: bool,
}

#[derive(Default)]
pub struct Patches {
    kept: HashMap<Key, Patch>,
}

fn packed(color: Rgba) -> u32 {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

fn bgr(color: Rgba) -> [f32; 3] {
    [color.b, color.g, color.r]
}

fn recolored(bytes: &[u8], inks: Inks) -> Vec<u8> {
    let (paper, ink) = (bgr(inks.paper), bgr(inks.ink));
    let (surface, text) = (bgr(inks.surface), bgr(inks.text));
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| {
            let channel = |index: usize| {
                let value = f32::from(pixel[index]) / 255.0;
                let span = paper[index] - ink[index];
                let cover = if span.abs() < 0.01 {
                    0.0
                } else {
                    ((paper[index] - value) / span).clamp(0.0, 1.0)
                };
                let mixed = surface[index] + (text[index] - surface[index]) * cover;
                (mixed.clamp(0.0, 1.0) * 255.0).round() as u8
            };
            [channel(0), channel(1), channel(2), 255]
        })
        .collect()
}

fn cut(picture: &RenderImage, region: (u32, u32, u32, u32), inks: Inks) -> Option<Picture> {
    let bytes = picture.as_bytes(0)?;
    let stride = usize::try_from(picture.size(0).width.0).ok()? * 4;
    let (left, top, width, height) = region;
    let mut colors = Vec::with_capacity(width as usize * height as usize * 4);
    for row in top..top + height {
        let start = row as usize * stride + left as usize * 4;
        let line = bytes.get(start..start + width as usize * 4)?;
        colors.extend(recolored(line, inks));
    }
    let buffer = RgbaImage::from_raw(width, height, colors)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    region: (u32, u32, u32, u32),
    bounds: Bounds<Pixels>,
    ends_left: bool,
    ends_top: bool,
    ends_right: bool,
    ends_bottom: bool,
}

impl Piece {
    fn of(area: Bounds<Pixels>, place: Bounds<Pixels>, pixels: Size<DevicePixels>) -> Option<Self> {
        let (columns, rows) = (pixels.width.0 as f32, pixels.height.0 as f32);
        if place.is_empty() || columns < 1.0 || rows < 1.0 {
            return None;
        }
        let across = columns / place.size.width.as_f32();
        let down = rows / place.size.height.as_f32();
        let column = |x: Pixels| ((x - place.left()).as_f32() * across).round();
        let row = |y: Pixels| ((y - place.top()).as_f32() * down).round();
        let (left, right) = (column(area.left()), column(area.right()));
        let (top, bottom) = (row(area.top()), row(area.bottom()));
        let (from_x, to_x) = (left.max(0.0), right.min(columns));
        let (from_y, to_y) = (top.max(0.0), bottom.min(rows));
        if to_x <= from_x || to_y <= from_y {
            return None;
        }
        Some(Self {
            region: (
                from_x as u32,
                from_y as u32,
                (to_x - from_x) as u32,
                (to_y - from_y) as u32,
            ),
            bounds: Bounds {
                origin: place.origin + point(px(from_x / across), px(from_y / down)),
                size: size(px((to_x - from_x) / across), px((to_y - from_y) / down)),
            },
            ends_left: left >= 0.0,
            ends_top: top >= 0.0,
            ends_right: right <= columns,
            ends_bottom: bottom <= rows,
        })
    }

    fn outer_corners(&self, corners: Corners<Pixels>) -> Corners<Pixels> {
        let keep = |radius: Pixels, is_outer: bool| if is_outer { radius } else { px(0.0) };
        Corners {
            top_left: keep(corners.top_left, self.ends_left && self.ends_top),
            top_right: keep(corners.top_right, self.ends_right && self.ends_top),
            bottom_right: keep(corners.bottom_right, self.ends_right && self.ends_bottom),
            bottom_left: keep(corners.bottom_left, self.ends_left && self.ends_bottom),
        }
    }
}

impl Patches {
    pub fn paint(
        &mut self,
        area: Bounds<Pixels>,
        pictures: &[(Bounds<Pixels>, Picture)],
        inks: Inks,
        window: &mut Window,
    ) -> bool {
        self.paint_with(area, pictures, inks, Corners::default(), window)
    }

    pub fn paint_round(
        &mut self,
        area: Bounds<Pixels>,
        pictures: &[(Bounds<Pixels>, Picture)],
        inks: Inks,
        window: &mut Window,
    ) -> bool {
        self.paint_with(area, pictures, inks, Corners::all(px(2.0)), window)
    }

    fn paint_with(
        &mut self,
        area: Bounds<Pixels>,
        pictures: &[(Bounds<Pixels>, Picture)],
        inks: Inks,
        corners: Corners<Pixels>,
        window: &mut Window,
    ) -> bool {
        let mut covered = false;
        for (place, picture) in pictures {
            let Some(piece) = Piece::of(area, *place, picture.size(0)) else {
                continue;
            };
            let key = Key {
                image: picture.id.0,
                region: piece.region,
                surface: packed(inks.surface),
            };
            if !self.kept.contains_key(&key) {
                if self.kept.len() >= MOST_PATCHES {
                    return covered;
                }
                let Some(image) = cut(picture, piece.region, inks) else {
                    continue;
                };
                self.kept.insert(key, Patch { image, used: true });
            }
            let Some(patch) = self.kept.get_mut(&key) else {
                continue;
            };
            patch.used = true;
            let (bounds, corners) = (piece.bounds, piece.outer_corners(corners));
            covered |= window
                .paint_image(bounds, bounds, corners, patch.image.clone(), 0, false)
                .is_ok();
        }
        covered
    }

    pub fn sweep(&mut self, window: &mut Window, cx: &mut App) {
        self.kept.retain(|_, patch| {
            let keep = std::mem::take(&mut patch.used);
            if !keep {
                cx.drop_image(patch.image.clone(), Some(window));
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::rgb;

    #[test]
    fn keeps_the_text_and_changes_the_paper() {
        let inks = Inks {
            paper: rgb(0xffffff),
            ink: rgb(0x000000),
            surface: rgb(0xffab2e),
            text: rgb(0x1a1a1a),
        };
        let bytes = [255, 255, 255, 255, 0, 0, 0, 255, 128, 128, 128, 255];
        let colors = recolored(&bytes, inks);
        assert_eq!(&colors[..4], [0x2e, 0xab, 0xff, 255]);
        assert_eq!(&colors[4..8], [0x1a, 0x1a, 0x1a, 255]);
        assert!(colors[10] > 0x80 && colors[10] < 0xa0);
    }

    fn area(left: f32, top: f32, right: f32, bottom: f32) -> Bounds<Pixels> {
        Bounds::from_corners(point(px(left), px(top)), point(px(right), px(bottom)))
    }

    fn rounding(mark: Bounds<Pixels>, tile: Bounds<Pixels>) -> Option<[bool; 4]> {
        let pixels = size(
            DevicePixels((tile.size.width.as_f32() * 2.0) as i32),
            DevicePixels((tile.size.height.as_f32() * 2.0) as i32),
        );
        let corners = Piece::of(mark, tile, pixels)?.outer_corners(Corners::all(px(2.0)));
        Some(
            [
                corners.top_left,
                corners.top_right,
                corners.bottom_right,
                corners.bottom_left,
            ]
            .map(|radius| radius > px(0.0)),
        )
    }

    #[test]
    fn a_mark_across_four_tiles_is_round_only_outside() {
        let mark = area(80.0, 90.0, 130.0, 108.0);
        let (upper, lower) = ((0.0, 100.0), (100.0, 200.0));
        let tile = |x: (f32, f32), y: (f32, f32)| area(x.0, y.0, x.1, y.1);
        let expected = [
            (tile(upper, upper), [true, false, false, false]),
            (tile(lower, upper), [false, true, false, false]),
            (tile(lower, lower), [false, false, true, false]),
            (tile(upper, lower), [false, false, false, true]),
        ];
        for (tile, corners) in expected {
            assert_eq!(rounding(mark, tile), Some(corners));
        }
    }

    #[test]
    fn a_mark_inside_one_tile_is_round_everywhere() {
        let tile = area(0.0, 0.0, 100.0, 100.0);
        assert_eq!(
            rounding(area(10.0, 10.0, 60.0, 30.0), tile),
            Some([true; 4])
        );
        assert_eq!(
            rounding(area(40.0, 82.0, 100.0, 100.0), tile),
            Some([true; 4])
        );
        assert_eq!(rounding(area(100.0, 10.0, 140.0, 30.0), tile), None);
    }

    #[test]
    fn a_seam_beside_the_edge_of_a_mark_does_not_take_its_corners() {
        let mark = area(99.9, 10.0, 140.0, 30.0);
        let tile = |left: f32, right: f32| area(left, 0.0, right, 100.0);
        assert_eq!(rounding(mark, tile(0.0, 100.0)), None);
        assert_eq!(rounding(mark, tile(100.0, 200.0)), Some([true; 4]));
    }

    #[test]
    fn neighbouring_pieces_share_their_edge() {
        let mark = area(80.0, 90.0, 130.3, 108.0);
        let pixels = size(DevicePixels(125), DevicePixels(125));
        let left = Piece::of(mark, area(0.0, 0.0, 100.0, 100.0), pixels);
        let right = Piece::of(mark, area(100.0, 0.0, 200.0, 100.0), pixels);
        let edge = |piece: Option<Piece>| piece.map(|piece| piece.bounds);
        let (left, right) = (edge(left), edge(right));
        assert_eq!(
            left.map(|left| left.right()),
            right.map(|right| right.left())
        );
    }

    #[test]
    fn works_on_dark_pages_too() {
        let inks = Inks {
            paper: rgb(0x242426),
            ink: rgb(0xdedee0),
            surface: rgb(0x6d5c14),
            text: rgb(0xdedee0),
        };
        let colors = recolored(&[0x26, 0x24, 0x24, 255, 0xe0, 0xde, 0xde, 255], inks);
        assert_eq!(&colors[..3], [0x14, 0x5c, 0x6d]);
        assert_eq!(&colors[4..7], [0xe0, 0xde, 0xde]);
    }
}
