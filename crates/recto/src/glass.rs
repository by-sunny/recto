use crate::theme::{Palette, faded};
use gpui::{
    App, BorderStyle, Bounds, BoxShadow, Corners, Pixels, RenderImage, Rgba, Window, fill, point,
    px, quad, size, transparent_black,
};
use image::{Frame, RgbaImage};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

pub const DEFAULT_FROST: f32 = 0.66;
pub const CLEAREST: f32 = 0.2;
pub const MOST_FROSTED: f32 = 0.96;
const CELL: f32 = 4.0;
const HAIRLINE: f32 = 0.5;
const BLUR_REACH: f32 = 3.0;

pub fn blur_of(frost: f32) -> f32 {
    6.0 + frost * 26.0
}

pub fn denser(frost: f32, share: f32) -> f32 {
    frost + (1.0 - frost) * share
}

#[derive(Clone)]
pub struct SoftPicture {
    pub area: Bounds<Pixels>,
    pub image: Arc<RenderImage>,
    pub canvas: Option<Rgba>,
}

#[derive(Clone)]
pub struct Sheet {
    pub area: Bounds<Pixels>,
    pub pictures: Vec<SoftPicture>,
}

#[derive(Clone)]
pub struct Backdrop {
    pub canvas: Rgba,
    pub paper: Rgba,
    pub blur: f32,
    pub sheets: Vec<Sheet>,
}

#[derive(Debug, Clone, Copy)]
pub struct Cut {
    pub bounds: Bounds<Pixels>,
    pub corners: Corners<Pixels>,
    pub frost: f32,
    pub lift: f32,
    pub rim: f32,
    pub edge: f32,
    pub base: f32,
}

#[derive(Default)]
pub struct Pane {
    fingerprint: u64,
    image: Option<Arc<RenderImage>>,
}

impl Pane {
    pub fn paint(
        &mut self,
        cut: Cut,
        backdrop: &Backdrop,
        palette: &Palette,
        window: &mut Window,
        cx: &mut App,
    ) {
        if cut.bounds.size.width < px(1.0) || cut.bounds.size.height < px(1.0) {
            return;
        }
        let scale = window.scale_factor();
        let bounds = window.pixel_snap_bounds(cut.bounds);
        let corners = cut.corners.clamp_radii_for_quad_size(bounds.size);
        let grid = Grid::over(bounds, scale);
        self.refresh(&grid, backdrop, palette.tint, cut.frost, window, cx);
        let Some(image) = self.image.clone() else {
            return;
        };

        let device_pixel = px(1.0 / scale);
        let hairline = (HAIRLINE * scale).min(1.0);
        paint_shadows(bounds, corners, palette, cut.lift, window);
        window.paint_quad(quad(
            bounds.dilate(device_pixel),
            corners.map(|radius| {
                if *radius > px(0.0) {
                    *radius + device_pixel
                } else {
                    px(0.0)
                }
            }),
            transparent_black(),
            device_pixel,
            faded(palette.edge, hairline * cut.edge),
            BorderStyle::Solid,
        ));
        let _ = window.paint_image(bounds, grid.with_border(), corners, image, 0, false);
        window.paint_quad(quad(
            bounds,
            corners,
            transparent_black(),
            device_pixel,
            faded(palette.rim, hairline * cut.rim),
            BorderStyle::Solid,
        ));
        window.paint_quad(fill(
            Bounds {
                origin: point(bounds.left(), bounds.bottom()),
                size: size(bounds.size.width, device_pixel),
            },
            faded(palette.edge, hairline * cut.base),
        ));
        window.paint_inset_shadows(
            bounds,
            corners,
            &[
                BoxShadow::new(px(0.0), px(1.0), faded(palette.rim, cut.rim))
                    .blur_radius(px(0.5))
                    .spread_radius(px(-0.5))
                    .inset(),
            ],
        );
    }

    fn refresh(
        &mut self,
        grid: &Grid,
        backdrop: &Backdrop,
        tint: Rgba,
        frost: f32,
        window: &mut Window,
        cx: &mut App,
    ) {
        let fingerprint = grid.fingerprint(backdrop, tint, frost);
        if self.image.is_some() && self.fingerprint == fingerprint {
            return;
        }
        let bgra = grid.compose(backdrop, tint, frost);
        let (columns, rows) = (grid.columns as u32 + 2, grid.rows as u32 + 2);
        let Some(buffer) = RgbaImage::from_raw(columns, rows, bgra) else {
            return;
        };
        let image = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
        if let Some(old) = self.image.replace(image) {
            cx.drop_image(old, Some(window));
        }
        self.fingerprint = fingerprint;
    }
}

