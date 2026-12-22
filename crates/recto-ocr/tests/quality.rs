mod support;

use recto_document::Document;
use recto_ocr::{Models, Picture, Recognizer, Request};
use recto_text::{LineBreaks, SearchOptions, SearchPattern, TextLayer, TextLayers};
use std::path::Path;
use std::sync::Arc;
use support::passages::{LANGUAGES, NOTES};
use support::pictures::Raster;
use support::*;

const DOTS_PER_INCH: f32 = 170.0;

fn recognizer() -> Option<Recognizer> {
    let folder = models_folder();
    if folder.is_none() {
        eprintln!("skipped, the models are not in crates/recto-ocr/models");
    }
    let models = Models::in_folder(&folder?).expect("the models are complete");
    Some(Recognizer::new(models, 4).expect("the models can be loaded"))
}

fn book() -> Book {
    let hand = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fonts");
    Book::default()
        .with_font("Sans", Font::bundled("LiberationSans-Regular"))
        .with_font(
            "Hand",
            Font::open(&hand.join("ArchitectsDaughter-Regular.ttf")),
        )
}

fn black(font: &str, size: f32) -> Hand<'_> {
    Hand {
        font,
        size,
        color: BLACK,
        degrees: 0.0,
    }
}

fn passage(book: &mut Book, hand: &Hand<'_>, width: f32, text: &str) -> Sheet {
    let mut sheet = Sheet::new(A4);
    sheet.write_paragraph(book, hand, (60.0, 90.0), width, text);
    sheet
}

fn drawn(mut book: Book, sheet: Sheet) -> Raster {
    book.add(sheet);
    let document = Document::from_bytes(book.into_pdf(), None).expect("the page is valid");
    render(&document, 0, DOTS_PER_INCH)
}

fn read(recognizer: &Recognizer, raster: Raster) -> Arc<TextLayer> {
    let scale = DOTS_PER_INCH / 72.0;
    let size = (raster.width as f32 / scale, raster.height as f32 / scale);
    let picture = Picture::from_rgb(raster.width as u32, raster.height as u32, raster.rgb)
        .expect("the page has a size");
    let lines = recognizer
        .read(&picture, &Request::whole_page(scale))
        .expect("the models work");
    let mut blank = Book::default();
    blank.add(Sheet::new(size));
    let document = Document::from_bytes(blank.into_pdf(), None).expect("the page is valid");
    let layers = TextLayers::new(document);
    layers.add_recognized(0, &lines);
    layers.get(0).expect("the page exists")
}

fn words(text: &str) -> Vec<char> {
    let text = text.replace(['’', '‘'], "'");
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().collect()
}

fn share_of_errors(wanted: &str, got: &str) -> f32 {
    let (wanted, got) = (words(wanted), words(got));
    let mut row: Vec<usize> = (0..=got.len()).collect();
    for (i, letter) in wanted.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, other) in got.iter().enumerate() {
            let changed = diagonal + usize::from(letter != other);
            diagonal = row[j + 1];
            row[j + 1] = changed.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[got.len()] as f32 / wanted.len() as f32
}

fn text_of(layer: &TextLayer) -> String {
    layer.text_in(0..layer.len(), LineBreaks::JoinParagraphs)
}

#[track_caller]
fn assert_reads(layer: &TextLayer, wanted: &str, most: f32, name: &str) {
    let got = text_of(layer);
    let errors = share_of_errors(wanted, &got);
    assert!(errors <= most, "{name}: {errors:.3}\n{wanted}\n{got}");
}

#[test]
fn print_in_every_language_is_read() {
    let Some(recognizer) = recognizer() else {
        return;
    };
    for (language, text) in LANGUAGES {
        let mut book = book();
        let sheet = passage(&mut book, &black("Sans", 11.0), 470.0, text);
        let layer = read(&recognizer, drawn(book, sheet));
        assert_reads(&layer, text, 0.01, language);
    }
}

#[test]
fn poor_and_turned_scans_are_read() {
    let Some(recognizer) = recognizer() else {
        return;
    };
    let text = LANGUAGES[0].1;
    let scan = || {
        let mut book = book();
        let sheet = passage(&mut book, &black("Sans", 11.0), 470.0, text);
        drawn(book, sheet)
    };
    let scans = [
        ("noise", scan().noisy(60.0, 7)),
        ("blurred", scan().blurred()),
        ("85 dpi", scan().shrunk(2)),
        ("faded", scan().faded().noisy(30.0, 5)),
        ("turned right", scan().turned(1)),
        ("upside down", scan().turned(2)),
        ("turned left", scan().turned(3)),
    ];
    for (name, raster) in scans {
        let layer = if name == "85 dpi" {
            let doubled = Raster {
                width: raster.width * 2,
                height: raster.height * 2,
                rgb: doubled(&raster),
            };
            read(&recognizer, doubled)
        } else {
            read(&recognizer, raster)
        };
        assert_reads(&layer, text, 0.01, name);
    }
}

fn doubled(raster: &Raster) -> Vec<u8> {
    (0..raster.height * 2)
        .flat_map(|y| (0..raster.width * 2).map(move |x| (y / 2 * raster.width + x / 2) * 3))
        .flat_map(|at| [raster.rgb[at], raster.rgb[at + 1], raster.rgb[at + 2]])
        .collect()
}

