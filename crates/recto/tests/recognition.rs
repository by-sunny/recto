#[path = "../../recto-ocr/tests/support/mod.rs"]
mod scans;
mod support;

use gpui::{
    Modifiers, ScrollDelta, ScrollEvent, TestAppContext, TouchPhase, VisualTestContext, point, px,
};
use recto::arrangement::PageLayout;
use recto::chrome::{Mode, TabId};
use recto::preferences::Preferences;
use recto::recto_edit::AnnotationContent;
use recto::recto_ocr::{ModelSource, ReadingState, Setup, initialize_with};
use recto::{Control, Page, Recto, recognize_with};
use recto_document::{Document, PageRect};
use scans::pictures::Raster;
use scans::{A4, BLACK, Book, Font, Hand, Sheet, render};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use support::{FRAME, Sample, Stage, encrypted, file_with};

const SIZE: (f32, f32) = (1280.0, 900.0);
const PATIENCE: Duration = Duration::from_secs(240);

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("recto-recognition-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Self(folder)
    }

    fn file_count(&self) -> usize {
        std::fs::read_dir(&self.0).map_or(0, Iterator::count)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wait_for_turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn setup(store: Option<&Folder>) -> Setup {
    initialize_with(Path::new(env!("CARGO_BIN_EXE_recto")));
    Setup {
        store: store.map(|folder| folder.0.clone()),
        threads: 3,
        ..Setup::default()
    }
}

fn reading_stage<'a>(cx: &'a mut TestAppContext, setup: Setup) -> Stage<'a> {
    Stage::open_after(cx, SIZE.0, SIZE.1, |cx| recognize_with(setup, cx))
}

fn black(font: &str, size: f32) -> Hand<'_> {
    Hand {
        font,
        size,
        color: BLACK,
        degrees: 0.0,
    }
}

fn fonts() -> Book {
    let drawn = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../recto-ocr/tests/fonts/ArchitectsDaughter-Regular.ttf");
    Book::default()
        .with_font("Sans", Font::bundled("LiberationSans-Regular"))
        .with_font("Drawn", Font::open(&drawn))
}

fn photographed(font: &str, pages: &[&[&str]]) -> Vec<Raster> {
    let mut book = fonts();
    for lines in pages {
        let mut sheet = Sheet::new(A4);
        for (index, line) in lines.iter().enumerate() {
            let y = 120.0 + 40.0 * index as f32;
            sheet.write(&mut book, &black(font, 18.0), 72.0, y, line);
        }
        book.add(sheet);
    }
    let document = Document::from_bytes(book.into_pdf(), None).expect("the pages are valid");
    (0..pages.len())
        .map(|page| render(&document, page, 120.0))
        .collect()
}

fn bound(rasters: Vec<Raster>) -> Vec<u8> {
    let mut book = fonts();
    for raster in rasters {
        let mut sheet = Sheet::new(A4);
        let size = (raster.width as u32, raster.height as u32);
        sheet.place_picture(size, raster.rgb, [0.0, 0.0, A4.0, A4.1]);
        book.add(sheet);
    }
    book.into_pdf()
}

fn scan(pages: &[&[&str]]) -> Vec<u8> {
    bound(photographed("Sans", pages))
}

fn picture_below_text() -> Vec<u8> {
    let raster = photographed("Sans", &[&["Der Leuchtturm steht"]]).remove(0);
    let mut book = fonts();
    let mut sheet = Sheet::new(A4);
    let size = (raster.width as u32, raster.height as u32);
    sheet.place_picture(size, raster.rgb, [60.0, 40.0, 298.0, 421.0]);
    let text = "Die Anleitung beginnt hier und nennt alle wichtigen Teile der Maschine im Keller";
    let hand = black("Sans", 12.0);
    sheet.write_paragraph(&mut book, &hand, (72.0, 600.0), 450.0, text);
    book.add(sheet);
    book.into_pdf()
}

fn is_done(recto: &Recto) -> bool {
    recto
        .recognition_progress()
        .is_some_and(|progress| progress.state == ReadingState::Finished)
}

fn read_everything(stage: &mut Stage) {
    stage.wait_long_for("reading all pages", is_done);
    stage.settle();
}

fn search_for(stage: &mut Stage, word: &str) {
    stage.keys("secondary-f");
    stage.cx.simulate_input(word);
}

fn on(stage: &mut Stage, page: usize, x: f32, y: f32) -> (f32, f32) {
    let spot = PageRect {
        left: x,
        right: x,
        top: y,
        bottom: y,
    };
    let rect = stage
        .read(|recto| recto.window_rect(page, spot))
        .expect("the page is there");
    (rect.x, rect.y)
}

