use crate::colors::{ReadingColors, Rgb, lightness, to_oklab};
use crate::pixels::BYTES_PER_PIXEL;
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, FillRule, Image, ImageData,
    ImageDrawProps, InterpreterCache, InterpreterSettings, LumaData, Paint, RenderContent,
    SoftMask, TransformExt, interpret_page,
};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::peniko::{Compose, Extend, Fill, ImageQuality, ImageSampler, Mix};
use hayro::vello_cpu::{self, ImageSource, PixelMetadata, Pixmap, RenderContext};
use kurbo::{Affine, BezPath, Rect, Shape};
use recto_document::hayro_syntax::object::{Dict, Name, Stream};
use recto_document::hayro_syntax::page::Page;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

const REMEMBERED_PAGES: usize = 256;
const FORM_DEPTH_LIMIT: usize = 8;
const FORM_COUNT_LIMIT: usize = 512;
const MARK_COUNT_LIMIT: usize = 512;
const SMALLEST_PHOTO_SHARE: f64 = 0.0005;
const SMALLEST_COVER_SHARE: f64 = 0.005;
const SAMPLES_PER_EDGE: u32 = 72;
const ALPHA_EDGE_LIMIT: u32 = 1024;
const SOFT_CHANGE: u8 = 24;
const DARK_PAGE_LIGHTNESS: f32 = 0.45;

#[derive(Default)]
pub(crate) struct Insights {
    pages: Mutex<HashMap<usize, Arc<Insight>>>,
}

impl Insights {
    pub fn known(&self, page: usize) -> Option<Arc<Insight>> {
        self.pages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&page)
            .cloned()
    }

    pub fn remember(&self, page: usize, insight: Insight) -> Arc<Insight> {
        let insight = Arc::new(insight);
        let mut pages = self.pages.lock().unwrap_or_else(PoisonError::into_inner);
        if pages.len() >= REMEMBERED_PAGES {
            pages.clear();
        }
        pages.insert(page, insight.clone());
        insight
    }
}

pub(crate) struct Insight {
    already_dark: bool,
    marks: Vec<Mark>,
}

struct Mark {
    kind: MarkKind,
    clips: Vec<ClipPath>,
}

enum MarkKind {
    Photo(Photo),
    PaintedOver(ClipPath),
}

struct Photo {
    to_page: Affine,
    width: u32,
    height: u32,
    alpha: Option<Arc<Pixmap>>,
}

impl Insight {
    pub const SAMPLE_EDGE: u32 = 96;

    pub fn gather(page: &Page<'_>, sample: &[u8]) -> Self {
        let marks = if shows_images(page) {
            find_marks(page)
        } else {
            Vec::new()
        };
        Self {
            already_dark: median_lightness(sample) < DARK_PAGE_LIGHTNESS,
            marks,
        }
    }

    pub fn wants(&self, colors: ReadingColors) -> bool {
        !(self.already_dark && colors.darkens())
    }

    pub fn has_photos(&self) -> bool {
        !self.marks.is_empty()
    }

    pub fn mark_photos(&self, context: &mut RenderContext, from_page: Affine) {
        for mark in &self.marks {
            for clip in &mark.clips {
                context.set_transform(from_page);
                context.set_fill_rule(fill_rule(clip.fill));
                context.push_clip_path(&clip.path);
            }
            match &mark.kind {
                MarkKind::Photo(photo) => photo.mark(context, from_page),
                MarkKind::PaintedOver(shape) => {
                    context.set_transform(from_page);
                    context.set_fill_rule(fill_rule(shape.fill));
                    context.set_paint(WHITE);
                    context.set_blend_mode(vello_cpu::peniko::BlendMode::new(
                        Mix::Normal,
                        Compose::DestOut,
                    ));
                    context.fill_path(&shape.path);
                    context.set_blend_mode(vello_cpu::peniko::BlendMode::default());
                }
            }
            for _ in &mark.clips {
                context.pop_clip();
            }
        }
        context.flush();
    }
}

