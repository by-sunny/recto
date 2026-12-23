#[cfg(test)]
extern crate self as recto_text;

mod area;
mod build;
mod cache;
mod characters;
mod folding;
mod fonts;
mod forgiving;
mod glyphs;
mod guard;
mod layer;
mod layout;
mod letters;
mod packing;
mod pattern;
mod recognized;
mod results;
mod search;
mod segments;
mod selection;
mod unread;

pub use area::TextQuad;
pub use cache::{PageReader, SearchWatch, TextLayers};
pub use layer::{LineBreaks, TextLayer};
pub use packing::{pack_lines, unpack_lines};
pub use pattern::{SearchOptions, SearchPattern};
pub use recognized::{MOST_ALTERNATIVES, RecognizedCharacter, RecognizedLine};
pub use results::SearchResults;
pub use search::{Likeness, MatchContext, Search, SearchMatch, SearchState, SearchUpdate};
pub use selection::{Selection, SelectionUnit, TextPosition};
pub use unread::Unread;