fn select_line(stage: &mut Stage, page: usize, y: f32) {
    let (from, to) = (on(stage, page, 66.0, y), on(stage, page, 420.0, y));
    stage.drag(from, to);
    stage.settle();
}

fn copied(cx: &mut VisualTestContext) -> String {
    cx.read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default()
}

fn copy(stage: &mut Stage) -> String {
    stage.keys("secondary-c");
    stage.settle();
    copied(stage.cx)
}

fn roll(stage: &mut Stage, distance: f32) {
    stage.cx.simulate_event(ScrollEvent {
        position: point(px(640.0), px(500.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-distance))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    });
}

#[gpui::test]
fn a_scan_is_searched_while_it_is_read(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    let file = scan(&[
        &["Der erste Abend"],
        &["Ein Garten am Fluss"],
        &["Die Maschine im Keller"],
        &["Vier Vögel im Garten"],
        &["Nichts von alledem"],
    ]);
    stage.show(&[file_with("Scan.pdf", &file)]);
    search_for(&mut stage, "Garten");
    let mut states = Vec::new();
    stage.wait_long_for("reading all pages", |recto| {
        let status = recto.search_status();
        let is_over = is_done(recto);
        assert!(is_over || status != "No results", "{states:?}");
        if states.last() != Some(&status) {
            states.push(status);
        }
        is_over
    });
    stage.settle();
    assert_eq!(stage.read(|recto| recto.hit_position()), Some((0, 2)));
    assert_eq!(stage.read(|recto| recto.search_status()), "1 of 2");
    assert_eq!(stage.read(|recto| recto.page_position()), Some((1, 5)));
    assert!(
        states
            .iter()
            .any(|state| state.ends_with("of 5 pages read")),
        "{states:?}"
    );
    assert_eq!(stage.read(|recto| recto.message()), None);
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((3, 5)));
    stage.cx.simulate_input("xyz");
    stage.wait_long_for("the end of the search", |recto| {
        recto.search_status() == "No results"
    });
    assert_eq!(stage.read(|recto| recto.message()), None);
}

#[gpui::test]
fn the_current_hit_stays_while_others_arrive(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    let line: &[&str] = &["Der Garten am Fluss", "und noch ein Garten"];
    stage.show(&[file_with("Scan.pdf", &scan(&[line; 5]))]);
    stage.keys("end");
    stage.settle();
    search_for(&mut stage, "Garten");
    stage.wait_long_for("the first hit", |recto| recto.hit_position().is_some());
    stage.settle();
    let depth = stage.read(|recto| recto.depth());
    let mut counts = Vec::new();
    stage.wait_long_for("reading all pages", |recto| {
        assert_eq!(recto.depth(), depth);
        counts.push(recto.hit_position().expect("a hit").1);
        is_done(recto)
    });
    stage.settle();
    assert!(counts.is_sorted() && counts[0] < 10, "{counts:?}");
    assert_eq!(counts.last(), Some(&10));
    assert_eq!(stage.read(|recto| recto.depth()), depth);
}

#[gpui::test]
fn a_late_hit_does_not_pull_the_view_away_from_the_reader(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    let file = scan(&[
        &["Der erste Abend"],
        &["Ein Stein am Fluss"],
        &["Die Maschine im Keller"],
        &["Vier Vögel im Garten"],
    ]);
    stage.show(&[file_with("Scan.pdf", &file)]);
    search_for(&mut stage, "Garten");
    roll(&mut stage, 120.0);
    stage.settle();
    let depth = stage.read(|recto| recto.depth());
    read_everything(&mut stage);
    assert_eq!(stage.read(|recto| recto.depth()), depth);
    assert_eq!(stage.read(|recto| recto.hit_position()), None);
    assert_eq!(stage.read(|recto| recto.search_status()), "1 result");
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.hit_position()), Some((0, 1)));
    assert_eq!(stage.read(|recto| recto.page_position()), Some((3, 4)));
}

