use super::copy::{Copier, PageResources, stream_data};
use super::layers::{HiddenNames, visible_part};
use super::unpack::{join, pack, unpack};
use super::writer::{FileWriter, put_numbers};
use super::{ComposeError, Composition, DEPTH_LIMIT};
use crate::layout::{PagesPerSheet, Size, sensible_size};
use kurbo::{Affine, Rect, Shape};
use recto_document::hayro_syntax::object::{
    Array, Dict, Name, Object, ObjectIdentifier, Rect as PdfRect, Stream,
};
use recto_document::hayro_syntax::page::Page;
use recto_document::{Document, PageGeometry};
use std::io;
use std::rc::Rc;

const HIDDEN: u32 = 1 << 1;
const PRINTED: u32 = 1 << 2;
const NOT_ON_SCREEN: u32 = 1 << 5;
const PUSH_BUTTON: i64 = 1 << 16;

const PARENT_LIMIT: usize = 64;

pub(super) struct PageParts {
    pub size: Size,
    pub group: Option<Vec<u8>>,
    to_page: Affine,
    content: Option<u32>,
    appearances: Vec<Appearance>,
}

struct Appearance {
    form: u32,
    place: Affine,
}

impl PageParts {
    pub fn draw(&self, index: usize, place: Affine, drawing: &mut Vec<u8>, objects: &mut String) {
        let page_area = Rect::new(0.0, 0.0, self.size.width, self.size.height);
        let area = place.transform_rect_bbox(page_area);
        let to_sheet = place * self.to_page;
        if !is_usable(to_sheet) {
            return;
        }
        drawing.extend_from_slice(b"q ");
        put_numbers(drawing, &[area.x0, area.y0, area.width(), area.height()]);
        drawing.extend_from_slice(b" re W n\n");
        if let Some(content) = self.content {
            put_form(drawing, to_sheet, &format!("P{index}"));
            objects.push_str(&format!(" /P{index} {content} 0 R"));
        }
        for (number, appearance) in self.appearances.iter().enumerate() {
            let place = to_sheet * appearance.place;
            if is_usable(place) {
                let name = format!("P{index}A{number}");
                put_form(drawing, place, &name);
                objects.push_str(&format!(" /{name} {} 0 R", appearance.form));
            }
        }
        drawing.extend_from_slice(b"Q\n");
    }
}

pub(crate) fn page_size(document: &Document, page: usize, quarter_turns: u8) -> Size {
    let (size, _) = physical_size(document, page);
    turned_size(size, quarter_turns)
}

fn turned_size(size: Size, quarter_turns: u8) -> Size {
    if quarter_turns % 2 == 1 {
        size.turned()
    } else {
        size
    }
}

fn turning(size: Size, quarter_turns: u8) -> Affine {
    match quarter_turns % 4 {
        0 => Affine::IDENTITY,
        1 => Affine::new([0.0, 1.0, -1.0, 0.0, size.height, 0.0]),
        2 => Affine::new([-1.0, 0.0, 0.0, -1.0, size.width, size.height]),
        _ => Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, size.width]),
    }
}

fn physical_size(document: &Document, index: usize) -> (Size, f64) {
    let unit = document
        .pdf()
        .pages()
        .get(index)
        .and_then(|page| page.raw().get::<f32>("UserUnit"))
        .map(f64::from)
        .filter(|unit| unit.is_finite() && *unit > 0.0 && *unit <= 75_000.0)
        .unwrap_or(1.0);
    let shown = document.page_size(index);
    let size = sensible_size(Size {
        width: shown.map_or(1.0, |size| f64::from(size.width)) * unit,
        height: shown.map_or(1.0, |size| f64::from(size.height)) * unit,
    });
    (size, unit)
}

