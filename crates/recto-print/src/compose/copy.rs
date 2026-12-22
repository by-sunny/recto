use super::layers::{HiddenNames, Layers, visible_part};
use super::unpack::{pack, unpack};
use super::writer::{FileWriter, put_name};
use super::{ComposeError, DEPTH_LIMIT, put_plain_object};
use crate::control::Control;
use recto_document::Document;
use recto_document::hayro_syntax::object::{
    Dict, MaybeRef, Name, Object, ObjectIdentifier, Stream,
};
use recto_document::hayro_syntax::xref::XRef;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::rc::Rc;

const LEFT_OUT_OF_STREAMS: &[&[u8]] = &[
    b"Length",
    b"DL",
    b"FFilter",
    b"FDecodeParms",
    b"Metadata",
    b"PieceInfo",
    b"LastModified",
    b"StructParent",
    b"StructParents",
    b"OPI",
    b"Ref",
    b"Alternates",
    b"OC",
];

const EMPTY_FORM: &[u8] = b" /Type /XObject /Subtype /Form /BBox [0 0 0 0]";

pub(super) struct Copier<'a> {
    source: &'a XRef,
    numbers: HashMap<ObjectIdentifier, u32>,
    waiting: VecDeque<Waiting>,
    drawn_as_forms: HashSet<ObjectIdentifier>,
    page_resources: Option<PageResources>,
    layers: Option<Layers>,
}

#[derive(Clone)]
pub(super) struct PageResources {
    pub number: u32,
    pub hidden: Rc<HiddenNames>,
}

struct Waiting {
    id: ObjectIdentifier,
    number: u32,
    page_resources: Option<PageResources>,
}

impl<'a> Copier<'a> {
    pub fn new(document: &'a Document) -> Self {
        Self {
            source: document.pdf().xref(),
            layers: Layers::of(document),
            numbers: HashMap::new(),
            waiting: VecDeque::new(),
            drawn_as_forms: HashSet::new(),
            page_resources: None,
        }
    }

    pub fn use_page_resources(&mut self, resources: Option<PageResources>) {
        self.page_resources = resources;
    }

    pub fn hidden_names(&self, resources: Option<&Dict<'_>>) -> HiddenNames {
        self.layers
            .as_ref()
            .map(|layers| layers.hidden_names(resources))
            .unwrap_or_default()
    }

    pub fn number_of(&mut self, id: ObjectIdentifier, writer: &mut FileWriter<'_>) -> u32 {
        if let Some(number) = self.numbers.get(&id) {
            return *number;
        }
        let number = writer.reserve();
        self.numbers.insert(id, number);
        self.waiting.push_back(Waiting {
            id,
            number,
            page_resources: self.page_resources.clone(),
        });
        number
    }

    pub fn number_of_form(&mut self, id: ObjectIdentifier, writer: &mut FileWriter<'_>) -> u32 {
        self.drawn_as_forms.insert(id);
        self.number_of(id, writer)
    }

