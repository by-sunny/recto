use crate::file::cursor::{Cursor, find, find_last, is_space};
use crate::file::encryption::{Encryption, EncryptionError};
use crate::file::object::{Dictionary, Value};
use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use recto_document::hayro_syntax::Pdf;
use recto_document::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, Stream, String as PdfString,
};
use std::collections::{BTreeMap, HashSet};

const HEADER_SEARCH_LENGTH: usize = 2000;
const SECTION_LIMIT: usize = 200;
const CHAIN_LIMIT: usize = 1000;
const CROSS_REFERENCE_SIZE_LIMIT: usize = 256 << 20;
const REACHABLE_DEPTH_LIMIT: usize = 100;
const HIGHEST_OBJECT_NUMBER: u32 = i32::MAX as u32 - (1 << 20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SectionKind {
    Table,
    Stream,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Location {
    Offset(usize),
    Compressed { container: u32, index: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Entry {
    pub generation: i32,
    pub location: Location,
}

pub(crate) type Entries = BTreeMap<u32, Entry>;

#[derive(Debug, Clone)]
pub(crate) struct FileStructure {
    pub kind: SectionKind,
    pub previous_section: Option<usize>,
    pub trailer: Dictionary,
    pub corrections: Entries,
    pub next_object_number: u32,
    pub header_offset: usize,
    pub encryption: Option<Encryption>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum StructureError {
    #[error(transparent)]
    Encryption(#[from] EncryptionError),
    #[error("the structure of the file is too damaged to add to it")]
    Damaged,
}

struct Chain<'a> {
    kind: SectionKind,
    start: usize,
    trailer: Dict<'a>,
    entries: Entries,
    freed: HashSet<u32>,
    highest_number: u32,
    section_count: usize,
}

struct Scan<'a> {
    entries: Entries,
    trailers: Vec<Dict<'a>>,
}

impl FileStructure {
    pub fn inspect(pdf: &Pdf, password: &str) -> Result<Self, StructureError> {
        let file = pdf.data().as_ref();
        let header_offset =
            find(&file[..file.len().min(HEADER_SEARCH_LENGTH)], b"%PDF-").unwrap_or(0);
        let body = &file[header_offset..];
        let root = pdf.xref().root_id();

        let chain = read_chain(body).filter(|chain| {
            chain
                .trailer
                .get_ref("Root")
                .is_some_and(|reference| ObjectIdentifier::from(reference) == root)
        });
        let Some(chain) = chain else {
            return Self::rebuilt(pdf, body, header_offset, password);
        };

        let faulty: HashSet<u32> = chain
            .entries
            .iter()
            .filter(|(number, entry)| !is_valid(body, &chain.entries, **number, **entry))
            .map(|(number, _)| *number)
            .collect();
        let mut corrections = Entries::new();
        if !faulty.is_empty() {
            let found = scan(pdf, body).entries;
            corrections.extend(
                faulty
                    .iter()
                    .filter_map(|number| Some((*number, *found.get(number)?))),
            );
        }
        let encryption = unlock(body, &chain.trailer, &chain.entries, &corrections, password)?;
        let mut all = chain.entries.clone();
        all.retain(|number, _| !faulty.contains(number));
        all.extend(corrections.iter().map(|(number, entry)| (*number, *entry)));
        if !faulty.is_empty() && !lists_everything_reachable(pdf, root, &all, &chain.freed) {
            return Err(StructureError::Damaged);
        }
        let changes_kind =
            chain.kind == SectionKind::Table && kind_for(&corrections) == SectionKind::Stream;
        let needs_whole_table = chain.section_count > SECTION_LIMIT || changes_kind;
        if needs_whole_table {
            corrections = all;
        }
        let kind = if needs_whole_table {
            kind_for(&corrections)
        } else {
            chain.kind
        };
        Ok(Self {
            kind,
            previous_section: (!needs_whole_table).then_some(chain.start),
            trailer: reusable_trailer(&chain.trailer)?,
            next_object_number: next_number(chain.highest_number, Some(&chain.trailer))?,
            corrections,
            header_offset,
            encryption,
        })
    }

    fn rebuilt(
        pdf: &Pdf,
        body: &[u8],
        header_offset: usize,
        password: &str,
    ) -> Result<Self, StructureError> {
        let root = pdf.xref().root_id();
        let Scan { entries, trailers } = scan(pdf, body);
        let trailer = trailers
            .iter()
            .rev()
            .find(|trailer| trailer.get_ref("Root").map(ObjectIdentifier::from) == Some(root));
        let highest_number = entries.keys().next_back().copied().unwrap_or_default();
        let encryption = match trailer {
            Some(trailer) => unlock(body, trailer, &entries, &Entries::new(), password)?,
            None => None,
        };
        if !lists_everything_reachable(pdf, root, &entries, &HashSet::new()) {
            return Err(StructureError::Damaged);
        }
        let mut reusable = match trailer {
            Some(trailer) => reusable_trailer(trailer)?,
            None => Dictionary::new(),
        };
        reusable.set("Root", root);
        Ok(Self {
            kind: kind_for(&entries),
            previous_section: None,
            trailer: reusable,
            next_object_number: next_number(highest_number, trailer)?,
            corrections: entries,
            header_offset,
            encryption,
        })
    }
}

fn lists_everything_reachable(
    pdf: &Pdf,
    root: ObjectIdentifier,
    entries: &Entries,
    freed: &HashSet<u32>,
) -> bool {
    let mut visited = HashSet::from([root]);
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        let Some(object) = pdf.xref().get::<Object<'_>>(id) else {
            continue;
        };
        let is_listed = entries
            .get(&id.obj_number)
            .is_some_and(|entry| entry.generation == id.gen_number);
        if !is_listed && !freed.contains(&id.obj_number) {
            return false;
        }
        let mut references = Vec::new();
        collect_references(
            MaybeRef::NotRef(object),
            REACHABLE_DEPTH_LIMIT,
            &mut references,
        );
        pending.extend(references.into_iter().filter(|id| visited.insert(*id)));
    }
    true
}

fn collect_references(
    value: MaybeRef<Object<'_>>,
    remaining_depth: usize,
    found: &mut Vec<ObjectIdentifier>,
) {
    let Some(remaining_depth) = remaining_depth.checked_sub(1) else {
        return;
    };
    let dictionary = match value {
        MaybeRef::Ref(reference) => {
            found.push(reference.into());
            return;
        }
        MaybeRef::NotRef(Object::Array(array)) => {
            for item in array.raw_iter() {
                collect_references(item, remaining_depth, found);
            }
            return;
        }
        MaybeRef::NotRef(Object::Dict(dictionary)) => dictionary,
        MaybeRef::NotRef(Object::Stream(stream)) => stream.dict().clone(),
        MaybeRef::NotRef(_) => return,
    };
    for (_, entry) in dictionary.entries() {
        collect_references(entry, remaining_depth, found);
    }
}

fn kind_for(entries: &Entries) -> SectionKind {
    let compressed = entries
        .values()
        .any(|entry| matches!(entry.location, Location::Compressed { .. }));
    if compressed {
        SectionKind::Stream
    } else {
        SectionKind::Table
    }
}

fn next_number(highest: u32, trailer: Option<&Dict<'_>>) -> Result<u32, StructureError> {
    let declared = trailer
        .and_then(|trailer| trailer.get::<u32>("Size"))
        .filter(|size| *size <= HIGHEST_OBJECT_NUMBER)
        .unwrap_or_default();
    let next = highest.saturating_add(1).max(declared).max(1);
    if next > HIGHEST_OBJECT_NUMBER {
        return Err(StructureError::Damaged);
    }
    Ok(next)
}

fn reusable_trailer(trailer: &Dict<'_>) -> Result<Dictionary, StructureError> {
    let mut copy = Dictionary::copy_of(trailer).map_err(|_| StructureError::Damaged)?;
    for key in [
        "Type",
        "Size",
        "Prev",
        "XRefStm",
        "W",
        "Index",
        "Length",
        "Filter",
        "DecodeParms",
        "F",
        "FFilter",
        "FDecodeParms",
        "DL",
    ] {
        copy.remove(key);
    }
    Ok(copy)
}

fn unlock(
    body: &[u8],
    trailer: &Dict<'_>,
    entries: &Entries,
    corrections: &Entries,
    password: &str,
) -> Result<Option<Encryption>, StructureError> {
    if !trailer.contains_key("Encrypt") {
        return Ok(None);
    }
    let dictionary = match trailer.get_raw::<Object<'_>>("Encrypt") {
        Some(MaybeRef::NotRef(Object::Dict(dictionary))) => Some(dictionary),
        Some(MaybeRef::NotRef(Object::Null(_))) => return Ok(None),
        Some(MaybeRef::Ref(reference)) => corrections
            .get(&reference.obj_number)
            .or_else(|| entries.get(&reference.obj_number))
            .and_then(|entry| match entry.location {
                Location::Offset(offset) => {
                    let mut cursor = Cursor::at(body, offset);
                    cursor.object_header()?;
                    cursor.dictionary()
                }
                Location::Compressed { .. } => None,
            }),
        _ => None,
    }
    .ok_or(EncryptionError::Unsupported)?;
    let first_id = match trailer.get_raw::<Object<'_>>("ID") {
        Some(MaybeRef::NotRef(Object::Array(ids))) => ids
            .iter::<PdfString<'_>>()
            .next()
            .map(|id| id.as_bytes().to_vec())
            .unwrap_or_default(),
        Some(MaybeRef::Ref(_)) => return Err(EncryptionError::Unsupported.into()),
        _ => Vec::new(),
    };
    Ok(Some(Encryption::unlock(&dictionary, &first_id, password)?))
}