pub(super) fn read_page(
    document: &Document,
    index: usize,
    composition: &Composition,
    copier: &mut Copier<'_>,
    writer: &mut FileWriter<'_>,
) -> Result<PageParts, ComposeError> {
    let (upright, unit) = physical_size(document, index);
    let size = turned_size(upright, composition.quarter_turns);
    let (Some(page), Some(geometry)) =
        (document.pdf().pages().get(index), document.geometry(index))
    else {
        return Ok(PageParts {
            size,
            group: None,
            to_page: Affine::IDENTITY,
            content: None,
            appearances: Vec::new(),
        });
    };
    copier.use_page_resources(None);
    let resources = copy_resources(page, copier, writer)?;
    copier.use_page_resources(Some(resources.clone()));
    let group = page.raw().get::<Dict<'_>>("Group").map(|group| {
        let mut entries = Vec::new();
        copier.put_dictionary(&mut entries, &group, writer, DEPTH_LIMIT);
        entries
    });
    let form_group = group
        .as_deref()
        .filter(|_| composition.layout.grid.pages != PagesPerSheet::One);
    let content = copy_content(page, geometry, &resources, form_group, copier, writer)?;
    let appearances = copy_appearances(page, composition.annotations, copier, writer);
    Ok(PageParts {
        size,
        group,
        to_page: turning(upright, composition.quarter_turns)
            * Affine::scale(unit)
            * geometry.user_space_to_page(),
        content,
        appearances,
    })
}

fn copy_resources(
    page: &Page<'_>,
    copier: &mut Copier<'_>,
    writer: &mut FileWriter<'_>,
) -> io::Result<PageResources> {
    let mut owner = Some(page.raw().clone());
    let mut found = None;
    for _ in 0..PARENT_LIMIT {
        let Some(dictionary) = owner else { break };
        if let Some(resources) = dictionary.get::<Dict<'_>>("Resources") {
            found = Some((dictionary.get_ref("Resources"), resources));
            break;
        }
        owner = dictionary.get::<Dict<'_>>("Parent");
    }
    let number = match &found {
        Some((Some(reference), _)) => copier.number_of((*reference).into(), writer),
        Some((None, resources)) => {
            let mut entries = Vec::new();
            copier.put_dictionary(&mut entries, resources, writer, DEPTH_LIMIT);
            let number = writer.reserve();
            writer.write(number, &entries)?;
            number
        }
        None => {
            let number = writer.reserve();
            writer.write(number, b"<< >>")?;
            number
        }
    };
    let dictionary = found.map(|(_, resources)| resources);
    Ok(PageResources {
        number,
        hidden: Rc::new(copier.hidden_names(dictionary.as_ref())),
    })
}

fn copy_content(
    page: &Page<'_>,
    geometry: &PageGeometry,
    resources: &PageResources,
    group: Option<&[u8]>,
    copier: &mut Copier<'_>,
    writer: &mut FileWriter<'_>,
) -> io::Result<Option<u32>> {
    let size = geometry.size();
    let shown = geometry.rect_to_user_space(recto_document::PageRect {
        left: 0.0,
        top: 0.0,
        right: size.width,
        bottom: size.height,
    });
    let mut entries = b" /Type /XObject /Subtype /Form /BBox [".to_vec();
    put_numbers(&mut entries, &[shown.x0, shown.y0, shown.x1, shown.y1]);
    entries.extend_from_slice(format!("] /Resources {} 0 R", resources.number).as_bytes());
    if let Some(group) = group {
        entries.extend_from_slice(b" /Group ");
        entries.extend_from_slice(group);
    }
    let contents = page.raw().get::<Object<'_>>("Contents");
    let number = writer.reserve();
    let joined = match contents {
        Some(Object::Stream(stream)) if resources.hidden.is_empty() => {
            copier.put_filter_entries(&mut entries, &stream, writer);
            writer.write_stream(number, &entries, &stream_data(&stream))?;
            return Ok(Some(number));
        }
        Some(Object::Stream(stream)) => unpack(&stream).unwrap_or_default(),
        Some(Object::Array(streams)) => join(streams.iter()),
        _ => {
            writer.write(number, b"null")?;
            return Ok(None);
        }
    };
    let packed = pack(&without_hidden(joined, &resources.hidden), &mut entries);
    writer.write_stream(number, &entries, &packed)?;
    Ok(Some(number))
}

fn without_hidden(content: Vec<u8>, hidden: &HiddenNames) -> Vec<u8> {
    if hidden.is_empty() {
        content
    } else {
        visible_part(&content, hidden)
    }
}

