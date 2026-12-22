#![allow(dead_code)]

use recto_document::{Document, PagePoint};
use recto_text::{TextLayer, TextLayers};
use std::fmt::Write;
use std::sync::Arc;

pub const SANS: &str = "F1";
pub const SERIF: &str = "F2";
pub const MONO: &str = "F3";
pub const MAPPED: &str = "F4";
pub const NAMELESS: &str = "F5";
pub const EMBEDDED: &str = "F6";
pub const VERTICAL: &str = "F7";
pub const PAGE_WIDTH: f32 = 600.0;
pub const PAGE_HEIGHT: f32 = 800.0;

const TO_UNICODE: &str = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap \
/CMapType 2 def 1 begincodespacerange <00> <FF> endcodespacerange \
7 beginbfchar <01> <006600660069> <02> <00AD> <03> <0066006C> <04> <FB01> <05> <0000> \
<06> <F0B7> <07> <0075> endbfchar \
2 beginbfrange <20> <7E> <0020> <A0> <BA> <05D0> endbfrange \
endcmap end end";

const TO_UNICODE_WIDE: &str = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap \
/CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange \
1 beginbfrange <0000> <FFFE> <0000> endbfrange endcmap end end";

pub struct Page {
    pub content: String,
    pub entries: String,
}

impl From<&str> for Page {
    fn from(content: &str) -> Self {
        content.to_owned().into()
    }
}

impl From<String> for Page {
    fn from(content: String) -> Self {
        Self {
            content,
            entries: String::new(),
        }
    }
}

struct File {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
}

impl File {
    fn add(&mut self, body: &[u8]) -> usize {
        self.offsets.push(self.bytes.len());
        let number = self.offsets.len();
        self.bytes.extend(format!("{number} 0 obj\n").bytes());
        self.bytes.extend(body);
        self.bytes.extend(b"\nendobj\n");
        number
    }

    fn add_stream(&mut self, entries: &str, data: &[u8]) -> usize {
        let mut body = format!("<< {entries} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend(data);
        body.extend(b"\nendstream");
        self.add(&body)
    }
}

pub fn pdf(pages: Vec<Page>) -> Vec<u8> {
    pdf_with_resources(pages, "", &[])
}

pub fn pdf_with_resources(pages: Vec<Page>, resources: &str, streams: &[(&str, &str)]) -> Vec<u8> {
    let mut file = File {
        bytes: b"%PDF-1.7\n".to_vec(),
        offsets: Vec::new(),
    };
    file.add(b"<< /Type /Catalog /Pages 2 0 R >>");
    let first_page = 3 + streams.len();
    let kids: String = (0..pages.len()).fold(String::new(), |mut kids, index| {
        let _ = write!(kids, "{} 0 R ", first_page + index * 2);
        kids
    });
    let fonts = first_page + pages.len() * 2;
    file.add(
        format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} /MediaBox [0 0 {PAGE_WIDTH} {PAGE_HEIGHT}] \
             /Resources << /Font {fonts} 0 R {resources} >> >>",
            pages.len()
        )
        .as_bytes(),
    );
    for (entries, data) in streams {
        file.add_stream(entries, data.as_bytes());
    }
    for page in &pages {
        let number = file.offsets.len() + 1;
        file.add(
            format!(
                "<< /Type /Page /Parent 2 0 R /Contents {} 0 R {} >>",
                number + 1,
                page.entries
            )
            .as_bytes(),
        );
        file.add_stream("", page.content.as_bytes());
    }
    let next = |step: usize| format!("{} 0 R", fonts + step);
    let simple = |name: &str| {
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>")
    };
    let mapped = format!(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 0 /LastChar 255 \
         /Widths [{}] /ToUnicode {} >>",
        "500 ".repeat(256),
        next(1)
    );
    let nameless = format!(
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] \
         /FirstChar 0 /LastChar 255 /Widths [{}] /CharProcs << >> \
         /Encoding << /Differences [0 {}] >> >>",
        "500 ".repeat(256),
        (0..256).fold(String::new(), |mut names, code| {
            let _ = write!(names, "/shape{code} ");
            names
        })
    );
    let embedded = format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /Boxes /Encoding /Identity-H \
         /DescendantFonts [{}] >>",
        next(2)
    );
    let vertical = format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /Upright /Encoding /Identity-V \
         /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Upright \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> >>] \
         /ToUnicode {} >>",
        next(5)
    );
    file.add(
        format!(
            "<< /{SANS} {} /{SERIF} {} /{MONO} {} /{MAPPED} {mapped} /{NAMELESS} {nameless} \
             /{EMBEDDED} {embedded} /{VERTICAL} {vertical} >>",
            simple("Helvetica"),
            simple("Times-Roman"),
            simple("Courier"),
        )
        .as_bytes(),
    );
    file.add_stream("", TO_UNICODE.as_bytes());
    file.add(
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Boxes /DW 600 \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor {} /CIDToGIDMap /Identity >>",
            next(3)
        )
        .as_bytes(),
    );
    file.add(
        format!(
            "<< /Type /FontDescriptor /FontName /Boxes /Flags 4 /FontFile2 {} >>",
            next(4)
        )
        .as_bytes(),
    );
    file.add_stream("", &font_of_boxes("Größe"));
    file.add_stream("", TO_UNICODE_WIDE.as_bytes());

    let table = file.bytes.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", file.offsets.len() + 1);
    for offset in &file.offsets {
        let _ = writeln!(tail, "{offset:010} 00000 n ");
    }
    let _ = write!(
        tail,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n",
        file.offsets.len() + 1
    );
    file.bytes.extend(tail.bytes());
    file.bytes
}