impl Photo {
    fn mark(&self, context: &mut RenderContext, from_page: Affine) {
        context.set_fill_rule(Fill::NonZero);
        context.set_aliasing_threshold(Some(1));
        let to_target = from_page * self.to_page;
        let (width, height) = (f64::from(self.width), f64::from(self.height));
        if let Some(alpha) = &self.alpha {
            let (alpha_width, alpha_height) = (f64::from(alpha.width()), f64::from(alpha.height()));
            context.set_transform(
                to_target * Affine::scale_non_uniform(width / alpha_width, height / alpha_height),
            );
            context.set_paint(vello_cpu::Image {
                image: ImageSource::Pixmap(alpha.clone()),
                sampler: ImageSampler {
                    x_extend: Extend::Pad,
                    y_extend: Extend::Pad,
                    quality: ImageQuality::Medium,
                    alpha: 1.0,
                },
            });
            context.fill_rect(&Rect::new(0.0, 0.0, alpha_width, alpha_height));
        } else {
            context.set_transform(to_target);
            context.set_paint(WHITE);
            context.fill_rect(&Rect::new(0.0, 0.0, width, height));
        }
        context.set_aliasing_threshold(None);
    }
}

fn fill_rule(rule: FillRule) -> Fill {
    match rule {
        FillRule::NonZero => Fill::NonZero,
        FillRule::EvenOdd => Fill::EvenOdd,
    }
}

fn median_lightness(rgba: &[u8]) -> f32 {
    let mut levels = [0_usize; 256];
    let pixels = rgba.as_chunks::<BYTES_PER_PIXEL>().0;
    for [red, green, blue, _] in pixels {
        let level = (u32::from(*red) * 54 + u32::from(*green) * 183 + u32::from(*blue) * 19) >> 8;
        levels[level as usize] += 1;
    }
    let mut seen = 0;
    let median = levels.iter().position(|count| {
        seen += count;
        seen * 2 >= pixels.len()
    });
    let level = median.unwrap_or(255) as u8;
    lightness(Rgb::new(level, level, level))
}

fn shows_images(page: &Page<'_>) -> bool {
    let mut remaining = FORM_COUNT_LIMIT;
    names_images(
        &page.resources().x_objects,
        FORM_DEPTH_LIMIT,
        &mut remaining,
    )
}

