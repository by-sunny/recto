mod support;

use recto_document::Document;
use recto_ocr::{ModelSource, Progress, Reading, ReadingRoom, ReadingState, Setup};
use recto_text::{LineBreaks, SearchOptions, SearchPattern, TextLayers};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use support::passages::LANGUAGES;
use support::pictures::Raster;
use support::*;

const PATIENCE: Duration = Duration::from_secs(120);

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("recto-ocr-{name}-{}", std::process::id()));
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

fn start_helpers() {
    let program = Path::new(env!("CARGO_BIN_EXE_recto-ocr-test-helper"));
    recto_render::initialize_with(program);
    recto_ocr::initialize_with(program);
}

fn room(models: ModelSource, store: Option<&Folder>) -> ReadingRoom {
    start_helpers();
    ReadingRoom::open(Setup {
        models,
        store: store.map(|folder| folder.0.clone()),
        threads: 4,
    })
}

fn without_models(store: Option<&Folder>) -> ReadingRoom {
    room(ModelSource::Folder("/nowhere/at/all".into()), store)
}

fn with_models(store: Option<&Folder>) -> Option<ReadingRoom> {
    let folder = models_folder();
    if folder.is_none() {
        eprintln!("skipped, the models are not in crates/recto-ocr/models");
    }
    Some(room(ModelSource::Folder(folder?), store))
}

fn begin(room: &ReadingRoom, layers: &TextLayers) -> (Reading, Receiver<Progress>) {
    let (sender, updates) = channel();
    let reading = room.read(layers.clone(), None, move |progress| {
        let _ = sender.send(progress);
    });
    (reading, updates)
}