fn copy_appearances(
    page: &Page<'_>,
    annotations: bool,
    copier: &mut Copier<'_>,
    writer: &mut FileWriter<'_>,
) -> Vec<Appearance> {
    let Some(entries) = page.raw().get::<Array<'_>>("Annots") else {
        return Vec::new();
    };
    entries
        .iter::<Dict<'_>>()
        .filter(|annotation| is_printed(annotation, annotations))
        .filter_map(|annotation| {
            let (id, place) = appearance_of(&annotation)?;
            Some(Appearance {
                form: copier.number_of_form(id, writer),
                place,
            })
        })
        .collect()
}

fn is_printed(annotation: &Dict<'_>, annotations: bool) -> bool {
    let flags = annotation.get::<u32>("F").unwrap_or(0);
    let on_paper = flags & PRINTED != 0;
    if flags & HIDDEN != 0 || (flags & NOT_ON_SCREEN != 0 && !on_paper) {
        return false;
    }
    match annotation.get::<Name<'_>>("Subtype").as_deref() {
        Some(b"Popup") => false,
        Some(b"Widget") => on_paper || !is_push_button(annotation),
        _ => annotations,
    }
}

fn is_push_button(widget: &Dict<'_>) -> bool {
    let kind = inherited(widget, |field| field.get::<Name<'_>>("FT"));
    let flags = inherited(widget, |field| field.get::<i32>("Ff"));
    kind.as_deref() == Some(b"Btn") && i64::from(flags.unwrap_or(0)) & PUSH_BUTTON != 0
}

fn inherited<'a, T>(field: &Dict<'a>, read: impl Fn(&Dict<'a>) -> Option<T>) -> Option<T> {
    let mut owner = field.clone();
    for _ in 0..PARENT_LIMIT {
        if let Some(value) = read(&owner) {
            return Some(value);
        }
        owner = owner.get::<Dict<'a>>("Parent")?;
    }
    None
}

fn appearance_of(annotation: &Dict<'_>) -> Option<(ObjectIdentifier, Affine)> {
    let stream = match annotation.get::<Dict<'_>>("AP")?.get::<Object<'_>>("N")? {
        Object::Stream(stream) => stream,
        Object::Dict(states) => annotation
            .get::<Name<'_>>("AS")
            .and_then(|state| states.get::<Stream<'_>>(state))
            .or_else(|| states.get::<Stream<'_>>("Off"))?,
        _ => return None,
    };
    let id = stream.dict().obj_id()?;
    let target = annotation.get::<PdfRect>("Rect")?;
    let bounds = stream.dict().get::<PdfRect>("BBox")?;
    let matrix = read_matrix(stream.dict());
    let drawn = (matrix * Rect::new(bounds.x0, bounds.y0, bounds.x1, bounds.y1).to_path(0.1))
        .bounding_box();
    let scale_x = (target.x1 - target.x0) / drawn.width();
    let scale_y = (target.y1 - target.y0) / drawn.height();
    let place = Affine::new([
        scale_x,
        0.0,
        0.0,
        scale_y,
        target.x0 - scale_x * drawn.x0,
        target.y0 - scale_y * drawn.y0,
    ]);
    is_usable(place).then_some((id, place))
}

fn read_matrix(form: &Dict<'_>) -> Affine {
    let mut coefficients = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    if let Some(entries) = form.get::<Array<'_>>("Matrix") {
        let numbers: Vec<_> = entries.iter::<f32>().map(f64::from).collect();
        if let Ok(numbers) = <[f64; 6]>::try_from(numbers) {
            coefficients = numbers;
        }
    }
    Affine::new(coefficients)
}

fn is_usable(place: Affine) -> bool {
    place.is_finite() && place.determinant().abs() > 1e-12
}

fn put_form(drawing: &mut Vec<u8>, place: Affine, name: &str) {
    drawing.extend_from_slice(b"q ");
    put_numbers(drawing, &place.as_coeffs());
    drawing.extend_from_slice(format!(" cm /{name} Do Q\n").as_bytes());
}