fn paint_shadows(
    bounds: Bounds<Pixels>,
    corners: Corners<Pixels>,
    palette: &Palette,
    lift: f32,
    window: &mut Window,
) {
    let contact = Rgba {
        a: 0.05,
        ..gpui::rgb(0)
    };
    window.paint_drop_shadows(
        bounds,
        corners,
        &[
            BoxShadow::new(px(0.0), px(10.0), faded(palette.shade, lift))
                .blur_radius(px(15.0))
                .spread_radius(px(-10.0)),
            BoxShadow::new(px(0.0), px(1.0), faded(contact, lift)).blur_radius(px(1.5)),
        ],
    );
}

struct Grid {
    bounds: Bounds<Pixels>,
    columns: usize,
    rows: usize,
}

type Color = [f32; 3];

fn color_of(color: Rgba) -> Color {
    [color.b, color.g, color.r]
}

impl Grid {
    fn over(bounds: Bounds<Pixels>, scale: f32) -> Self {
        let cells = |length: Pixels| ((length.as_f32() * scale / CELL).ceil() as usize).max(1);
        Self {
            bounds,
            columns: cells(bounds.size.width),
            rows: cells(bounds.size.height),
        }
    }

    fn cell(&self) -> (f32, f32) {
        (
            self.bounds.size.width.as_f32() / self.columns as f32,
            self.bounds.size.height.as_f32() / self.rows as f32,
        )
    }

    fn with_border(&self) -> Bounds<Pixels> {
        let (width, height) = self.cell();
        Bounds {
            origin: self.bounds.origin - point(px(width), px(height)),
            size: self.bounds.size + size(px(2.0 * width), px(2.0 * height)),
        }
    }

    fn fingerprint(&self, backdrop: &Backdrop, tint: Rgba, frost: f32) -> u64 {
        let mut hasher = DefaultHasher::new();
        let mut note = |value: f32| value.to_bits().hash(&mut hasher);
        for bounds in
            std::iter::once(&self.bounds).chain(backdrop.sheets.iter().flat_map(|sheet| {
                std::iter::once(&sheet.area)
                    .chain(sheet.pictures.iter().map(|picture| &picture.area))
            }))
        {
            note(bounds.origin.x.as_f32());
            note(bounds.origin.y.as_f32());
            note(bounds.size.width.as_f32());
            note(bounds.size.height.as_f32());
        }
        for color in [backdrop.canvas, backdrop.paper, tint] {
            color_of(color).into_iter().for_each(&mut note);
        }
        note(frost);
        note(backdrop.blur);
        for picture in backdrop.sheets.iter().flat_map(|sheet| &sheet.pictures) {
            picture.image.id.hash(&mut hasher);
        }
        hasher.finish()
    }

    fn compose(&self, backdrop: &Backdrop, tint: Rgba, frost: f32) -> Vec<u8> {
        let (columns, rows) = (self.columns + 2, self.rows + 2);
        let (width, height) = self.cell();
        let left = self.bounds.origin.x.as_f32() - width / 2.0;
        let top = self.bounds.origin.y.as_f32() - height / 2.0;
        let xs: Vec<f32> = (0..columns)
            .map(|column| left + width * column as f32)
            .collect();
        let ys: Vec<f32> = (0..rows).map(|row| top + height * row as f32).collect();
        let canvas = color_of(backdrop.canvas);
        let paper = color_of(backdrop.paper);
        let mut colors = vec![canvas; columns * rows];
        for sheet in &backdrop.sheets {
            let across = soft_steps(&xs, sheet.area.left(), sheet.area.right(), backdrop.blur);
            let down = soft_steps(&ys, sheet.area.top(), sheet.area.bottom(), backdrop.blur);
            let readers: Vec<_> = sheet
                .pictures
                .iter()
                .filter_map(PictureReader::new)
                .collect();
            for (row, y) in ys.iter().enumerate() {
                for (column, x) in xs.iter().enumerate() {
                    let seen = readers
                        .iter()
                        .rev()
                        .find_map(|reader| reader.color_at(*x, *y));
                    let color = &mut colors[row * columns + column];
                    let cover = across[column] * down[row];
                    for channel in 0..3 {
                        color[channel] += match seen {
                            Some((seen, Some(around))) => {
                                seen[channel]
                                    - around[channel]
                                    - (canvas[channel] - around[channel]) * cover
                            }
                            Some((seen, None)) => (seen[channel] - canvas[channel]) * cover,
                            None => (paper[channel] - canvas[channel]) * cover,
                        };
                    }
                }
            }
        }
        let tint = color_of(tint);
        colors
            .iter()
            .flat_map(|color| {
                let channel = |index: usize| {
                    let mixed = color[index] + (tint[index] - color[index]) * frost;
                    (mixed.clamp(0.0, 1.0) * 255.0).round() as u8
                };
                [channel(0), channel(1), channel(2), 255]
            })
            .collect()
    }
}