fn font_of_boxes(characters: &str) -> Vec<u8> {
    let characters: Vec<char> = characters.chars().collect();
    let glyphs = characters.len() + 1;
    let short = |values: &[i32]| -> Vec<u8> {
        values
            .iter()
            .flat_map(|&value| (value as i16).to_be_bytes())
            .collect()
    };
    let mut head = short(&[1, 0, 1, 0]);
    head.extend([0; 4]);
    head.extend([0x5F, 0x0F, 0x3C, 0xF5]);
    head.extend(short(&[0, 1000]));
    head.extend([0; 16]);
    head.extend(short(&[0, 0, 600, 700, 0, 8, 2, 1, 0]));
    let mut metrics = short(&[1, 0, 800, -200, 0, 600, 0, 0, 600, 1, 0, 0, 0, 0, 0, 0, 0]);
    metrics.extend((glyphs as u16).to_be_bytes());
    let mut limits = short(&[1, 0]);
    limits.extend((glyphs as u16).to_be_bytes());
    limits.extend(short(&[4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]));
    let mut shape = short(&[1, 50, 0, 550, 700, 3, 0]);
    shape.extend([1, 1, 1, 1]);
    shape.extend(short(&[50, 500, 0, -500, 0, 0, 700, 0]));
    let widths: Vec<u8> = (0..glyphs).flat_map(|_| short(&[600, 50])).collect();
    let outlines: Vec<u8> = (0..glyphs).flat_map(|_| shape.clone()).collect();
    let locations: Vec<u8> = (0..=glyphs)
        .flat_map(|index| ((index * shape.len()) as u32).to_be_bytes())
        .collect();
    let mut groups: Vec<(u32, u32)> = characters
        .iter()
        .enumerate()
        .map(|(index, &character)| (u32::from(character), index as u32 + 1))
        .collect();
    groups.sort_unstable();
    let mut map = short(&[0, 1, 3, 10, 0, 12, 12, 0]);
    map.extend((16 + groups.len() as u32 * 12).to_be_bytes());
    map.extend([0; 4]);
    map.extend((groups.len() as u32).to_be_bytes());
    for (code, glyph) in groups {
        for value in [code, code, glyph] {
            map.extend(value.to_be_bytes());
        }
    }
    let tables: [(&[u8; 4], Vec<u8>); 7] = [
        (b"cmap", map),
        (b"glyf", outlines),
        (b"head", head),
        (b"hhea", metrics),
        (b"hmtx", widths),
        (b"loca", locations),
        (b"maxp", limits),
    ];
    let mut font = vec![0, 1, 0, 0];
    font.extend(short(&[tables.len() as i32, 64, 2, 48]));
    let mut offset = 12 + tables.len() * 16;
    for (tag, data) in &tables {
        font.extend(tag.as_slice());
        font.extend([0; 4]);
        font.extend((offset as u32).to_be_bytes());
        font.extend((data.len() as u32).to_be_bytes());
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in tables {
        font.extend(&data);
        font.resize(font.len().next_multiple_of(4), 0);
    }
    font
}

pub fn document(pages: Vec<Page>) -> Document {
    Document::from_bytes(pdf(pages), None).expect("the test document is valid")
}

pub fn layers(pages: Vec<Page>) -> TextLayers {
    TextLayers::new(document(pages))
}

pub fn layer(content: impl Into<Page>) -> Arc<TextLayer> {
    layers(vec![content.into()])
        .get(0)
        .expect("the page exists")
}

pub fn escaped(text: &str) -> String {
    text.chars().fold(String::new(), |mut output, character| {
        match character {
            '(' | ')' | '\\' => {
                output.push('\\');
                output.push(character);
            }
            '\u{0020}'..='\u{007E}' => output.push(character),
            '’' => output.push_str("\\222"),
            _ => {
                let _ = write!(output, "\\{:03o}", character as u32);
            }
        }
        output
    })
}

pub fn put(font: &str, size: f32, x: f32, y: f32, text: &str) -> String {
    raw(font, size, x, y, &format!("({}) Tj", escaped(text)))
}

pub fn raw(font: &str, size: f32, x: f32, y: f32, operators: &str) -> String {
    let y = PAGE_HEIGHT - y;
    format!("BT /{font} {size} Tf {x} {y} Td {operators} ET\n")
}

pub fn width_of(font: &str, size: f32, text: &str) -> f32 {
    let layer = layer(put(font, size, 50.0, 100.0, text));
    layer
        .bounds(0..layer.len())
        .map_or(0.0, |area| area.width())
}

pub struct Column {
    pub x: f32,
    pub top: f32,
    pub width: f32,
    pub size: f32,
}

impl Column {
    pub fn lines(&self, lines: &[&str]) -> Vec<String> {
        lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                let y = self.top + self.size * 1.2 * index as f32;
                let is_last = index + 1 == lines.len();
                let spaces = line.matches(' ').count();
                let missing = self.width - width_of(SERIF, self.size, line);
                let stretch = if is_last || spaces == 0 {
                    0.0
                } else {
                    missing / spaces as f32
                };
                let operators = format!("{stretch} Tw ({}) Tj 0 Tw", escaped(line));
                raw(SERIF, self.size, self.x, y, &operators)
            })
            .collect()
    }
}

