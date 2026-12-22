mod support;

use recto_document::Document;
use recto_text::{
    LineBreaks, SearchOptions, SearchPattern, Selection, SelectionUnit, TextLayer, TextLayers,
};
use std::fmt::Write;
use std::time::{Duration, Instant};
use support::*;

fn exercise(layer: &TextLayer) {
    let everything = layer.text_in(0..usize::MAX, LineBreaks::KeepLines);
    assert!(everything.len() < 200_000_000);
    layer.areas(0..usize::MAX);
    let pattern = SearchPattern::new("a", SearchOptions::default());
    for range in layer.find(&pattern).into_iter().take(10) {
        layer.areas(range);
    }
    for (x, y) in [
        (0.0, 0.0),
        (300.0, 400.0),
        (-1.0e9, 1.0e9),
        (f32::NAN, 5.0),
        (f32::INFINITY, f32::NEG_INFINITY),
    ] {
        let point = at(x, y);
        layer.character_at(point);
        layer.word_at(point);
        for unit in [
            SelectionUnit::Character,
            SelectionUnit::Word,
            SelectionUnit::Line,
            SelectionUnit::Paragraph,
        ] {
            let mut selection = Selection::begin(layer, 0, point, unit);
            selection.extend_to(layer, 0, at(y, x));
            layer.areas(selection.range_on(0, layer));
        }
    }
}

struct Noise(u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }

    fn number(&mut self) -> f64 {
        match self.below(12) {
            0 => 0.0,
            1 => -1.0,
            2 => 1.0e18,
            3 => -0.000_000_1,
            4 => 32_767.0,
            _ => self.below(2_000) as f64 / 10.0 - 50.0,
        }
    }
}

fn random_content(noise: &mut Noise, operators: usize) -> String {
    let mut content = String::new();
    for _ in 0..operators {
        let _ = match noise.below(17) {
            0 => writeln!(content, "BT"),
            1 => writeln!(content, "ET"),
            2 => writeln!(content, "q"),
            3 => writeln!(content, "Q"),
            4 => writeln!(content, "/F{} {} Tf", noise.below(9), noise.number()),
            5 => writeln!(content, "{} {} Td", noise.number(), noise.number()),
            6 => {
                let numbers: Vec<String> = (0..6).map(|_| noise.number().to_string()).collect();
                let operator = if noise.below(2) == 0 { "Tm" } else { "cm" };
                writeln!(content, "{} {operator}", numbers.join(" "))
            }
            7 => writeln!(content, "{} Tc {} Tw", noise.number(), noise.number()),
            8 => writeln!(content, "{} Tz {} Ts", noise.number(), noise.number()),
            9 => writeln!(content, "{} Tr", noise.below(9)),
            10 => writeln!(content, "/Span << /ActualText (x\\003y z) >> BDC"),
            11 => writeln!(content, "EMC"),
            12 => writeln!(
                content,
                "{} {} 80 90 re W n",
                noise.number(),
                noise.number()
            ),
            _ => {
                let text: String = (0..noise.below(30))
                    .map(|_| format!("\\{:03o}", noise.below(256)))
                    .collect();
                writeln!(content, "[({text}) {} (a b-)] TJ", noise.number())
            }
        };
    }
    content
}

#[test]
fn random_content_never_panics() {
    let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
    let mut letters = 0;
    for _ in 0..400 {
        let content: Vec<String> = (0..10).map(|_| random_content(&mut noise, 20)).collect();
        let restart = "Q Q Q Q q BT /F1 10 Tf 1 0 0 1 100 500 Tm ";
        let layer = layer(restart.to_owned() + &content.join(restart));
        letters += layer.len();
        assert!(layer.is_complete(), "the interpreter failed");
        exercise(&layer);
    }
    assert!(letters > 10_000, "{letters}");
}

#[test]
fn damaged_files_never_panic() {
    let intact = pdf(vec![
        put(
            SERIF,
            10.0,
            50.0,
            100.0,
            "A page that is about to be damaged",
        )
        .into(),
        raw(EMBEDDED, 12.0, 50.0, 100.0, "<00010002000300040005> Tj").into(),
    ]);
    let mut noise = Noise(0x2545_F491_4F6C_DD1D);
    for _ in 0..300 {
        let mut damaged = intact.clone();
        for _ in 0..=noise.below(12) {
            let position = noise.below(damaged.len() as u64) as usize;
            damaged[position] = noise.below(256) as u8;
        }
        if noise.below(4) == 0 {
            damaged.truncate(noise.below(damaged.len() as u64) as usize);
        }
        let Ok(document) = Document::from_bytes(damaged, None) else {
            continue;
        };
        let layers = TextLayers::new(document);
        for page in 0..layers.page_count().min(4) {
            if let Some(layer) = layers.get(page) {
                exercise(&layer);
            }
        }
    }
}

#[test]
fn degenerate_shapes_are_skipped() {
    let enormous = format!("1{}", "0".repeat(30));
    let content = format!(
        "BT /F1 0 Tf 50 700 Td (no size) Tj ET\n\
         BT /F1 12 Tf 0 0 0 0 50 700 Tm (no shape) Tj ET\n\
         BT /F1 12 Tf 1 0 1 0 50 700 Tm (flat) Tj ET\n\
         BT /F1 12 Tf {enormous} 0 0 {enormous} 0 0 Tm (huge) Tj ET\n\
         BT /F1 12 Tf 1 0 0 1 {enormous} 700 Tm (far away) Tj ET\n\
         BT /F1 12 Tf 0 Tz 50 650 Td (no width) Tj 100 Tz ET\n"
    );
    let layer = layer(content + &put(SANS, 12.0, 50.0, 300.0, "normal"));
    assert_eq!(layer.text(), "normal");
    exercise(&layer);
}

