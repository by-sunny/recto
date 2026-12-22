#[cfg(test)]
extern crate self as recto_text;

mod area;
mod build;
mod cache;
mod characters;
mod folding;
mod fonts;
mod glyphs;
mod guard;
mod layer;
mod layout;
mod pattern;
mod search;
mod segments;
mod selection;

pub use area::TextQuad;
pub use cache::TextLayers;
pub use layer::{LineBreaks, TextLayer};
pub use pattern::{SearchOptions, SearchPattern};
pub use search::{MatchContext, Search, SearchMatch, SearchState, SearchUpdate};
pub use selection::{Selection, SelectionUnit, TextPosition};