pub fn at(x: f32, y: f32) -> PagePoint {
    PagePoint { x, y }
}

pub fn point_of(layer: &TextLayer, needle: &str) -> PagePoint {
    let start = offset_of(layer, needle);
    let area = layer
        .bounds(start..start + 1)
        .expect("the character has an area");
    at(
        area.left + area.width() * 0.25,
        (area.top + area.bottom) / 2.0,
    )
}

pub fn offset_of(layer: &TextLayer, needle: &str) -> usize {
    let characters: Vec<String> = (0..layer.len())
        .map(|index| layer.text_in(index..index + 1, Default::default()))
        .collect();
    (0..characters.len())
        .find(|&start| characters[start..].concat().starts_with(needle))
        .unwrap_or_else(|| panic!("{needle:?} is not on the page"))
}

pub fn nested_forms(calls: usize) -> Vec<u8> {
    let names: Vec<String> = (0..9).map(|level| format!("/X{level} Do ")).collect();
    let bodies: Vec<String> = (0..9)
        .map(|level| {
            names.get(level + 1).map_or_else(
                || put(SANS, 10.0, 50.0, 100.0, "deep"),
                |next| next.repeat(calls),
            )
        })
        .collect();
    let forms: Vec<(&str, &str)> = bodies
        .iter()
        .map(|body| {
            (
                "/Type /XObject /Subtype /Form /BBox [0 0 600 800]",
                body.as_str(),
            )
        })
        .collect();
    let objects: String = (0..9)
        .map(|level| format!("/X{level} {} 0 R ", level + 3))
        .collect();
    pdf_with_resources(
        vec!["/X0 Do".into()],
        &format!("/XObject << {objects} >>"),
        &forms,
    )
}