fn is_valid(body: &[u8], entries: &Entries, number: u32, entry: Entry) -> bool {
    match entry.location {
        Location::Offset(offset) => {
            Cursor::at(body, offset).object_header()
                == Some(ObjectIdentifier::new(number, entry.generation))
        }
        Location::Compressed { container, .. } => entries
            .get(&container)
            .is_some_and(|entry| matches!(entry.location, Location::Offset(_))),
    }
}

fn read_chain(body: &[u8]) -> Option<Chain<'_>> {
    let mut cursor = Cursor::at(body, find_last(body, b"startxref")?);
    cursor.keyword(b"startxref");
    let start = usize::try_from(cursor.number()?).ok()?;

    let mut entries = Entries::new();
    let mut freed = HashSet::new();
    let mut highest_number = 0;
    let mut newest = None;
    let mut visited = HashSet::new();
    let mut size_budget = CROSS_REFERENCE_SIZE_LIMIT;
    let mut next = Some(start);
    while let Some(position) = next {
        if !visited.insert(position) || visited.len() > CHAIN_LIMIT {
            return None;
        }
        let section = read_section(body, position, &mut size_budget)?;
        highest_number = highest_number.max(section.highest_number);
        merge_older(&mut entries, &freed, section.entries);
        let mut newly_freed = section.freed;
        if let Some(position) = position_in(&section.trailer, "XRefStm")
            && visited.insert(position)
        {
            let hidden = read_section(body, position, &mut size_budget)?;
            highest_number = highest_number.max(hidden.highest_number);
            merge_older(&mut entries, &freed, hidden.entries);
            newly_freed.extend(hidden.freed);
        }
        newly_freed.retain(|number| !entries.contains_key(number));
        freed.extend(newly_freed);
        next = position_in(&section.trailer, "Prev");
        newest.get_or_insert((section.kind, section.trailer));
    }
    let (kind, trailer) = newest?;
    Some(Chain {
        kind,
        start,
        trailer,
        entries,
        freed,
        highest_number,
        section_count: visited.len(),
    })
}

