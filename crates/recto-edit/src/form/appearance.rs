use crate::annotation::Alignment;
use crate::drawing::{Assets, Canvas, Color, Ink, TextRun, TextSource};
use crate::file::{Body, Dictionary, Value};
use crate::text::{
    DefaultAppearance, DocumentFont, FontFamily, Line, break_lines, normalize_line_ends,
};
use kurbo::{Affine, BezPath, Circle, Point, Rect, Shape};
use recto_document::decode_text_string;
use recto_document::hayro_syntax::object::{
    Array, Dict, Name, Object, ObjectIdentifier, Rect as PdfRect, Stream, String as PdfString,
};
use std::collections::HashMap;
use std::rc::Rc;

const LEADING: f64 = 1.156;
const FIT_TOLERANCE: f64 = 0.5;
const AUTOMATIC_HEIGHT_FACTOR: f64 = 1.35;
const SMALLEST_AUTOMATIC_SIZE: f64 = 4.0;
const LARGEST_AUTOMATIC_LINE_SIZE: f64 = 12.0;
const LARGEST_BORDER: f64 = 50.0;
const DIVIDER_LIMIT: usize = 500;
const SELECTION: Color = Color::new(153, 193, 218);

pub(super) struct Fonts<'a> {
    form_fonts: Option<Dict<'a>>,
    loaded: HashMap<(ObjectIdentifier, Vec<u8>), Rc<LoadedFont>>,
}

pub(super) struct LoadedFont {
    name: Vec<u8>,
    font: Option<DocumentFont>,
    resource: Value,
    family: FontFamily,
}

impl<'a> Fonts<'a> {
    pub fn new(form: Option<&Dict<'a>>) -> Self {
        Self {
            form_fonts: form.and_then(|form| fonts_below(form, "DR")),
            loaded: HashMap::new(),
        }
    }

    pub fn load(&mut self, name: Option<&[u8]>, widget: &Dict<'a>) -> Rc<LoadedFont> {
        let name = name.filter(|name| !name.is_empty()).unwrap_or(b"Helv");
        let own_fonts = fonts_below(widget, "DR");
        let drawn_fonts = widget
            .get::<Dict<'_>>("AP")
            .and_then(|appearance| appearance.get::<Stream<'_>>("N"))
            .and_then(|stream| fonts_below(stream.dict(), "Resources"));
        [own_fonts, self.form_fonts.clone(), drawn_fonts]
            .into_iter()
            .flatten()
            .find_map(|fonts| self.read(name, &fonts))
            .unwrap_or_else(|| Rc::new(LoadedFont::standard(name)))
    }

    fn read(&mut self, name: &[u8], fonts: &Dict<'_>) -> Option<Rc<LoadedFont>> {
        let entry = fonts.get_raw::<Object<'_>>(name)?;
        let key = entry
            .as_obj_ref()
            .map(|reference| (ObjectIdentifier::from(reference), name.to_vec()));
        if let Some(font) = key.as_ref().and_then(|key| self.loaded.get(key)) {
            return Some(font.clone());
        }
        let dictionary = fonts.get::<Dict<'_>>(name)?;
        let font = Rc::new(LoadedFont::from_document(
            name,
            &dictionary,
            Value::copy_entry(entry).ok()?,
        ));
        if let Some(key) = key {
            self.loaded.insert(key, font.clone());
        }
        Some(font)
    }
}

fn fonts_below<'a>(owner: &Dict<'a>, resources: &str) -> Option<Dict<'a>> {
    owner.get::<Dict<'_>>(resources)?.get::<Dict<'_>>("Font")
}

impl LoadedFont {
    fn from_document(name: &[u8], dictionary: &Dict<'_>, resource: Value) -> Self {
        let font = DocumentFont::load(dictionary);
        let family = font.as_ref().map_or_else(
            || {
                let base_name = dictionary.get::<Name<'_>>("BaseFont");
                let base_name = base_name.as_ref().map_or("", |name| name.as_str());
                DocumentFont::standard(base_name).family
            },
            |font| font.family,
        );
        Self {
            name: name.to_vec(),
            font,
            resource,
            family,
        }
    }

