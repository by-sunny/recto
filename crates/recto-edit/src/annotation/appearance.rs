use crate::annotation::model::{
    Alignment, AnnotationContent, MarkupStyle, NOTE_SIZE, Quad, TextBox,
};
use crate::drawing::{Assets, Blend, Canvas, Color, Drawing, Ink, Picture, TextRun, TextSource};
use crate::file::Body;
use crate::text::{FontFamily, break_lines, face, normalize_line_ends};
use kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};
use recto_document::{PageGeometry, PagePoint, PageRect};

const TEXT_MARGIN: f64 = 2.0;
const LINE_SPACING: f64 = 1.2;
const DOT_LENGTH: f64 = 0.01;
const WAVES_PER_LINE: usize = 2000;
const WAVES_PER_ANNOTATION: usize = 20_000;

pub(crate) struct Appearance {
    pub area: Rect,
    pub stream: Body,
    pub drawing: Drawing,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Frame {
    pub background: Option<Ink>,
    pub border: Option<(Ink, f64)>,
}

pub(crate) struct Style<'a> {
    pub color: Color,
    pub opacity: f32,
    pub frame: &'a Frame,
    pub target: Target,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    File,
    Screen,
}

pub(crate) fn draw(
    content: &AnnotationContent,
    style: &Style<'_>,
    geometry: &PageGeometry,
    assets: &mut Assets,
) -> Option<Appearance> {
    match content {
        AnnotationContent::Markup {
            style: MarkupStyle::Highlight,
            quads,
        } => Some(draw_highlight(quads, style, geometry, assets)),
        AnnotationContent::Markup {
            style: MarkupStyle::Squiggly,
            quads,
        } => Some(draw_waves(quads, style, geometry, assets)),
        AnnotationContent::Markup {
            style: MarkupStyle::Underline,
            quads,
        } => Some(draw_lines(quads, 0.08, style, geometry, assets)),
        AnnotationContent::Markup {
            style: MarkupStyle::StrikeOut,
            quads,
        } => Some(draw_lines(quads, 0.41, style, geometry, assets)),
        AnnotationContent::Note { position } if style.target == Target::File => {
            Some(draw_note_for_file(*position, style, geometry, assets))
        }
        AnnotationContent::Note { .. } => {
            let area = content.area()?;
            Some(draw_upright(area, style, geometry, assets, draw_note))
        }
        AnnotationContent::Ink { strokes, width } => Some(draw_ink(
            strokes,
            f64::from(*width),
            style,
            geometry,
            assets,
        )),
        AnnotationContent::Text(text) => Some(draw_upright(
            text.area,
            style,
            geometry,
            assets,
            |canvas, size, style| draw_text(canvas, size, style, text),
        )),
        AnnotationContent::Picture {
            area,
            picture: Some(picture),
        } => Some(draw_upright(
            *area,
            style,
            geometry,
            assets,
            |canvas, size, _| draw_picture(canvas, size, picture),
        )),
        AnnotationContent::Picture { picture: None, .. }
        | AnnotationContent::Unsupported { .. } => None,
    }
}

struct UserQuad {
    bottom_left: Point,
    along: Vec2,
    up: Vec2,
}

impl UserQuad {
    fn of(quad: &Quad, geometry: &PageGeometry) -> Self {
        let bottom_left = geometry.point_to_user_space(quad.bottom_left);
        Self {
            bottom_left,
            along: geometry.point_to_user_space(quad.bottom_right) - bottom_left,
            up: geometry.point_to_user_space(quad.top_left) - bottom_left,
        }
    }

    fn line_width(&self) -> f64 {
        (self.up.hypot() * 0.07).clamp(0.4, 6.0)
    }

    fn at_height(&self, share: f64) -> (Point, Point) {
        let start = self.bottom_left + self.up * share;
        (start, start + self.along)
    }
}

fn draw_highlight(
    quads: &[Quad],
    style: &Style<'_>,
    geometry: &PageGeometry,
    assets: &mut Assets,
) -> Appearance {
    let mut path = BezPath::new();
    for quad in quads {
        let corners = [
            quad.top_left,
            quad.top_right,
            quad.bottom_right,
            quad.bottom_left,
        ]
        .map(|corner| geometry.point_to_user_space(corner));
        append_polygon(&mut path, corners);
    }
    let area = path.bounding_box();
    let mut canvas = Canvas::new(assets, geometry.user_space_to_page());
    canvas.set_effects(style.opacity, Blend::Multiply);
    canvas.fill(&path, &style.color.into());
    finish(canvas, area)
}

fn append_polygon(path: &mut BezPath, corners: [Point; 4]) {
    let doubled_area: f64 = (0..4)
        .map(|index| {
            corners[index]
                .to_vec2()
                .cross(corners[(index + 1) % 4].to_vec2())
        })
        .sum();
    let ordered: Vec<Point> = if doubled_area < 0.0 {
        corners.into_iter().rev().collect()
    } else {
        corners.to_vec()
    };
    path.move_to(ordered[0]);
    for corner in &ordered[1..] {
        path.line_to(*corner);
    }
    path.close_path();
}