fn position_in(trailer: &Dict<'_>, key: &str) -> Option<usize> {
    usize::try_from(trailer.get::<i32>(key)?).ok()
}

fn merge_older(entries: &mut Entries, freed: &HashSet<u32>, older: Entries) {
    for (number, entry) in older {
        if !freed.contains(&number) {
            entries.entry(number).or_insert(entry);
        }
    }
}

struct Section<'a> {
    kind: SectionKind,
    trailer: Dict<'a>,
    entries: Entries,
    freed: Vec<u32>,
    highest_number: u32,
}

fn read_section<'a>(
    body: &'a [u8],
    position: usize,
    size_budget: &mut usize,
) -> Option<Section<'a>> {
    if Cursor::at(body, position).keyword(b"xref") {
        read_table(body, position)
    } else {
        read_cross_reference_stream(body, position, size_budget)
    }
}

fn read_table(body: &[u8], position: usize) -> Option<Section<'_>> {
    let mut cursor = Cursor::at(body, position);
    cursor.keyword(b"xref");
    let mut entries = Entries::new();
    let mut freed = Vec::new();
    let mut highest_number = 0;
    while !cursor.keyword(b"trailer") {
        let first = u32::try_from(cursor.number()?).ok()?;
        let count = u32::try_from(cursor.number()?).ok()?;
        cursor.skip_space();
        for number in first..first.checked_add(count)? {
            let line = cursor.take(20)?;
            let field = |range| {
                std::str::from_utf8(line.get(range)?)
                    .ok()?
                    .parse::<u32>()
                    .ok()
            };
            let offset = field(0..10)?;
            let generation = i32::try_from(field(11..16)?).ok()?;
            highest_number = highest_number.max(number);
            if line[17] == b'n' {
                entries.insert(
                    number,
                    Entry {
                        generation,
                        location: Location::Offset(offset as usize),
                    },
                );
            } else {
                freed.push(number);
            }
        }
    }
    Some(Section {
        kind: SectionKind::Table,
        trailer: cursor.dictionary()?,
        entries,
        freed,
        highest_number,
    })
}