#[test]
fn slanted_and_colored_text_is_read() {
    let Some(recognizer) = recognizer() else {
        return;
    };
    let text = LANGUAGES[0].1;
    for degrees in [3.0_f32, -8.0, 20.0] {
        let mut book = book();
        let mut sheet = Sheet::new(A4);
        let (sine, cosine) = degrees.to_radians().sin_cos();
        let lines = book.font("Sans").wrapped(text, 11.0, 360.0);
        for (index, line) in lines.iter().enumerate() {
            let down = index as f32 * 16.0;
            let hand = Hand {
                degrees,
                ..black("Sans", 11.0)
            };
            let (x, y) = (150.0 - down * sine, 300.0 + down * cosine);
            sheet.write(&mut book, &hand, x, y, line);
        }
        let layer = read(&recognizer, drawn(book, sheet));
        assert_reads(&layer, text, 0.01, &format!("{degrees} degrees"));
        let first = layer.tight_areas(0..layer.line_around(0).end)[0];
        let slope = (first.top_end.y - first.top_start.y) / (first.top_end.x - first.top_start.x);
        assert!((slope - degrees.to_radians().tan()).abs() < 0.01, "{slope}");
    }
    for (paper, color) in [([0.05, 0.1, 0.3], WHITE), ([0.9; 3], [0.75, 0.1, 0.1])] {
        let mut book = book();
        let mut sheet = Sheet::new(A4);
        sheet.fill(paper, 0.0, 0.0, A4.0, A4.1);
        let hand = Hand {
            color,
            ..black("Sans", 11.0)
        };
        sheet.write_paragraph(&mut book, &hand, (60.0, 90.0), 470.0, text);
        let layer = read(&recognizer, drawn(book, sheet));
        assert_reads(&layer, text, 0.01, "colours");
    }
}

#[test]
fn columns_and_tables_keep_their_order() {
    let Some(recognizer) = recognizer() else {
        return;
    };
    let mut columns = book();
    let mut sheet = Sheet::new(A4);
    for (x, language) in [(50.0, 0), (310.0, 1)] {
        let hand = black("Sans", 10.0);
        let text = LANGUAGES[language].1;
        sheet.write_paragraph(&mut columns, &hand, (x, 80.0), 235.0, text);
    }
    let layer = read(&recognizer, drawn(columns, sheet));
    let both = format!("{} {}", LANGUAGES[0].1, LANGUAGES[1].1);
    assert_reads(&layer, &both, 0.01, "columns");

    let mut table = book();
    let mut sheet = Sheet::new(A4);
    let rows = [
        ["Jahr", "Menge", "Preis"],
        ["2001", "41 t", "7,50"],
        ["2002", "43 t", "8,20"],
        ["2005", "52 t", "9,90"],
    ];
    for (row, cells) in rows.iter().enumerate() {
        let y = 100.0 + 24.0 * row as f32;
        for (column, cell) in cells.iter().enumerate() {
            let x = 70.0 + 120.0 * column as f32;
            sheet.write(&mut table, &black("Sans", 11.0), x, y, cell);
        }
        sheet.draw_line(BLACK, 0.7, &[(62.0, y + 8.0), (430.0, y + 8.0)]);
    }
    let layer = read(&recognizer, drawn(table, sheet));
    let wanted: Vec<String> = rows.iter().map(|cells| cells.join("\t")).collect();
    let got = layer.text_in(0..layer.len(), LineBreaks::KeepLines);
    assert_eq!(got.replace(' ', ""), wanted.join("\n").replace(' ', ""));
}

#[test]
fn notes_on_graph_paper_can_be_searched() {
    let Some(recognizer) = recognizer() else {
        return;
    };
    let mut book = book();
    let mut sheet = Sheet::new(A4);
    for step in 0..60 {
        let at = step as f32 * 14.17;
        sheet.draw_line([0.7, 0.8, 0.95], 0.5, &[(at, 0.0), (at, A4.1)]);
        sheet.draw_line([0.7, 0.8, 0.95], 0.5, &[(0.0, at), (A4.0, at)]);
    }
    for (index, note) in NOTES.iter().enumerate() {
        let hand = Hand {
            color: [0.1, 0.2, 0.7],
            degrees: [0.0, 1.5, -2.0][index % 3],
            ..black("Hand", 16.0)
        };
        sheet.write(&mut book, &hand, 60.0, 80.0 + 34.0 * index as f32, note);
    }
    sheet.draw_line(BLACK, 1.0, &[(100.0, 700.0), (300.0, 550.0)]);
    sheet.draw_line(BLACK, 1.0, &[(300.0, 550.0), (290.0, 565.0)]);
    let layer = read(&recognizer, drawn(book, sheet));
    assert_reads(&layer, &NOTES.join(" "), 0.05, "graph paper");
    let words = NOTES.iter().flat_map(|note| note.split(' '));
    let words: Vec<&str> = words.filter(|word| word.chars().count() > 4).collect();
    let is_found = |word: &&&str| {
        let pattern = SearchPattern::new(word, SearchOptions::default());
        !layer.find(&pattern).is_empty() || !layer.find_similar(&pattern).is_empty()
    };
    let found = words.iter().filter(is_found).count();
    assert!(found * 20 >= words.len() * 19, "{found} of {}", words.len());
}