    fn standard(name: &[u8]) -> Self {
        let name_text = std::str::from_utf8(name).unwrap_or_default();
        let font = DocumentFont::standard(name_text);
        let base_font = match (font.family, name_text) {
            (_, "HeBo") => "Helvetica-Bold",
            (_, "TiBo") => "Times-Bold",
            (_, "TiIt") => "Times-Italic",
            (_, "TiBI") => "Times-BoldItalic",
            (FontFamily::Sans, _) => "Helvetica",
            (FontFamily::Serif, _) => "Times-Roman",
            (FontFamily::Monospace, _) => "Courier",
        };
        let font = DocumentFont::standard(base_font);
        Self {
            name: name.to_vec(),
            family: font.family,
            font: Some(font),
            resource: Dictionary::typed("Font")
                .with("Subtype", Value::name("Type1"))
                .with("BaseFont", Value::name(base_font))
                .with("Encoding", Value::name("WinAnsiEncoding"))
                .into(),
        }
    }

    pub fn source_for(&self, text: &str) -> TextSource<'_> {
        match &self.font {
            Some(font) if font.can_write(text) => TextSource::Document {
                font,
                name: &self.name,
                resource: &self.resource,
            },
            _ => TextSource::Bundled(self.family),
        }
    }
}

pub(super) struct WidgetFrame {
    bounds: Rect,
    matrix: Option<Affine>,
    background: Option<Ink>,
    border: Option<Ink>,
    border_width: f64,
    border_style: BorderStyle,
    mark: Option<u8>,
    caption: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BorderStyle {
    Solid,
    Dashed,
    Beveled,
    Inset,
    Underline,
}

impl WidgetFrame {
    pub fn of(widget: &Dict<'_>) -> Option<Self> {
        let area = widget.get::<PdfRect>("Rect")?;
        let (width, height) = (area.width(), area.height());
        if !(width.is_finite() && height.is_finite()) {
            return None;
        }
        let details = widget.get::<Dict<'_>>("MK").unwrap_or_default();
        let rotation = details.get::<i32>("R").unwrap_or_default().rem_euclid(360);
        let (bounds, matrix) = match rotation {
            90 => (
                (height, width),
                Some(Affine::new([0.0, 1.0, -1.0, 0.0, width, 0.0])),
            ),
            180 => (
                (width, height),
                Some(Affine::new([-1.0, 0.0, 0.0, -1.0, width, height])),
            ),
            270 => (
                (height, width),
                Some(Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, height])),
            ),
            _ => ((width, height), None),
        };
        let ink = |key: &str| {
            let components: Vec<f64> = details
                .get::<Array<'_>>(key)?
                .iter::<f64>()
                .take(5)
                .collect();
            Ink::from_components(&components)
        };
        let border = widget.get::<Dict<'_>>("BS");
        let border_width = border
            .as_ref()
            .and_then(|border| border.get::<f64>("W"))
            .or_else(|| widget.get::<Array<'_>>("Border")?.iter::<f64>().nth(2))
            .unwrap_or(1.0);
        let caption = details
            .get::<PdfString<'_>>("CA")
            .map(|caption| caption.as_bytes().to_vec())
            .unwrap_or_default();
        Some(Self {
            bounds: Rect::new(0.0, 0.0, bounds.0, bounds.1),
            matrix,
            background: ink("BG"),
            border: ink("BC"),
            border_width: if border_width.is_finite() {
                border_width.clamp(0.0, LARGEST_BORDER)
            } else {
                1.0
            },
            border_style: match border
                .and_then(|border| border.get::<Name<'_>>("S"))
                .as_deref()
            {
                Some(b"D") => BorderStyle::Dashed,
                Some(b"B") => BorderStyle::Beveled,
                Some(b"I") => BorderStyle::Inset,
                Some(b"U") => BorderStyle::Underline,
                _ => BorderStyle::Solid,
            },
            mark: caption.first().copied(),
            caption: decode_text_string(&caption),
        })
    }

    fn inset(&self) -> f64 {
        match self.border_style {
            BorderStyle::Beveled | BorderStyle::Inset => self.border_width * 2.0,
            _ => self.border_width,
        }
    }

    fn interior(&self) -> Rect {
        let inset = self
            .inset()
            .min(self.bounds.width() / 2.0)
            .min(self.bounds.height() / 2.0);
        self.bounds.inset(-inset)
    }

    fn padding(&self) -> f64 {
        self.inset() + self.border_width.clamp(1.0, 4.0)
    }

    fn paint(&self, canvas: &mut Canvas<'_>) {
        if let Some(background) = &self.background {
            canvas.fill(&self.bounds.to_path(0.1), background);
        }
        let Some(border) = self.border.as_ref().filter(|_| self.border_width > 0.0) else {
            return;
        };
        let width = self.border_width;
        let edge = self.bounds.inset(-width / 2.0);
        match self.border_style {
            BorderStyle::Underline => {
                let mut line = BezPath::new();
                line.move_to((self.bounds.x0, width / 2.0));
                line.line_to((self.bounds.x1, width / 2.0));
                canvas.stroke(&line, border, width);
            }
            BorderStyle::Dashed => {
                canvas.operators("q [3] 0 d\n");
                canvas.stroke(&edge.to_path(0.1), border, width);
                canvas.operators("Q\n");
            }
            BorderStyle::Beveled | BorderStyle::Inset => {
                let (light, dark) = match (&self.border_style, &self.background) {
                    (BorderStyle::Beveled, Some(background)) => {
                        (Color::WHITE, background.color.mixed_with(Color::BLACK, 0.4))
                    }
                    (BorderStyle::Beveled, None) => (Color::WHITE, Color::new(150, 150, 150)),
                    _ => (Color::new(128, 128, 128), Color::new(191, 191, 191)),
                };
                self.paint_bevel(canvas, light, dark);
                canvas.stroke(&edge.to_path(0.1), border, width);
            }
            BorderStyle::Solid => canvas.stroke(&edge.to_path(0.1), border, width),
        }
    }

    fn paint_bevel(&self, canvas: &mut Canvas<'_>, light: Color, dark: Color) {
        let outer = self.bounds.inset(-self.border_width);
        let inner = self.interior();
        let polygon = |points: [(f64, f64); 6]| {
            let mut path = BezPath::new();
            path.move_to(points[0]);
            for point in &points[1..] {
                path.line_to(*point);
            }
            path.close_path();
            path
        };
        let upper_left = polygon([
            (outer.x0, outer.y0),
            (outer.x0, outer.y1),
            (outer.x1, outer.y1),
            (inner.x1, inner.y1),
            (inner.x0, inner.y1),
            (inner.x0, inner.y0),
        ]);
        let lower_right = polygon([
            (outer.x1, outer.y1),
            (outer.x1, outer.y0),
            (outer.x0, outer.y0),
            (inner.x0, inner.y0),
            (inner.x1, inner.y0),
            (inner.x1, inner.y1),
        ]);
        canvas.fill(&upper_left, &light.into());
        canvas.fill(&lower_right, &dark.into());
    }

    fn finish(&self, canvas: Canvas<'_>) -> Body {
        canvas.finish(self.bounds, self.matrix).0
    }
}

pub(super) struct TextLook<'a> {
    pub frame: &'a WidgetFrame,
    pub font: &'a LoadedFont,
    pub appearance: &'a DefaultAppearance,
    pub alignment: Alignment,
}