#[gpui::test]
fn recognized_text_is_selected_copied_and_marked(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut wanted = None;
    for (key, layout, turns) in [
        ("secondary-4", PageLayout::Continuous, [0, 1]),
        ("secondary-6", PageLayout::Pairs, [0, 2]),
    ] {
        for quarters in turns {
            let mut app = cx.new_app();
            let mut stage = reading_stage(&mut app, setup(None));
            let file = scan(&[&["Ein Stein"], &["Die Maschine im Keller", "Zwei Boote"]]);
            stage.show(&[file_with("Scan.pdf", &file)]);
            stage.ready_to_edit();
            stage.keys(key);
            stage.settle();
            for _ in 0..quarters {
                stage.keys("secondary-r");
                stage.settle();
            }
            stage.keys("secondary-3");
            stage.change(|recto, _, cx| recto.go_to_page(1, cx));
            read_everything(&mut stage);
            select_line(&mut stage, 1, 114.0);
            let place = format!("{layout:?} {quarters}");
            assert_eq!(copy(&mut stage), "Die Maschine im Keller", "{place}");

            let (x, y) = on(&mut stage, 1, 90.0, 154.0);
            let word = point(px(x), px(y));
            let modifiers = Modifiers::default();
            stage.cx.simulate_mouse_move(word, None, modifiers);
            stage.cx.simulate_event(gpui::MouseDownEvent {
                position: word,
                button: gpui::MouseButton::Left,
                modifiers,
                click_count: 2,
                first_mouse: false,
            });
            stage.release((x, y));
            stage.settle();
            assert_eq!(copy(&mut stage), "Zwei", "{place}");

            stage.keys("h");
            stage.settle();
            let marks = stage.read(Recto::annotations);
            assert_eq!(marks.len(), 1, "{place}");
            let AnnotationContent::Markup { quads, .. } = &marks[0].content else {
                panic!("{:?}", marks[0].content);
            };
            let area = quads[0].bounds().expect("an area");
            assert!(
                (area.left - 72.0).abs() < 4.0 && (area.bottom - 164.0).abs() < 8.0,
                "{place} {area:?}"
            );
            let known = wanted.get_or_insert(area);
            assert!((known.right - area.right).abs() < 0.01, "{place}");
        }
    }
}

#[gpui::test]
fn a_selection_stays_on_its_words_when_the_page_is_read(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    let file = file_with("Both.pdf", &picture_below_text());
    stage.show(&[file]);
    read_everything(&mut stage);
    select_line(&mut stage, 0, 596.0);
    let before = copy(&mut stage);
    assert!(before.starts_with("Die Anleitung beginnt"), "{before}");
    search_for(&mut stage, "Leuchtturm");
    stage.wait_long_for("the word in the picture", |recto| {
        recto.hit_position() == Some((0, 1))
    });
    stage.cx.simulate_input("xyz");
    stage.settle();
    stage.keys("escape");
    stage.settle();
    stage
        .cx
        .write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
    assert_eq!(copy(&mut stage), before);
}

#[gpui::test]
fn words_that_were_misread_are_found_as_similar(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    let lines: &[&str] = &["Der Sinussatz gilt immer", "Die Hypotenuse ist lang"];
    let notes = photographed("Drawn", &[lines]).remove(0);
    let notes = notes.shrunk(2).noisy(50.0, 7).blurred();
    stage.show(&[file_with("Notes.pdf", &bound(vec![notes]))]);
    read_everything(&mut stage);
    search_for(&mut stage, "Hypotenuse");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.hit_position()), Some((0, 1)));
    assert!(stage.read(Recto::hit_is_similar));
    assert_eq!(
        stage.read(|recto| recto.search_status()),
        "1 of 1, Similar spelling"
    );
    stage.keys("secondary-a");
    stage.cx.simulate_input("lang");
    stage.settle();
    assert!(!stage.read(Recto::hit_is_similar));
    assert_eq!(stage.read(|recto| recto.search_status()), "1 of 1");
}

#[gpui::test]
fn the_hint_about_missing_text_needs_a_program_that_cannot_read(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let file = file_with("Scan.pdf", &scan(&[&["Ein Stein"]]));
    let explains = |recto: &Recto| {
        recto
            .message()
            .is_some_and(|message| message.contains("no searchable text"))
    };
    let mut app = cx.new_app();
    let without_models = Setup {
        models: ModelSource::Folder("/nowhere/at/all".into()),
        ..setup(None)
    };
    let mut stage = reading_stage(&mut app, without_models);
    stage.show(std::slice::from_ref(&file));
    search_for(&mut stage, "Garten");
    stage.wait_long_for("the explanation", explains);
    assert_eq!(stage.read(|recto| recto.search_status()), "No results");

    let mut app = cx.new_app();
    let mut stage = reading_stage(&mut app, setup(None));
    stage.show(&[file, Sample::without_text().file("Blank.pdf")]);
    search_for(&mut stage, "Garten");
    stage.wait_long_for("the end of the search", |recto| {
        recto.search_status() == "No results"
    });
    stage.settle();
    assert!(!stage.read(explains));
    stage.click(Control::CloseSearch);
    stage.settle();
    turn_recognition(&mut stage);
    search_for(&mut stage, "Garten");
    stage.wait_for("the explanation", explains);
}

