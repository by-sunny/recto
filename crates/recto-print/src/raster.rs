use crate::layout::{Sheet, Size};
use crate::paper::Margins;

const POINTS_PER_INCH: f64 = 72.0;
const FINEST_RESOLUTION: f64 = 600.0;
const MOST_PIXELS: f64 = 60_000_000.0;
const WHITE: u8 = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Device {
    pub width: i32,
    pub height: i32,
    pub left_offset: i32,
    pub top_offset: i32,
    pub printable_width: i32,
    pub printable_height: i32,
    pub horizontal_resolution: i32,
    pub vertical_resolution: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Gray,
    Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tile {
    pub target: Target,
    pub width: i32,
    pub height: i32,
    pub tone: Tone,
    pub bottom_up_rows: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

pub(crate) struct Band<'a> {
    pub top: u32,
    pub width: u32,
    pub height: u32,
    pub bgra: &'a [u8],
}

impl Tone {
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::Color => 3,
        }
    }
}

pub(crate) fn row_length(width: usize, tone: Tone) -> usize {
    (width * tone.bytes_per_pixel()).next_multiple_of(4)
}

impl Device {
    pub fn is_usable(self) -> bool {
        self.width > 0
            && self.height > 0
            && self.horizontal_resolution > 0
            && self.vertical_resolution > 0
    }

    pub fn sheet(self) -> Sheet {
        let across = |pixels: i32| f64::from(pixels) / self.horizontal();
        let down = |pixels: i32| f64::from(pixels) / self.vertical();
        let right = self.width - self.left_offset - self.printable_width;
        let bottom = self.height - self.top_offset - self.printable_height;
        Sheet {
            size: Size {
                width: across(self.width),
                height: down(self.height),
            },
            margins: Margins {
                left: across(self.left_offset.max(0)),
                top: down(self.top_offset.max(0)),
                right: across(right.max(0)),
                bottom: down(bottom.max(0)),
            },
        }
    }

    pub fn drawing_resolution(self) -> f32 {
        let finest = self.horizontal_resolution.max(self.vertical_resolution);
        let size = self.sheet().size;
        let square_inches = size.width * size.height / (POINTS_PER_INCH * POINTS_PER_INCH);
        f64::from(finest)
            .min(FINEST_RESOLUTION)
            .min((MOST_PIXELS / square_inches).sqrt()) as f32
    }

    fn can_print(self, target: Target) -> bool {
        target.width > 0
            && target.height > 0
            && target.left < self.printable_width
            && target.top < self.printable_height
            && target.left + target.width > 0
            && target.top + target.height > 0
    }

    fn horizontal(self) -> f64 {
        f64::from(self.horizontal_resolution) / POINTS_PER_INCH
    }

    fn vertical(self) -> f64 {
        f64::from(self.vertical_resolution) / POINTS_PER_INCH
    }

    pub fn tile(self, page: (u32, u32), band: &Band<'_>) -> Option<Tile> {
        let row_bytes = band.width as usize * 4;
        if row_bytes == 0 || band.bgra.len() != row_bytes * band.height as usize {
            return None;
        }
        let rows: Vec<&[u8]> = band.bgra.chunks_exact(row_bytes).collect();
        let is_marked = |row: &&[u8]| !row.iter().all(|value| *value == WHITE);
        let first = rows.iter().position(is_marked)?;
        let last = rows.iter().rposition(is_marked)?;
        let marked = &rows[first..=last];
        let is_white = |pixel: &[u8; 4]| pixel.iter().all(|value| *value == WHITE);
        let left = marked
            .iter()
            .filter_map(|row| {
                row.as_chunks::<4>()
                    .0
                    .iter()
                    .position(|pixel| !is_white(pixel))
            })
            .min()?;
        let right = marked
            .iter()
            .filter_map(|row| {
                row.as_chunks::<4>()
                    .0
                    .iter()
                    .rposition(|pixel| !is_white(pixel))
            })
            .max()?;
        let is_gray = marked.iter().all(|row| {
            row.as_chunks::<4>().0[left..=right]
                .iter()
                .all(|pixel| pixel[0] == pixel[1] && pixel[1] == pixel[2])
        });
        let tone = if is_gray { Tone::Gray } else { Tone::Color };
        let width = right - left + 1;
        let length = row_length(width, tone);
        let mut bottom_up_rows = Vec::with_capacity(length * marked.len());
        for row in marked.iter().rev() {
            let start = bottom_up_rows.len();
            for pixel in &row.as_chunks::<4>().0[left..=right] {
                bottom_up_rows.extend_from_slice(&pixel[..tone.bytes_per_pixel()]);
            }
            bottom_up_rows.resize(start + length, 0);
        }
        let across = |x: usize| scaled(x, self.width, page.0) - self.left_offset;
        let down = |y: usize| scaled(y, self.height, page.1) - self.top_offset;
        let top = band.top as usize + first;
        let target = Target {
            left: across(left),
            top: down(top),
            width: across(right + 1) - across(left),
            height: down(top + marked.len()) - down(top),
        };
        self.can_print(target).then_some(Tile {
            target,
            width: i32::try_from(width).ok()?,
            height: i32::try_from(marked.len()).ok()?,
            tone,
            bottom_up_rows,
        })
    }
}

