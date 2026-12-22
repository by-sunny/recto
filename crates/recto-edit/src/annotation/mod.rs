mod appearance;
mod model;
mod read;
mod write;

pub use appearance::text_box_height;
pub(crate) use appearance::{Frame, Style, Target, draw};
pub(crate) use model::Identity;
pub use model::{
    Abilities, Alignment, Annotation, AnnotationContent, AnnotationId, MarkupStyle, NOTE_SIZE,
    NewAnnotation, Quad, TextBox,
};
pub(crate) use read::{StoredAnnotation, objects_on_several_pages, read_page};
pub(crate) use write::{Added, keep_upright, turns_with_page, write_added, write_changed};
