use crate::document::Document;
use crate::geometry::PagePoint;
use crate::text_string::decode_text_string;
use hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, String as PdfString,
};
use kurbo::Point;
use std::collections::HashMap;

const NAME_TREE_DEPTH_LIMIT: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Page(Destination),
    Uri(String),
    NextPage,
    PreviousPage,
    FirstPage,
    LastPage,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Destination {
    pub page: usize,
    pub position: Option<PagePoint>,
    pub zoom: Option<f32>,
}

pub(crate) type NamedDestinations = HashMap<Vec<u8>, Destination>;

pub(crate) fn target_of(document: &Document, owner: &Dict<'_>) -> Option<Target> {
    if let Some(destination) = owner.get::<Object<'_>>("Dest") {
        return resolve_destination(document, destination).map(Target::Page);
    }
    let action = owner.get::<Dict<'_>>("A")?;
    match action.get::<Name<'_>>("S")?.as_ref() {
        b"GoTo" => resolve_destination(document, action.get::<Object<'_>>("D")?).map(Target::Page),
        b"URI" => {
            let address = action.get::<PdfString<'_>>("URI")?;
            Some(Target::Uri(decode_text_string(address.as_bytes())))
        }
        b"Named" => match action.get::<Name<'_>>("N")?.as_ref() {
            b"NextPage" => Some(Target::NextPage),
            b"PrevPage" => Some(Target::PreviousPage),
            b"FirstPage" => Some(Target::FirstPage),
            b"LastPage" => Some(Target::LastPage),
            _ => None,
        },
        _ => None,
    }
}

fn resolve_destination(document: &Document, value: Object<'_>) -> Option<Destination> {
    match value {
        Object::Array(array) => destination_from_array(document, &array),
        Object::Name(name) => document.named_destinations().get(name.as_ref()).copied(),
        Object::String(name) => document.named_destinations().get(name.as_bytes()).copied(),
        Object::Dict(wrapper) => destination_from_array(document, &wrapper.get::<Array<'_>>("D")?),
        _ => None,
    }
}

fn destination_from_array(document: &Document, array: &Array<'_>) -> Option<Destination> {
    let mut entries = array.raw_iter();
    let page = match entries.next()? {
        MaybeRef::Ref(reference) => document.page_index(reference.into())?,
        MaybeRef::NotRef(number) => usize::try_from(number.into_i32()?).ok()?,
    };
    let geometry = document.geometry(page)?;
    let kind = match entries.next() {
        Some(MaybeRef::NotRef(kind)) => kind.into_name(),
        _ => None,
    };
    let numbers: Vec<Option<f32>> = entries
        .map(|entry| match entry {
            MaybeRef::NotRef(value) => value.into_f32(),
            MaybeRef::Ref(_) => None,
        })
        .collect();
    let number = |index: usize| numbers.get(index).copied().flatten();

    let (left, top, zoom) = match kind.as_ref().map(|kind| kind.as_ref()) {
        Some(b"XYZ") => (number(0), number(1), number(2).filter(|zoom| *zoom > 0.0)),
        Some(b"FitH" | b"FitBH") => (None, number(0), None),
        Some(b"FitV" | b"FitBV") => (number(0), None, None),
        Some(b"FitR") => (number(0), number(3), None),
        _ => (None, None, None),
    };
    let position = (left.is_some() || top.is_some()).then(|| {
        let origin = geometry.point_to_user_space(PagePoint { x: 0.0, y: 0.0 });
        geometry.point_to_page(Point::new(
            left.map_or(origin.x, f64::from),
            top.map_or(origin.y, f64::from),
        ))
    });
    Some(Destination {
        page,
        position,
        zoom,
    })
}

pub(crate) fn collect_named_destinations(document: &Document) -> NamedDestinations {
    let mut collected = NamedDestinations::new();
    let Some(catalog) = document.catalog() else {
        return collected;
    };
    if let Some(legacy) = catalog.get::<Dict<'_>>("Dests") {
        for name in legacy.keys() {
            if let Some(destination) = legacy
                .get::<Object<'_>>(name.as_ref())
                .and_then(|value| resolve_direct(document, value))
            {
                collected.insert(name.as_ref().to_vec(), destination);
            }
        }
    }
    if let Some(root) = catalog
        .get::<Dict<'_>>("Names")
        .and_then(|names| names.get::<Dict<'_>>("Dests"))
    {
        collect_name_tree(document, &root, NAME_TREE_DEPTH_LIMIT, &mut collected);
    }
    collected
}

fn collect_name_tree(
    document: &Document,
    node: &Dict<'_>,
    remaining_depth: usize,
    collected: &mut NamedDestinations,
) {
    if remaining_depth == 0 {
        return;
    }
    if let Some(names) = node.get::<Array<'_>>("Names") {
        let mut entries = names.iter::<Object<'_>>();
        while let (Some(key), Some(value)) = (entries.next(), entries.next()) {
            if let (Object::String(key), Some(destination)) = (key, resolve_direct(document, value))
            {
                collected.insert(key.as_bytes().to_vec(), destination);
            }
        }
    }
    if let Some(children) = node.get::<Array<'_>>("Kids") {
        for child in children.iter::<Dict<'_>>() {
            collect_name_tree(document, &child, remaining_depth - 1, collected);
        }
    }
}

fn resolve_direct(document: &Document, value: Object<'_>) -> Option<Destination> {
    match value {
        Object::Array(array) => destination_from_array(document, &array),
        Object::Dict(wrapper) => destination_from_array(document, &wrapper.get::<Array<'_>>("D")?),
        _ => None,
    }
}

pub(crate) type PageIndices = HashMap<ObjectIdentifier, usize>;