    pub fn copy_waiting(
        &mut self,
        writer: &mut FileWriter<'_>,
        control: &Control,
    ) -> Result<(), ComposeError> {
        while let Some(waiting) = self.waiting.pop_front() {
            control.check()?;
            self.page_resources = waiting.page_resources.clone();
            match self.source.get::<Object<'_>>(waiting.id) {
                Some(Object::Stream(stream)) => self.copy_stream(waiting, &stream, writer)?,
                Some(Object::Dict(dictionary)) if leads_to_other_pages(&dictionary) => {
                    writer.write(waiting.number, b"null")?;
                }
                Some(object) => {
                    let mut body = Vec::new();
                    self.put_object(&mut body, object, writer, DEPTH_LIMIT);
                    writer.write(waiting.number, &body)?;
                }
                None => writer.write(waiting.number, b"null")?,
            }
        }
        Ok(())
    }

    fn copy_stream(
        &mut self,
        waiting: Waiting,
        stream: &Stream<'_>,
        writer: &mut FileWriter<'_>,
    ) -> io::Result<()> {
        let dictionary = stream.dict();
        let is_hidden = self
            .layers
            .as_ref()
            .is_some_and(|layers| layers.hides(dictionary));
        if is_hidden {
            return writer.write_stream(waiting.number, EMPTY_FORM, b"");
        }
        let is_form = dictionary.get::<Name<'_>>("Subtype").as_deref() == Some(b"Form")
            || self.drawn_as_forms.contains(&waiting.id);
        let draws = is_form || dictionary.get::<i32>("PatternType") == Some(1);
        let mut entries = Vec::new();
        if is_form && !dictionary.contains_key("Subtype") {
            entries.extend_from_slice(b" /Subtype /Form");
        }
        let hidden = if draws {
            self.hidden_names_of(dictionary, waiting.page_resources.as_ref())
        } else {
            Rc::default()
        };
        if draws {
            self.put_missing_resources(&mut entries, dictionary);
        }
        if !hidden.is_empty()
            && let Some(content) = unpack(stream)
        {
            self.put_chosen_entries(&mut entries, stream, writer, |key| {
                !LEFT_OUT_OF_STREAMS.contains(&key) && !matches!(key, b"Filter" | b"DecodeParms")
            });
            let packed = pack(&visible_part(&content, &hidden), &mut entries);
            return writer.write_stream(waiting.number, &entries, &packed);
        }
        self.put_chosen_entries(&mut entries, stream, writer, |key| {
            !LEFT_OUT_OF_STREAMS.contains(&key)
        });
        writer.write_stream(waiting.number, &entries, &stream_data(stream))
    }

    fn hidden_names_of(
        &self,
        dictionary: &Dict<'_>,
        page: Option<&PageResources>,
    ) -> Rc<HiddenNames> {
        match dictionary.get::<Dict<'_>>("Resources") {
            Some(own) => Rc::new(self.hidden_names(Some(&own))),
            None => page.map(|page| page.hidden.clone()).unwrap_or_default(),
        }
    }

    pub fn put_filter_entries(
        &mut self,
        output: &mut Vec<u8>,
        stream: &Stream<'_>,
        writer: &mut FileWriter<'_>,
    ) {
        self.put_chosen_entries(output, stream, writer, |key| {
            matches!(key, b"Filter" | b"DecodeParms")
        });
    }

    fn put_chosen_entries(
        &mut self,
        output: &mut Vec<u8>,
        stream: &Stream<'_>,
        writer: &mut FileWriter<'_>,
        is_chosen: impl Fn(&[u8]) -> bool,
    ) {
        let dictionary = stream.dict();
        let stored_elsewhere = is_stored_elsewhere(stream);
        let decrypted = starts_with_decryption(dictionary);
        for (key, value) in dictionary.entries() {
            let key: &[u8] = match key.as_ref() {
                b"F" => b"Filter",
                b"DP" => b"DecodeParms",
                key => key,
            };
            let belongs_to_filter = matches!(key, b"Filter" | b"DecodeParms");
            if !is_chosen(key) || (belongs_to_filter && stored_elsewhere) {
                continue;
            }
            output.push(b' ');
            put_name(output, key);
            output.push(b' ');
            if belongs_to_filter && decrypted {
                self.put_without_first(output, value, writer);
            } else {
                self.put_entry(output, value, writer, DEPTH_LIMIT);
            }
        }
    }

    pub fn put_dictionary(
        &mut self,
        output: &mut Vec<u8>,
        dictionary: &Dict<'_>,
        writer: &mut FileWriter<'_>,
        depth: usize,
    ) {
        output.extend_from_slice(b"<<");
        for (key, value) in dictionary.entries() {
            output.push(b' ');
            put_name(output, key.as_ref());
            output.push(b' ');
            self.put_entry(output, value, writer, depth);
        }
        if dictionary.get::<Name<'_>>("Subtype").as_deref() == Some(b"Type3") {
            self.put_missing_resources(output, dictionary);
        }
        output.extend_from_slice(b" >>");
    }

    fn put_missing_resources(&self, output: &mut Vec<u8>, dictionary: &Dict<'_>) {
        if let Some(PageResources { number, .. }) = &self.page_resources
            && !dictionary.contains_key("Resources")
        {
            output.extend_from_slice(format!(" /Resources {number} 0 R").as_bytes());
        }
    }

    fn put_without_first(
        &mut self,
        output: &mut Vec<u8>,
        value: MaybeRef<Object<'_>>,
        writer: &mut FileWriter<'_>,
    ) {
        let value = match value {
            MaybeRef::Ref(reference) => self.source.get::<Object<'_>>(reference.into()),
            MaybeRef::NotRef(object) => Some(object),
        };
        output.push(b'[');
        if let Some(Object::Array(items)) = value {
            for item in items.raw_iter().skip(1) {
                output.push(b' ');
                self.put_entry(output, item, writer, DEPTH_LIMIT);
            }
        }
        output.push(b']');
    }

    fn put_entry(
        &mut self,
        output: &mut Vec<u8>,
        entry: MaybeRef<Object<'_>>,
        writer: &mut FileWriter<'_>,
        depth: usize,
    ) {
        match entry {
            MaybeRef::Ref(reference) => {
                let number = self.number_of(reference.into(), writer);
                output.extend_from_slice(format!("{number} 0 R").as_bytes());
            }
            MaybeRef::NotRef(object) => self.put_object(output, object, writer, depth),
        }
    }

    fn put_object(
        &mut self,
        output: &mut Vec<u8>,
        object: Object<'_>,
        writer: &mut FileWriter<'_>,
        depth: usize,
    ) {
        match object {
            Object::Dict(_) | Object::Array(_) if depth == 0 => output.extend_from_slice(b"null"),
            Object::Dict(dictionary) => {
                self.put_dictionary(output, &dictionary, writer, depth - 1);
            }
            Object::Array(items) => {
                output.push(b'[');
                for item in items.raw_iter() {
                    output.push(b' ');
                    self.put_entry(output, item, writer, depth - 1);
                }
                output.push(b']');
            }
            object => put_plain_object(output, &object, depth),
        }
    }
}

pub(super) fn stream_data<'a>(stream: &Stream<'a>) -> Cow<'a, [u8]> {
    if is_stored_elsewhere(stream) {
        Cow::Borrowed(b"")
    } else {
        stream.raw_data()
    }
}

fn is_stored_elsewhere(stream: &Stream<'_>) -> bool {
    matches!(
        stream.dict().get::<Object<'_>>("F"),
        Some(Object::String(_) | Object::Dict(_))
    )
}

fn starts_with_decryption(dictionary: &Dict<'_>) -> bool {
    let first = match dictionary.get::<Object<'_>>("Filter") {
        Some(Object::Name(name)) => Some(name),
        Some(Object::Array(names)) => names.iter::<Name<'_>>().next(),
        _ => None,
    };
    first.as_deref() == Some(b"Crypt")
}

fn leads_to_other_pages(dictionary: &Dict<'_>) -> bool {
    matches!(
        dictionary.get::<Name<'_>>("Type").as_deref(),
        Some(b"Page" | b"Pages" | b"Catalog")
    )
}
