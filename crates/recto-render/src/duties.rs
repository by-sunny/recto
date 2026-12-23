use recto_document::Document;
use std::sync::OnceLock;

pub type Reading<'d> = Box<dyn FnMut(usize) -> Vec<u8> + 'd>;

#[derive(Clone, Copy)]
pub struct Duties {
    pub examine: fn(&Document),
    pub read: for<'d> fn(&'d Document) -> Reading<'d>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Task {
    Examine,
    Read { page: usize },
}

static DUTIES: OnceLock<Duties> = OnceLock::new();

#[doc(hidden)]
pub fn assign_duties(duties: Duties) {
    DUTIES.get_or_init(|| duties);
}

pub(crate) fn are_assigned() -> bool {
    DUTIES.get().is_some()
}

pub(crate) fn duties() -> Duties {
    DUTIES.get().copied().unwrap_or(Duties {
        examine: examine_structure,
        read: |_| Box::new(|_| Vec::new()),
    })
}

pub fn examine_structure(document: &Document) {
    document.settle();
    document.pdf().objects().into_iter().for_each(drop);
    document.metadata();
    document.outline();
    for page in 0..document.page_count() {
        document.links(page);
    }
}
