mod folders;
mod shelf;

pub use folders::Folders;
#[cfg(test)]
pub use shelf::tests::{empty_folder, name_that_is_no_text};
pub use shelf::{Entries, Shelf, create_private_folder};
