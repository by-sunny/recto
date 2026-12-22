use crate::document::Document;
use crate::geometry::PageRect;
use crate::target::{Target, target_of};
use hayro_syntax::object::{Array, Dict, Name, Rect as PdfRect};
use kurbo::Rect;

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
    annotations
        .iter::<Dict<'_>>()
        .filter(|annotation| {
            annotation
                .get::<Name<'_>>("Subtype")
                .is_some_and(|subtype| subtype.as_ref() == b"Link")
        })
        .filter_map(|annotation| {
            let area = annotation.get::<PdfRect>("Rect")?;
            let target = target_of(document, &annotation)?;
            let area = Rect::new(area.x0, area.y0, area.x1, area.y1);
            Some(Link {
                area: geometry.rect_to_page(area),
                target,
            })
        })
        .collect()
}
