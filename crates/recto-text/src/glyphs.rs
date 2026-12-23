use crate::area::{Frame, Tilt};
use crate::characters::{accented, from_windows_1252, is_accent, push_readable};
use crate::fonts::Fonts;
use crate::recognized::Doubt;
use crate::unread::{Sights, Unread};
use hayro_interpret::font::{Glyph as FontGlyph, GlyphRun, PositionedGlyph};
use hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro_interpret::hayro_syntax::object::{Dict, String as PdfString};
use hayro_interpret::hayro_syntax::page::Page;
use hayro_interpret::{
    BlendMode, CacheKey, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, RenderContent, SoftMask, interpret_page,
};
use kurbo::{Affine, BezPath, Point, Rect, Shape as _};
use recto_document::{PageGeometry, PageSize, decode_text_string};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::time::{Duration, Instant};

const UNITS_PER_EM: f64 = 1000.0;
const DEFAULT_ADVANCE: f32 = 0.5;
const LARGEST_COORDINATE: f64 = 1.0e6;
const SMALLEST_SIZE: f64 = 0.01;
const DEEPEST_MARKED_CONTENT: usize = 4096;
const CLOCK_INTERVAL: u32 = 256;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) glyphs: usize,
    pub(crate) drawing_operations: u32,
    pub(crate) duration: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            glyphs: 2_000_000,
            drawing_operations: 20_000_000,
            duration: Duration::from_secs(5),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlyphText {
    Removed,
    Continuation,
    Character(char),
    Several(u32),
    UnknownCode(u32),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Glyph {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) advance: f32,
    pub(crate) run: u32,
    pub(crate) text: GlyphText,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Run {
    pub(crate) direction: (f32, f32),
    pub(crate) mirrored: bool,
    pub(crate) size: f32,
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
    pub(crate) invisible: bool,
    pub(crate) recognized: bool,
    pub(crate) tilt: Tilt,
    pub(crate) font: u32,
    pub(crate) vertical: bool,
    pub(crate) synthetic_size: bool,
}

impl Run {
    pub(crate) fn recognized(
        direction: (f32, f32),
        size: f32,
        (ascent, descent): (f32, f32),
        tilt: Tilt,
    ) -> Self {
        Self {
            direction,
            mirrored: false,
            size,
            ascent,
            descent,
            invisible: true,
            recognized: true,
            tilt,
            font: 0,
            vertical: false,
            synthetic_size: false,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct PageGlyphs {
    pub(crate) glyphs: Vec<Glyph>,
    pub(crate) runs: Vec<Run>,
    pub(crate) strings: Vec<Box<str>>,
    pub(crate) complete: bool,
    pub(crate) unread: Option<Unread>,
    pub(crate) recognized: Option<Recognized>,
}

#[derive(Debug)]
pub(crate) struct Recognized {
    pub(crate) first_glyph: usize,
    pub(crate) doubts: Vec<Doubt>,
}

struct Stopped;

struct Replacement {
    first_glyph: usize,
    text: String,
}

struct Collector<'l> {
    limits: &'l Limits,
    started: Instant,
    operations: u32,
    page_area: Rect,
    clips: Vec<Rect>,
    marked_content: Vec<Option<Replacement>>,
    ignored_marked_content: usize,
    replacing: bool,
    fonts: Fonts,
    sights: Sights,
    page: PageGlyphs,
}

pub(crate) fn collect_glyphs<'a>(
    page: &Page<'a>,
    geometry: &PageGeometry,
    cache: &InterpreterCache<'a>,
    limits: &Limits,
) -> PageGlyphs {
    let size = geometry.size();
    let page_area = Rect::new(0.0, 0.0, size.width.into(), size.height.into());
    let mut collector = Collector {
        limits,
        started: Instant::now(),
        operations: 0,
        page_area,
        clips: Vec::new(),
        marked_content: Vec::new(),
        ignored_marked_content: 0,
        replacing: false,
        fonts: Fonts::default(),
        sights: Sights::default(),
        page: PageGlyphs::default(),
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let settings = InterpreterSettings {
            render_content: RenderContent::PAGE,
            ..InterpreterSettings::default()
        };
        let mut context = Context::new(
            geometry.user_space_to_page(),
            page_area,
            cache,
            page.xref(),
            settings,
        );
        interpret_page(page, &mut context, &mut collector);
    }));
    collector.finish(outcome.is_ok(), size)
}

