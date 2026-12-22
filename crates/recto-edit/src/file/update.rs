use crate::file::object::{Body, Dictionary, Value};
use crate::file::structure::{
    Entries, Entry, FileStructure, Location, SectionKind, file_identifiers,
};
use crate::file::syntax::{Protection, write_body, write_dictionary};
use recto_document::Document;
use recto_document::hayro_syntax::object::{Object, ObjectIdentifier};
use std::collections::BTreeMap;

const LARGEST_FILE: usize = i32::MAX as usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UpdateTooLarge;

pub(crate) struct NewObjects {
    next_number: u32,
    bodies: BTreeMap<u32, (i32, Body)>,
    stream_size: usize,
}

impl NewObjects {
    pub fn starting_at(next_number: u32) -> Self {
        Self {
            next_number,
            bodies: BTreeMap::new(),
            stream_size: 0,
        }
    }

    pub fn reserve(&mut self) -> ObjectIdentifier {
        let id = ObjectIdentifier::new(self.next_number, 0);
        self.next_number += 1;
        id
    }

    pub fn stream_size(&self) -> usize {
        self.stream_size
    }

    pub fn set(&mut self, id: ObjectIdentifier, body: Body) {
        if let Body::Stream(stream) = &body {
            self.stream_size += stream.data.len();
        }
        self.bodies.insert(id.obj_number, (id.gen_number, body));
    }

    pub fn add(&mut self, body: Body) -> ObjectIdentifier {
        let id = self.reserve();
        self.set(id, body);
        id
    }

    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }

    pub fn are_stored_in(&self, document: &Document) -> bool {
        self.bodies.iter().all(|(number, (generation, body))| {
            let id = ObjectIdentifier::new(*number, *generation);
            body.is_stored_as(document.pdf().xref().get::<Object<'_>>(id))
        })
    }

    pub fn render(
        &self,
        structure: &FileStructure,
        original: &[u8],
    ) -> Result<Vec<u8>, UpdateTooLarge> {
        let mut output = Vec::new();
        if !original.ends_with(b"\n") {
            output.push(b'\n');
        }
        let origin = original
            .len()
            .checked_sub(structure.header_offset)
            .ok_or(UpdateTooLarge)?;
        let mut entries = structure.corrections.clone();
        for (number, (generation, body)) in &self.bodies {
            entries.insert(*number, Entry::at(origin + output.len(), *generation));
            let owner = ObjectIdentifier::new(*number, *generation);
            let protection = structure
                .encryption
                .as_ref()
                .map(|encryption| Protection { encryption, owner });
            output.extend_from_slice(format!("{number} {generation} obj\n").as_bytes());
            write_body(&mut output, body, protection.as_ref());
            output.extend_from_slice(b"\nendobj\n");
        }

        let start = origin + output.len();
        let mut trailer = structure.trailer.clone();
        refresh_identifier(&mut trailer);
        if let Some(previous) = structure.previous_section {
            trailer.set("Prev", Value::Integer(previous as i64));
        }
        match structure.kind {
            SectionKind::Table => {
                trailer.set("Size", Value::Integer(self.next_number.into()));
                write_table(
                    &mut output,
                    &entries,
                    structure.previous_section.is_none(),
                    &trailer,
                );
            }
            SectionKind::Stream => {
                let id = ObjectIdentifier::new(self.next_number, 0);
                entries.insert(id.obj_number, Entry::at(start, 0));
                trailer.set("Size", Value::Integer(i64::from(self.next_number) + 1));
                write_stream(
                    &mut output,
                    id,
                    &entries,
                    structure.previous_section.is_none(),
                    trailer,
                );
            }
        }
        output.extend_from_slice(format!("startxref\n{start}\n%%EOF\n").as_bytes());
        if original.len().saturating_add(output.len()) > LARGEST_FILE {
            return Err(UpdateTooLarge);
        }
        Ok(output)
    }
}

fn refresh_identifier(trailer: &mut Dictionary) {
    let Some((first, second)) = file_identifiers(trailer) else {
        return;
    };
    let mut fresh = vec![0; 16];
    if getrandom::fill(&mut fresh).is_err() {
        fresh = second.to_vec();
    }
    let identifiers = vec![Value::String(first.to_vec()), Value::String(fresh)];
    trailer.set("ID", Value::Array(identifiers));
}

fn runs(entries: &Entries, complete: bool) -> Vec<(u32, Vec<Option<Entry>>)> {
    let mut runs: Vec<(u32, Vec<Option<Entry>>)> = Vec::new();
    let head = (complete && !entries.contains_key(&0)).then_some((0, None));
    let used = entries
        .iter()
        .map(|(number, entry)| (*number, Some(*entry)));
    for (number, entry) in head.into_iter().chain(used) {
        match runs.last_mut() {
            Some((first, run)) if *first as usize + run.len() == number as usize => run.push(entry),
            _ => runs.push((number, vec![entry])),
        }
    }
    runs
}

fn write_table(output: &mut Vec<u8>, entries: &Entries, complete: bool, trailer: &Dictionary) {
    output.extend_from_slice(b"xref\n");
    for (first, run) in runs(entries, complete) {
        output.extend_from_slice(format!("{first} {}\n", run.len()).as_bytes());
        for entry in run {
            let line = match entry {
                Some(Entry {
                    generation,
                    location: Location::Offset(offset),
                }) => format!("{offset:010} {generation:05} n \n"),
                _ => "0000000000 65535 f \n".to_owned(),
            };
            output.extend_from_slice(line.as_bytes());
        }
    }
    output.extend_from_slice(b"trailer\n");
    write_dictionary(output, trailer, None);
    output.push(b'\n');
}

fn write_stream(
    output: &mut Vec<u8>,
    id: ObjectIdentifier,
    entries: &Entries,
    complete: bool,
    trailer: Dictionary,
) {
    let mut index = Vec::new();
    let mut data = Vec::new();
    for (first, run) in runs(entries, complete) {
        index.push(Value::Integer(first.into()));
        index.push(Value::Integer(run.len() as i64));
        for entry in run {
            let (kind, second, third) = match entry {
                Some(Entry {
                    generation,
                    location: Location::Offset(offset),
                }) => (1, offset as u32, generation as u32),
                Some(Entry {
                    location: Location::Compressed { container, index },
                    ..
                }) => (2, container, index),
                None => (0, 0, 65535),
            };
            data.push(kind);
            data.extend_from_slice(&second.to_be_bytes());
            data.extend_from_slice(&third.to_be_bytes());
        }
    }
    let widths = [1, 4, 4].map(Value::Integer).to_vec();
    let dictionary = trailer
        .with("Type", Value::name("XRef"))
        .with("W", Value::Array(widths))
        .with("Index", Value::Array(index))
        .with("Length", Value::Integer(data.len() as i64));
    output.extend_from_slice(format!("{} {} obj\n", id.obj_number, id.gen_number).as_bytes());
    write_dictionary(output, &dictionary, None);
    output.extend_from_slice(b"\nstream\n");
    output.extend_from_slice(&data);
    output.extend_from_slice(b"\nendstream\nendobj\n");
}
