use recto_document::Document;
use recto_document::hayro_syntax::object::dict::Dict;
use recto_document::hayro_syntax::object::stream::Stream;
use recto_document::hayro_syntax::object::{Name, ObjectIdentifier};
use recto_document::hayro_syntax::page::Resources;
use std::collections::HashSet;

const DEEPEST_FORM: u32 = 6;
const MOST_XOBJECTS: usize = 5_000;
const SMALLEST_PICTURE: f64 = 64.0;

pub(crate) fn may_hold_unread_text(document: &Document, page: usize) -> bool {
    let Some(pdf_page) = document.pdf().pages().get(page) else {
        return false;
    };
    let resources = pdf_page.resources();
    let has_fonts = resources.fonts.keys().next().is_some();
    if !has_fonts {
        return true;
    }
    let mut survey = Survey {
        seen: HashSet::new(),
        budget: MOST_XOBJECTS,
    };
    survey.holds_pictures(resources, 0)
}

struct Survey {
    seen: HashSet<ObjectIdentifier>,
    budget: usize,
}

impl Survey {
    fn holds_pictures(&mut self, resources: &Resources<'_>, depth: u32) -> bool {
        if depth > DEEPEST_FORM {
            return true;
        }
        for name in resources.x_objects.keys() {
            if self.budget == 0 {
                return true;
            }
            self.budget -= 1;
            let Some(object) = resources.x_objects.get::<Stream<'_>>(name) else {
                continue;
            };
            let entries = object.dict();
            if entries.obj_id().is_some_and(|id| !self.seen.insert(id)) {
                continue;
            }
            let kind = entries.get::<Name<'_>>(b"Subtype");
            let is_picture = kind.is_some_and(|kind| kind.as_ref() == b"Image");
            if is_picture {
                let side = |key: &[u8]| entries.get::<f64>(key).unwrap_or(0.0);
                if side(b"Width") * side(b"Height") >= SMALLEST_PICTURE {
                    return true;
                }
            } else if let Some(nested) = entries.get::<Dict<'_>>(b"Resources")
                && self.holds_pictures(&Resources::new(nested), depth + 1)
            {
                return true;
            }
        }
        false
    }
}
