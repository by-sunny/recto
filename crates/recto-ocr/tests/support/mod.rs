#![allow(dead_code)]

pub mod passages;
pub mod pictures;

use recto_document::Document;
use recto_render::{Renderer, Settings};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

pub const A4: (f32, f32) = (595.0, 842.0);
pub const BLACK: [f32; 3] = [0.0, 0.0, 0.0];
pub const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

pub struct Font {
    data: Vec<u8>,
}

impl Font {
    pub fn open(path: &Path) -> Self {
        Self {
            data: std::fs::read(path).expect("the font file is readable"),
        }
    }

    pub fn bundled(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../recto-edit/assets/fonts");
        Self::open(&folder.join(format!("{name}.ttf")))
    }

    fn reference(&self) -> FontRef<'_> {
        FontRef::new(&self.data).expect("the font is valid")
    }

    fn glyph(&self, character: char) -> u16 {
        let glyph = self.reference().charmap().map(character);
        glyph.map_or(0, |glyph| glyph.to_u32() as u16)
    }

    pub fn has(&self, character: char) -> bool {
        self.glyph(character) != 0
    }

    pub fn width_of(&self, text: &str, size: f32) -> f32 {
        let font = self.reference();
        let metrics = font.glyph_metrics(Size::new(size), LocationRef::default());
        text.chars()
            .filter_map(|character| metrics.advance_width(self.glyph(character).into()))
            .sum()
    }

    pub fn outlines_of(&self, text: &str, size: f32, x: f32, y: f32, height: f32) -> String {
        let font = self.reference();
        let mut pen = Pen {
            content: String::new(),
            x,
            y: height - y,
            at: (0.0, 0.0),
        };
        for character in text.chars() {
            let glyph = self.glyph(character).into();
            if let Some(outline) = font.outline_glyphs().get(glyph) {
                let settings = DrawSettings::unhinted(Size::new(size), LocationRef::default());
                let _ = outline.draw(settings, &mut pen);
                pen.content.push_str("f\n");
            }
            pen.x += self.width_of(&character.to_string(), size);
        }
        pen.content
    }

    pub fn wrapped(&self, text: &str, size: f32, width: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            match lines.last_mut() {
                Some(line) if self.width_of(&format!("{line} {word}"), size) <= width => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
        lines
    }
}

struct Pen {
    content: String,
    x: f32,
    y: f32,
    at: (f32, f32),
}

impl Pen {
    fn put(&mut self, points: &[(f32, f32)], operator: &str) {
        for (x, y) in points {
            let _ = write!(self.content, "{} {} ", self.x + x, self.y + y);
        }
        self.content.push_str(operator);
        self.content.push(' ');
        self.at = points.last().copied().unwrap_or(self.at);
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.put(&[(x, y)], "m");
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.put(&[(x, y)], "l");
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let from = self.at;
        let toward = |a: f32, b: f32| a + (b - a) * 2.0 / 3.0;
        self.put(
            &[
                (toward(from.0, cx), toward(from.1, cy)),
                (toward(x, cx), toward(y, cy)),
                (x, y),
            ],
            "c",
        );
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.put(&[(ax, ay), (bx, by), (x, y)], "c");
    }

    fn close(&mut self) {
        self.content.push_str("h ");
    }
}

struct Embedded {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

pub struct Sheet {
    width: f32,
    height: f32,
    content: String,
    entries: String,
    pictures: Vec<Embedded>,
}

pub struct Hand<'f> {
    pub font: &'f str,
    pub size: f32,
    pub color: [f32; 3],
    pub degrees: f32,
}

impl Sheet {
    pub fn new((width, height): (f32, f32)) -> Self {
        Self {
            width,
            height,
            content: String::new(),
            entries: String::new(),
            pictures: Vec::new(),
        }
    }

    pub fn with_entries(mut self, entries: &str) -> Self {
        self.entries.push_str(entries);
        self
    }

    pub fn write(&mut self, book: &mut Book, hand: &Hand<'_>, x: f32, y: f32, text: &str) {
        self.write_as(book, hand, x, y, text, 0);
    }

    pub fn write_invisibly(
        &mut self,
        book: &mut Book,
        hand: &Hand<'_>,
        x: f32,
        y: f32,
        text: &str,
    ) {
        self.write_as(book, hand, x, y, text, 3);
    }

