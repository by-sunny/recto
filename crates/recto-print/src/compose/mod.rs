mod copy;
mod layers;
mod page;
#[cfg(test)]
mod tests;
mod unpack;
mod writer;

use crate::control::{Cancelled, Control, Progress};
use crate::job::{Failure, Interruption, Job};
use crate::layout::{Layout, Size};
pub(crate) use page::page_size;

use copy::Copier;
use page::{PageParts, read_page};
use recto_document::Document;
use recto_document::hayro_syntax::object::{MaybeRef, Object};
use std::collections::HashMap;
use std::io::{self, Write};
use writer::{FileWriter, put_name, put_number, put_numbers, put_string};

const DEPTH_LIMIT: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Composition {
    pub pages: Vec<usize>,
    pub layout: Layout,
    pub quarter_turns: u8,
    pub annotations: bool,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ComposeError {
    #[error(transparent)]
    Cancelled(#[from] Cancelled),
    #[error(transparent)]
    Output(#[from] io::Error),
}

impl ComposeError {
    pub fn into_interruption(self, describe: fn(io::Error) -> Failure) -> Interruption {
        match self {
            Self::Cancelled(_) => Interruption::Cancelled,
            Self::Output(error) => Interruption::Failed(describe(error)),
        }
    }
}

impl Composition {
    pub fn whole(job: &Job) -> Self {
        Self {
            pages: (0..job.document.page_count()).collect(),
            layout: Layout::unchanged(),
            quarter_turns: job.quarter_turns,
            annotations: job.annotations,
        }
    }

    pub fn sheet_count(&self) -> usize {
        self.pages.len().div_ceil(self.layout.grid.pages.count())
    }

    pub fn first_page_size(&self, document: &Document) -> Size {
        let first = self.pages.first().copied().unwrap_or(0);
        page_size(document, first, self.quarter_turns)
    }

    pub fn write<W: Write>(
        &self,
        document: &Document,
        mut output: W,
        control: &Control,
    ) -> Result<W, ComposeError> {
        self.write_file(document, FileWriter::start(&mut output)?, control)?;
        Ok(output)
    }

    fn write_file(
        &self,
        document: &Document,
        mut writer: FileWriter<'_>,
        control: &Control,
    ) -> Result<(), ComposeError> {
        let mut copier = Copier::new(document);
        let mut known_pages: HashMap<usize, PageParts> = HashMap::new();
        let tree = writer.reserve();
        let mut sheets = Vec::with_capacity(self.sheet_count());
        let mut finished = 0;
        for pages in self.pages.chunks(self.layout.grid.pages.count()) {
            for page in pages {
                control.check()?;
                if !known_pages.contains_key(page) {
                    let parts = read_page(document, *page, self, &mut copier, &mut writer)?;
                    known_pages.insert(*page, parts);
                    copier.copy_waiting(&mut writer, control)?;
                }
                finished += 1;
                control.report(Progress {
                    number: finished,
                    count: self.pages.len(),
                });
            }
            let parts: Vec<_> = pages
                .iter()
                .filter_map(|page| known_pages.get(page))
                .collect();
            sheets.push(self.write_sheet(&parts, tree, &mut writer)?);
        }
        write_tree(tree, &sheets, &mut writer)?;
        let catalog = writer.reserve();
        let entries = format!(
            "<< /Type /Catalog /Pages {tree} 0 R /ViewerPreferences << /PrintScaling /None >> >>"
        );
        writer.write(catalog, entries.as_bytes())?;
        Ok(writer.finish(catalog)?)
    }

    fn write_sheet(
        &self,
        pages: &[&PageParts],
        tree: u32,
        writer: &mut FileWriter<'_>,
    ) -> io::Result<u32> {
        let sizes: Vec<_> = pages.iter().map(|page| page.size).collect();
        let arranged = self.layout.arrange(&sizes);
        let mut drawing = Vec::new();
        let mut objects = String::new();
        for (index, (page, place)) in pages.iter().zip(&arranged.places).enumerate() {
            page.draw(index, *place, &mut drawing, &mut objects);
        }
        let content = writer.reserve();
        writer.write_stream(content, b"", &drawing)?;
        let mut entries = format!("<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 ").into_bytes();
        put_numbers(&mut entries, &[arranged.size.width, arranged.size.height]);
        entries.extend_from_slice(
            format!("] /Resources << /XObject <<{objects} >> >> /Contents {content} 0 R")
                .as_bytes(),
        );
        if let [page] = pages
            && let Some(group) = &page.group
        {
            entries.extend_from_slice(b" /Group ");
            entries.extend_from_slice(group);
        }
        entries.extend_from_slice(b" >>");
        let sheet = writer.reserve();
        writer.write(sheet, &entries)?;
        Ok(sheet)
    }
}

fn write_tree(tree: u32, sheets: &[u32], writer: &mut FileWriter<'_>) -> io::Result<()> {
    let mut entries = format!("<< /Type /Pages /Count {} /Kids [", sheets.len());
    for sheet in sheets {
        entries.push_str(&format!(" {sheet} 0 R"));
    }
    entries.push_str(" ] >>");
    writer.write(tree, entries.as_bytes())
}

fn put_plain_object(output: &mut Vec<u8>, object: &Object<'_>, depth: usize) {
    match object {
        Object::Null(_) | Object::Stream(_) => output.extend_from_slice(b"null"),
        Object::Boolean(true) => output.extend_from_slice(b"true"),
        Object::Boolean(false) => output.extend_from_slice(b"false"),
        Object::Number(number) => put_number(output, number.as_f64()),
        Object::String(string) => put_string(output, string.as_bytes()),
        Object::Name(name) => put_name(output, name.as_ref()),
        Object::Dict(_) | Object::Array(_) if depth == 0 => output.extend_from_slice(b"null"),
        Object::Dict(dictionary) => {
            output.extend_from_slice(b"<<");
            for (key, value) in dictionary.entries() {
                output.push(b' ');
                put_name(output, key.as_ref());
                output.push(b' ');
                put_plain_entry(output, &value, depth - 1);
            }
            output.extend_from_slice(b" >>");
        }
        Object::Array(items) => {
            output.push(b'[');
            for item in items.raw_iter() {
                output.push(b' ');
                put_plain_entry(output, &item, depth - 1);
            }
            output.push(b']');
        }
    }
}

fn put_plain_entry(output: &mut Vec<u8>, entry: &MaybeRef<Object<'_>>, depth: usize) {
    match entry {
        MaybeRef::NotRef(object) => put_plain_object(output, object, depth),
        MaybeRef::Ref(_) => output.extend_from_slice(b"null"),
    }
}