#[test]
fn negative_sizes_and_mirrored_text_are_readable() {
    let flipped = "BT /F1 -12 Tf -1 0 0 -1 50 700 Tm (turned twice) Tj ET\n";
    assert_eq!(layer(flipped).text(), "turned twice");
    let mirrored = "BT /F1 12 Tf -1 0 0 1 400 700 Tm (seen from behind) Tj ET\n";
    let layer = layer(mirrored);
    assert_eq!(layer.text(), "seen from behind");
    let area = layer.areas(0..4)[0];
    assert!(area.top_start.x > area.top_end.x && area.top_start.y < area.bottom_start.y);
}

#[test]
fn unbalanced_marks_and_states_are_harmless() {
    let mut content = "EMC Q EMC Q ".repeat(50);
    content += &"/Span << /ActualText (never closed) >> BDC ".repeat(20_000);
    content += &put(SANS, 12.0, 50.0, 100.0, "still here");
    content += &"EMC ".repeat(30_000);
    let layer = layer(content);
    exercise(&layer);
    assert!(!layer.is_empty());
}

#[test]
fn a_million_letters_on_one_page_still_work() {
    let mut content = String::from("BT /F1 1 Tf\n");
    let row = "lorem ipsum dolor sit amet ".repeat(40);
    for index in 0..1_000 {
        let _ = writeln!(
            content,
            "1 0 0 1 5 {} Tm ({row}) Tj",
            795.0 - index as f32 * 0.78
        );
    }
    content += "ET";
    let started = Instant::now();
    let layer = layer(content);
    assert!(layer.len() > 1_000_000, "{}", layer.len());
    assert!(layer.is_complete());
    let pattern = SearchPattern::new("dolor sit", SearchOptions::default());
    assert_eq!(layer.find(&pattern).len(), 40_000);
    exercise(&layer);
    assert!(started.elapsed() < Duration::from_secs(60));
}

#[test]
fn scattered_letters_do_not_explode() {
    let mut noise = Noise(0xD1B5_4A32_D192_ED03);
    let mut content = String::from("BT\n");
    for _ in 0..150_000 {
        let _ = writeln!(
            content,
            "/F1 {} Tf 1 0 0 1 {} {} Tm (a) Tj",
            noise.below(12) + 1,
            noise.below(6_000) as f32 / 10.0,
            noise.below(8_000) as f32 / 10.0
        );
    }
    content += "ET";
    let started = Instant::now();
    let layer = layer(content);
    assert!(layer.len() > 100_000);
    exercise(&layer);
    assert!(started.elapsed() < Duration::from_secs(60));
}

#[test]
fn letters_in_every_direction_do_not_explode() {
    let mut content = String::from("BT /F1 8 Tf\n");
    for index in 0..40_000 {
        let angle = index as f32 * 0.37;
        let (sine, cosine) = angle.sin_cos();
        let _ = writeln!(
            content,
            "{cosine} {sine} {} {cosine} {} {} Tm (round) Tj",
            -sine,
            300.0 + cosine * 200.0,
            400.0 + sine * 200.0
        );
    }
    content += "ET";
    let layer = layer(content);
    assert!(!layer.is_empty());
    exercise(&layer);
}

#[test]
fn a_form_that_contains_itself_ends() {
    let file = pdf_with_resources(
        vec!["/X0 Do".into()],
        "/XObject << /X0 3 0 R >>",
        &[(
            "/Type /XObject /Subtype /Form /BBox [0 0 600 800]",
            "/X0 Do BT /F1 10 Tf 50 700 Td (loop) Tj ET",
        )],
    );
    let document = Document::from_bytes(file, None).expect("a valid file");
    let layer = TextLayers::new(document).get(0).unwrap();
    assert!(layer.text().contains("loop"));
}

#[test]
fn fonts_that_demand_endless_memory_are_refused() {
    let greedy = "<< /Type /Font /Subtype /TrueType /BaseFont /Greedy /FirstChar 2000000000 \
                  /LastChar 2000000001 /Widths [500 500] >>";
    let inside_a_form = format!(
        "/Type /XObject /Subtype /Form /BBox [0 0 600 800] /Resources << /Font << /G {greedy} >> >>"
    );
    let cases = [
        (
            "/G 12 Tf",
            format!("/ExtGState << /S << /Font [{greedy} 12] >> >>"),
            "/Type /Unused",
        ),
        (
            "/X0 Do",
            "/XObject << /X0 3 0 R >>".to_owned(),
            inside_a_form.as_str(),
        ),
    ];
    for (content, resources, form) in &cases {
        let file = pdf_with_resources(
            vec![(*content).into()],
            resources,
            &[(form, "BT /G 12 Tf (greedy) Tj ET")],
        );
        let document = Document::from_bytes(file, None).expect("a valid file");
        let layer = TextLayers::new(document).get(0).unwrap();
        assert!(layer.is_empty());
        assert!(!layer.is_complete());
    }
}
