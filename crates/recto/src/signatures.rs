use crate::folders::create_private;
use crate::markup::raster::covered;
use image::{
    DynamicImage, GenericImageView, ImageFormat, ImageReader, Limits, RgbaImage, imageops,
};
use kurbo::{Affine, BezPath, Shape as _};
use recto_document::{PagePoint, PageRect};
use recto_edit::{AnnotationContent, Color, Picture};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use std::fmt::Write;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

pub static HANDWRITING: &[u8] = include_bytes!("../assets/fonts/Caveat-Regular.ttf");
pub const HANDWRITING_FAMILY: &str = "Caveat";

pub const MOST_KEPT: usize = 3;
const PLACED_WIDTH: f32 = 150.0;
const PLACED_HEIGHT: f32 = 42.0;
const STROKE_SHARE: f32 = 0.011;
const SMALLEST_SHARE_OF_EM: f64 = 0.02;
const LETTER_PIXELS: f64 = 190.0;
const WIDEST_PICTURE: u32 = 1100;
const LARGEST_SIDE: u32 = 12_000;
const LARGEST_FILE: u64 = 60 * 1024 * 1024;
const MOST_POINTS: usize = 40_000;
const PAPER_FROM: f32 = 0.62;
const INK_UNTIL: f32 = 0.34;
const VISIBLE: u8 = 24;
const INK_HEADER: &str = "recto-signature 1";

#[derive(Debug, Clone, PartialEq)]
pub enum Signature {
    Strokes {
        strokes: Vec<Vec<PagePoint>>,
        aspect: f32,
    },
    Picture(Picture),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub shape: Signature,
    pub file: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureTrouble {
    TooLarge,
    Unreadable,
    Empty,
}

pub fn system_folder() -> Option<PathBuf> {
    crate::folders::for_data("signatures")
}

impl Signature {
    pub fn from_strokes(strokes: &[Vec<PagePoint>]) -> Option<Self> {
        let points = || strokes.iter().flatten();
        let edge =
            |pick: fn(f32, f32) -> f32, of: fn(&PagePoint) -> f32| points().map(of).reduce(pick);
        let (left, right) = (edge(f32::min, |p| p.x)?, edge(f32::max, |p| p.x)?);
        let (top, bottom) = (edge(f32::min, |p| p.y)?, edge(f32::max, |p| p.y)?);
        let width = (right - left).max((bottom - top) * 0.5).max(1.0);
        Some(Self::Strokes {
            strokes: strokes
                .iter()
                .map(|stroke| {
                    stroke
                        .iter()
                        .map(|point| PagePoint {
                            x: (point.x - left) / width,
                            y: (point.y - top) / width,
                        })
                        .collect()
                })
                .collect(),
            aspect: ((bottom - top) / width).max(0.02),
        })
    }

    pub fn from_name(name: &str, color: Color) -> Option<Self> {
        let outline = outline_of(name)?;
        let bounds = outline.bounding_box();
        if !(bounds.width() > SMALLEST_SHARE_OF_EM && bounds.height() > SMALLEST_SHARE_OF_EM) {
            return None;
        }
        let scale = LETTER_PIXELS.min(f64::from(WIDEST_PICTURE) / bounds.width());
        let margin = 2.0;
        let width = (bounds.width() * scale + margin * 2.0).ceil() as usize;
        let height = (bounds.height() * scale + margin * 2.0).ceil() as usize;
        let transform = Affine::translate((margin, margin))
            * Affine::scale(scale)
            * Affine::translate((-bounds.x0, -bounds.y0));
        let coverage = covered(&outline, transform, width, height);
        let rgba = coverage
            .levels
            .iter()
            .flat_map(|level| [color.red, color.green, color.blue, *level])
            .collect();
        Picture::from_rgba(coverage.width as u32, coverage.height as u32, rgba)
            .ok()
            .map(Self::Picture)
    }