fn switch_position(stage: &mut Stage) -> usize {
    (0..40)
        .find(|index| {
            stage.bounds(Control::Entry(*index)).is_some()
                && stage.read(|recto| recto.entry_name(*index)).as_deref()
                    == Some("Recognize text in pictures")
        })
        .expect("the settings have the switch")
}

fn turn_recognition(stage: &mut Stage) {
    stage.keys("secondary-,");
    stage.settle();
    assert_eq!(stage.read(Recto::panel_page), Some(Page::Settings));
    let index = switch_position(stage);
    stage.click(Control::Entry(index));
    stage.settle();
    stage.keys("escape");
    stage.settle();
}

#[gpui::test]
fn the_switch_in_the_settings_stops_and_starts_the_reading(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    assert!(stage.read(|recto| recto.preferences().recognizes));
    turn_recognition(&mut stage);
    assert!(!stage.read(|recto| recto.preferences().recognizes));
    let file = file_with("Scan.pdf", &scan(&[&["Der Garten am Fluss"]]));
    stage.show(&[file]);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.recognition_progress()), None);
    turn_recognition(&mut stage);
    read_everything(&mut stage);
    search_for(&mut stage, "Garten");
    stage.wait_for("the hit", |recto| recto.hit_position() == Some((0, 1)));
}

#[gpui::test]
fn stored_text_is_deleted_and_stays_deleted(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let folder = Folder::new("deleted");
    let mut stage = reading_stage(cx, setup(Some(&folder)));
    let first = file_with("First.pdf", &scan(&[&["Der Garten"], &["Ein Stein"]]));
    stage.show(&[first]);
    read_everything(&mut stage);
    assert_eq!(folder.file_count(), 2);
    let pages: &[&[&str]] = &[&["Ein"], &["Zwei"], &["Drei"], &["Vier"], &["Acht"]];
    stage.show(&[file_with("Second.pdf", &scan(pages))]);
    stage.keys("secondary-,");
    stage.settle();
    let index = switch_position(&mut stage);
    let button = (index + 1..40)
        .find(|index| {
            stage.read(|recto| recto.entry_name(*index)).as_deref()
                == Some("Delete recognized text")
        })
        .expect("the settings have the button");
    stage.click(Control::Entry(button));
    stage.wait_for("the confirmation", |recto| {
        recto
            .message()
            .is_some_and(|message| message.contains("was deleted"))
    });
    assert_eq!(folder.file_count(), 0);
    read_everything(&mut stage);
    assert_eq!(folder.file_count(), 0);
    stage.keys("escape");
    stage.show(&[file_with("Third.pdf", &scan(&[&["Sieben"]]))]);
    read_everything(&mut stage);
    assert_eq!(folder.file_count(), 1);
}

#[gpui::test]
fn nothing_is_stored_for_a_document_with_a_password(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let folder = Folder::new("password");
    let mut stage = reading_stage(cx, setup(Some(&folder)));
    stage.show(&[encrypted()]);
    stage.cx.simulate_input("secret");
    stage.keys("enter");
    stage.settle();
    read_everything(&mut stage);
    assert_eq!(folder.file_count(), 0);
}

#[gpui::test]
fn a_document_that_changed_on_disk_is_read_and_searched_again(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    let path = file_with("Scan.pdf", &scan(&[&["Der Garten"], &["Ein Stein"]]));
    stage.show(std::slice::from_ref(&path));
    search_for(&mut stage, "Laterne");
    read_everything(&mut stage);
    assert_eq!(stage.read(|recto| recto.search_status()), "No results");
    let changed = scan(&[&["Ein Stein"], &["Die Laterne brennt"], &["Ende"]]);
    std::fs::write(&path, changed).expect("the file is written");
    stage.wait_long_for("the word in the new file", |recto| {
        recto.search_status() == "1 result"
    });
    assert_eq!(stage.read(|recto| recto.page_position()), Some((0, 3)));
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.hit_position()), Some((0, 1)));
    assert_eq!(stage.read(|recto| recto.page_position()), Some((1, 3)));
}

#[gpui::test]
fn tabs_close_and_presentations_run_while_pages_are_read(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    let line: &[&str] = &["Der Garten am Fluss"];
    let first = file_with("First.pdf", &scan(&[line; 4]));
    let second = file_with("Second.pdf", &scan(&[&["Ein Stein"], &["Zwei Boote"]]));
    stage.show(&[first, second]);
    stage.keys("f5");
    stage.settle();
    stage.keys("pagedown");
    stage.settle();
    assert!(stage.read(Recto::is_presenting));
    stage.keys("escape");
    stage.settle();
    let started = Instant::now();
    stage.click(Control::CloseTab(TabId(2)));
    assert!(started.elapsed() < Duration::from_secs(1));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["First"]);
    search_for(&mut stage, "Garten");
    stage.wait_long_for("all hits", |recto| recto.hit_position() == Some((0, 4)));
    stage.keys("escape");
    stage.keys("secondary-w");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Read);
}

