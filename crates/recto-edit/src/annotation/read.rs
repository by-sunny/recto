use crate::annotation::model::{
    Abilities, Alignment, Annotation, AnnotationContent, AnnotationId, Identity, MarkupStyle, Quad,
    TextBox,
};
use crate::annotation::write::{SIGNATURE_MARK, text_rotation};
use crate::drawing::Color;
use crate::text::{DefaultAppearance, DocumentFont, FontFamily};
use crate::time::parse_date;
use kurbo::{Point, Rect};
use recto_document::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Number, Object, ObjectIdentifier, Rect as PdfRect, Stream,
    String as PdfString,
};
use recto_document::hayro_syntax::page::Page;
use recto_document::{Document, PageGeometry, PagePoint, decode_text_string};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

const HIDDEN: u32 = 1 << 1;
const NO_ROTATE: u32 = 1 << 4;
const NO_VIEW: u32 = 1 << 5;
const READ_ONLY: u32 = 1 << 6;
const LOCKED: u32 = 1 << 7;
const LOCKED_CONTENTS: u32 = 1 << 9;
const DEFAULT_TEXT_SIZE: f32 = 12.0;

#[derive(Debug, Clone)]
pub(crate) struct StoredAnnotation {
    pub annotation: Annotation,
    pub has_appearance: bool,
    pub stays_upright: bool,
}

pub(crate) fn objects_on_several_pages(document: &Document) -> HashSet<ObjectIdentifier> {
    let mut first_page = HashMap::new();
    let mut shared = HashSet::new();
    for (index, page) in document.pdf().pages().iter().enumerate() {
        for (object, _) in entries_of(page) {
            if let Some(id) = object
                && *first_page.entry(id).or_insert(index) != index
            {
                shared.insert(id);
            }
        }
    }
    shared
}

fn entries_of<'a>(
    page: &Page<'a>,
) -> impl Iterator<Item = (Option<ObjectIdentifier>, MaybeRef<Object<'a>>)> {
    page.raw()
        .get::<Array<'a>>("Annots")
        .into_iter()
        .flat_map(|annotations| annotations.raw_iter())
        .map(|entry| (entry.as_obj_ref().map(ObjectIdentifier::from), entry))
}

pub(crate) fn read_page(
    document: &Document,
    page_index: usize,
    shared: &HashSet<ObjectIdentifier>,
    page_is_editable: bool,
    content_budget: &AtomicUsize,
) -> Vec<StoredAnnotation> {
    let (Some(page), Some(geometry)) = (
        document.pdf().pages().get(page_index),
        document.geometry(page_index),
    ) else {
        return Vec::new();
    };
    let mut positions = HashMap::new();
    let mut found = Vec::new();
    let mut listed = HashSet::new();
    for (index, (object, entry)) in entries_of(page).enumerate() {
        let dictionary = match (object, entry) {
            (Some(id), _) if listed.insert(id) => document.pdf().xref().get::<Dict<'_>>(id),
            (None, MaybeRef::NotRef(Object::Dict(dictionary))) => Some(dictionary),
            _ => None,
        };
        let Some(dictionary) = dictionary else {
            continue;
        };
        let id = AnnotationId(Identity::Existing {
            page: page_index,
            index,
        });
        let cost = content_cost(&dictionary);
        let is_affordable = content_budget
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |remaining| {
                remaining.checked_sub(cost)
            })
            .is_ok();
        let Some(mut annotation) =
            read_annotation(&dictionary, id, page_index, geometry, is_affordable)
        else {
            continue;
        };
        if !page_is_editable || object.is_some_and(|object| shared.contains(&object)) {
            annotation.abilities = Abilities::NONE;
        }
        if let Some(object) = object {
            positions.insert(object, id);
        }
        let parent = dictionary.get_ref("IRT").map(ObjectIdentifier::from);
        found.push((
            StoredAnnotation {
                stays_upright: matches!(annotation.content, AnnotationContent::Note { .. })
                    || dictionary.get::<u32>("F").unwrap_or_default() & NO_ROTATE != 0,
                annotation,
                has_appearance: normal_appearance(&dictionary).is_some(),
            },
            parent,
        ));
    }
    found
        .into_iter()
        .map(|(mut stored, parent)| {
            stored.annotation.reply_to = parent
                .and_then(|parent| positions.get(&parent).copied())
                .filter(|parent| *parent != stored.annotation.id);
            stored
        })
        .collect()
}

pub(super) fn normal_appearance<'a>(dictionary: &Dict<'a>) -> Option<Stream<'a>> {
    match dictionary.get::<Dict<'_>>("AP")?.get::<Object<'_>>("N")? {
        Object::Stream(stream) => Some(stream),
        Object::Dict(states) => states.get::<Stream<'_>>(dictionary.get::<Name<'_>>("AS")?),
        _ => None,
    }
}