    pub fn from_file(path: &Path) -> Result<Self, PictureTrouble> {
        let size = fs::metadata(path)
            .map_err(|_| PictureTrouble::Unreadable)?
            .len();
        if size > LARGEST_FILE {
            return Err(PictureTrouble::TooLarge);
        }
        let bytes = fs::read(path).map_err(|_| PictureTrouble::Unreadable)?;
        let picture = decoded(&bytes)?;
        let picture = if picture.width().max(picture.height()) > WIDEST_PICTURE {
            picture.thumbnail(WIDEST_PICTURE, WIDEST_PICTURE)
        } else {
            picture
        };
        let picture = picture.to_rgba8();
        let picture = without_paper(picture);
        let picture = trimmed(&picture).ok_or(PictureTrouble::Empty)?;
        let (width, height) = picture.dimensions();
        Picture::from_rgba(width, height, picture.into_raw())
            .map(Self::Picture)
            .map_err(|_| PictureTrouble::Unreadable)
    }

    pub fn aspect(&self) -> f32 {
        match self {
            Self::Strokes { aspect, .. } => *aspect,
            Self::Picture(picture) => picture.height() as f32 / picture.width().max(1) as f32,
        }
    }

    pub fn placed_around(&self, center: PagePoint) -> AnnotationContent {
        let width = PLACED_WIDTH.min(PLACED_HEIGHT / self.aspect().max(0.01));
        let height = width * self.aspect();
        let (left, top) = (center.x - width / 2.0, center.y - height / 2.0);
        self.within(left, top, width)
    }

    pub fn within(&self, left: f32, top: f32, width: f32) -> AnnotationContent {
        match self {
            Self::Strokes { strokes, .. } => AnnotationContent::Ink {
                strokes: strokes
                    .iter()
                    .map(|stroke| {
                        stroke
                            .iter()
                            .map(|point| PagePoint {
                                x: left + point.x * width,
                                y: top + point.y * width,
                            })
                            .collect()
                    })
                    .collect(),
                width: width * STROKE_SHARE,
            },
            Self::Picture(picture) => AnnotationContent::Picture {
                area: PageRect {
                    left,
                    top,
                    right: left + width,
                    bottom: top + width * self.aspect(),
                },
                picture: Some(picture.clone()),
            },
        }
    }
}

struct Pen(BezPath);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), f64::from(y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), f64::from(y)));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0
            .quad_to((f64::from(cx), f64::from(cy)), (f64::from(x), f64::from(y)));
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.curve_to(
            (f64::from(ax), f64::from(ay)),
            (f64::from(bx), f64::from(by)),
            (f64::from(x), f64::from(y)),
        );
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

fn outline_of(name: &str) -> Option<BezPath> {
    let font = FontRef::new(HANDWRITING).ok()?;
    let units = f64::from(
        font.metrics(Size::unscaled(), LocationRef::default())
            .units_per_em,
    );
    let advances = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let outlines = font.outline_glyphs();
    let mut whole = BezPath::new();
    let mut x = 0.0;
    for character in name.chars() {
        let Some(glyph) = font.charmap().map(character) else {
            continue;
        };
        let mut pen = Pen(BezPath::new());
        if let Some(outline) = outlines.get(glyph) {
            let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
            outline.draw(settings, &mut pen).ok()?;
        }
        whole.extend(
            (Affine::translate((x, 0.0)) * pen.0)
                .elements()
                .iter()
                .copied(),
        );
        x += f64::from(advances.advance_width(glyph).unwrap_or_default());
    }
    Some(Affine::scale_non_uniform(1.0 / units, -1.0 / units) * whole)
}

