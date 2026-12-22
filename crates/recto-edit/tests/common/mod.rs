#![allow(dead_code)]

pub mod documents;
pub mod render;

use recto_edit::recto_document::{Document, PageRect};
use recto_edit::{EditSession, FieldId, FormField};
use std::path::PathBuf;

pub fn open(bytes: &[u8]) -> EditSession {
    EditSession::new(document(bytes))
}

pub fn document(bytes: &[u8]) -> Document {
    Document::from_bytes(bytes.to_vec(), None).expect("the test document opens")
}

pub fn saved(session: &EditSession) -> Vec<u8> {
    session
        .snapshot()
        .to_bytes()
        .expect("the changes can be written")
}

pub fn area(left: f32, top: f32, right: f32, bottom: f32) -> PageRect {
    PageRect {
        left,
        top,
        right,
        bottom,
    }
}

pub fn field(session: &EditSession, name: &str) -> FormField {
    session
        .fields()
        .into_iter()
        .find(|field| field.name == name)
        .unwrap_or_else(|| panic!("the form has a field called {name}"))
}

pub fn field_id(session: &EditSession, name: &str) -> FieldId {
    field(session, name).id
}

pub fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/files")
        .join(name);
    std::fs::read(path).expect("the fixture exists")
}