impl Collector<'_> {
    fn spend(&mut self) {
        self.operations += 1;
        let out_of_time = self.operations.is_multiple_of(CLOCK_INTERVAL)
            && self.started.elapsed() > self.limits.duration;
        if out_of_time
            || self.operations > self.limits.drawing_operations
            || self.page.glyphs.len() > self.limits.glyphs
        {
            resume_unwind(Box::new(Stopped));
        }
    }

    fn visible_area(&self) -> Rect {
        self.clips.last().copied().unwrap_or(self.page_area)
    }

    fn push_clip(&mut self, area: Rect) {
        self.spend();
        let area = self.visible_area().intersect(area);
        self.clips.push(area);
    }

    fn finish(mut self, complete: bool, size: PageSize) -> PageGlyphs {
        self.fonts.finish(&mut self.page);
        self.page.complete = complete;
        self.page.unread = self.sights.unread_beside(&self.page, size);
        join_separate_accents(&mut self.page);
        self.page
    }

    fn read_text(&mut self, glyph: &PositionedGlyph<'_>, font: u32) -> GlyphText {
        let readable = match glyph.as_unicode() {
            Some(BfString::Char(character @ '\u{0021}'..='\u{007E}')) => {
                return GlyphText::Character(character);
            }
            Some(BfString::Char('\u{FFFD}' | '\0')) | None => return self.guess_text(glyph, font),
            Some(BfString::Char(character)) => {
                let mut readable = String::new();
                push_readable(character, &mut readable);
                readable
            }
            Some(BfString::String(text)) => {
                let mut readable = String::with_capacity(text.len());
                for character in text.chars() {
                    push_readable(character, &mut readable);
                }
                readable
            }
        };
        self.store(&readable)
    }

    fn guess_text(&mut self, glyph: &PositionedGlyph<'_>, font: u32) -> GlyphText {
        let from_font = match &**glyph {
            FontGlyph::Outline(outline) => self.fonts.character_of(font, outline),
            FontGlyph::Type3(_) => None,
        };
        match from_font {
            Some(character) => {
                let mut readable = String::new();
                push_readable(character, &mut readable);
                self.store(&readable)
            }
            None => GlyphText::UnknownCode(glyph.char_code()),
        }
    }

    fn store(&mut self, text: &str) -> GlyphText {
        let mut characters = text.chars();
        match (characters.next(), characters.next()) {
            (None, _) => GlyphText::Removed,
            (Some(only), None) => GlyphText::Character(only),
            _ => {
                self.page.strings.push(text.into());
                GlyphText::Several(self.page.strings.len() as u32 - 1)
            }
        }
    }

    fn append(&mut self, run: &GlyphRun<'_, '_>, to_page: Affine, invisible: bool) {
        let glyphs = run.glyphs();
        let Some((first, shape)) = glyphs
            .iter()
            .find_map(|glyph| Some((glyph, Shape::of(to_page * glyph.transform())?)))
        else {
            return;
        };
        let vertical = matches!(run.writing_mode(), WritingMode::Vertical);
        let font = self.fonts.index_of(first);
        let first_glyph = self.page.glyphs.len();
        let run_index = self.page.runs.len() as u32;
        let direction = if vertical {
            shape.vertical_direction()
        } else {
            shape.direction
        };
        let size = if vertical { shape.width } else { shape.height };
        self.page.runs.push(Run {
            direction: (direction.0 as f32, direction.1 as f32),
            mirrored: shape.mirrored,
            size: size as f32,
            ascent: 0.5,
            descent: 0.5,
            invisible,
            recognized: false,
            tilt: Tilt::default(),
            font,
            vertical,
            synthetic_size: matches!(&**first, FontGlyph::Type3(_)),
        });

        let area = self.visible_area();
        let stretched = !vertical && glyphs_are_stretched(glyphs);
        let mut natural_width = shape.width;
        if stretched {
            self.fonts.mark_stretched(font);
            natural_width = shape.height * horizontal_scale(glyphs, to_page, shape.height);
        } else if self.fonts.is_stretched(font) {
            natural_width = shape.height;
        }

        for glyph in glyphs {
            let transform = to_page * glyph.transform();
            let origin = if vertical {
                transform * Point::new(UNITS_PER_EM / 2.0, 880.0)
            } else {
                transform.translation().to_point()
            };
            if !(origin.x.abs() < LARGEST_COORDINATE && origin.y.abs() < LARGEST_COORDINATE) {
                continue;
            }
            let advance = if vertical {
                shape.height
            } else {
                natural_width * f64::from(advance_width(glyph)) / UNITS_PER_EM
            };
            let center = Point::new(
                origin.x + direction.0 * advance / 2.0 + shape.up.0 * size * 0.25,
                origin.y + direction.1 * advance / 2.0 + shape.up.1 * size * 0.25,
            );
            if !area.contains(center) {
                continue;
            }
            let text = self.read_text(glyph, font);
            if let (GlyphText::Character(character), FontGlyph::Outline(outline)) = (text, &**glyph)
            {
                self.fonts.sample(font, character, outline);
            }
            if let GlyphText::UnknownCode(code) = text {
                self.fonts.count_unknown(font, code);
            }
            self.page.glyphs.push(Glyph {
                x: origin.x as f32,
                y: origin.y as f32,
                advance: advance as f32,
                run: run_index,
                text,
            });
        }
        if vertical {
            fit_vertical_advances(&mut self.page.glyphs[first_glyph..], direction);
        }
        self.finish_run(first_glyph);
    }

    fn finish_run(&mut self, first_glyph: usize) {
        if self.page.glyphs.len() == first_glyph || self.repeats_previous_run(first_glyph) {
            self.page.glyphs.truncate(first_glyph);
            self.page.runs.pop();
            return;
        }
        let (direction, size) = match self.page.runs.last() {
            Some(run) => (run.direction, run.size),
            None => return,
        };
        let glyphs = &mut self.page.glyphs[first_glyph..];
        for index in 0..glyphs.len() {
            let glyph = glyphs[index];
            let has_no_width = glyph.advance.abs() < size * 0.001;
            if !has_no_width || is_mark(glyph.text) {
                continue;
            }
            let until_next = glyphs
                .get(index + 1)
                .map(|next| (next.x - glyph.x) * direction.0 + (next.y - glyph.y) * direction.1);
            glyphs[index].advance = match until_next {
                Some(distance) if distance > 0.0 => distance.min(size * DEFAULT_ADVANCE),
                _ => size * DEFAULT_ADVANCE,
            };
        }
    }

    fn repeats_previous_run(&self, first_glyph: usize) -> bool {
        let glyphs = &self.page.glyphs;
        let count = glyphs.len() - first_glyph;
        let Some(previous_start) = first_glyph.checked_sub(count) else {
            return false;
        };
        let previous = &glyphs[previous_start..first_glyph];
        let same_run = previous.first().map(|glyph| glyph.run) == previous.last().map(|g| g.run);
        same_run
            && previous.iter().zip(&glyphs[first_glyph..]).all(|(a, b)| {
                let same_place = (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01;
                same_place && self.page.same_text(a.text, b.text)
            })
    }
}

