#![allow(clippy::unwrap_used)]

mod common;

use common::documents::{FormOptions, Objects, PageShape, add_page, annotated, form};
use common::{area, document, field, field_id, fixture, open, saved};
use recto_edit::recto_document::{Document, PagePoint};
use recto_edit::{
    AnnotationContent, Color, EditSession, FieldKind, FieldValue, NewAnnotation, SaveError, TextBox,
};
use std::time::{Duration, Instant};

const INJECTIONS: [&str; 6] = [
    ") >> endobj 1 0 obj << /Type /Catalog >> endobj",
    "\\",
    "\\) Tj ET Q (",
    "> stream endstream",
    "\u{0}\u{1b}\u{FEFF}\u{202E}",
    "%%EOF\nstartxref\n0\n%%EOF",
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize
    }

    fn below(&mut self, limit: usize) -> usize {
        self.next() % limit.max(1)
    }
}

fn touch_everything(document: Document, password: Option<&str>) {
    let mut session = EditSession::unlocked_with(document.clone(), password);
    let _ = (session.signatures(), session.permissions());
    let _ = session.snapshot().document();
    for page in 0..document.page_count().min(4) {
        for mut annotation in session.annotations(page) {
            annotation.color = Color::new(1, 2, 3);
            let _ = session.change_annotation(&annotation);
            let _ = session.move_annotation(annotation.id, 3.0, 4.0);
        }
        let _ = session.add_annotation(NewAnnotation::new(
            page,
            AnnotationContent::highlight([area(10.0, 10.0, 60.0, 20.0)]),
        ));
        let _ = session.annotation_at(page, PagePoint { x: 50.0, y: 50.0 }, 3.0);
    }
    for field in session.fields().into_iter().take(50) {
        let value = match &field.kind {
            FieldKind::Text(_) => FieldValue::Text("Łódź 12".to_owned()),
            _ => FieldValue::Choices(vec![0]),
        };
        let _ = session.set_field(field.id, value);
    }
    let first: Vec<_> = session
        .annotations(0)
        .iter()
        .take(1)
        .map(|annotation| annotation.id)
        .collect();
    let _ = session.remove_annotations(&first);
    let _ = session.snapshot().document();
    if let Ok(bytes) = session.snapshot().to_bytes() {
        let reopened = Document::from_bytes(bytes, password).expect("a written file opens");
        assert_eq!(reopened.page_count(), document.page_count());
    }
    while session.undo().is_some() {}
    assert!(!session.has_unsaved_changes());
}

#[test]
fn survives_randomly_damaged_files() {
    let rounds: usize = std::env::var("RECTO_DAMAGE_ROUNDS")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(60);
    let sources = [
        (form(&FormOptions::default()), None),
        (annotated(), None),
        (fixture("object-streams.pdf"), None),
        (fixture("encrypted-aes-128.pdf"), Some("secret")),
    ];
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for (source, password) in sources {
        for round in 0..rounds {
            let mut damaged = source.clone();
            for _ in 0..=random.below(6) {
                let position = random.below(damaged.len());
                match random.below(5) {
                    0 => damaged[position] = random.next() as u8,
                    1 => damaged[position] = b"0123456789/<>[]()"[random.below(17)],
                    2 => {
                        let end = (position + random.below(40)).min(damaged.len());
                        damaged.drain(position..end);
                    }
                    3 => {
                        let from = random.below(damaged.len());
                        let end = (from + random.below(60)).min(damaged.len());
                        let part = damaged[from..end].to_vec();
                        damaged.splice(position..position, part);
                    }
                    _ => {
                        let digits = damaged[position..]
                            .iter()
                            .position(u8::is_ascii_digit)
                            .map(|offset| position + offset);
                        if let Some(digit) = digits {
                            damaged[digit] = b'0' + random.below(10) as u8;
                        }
                    }
                }
                if damaged.is_empty() {
                    break;
                }
            }
            let start = Instant::now();
            if let Ok(document) = Document::from_bytes(damaged, password) {
                touch_everything(document, password);
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "round {round} took too long"
            );
        }
    }
}

