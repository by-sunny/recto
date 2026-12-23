use crate::document::Document;
use crate::limits::{Allowance, LONGEST_TITLE};
use crate::target::{Target, target_of};
use crate::text_string::decode_text_start;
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
    let mut walk = Walk {
        document,
        visited: HashSet::new(),
        allowance: Allowance::for_outline(),
    };
    walk.siblings_below(&root, DEPTH_LIMIT)
}

struct Walk<'a> {
    document: &'a Document,
    visited: HashSet<ObjectIdentifier>,
    allowance: Allowance,
}

impl<'a> Walk<'a> {
    fn neighbour(&self, entry: &Dict<'_>, key: &str) -> Option<Dict<'a>> {
        let id = entry.get_ref(key)?.into();
        self.document.pdf().xref().get(id)
    }

    fn siblings_below(&mut self, parent: &Dict<'_>, remaining_depth: usize) -> Vec<OutlineItem> {
        let mut items = Vec::new();
        if remaining_depth == 0 {
            return items;
        }
        let mut next = self.neighbour(parent, "First");
        while let Some(entry) = next {
            let is_new = entry.obj_id().is_some_and(|id| self.visited.insert(id));
            if !is_new || !self.allowance.visit(entry.data().len()) || !self.allowance.keep() {
                break;
            }
            let title = entry
                .get::<PdfString<'_>>("Title")
                .filter(|title| self.allowance.read(title.as_bytes().len()))
                .map(|title| decode_text_start(title.as_bytes(), LONGEST_TITLE))
                .unwrap_or_default();
            items.push(OutlineItem {
                title: title.trim().to_owned(),
                target: target_of(self.document, &entry, &mut self.allowance),
                initially_open: entry.get::<i32>("Count").is_some_and(|count| count > 0),
                children: self.siblings_below(&entry, remaining_depth - 1),
            });
            next = self.neighbour(&entry, "Next");
        }
        items
    }
}