fn soft_steps(places: &[f32], from: Pixels, to: Pixels, blur: f32) -> Vec<f32> {
    let spread = (blur * std::f32::consts::SQRT_2).max(0.01);
    places
        .iter()
        .map(|place| {
            let (after, before) = (place - from.as_f32(), place - to.as_f32());
            if after < -blur * BLUR_REACH || before > blur * BLUR_REACH {
                return 0.0;
            }
            0.5 * (error_function(after / spread) - error_function(before / spread))
        })
        .collect()
}

fn error_function(value: f32) -> f32 {
    let size = value.abs();
    let slope = 1.0 / (1.0 + 0.470_47 * size);
    let share = slope * (0.348_024_2 + slope * (-0.095_879_8 + slope * 0.747_855_6));
    (1.0 - share * (-size * size).exp()).copysign(value)
}

struct PictureReader<'a> {
    bytes: &'a [u8],
    canvas: Option<Color>,
    columns: usize,
    rows: usize,
    left: f32,
    top: f32,
    across: f32,
    down: f32,
}

impl<'a> PictureReader<'a> {
    fn new(picture: &'a SoftPicture) -> Option<Self> {
        let bytes = picture.image.as_bytes(0)?;
        let pixels = picture.image.size(0);
        let columns = usize::try_from(pixels.width.0).ok()?;
        let rows = usize::try_from(pixels.height.0).ok()?;
        let area = picture.area;
        let fits = columns > 0 && rows > 0 && bytes.len() >= columns * rows * 4;
        (fits && !area.is_empty()).then(|| Self {
            bytes,
            canvas: picture.canvas.map(color_of),
            columns,
            rows,
            left: area.left().as_f32(),
            top: area.top().as_f32(),
            across: columns as f32 / area.size.width.as_f32(),
            down: rows as f32 / area.size.height.as_f32(),
        })
    }