fn is_mark(text: GlyphText) -> bool {
    matches!(text, GlyphText::Character(character) if is_accent(character) || character == ' ')
}

struct Shape {
    direction: (f64, f64),
    up: (f64, f64),
    width: f64,
    height: f64,
    mirrored: bool,
}

impl Shape {
    fn of(transform: Affine) -> Option<Self> {
        let [a, b, c, d, _, _] = transform.as_coeffs();
        let across = a.hypot(b);
        let determinant = a * d - b * c;
        let width = across * UNITS_PER_EM;
        let height = determinant.abs() / across * UNITS_PER_EM;
        let usable = SMALLEST_SIZE..LARGEST_COORDINATE;
        if !usable.contains(&width) || !usable.contains(&height) {
            return None;
        }
        let direction = (a / across, b / across);
        let mirrored = determinant > 0.0;
        let up = if mirrored {
            (-direction.1, direction.0)
        } else {
            (direction.1, -direction.0)
        };
        Some(Self {
            direction,
            up,
            width,
            height,
            mirrored,
        })
    }

    fn vertical_direction(&self) -> (f64, f64) {
        (-self.up.0, -self.up.1)
    }
}

fn advance_width(glyph: &PositionedGlyph<'_>) -> f32 {
    let width = match &**glyph {
        FontGlyph::Outline(outline) => outline.advance_width(),
        FontGlyph::Type3(shape) => shape.advance_width(),
    };
    width.filter(|width| width.is_finite()).unwrap_or(0.0)
}