pub(super) enum TextShape {
    SingleLine,
    Multiline,
    Comb(usize),
}

pub(super) fn draw_text_field(
    look: &TextLook<'_>,
    shape: &TextShape,
    text: &str,
    assets: &mut Assets,
) -> Body {
    let mut canvas = Canvas::new(assets, Affine::IDENTITY);
    look.frame.paint(&mut canvas);
    if let TextShape::Comb(cells) = shape {
        paint_dividers(look.frame, *cells, &mut canvas);
    }
    canvas.operators("/Tx BMC\n");
    if !text.is_empty() {
        canvas.operators("q\n");
        canvas.clip(look.frame.interior());
        paint_text(look, &plan_text(look, shape, text), &mut canvas);
        canvas.operators("Q\n");
    }
    canvas.operators("EMC\n");
    look.frame.finish(canvas)
}

pub(super) struct TextPlan<'a> {
    source: TextSource<'a>,
    pub size: f64,
    pub fits: bool,
    pieces: Vec<(String, Point)>,
}

pub(super) fn plan_text<'a>(look: &TextLook<'a>, shape: &TextShape, text: &str) -> TextPlan<'a> {
    let text = normalize_line_ends(text);
    match shape {
        TextShape::SingleLine => plan_line(look, text.replace('\n', " ")),
        TextShape::Multiline => plan_paragraphs(look, &text),
        TextShape::Comb(cells) => plan_comb(look, *cells, &text.replace('\n', " ")),
    }
}

