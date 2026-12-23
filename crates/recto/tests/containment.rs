#[path = "support/office.rs"]
#[expect(dead_code, reason = "most of it is for the tests of printing")]
mod office;
#[path = "../../recto-render/tests/support/packed.rs"]
mod packed;
mod support;

use gpui::{TestAppContext, point, px};
use office::{Answer, PretendedOffice};
use packed::Packed;
use recto::DUTIES;
use recto_i18n::{Language, Texts};
use recto_render::{Letters, Renderer, Settings, Verdict, assign_duties, initialize_with};
use recto_text::{SearchOptions, SearchPattern, TextLayers};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use support::{Sample, Stage, file_with};

const PATIENCE: Duration = Duration::from_secs(60);
const BOMB_MEGABYTES: usize = 1200;
const MOST_GROWTH: usize = 80 * 1024 * 1024;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn use_real_program() -> MutexGuard<'static, ()> {
    let alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    initialize_with(Path::new(env!("CARGO_BIN_EXE_recto")));
    assign_duties(DUTIES);
    alone
}

fn memory() -> usize {
    memory_stats::memory_stats().map_or(0, |stats| stats.physical_mem)
}

fn strict() -> Settings {
    Settings {
        drawing_memory_limit: 300 * 1024 * 1024,
        ..Settings::default()
    }
}

fn open(bytes: Vec<u8>) -> (Renderer<()>, TextLayers) {
    let renderer = Renderer::open(bytes, None, strict(), |_| (), |_| ()).expect("it opens");
    let letters: Letters = renderer.letters().expect("the program does its duties");
    let layers =
        TextLayers::reading_letters_from(renderer.document(), move |page| letters.on(page));
    (renderer, layers)
}

fn verdict_on(renderer: &Renderer<()>) -> Verdict {
    let started = Instant::now();
    while renderer.verdict() == Verdict::Pending {
        assert!(started.elapsed() < PATIENCE, "no verdict");
        std::thread::sleep(Duration::from_millis(1));
    }
    renderer.verdict()
}

fn with_hidden_form(padding_megabytes: usize) -> Vec<u8> {
    let mut plain = Packed::around(Packed::page_with(""));
    plain[0].1 = "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".to_owned();
    Packed {
        plain,
        packed: vec![(5, "<< /Fields [] >>".to_owned())],
        padding_megabytes,
        ..Packed::default()
    }
    .bytes()
}

fn with_endless_text(content_megabytes: usize) -> Vec<u8> {
    Packed {
        plain: Packed::around(Packed::page_with("")),
        content_megabytes,
        ..Packed::default()
    }
    .bytes()
}

#[test]
fn text_is_read_in_the_helper_and_arrives_unchanged() {
    let _alone = use_real_program();
    let bytes = Sample::of_pages(9).bytes();
    let (renderer, layers) = open(bytes.clone());
    assert_eq!(verdict_on(&renderer), Verdict::Harmless);
    let document = recto_document::Document::from_bytes(bytes, None).expect("it opens");
    let direct = TextLayers::new(document);
    for page in 0..9 {
        let (contained, direct) = (layers.get(page), direct.get(page));
        let (contained, direct) = contained.zip(direct).expect("both read the page");
        assert!(contained.is_complete() && !contained.is_empty());
        assert_eq!(contained.text(), direct.text());
        assert_eq!(contained.areas(0..90), direct.areas(0..90));
    }
    let pattern = SearchPattern::new("lazy", SearchOptions::default());
    let found: usize = (0..9)
        .filter_map(|page| layers.get(page))
        .map(|layer| layer.find(&pattern).len())
        .sum();
    assert_eq!(found, 9);
}

#[test]
fn a_page_with_endless_text_costs_the_application_nothing() {
    let _alone = use_real_program();
    let (_renderer, layers) = open(with_endless_text(1));
    assert_eq!(
        layers.get(0).map(|layer| layer.text()),
        Some("Hello".into())
    );

    let before = memory();
    let (_renderer, layers) = open(with_endless_text(BOMB_MEGABYTES));
    let layer = layers.get(0).expect("a page without text");
    assert!(layer.is_empty() && !layer.is_complete());
    let growth = memory().saturating_sub(before);
    assert!(growth < MOST_GROWTH, "{growth}");
}

#[test]
fn a_form_that_unpacks_without_end_is_found_in_the_helper() {
    let _alone = use_real_program();
    let (renderer, _) = open(with_hidden_form(1));
    assert_eq!(verdict_on(&renderer), Verdict::Harmless);
    let before = memory();
    let (renderer, _) = open(with_hidden_form(BOMB_MEGABYTES));
    assert_eq!(verdict_on(&renderer), Verdict::Hostile);
    let growth = memory().saturating_sub(before);
    assert!(growth < MOST_GROWTH, "{growth}");
}

#[gpui::test]
fn the_window_survives_hostile_documents(cx: &mut TestAppContext) {
    let _alone = use_real_program();
    let before = memory();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    let hidden_pages = Packed {
        packed: Packed::around(Packed::page_with("")),
        padding_megabytes: BOMB_MEGABYTES,
        ..Packed::default()
    };
    stage.show(&[file_with("Hidden.pdf", &hidden_pages.bytes())]);
    stage.wait_for("the refusal", |recto| recto.shows_failure());
    stage.show(&[file_with("Form.pdf", &with_hidden_form(BOMB_MEGABYTES))]);
    stage.wait_for("the verdict", |recto| recto.refuses_to_edit());
    assert_eq!(stage.read(|recto| recto.page_position()), Some((0, 1)));
    assert!(!stage.read(|recto| recto.is_ready_to_edit()));

    let good = Sample::of_pages(3).with_sections(&[("One", 0), ("Two", 2)]);
    stage.show(&[good.file("Good.pdf")]);
    stage.wait_for("the edit session", |recto| recto.is_ready_to_edit());
    stage.wait_for("the contents", |recto| recto.section_count() == 2);
    let growth = memory().saturating_sub(before);
    assert!(growth < MOST_GROWTH * 4, "{growth}");
}

#[gpui::test]
fn printing_waits_for_the_examination_and_refuses_hostile_documents(cx: &mut TestAppContext) {
    let _alone = use_real_program();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    let office = PretendedOffice::with_desktop_dialog();
    let hired = office.clone();
    stage.change(|recto, _, _| recto.print_with(hired));
    stage.show(&[Sample::of_pages(2500).file("Large.pdf")]);
    stage.wait_for("the page", |recto| recto.page_position().is_some());
    stage.keys("secondary-p");
    let asked = office.clone();
    stage.wait_for("the dialog", move |_| asked.times_asked() == 1);
    office.desktop_answers(Answer::Cancelled);
    stage.wait_for("the end of printing", |recto| !recto.is_printing());

    stage.show(&[file_with("Form.pdf", &with_hidden_form(BOMB_MEGABYTES))]);
    stage.wait_for("the verdict", |recto| recto.refuses_to_edit());
    stage.click_at(point(px(640.0), px(400.0)));
    stage.keys("secondary-p");
    let texts = Texts::new(Language::En);
    let refusal = texts.print_failed(texts.open_failed_damaged());
    stage.wait_for("the refusal", move |recto| {
        recto.message().is_some_and(|text| *text == *refusal)
    });
    assert_eq!(office.times_asked(), 1);
}