#[test]
fn texts_cannot_break_out_of_the_pdf_syntax() {
    for injection in INJECTIONS {
        let source = form(&FormOptions::default());
        let mut session = open(&source).written_by(injection);
        for name in ["person.name", "remarks", "country"] {
            let id = field_id(&session, name);
            session
                .set_field(id, FieldValue::Text(injection.to_owned()))
                .unwrap();
        }
        session
            .add_annotation(NewAnnotation::new(
                0,
                AnnotationContent::Text(TextBox {
                    area: area(10.0, 10.0, 200.0, 60.0),
                    text: injection.to_owned(),
                    font: Default::default(),
                    size: 10.0,
                    alignment: Default::default(),
                }),
            ))
            .unwrap();
        session
            .add_annotation(
                NewAnnotation::new(
                    0,
                    AnnotationContent::Note {
                        position: PagePoint { x: 1.0, y: 1.0 },
                    },
                )
                .with_comment(injection),
            )
            .unwrap();
        let expected = field(&session, "remarks").value;
        let reopened = open(&saved(&session));
        assert_eq!(field(&reopened, "remarks").value, expected);
        assert_eq!(reopened.fields().len(), 11);
        let annotations = reopened.annotations(0);
        assert_eq!(annotations.len(), 2);
        assert_eq!(
            annotations[1].comment,
            injection.replace(['\u{0}', '\u{1b}'], "")
        );
    }
}

#[test]
fn field_trees_with_cycles_end() {
    let mut objects = Objects::starting_with_catalog("/AcroForm << /Fields [3 0 R 4 0 R] >>");
    objects.add("<< /T (a) /Parent 4 0 R /Kids [4 0 R 5 0 R 3 0 R] >>");
    objects.add("<< /T (b) /Parent 3 0 R /Kids [3 0 R 4 0 R] >>");
    objects.add("<< /Type /Annot /Subtype /Widget /Parent 3 0 R /FT /Tx /T (c) /Rect [1 1 9 9] >>");
    let page = add_page(&mut objects, &PageShape::PLAIN, "cycle", "/Annots [5 0 R]");
    let session = open(&objects.finish(&[page]));
    assert_eq!(field(&session, "a.c").widgets.len(), 1);
}

