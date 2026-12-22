use crate::document::Document;
use crate::target::{Target, target_of};
use crate::text_string::decode_text_string;
use hayro_syntax::object::{Dict, ObjectIdentifier, String as PdfString};
use std::collections::HashSet;

const DEPTH_LIMIT: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    pub target: Option<Target>,
    pub initially_open: bool,
    pub children: Vec<OutlineItem>,
}

pub(crate) fn outline_of(document: &Document) -> Vec<OutlineItem> {
    let Some(root) = document
        .catalog()
        .and_then(|catalog| catalog.get::<Dict<'_>>("Outlines"))
    else {
        return Vec::new();
    };
    siblings_below(document, &root, DEPTH_LIMIT, &mut HashSet::new())
}

fn siblings_below(
    document: &Document,
    parent: &Dict<'_>,
    remaining_depth: usize,
    visited: &mut HashSet<ObjectIdentifier>,
) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    if remaining_depth == 0 {
        return items;
    }
    let mut next = parent.get::<Dict<'_>>("First");
    while let Some(entry) = next {
        if entry.obj_id().is_none_or(|id| !visited.insert(id)) {
            break;
        }
        let title = entry
            .get::<PdfString<'_>>("Title")
            .map(|title| decode_text_string(title.as_bytes()))
            .unwrap_or_default();
        items.push(OutlineItem {
            title: title.trim().to_owned(),
            target: target_of(document, &entry),
            initially_open: entry.get::<i32>("Count").is_some_and(|count| count > 0),
            children: siblings_below(document, &entry, remaining_depth - 1, visited),
        });
        next = entry.get::<Dict<'_>>("Next");
    }
    items
}