#[gpui::test]
fn pages_out_of_sight_are_read_without_drawing_a_frame(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    let line: &[&str] = &["Der Garten am Fluss"];
    stage.show(&[file_with("Scan.pdf", &scan(&[line; 6]))]);
    stage.wait_long_for("the first pages", |recto| {
        recto
            .recognition_progress()
            .is_some_and(|progress| progress.read >= 2)
    });
    stage.play(Duration::from_secs(4));
    let mut asked = 0;
    let started = Instant::now();
    while !stage.read(is_done) {
        assert!(started.elapsed() < PATIENCE, "the pages were not read");
        asked += stage.frame();
        std::thread::sleep(FRAME);
    }
    assert_eq!(asked, 0);
}

fn recognize(stage: &mut Stage, recognizes: bool) {
    stage.change(|recto, _, cx| {
        let changed = Preferences {
            recognizes,
            ..recto.preferences().clone()
        };
        recto.set_preferences(changed, cx);
    });
}

fn release_and_copy(stage: &mut Stage, at: (f32, f32)) -> String {
    stage.release(at);
    stage.settle();
    copy(stage)
}

#[gpui::test]
fn a_drag_over_a_page_goes_on_when_the_page_is_read(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    recognize(&mut stage, false);
    let lines: &[&str] = &["Die Maschine im Keller", "Zwei Boote"];
    stage.show(&[file_with("Scan.pdf", &scan(&[lines]))]);
    let from = on(&mut stage, 0, 66.0, 114.0);
    let to = on(&mut stage, 0, 420.0, 114.0);
    stage.hold(from, to);
    recognize(&mut stage, true);
    read_everything(&mut stage);
    assert_eq!(release_and_copy(&mut stage, to), "Die Maschine im Keller");
}

#[gpui::test]
fn a_drag_keeps_its_beginning_when_another_page_is_read(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    recognize(&mut stage, false);
    let mut book = fonts();
    let mut first = Sheet::new(A4);
    let text = "Anfang und Ende stehen auf verschiedenen Seiten und bleiben dort";
    first.write(&mut book, &black("Sans", 12.0), 72.0, 120.0, text);
    book.add(first);
    let raster = photographed("Sans", &[&["Die Maschine im Keller"]]).remove(0);
    let mut second = Sheet::new(A4);
    let size = (raster.width as u32, raster.height as u32);
    second.place_picture(size, raster.rgb, [0.0, 0.0, A4.0, A4.1]);
    book.add(second);
    stage.show(&[file_with("Both.pdf", &book.into_pdf())]);
    stage.keys("secondary-6");
    stage.keys("secondary-3");
    stage.settle();
    let from = on(&mut stage, 0, 66.0, 116.0);
    let to = on(&mut stage, 1, 420.0, 114.0);
    stage.hold(from, to);
    recognize(&mut stage, true);
    read_everything(&mut stage);
    let copied = release_and_copy(&mut stage, to);
    assert!(copied.starts_with("Anfang und Ende"), "{copied}");
    assert!(copied.contains("bleiben dort"), "{copied}");
}

#[gpui::test]
fn words_selected_during_a_search_stay_selected_after_it(cx: &mut TestAppContext) {
    let _turn = wait_for_turn();
    let mut stage = reading_stage(cx, setup(None));
    let lines: &[&str] = &["Der Garten am Fluss", "Zwei Boote im Hafen"];
    stage.show(&[file_with("Scan.pdf", &scan(&[lines]))]);
    read_everything(&mut stage);
    search_for(&mut stage, "Garten");
    stage.wait_for("the hit", |recto| recto.hit_position() == Some((0, 1)));
    stage.settle();
    select_line(&mut stage, 0, 154.0);
    assert_eq!(copy(&mut stage), "Zwei Boote im Hafen");
    stage.click(Control::CloseSearch);
    stage.settle();
    stage
        .cx
        .write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
    assert_eq!(copy(&mut stage), "Zwei Boote im Hafen");
    search_for(&mut stage, "Garten");
    stage.wait_for("the hit", |recto| recto.hit_position() == Some((0, 1)));
    stage.keys("escape");
    stage.settle();
    assert_eq!(copy(&mut stage), "Garten");
}