fn draw_lines(
    quads: &[Quad],
    height: f64,
    style: &Style<'_>,
    geometry: &PageGeometry,
    assets: &mut Assets,
) -> Appearance {
    let mut path = BezPath::new();
    for quad in quads {
        let quad = UserQuad::of(quad, geometry);
        let (start, end) = quad.at_height(height);
        let half = direction_of(quad.up) * (quad.line_width() / 2.0);
        append_polygon(
            &mut path,
            [start + half, end + half, end - half, start - half],
        );
    }
    let area = path.bounding_box();
    let mut canvas = Canvas::new(assets, geometry.user_space_to_page());
    canvas.set_effects(style.opacity, Blend::Normal);
    canvas.fill(&path, &style.color.into());
    finish(canvas, area)
}

fn draw_waves(
    quads: &[Quad],
    style: &Style<'_>,
    geometry: &PageGeometry,
    assets: &mut Assets,
) -> Appearance {
    let mut path = BezPath::new();
    let mut width: f64 = 0.0;
    let most_waves = (WAVES_PER_ANNOTATION / quads.len().max(1)).clamp(1, WAVES_PER_LINE);
    for quad in quads {
        let quad = UserQuad::of(quad, geometry);
        width = width.max(quad.line_width() * 0.8);
        let step = (quad.up.hypot() * 0.12).max(1.0);
        let count = (quad.along.hypot() / step)
            .round()
            .clamp(1.0, most_waves as f64);
        let (start, _) = quad.at_height(0.05);
        for index in 0..=count as usize {
            let lift = if index % 2 == 0 { 0.0 } else { 0.1 };
            let point = start + quad.along * (index as f64 / count) + quad.up * lift;
            if index == 0 {
                path.move_to(point);
            } else {
                path.line_to(point);
            }
        }
    }
    let area = path.bounding_box().inflate(width, width);
    let mut canvas = Canvas::new(assets, geometry.user_space_to_page());
    canvas.set_effects(style.opacity, Blend::Normal);
    canvas.stroke(&path, &style.color.into(), width);
    finish(canvas, area)
}

fn draw_ink(
    strokes: &[Vec<PagePoint>],
    width: f64,
    style: &Style<'_>,
    geometry: &PageGeometry,
    assets: &mut Assets,
) -> Appearance {
    let mut path = BezPath::new();
    for stroke in strokes {
        let points: Vec<Point> = stroke
            .iter()
            .map(|point| geometry.point_to_user_space(*point))
            .collect();
        append_smooth_line(&mut path, &points);
    }
    let area = path.bounding_box().inflate(width / 2.0, width / 2.0);
    let mut canvas = Canvas::new(assets, geometry.user_space_to_page());
    canvas.set_effects(style.opacity, Blend::Normal);
    canvas.stroke(&path, &style.color.into(), width);
    finish(canvas, area.inflate(0.5, 0.5))
}

fn append_smooth_line(path: &mut BezPath, points: &[Point]) {
    let mut points = points.to_vec();
    points.dedup_by(|next, previous| next.distance_squared(*previous) < 1e-6);
    let Some(first) = points.first().copied() else {
        return;
    };
    path.move_to(first);
    if points.len() == 1 {
        path.line_to(first + Vec2::new(DOT_LENGTH, 0.0));
    }
    for index in 1..points.len() {
        let start = points[index - 1];
        let end = points[index];
        let before = points[index.saturating_sub(2)];
        let after = points[(index + 1).min(points.len() - 1)];
        path.curve_to(
            start + limited((end - before) / 6.0, start.distance(end)),
            end - limited((after - start) / 6.0, start.distance(end)),
            end,
        );
    }
}

fn limited(tangent: Vec2, length: f64) -> Vec2 {
    let longest = length / 3.0;
    if tangent.hypot() > longest {
        direction_of(tangent) * longest
    } else {
        tangent
    }
}

fn direction_of(vector: Vec2) -> Vec2 {
    let length = vector.hypot();
    if length > 0.0 {
        vector / length
    } else {
        Vec2::ZERO
    }
}

fn finish(canvas: Canvas<'_>, area: Rect) -> Appearance {
    let (stream, drawing) = canvas.finish(area, None);
    Appearance {
        area,
        stream,
        drawing,
    }
}

fn draw_upright(
    area: PageRect,
    style: &Style<'_>,
    geometry: &PageGeometry,
    assets: &mut Assets,
    paint: impl FnOnce(&mut Canvas<'_>, Rect, &Style<'_>),
) -> Appearance {
    let to_page = upright_frame(area);
    let bounds = Rect::new(0.0, 0.0, area.width().into(), area.height().into());
    let mut canvas = Canvas::new(assets, to_page);
    canvas.set_effects(style.opacity, Blend::Normal);
    paint(&mut canvas, bounds, style);
    let matrix = geometry.page_to_user_space() * to_page;
    let (stream, drawing) = canvas.finish(bounds, Some(matrix));
    Appearance {
        area: geometry.rect_to_user_space(area),
        stream,
        drawing,
    }
}