fn glyphs_are_stretched(glyphs: &[PositionedGlyph<'_>]) -> bool {
    glyphs.windows(2).any(|pair| {
        let first = pair[0].transform().as_coeffs()[0];
        let second = pair[1].transform().as_coeffs()[0];
        (first - second).abs() > first.abs() * 1.0e-4
    })
}

fn horizontal_scale(glyphs: &[PositionedGlyph<'_>], to_page: Affine, height: f64) -> f64 {
    let mut scales: Vec<f64> = glyphs
        .windows(2)
        .filter_map(|pair| {
            let from = to_page * pair[0].transform().translation().to_point();
            let to = to_page * pair[1].transform().translation().to_point();
            let expected = f64::from(advance_width(&pair[0])) / UNITS_PER_EM * height;
            (expected > 0.0).then(|| from.distance(to) / expected)
        })
        .filter(|scale| scale.is_finite())
        .collect();
    if scales.len() < 4 {
        return 1.0;
    }
    let middle = scales.len() / 2;
    let (_, median, _) = scales.select_nth_unstable_by(middle, f64::total_cmp);
    if (0.9..1.1).contains(median) || !(0.1..10.0).contains(median) {
        1.0
    } else {
        *median
    }
}

fn fit_vertical_advances(glyphs: &mut [Glyph], direction: (f64, f64)) {
    for index in 1..glyphs.len() {
        let next = glyphs[index];
        let glyph = &mut glyphs[index - 1];
        let distance =
            f64::from(next.x - glyph.x) * direction.0 + f64::from(next.y - glyph.y) * direction.1;
        if distance > 0.0 {
            glyph.advance = glyph.advance.min(distance as f32);
        }
    }
}

impl<'a> Device<'a> for Collector<'_> {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        self.spend();
        let points = path.elements().len();
        let is_filled = matches!(mode, DrawMode::Fill(_));
        if is_filled && self.sights.wants_outline(self.page.glyphs.len(), points) {
            let area = props.transform.transform_rect_bbox(path.bounding_box());
            let area = area.intersect(self.visible_area());
            self.sights.see_outline(area, points);
        }
    }

    fn draw_rect(&mut self, _: &Rect, _: DrawProps<'a>, _: &DrawMode) {
        self.spend();
    }

    fn push_clip_path(&mut self, clip_path: &ClipPath) {
        self.push_clip(clip_path.path.control_box());
    }

    fn push_clip_rect(&mut self, rect: &Rect) {
        self.push_clip(*rect);
    }

    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
        self.spend();
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        self.spend();
        let invisible = matches!(mode, DrawMode::Invisible);
        self.append(run, props.transform, invisible);
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.spend();
        let extent = Rect::new(0.0, 0.0, image.width().into(), image.height().into());
        let area = props.transform.transform_rect_bbox(extent);
        let area = area.intersect(self.visible_area());
        self.sights.see_picture(area, identity_of(&image, area));
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn pop_transparency_group(&mut self) {}

    fn begin_marked_content(&mut self, _: &[u8], properties: Option<&Dict<'_>>) {
        self.spend();
        if self.marked_content.len() >= DEEPEST_MARKED_CONTENT {
            self.ignored_marked_content += 1;
            return;
        }
        let replacement = properties
            .filter(|_| !self.replacing)
            .and_then(|properties| properties.get::<PdfString<'_>>(b"ActualText"))
            .map(|text| Replacement {
                first_glyph: self.page.glyphs.len(),
                text: decode_text_string(text.as_bytes()),
            });
        self.replacing |= replacement.is_some();
        self.marked_content.push(replacement);
    }

    fn end_marked_content(&mut self) {
        if self.ignored_marked_content > 0 {
            self.ignored_marked_content -= 1;
            return;
        }
        if let Some(Some(replacement)) = self.marked_content.pop() {
            self.replacing = false;
            self.page.replace_text(replacement);
        }
    }
}

fn identity_of(image: &Image<'_, '_>, area: Rect) -> u64 {
    let mut hasher = DefaultHasher::new();
    image.cache_key().hash(&mut hasher);
    for edge in [area.x0, area.y0, area.x1, area.y1] {
        (edge.round() as i64).hash(&mut hasher);
    }
    hasher.finish()
}

impl Recognized {
    pub(crate) fn doubt_of(&self, glyph: usize) -> Doubt {
        glyph
            .checked_sub(self.first_glyph)
            .and_then(|index| self.doubts.get(index))
            .copied()
            .unwrap_or(Doubt::NONE)
    }
}

impl PageGlyphs {
    pub(crate) fn area_of(&self, glyph: &Glyph) -> Rect {
        let run = &self.runs[glyph.run as usize];
        let frame = Frame::new(run.direction, run.mirrored);
        let (along, across) = (
            frame.along(glyph.x, glyph.y),
            frame.across(glyph.x, glyph.y),
        );
        let (start, end) = (
            along.min(along + glyph.advance),
            along.max(along + glyph.advance),
        );
        let (top, bottom) = (
            across - run.ascent * run.size,
            across + run.descent * run.size,
        );
        let area = frame.quad(start, end, top, bottom).bounds();
        Rect::new(
            area.left.into(),
            area.top.into(),
            area.right.into(),
            area.bottom.into(),
        )
    }

    fn same_text(&self, first: GlyphText, second: GlyphText) -> bool {
        match (first, second) {
            (GlyphText::Several(first), GlyphText::Several(second)) => {
                self.strings[first as usize] == self.strings[second as usize]
            }
            _ => first == second,
        }
    }

    pub(crate) fn push_text(&self, text: GlyphText, output: &mut String) {
        match text {
            GlyphText::Character(character) => output.push(character),
            GlyphText::Several(index) => output.push_str(&self.strings[index as usize]),
            GlyphText::UnknownCode(_) => output.push(char::REPLACEMENT_CHARACTER),
            GlyphText::Removed | GlyphText::Continuation => {}
        }
    }

    fn replace_text(&mut self, replacement: Replacement) {
        let mut wanted = String::with_capacity(replacement.text.len());
        for character in replacement.text.chars() {
            push_readable(character, &mut wanted);
        }
        let glyphs = replacement.first_glyph..self.glyphs.len();
        if glyphs.is_empty() {
            return;
        }
        let (glyphs, wanted) = self.without_common_ends(glyphs, &wanted);
        let characters: Vec<char> = wanted.chars().collect();
        let count = glyphs.len();
        for (position, index) in glyphs.enumerate() {
            let share = |position: usize| (characters.len() * position).div_ceil(count);
            let part = share(position)..share(position + 1);
            let text = match &characters[part] {
                [] if characters.is_empty() => GlyphText::Removed,
                [] => GlyphText::Continuation,
                [only] => GlyphText::Character(*only),
                several => {
                    self.strings.push(several.iter().collect());
                    GlyphText::Several(self.strings.len() as u32 - 1)
                }
            };
            self.glyphs[index].text = text;
        }
    }

    fn without_common_ends<'t>(
        &self,
        mut glyphs: Range<usize>,
        mut wanted: &'t str,
    ) -> (Range<usize>, &'t str) {
        let mut text = String::new();
        while let Some(glyph) = self.glyphs.get(glyphs.start).filter(|_| !glyphs.is_empty()) {
            text.clear();
            self.push_text(glyph.text, &mut text);
            let Some(rest) = wanted.strip_prefix(text.as_str()) else {
                break;
            };
            wanted = rest;
            glyphs.start += 1;
        }
        while let Some(glyph) = glyphs
            .end
            .checked_sub(1)
            .and_then(|last| self.glyphs.get(last).filter(|_| !glyphs.is_empty()))
        {
            text.clear();
            self.push_text(glyph.text, &mut text);
            let Some(rest) = wanted.strip_suffix(text.as_str()) else {
                break;
            };
            wanted = rest;
            glyphs.end -= 1;
        }
        (glyphs, wanted)
    }

    pub(crate) fn resolve_unknown(&mut self, codes_are_text: impl Fn(u32) -> bool) {
        for glyph in &mut self.glyphs {
            let GlyphText::UnknownCode(code) = glyph.text else {
                continue;
            };
            let font = self.runs[glyph.run as usize].font;
            glyph.text = match u8::try_from(code) {
                Ok(code) if codes_are_text(font) => GlyphText::Character(from_windows_1252(code)),
                _ => GlyphText::Character(char::REPLACEMENT_CHARACTER),
            };
        }
    }

    pub(crate) fn set_font_heights(&mut self, heights: impl Fn(u32) -> (f32, f32)) {
        let sizes = self.sizes_without_font_units();
        for run in &mut self.runs {
            if run.vertical {
                continue;
            }
            if let Some(size) = sizes
                .get(&run.size.to_bits())
                .filter(|_| run.synthetic_size)
            {
                run.size = *size;
            }
            (run.ascent, run.descent) = heights(run.font);
        }
    }

    fn sizes_without_font_units(&self) -> HashMap<u32, f32> {
        let mut advances: HashMap<u32, (f32, f32)> = HashMap::new();
        for glyph in &self.glyphs {
            let run = &self.runs[glyph.run as usize];
            if run.synthetic_size && glyph.advance > 0.0 {
                let (sum, count) = advances.entry(run.size.to_bits()).or_default();
                *sum += glyph.advance;
                *count += 1.0;
            }
        }
        advances
            .into_iter()
            .filter_map(|(bits, (sum, count))| {
                let average = sum / count;
                let plausible = (0.3..0.9).contains(&(average / f32::from_bits(bits)));
                (!plausible).then_some((bits, average * 2.0))
            })
            .collect()
    }
}