fn read_cross_reference_stream<'a>(
    body: &'a [u8],
    position: usize,
    size_budget: &mut usize,
) -> Option<Section<'a>> {
    let mut cursor = Cursor::at(body, position);
    cursor.object_header()?;
    let trailer = cursor.dictionary()?;
    let data = decode_cross_reference(&trailer, cursor.stream_data(&trailer)?, *size_budget)?;
    *size_budget = size_budget.checked_sub(data.len())?;
    let widths: Vec<usize> = trailer
        .get::<Array<'_>>("W")?
        .iter::<u8>()
        .map(usize::from)
        .collect();
    let [kind_width, second_width, third_width] = widths.try_into().ok()?;
    if second_width == 0
        || [kind_width, second_width, third_width]
            .iter()
            .any(|width| *width > 8)
    {
        return None;
    }
    let sections: Vec<u32> = match trailer.get::<Array<'_>>("Index") {
        Some(index) => index.iter::<u32>().collect(),
        None => vec![0, trailer.get::<u32>("Size")?],
    };

    let mut entries = Entries::new();
    let mut freed = Vec::new();
    let mut highest_number = 0;
    let mut rows = data.chunks_exact(kind_width + second_width + third_width);
    'sections: for section in sections.as_chunks::<2>().0 {
        for number in section[0]..section[0].checked_add(section[1])? {
            let Some(row) = rows.next() else {
                break 'sections;
            };
            let (kind, rest) = row.split_at(kind_width);
            let (second, third) = rest.split_at(second_width);
            let kind = if kind.is_empty() { 1 } else { big_endian(kind) };
            highest_number = highest_number.max(number);
            let (generation, location) = match kind {
                1 => (
                    i32::try_from(big_endian(third)).ok()?,
                    Location::Offset(usize::try_from(big_endian(second)).ok()?),
                ),
                2 => (
                    0,
                    Location::Compressed {
                        container: u32::try_from(big_endian(second)).ok()?,
                        index: u32::try_from(big_endian(third)).ok()?,
                    },
                ),
                0 => {
                    freed.push(number);
                    continue;
                }
                _ => continue,
            };
            entries.insert(
                number,
                Entry {
                    generation,
                    location,
                },
            );
        }
    }
    Some(Section {
        kind: SectionKind::Stream,
        trailer,
        entries,
        freed,
        highest_number,
    })
}