fn names_images(x_objects: &Dict<'_>, remaining_depth: usize, remaining: &mut usize) -> bool {
    if remaining_depth == 0 {
        return false;
    }
    for name in x_objects.keys() {
        if *remaining == 0 {
            return true;
        }
        *remaining -= 1;
        let Some(stream) = x_objects.get::<Stream<'_>>(name.as_ref()) else {
            continue;
        };
        let dict = stream.dict();
        match dict.get::<Name<'_>>("Subtype").as_deref() {
            Some(b"Image") if !dict.get::<bool>("ImageMask").unwrap_or(false) => return true,
            Some(b"Form") => {
                let nested = dict
                    .get::<Dict<'_>>("Resources")
                    .and_then(|resources| resources.get::<Dict<'_>>("XObject"));
                if let Some(nested) = nested
                    && names_images(&nested, remaining_depth - 1, remaining)
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn find_marks(page: &Page<'_>) -> Vec<Mark> {
    let (width, height) = page.render_dimensions();
    let bounds = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        bounds,
        &InterpreterCache::new(),
        page.xref(),
        InterpreterSettings {
            render_content: RenderContent::PAGE,
            ..InterpreterSettings::default()
        },
    );
    let mut finder = PhotoFinder {
        bounds,
        clips: Vec::new(),
        see_through_groups: Vec::new(),
        marks: Vec::new(),
    };
    interpret_page(page, &mut context, &mut finder);
    finder.marks
}

struct PhotoFinder {
    bounds: Rect,
    clips: Vec<ClipPath>,
    see_through_groups: Vec<bool>,
    marks: Vec<Mark>,
}

impl PhotoFinder {
    fn share_of_page(&self, area: Rect) -> f64 {
        area.intersect(self.bounds).area() / self.bounds.area()
    }

    fn add(&mut self, kind: MarkKind) {
        if self.marks.len() < MARK_COUNT_LIMIT {
            self.marks.push(Mark {
                kind,
                clips: self.clips.clone(),
            });
        }
    }

    fn paint_over(&mut self, path: BezPath, fill: FillRule) {
        if !self.marks.is_empty()
            && !self.see_through_groups.contains(&true)
            && self.share_of_page(path.control_box()) >= SMALLEST_COVER_SHARE
        {
            self.add(MarkKind::PaintedOver(ClipPath { path, fill }));
        }
    }
}

impl Device<'_> for PhotoFinder {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'_>, mode: &DrawMode) {
        let (DrawMode::Fill(fill) | DrawMode::FillAndStroke(fill, _)) = mode else {
            return;
        };
        let opaque = props.soft_mask.is_none()
            && props.blend_mode == BlendMode::Normal
            && match &props.paint {
                Paint::Color(color) => color.to_rgba().to_rgba8()[3] == 255,
                Paint::Pattern(_) => true,
            };
        if opaque {
            self.paint_over(props.transform * path.clone(), *fill);
        }
    }

    fn push_clip_path(&mut self, clip: &ClipPath) {
        self.clips.push(clip.clone());
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'_>>,
        blend_mode: BlendMode,
        _: bool,
        _: bool,
    ) {
        self.see_through_groups
            .push(opacity < 1.0 || mask.is_some() || blend_mode != BlendMode::Normal);
    }

    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, '_>, _: DrawProps<'_>, _: &DrawMode) {}

    fn draw_image(&mut self, image: Image<'_, '_>, props: ImageDrawProps<'_>) {
        let Image::Raster(raster) = image else {
            return;
        };
        let dict = raster.stream().dict();
        let edge = |long: &str, short: &str| {
            dict.get::<u32>(long)
                .or_else(|| dict.get::<u32>(short))
                .unwrap_or(0)
        };
        let full = Rect::new(
            0.0,
            0.0,
            f64::from(edge("Width", "W")),
            f64::from(edge("Height", "H")),
        );
        let on_page = props.transform.transform_rect_bbox(full);
        if self.share_of_page(on_page) < SMALLEST_PHOTO_SHARE
            || self.marks.len() >= MARK_COUNT_LIMIT
        {
            return;
        }
        raster.with_rgba(
            |image, alpha| {
                if !keeps_its_colors(&image, alpha.as_ref()) {
                    if alpha.is_none() {
                        self.paint_over(props.transform * full.to_path(0.1), FillRule::NonZero);
                    }
                    return;
                }
                let (horizontal, vertical) = image.scale_factors();
                self.add(MarkKind::Photo(Photo {
                    to_page: props.transform
                        * Affine::scale_non_uniform(horizontal.into(), vertical.into()),
                    width: image.width(),
                    height: image.height(),
                    alpha: alpha.and_then(|alpha| shrunken_alpha(&alpha)).map(Arc::new),
                }));
            },
            Some((ALPHA_EDGE_LIMIT, ALPHA_EDGE_LIMIT)),
        );
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn pop_transparency_group(&mut self) {
        self.see_through_groups.pop();
    }
}

fn shrunken_alpha(alpha: &LumaData) -> Option<Pixmap> {
    let width = alpha.width.clamp(1, ALPHA_EDGE_LIMIT);
    let height = alpha.height.clamp(1, ALPHA_EDGE_LIMIT);
    let mut data = Vec::with_capacity(width as usize * height as usize * BYTES_PER_PIXEL);
    for y in 0..height {
        for x in 0..width {
            let value = *alpha.data.get(sample_index(
                (alpha.width, alpha.height),
                (width, height),
                (x, y),
            ))?;
            data.extend_from_slice(&[value; BYTES_PER_PIXEL]);
        }
    }
    Some(Pixmap::from_parts(
        data,
        u16::try_from(width).ok()?,
        u16::try_from(height).ok()?,
        PixelMetadata::default(),
    ))
}

