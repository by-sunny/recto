use std::collections::BTreeMap;

pub(super) const CREATE_JOB: u16 = 0x0005;
pub(super) const SEND_DOCUMENT: u16 = 0x0006;
pub(super) const CANCEL_JOB: u16 = 0x0008;
pub(super) const GET_JOB_ATTRIBUTES: u16 = 0x0009;
pub(super) const GET_PRINTER_ATTRIBUTES: u16 = 0x000B;
pub(super) const GET_DEFAULT: u16 = 0x4001;
pub(super) const GET_PRINTERS: u16 = 0x4002;
pub(super) const CREATE_LOCAL_PRINTER: u16 = 0x4028;

const VERSION: [u8; 2] = [2, 0];
const DEPTH_LIMIT: usize = 8;
const LONGEST_TEXT: usize = 255;

const OPERATION_GROUP: u8 = 0x01;
const JOB_GROUP: u8 = 0x02;
const END_OF_GROUPS: u8 = 0x03;
const PRINTER_GROUP: u8 = 0x04;

const INTEGER: u8 = 0x21;
const BOOLEAN: u8 = 0x22;
const ENUM: u8 = 0x23;
const RANGE: u8 = 0x33;
const COLLECTION: u8 = 0x34;
const TEXT_WITH_LANGUAGE: u8 = 0x35;
const NAME_WITH_LANGUAGE: u8 = 0x36;
const END_OF_COLLECTION: u8 = 0x37;
const TEXT: u8 = 0x41;
const NAME: u8 = 0x42;
const KEYWORD: u8 = 0x44;
const URI: u8 = 0x45;
const CHARSET: u8 = 0x47;
const LANGUAGE: u8 = 0x48;
const MIME_TYPE: u8 = 0x49;
const MEMBER_NAME: u8 = 0x4A;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    Operation,
    Job,
    Printer,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Integer(i32),
    Boolean(bool),
    Range(i32, i32),
    Text(String),
    Members(Attributes),
    Other,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Attributes(BTreeMap<String, Vec<Value>>);

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Response {
    pub status: u16,
    pub groups: Vec<(Group, Attributes)>,
}

pub(super) struct Request {
    bytes: Vec<u8>,
    group: Group,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Unreadable;

impl Request {
    pub fn new(operation: u16) -> Self {
        let mut bytes = VERSION.to_vec();
        bytes.extend_from_slice(&operation.to_be_bytes());
        bytes.extend_from_slice(&1_u32.to_be_bytes());
        bytes.push(OPERATION_GROUP);
        let mut request = Self {
            bytes,
            group: Group::Operation,
        };
        request.put(CHARSET, "attributes-charset", b"utf-8");
        request.put(LANGUAGE, "attributes-natural-language", b"en");
        request
    }

    pub fn job_group(mut self) -> Self {
        self.bytes.push(JOB_GROUP);
        self.group = Group::Job;
        self
    }

    pub fn printer_group(mut self) -> Self {
        self.bytes.push(PRINTER_GROUP);
        self.group = Group::Printer;
        self
    }

    pub fn uri(mut self, name: &str, value: &str) -> Self {
        self.put(URI, name, value.as_bytes());
        self
    }

    pub fn name(mut self, name: &str, value: &str) -> Self {
        self.put(NAME, name, shortened(value).as_bytes());
        self
    }

    pub fn text(mut self, name: &str, value: &str) -> Self {
        self.put(TEXT, name, shortened(value).as_bytes());
        self
    }

    pub fn keyword(self, name: &str, value: &str) -> Self {
        self.keywords(name, &[value])
    }

    pub fn keywords(mut self, name: &str, values: &[&str]) -> Self {
        for (index, value) in values.iter().enumerate() {
            let name = if index == 0 { name } else { "" };
            self.put(KEYWORD, name, value.as_bytes());
        }
        self
    }

    pub fn mime_type(mut self, name: &str, value: &str) -> Self {
        self.put(MIME_TYPE, name, value.as_bytes());
        self
    }

    pub fn integer(mut self, name: &str, value: i32) -> Self {
        self.put(INTEGER, name, &value.to_be_bytes());
        self
    }

    pub fn boolean(mut self, name: &str, value: bool) -> Self {
        self.put(BOOLEAN, name, &[value.into()]);
        self
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.bytes.push(END_OF_GROUPS);
        self.bytes
    }

    fn put(&mut self, tag: u8, name: &str, value: &[u8]) {
        self.bytes.push(tag);
        self.put_block(name.as_bytes());
        self.put_block(value);
    }

    fn put_block(&mut self, block: &[u8]) {
        let length = u16::try_from(block.len()).unwrap_or(u16::MAX);
        self.bytes.extend_from_slice(&length.to_be_bytes());
        self.bytes.extend_from_slice(&block[..length.into()]);
    }
}

fn shortened(text: &str) -> &str {
    &text[..text.floor_char_boundary(LONGEST_TEXT)]
}

impl Attributes {
    pub fn all(&self, name: &str) -> &[Value] {
        self.0.get(name).map_or(&[], Vec::as_slice)
    }