    fn write_as(&mut self, book: &mut Book, hand: &Hand<'_>, x: f32, y: f32, text: &str, mode: u8) {
        let face = book.face(hand.font);
        let codes = text.chars().fold(String::new(), |mut codes, character| {
            let glyph = face.font.glyph(character);
            face.used.insert(glyph, character);
            let _ = write!(codes, "{glyph:04X}");
            codes
        });
        let (sine, cosine) = hand.degrees.to_radians().sin_cos();
        let [r, g, b] = hand.color;
        let _ = writeln!(
            self.content,
            "BT /{} {} Tf {r} {g} {b} rg {mode} Tr {cosine} {} {sine} {cosine} {x} {} Tm <{codes}> Tj ET",
            hand.font,
            hand.size,
            -sine,
            self.height - y,
        );
    }

    pub fn write_paragraph(
        &mut self,
        book: &mut Book,
        hand: &Hand<'_>,
        (x, y): (f32, f32),
        width: f32,
        text: &str,
    ) -> f32 {
        let lines = book.face(hand.font).font.wrapped(text, hand.size, width);
        let mut y = y;
        for line in lines {
            self.write(book, hand, x, y, &line);
            y += hand.size * 1.4;
        }
        y
    }

    pub fn fill(&mut self, color: [f32; 3], x: f32, y: f32, width: f32, height: f32) {
        let [r, g, b] = color;
        let _ = writeln!(
            self.content,
            "{r} {g} {b} rg {x} {} {width} {height} re f",
            self.height - y - height
        );
    }

    pub fn draw_line(&mut self, color: [f32; 3], thickness: f32, points: &[(f32, f32)]) {
        let [r, g, b] = color;
        let _ = write!(self.content, "{r} {g} {b} RG {thickness} w ");
        for (index, (x, y)) in points.iter().enumerate() {
            let operator = if index == 0 { "m" } else { "l" };
            let _ = write!(self.content, "{x} {} {operator} ", self.height - y);
        }
        self.content.push_str("S\n");
    }

    pub fn draw_raw(&mut self, operators: &str) {
        self.content.push_str(operators);
    }

    pub fn place_picture(
        &mut self,
        (pixels_across, pixels_down): (u32, u32),
        rgb: Vec<u8>,
        [x, y, width, height]: [f32; 4],
    ) {
        let _ = writeln!(
            self.content,
            "q {width} 0 0 {height} {x} {} cm /P{} Do Q",
            self.height - y - height,
            self.pictures.len()
        );
        self.pictures.push(Embedded {
            width: pixels_across,
            height: pixels_down,
            rgb,
        });
    }
}

struct Face {
    font: Font,
    used: BTreeMap<u16, char>,
}

#[derive(Default)]
pub struct Book {
    faces: BTreeMap<String, Face>,
    sheets: Vec<Sheet>,
}

struct File {
    bytes: Vec<u8>,
    offsets: Vec<usize>,
}

impl File {
    fn put(&mut self, number: usize, body: &[u8]) {
        self.offsets[number - 1] = self.bytes.len();
        self.bytes.extend(format!("{number} 0 obj\n").bytes());
        self.bytes.extend(body);
        self.bytes.extend(b"\nendobj\n");
    }

    fn reserve(&mut self) -> usize {
        self.offsets.push(0);
        self.offsets.len()
    }

    fn add(&mut self, body: &[u8]) -> usize {
        let number = self.reserve();
        self.put(number, body);
        number
    }

    fn add_stream(&mut self, entries: &str, data: &[u8]) -> usize {
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(data, 4);
        let mut body = format!(
            "<< {entries} /Filter /FlateDecode /Length {} >>\nstream\n",
            packed.len()
        )
        .into_bytes();
        body.extend(packed);
        body.extend(b"\nendstream");
        self.add(&body)
    }
}

impl Book {
    pub fn with_font(mut self, name: &str, font: Font) -> Self {
        self.faces.insert(
            name.to_owned(),
            Face {
                font,
                used: BTreeMap::new(),
            },
        );
        self
    }

    pub fn font(&self, name: &str) -> &Font {
        &self.faces[name].font
    }

    fn face(&mut self, name: &str) -> &mut Face {
        self.faces.get_mut(name).expect("the font was added")
    }

    pub fn add(&mut self, sheet: Sheet) {
        self.sheets.push(sheet);
    }

