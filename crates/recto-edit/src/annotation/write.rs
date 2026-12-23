use crate::annotation::appearance::{Appearance, Frame, Style, Target, draw};
use crate::annotation::model::{Annotation, AnnotationContent, MarkupStyle, TextBox};
use crate::annotation::read::{normal_appearance, read_area, read_border_width, read_components};
use crate::drawing::{Assets, Color, Ink};
use crate::file::{Body, Dictionary, StreamObject, Value, format_real};
use crate::text::FontFamily;
use crate::time::format_date;
use kurbo::{Affine, Point, Rect, Vec2};
use recto_document::hayro_syntax::object::{Array, Dict, ObjectIdentifier};
use recto_document::{PageGeometry, PagePoint, PageRect};

const PRINT: i64 = 1 << 2;
const NO_ZOOM: i64 = 1 << 3;
const NO_ROTATE: i64 = 1 << 4;
pub(super) const SIGNATURE_MARK: &str = "XXRectoSignature";

pub(crate) struct Rewritten {
    pub dictionary: Dictionary,
    pub is_redrawn: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Added {
    pub annotation: Annotation,
    pub name: String,
}

pub(crate) fn write_added(
    added: &Added,
    page: ObjectIdentifier,
    geometry: &PageGeometry,
    assets: &mut Assets,
    target: Target,
) -> Option<Dictionary> {
    let annotation = &added.annotation;
    let mut dictionary = Dictionary::typed("Annot")
        .with("Subtype", Value::name(subtype(&annotation.content)?))
        .with("P", page)
        .with("F", Value::Integer(PRINT))
        .with("NM", Value::text(&added.name));
    if let Some(modified) = annotation.modified {
        dictionary.set("CreationDate", Value::text(&format_date(modified)));
    }
    if let Some(author) = &annotation.author {
        dictionary.set("T", Value::text(author));
    }
    if matches!(annotation.content, AnnotationContent::Text(_)) {
        dictionary.set("IT", Value::name("FreeTextTypewriter"));
    } else if !annotation.comment.is_empty() {
        dictionary.set("Contents", Value::text(&annotation.comment));
    }
    if annotation.is_signature {
        dictionary.set(SIGNATURE_MARK, Value::Boolean(true));
    }
    write_date(&mut dictionary, annotation);
    redraw(
        &mut dictionary,
        annotation,
        &Frame::default(),
        geometry,
        assets,
        target,
    )?;
    Some(dictionary)
}

pub(crate) fn write_changed(
    source: &Dict<'_>,
    mut dictionary: Dictionary,
    before: &Annotation,
    after: &Annotation,
    geometry: &PageGeometry,
    assets: &mut Assets,
    target: Target,
) -> Rewritten {
    let kept = |dictionary| Rewritten {
        dictionary,
        is_redrawn: false,
    };
    if before.comment != after.comment {
        dictionary.set("Contents", Value::text(&after.comment));
        dictionary.remove("RC");
    }
    write_date(&mut dictionary, after);
    let same_style = before.color == after.color && before.opacity == after.opacity;
    if same_style && before.content == after.content {
        return kept(dictionary);
    }
    let offset = before
        .content
        .offset_to(&after.content)
        .filter(|_| same_style);
    if let Some(offset) = offset {
        shift(&mut dictionary, source, &after.content, offset, geometry);
        return kept(dictionary);
    }
    if let AnnotationContent::Picture {
        area,
        picture: None,
    } = &after.content
    {
        set_area(&mut dictionary, geometry.rect_to_user_space(*area));
        return kept(dictionary);
    }
    let frame = match &after.content {
        AnnotationContent::Text(_) => existing_frame(source, after.color),
        _ => Frame::default(),
    };
    for outdated in ["RC", "DS", "RD", "BE", "Path"] {
        dictionary.remove(outdated);
    }
    let is_redrawn = redraw(&mut dictionary, after, &frame, geometry, assets, target).is_some();
    Rewritten {
        dictionary,
        is_redrawn,
    }
}

fn subtype(content: &AnnotationContent) -> Option<&'static str> {
    Some(match content {
        AnnotationContent::Markup { style, .. } => match style {
            MarkupStyle::Highlight => "Highlight",
            MarkupStyle::Underline => "Underline",
            MarkupStyle::StrikeOut => "StrikeOut",
            MarkupStyle::Squiggly => "Squiggly",
        },
        AnnotationContent::Note { .. } => "Text",
        AnnotationContent::Ink { .. } => "Ink",
        AnnotationContent::Text(_) => "FreeText",
        AnnotationContent::Picture { .. } => "Stamp",
        AnnotationContent::Unsupported { .. } => return None,
    })
}