fn sample_index(full: (u32, u32), grid: (u32, u32), cell: (u32, u32)) -> usize {
    let pick = |full: u32, grid: u32, cell: u32| {
        (u64::from(cell) * 2 + 1) * u64::from(full) / (u64::from(grid) * 2)
    };
    (pick(full.1, grid.1, cell.1) * u64::from(full.0) + pick(full.0, grid.0, cell.0)) as usize
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Impression {
    main_tone: f32,
    main_tone_share: f32,
    other_colors: f32,
    soft_changes: f32,
    soft_edges: f32,
}

fn keeps_its_colors(image: &ImageData, alpha: Option<&LumaData>) -> bool {
    let impression = impression_of(image, alpha);
    let softness_of_photos = if impression.main_tone_share > 0.8 {
        0.75
    } else {
        0.58
    };
    let photo = impression.soft_changes > softness_of_photos && impression.other_colors > 8.0;
    let shadow = impression.soft_edges > 0.5
        && impression.main_tone < 0.4
        && impression.main_tone_share > 0.9;
    let dark_picture = impression.main_tone < DARK_PAGE_LIGHTNESS && alpha.is_none();
    photo || shadow || dark_picture
}

fn impression_of(image: &ImageData, alpha: Option<&LumaData>) -> Impression {
    const TONES: usize = 32;
    let size = (image.width(), image.height());
    let grid = (
        size.0.clamp(1, SAMPLES_PER_EDGE),
        size.1.clamp(1, SAMPLES_PER_EDGE),
    );
    let mut tones = [0_usize; TONES];
    let mut colors: HashMap<(usize, i32, i32), usize> = HashMap::new();
    let color_at = |index: usize| match image {
        ImageData::Rgb(rgb) => rgb
            .data
            .get(index * 3..index * 3 + 3)
            .map(|sample| [sample[0], sample[1], sample[2]]),
        ImageData::Luma(luma) => luma.data.get(index).map(|level| [*level; 3]),
    };
    let mut changes = [(0_usize, 0_usize); TONES];
    let mut soft = 0;
    let mut total = 0;
    for y in 0..grid.1 {
        for x in 0..grid.0 {
            if let Some(alpha) = alpha {
                let index = sample_index((alpha.width, alpha.height), grid, (x, y));
                match alpha.data.get(index) {
                    None | Some(0..=8) => continue,
                    Some(9..=246) => soft += 1,
                    Some(_) => {}
                }
            }
            let index = sample_index(size, grid, (x, y));
            let Some(color) = color_at(index) else {
                continue;
            };
            let [tone, green_red, blue_yellow] =
                to_oklab(color.map(|channel| f32::from(channel) / 255.0));
            let tone = ((tone * TONES as f32) as usize).min(TONES - 1);
            let bucket = |value: f32| (value / 0.03).round() as i32;
            tones[tone] += 1;
            for neighbour in [index + 1, index + size.0 as usize] {
                if let Some(neighbour) = color_at(neighbour) {
                    let change = color
                        .iter()
                        .zip(neighbour)
                        .map(|(a, b)| a.abs_diff(b))
                        .max()
                        .unwrap_or_default();
                    changes[tone].0 += usize::from((1..=SOFT_CHANGE).contains(&change));
                    changes[tone].1 += 1;
                }
            }
            *colors
                .entry((tone, bucket(green_red), bucket(blue_yellow)))
                .or_default() += 1;
            total += 1;
        }
    }
    if total == 0 {
        return Impression::default();
    }
    let near = |center: usize| center.saturating_sub(1)..(center + 2).min(TONES);
    let share = |count: usize| count as f32 / total as f32;
    let main = (0..TONES)
        .max_by_key(|center| tones[near(*center)].iter().sum::<usize>())
        .unwrap_or_default();
    let main_count: usize = tones[near(main)].iter().sum();
    let others = total - main_count;
    let entropy: f32 = colors
        .iter()
        .filter(|((tone, _, _), _)| !near(main).contains(tone))
        .map(|(_, count)| {
            let share = *count as f32 / others as f32;
            -share * share.ln()
        })
        .sum();
    let (soft_changes, all_changes) = (0..TONES)
        .filter(|tone| !near(main).contains(tone))
        .map(|tone| changes[tone])
        .fold((0, 0), |sum, part| (sum.0 + part.0, sum.1 + part.1));
    Impression {
        soft_changes: soft_changes as f32 / all_changes.max(1) as f32,
        main_tone: (main as f32 + 0.5) / TONES as f32,
        main_tone_share: share(main_count),
        other_colors: if others == 0 { 0.0 } else { entropy.exp() },
        soft_edges: share(soft),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::colorful_photo;
    use hayro::hayro_interpret::RgbData;

    const WIDTH: usize = 240;
    const HEIGHT: usize = 180;

    fn keeps(
        color_at: impl Fn(usize, usize) -> [u8; 3],
        alpha: Option<&dyn Fn(usize) -> u8>,
    ) -> bool {
        let data = (0..WIDTH * HEIGHT)
            .flat_map(|at| color_at(at % WIDTH, at / WIDTH))
            .collect();
        let image = ImageData::Rgb(RgbData {
            data,
            width: WIDTH as u32,
            height: HEIGHT as u32,
            interpolate: false,
            scale_factors: (1.0, 1.0),
        });
        let alpha = alpha.map(|alpha_at| LumaData {
            data: (0..WIDTH * HEIGHT).map(|at| alpha_at(at % WIDTH)).collect(),
            width: WIDTH as u32,
            height: HEIGHT as u32,
            interpolate: false,
            scale_factors: (1.0, 1.0),
        });
        keeps_its_colors(&image, alpha.as_ref())
    }

    fn text_like(x: usize, y: usize) -> bool {
        (20..160).contains(&y) && y % 12 < 6 && (15..225).contains(&x) && x * 7 % 11 < 5
    }

    #[test]
    fn photos_keep_their_colors() {
        let photo = colorful_photo(WIDTH, HEIGHT);
        let at = |x: usize, y: usize| {
            let start = (y * WIDTH + x) * 3;
            [photo[start], photo[start + 1], photo[start + 2]]
        };
        assert!(keeps(at, None));
        let gray = |x, y| [at(x, y)[1]; 3];
        assert!(keeps(gray, None));
        let on_white = |x: usize, y: usize| {
            if x.abs_diff(120) < 50 && y.abs_diff(90) < 40 {
                at(x, y)
            } else {
                [255; 3]
            }
        };
        assert!(keeps(on_white, None));
    }

    #[test]
    fn scans_and_drawings_follow_the_page() {
        let scan = |x: usize, y: usize| {
            let grain = (x * 13 + y * 7) % 5;
            let level = if text_like(x, y) { 40 } else { 236 };
            [level + grain as u8, level, level - 8]
        };
        assert!(!keeps(scan, None));
        let bars = |x: usize, y: usize| match (x / 40, y > 60) {
            (1, true) => [208, 64, 48],
            (3, true) => [48, 112, 192],
            _ => [255; 3],
        };
        assert!(!keeps(bars, None));
    }

    #[test]
    fn dark_pictures_and_shadows_stay_dark_but_ink_follows_the_page() {
        let dark_window = |x, y| {
            if text_like(x, y) {
                [200; 3]
            } else {
                [30, 32, 40]
            }
        };
        assert!(keeps(dark_window, None));
        let black = |_, _| [0; 3];
        assert!(keeps(black, Some(&|x| (x * 254 / WIDTH) as u8)));
        assert!(!keeps(black, Some(&|x| if x % 9 < 3 { 255 } else { 0 })));
    }
}