fn paint_text(look: &TextLook<'_>, plan: &TextPlan<'_>, canvas: &mut Canvas<'_>) {
    for (text, origin) in &plan.pieces {
        canvas.text(
            plan.source,
            &TextRun {
                text,
                origin: *origin,
                size: plan.size,
                ink: &look.appearance.ink,
            },
        );
    }
}

fn aligned(alignment: Alignment, free: f64) -> f64 {
    match alignment {
        _ if free <= 0.0 => 0.0,
        Alignment::Left => 0.0,
        Alignment::Center => free / 2.0,
        Alignment::Right => free,
    }
}

fn centered_baseline(bounds: Rect, source: TextSource<'_>, size: f64) -> f64 {
    let height = (source.ascent() + source.descent()) * size;
    bounds.y0 + (bounds.height() - height) / 2.0 + source.descent() * size
}

fn size_for_height(frame: &WidgetFrame) -> f64 {
    (frame.bounds.height() / AUTOMATIC_HEIGHT_FACTOR).max(SMALLEST_AUTOMATIC_SIZE)
}

fn plan_line<'a>(look: &TextLook<'a>, text: String) -> TextPlan<'a> {
    let source = look.font.source_for(&text);
    let frame = look.frame;
    let room = (frame.bounds.width() - 2.0 * frame.padding()).max(0.0);
    let relative_width: f64 = text
        .chars()
        .map(|character| source.advance(character))
        .sum();
    let size = if look.appearance.size > 0.0 {
        look.appearance.size
    } else {
        let widest = if relative_width > 0.0 {
            room / relative_width
        } else {
            f64::INFINITY
        };
        size_for_height(frame)
            .min(widest)
            .max(SMALLEST_AUTOMATIC_SIZE)
    };
    let free = room - relative_width * size;
    let origin = Point::new(
        frame.padding() + aligned(look.alignment, free),
        centered_baseline(frame.bounds, source, size),
    );
    TextPlan {
        source,
        size,
        fits: free >= -FIT_TOLERANCE,
        pieces: vec![(text, origin)],
    }
}

fn plan_paragraphs<'a>(look: &TextLook<'a>, text: &str) -> TextPlan<'a> {
    let source = look.font.source_for(text);
    let frame = look.frame;
    let padding = frame.padding();
    let room = Rect::new(
        padding,
        padding,
        (frame.bounds.width() - padding).max(padding),
        (frame.bounds.height() - padding).max(padding),
    );
    let lines_at = |size: f64| -> Vec<Line> {
        break_lines(text, Some(room.width() / size), |character| {
            source.advance(character)
        })
    };
    let fits = |lines: &[Line], size: f64| {
        let gaps = lines.len().saturating_sub(1) as f64 * LEADING;
        (gaps + source.ascent() + source.descent()) * size <= room.height() + FIT_TOLERANCE
    };
    let mut size = if look.appearance.size > 0.0 {
        look.appearance.size
    } else {
        LARGEST_AUTOMATIC_LINE_SIZE
    };
    let mut lines = lines_at(size);
    if look.appearance.size <= 0.0 {
        while size > SMALLEST_AUTOMATIC_SIZE && !fits(&lines, size) {
            size -= 0.5;
            lines = lines_at(size);
        }
    }
    let fits = fits(&lines, size);
    let first = room.y1 - source.ascent().max(0.8) * size;
    let pieces = lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            let start = room.x0 + aligned(look.alignment, room.width() - line.width * size);
            let baseline = first - index as f64 * LEADING * size;
            (line.text, Point::new(start, baseline))
        })
        .take_while(|(_, origin)| origin.y + size >= 0.0)
        .collect();
    TextPlan {
        source,
        size,
        fits,
        pieces,
    }
}

