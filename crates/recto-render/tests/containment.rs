#[path = "../src/sample.rs"]
#[allow(dead_code)]
mod sample;
#[path = "support/stage.rs"]
#[allow(dead_code)]
mod stage;

use recto_render::recto_document::Document;
use recto_render::{Failure, PageState, Settings, Update};
use sample::Sample;
use stage::{Stage, use_helper};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(30);

fn strict() -> Settings {
    Settings {
        drawing_time_limit: Duration::from_secs(2),
        drawing_memory_limit: 300 * 1024 * 1024,
        painters: 4,
        ..Settings::default()
    }
}

fn add_plain_page(sample: &mut Sample, number: usize) {
    sample.add_page(
        300,
        400,
        "",
        &format!("BT /F1 20 Tf 40 300 Td (Page {number} is fine) Tj ET"),
    );
}

fn add_endless_page(sample: &mut Sample) {
    let mut form = sample.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 300 400]",
        b"0 0 10 10 re f",
    );
    for _ in 0..40 {
        form = sample.add_stream(
            &format!(
                "/Type /XObject /Subtype /Form /BBox [0 0 300 400] \
                 /Resources << /XObject << /Next {form} 0 R >> >>"
            ),
            b"/Next Do /Next Do /Next Do",
        );
    }
    sample.add_page(
        300,
        400,
        &format!("/XObject << /Next {form} 0 R >>"),
        "/Next Do",
    );
}

fn add_exploding_page(sample: &mut Sample) {
    let image = sample.add_stream(
        "/Type /XObject /Subtype /Image /Width 60000 /Height 60000 /ColorSpace /DeviceGray \
         /BitsPerComponent 1 /Filter /CCITTFaxDecode \
         /DecodeParms << /K -1 /Columns 60000 /Rows 60000 >>",
        &[0xFF; 7600],
    );
    sample.add_page(
        300,
        400,
        &format!("/XObject << /Image {image} 0 R >>"),
        "300 0 0 400 0 0 cm /Image Do",
    );
}

fn add_panicking_page(sample: &mut Sample) {
    let image = sample.add_stream(
        "/Type /XObject /Subtype /Image /Width 70000 /Height 1 /ColorSpace /DeviceGray \
         /BitsPerComponent 8",
        &vec![0x55; 70_000],
    );
    sample.add_page(
        300,
        400,
        &format!("/XObject << /Image {image} 0 R >>"),
        "200000 0 0 400 0 0 cm /Image Do",
    );
}

fn add_page_with_endless_font(sample: &mut Sample) {
    let page = "/MediaBox [0 0 300 400] /Resources << /Font << /F1 << /Type /Font \
                /Subtype /TrueType /BaseFont /Arial /FirstChar 4000000000000 \
                /LastChar 4000000000001 /Widths [500 500] \
                /FontDescriptor << /Type /FontDescriptor /FontName /Arial /Flags 32 >> \
                >> >> >>";
    let content = sample.add_stream("", b"BT /F1 20 Tf 40 300 Td (A) Tj ET");
    sample.add_page_with(&format!("{page} /Contents {content} 0 R"));
}

fn add_page_with_compression_bomb(sample: &mut Sample) {
    let block = vec![b' '; 16 * 1024 * 1024];
    let mut data = b"0 0 100 100 re f ".to_vec();
    data.extend_from_slice(&block);
    let once = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
    let twice = miniz_oxide::deflate::compress_to_vec_zlib(&once, 6);
    let content = sample.add_stream("/Filter [/FlateDecode /FlateDecode]", &twice);
    let many = format!("{content} 0 R ").repeat(64);
    sample.add_page_with(&format!(
        "/MediaBox [0 0 300 400] /Resources << >> /Contents [{many}]"
    ));
}

fn surrounded(add_hostile_page: impl Fn(&mut Sample)) -> Document {
    let mut sample = Sample::new();
    add_plain_page(&mut sample, 1);
    add_hostile_page(&mut sample);
    add_plain_page(&mut sample, 3);
    add_plain_page(&mut sample, 4);
    sample.document()
}

