use crate::app::rehearse_editing;
use recto_document::Document;
use recto_render::{Duties, examine_structure};
use recto_text::PageReader;

pub const DUTIES: Duties = Duties {
    examine,
    read: |document| {
        let mut pages = PageReader::new(document);
        Box::new(move |page| pages.letters(page))
    },
};

fn examine(document: &Document) {
    examine_structure(document);
    rehearse_editing(document);
}