fn plan_comb<'a>(look: &TextLook<'a>, cells: usize, text: &str) -> TextPlan<'a> {
    let source = look.font.source_for(text);
    let bounds = look.frame.bounds;
    let cell_width = bounds.width() / cells as f64;
    let size = if look.appearance.size > 0.0 {
        look.appearance.size
    } else {
        let widest = text
            .chars()
            .map(|character| source.advance(character))
            .fold(0.1, f64::max);
        size_for_height(look.frame)
            .min(cell_width / widest)
            .max(SMALLEST_AUTOMATIC_SIZE)
    };
    let count = text.chars().count();
    let first_cell = match look.alignment {
        Alignment::Left => 0,
        Alignment::Center => cells.saturating_sub(count) / 2,
        Alignment::Right => cells.saturating_sub(count),
    };
    let baseline = centered_baseline(bounds, source, size);
    let pieces = text
        .chars()
        .take(cells)
        .enumerate()
        .filter(|(_, character)| *character != ' ')
        .map(|(index, character)| {
            let free = cell_width - source.advance(character) * size;
            let start = cell_width * (first_cell + index) as f64 + free / 2.0;
            (character.to_string(), Point::new(start, baseline))
        })
        .collect();
    TextPlan {
        source,
        size,
        fits: count <= cells,
        pieces,
    }
}

fn paint_dividers(frame: &WidgetFrame, cells: usize, canvas: &mut Canvas<'_>) {
    let Some(border) = &frame.border else {
        return;
    };
    if frame.border_width <= 0.0 || !(2..=DIVIDER_LIMIT).contains(&cells) {
        return;
    }
    let mut lines = BezPath::new();
    for index in 1..cells {
        let position = frame.bounds.width() * index as f64 / cells as f64;
        lines.move_to((position, frame.border_width));
        lines.line_to((position, frame.bounds.y1 - frame.border_width));
    }
    canvas.operators("q\n");
    canvas.clip(frame.bounds);
    canvas.stroke(&lines, border, frame.border_width);
    canvas.operators("Q\n");
}

pub(super) fn draw_list(
    look: &TextLook<'_>,
    options: &[String],
    chosen: &[usize],
    first_visible: usize,
    assets: &mut Assets,
) -> Body {
    let frame = look.frame;
    let mut canvas = Canvas::new(assets, Affine::IDENTITY);
    frame.paint(&mut canvas);
    canvas.operators("/Tx BMC\nq\n");
    canvas.clip(frame.interior());
    let size = if look.appearance.size > 0.0 {
        look.appearance.size
    } else {
        LARGEST_AUTOMATIC_LINE_SIZE
    };
    let interior = frame.interior();
    let line_height = size * LEADING;
    let mut top = interior.y1;
    for (index, option) in options.iter().enumerate().skip(first_visible) {
        if top <= interior.y0 {
            break;
        }
        let row = Rect::new(interior.x0, top - line_height, interior.x1, top);
        if chosen.binary_search(&index).is_ok() {
            canvas.fill(&row.to_path(0.1), &SELECTION.into());
        }
        let option = option.replace('\n', " ");
        let source = look.font.source_for(&option);
        let width: f64 = option
            .chars()
            .map(|character| source.advance(character) * size)
            .sum();
        let room = frame.bounds.width() - 2.0 * frame.padding();
        canvas.text(
            source,
            &TextRun {
                text: &option,
                origin: Point::new(
                    frame.padding() + aligned(look.alignment, room - width),
                    centered_baseline(row, source, size),
                ),
                size,
                ink: &look.appearance.ink,
            },
        );
        top -= line_height;
    }
    canvas.operators("Q\nEMC\n");
    frame.finish(canvas)
}

