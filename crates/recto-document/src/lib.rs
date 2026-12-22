mod document;
mod geometry;
mod link;
mod outline;
mod target;
mod text_string;

pub use document::{Document, Metadata, OpenError};
pub use geometry::{PageGeometry, PagePoint, PageRect, PageSize};
pub use hayro_syntax;
pub use link::Link;
pub use outline::OutlineItem;
pub use target::{Destination, Target};
pub use text_string::decode_text_string;