fn big_endian(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0, |number, byte| number << 8 | u64::from(*byte))
}

fn decode_cross_reference(
    dictionary: &Dict<'_>,
    data: &[u8],
    size_limit: usize,
) -> Option<Vec<u8>> {
    let first_of = |key: &str| match dictionary.get::<Object<'_>>(key) {
        Some(Object::Array(items)) if items.raw_iter().count() <= 1 => {
            Some(items.iter::<Object<'_>>().next())
        }
        Some(Object::Array(_)) => None,
        other => Some(other),
    };
    let decoded = match first_of("Filter")? {
        None => data.to_vec(),
        Some(Object::Name(name)) if name.as_ref() == b"FlateDecode" => {
            decompress_to_vec_zlib_with_limit(data, size_limit).ok()?
        }
        Some(_) => return None,
    };
    let Some(Object::Dict(parameters)) = first_of("DecodeParms")? else {
        return Some(decoded);
    };
    match parameters.get::<u8>("Predictor").unwrap_or(1) {
        0 | 1 => Some(decoded),
        10.. => undo_png_prediction(&parameters, &decoded),
        _ => None,
    }
}

fn undo_png_prediction(parameters: &Dict<'_>, data: &[u8]) -> Option<Vec<u8>> {
    let columns = usize::from(parameters.get::<u16>("Columns").unwrap_or(1));
    let plain_bytes = parameters.get::<u8>("Colors").unwrap_or(1) == 1
        && parameters.get::<u8>("BitsPerComponent").unwrap_or(8) == 8;
    if columns == 0 || !plain_bytes {
        return None;
    }
    let mut output = Vec::with_capacity(data.len());
    let mut above = vec![0_u8; columns];
    for row in data.chunks_exact(columns + 1) {
        let (method, row) = row.split_first()?;
        let mut current = row.to_vec();
        for column in 0..columns {
            let left = column.checked_sub(1).map_or(0, |index| current[index]);
            let up = above[column];
            let corner = column.checked_sub(1).map_or(0, |index| above[index]);
            let prediction = match method {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth(left, up, corner),
                _ => return None,
            };
            current[column] = current[column].wrapping_add(prediction);
        }
        output.extend_from_slice(&current);
        above = current;
    }
    Some(output)
}

fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let estimate = i16::from(left) + i16::from(up) - i16::from(corner);
    [left, up, corner]
        .into_iter()
        .min_by_key(|candidate| (estimate - i16::from(*candidate)).abs())
        .unwrap_or_default()
}

fn scan<'a>(pdf: &Pdf, body: &'a [u8]) -> Scan<'a> {
    let mut entries = Entries::new();
    let mut trailers = Vec::new();
    let mut containers = Vec::new();
    let mut stream_ends = StreamEnds::default();
    let mut position = 0;
    while let Some(offset) = body
        .get(position..)
        .and_then(|rest| rest.iter().position(|byte| matches!(byte, b'o' | b't')))
    {
        let found = position + offset;
        position = found + 1;
        let rest = &body[found..];
        if rest.starts_with(b"trailer") {
            let mut cursor = Cursor::at(body, found + b"trailer".len());
            if let Some(trailer) = cursor.dictionary() {
                position = cursor.position();
                trailers.push(trailer);
            }
        } else if rest.starts_with(b"obj")
            && let Some((start, id)) = object_header_before(body, found)
        {
            let offset = Location::Offset(start);
            entries.insert(
                id.obj_number,
                Entry {
                    generation: id.gen_number,
                    location: offset,
                },
            );
            let mut cursor = Cursor::at(body, found + b"obj".len());
            if let Some(dictionary) = cursor.dictionary() {
                position = cursor.position();
                if cursor.stream_start() {
                    if skip_stream(pdf, body, &dictionary, &mut cursor, &mut stream_ends) {
                        position = cursor.position();
                    }
                    match dictionary.get::<Name<'_>>("Type").as_deref() {
                        Some(b"XRef") => trailers.push(dictionary),
                        Some(b"ObjStm") => containers.push((start, id)),
                        _ => {}
                    }
                }
            }
        }
    }
    for (start, id) in containers {
        for (index, number) in numbers_inside(pdf, id).into_iter().enumerate() {
            let replaces = match entries.get(&number).map(|entry| entry.location) {
                Some(Location::Offset(offset)) => offset < start,
                _ => true,
            };
            if replaces {
                entries.insert(
                    number,
                    Entry {
                        generation: 0,
                        location: Location::Compressed {
                            container: id.obj_number,
                            index: index as u32,
                        },
                    },
                );
            }
        }
    }
    Scan { entries, trailers }
}