    pub fn into_pdf(self) -> Vec<u8> {
        let mut file = File {
            bytes: b"%PDF-1.7\n".to_vec(),
            offsets: Vec::new(),
        };
        let catalog = file.reserve();
        let tree = file.reserve();
        file.put(
            catalog,
            format!("<< /Type /Catalog /Pages {tree} 0 R >>").as_bytes(),
        );
        let mut fonts = String::new();
        for (name, face) in &self.faces {
            let number = add_font(&mut file, name, face);
            let _ = write!(fonts, "/{name} {number} 0 R ");
        }
        let mut kids = String::new();
        for sheet in &self.sheets {
            let mut pictures = String::new();
            for (index, picture) in sheet.pictures.iter().enumerate() {
                let entries = format!(
                    "/Type /XObject /Subtype /Image /Width {} /Height {} /BitsPerComponent 8 \
                     /ColorSpace /DeviceRGB",
                    picture.width, picture.height
                );
                let number = file.add_stream(&entries, &picture.rgb);
                let _ = write!(pictures, "/P{index} {number} 0 R ");
            }
            let content = file.add_stream("", sheet.content.as_bytes());
            let page = file.add(
                format!(
                    "<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 {} {}] /Contents {content} 0 R \
                     /Resources << /Font << {fonts} >> /XObject << {pictures} >> >> {} >>",
                    sheet.width, sheet.height, sheet.entries
                )
                .as_bytes(),
            );
            let _ = write!(kids, "{page} 0 R ");
        }
        file.put(
            tree,
            format!(
                "<< /Type /Pages /Kids [{kids}] /Count {} >>",
                self.sheets.len()
            )
            .as_bytes(),
        );
        let table = file.bytes.len();
        let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", file.offsets.len() + 1);
        for offset in &file.offsets {
            let _ = writeln!(tail, "{offset:010} 00000 n ");
        }
        let _ = write!(
            tail,
            "trailer\n<< /Size {} /Root {catalog} 0 R >>\nstartxref\n{table}\n%%EOF\n",
            file.offsets.len() + 1
        );
        file.bytes.extend(tail.bytes());
        file.bytes
    }
}

fn add_font(file: &mut File, name: &str, face: &Face) -> usize {
    let font = face.font.reference();
    let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let units = f32::from(
        font.metrics(Size::unscaled(), LocationRef::default())
            .units_per_em,
    );
    let mut widths = String::new();
    let mut names = String::new();
    for (glyph, character) in &face.used {
        let width = metrics.advance_width((*glyph).into()).unwrap_or(0.0) * 1000.0 / units;
        let _ = write!(widths, "{glyph} [{width}] ");
        let _ = writeln!(names, "<{glyph:04X}> <{:04X}>", *character as u32);
    }
    let listed: Vec<&str> = names.lines().collect();
    let blocks = listed.chunks(100).fold(String::new(), |mut blocks, block| {
        let _ = writeln!(
            blocks,
            "{} beginbfchar\n{}\nendbfchar",
            block.len(),
            block.join("\n")
        );
        blocks
    });
    let mapping = file.add_stream(
        "",
        format!(
            "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapType 2 def \
             1 begincodespacerange <0000> <FFFF> endcodespacerange\n{blocks}endcmap end end"
        )
        .as_bytes(),
    );
    let program = file.add_stream("", &face.font.data);
    let descriptor = file.add(
        format!("<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontFile2 {program} 0 R >>")
            .as_bytes(),
    );
    let descendant = file.add(
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /DW 500 /W [{widths}] \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor {descriptor} 0 R /CIDToGIDMap /Identity >>"
        )
        .as_bytes(),
    );
    file.add(
        format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H \
             /DescendantFonts [{descendant} 0 R] /ToUnicode {mapping} 0 R >>"
        )
        .as_bytes(),
    )
}

pub fn render(document: &Document, page: usize, dots_per_inch: f32) -> pictures::Raster {
    let renderer: Renderer<()> =
        Renderer::start(document.clone(), Settings::default(), |_| (), |_| ());
    let drawn = renderer
        .print(page, dots_per_inch)
        .expect("the page exists");
    let (width, height) = (drawn.width() as usize, drawn.height() as usize);
    let mut rgb = Vec::with_capacity(width * height * 3);
    for band in drawn {
        let pixels = band.expect("the page can be drawn").pixels.bgra;
        for pixel in pixels.as_chunks::<4>().0 {
            rgb.extend([pixel[2], pixel[1], pixel[0]]);
        }
    }
    pictures::Raster { width, height, rgb }
}

pub fn models_folder() -> Option<PathBuf> {
    let folder = std::env::var_os("RECTO_MODELS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("models"),
        PathBuf::from,
    );
    folder.is_dir().then_some(folder)
}