fn wait_until_done(reading: &Reading) -> Progress {
    let (mut last_news, mut read) = (Instant::now(), 0);
    loop {
        let progress = reading.progress();
        if progress.read != read {
            (last_news, read) = (Instant::now(), progress.read);
        }
        if matches!(
            progress.state,
            ReadingState::Finished | ReadingState::Unavailable
        ) {
            return progress;
        }
        assert!(last_news.elapsed() < PATIENCE, "{progress:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn fonts() -> Book {
    Book::default().with_font("Sans", Font::bundled("LiberationSans-Regular"))
}

fn black(size: f32) -> Hand<'static> {
    Hand {
        font: "Sans",
        size,
        color: BLACK,
        degrees: 0.0,
    }
}

fn written(book: &mut Book, text: &str) -> Sheet {
    let mut sheet = Sheet::new(A4);
    sheet.write_paragraph(book, &black(12.0), (60.0, 100.0), 460.0, text);
    sheet
}

fn photographed(texts: &[&str]) -> Vec<Raster> {
    let mut book = fonts();
    for text in texts {
        let sheet = written(&mut book, text);
        book.add(sheet);
    }
    let document = Document::from_bytes(book.into_pdf(), None).expect("the pages are valid");
    (0..texts.len())
        .map(|page| render(&document, page, 150.0))
        .collect()
}

fn add_scan(book: &mut Book, sheet: Sheet, raster: &Raster, place: [f32; 4]) {
    let mut sheet = sheet;
    let size = (raster.width as u32, raster.height as u32);
    sheet.place_picture(size, raster.rgb.clone(), place);
    book.add(sheet);
}

fn scans(texts: &[&str]) -> Vec<u8> {
    let mut book = fonts();
    for raster in photographed(texts) {
        add_scan(&mut book, Sheet::new(A4), &raster, [0.0, 0.0, A4.0, A4.1]);
    }
    book.into_pdf()
}

fn layers_of(bytes: Vec<u8>) -> TextLayers {
    TextLayers::new(Document::from_bytes(bytes, None).expect("the document is valid"))
}

fn text_of(layers: &TextLayers, page: usize) -> String {
    let layer = layers.get(page).expect("the page exists");
    layer.text_in(0..layer.len(), LineBreaks::JoinParagraphs)
}

#[test]
fn a_document_with_real_text_needs_no_models() {
    let mut book = fonts();
    for _ in 0..30 {
        let sheet = written(&mut book, LANGUAGES[0].1);
        book.add(sheet);
    }
    let layers = layers_of(book.into_pdf());
    let (reading, _updates) = begin(&without_models(None), &layers);
    let progress = wait_until_done(&reading);
    assert_eq!(progress.state, ReadingState::Finished);
    assert_eq!((progress.read, progress.expected), (0, 0));
    assert!((1..30).all(|page| layers.get_if_ready(page).is_none()));
}

#[test]
fn missing_models_are_reported_once_and_nothing_hangs() {
    let layers = layers_of(scans(&["eins", "zwei"]));
    let (reading, updates) = begin(&without_models(None), &layers);
    let progress = wait_until_done(&reading);
    assert_eq!(progress.state, ReadingState::Unavailable);
    drop(reading);
    let reports: Vec<Progress> = updates.iter().collect();
    let failures = reports
        .iter()
        .filter(|report| report.state == ReadingState::Unavailable);
    assert_eq!(failures.count(), 1);
}

#[test]
fn scans_become_searchable_and_are_remembered() {
    let folder = Folder::new("remembered");
    let Some(room) = with_models(Some(&folder)) else {
        return;
    };
    let (first, second) = (LANGUAGES[0].1, LANGUAGES[1].1);
    let bytes = scans(&[first, second]);
    let layers = layers_of(bytes.clone());
    let (reading, updates) = begin(&room, &layers);
    let progress = wait_until_done(&reading);
    assert_eq!((progress.read, progress.expected), (2, 2));
    assert_eq!(text_of(&layers, 0), first);
    assert_eq!(text_of(&layers, 1), second);
    drop(reading);
    let mut pages: Vec<usize> = updates.iter().filter_map(|update| update.page).collect();
    pages.sort_unstable();
    assert_eq!(pages, [0, 1]);
    assert_eq!(folder.file_count(), 2);

    let again = layers_of(bytes.clone());
    let (reading, _updates) = begin(&without_models(Some(&folder)), &again);
    assert_eq!(wait_until_done(&reading).state, ReadingState::Finished);
    assert_eq!(text_of(&again, 0), first);

    let (_, updated) = with_appended_update(&bytes);
    let saved = layers_of(updated);
    let (reading, _updates) = begin(&without_models(Some(&folder)), &saved);
    assert_eq!(wait_until_done(&reading).state, ReadingState::Finished);
    assert_eq!(text_of(&saved, 1), second);

    let (sender, cleared) = channel();
    room.forget_everything(move |outcome| {
        let _ = sender.send(outcome.is_ok());
    });
    assert_eq!(cleared.recv_timeout(PATIENCE), Ok(true));
    assert_eq!(folder.file_count(), 0);
}

fn with_appended_update(bytes: &[u8]) -> (usize, Vec<u8>) {
    let tail = String::from_utf8_lossy(&bytes[bytes.len() - 64..]).into_owned();
    let former: usize = tail
        .split("startxref\n")
        .nth(1)
        .and_then(|rest| rest.lines().next())
        .and_then(|number| number.parse().ok())
        .expect("the file has a table");
    let mut updated = bytes.to_vec();
    let object = updated.len();
    updated.extend(b"5000 0 obj\n<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] >>\nendobj\n");
    let table = updated.len();
    updated.extend(
        format!(
            "xref\n5000 1\n{object:010} 00000 n \ntrailer\n<< /Size 5001 /Root 1 0 R /Prev {former} >>\n\
             startxref\n{table}\n%%EOF\n"
        )
        .bytes(),
    );
    (table, updated)
}

#[test]
fn nothing_is_stored_for_a_document_with_a_password() {
    let folder = Folder::new("password");
    let Some(room) = with_models(Some(&folder)) else {
        return;
    };
    let layers = layers_of(scans(&["streng geheim"]));
    let reading = room.read(layers.clone(), Some("password".to_owned()), |_| ());
    assert_eq!(wait_until_done(&reading).read, 1);
    assert_eq!(text_of(&layers, 0), "streng geheim");
    assert_eq!(folder.file_count(), 0);
}

#[test]
fn a_scan_with_an_invisible_text_layer_is_left_alone() {
    let text = LANGUAGES[0].1;
    let mut book = fonts();
    let mut sheet = Sheet::new(A4);
    for (index, line) in book
        .font("Sans")
        .wrapped(text, 12.0, 460.0)
        .iter()
        .enumerate()
    {
        let y = 100.0 + 16.8 * index as f32;
        sheet.write_invisibly(&mut book, &black(12.0), 60.0, y, line);
    }
    let raster = &photographed(&[text])[0];
    add_scan(&mut book, sheet, raster, [0.0, 0.0, A4.0, A4.1]);
    let layers = layers_of(book.into_pdf());
    let (reading, _updates) = begin(&without_models(None), &layers);
    let progress = wait_until_done(&reading);
    assert_eq!(
        (progress.state, progress.expected),
        (ReadingState::Finished, 0)
    );
}

#[test]
fn a_picture_beside_real_text_is_read_when_somebody_searches() {
    let Some(room) = with_models(None) else {
        return;
    };
    let raster = &photographed(&["Der Leuchtturm steht im Norden"])[0];
    let mut book = fonts();
    let mut first = written(&mut book, LANGUAGES[0].1);
    first.fill(WHITE, 0.0, 0.0, 1.0, 1.0);
    book.add(first);
    let mut second = Sheet::new(A4);
    second.write_paragraph(
        &mut book,
        &black(12.0),
        (60.0, 500.0),
        460.0,
        LANGUAGES[0].1,
    );
    add_scan(&mut book, second, raster, [100.0, 50.0, 280.0, 396.0]);
    let layers = layers_of(book.into_pdf());
    let (reading, _updates) = begin(&room, &layers);
    assert_eq!(wait_until_done(&reading).expected, 0);

    let (sender, matches) = channel();
    let pattern = SearchPattern::new("Leuchtturm", SearchOptions::default());
    let _search = layers.search(pattern, 0, move |update| {
        for found in update.matches {
            let _ = sender.send(found);
        }
    });
    let found = matches.recv_timeout(PATIENCE).expect("the picture is read");
    assert_eq!(found.page, 1);
    let area = found.areas[0].bounds();
    assert!(area.left > 120.0 && area.right < 260.0 && area.top > 80.0 && area.bottom < 115.0);
    assert_eq!(wait_until_done(&reading).expected, 1);
    let text = text_of(&layers, 1);
    assert_eq!(text.matches("Bahnhof").count(), 1, "{text}");
}

#[test]
fn closing_a_document_ends_the_work_at_once() {
    let Some(room) = with_models(None) else {
        return;
    };
    let long = [LANGUAGES[0].1; 12];
    let layers = layers_of(scans(&long));
    let (reading, updates) = begin(&room, &layers);
    updates
        .iter()
        .find(|update| update.page.is_some())
        .expect("the first page is read");
    let started = Instant::now();
    drop(reading);
    assert!(started.elapsed() < Duration::from_millis(20));
    let read_before = (0..12).filter(|&page| layers.is_recognized(page)).count();
    std::thread::sleep(Duration::from_millis(700));
    let read_after = (0..12).filter(|&page| layers.is_recognized(page)).count();
    assert!(read_before < 12 && read_after <= read_before + 1);

    let next = layers_of(scans(&["noch eine Seite"]));
    let (reading, _updates) = begin(&room, &next);
    assert_eq!(wait_until_done(&reading).read, 1);
    assert_eq!(text_of(&next, 0), "noch eine Seite");
}

#[test]
fn work_rests_while_the_user_is_active() {
    let Some(room) = with_models(None) else {
        return;
    };
    let layers = layers_of(scans(&[LANGUAGES[0].1; 3]));
    room.user_is_active();
    let (reading, _updates) = begin(&room, &layers);
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(1_500) {
        reading.user_is_active();
        std::thread::sleep(Duration::from_millis(8));
    }
    assert_eq!(reading.progress().read, 0);
    assert_eq!(wait_until_done(&reading).read, 3);
}

#[test]
fn the_page_in_sight_is_read_first() {
    let Some(room) = with_models(None) else {
        return;
    };
    let layers = layers_of(scans(&["Seite"; 8]));
    room.user_is_active();
    let (reading, updates) = begin(&room, &layers);
    reading.look_at(5..6);
    wait_until_done(&reading);
    drop(reading);
    let pages: Vec<usize> = updates.iter().filter_map(|update| update.page).collect();
    assert_eq!(pages.len(), 8);
    assert_eq!(&pages[..3], [5, 6, 7]);
}

#[test]
fn two_documents_in_front_are_both_read() {
    let Some(room) = with_models(None) else {
        return;
    };
    let older = layers_of(scans(&["die alte Seite"; 2]));
    let newer = layers_of(scans(&["eine neue Seite"; 5]));
    room.user_is_active();
    let (first, _updates) = begin(&room, &older);
    let (second, _more_updates) = begin(&room, &newer);
    first.look_at(1..2);
    assert_eq!(wait_until_done(&second).read, 5);
    assert_eq!(wait_until_done(&first).read, 2);
    assert_eq!(text_of(&older, 1), "die alte Seite");
}

#[test]
fn a_search_is_followed_before_the_document_counts_as_finished() {
    let Some(room) = with_models(None) else {
        return;
    };
    let long = layers_of(scans(&[LANGUAGES[0].1; 8]));
    let (behind, updates) = begin(&room, &long);
    behind.set_in_front(false);
    updates
        .iter()
        .find(|update| update.page.is_some())
        .expect("the first page is read");
    let mut book = fonts();
    let sheet = written(&mut book, LANGUAGES[0].1);
    book.add(sheet);
    let layers = layers_of(book.into_pdf());
    let (reading, reports) = begin(&room, &layers);
    wait_until_done(&reading);
    while reports.try_recv().is_ok() {}

    let (sender, ends) = channel();
    let pattern = SearchPattern::new("Laterne", SearchOptions::default());
    let search = layers.search(pattern, 0, move |update| {
        let _ = sender.send(update.state);
    });
    ends.recv_timeout(PATIENCE).expect("the search ends");
    let answer = reports
        .iter()
        .find(|report| report.state == ReadingState::Finished)
        .expect("the search is followed");
    assert_eq!(answer.expected, 0);
    assert_eq!(reading.progress().state, ReadingState::Finished);
    assert!(behind.progress().read < 8);
    drop(search);
    assert_eq!(wait_until_done(&behind).read, 8);
}

#[test]
fn outlines_behind_a_normal_title_page_are_found_by_a_search() {
    let Some(room) = with_models(None) else {
        return;
    };
    let mut book = fonts();
    let title = written(&mut book, LANGUAGES[0].1);
    book.add(title);
    let mut sheet = Sheet::new(A4);
    let outlines =
        book.font("Sans")
            .outlines_of("Umrisse statt Buchstaben", 14.0, 60.0, 100.0, A4.1);
    sheet.draw_raw(&outlines);
    sheet.write(&mut book, &black(10.0), 290.0, 800.0, "2");
    book.add(sheet);
    let layers = layers_of(book.into_pdf());
    let (reading, _updates) = begin(&room, &layers);
    assert_eq!(wait_until_done(&reading).expected, 0);

    let (sender, matches) = channel();
    let pattern = SearchPattern::new("Buchstaben", SearchOptions::default());
    let _search = layers.search(pattern, 0, move |update| {
        for found in update.matches {
            let _ = sender.send(found);
        }
    });
    let found = matches
        .recv_timeout(PATIENCE)
        .expect("the outlines are read");
    assert_eq!(found.page, 1);
}

#[test]
fn letters_drawn_as_outlines_are_read() {
    let Some(room) = with_models(None) else {
        return;
    };
    let mut book = fonts();
    let mut sheet = Sheet::new(A4);
    let text = "Umrisse statt Buchstaben sind lesbar";
    let outlines = book.font("Sans").outlines_of(text, 14.0, 60.0, 100.0, A4.1);
    sheet.draw_raw(&outlines);
    book.add(sheet);
    let layers = layers_of(book.into_pdf());
    let (reading, _updates) = begin(&room, &layers);
    assert_eq!(wait_until_done(&reading).read, 1);
    assert_eq!(text_of(&layers, 0), text);
}