    fn color_at(&self, x: f32, y: f32) -> Option<(Color, Option<Color>)> {
        let x = (x - self.left) * self.across;
        let y = (y - self.top) * self.down;
        if x < 0.0 || y < 0.0 || x >= self.columns as f32 || y >= self.rows as f32 {
            return None;
        }
        let (x, y) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
        let (column, row) = (x as usize, y as usize);
        let (right, below) = (
            (column + 1).min(self.columns - 1),
            (row + 1).min(self.rows - 1),
        );
        let (across, down) = (x.fract(), y.fract());
        let at = |column: usize, row: usize, channel: usize| {
            f32::from(self.bytes[(row * self.columns + column) * 4 + channel]) / 255.0
        };
        let color = std::array::from_fn(|channel| {
            let upper =
                at(column, row, channel) * (1.0 - across) + at(right, row, channel) * across;
            let lower =
                at(column, below, channel) * (1.0 - across) + at(right, below, channel) * across;
            upper * (1.0 - down) + lower * down
        });
        Some((color, self.canvas))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::rgb;

    fn area(left: f32, top: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(left), px(top)),
            size: size(px(width), px(height)),
        }
    }

    fn plain(width: u32, height: u32, value: u8) -> Arc<RenderImage> {
        let buffer = RgbaImage::from_pixel(width, height, image::Rgba([value, value, value, 255]));
        Arc::new(RenderImage::new(vec![Frame::new(buffer)]))
    }

    fn backdrop(sheets: Vec<Sheet>) -> Backdrop {
        Backdrop {
            canvas: rgb(0x808080),
            paper: rgb(0xffffff),
            blur: 10.0,
            sheets,
        }
    }

    #[test]
    fn shows_the_canvas_where_no_sheet_is() {
        let grid = Grid::over(area(0.0, 0.0, 40.0, 8.0), 1.0);
        let bytes = grid.compose(&backdrop(Vec::new()), rgb(0xffffff), 0.0);
        assert_eq!(bytes.len(), 12 * 4 * 4);
        assert!(bytes.chunks(4).all(|pixel| pixel == [128, 128, 128, 255]));
    }

    #[test]
    fn blurs_the_edge_of_a_sheet_that_has_no_picture_yet() {
        let sheet = Sheet {
            area: area(0.0, -500.0, 500.0, 1000.0),
            pictures: Vec::new(),
        };
        let grid = Grid::over(area(-100.0, 0.0, 200.0, 4.0), 1.0);
        let bytes = grid.compose(&backdrop(vec![sheet]), rgb(0xffffff), 0.0);
        let row: Vec<u8> = bytes[52 * 4..104 * 4]
            .chunks(4)
            .map(|pixel| pixel[0])
            .collect();
        assert!(row.is_sorted());
        assert_eq!((row[0], row[51]), (128, 255));
        let middle = i32::from(row[25]) + i32::from(row[26]);
        assert!((middle - 383).abs() <= 2);
    }

    #[test]
    fn takes_colors_from_pictures_and_mixes_in_the_tint() {
        let sheet = Sheet {
            area: area(0.0, 0.0, 100.0, 100.0),
            pictures: vec![SoftPicture {
                area: area(-20.0, -20.0, 140.0, 140.0),
                image: plain(70, 70, 0),
                canvas: Some(rgb(0x808080)),
            }],
        };
        let grid = Grid::over(area(10.0, 10.0, 40.0, 40.0), 1.0);
        let bytes = grid.compose(&backdrop(vec![sheet]), rgb(0xffffff), 0.5);
        assert!(bytes.chunks(4).all(|pixel| pixel == [128, 128, 128, 255]));
    }

    fn row_across_the_edge(backdrop: &Backdrop) -> Vec<i32> {
        let grid = Grid::over(area(-120.0, 0.0, 240.0, 4.0), 1.0);
        let bytes = grid.compose(backdrop, rgb(0xffffff), 0.0);
        let columns = grid.columns + 2;
        bytes[columns * 4..columns * 8]
            .chunks(4)
            .map(|pixel| i32::from(pixel[0]))
            .collect()
    }

    fn page_blurred_over(canvas: u8) -> SoftPicture {
        let (left, blur) = (-30.0, 10.0);
        let places: Vec<f32> = (0..230).map(|column| left + column as f32 + 0.5).collect();
        let cover = soft_steps(&places, px(0.0), px(500.0), blur);
        let image = RgbaImage::from_fn(230, 60, |column, _| {
            let canvas = f32::from(canvas);
            let value = canvas + (255.0 - canvas) * cover[column as usize];
            image::Rgba([
                value.round() as u8,
                value.round() as u8,
                value.round() as u8,
                255,
            ])
        });
        SoftPicture {
            area: area(left, -30.0, 230.0, 60.0),
            image: Arc::new(RenderImage::new(vec![Frame::new(image)])),
            canvas: Some(rgb(u32::from(canvas) * 0x0001_0101)),
        }
    }

    #[test]
    fn a_picture_made_over_another_canvas_shows_no_edge() {
        let sheet = |canvas| Sheet {
            area: area(0.0, -500.0, 500.0, 1000.0),
            pictures: vec![page_blurred_over(canvas)],
        };
        let own = row_across_the_edge(&backdrop(vec![sheet(0x80)]));
        for canvas in [0xec, 0x16] {
            let other = row_across_the_edge(&backdrop(vec![sheet(canvas)]));
            let apart = own.iter().zip(&other).map(|(a, b)| (a - b).abs()).max();
            assert!(apart <= Some(1), "{own:?} {other:?}");
        }
    }

    #[test]
    fn a_picture_that_ends_with_the_page_shows_no_edge() {
        let sheet = Sheet {
            area: area(0.0, -500.0, 500.0, 1000.0),
            pictures: vec![SoftPicture {
                area: area(0.0, -500.0, 500.0, 1000.0),
                image: plain(50, 100, 255),
                canvas: None,
            }],
        };
        let row = row_across_the_edge(&backdrop(vec![sheet]));
        let step = row.windows(2).map(|pair| (pair[1] - pair[0]).abs()).max();
        assert!(row.is_sorted());
        assert!(step < Some(24), "{row:?}");
    }

    #[test]
    fn changes_its_fingerprint_with_everything_it_depends_on() {
        let sheets = |left: f32| {
            vec![Sheet {
                area: area(left, 0.0, 100.0, 100.0),
                pictures: Vec::new(),
            }]
        };
        let grid = Grid::over(area(0.0, 0.0, 40.0, 40.0), 1.0);
        let white = rgb(0xffffff);
        let first = grid.fingerprint(&backdrop(sheets(0.0)), white, 0.5);
        assert_eq!(first, grid.fingerprint(&backdrop(sheets(0.0)), white, 0.5));
        assert_ne!(first, grid.fingerprint(&backdrop(sheets(1.0)), white, 0.5));
        assert_ne!(first, grid.fingerprint(&backdrop(sheets(0.0)), white, 0.6));
    }
}