fn write_date(dictionary: &mut Dictionary, annotation: &Annotation) {
    if let Some(modified) = annotation.modified {
        dictionary.set("M", Value::text(&format_date(modified)));
    }
}

fn existing_frame(source: &Dict<'_>, color: Color) -> Frame {
    Frame {
        background: Ink::from_components(&read_components(source, "C")),
        border: read_border_width(source)
            .filter(|width| *width > 0.0)
            .map(|width| (Ink::from(color), width.min(20.0))),
    }
}

fn redraw(
    dictionary: &mut Dictionary,
    annotation: &Annotation,
    frame: &Frame,
    geometry: &PageGeometry,
    assets: &mut Assets,
    target: Target,
) -> Option<()> {
    let style = Style {
        color: annotation.color,
        opacity: annotation.opacity,
        frame,
        target,
    };
    let Appearance { area, stream, .. } = draw(&annotation.content, &style, geometry, assets)?;
    let stream = assets.objects.add(stream);
    dictionary.set("AP", Dictionary::new().with("N", stream));
    dictionary.remove("AS");
    dictionary.set("CA", Value::number(annotation.opacity.into()));
    set_area(dictionary, area);
    if !matches!(
        annotation.content,
        AnnotationContent::Text(_) | AnnotationContent::Picture { .. }
    ) {
        dictionary.set("C", Value::numbers(annotation.color.components()));
    }
    match &annotation.content {
        AnnotationContent::Markup { quads, .. } => {
            let numbers = quads
                .iter()
                .flat_map(|quad| quad.corners())
                .flat_map(|corner| user_space_numbers(corner, geometry));
            dictionary.set("QuadPoints", Value::numbers(numbers));
        }
        AnnotationContent::Note { .. } => {
            if !dictionary.contains("Name") {
                dictionary.set("Name", Value::name("Comment"));
            }
            let flags = match dictionary.get("F") {
                Some(Value::Integer(flags)) => *flags,
                _ => 0,
            };
            dictionary.set("F", Value::Integer(flags | NO_ZOOM | NO_ROTATE));
        }
        AnnotationContent::Ink { strokes, width } => {
            write_strokes(dictionary, strokes, geometry);
            dictionary.set(
                "BS",
                Dictionary::new()
                    .with("W", Value::number((*width).into()))
                    .with("S", Value::name("S")),
            );
            dictionary.remove("Border");
        }
        AnnotationContent::Text(text) => {
            describe_text(dictionary, text, annotation.color, geometry);
            if frame.border.is_none() {
                dictionary.set("BS", Dictionary::new().with("W", Value::Integer(0)));
            }
        }
        AnnotationContent::Picture { .. } => dictionary.set("Name", Value::name("Picture")),
        AnnotationContent::Unsupported { .. } => {}
    }
    Some(())
}

fn describe_text(
    dictionary: &mut Dictionary,
    text: &TextBox,
    color: Color,
    geometry: &PageGeometry,
) {
    let font = match text.font {
        FontFamily::Sans => "Helv",
        FontFamily::Serif => "TiRo",
        FontFamily::Monospace => "Cour",
    };
    let [red, green, blue] = color.components().map(format_real);
    let appearance = format!(
        "/{font} {} Tf {red} {green} {blue} rg",
        format_real(text.size.into())
    );
    dictionary.set("DA", Value::text(&appearance));
    dictionary.set("Q", Value::Integer(text.alignment.quadding()));
    dictionary.set("Contents", Value::text(&text.text));
    let rotation = text_rotation(geometry);
    if rotation == 0 {
        dictionary.remove("Rotate");
    } else {
        dictionary.set("Rotate", Value::Integer(rotation));
    }
}

