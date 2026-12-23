use crate::document::Document;
use crate::geometry::{PageGeometry, PageRect};
use crate::limits::Allowance;
use crate::target::{Target, target_of};
use hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, Rect as PdfRect};
use kurbo::Rect;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub area: PageRect,
    pub target: Target,
}

pub(crate) fn links_on(document: &Document, page_index: usize) -> Vec<Link> {
    let (Some(page), Some(geometry)) = (
        document.pdf().pages().get(page_index),
        document.geometry(page_index),
    ) else {
        return Vec::new();
    };
    let Some(annotations) = page.raw().get::<Array<'_>>("Annots") else {
        return Vec::new();
    };
    let xref = document.pdf().xref();
    let mut allowance = Allowance::for_links();
    let mut listed = HashSet::new();
    let mut links = Vec::new();
    for entry in annotations.raw_iter() {
        let annotation = match entry {
            MaybeRef::Ref(reference) => {
                let id = reference.into();
                if listed.insert(id) {
                    xref.get::<Dict<'_>>(id)
                } else {
                    None
                }
            }
            MaybeRef::NotRef(Object::Dict(annotation)) => Some(annotation),
            MaybeRef::NotRef(_) => None,
        };
        if !allowance.visit(annotation.as_ref().map_or(0, |found| found.data().len())) {
            break;
        }
        let link = annotation
            .filter(is_link)
            .and_then(|annotation| read_link(document, geometry, &annotation, &mut allowance));
        if let Some(link) = link {
            if !allowance.keep() {
                break;
            }
            links.push(link);
        }
    }
    links
}

fn is_link(annotation: &Dict<'_>) -> bool {
    annotation
        .get::<Name<'_>>("Subtype")
        .is_some_and(|subtype| subtype.as_ref() == b"Link")
}

fn read_link(
    document: &Document,
    geometry: &PageGeometry,
    annotation: &Dict<'_>,
    allowance: &mut Allowance,
) -> Option<Link> {
    let area = annotation.get::<PdfRect>("Rect")?;
    let target = target_of(document, annotation, allowance)?;
    let area = Rect::new(area.x0, area.y0, area.x1, area.y1);
    Some(Link {
        area: geometry.rect_to_page(area),
        target,
    })
}