fn join_separate_accents(page: &mut PageGlyphs) {
    for index in 1..page.glyphs.len() {
        let (earlier, later) = (page.glyphs[index - 1], page.glyphs[index]);
        let (GlyphText::Character(first), GlyphText::Character(second)) =
            (earlier.text, later.text)
        else {
            continue;
        };
        let (accent, base, accent_is_first) = if is_accent(first) {
            (first, second, true)
        } else if is_accent(second) {
            (second, first, false)
        } else {
            continue;
        };
        let (accent_glyph, base_glyph) = if accent_is_first {
            (earlier, later)
        } else {
            (later, earlier)
        };
        let run = &page.runs[base_glyph.run as usize];
        let along = (accent_glyph.x - base_glyph.x) * run.direction.0
            + (accent_glyph.y - base_glyph.y) * run.direction.1;
        let across = (accent_glyph.y - base_glyph.y) * run.direction.0
            - (accent_glyph.x - base_glyph.x) * run.direction.1;
        let center = along + accent_glyph.advance / 2.0;
        let slack = run.size * 0.08;
        let is_over_base = center > -slack && center < base_glyph.advance + slack;
        if !is_over_base || across.abs() > run.size * 0.6 {
            continue;
        }
        if let Some(combined) = accented(base, accent) {
            let (kept, dropped) = if accent_is_first {
                (index, index - 1)
            } else {
                (index - 1, index)
            };
            page.glyphs[kept].text = GlyphText::Character(combined);
            page.glyphs[dropped].text = GlyphText::Removed;
        }
    }
}