fn decoded(bytes: &[u8]) -> Result<DynamicImage, PictureTrouble> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| PictureTrouble::Unreadable)?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err(PictureTrouble::Unreadable);
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| PictureTrouble::TooLarge)?;
    let turn = image::ImageDecoder::orientation(&mut decoder).ok();
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|error| match error {
        image::ImageError::Limits(_) => PictureTrouble::TooLarge,
        _ => PictureTrouble::Unreadable,
    })?;
    if let Some(turn) = turn {
        picture.apply_orientation(turn);
    }
    if picture.dimensions().0 == 0 {
        return Err(PictureTrouble::Unreadable);
    }
    Ok(picture)
}

fn brightness(pixel: &image::Rgba<u8>) -> f32 {
    let [red, green, blue, _] = pixel.0.map(f32::from);
    (red * 0.299 + green * 0.587 + blue * 0.114) / 255.0
}

fn without_paper(mut picture: RgbaImage) -> RgbaImage {
    if picture.pixels().any(|pixel| pixel.0[3] < 250) {
        return picture;
    }
    let mut levels: Vec<f32> = picture.pixels().map(brightness).collect();
    let paper_at = levels.len() * 3 / 4;
    let (_, paper, _) = levels.select_nth_unstable_by(paper_at, f32::total_cmp);
    let paper = paper.max(0.05);
    for pixel in picture.pixels_mut() {
        let level = brightness(pixel) / paper;
        let from = PAPER_FROM + 0.2;
        let ink = ((from - level) / (from - INK_UNTIL)).clamp(0.0, 1.0);
        pixel.0[3] = (ink * 255.0).round() as u8;
    }
    picture
}

fn trimmed(picture: &RgbaImage) -> Option<RgbaImage> {
    let mut edges: Option<(u32, u32, u32, u32)> = None;
    for (x, y, pixel) in picture.enumerate_pixels() {
        if pixel.0[3] < VISIBLE {
            continue;
        }
        let (left, top, right, bottom) = edges.unwrap_or((x, y, x, y));
        edges = Some((left.min(x), top.min(y), right.max(x), bottom.max(y)));
    }
    let (left, top, right, bottom) = edges?;
    let (width, height) = (right - left + 1, bottom - top + 1);
    Some(imageops::crop_imm(picture, left, top, width, height).to_image())
}