#[test]
fn extreme_numbers_do_not_exhaust_time_or_memory() {
    let mut objects = Objects::starting_with_catalog(
        "/AcroForm << /Fields [3 0 R 4 0 R 5 0 R] /DA (/Helv 99999999 Tf) >>",
    );
    objects.add("<< /Type /Annot /Subtype /Widget /FT /Tx /Ff 16777216 /MaxLen 2147483647 /T (comb) /Rect [0 0 1000000000000000000000000000000 1000000000000000000000000000000] /MK << /BC [0] >> >>");
    objects.add("<< /Type /Annot /Subtype /Widget /FT /Tx /Ff 4096 /T (thin) /Rect [10 10 10 10] /DA (/Helv 0 Tf) >>");
    objects.add("<< /Type /Annot /Subtype /Widget /FT /Ch /T (list) /Opt [(a) (b)] /TI 2147483647 /Rect [0 0 50 1000000000] /BS << /W 100000000000000000000 >> >>");
    let mark = objects.add("<< /Type /Annot /Subtype /Squiggly /Rect [0 0 1000000 20] /QuadPoints [0 20 900000 20 0 0 900000 0] >>");
    let page = add_page(
        &mut objects,
        &PageShape::PLAIN,
        "extreme",
        &format!("/Annots [3 0 R 4 0 R 5 0 R {mark} 0 R]"),
    );
    let start = Instant::now();
    let mut session = open(&objects.finish(&[page]));
    let long = "many words ".repeat(20_000);
    for name in ["comb", "thin"] {
        let id = field_id(&session, name);
        session
            .set_field(id, FieldValue::Text(long.clone()))
            .unwrap();
    }
    let list = field_id(&session, "list");
    session
        .set_field(list, FieldValue::Choices(vec![1]))
        .unwrap();
    session.snapshot().document().unwrap();
    assert!(saved(&session).len() < 20_000_000);
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn an_annotation_shared_by_two_pages_is_not_editable() {
    let mut objects = Objects::starting_with_catalog("");
    objects.add("<< /Type /Annot /Subtype /Highlight /Rect [10 10 60 20] >>");
    let pages =
        [0, 1].map(|_| add_page(&mut objects, &PageShape::PLAIN, "shared", "/Annots [3 0 R]"));
    let mut session = open(&objects.finish(&pages));
    let shared = session.annotations(1).remove(0);
    assert!(session.remove_annotations(&[shared.id]).is_err());
}

#[test]
fn gives_up_on_files_with_exhausted_object_numbers() {
    let source = String::from_utf8_lossy(&form(&FormOptions::default())).into_owned();
    let position = source.rfind("trailer").unwrap();
    let start = source.rfind("startxref").unwrap();
    let previous = source[start..].lines().nth(1).unwrap().to_owned();
    let mut bytes = form(&FormOptions::default());
    let table = bytes.len();
    assert!(position < start);
    bytes.extend_from_slice(
        format!(
            "xref\n2147483000 1\n{:010} 00000 n \ntrailer\n<< /Size 2147483001 /Root 1 0 R /Prev {previous} >>\nstartxref\n{table}\n%%EOF\n",
            15
        )
        .as_bytes(),
    );
    let mut session = EditSession::new(document(&bytes));
    session
        .add_annotation(NewAnnotation::new(
            0,
            AnnotationContent::highlight([area(1.0, 1.0, 9.0, 9.0)]),
        ))
        .unwrap();
    assert!(matches!(
        session.snapshot().to_bytes(),
        Err(SaveError::Damaged)
    ));
}

#[test]
fn small_files_cannot_demand_huge_drawings() {
    let quad = "0 20 60000 20 0 0 60000 0 ";
    let mut objects = Objects::starting_with_catalog("");
    let quads = objects.add(format!("[{}]", quad.repeat(5000)));
    let marks: Vec<String> = (0..2000)
        .map(|_| {
            let mark = objects.add(format!(
                "<< /Type /Annot /Subtype /Squiggly /Rect [0 0 60000 20] /QuadPoints {quads} 0 R >>"
            ));
            format!("{mark} 0 R")
        })
        .collect();
    let page = add_page(
        &mut objects,
        &PageShape::PLAIN,
        "waves",
        &format!("/Annots [{}]", marks.join(" ")),
    );
    let source = objects.finish(&[page]);
    let start = Instant::now();
    let shown = open(&source).snapshot().document().unwrap();
    assert!(shown.pdf().data().as_ref().len() < 60_000_000);
    assert!(start.elapsed() < Duration::from_secs(30));
}

#[test]
fn removing_thousands_of_annotations_is_quick() {
    let mut objects = Objects::starting_with_catalog("");
    let marks: Vec<String> = (0..4000)
        .map(|_| {
            let mark = objects.add("<< /Type /Annot /Subtype /Highlight /Rect [10 10 60 20] >>");
            format!("{mark} 0 R")
        })
        .collect();
    let page = add_page(
        &mut objects,
        &PageShape::PLAIN,
        "many",
        &format!("/Annots [{}]", marks.join(" ")),
    );
    let mut session = open(&objects.finish(&[page]));
    let ids: Vec<_> = session
        .annotations(0)
        .iter()
        .map(|annotation| annotation.id)
        .collect();
    let start = Instant::now();
    session.remove_annotations(&ids).unwrap();
    assert!(session.annotations(0).is_empty());
    assert!(start.elapsed() < Duration::from_secs(2));
}