pub(crate) fn turns_with_page(geometry: &PageGeometry) -> bool {
    text_rotation(geometry) != 0
}

pub(crate) fn keep_upright(
    dictionary: &mut Dictionary,
    source: &Dict<'_>,
    geometry: &PageGeometry,
    assets: &mut Assets,
) {
    let area = match dictionary.get("Rect") {
        Some(Value::Array(numbers)) => numbers_of(numbers),
        _ => None,
    }
    .or_else(|| read_area(source));
    let (Some(area), Some(stream)) = (area, normal_appearance(source)) else {
        return;
    };
    let Ok(mut form) = Dictionary::copy_of(stream.dict()) else {
        return;
    };
    let corner = geometry.point_to_page(Point::new(area.x0, area.y1));
    let upright = PageRect {
        left: corner.x,
        top: corner.y,
        right: corner.x + area.width() as f32,
        bottom: corner.y + area.height() as f32,
    };
    let turn = (geometry.page_to_user_space() * Affine::FLIP_Y).with_translation(Vec2::ZERO);
    let own = stream
        .dict()
        .get::<[f64; 6]>("Matrix")
        .map_or(Affine::IDENTITY, Affine::new);
    form.remove("Length");
    form.set("Matrix", Value::numbers((turn * own).as_coeffs()));
    let stream = assets.objects.add(Body::Stream(StreamObject {
        dictionary: form,
        data: stream.raw_data().into_owned(),
    }));
    dictionary.set("AP", Dictionary::new().with("N", stream));
    dictionary.remove("AS");
    set_area(dictionary, geometry.rect_to_user_space(upright));
}

fn numbers_of(values: &[Value]) -> Option<Rect> {
    let numbers: Vec<f64> = values
        .iter()
        .filter_map(|value| match value {
            Value::Integer(number) => Some(*number as f64),
            Value::Real(number) => Some(*number),
            _ => None,
        })
        .collect();
    let [x0, y0, x1, y1] = numbers.try_into().ok()?;
    Some(Rect::new(x0, y0, x1, y1).abs())
}

pub(super) fn text_rotation(geometry: &PageGeometry) -> i64 {
    let upright = geometry.page_to_user_space() * Affine::FLIP_Y;
    let [a, b, ..] = upright.as_coeffs();
    (b.atan2(a).to_degrees().round() as i64).rem_euclid(360)
}

fn user_space_numbers(point: PagePoint, geometry: &PageGeometry) -> [f64; 2] {
    let point = geometry.point_to_user_space(point);
    [point.x, point.y]
}

fn set_area(dictionary: &mut Dictionary, area: Rect) {
    dictionary.set("Rect", Value::numbers([area.x0, area.y0, area.x1, area.y1]));
}

fn shift(
    dictionary: &mut Dictionary,
    source: &Dict<'_>,
    content: &AnnotationContent,
    (x, y): (f32, f32),
    geometry: &PageGeometry,
) {
    let [a, b, c, d, ..] = geometry.page_to_user_space().as_coeffs();
    let (x, y) = (f64::from(x), f64::from(y));
    let offset = Vec2::new(a * x + c * y, b * x + d * y);
    if let Some(area) = read_area(source) {
        set_area(dictionary, area + offset);
    }
    if let Some(callout) = source.get::<Array<'_>>("CL") {
        let numbers = callout
            .iter::<f64>()
            .enumerate()
            .map(|(index, number)| number + if index % 2 == 0 { offset.x } else { offset.y });
        dictionary.set("CL", Value::numbers(numbers));
    }
    if let AnnotationContent::Ink { strokes, .. } = content {
        write_strokes(dictionary, strokes, geometry);
    }
}

fn write_strokes(dictionary: &mut Dictionary, strokes: &[Vec<PagePoint>], geometry: &PageGeometry) {
    let strokes = strokes
        .iter()
        .filter(|stroke| !stroke.is_empty())
        .map(|stroke| {
            Value::numbers(
                stroke
                    .iter()
                    .flat_map(|point| user_space_numbers(*point, geometry)),
            )
        })
        .collect();
    dictionary.set("InkList", Value::Array(strokes));
}