fn draw_note_for_file(
    position: PagePoint,
    style: &Style<'_>,
    geometry: &PageGeometry,
    assets: &mut Assets,
) -> Appearance {
    let size = f64::from(NOTE_SIZE);
    let corner = geometry.point_to_user_space(position);
    let bounds = Rect::new(0.0, 0.0, size, size);
    let mut canvas = Canvas::new(assets, Affine::IDENTITY);
    canvas.set_effects(style.opacity, Blend::Normal);
    draw_note(&mut canvas, bounds, style);
    let (stream, drawing) = canvas.finish(bounds, None);
    Appearance {
        area: Rect::new(corner.x, corner.y - size, corner.x + size, corner.y),
        stream,
        drawing,
    }
}

fn upright_frame(area: PageRect) -> Affine {
    Affine::new([1.0, 0.0, 0.0, -1.0, area.left.into(), area.bottom.into()])
}

fn draw_note(canvas: &mut Canvas<'_>, bounds: Rect, style: &Style<'_>) {
    let scale = Affine::scale(bounds.width() / f64::from(NOTE_SIZE));
    let mut bubble = BezPath::new();
    bubble.move_to((4.0, 5.0));
    bubble.line_to((5.0, 5.0));
    bubble.line_to((5.0, 1.5));
    bubble.line_to((9.0, 5.0));
    bubble.line_to((16.0, 5.0));
    bubble.curve_to((17.7, 5.0), (19.0, 6.3), (19.0, 8.0));
    bubble.line_to((19.0, 16.0));
    bubble.curve_to((19.0, 17.7), (17.7, 19.0), (16.0, 19.0));
    bubble.line_to((4.0, 19.0));
    bubble.curve_to((2.3, 19.0), (1.0, 17.7), (1.0, 16.0));
    bubble.line_to((1.0, 8.0));
    bubble.curve_to((1.0, 6.3), (2.3, 5.0), (4.0, 5.0));
    bubble.close_path();
    let mut lines = BezPath::new();
    for (height, end) in [(15.0, 15.0), (12.0, 15.0), (9.0, 11.0)] {
        lines.move_to((5.0, height));
        lines.line_to((end, height));
    }
    let outline = Ink::from(style.color.mixed_with(Color::BLACK, 0.5));
    canvas.fill(&(scale * &bubble), &style.color.into());
    canvas.stroke(&(scale * bubble), &outline, 0.8);
    canvas.stroke(&(scale * lines), &outline, 1.2);
}

fn draw_text(canvas: &mut Canvas<'_>, bounds: Rect, style: &Style<'_>, text: &TextBox) {
    if let Some(background) = &style.frame.background {
        canvas.fill(&bounds.to_path(0.1), background);
    }
    if let Some((ink, width)) = &style.frame.border {
        let inset = bounds.inset(-width / 2.0);
        canvas.stroke(&inset.to_path(0.1), ink, *width);
    }
    let ink = Ink::from(style.color);
    let size = f64::from(text.size);
    let source = TextSource::Bundled(text.font);
    let mut baseline = bounds.y1 - TEXT_MARGIN - source.ascent() * size;
    for line in lines_of(&text.text, text.font, size, bounds.width()) {
        let free = bounds.width() - 2.0 * TEXT_MARGIN - line.width * size;
        let indent = match text.alignment {
            Alignment::Left => 0.0,
            Alignment::Center => free / 2.0,
            Alignment::Right => free,
        };
        canvas.text(
            source,
            &TextRun {
                text: &line.text,
                origin: Point::new(TEXT_MARGIN + indent, baseline),
                size,
                ink: &ink,
            },
        );
        baseline -= LINE_SPACING * size;
        if baseline + source.ascent() * size < 0.0 {
            break;
        }
    }
}

fn lines_of(text: &str, font: FontFamily, size: f64, width: f64) -> Vec<crate::text::Line> {
    let limit = ((width - 2.0 * TEXT_MARGIN) / size).max(0.0);
    let face = face(font);
    break_lines(&normalize_line_ends(text), Some(limit), |character| {
        face.advance(character)
    })
}

pub fn text_box_height(text: &str, font: FontFamily, size: f32, width: f32) -> f32 {
    let size = f64::from(size.max(0.1));
    let lines = lines_of(text, font, size, width.into()).len().max(1);
    let face = face(font);
    let height = 2.0 * TEXT_MARGIN
        + (face.ascent() + face.descent()) * size
        + (lines - 1) as f64 * LINE_SPACING * size;
    height.ceil() as f32
}

fn draw_picture(canvas: &mut Canvas<'_>, bounds: Rect, picture: &Picture) {
    canvas.picture(picture, bounds);
}