fn check(document: Document, expected: Failure) {
    use_helper();
    let mut settings = strict();
    if expected != Failure::TookTooLong {
        settings.drawing_time_limit = Duration::from_secs(12);
    }
    let stage = Stage::open(document, settings);
    let areas = stage.show(&[0, 1, 2], 1.5);
    let start = Instant::now();
    let failed = stage.wait_for_page(areas[1], PATIENCE);
    let failed_after = start.elapsed();
    assert_eq!(failed.state, PageState::Failed(expected));
    println!("given up after {failed_after:.0?}: {expected}");
    assert!(failed_after < Duration::from_secs(25), "{failed_after:?}");
    for area in [areas[0], areas[2]] {
        assert_eq!(
            stage.wait_for_page(area, PATIENCE).state,
            PageState::Complete
        );
    }
    assert_eq!(stage.renderer.failure(1), Some(expected));
    assert!(
        stage
            .updates
            .try_iter()
            .any(|update| update == Update::Failed { page: 1 })
    );
    let later = stage.show(&[1, 3], 2.0);
    assert_eq!(
        stage.wait_for_page(later[1], PATIENCE).state,
        PageState::Complete
    );
    assert_eq!(
        stage.renderer.pictures(later[0]).state,
        PageState::Failed(expected)
    );
}

#[test]
fn an_endless_page_fails_and_the_rest_is_drawn() {
    check(surrounded(add_endless_page), Failure::TookTooLong);
}

#[test]
fn an_exploding_page_fails_and_the_rest_is_drawn() {
    check(surrounded(add_exploding_page), Failure::NeededTooMuchMemory);
}

#[test]
fn a_font_with_endless_widths_fails_and_the_rest_is_drawn() {
    check(
        surrounded(add_page_with_endless_font),
        Failure::NeededTooMuchMemory,
    );
}

#[test]
fn a_compression_bomb_fails_and_the_rest_is_drawn() {
    let document = surrounded(add_page_with_compression_bomb);
    assert!(document.pdf().data().as_ref().len() < 20_000);
    check(document, Failure::NeededTooMuchMemory);
}

#[test]
fn a_panicking_page_fails_and_the_rest_is_drawn() {
    check(surrounded(add_panicking_page), Failure::Damaged);
}

#[test]
fn other_pages_do_not_wait_for_an_endless_one() {
    use_helper();
    let stage = Stage::open(
        surrounded(add_endless_page),
        Settings {
            drawing_time_limit: Duration::from_secs(20),
            ..strict()
        },
    );
    let areas = stage.show(&[1, 0, 2, 3], 1.5);
    let start = Instant::now();
    for area in &areas[1..] {
        assert_eq!(
            stage.wait_for_page(*area, PATIENCE).state,
            PageState::Complete
        );
    }
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(stage.renderer.pictures(areas[0]).state, PageState::Drawing);
}

#[test]
fn a_document_full_of_hostile_pages_stays_usable() {
    use_helper();
    let mut sample = Sample::new();
    for number in 0..4 {
        add_plain_page(&mut sample, number);
        add_panicking_page(&mut sample);
        add_exploding_page(&mut sample);
    }
    let stage = Stage::open(sample.document(), strict());
    let pages: Vec<usize> = (0..12).collect();
    let areas = stage.show(&pages, 1.0);
    for area in areas {
        let expected = match area.page % 3 {
            0 => PageState::Complete,
            1 => PageState::Failed(Failure::Damaged),
            _ => PageState::Failed(Failure::NeededTooMuchMemory),
        };
        assert_eq!(
            stage.wait_for_page(area, Duration::from_secs(60)).state,
            expected,
            "page {}",
            area.page
        );
    }
}

#[test]
fn a_failed_page_can_be_tried_again() {
    use_helper();
    let stage = Stage::open(surrounded(add_panicking_page), strict());
    let areas = stage.show(&[1], 1.5);
    stage.wait_for_page(areas[0], PATIENCE);
    let failures = |stage: &Stage| {
        stage
            .updates
            .try_iter()
            .filter(|update| *update == Update::Failed { page: 1 })
            .count()
    };
    assert_eq!(failures(&stage), 1);
    stage.renderer.retry(1);
    let mut seen = 0;
    stage.wait_until(PATIENCE, "a second failure", |stage| {
        seen += failures(stage);
        seen == 1
    });
}

#[test]
fn printing_a_hostile_page_reports_the_failure() {
    use_helper();
    let stage = Stage::open(surrounded(add_endless_page), strict());
    let results: Vec<_> = stage.renderer.print(1, 150.0).unwrap().collect();
    assert_eq!(results.last(), Some(&Err(Failure::TookTooLong)));
    let bands: Vec<_> = stage.renderer.print(0, 150.0).unwrap().collect();
    assert!(!bands.is_empty() && bands.iter().all(Result::is_ok));
}