fn skip_stream(
    pdf: &Pdf,
    body: &[u8],
    dictionary: &Dict<'_>,
    cursor: &mut Cursor<'_>,
    stream_ends: &mut StreamEnds,
) -> bool {
    let length = match dictionary.get_raw::<Object<'_>>("Length") {
        Some(MaybeRef::Ref(reference)) => pdf.xref().get::<u32>(reference.into()),
        _ => dictionary.get::<u32>("Length"),
    };
    let confirmed = length.and_then(|length| cursor.stream_with_length(length as usize));
    if confirmed.is_some() {
        return true;
    }
    let start = cursor.position();
    let Some(end) = stream_ends.next_after(body, start) else {
        return false;
    };
    let mut searched = start;
    while let Some(offset) = find(&body[searched..end], b"obj") {
        let keyword = searched + offset;
        if object_header_before(body, keyword).is_some_and(|(header, _)| header >= start) {
            return false;
        }
        searched = keyword + b"obj".len();
    }
    cursor.take(end - start).is_some()
}

#[derive(Default)]
struct StreamEnds {
    searched_from: Option<usize>,
    found: Option<usize>,
}

impl StreamEnds {
    fn next_after(&mut self, body: &[u8], position: usize) -> Option<usize> {
        let is_known = self
            .searched_from
            .is_some_and(|from| position >= from && self.found.is_none_or(|end| position <= end));
        if !is_known {
            self.searched_from = Some(position);
            self.found = find(body.get(position..)?, b"endstream").map(|end| position + end);
        }
        self.found
    }
}

fn object_header_before(body: &[u8], keyword: usize) -> Option<(usize, ObjectIdentifier)> {
    let mut position = keyword;
    let mut step_back = |matches: fn(u8) -> bool| {
        let end = position;
        while position > 0 && matches(body[position - 1]) {
            position -= 1;
        }
        (end > position).then_some(position)
    };
    step_back(is_space);
    step_back(|byte| byte.is_ascii_digit())?;
    step_back(is_space)?;
    let start = step_back(|byte| byte.is_ascii_digit())?;
    let id = Cursor::at(body, start).object_header()?;
    Some((start, id))
}

fn numbers_inside(pdf: &Pdf, container: ObjectIdentifier) -> Vec<u32> {
    let Some(stream) = pdf.xref().get::<Stream<'_>>(container) else {
        return Vec::new();
    };
    let count = stream.dict().get::<u32>("N").unwrap_or_default();
    let Ok(data) = stream.decoded_data() else {
        return Vec::new();
    };
    let mut cursor = Cursor::at(&data, 0);
    (0..count)
        .map_while(|_| {
            let number = u32::try_from(cursor.number()?).ok()?;
            cursor.number()?;
            Some(number)
        })
        .collect()
}

impl Entry {
    pub fn at(offset: usize, generation: i32) -> Self {
        Self {
            generation,
            location: Location::Offset(offset),
        }
    }
}

pub(crate) fn file_identifiers(trailer: &Dictionary) -> Option<(&[u8], &[u8])> {
    match trailer.get("ID") {
        Some(Value::Array(ids)) => match ids.as_slice() {
            [Value::String(first), Value::String(second)] => Some((first, second)),
            _ => None,
        },
        _ => None,
    }
}