fn content_cost(dictionary: &Dict<'_>) -> usize {
    let array_length = |key: &str| {
        dictionary
            .get::<Array<'_>>(key)
            .map_or(0, |numbers| numbers.data().len())
    };
    let strokes = dictionary
        .get::<Array<'_>>("InkList")
        .into_iter()
        .flat_map(|strokes| strokes.iter::<Array<'_>>())
        .map(|stroke| stroke.data().len() + 1)
        .fold(0, usize::saturating_add);
    let text = dictionary
        .get::<PdfString<'_>>("Contents")
        .map_or(0, |text| text.as_bytes().len());
    array_length("QuadPoints")
        .saturating_add(strokes)
        .saturating_add(text)
}

fn read_annotation(
    dictionary: &Dict<'_>,
    id: AnnotationId,
    page: usize,
    geometry: &PageGeometry,
    is_affordable: bool,
) -> Option<Annotation> {
    let kind = dictionary.get::<Name<'_>>("Subtype")?;
    let flags = dictionary.get::<u32>("F").unwrap_or_default();
    if flags & (HIDDEN | NO_VIEW) != 0 || dictionary.contains_key("State") {
        return None;
    }
    let content = match kind.as_ref() {
        b"Link" | b"Widget" | b"Popup" => return None,
        _ if !is_affordable => None,
        b"Highlight" => read_markup(dictionary, MarkupStyle::Highlight, geometry),
        b"Underline" => read_markup(dictionary, MarkupStyle::Underline, geometry),
        b"StrikeOut" => read_markup(dictionary, MarkupStyle::StrikeOut, geometry),
        b"Squiggly" => read_markup(dictionary, MarkupStyle::Squiggly, geometry),
        b"Text" => read_note(dictionary, geometry),
        b"Ink" => read_ink(dictionary, geometry),
        b"FreeText" => read_text(dictionary, geometry),
        b"Stamp" => read_area(dictionary).map(|area| AnnotationContent::Picture {
            area: geometry.rect_to_page(area),
            picture: None,
        }),
        _ => None,
    }
    .filter(AnnotationContent::is_drawable)
    .or_else(|| {
        Some(AnnotationContent::Unsupported {
            kind: decode_text_string(&kind),
            area: geometry.rect_to_page(read_area(dictionary)?),
        })
    })?;

    let text = |key: &str| {
        dictionary
            .get::<PdfString<'_>>(key)
            .filter(|_| is_affordable)
            .map(|text| decode_text_string(text.as_bytes()))
    };
    let is_text = matches!(content, AnnotationContent::Text(_));
    let color = match &content {
        AnnotationContent::Text(_) => default_appearance(dictionary).ink.color,
        AnnotationContent::Markup {
            style: MarkupStyle::Highlight,
            ..
        }
        | AnnotationContent::Note { .. } => read_color(dictionary).unwrap_or(Color::YELLOW),
        _ => read_color(dictionary).unwrap_or(Color::BLACK),
    };
    Some(Annotation {
        id,
        page,
        color,
        opacity: dictionary
            .get::<f32>("CA")
            .filter(|opacity| (0.0..=1.0).contains(opacity))
            .unwrap_or(1.0),
        comment: if is_text {
            String::new()
        } else {
            text("Contents")
                .map(|text| text.replace("\r\n", "\n").replace('\r', "\n"))
                .unwrap_or_default()
        },
        author: text("T").filter(|author| !author.is_empty()),
        modified: text("M").and_then(|date| parse_date(&date)),
        reply_to: None,
        is_signature: matches!(
            content,
            AnnotationContent::Picture { .. } | AnnotationContent::Ink { .. }
        ) && dictionary.get::<bool>(SIGNATURE_MARK).unwrap_or(false),
        abilities: abilities_for(&content, dictionary, flags, geometry),
        content,
    })
}

fn abilities_for(
    content: &AnnotationContent,
    dictionary: &Dict<'_>,
    flags: u32,
    geometry: &PageGeometry,
) -> Abilities {
    if matches!(content, AnnotationContent::Unsupported { .. }) || flags & (READ_ONLY | LOCKED) != 0
    {
        return Abilities::NONE;
    }
    let mut abilities = Abilities::full(content);
    match content {
        AnnotationContent::Text(_) => {
            let is_turned = dictionary.get::<i32>("Rotate").is_some_and(|rotation| {
                i64::from(rotation.rem_euclid(360)) != text_rotation(geometry)
            });
            if is_turned || dictionary.contains_key("CL") {
                abilities.can_resize = false;
                abilities.can_restyle = false;
            }
        }
        AnnotationContent::Picture { .. } => abilities.can_restyle = false,
        _ => {}
    }
    if flags & LOCKED_CONTENTS != 0 {
        abilities.can_comment = false;
        if matches!(content, AnnotationContent::Text(_)) {
            abilities.can_restyle = false;
        }
    }
    abilities
}

pub(super) fn read_area(dictionary: &Dict<'_>) -> Option<Rect> {
    let area = dictionary.get::<PdfRect>("Rect")?;
    let area = Rect::new(area.x0, area.y0, area.x1, area.y1);
    area.is_finite().then_some(area)
}

pub(super) fn read_components(dictionary: &Dict<'_>, key: &str) -> Vec<f64> {
    dictionary
        .get::<Array<'_>>(key)
        .map(|color| color.iter::<f64>().take(5).collect())
        .unwrap_or_default()
}

fn read_color(dictionary: &Dict<'_>) -> Option<Color> {
    Color::from_components(&read_components(dictionary, "C"))
}

fn read_markup(
    dictionary: &Dict<'_>,
    style: MarkupStyle,
    geometry: &PageGeometry,
) -> Option<AnnotationContent> {
    let numbers: Vec<f64> = dictionary
        .get::<Array<'_>>("QuadPoints")
        .map(|points| points.iter::<f64>().collect())
        .unwrap_or_default();
    let mut quads: Vec<Quad> = numbers
        .as_chunks::<8>()
        .0
        .iter()
        .map(|numbers| {
            let corners: [Point; 4] =
                std::array::from_fn(|index| Point::new(numbers[index * 2], numbers[index * 2 + 1]));
            to_page_quad(corners, geometry)
        })
        .collect();
    if quads.is_empty() {
        quads.push(Quad::from(geometry.rect_to_page(read_area(dictionary)?)));
    }
    Some(AnnotationContent::Markup { style, quads })
}

fn to_page_quad([first, second, third, fourth]: [Point; 4], geometry: &PageGeometry) -> Quad {
    let is_ring = (second - first).dot(fourth - third) < 0.0;
    let (mut bottom, mut top) = if is_ring {
        ((first, second), (fourth, third))
    } else {
        ((third, fourth), (first, second))
    };
    if (bottom.1 - bottom.0).cross(top.0 - bottom.0) < 0.0 {
        std::mem::swap(&mut bottom, &mut top);
    }
    Quad {
        top_left: geometry.point_to_page(top.0),
        top_right: geometry.point_to_page(top.1),
        bottom_left: geometry.point_to_page(bottom.0),
        bottom_right: geometry.point_to_page(bottom.1),
    }
}

fn read_note(dictionary: &Dict<'_>, geometry: &PageGeometry) -> Option<AnnotationContent> {
    let area = read_area(dictionary)?;
    Some(AnnotationContent::Note {
        position: geometry.point_to_page(Point::new(area.x0, area.y1)),
    })
}

fn read_ink(dictionary: &Dict<'_>, geometry: &PageGeometry) -> Option<AnnotationContent> {
    let strokes = dictionary
        .get::<Array<'_>>("InkList")?
        .iter::<Array<'_>>()
        .map(|stroke| {
            let numbers: Vec<f64> = stroke.iter::<f64>().collect();
            numbers
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| geometry.point_to_page(Point::new(pair[0], pair[1])))
                .collect()
        })
        .filter(|stroke: &Vec<PagePoint>| !stroke.is_empty())
        .collect();
    Some(AnnotationContent::Ink {
        strokes,
        width: read_border_width(dictionary).unwrap_or(1.0) as f32,
    })
}