pub(super) fn visible_rows(frame: &WidgetFrame, appearance: &DefaultAppearance) -> usize {
    let size = if appearance.size > 0.0 {
        appearance.size
    } else {
        LARGEST_AUTOMATIC_LINE_SIZE
    };
    ((frame.interior().height() / (size * LEADING)).floor() as usize).max(1)
}

pub(super) fn draw_caption(look: &TextLook<'_>, assets: &mut Assets) -> Body {
    let mut canvas = Canvas::new(assets, Affine::IDENTITY);
    look.frame.paint(&mut canvas);
    let caption = normalize_line_ends(&look.frame.caption).replace('\n', " ");
    if !caption.is_empty() {
        let centered = TextLook {
            alignment: Alignment::Center,
            ..*look
        };
        canvas.operators("q\n");
        canvas.clip(look.frame.interior());
        paint_text(&centered, &plan_line(&centered, caption), &mut canvas);
        canvas.operators("Q\n");
    }
    look.frame.finish(canvas)
}

pub(super) fn draw_toggle(
    frame: &WidgetFrame,
    is_radio: bool,
    is_on: bool,
    ink: &Ink,
    assets: &mut Assets,
) -> Body {
    let mut canvas = Canvas::new(assets, Affine::IDENTITY);
    let mark = frame.mark.unwrap_or(if is_radio { b'l' } else { b'4' });
    let center = frame.bounds.center();
    let side = frame.bounds.width().min(frame.bounds.height());
    if is_radio && mark == b'l' {
        let ring = Circle::new(center, (side - frame.border_width) / 2.0);
        if let Some(background) = &frame.background {
            canvas.fill(&ring.to_path(0.01), background);
        }
        if let Some(border) = frame.border.as_ref().filter(|_| frame.border_width > 0.0) {
            canvas.stroke(&ring.to_path(0.01), border, frame.border_width);
        }
    } else {
        frame.paint(&mut canvas);
    }
    if is_on {
        let room = (side - 2.0 * frame.inset()).max(1.0);
        let placement = Affine::translate(center.to_vec2()) * Affine::scale(room / 2.0);
        let shape = placement * mark_shape(mark);
        if matches!(mark, b'4' | b'8') {
            canvas.stroke(&shape, ink, room * 0.12);
        } else {
            canvas.fill(&shape, ink);
        }
    }
    frame.finish(canvas)
}

fn mark_shape(mark: u8) -> BezPath {
    let polygon = |points: &[(f64, f64)]| {
        let mut path = BezPath::new();
        path.move_to(points[0]);
        for point in &points[1..] {
            path.line_to(*point);
        }
        path
    };
    match mark {
        b'l' => Circle::new(Point::ZERO, 0.5).to_path(0.001),
        b'8' => {
            let mut cross = polygon(&[(-0.55, -0.55), (0.55, 0.55)]);
            cross.move_to((-0.55, 0.55));
            cross.line_to((0.55, -0.55));
            cross
        }
        b'n' => Rect::new(-0.55, -0.55, 0.55, 0.55).to_path(0.1),
        b'u' => {
            let mut diamond = polygon(&[(0.0, -0.75), (0.75, 0.0), (0.0, 0.75), (-0.75, 0.0)]);
            diamond.close_path();
            diamond
        }
        b'H' => {
            let points: Vec<(f64, f64)> = (0..10)
                .map(|index| {
                    let radius = if index % 2 == 0 { 0.8 } else { 0.32 };
                    let angle = f64::from(index) * std::f64::consts::PI / 5.0;
                    (radius * angle.sin(), radius * angle.cos())
                })
                .collect();
            let mut star = polygon(&points);
            star.close_path();
            star
        }
        _ => polygon(&[(-0.6, 0.0), (-0.2, -0.5), (0.6, 0.55)]),
    }
}