    pub fn first(&self, name: &str) -> Option<&Value> {
        self.all(name).first()
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.first(name).and_then(Value::as_text)
    }

    pub fn texts(&self, name: &str) -> impl Iterator<Item = &str> {
        self.all(name).iter().filter_map(Value::as_text)
    }

    pub fn integer(&self, name: &str) -> Option<i32> {
        self.first(name).and_then(Value::as_integer)
    }

    pub fn boolean(&self, name: &str) -> Option<bool> {
        match self.first(name)? {
            Value::Boolean(value) => Some(*value),
            _ => None,
        }
    }
}

impl Value {
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_integer(&self) -> Option<i32> {
        match self {
            Self::Integer(number) => Some(*number),
            _ => None,
        }
    }

    pub fn as_members(&self) -> Option<&Attributes> {
        match self {
            Self::Members(members) => Some(members),
            _ => None,
        }
    }
}

impl Response {
    pub fn read(bytes: &[u8]) -> Result<Self, Unreadable> {
        let mut reader = Reader { bytes };
        reader.take(2)?;
        let status = reader.number()?;
        reader.take(4)?;
        let mut groups: Vec<(Group, Attributes)> = Vec::new();
        let mut last_name = String::new();
        loop {
            let tag = reader.byte()?;
            match tag {
                END_OF_GROUPS => break,
                OPERATION_GROUP => groups.push((Group::Operation, Attributes::default())),
                JOB_GROUP => groups.push((Group::Job, Attributes::default())),
                PRINTER_GROUP => groups.push((Group::Printer, Attributes::default())),
                0x00..=0x0F => groups.push((Group::Other, Attributes::default())),
                _ => {
                    let name = reader.block()?;
                    let raw = reader.block()?;
                    let value = reader.value(tag, raw, DEPTH_LIMIT)?;
                    if !name.is_empty() {
                        last_name = String::from_utf8_lossy(name).into_owned();
                    }
                    let (_, attributes) = groups.last_mut().ok_or(Unreadable)?;
                    attributes
                        .0
                        .entry(last_name.clone())
                        .or_default()
                        .push(value);
                }
            }
        }
        Ok(Self { status, groups })
    }

    pub fn is_success(&self) -> bool {
        self.status < 0x0100
    }

    pub fn group(&self, wanted: Group) -> Option<&Attributes> {
        self.each(wanted).next()
    }

    pub fn each(&self, wanted: Group) -> impl Iterator<Item = &Attributes> {
        self.groups
            .iter()
            .filter(move |(group, _)| *group == wanted)
            .map(|(_, attributes)| attributes)
    }

    pub fn message(&self) -> Option<&str> {
        self.group(Group::Operation)?.text("status-message")
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], Unreadable> {
        let (taken, rest) = self.bytes.split_at_checked(count).ok_or(Unreadable)?;
        self.bytes = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, Unreadable> {
        Ok(self.take(1)?[0])
    }

    fn number(&mut self) -> Result<u16, Unreadable> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn block(&mut self) -> Result<&'a [u8], Unreadable> {
        let length = self.number()?;
        self.take(length.into())
    }

    fn value(&mut self, tag: u8, raw: &[u8], depth: usize) -> Result<Value, Unreadable> {
        let integer = |bytes: &[u8]| {
            <[u8; 4]>::try_from(bytes)
                .map(i32::from_be_bytes)
                .map_err(|_| Unreadable)
        };
        Ok(match tag {
            INTEGER | ENUM => Value::Integer(integer(raw)?),
            BOOLEAN => Value::Boolean(raw.first().is_some_and(|byte| *byte != 0)),
            RANGE if raw.len() == 8 => Value::Range(integer(&raw[..4])?, integer(&raw[4..])?),
            TEXT_WITH_LANGUAGE | NAME_WITH_LANGUAGE => {
                let mut parts = Reader { bytes: raw };
                parts.block()?;
                Value::Text(String::from_utf8_lossy(parts.block()?).into_owned())
            }
            0x40..=0x49 => Value::Text(String::from_utf8_lossy(raw).into_owned()),
            COLLECTION => self.collection(depth.checked_sub(1).ok_or(Unreadable)?)?,
            _ => Value::Other,
        })
    }