pub fn keep(folder: &Path, shape: &Signature) -> std::io::Result<PathBuf> {
    create_private(folder)?;
    let (bytes, extension) = match shape {
        Signature::Strokes { strokes, aspect } => (text_of(strokes, *aspect).into_bytes(), "ink"),
        Signature::Picture(picture) => {
            let rgba = picture.rgba().unwrap_or_default().to_vec();
            let buffer = RgbaImage::from_raw(picture.width(), picture.height(), rgba)
                .ok_or(std::io::ErrorKind::InvalidData)?;
            let mut bytes = Vec::new();
            buffer
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
                .map_err(std::io::Error::other)?;
            (bytes, "png")
        }
    };
    for number in 1..1000 {
        let path = folder.join(format!("{number:03}.{extension}"));
        let is_taken = ["ink", "png"]
            .iter()
            .any(|known| path.with_extension(known).exists());
        if is_taken {
            continue;
        }
        let mut options = fs::File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        std::io::Write::write_all(&mut file, &bytes)?;
        file.sync_all()?;
        return Ok(path);
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

fn text_of(strokes: &[Vec<PagePoint>], aspect: f32) -> String {
    let mut text = format!("{INK_HEADER}\n{aspect}\n");
    for stroke in strokes {
        for (index, point) in stroke.iter().enumerate() {
            let space = if index == 0 { "" } else { " " };
            let _ = write!(text, "{space}{:.5} {:.5}", point.x, point.y);
        }
        text.push('\n');
    }
    text
}

fn strokes_from(text: &str) -> Option<Signature> {
    let mut lines = text.lines();
    if lines.next()? != INK_HEADER {
        return None;
    }
    let in_range = |value: &f32| value.is_finite() && value.abs() < 100.0;
    let aspect: f32 = lines.next()?.parse().ok().filter(in_range)?;
    let mut strokes = Vec::new();
    let mut count = 0;
    for line in lines {
        let numbers: Option<Vec<f32>> = line
            .split(' ')
            .map(|number| number.parse().ok().filter(in_range))
            .collect();
        let numbers = numbers?;
        let (pairs, rest) = numbers.as_chunks::<2>();
        count += pairs.len();
        if !rest.is_empty() || pairs.is_empty() || count > MOST_POINTS {
            return None;
        }
        strokes.push(
            pairs
                .iter()
                .map(|[x, y]| PagePoint { x: *x, y: *y })
                .collect(),
        );
    }
    (!strokes.is_empty() && aspect > 0.0).then_some(Signature::Strokes { strokes, aspect })
}

pub fn read_all(folder: &Path) -> Vec<Kept> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|file| {
            let shape = match file.extension()?.to_str()? {
                "ink" => strokes_from(&fs::read_to_string(&file).ok()?)?,
                "png" => {
                    let picture = decoded(&fs::read(&file).ok()?).ok()?.to_rgba8();
                    let (width, height) = picture.dimensions();
                    Signature::Picture(Picture::from_rgba(width, height, picture.into_raw()).ok()?)
                }
                _ => return None,
            };
            Some(Kept {
                shape,
                file: Some(file),
            })
        })
        .take(MOST_KEPT)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("recto-signatures-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    fn strokes() -> Signature {
        let at = |x, y| PagePoint { x, y };
        let drawn = [
            vec![at(10.0, 20.0), at(60.0, 5.0), at(110.0, 55.0)],
            vec![at(40.0, 40.0)],
        ];
        Signature::from_strokes(&drawn).expect("a signature")
    }

    #[test]
    fn a_drawn_signature_is_kept_and_read_again() {
        let folder = folder("drawn");
        let first = keep(&folder, &strokes()).expect("kept");
        let name = Signature::from_name("Łucja Özgür", Color::BLACK).expect("a name");
        keep(&folder, &name).expect("kept");
        fs::write(folder.join("003.ink"), "recto-signature 1\n0.5\n1 NaN").expect("a broken one");
        let kept = read_all(&folder);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].file.as_deref(), Some(first.as_path()));
        assert!((kept[0].shape.aspect() - 0.5).abs() < 1e-4);
        assert_eq!(kept[1].shape, name);
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_signature_is_placed_around_a_point_in_a_sensible_size() {
        let content = strokes().placed_around(PagePoint { x: 300.0, y: 400.0 });
        let area = content.area().expect("an area");
        assert!((area.left + area.right - 600.0).abs() < 1.0);
        assert!(area.height() < 45.0 && area.width() > 80.0);
    }

    #[test]
    fn a_photo_loses_its_paper_and_its_margins() {
        let mut photo = RgbaImage::from_pixel(60, 40, image::Rgba([214, 210, 200, 255]));
        for x in 20..40 {
            for y in 18..22 {
                photo.put_pixel(x, y, image::Rgba([20, 30, 90, 255]));
            }
        }
        let signature = trimmed(&without_paper(photo)).expect("ink");
        assert_eq!(signature.dimensions(), (20, 4));
        assert_eq!(signature.get_pixel(3, 2).0, [20, 30, 90, 255]);
        let empty = RgbaImage::from_pixel(9, 9, image::Rgba([250, 250, 250, 255]));
        assert!(trimmed(&without_paper(empty)).is_none());
    }

    #[test]
    fn every_name_becomes_a_signature() {
        for name in ["Lena Berger", "Anna", "Jo", "x", "Żółć", "o."] {
            let signature = Signature::from_name(name, Color::BLACK);
            assert!(signature.is_some(), "{name}");
        }
    }

    #[test]
    fn a_name_without_letters_is_no_signature() {
        assert!(Signature::from_name("   ", Color::BLACK).is_none());
        assert!(Signature::from_name("", Color::BLACK).is_none());
    }
}