fn scaled(position: usize, target: i32, source: u32) -> i32 {
    let exact = position as f64 * f64::from(target) / f64::from(source.max(1));
    exact.round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const LASER: Device = Device {
        width: 4960,
        height: 7016,
        left_offset: 100,
        top_offset: 120,
        printable_width: 4760,
        printable_height: 6776,
        horizontal_resolution: 600,
        vertical_resolution: 600,
    };

    const BORDERLESS: Device = Device {
        left_offset: 0,
        top_offset: 0,
        printable_width: 4960,
        printable_height: 7016,
        ..LASER
    };

    fn band(width: u32, height: u32, marks: &[(usize, usize, [u8; 3])]) -> Vec<u8> {
        let mut bgra = vec![255; (width * height * 4) as usize];
        for (x, y, color) in marks {
            let start = (y * width as usize + x) * 4;
            bgra[start..start + 3].copy_from_slice(color);
        }
        bgra
    }

    #[test]
    fn the_sheet_has_the_size_and_margins_of_the_device() {
        let sheet = LASER.sheet();
        assert!((sheet.size.width - 595.2).abs() < 0.01);
        assert!((sheet.size.height - 841.92).abs() < 0.01);
        assert!((sheet.margins.left - 12.0).abs() < 0.01);
        assert!((sheet.margins.right - 12.0).abs() < 0.01);
        assert!((sheet.margins.top - 14.4).abs() < 0.01);
        assert_eq!(LASER.drawing_resolution(), 600.0);
        let fine = Device {
            horizontal_resolution: 2400,
            ..LASER
        };
        assert_eq!(fine.drawing_resolution(), 600.0);
        let poster = Device {
            width: 4960 * 4,
            height: 7016 * 4,
            ..LASER
        };
        assert!((poster.drawing_resolution() - 197.0).abs() < 1.0);
    }

    #[test]
    fn only_the_marked_part_is_sent() {
        assert!(LASER.is_usable());
        assert!(!Device { width: 0, ..LASER }.is_usable());
        let pixels = band(4960, 8, &[(500, 2, [9, 9, 9]), (502, 4, [0, 0, 0])]);
        let tile = LASER
            .tile(
                (4960, 7016),
                &Band {
                    top: 1000,
                    width: 4960,
                    height: 8,
                    bgra: &pixels,
                },
            )
            .unwrap();
        assert_eq!((tile.width, tile.height, tile.tone), (3, 3, Tone::Gray));
        assert_eq!(
            tile.target,
            Target {
                left: 400,
                top: 882,
                width: 3,
                height: 3
            }
        );
        let expected = [255, 255, 0, 0, 255, 255, 255, 0, 9, 255, 255, 0];
        assert_eq!(tile.bottom_up_rows, expected);
    }

    #[test]
    fn colors_keep_their_channels() {
        let pixels = band(4, 1, &[(1, 0, [1, 2, 3])]);
        let part = Band {
            top: 0,
            width: 4,
            height: 1,
            bgra: &pixels,
        };
        let tile = BORDERLESS.tile((4960, 7016), &part).unwrap();
        assert_eq!(tile.tone, Tone::Color);
        assert_eq!(tile.bottom_up_rows, [1, 2, 3, 0]);
    }

    #[test]
    fn empty_or_broken_bands_are_left_out() {
        let empty = band(100, 10, &[]);
        let part = |height, bgra| Band {
            top: 0,
            width: 100,
            height,
            bgra,
        };
        assert_eq!(LASER.tile((100, 10), &part(10, &empty)), None);
        assert_eq!(LASER.tile((100, 10), &part(11, &empty)), None);
        assert_eq!(LASER.tile((100, 10), &part(0, &[])), None);
    }

    #[test]
    fn marks_outside_of_the_printable_area_are_left_out() {
        for (x, top, is_printed) in [(50, 3000, false), (150, 50, false), (150, 3000, true)] {
            let pixels = band(4960, 1, &[(x, 0, [0; 3])]);
            let part = Band {
                top,
                width: 4960,
                height: 1,
                bgra: &pixels,
            };
            let tile = LASER.tile((4960, 7016), &part);
            assert_eq!(tile.is_some(), is_printed, "{x} {top}");
        }
    }

    #[test]
    fn neighbouring_bands_meet_without_a_gap_at_uneven_resolutions() {
        let device = Device {
            horizontal_resolution: 300,
            vertical_resolution: 720,
            ..BORDERLESS
        };
        let page = (4000, 1003);
        let mut end = None;
        for top in (0..1000).step_by(7) {
            let pixels = band(4000, 7, &[(5, 0, [0; 3]), (5, 6, [0; 3])]);
            let part = Band {
                top,
                width: 4000,
                height: 7,
                bgra: &pixels,
            };
            let target = device.tile(page, &part).unwrap().target;
            assert!(end.is_none_or(|end| end == target.top));
            end = Some(target.top + target.height);
        }
    }
}