    fn collection(&mut self, depth: usize) -> Result<Value, Unreadable> {
        let mut members = Attributes::default();
        let mut name = String::new();
        loop {
            let tag = self.byte()?;
            self.block()?;
            let raw = self.block()?;
            match tag {
                END_OF_COLLECTION => return Ok(Value::Members(members)),
                MEMBER_NAME => name = String::from_utf8_lossy(raw).into_owned(),
                tag => {
                    let value = self.value(tag, raw, depth)?;
                    members.0.entry(name.clone()).or_default().push(value);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attribute(tag: u8, name: &str, value: &[u8]) -> Vec<u8> {
        let mut bytes = vec![tag];
        for block in [name.as_bytes(), value] {
            bytes.extend_from_slice(&(block.len() as u16).to_be_bytes());
            bytes.extend_from_slice(block);
        }
        bytes
    }

    fn response(parts: &[Vec<u8>]) -> Vec<u8> {
        [
            vec![2, 0, 0, 0, 0, 0, 0, 1],
            parts.concat(),
            vec![END_OF_GROUPS],
        ]
        .concat()
    }

    #[test]
    fn a_request_can_be_read_back() {
        let bytes = Request::new(CREATE_JOB)
            .uri("printer-uri", "ipp://localhost/printers/Büro")
            .job_group()
            .integer("copies", 3)
            .keywords("requested-attributes", &["media", "sides"])
            .boolean("last-document", true)
            .finish();
        let read = Response::read(&bytes).unwrap();
        assert_eq!(read.status, CREATE_JOB);
        let operation = read.group(Group::Operation).unwrap();
        assert_eq!(operation.text("attributes-charset"), Some("utf-8"));
        assert_eq!(
            operation.text("printer-uri"),
            Some("ipp://localhost/printers/Büro")
        );
        let job = read.group(Group::Job).unwrap();
        assert_eq!(job.integer("copies"), Some(3));
        assert_eq!(job.boolean("last-document"), Some(true));
        let names: Vec<_> = job.texts("requested-attributes").collect();
        assert_eq!(names, ["media", "sides"]);
    }

    #[test]
    fn reads_paper_descriptions_with_nested_parts() {
        let bytes = response(&[
            vec![PRINTER_GROUP],
            attribute(COLLECTION, "media-col-database", b""),
            attribute(MEMBER_NAME, "", b"media-size"),
            attribute(COLLECTION, "", b""),
            attribute(MEMBER_NAME, "", b"x-dimension"),
            attribute(INTEGER, "", &21_000_i32.to_be_bytes()),
            attribute(END_OF_COLLECTION, "", b""),
            attribute(MEMBER_NAME, "", b"media-top-margin"),
            attribute(INTEGER, "", &423_i32.to_be_bytes()),
            attribute(END_OF_COLLECTION, "", b""),
            attribute(KEYWORD, "media-default", b"iso_a4_210x297mm"),
        ]);
        let read = Response::read(&bytes).unwrap();
        let printer = read.group(Group::Printer).unwrap();
        let paper = printer
            .first("media-col-database")
            .unwrap()
            .as_members()
            .unwrap();
        assert_eq!(paper.integer("media-top-margin"), Some(423));
        let size = paper.first("media-size").unwrap().as_members().unwrap();
        assert_eq!(size.integer("x-dimension"), Some(21_000));
        assert_eq!(printer.text("media-default"), Some("iso_a4_210x297mm"));
    }

    #[test]
    fn reads_texts_that_name_their_language() {
        let value = [&[0, 2][..], b"de", &[0, 7], "Drücke".as_bytes()].concat();
        let bytes = response(&[
            vec![OPERATION_GROUP],
            attribute(TEXT_WITH_LANGUAGE, "status-message", &value),
        ]);
        assert_eq!(Response::read(&bytes).unwrap().message(), Some("Drücke"));
    }

    #[test]
    fn broken_answers_are_refused_without_harm() {
        let nested = attribute(COLLECTION, "", b"").repeat(1000);
        let endless = response(&[vec![PRINTER_GROUP], nested]);
        assert_eq!(Response::read(&endless), Err(Unreadable));
        assert_eq!(Response::read(&[]), Err(Unreadable));
        assert_eq!(
            Response::read(&response(&[attribute(INTEGER, "a", b"xy")])),
            Err(Unreadable)
        );
        let valid = response(&[
            vec![PRINTER_GROUP],
            attribute(NAME, "printer-name", b"Test"),
            attribute(RANGE, "copies-supported", &[0, 0, 0, 1, 0, 0, 0, 99]),
        ]);
        for end in 0..valid.len() {
            let _ = Response::read(&valid[..end]);
        }
        for position in 0..valid.len() {
            for replacement in [0, 1, 0x34, 0x37, 0x4A, 0x7F, 0xFF] {
                let mut damaged = valid.clone();
                damaged[position] = replacement;
                let _ = Response::read(&damaged);
            }
        }
    }

    #[test]
    fn long_names_end_at_a_whole_character() {
        let bytes = Request::new(CREATE_JOB)
            .name("job-name", &"ä".repeat(300))
            .finish();
        let read = Response::read(&bytes).unwrap();
        let name = read
            .group(Group::Operation)
            .unwrap()
            .text("job-name")
            .unwrap();
        assert_eq!(name, "ä".repeat(127));
    }
}