pub(super) fn read_border_width(dictionary: &Dict<'_>) -> Option<f64> {
    dictionary
        .get::<Dict<'_>>("BS")
        .and_then(|border| border.get::<f64>("W"))
        .or_else(|| {
            let border = dictionary.get::<Array<'_>>("Border")?;
            border.iter::<Number>().nth(2).map(|width| width.as_f64())
        })
}

fn default_appearance(dictionary: &Dict<'_>) -> DefaultAppearance {
    dictionary
        .get::<PdfString<'_>>("DA")
        .map(|source| DefaultAppearance::parse(source.as_bytes()))
        .unwrap_or_default()
}

fn read_text(dictionary: &Dict<'_>, geometry: &PageGeometry) -> Option<AnnotationContent> {
    let appearance = default_appearance(dictionary);
    let size = appearance.size as f32;
    Some(AnnotationContent::Text(TextBox {
        area: geometry.rect_to_page(read_area(dictionary)?),
        text: dictionary
            .get::<PdfString<'_>>("Contents")
            .map(|text| {
                decode_text_string(text.as_bytes())
                    .replace("\r\n", "\n")
                    .replace('\r', "\n")
            })
            .unwrap_or_default(),
        font: appearance
            .font
            .as_deref()
            .and_then(|name| std::str::from_utf8(name).ok())
            .map_or(FontFamily::Sans, |name| DocumentFont::standard(name).family),
        size: if size >= 1.0 { size } else { DEFAULT_TEXT_SIZE },
        alignment: Alignment::from_quadding(dictionary.get::<i32>("Q").unwrap_or_default()),
    }))
}

impl Alignment {
    pub(crate) fn from_quadding(quadding: i32) -> Self {
        match quadding {
            1 => Self::Center,
            2 => Self::Right,
            _ => Self::Left,
        }
    }

    pub(crate) fn quadding(self) -> i64 {
        match self {
            Self::Left => 0,
            Self::Center => 1,
            Self::Right => 2,
        }
    }
}
