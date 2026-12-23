#[path = "support/packed.rs"]
mod packed;
#[path = "../src/sample.rs"]
#[allow(dead_code)]
mod sample;
#[path = "support/stage.rs"]
#[allow(dead_code)]
mod stage;

use packed::Packed;
use recto_render::recto_document::{Document, OpenError};
use recto_render::{Duties, PageState, Renderer, Settings, Update, Verdict, open_document};
use sample::Sample;
use stage::{Stage, use_helper};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(60);
const ENCRYPTED: &[u8] = include_bytes!("../../recto-document/tests/files/encrypted.pdf");
const BOMB_MEGABYTES: usize = 1200;
const LOWEST_PRIORITY: i64 = 19;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn harmless() -> Vec<u8> {
    let mut sample = Sample::new();
    for number in 0..3 {
        let content = format!("BT /F1 20 Tf 40 300 Td (Page {number}) Tj ET");
        sample.add_page(300, 400, "", &content);
    }
    sample.bytes()
}

fn with_hidden_catalog(padding_megabytes: usize) -> Vec<u8> {
    Packed {
        packed: Packed::around(Packed::page_with("")),
        padding_megabytes,
        ..Packed::default()
    }
    .bytes()
}

fn with_hidden_link(padding_megabytes: usize) -> Vec<u8> {
    let link = "<< /Subtype /Link /Rect [0 0 9 9] /A << /S /Named /N /NextPage >> >>";
    Packed {
        plain: Packed::around(Packed::page_with("/Annots [5 0 R]")),
        packed: vec![(5, link.to_owned())],
        padding_megabytes,
        ..Packed::default()
    }
    .bytes()
}

fn memory() -> usize {
    memory_stats::memory_stats().map_or(0, |stats| stats.physical_mem)
}

fn open(bytes: Vec<u8>, settings: Settings) -> Result<Stage, OpenError> {
    use_helper();
    let (sender, updates) = std::sync::mpsc::channel();
    let renderer = Renderer::open(bytes, None, settings, Arc::new, move |update| {
        let _ = sender.send(update);
    })?;
    let document = renderer.document();
    Ok(Stage {
        renderer,
        updates,
        document,
    })
}

fn wait_for_verdict(stage: &Stage) -> Verdict {
    stage.wait_until(PATIENCE, "a verdict", |stage| {
        stage.renderer.verdict() != Verdict::Pending
    });
    stage.renderer.verdict()
}

#[test]
fn a_document_that_unpacks_without_end_is_refused_outside_of_the_application() {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    use_helper();
    assert_eq!(
        open_document(with_hidden_catalog(1), None)
            .unwrap()
            .page_count(),
        1
    );
    let hostile = with_hidden_catalog(BOMB_MEGABYTES);
    assert!(hostile.len() < 20_000, "{}", hostile.len());
    let before = memory();
    let started = Instant::now();
    let refused = open_document(hostile, None);
    let took = started.elapsed();
    assert!(matches!(refused, Err(OpenError::TooDemanding)));
    println!("refused after {took:.0?}");
    assert!(took < Duration::from_secs(10), "{took:?}");
    let growth = memory().saturating_sub(before);
    assert!(growth < 60 * 1024 * 1024, "{growth}");
}

#[test]
fn a_document_that_never_finishes_opening_is_refused() {
    let hostile = [
        b"%PDF-1.7\n".as_slice(),
        &b"1 0 obj << /A << ".repeat(400_000),
    ]
    .concat();
    let settings = Settings {
        drawing_time_limit: Duration::from_secs(2),
        ..Settings::default()
    };
    let started = Instant::now();
    let refused = open(hostile, settings).err();
    assert!(
        matches!(refused, Some(OpenError::TooDemanding)),
        "{refused:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[test]
fn the_reasons_of_a_refusal_arrive() {
    use_helper();
    let open = |bytes: &[u8], password| open_document(bytes.to_vec(), password).err();
    assert!(matches!(
        open(ENCRYPTED, None),
        Some(OpenError::PasswordRequired)
    ));
    assert!(matches!(
        open(ENCRYPTED, Some("no")),
        Some(OpenError::WrongPassword)
    ));
    assert!(matches!(
        open(b"plain text", None),
        Some(OpenError::Damaged)
    ));
    let document = open_document(ENCRYPTED.to_vec(), Some("secret")).unwrap();
    assert_eq!(document.password(), Some("secret"));
}

#[test]
fn a_harmless_document_is_drawn_and_examined() {
    let stage = open(harmless(), Settings::default()).unwrap();
    let area = stage.show(&[0], 1.5)[0];
    assert_eq!(
        stage.wait_for_page(area, PATIENCE).state,
        PageState::Complete
    );
    assert_eq!(wait_for_verdict(&stage), Verdict::Harmless);
    stage.wait_until(PATIENCE, "the news", |stage| {
        stage
            .updates
            .try_iter()
            .any(|update| update == Update::Examined)
    });
}

#[test]
fn a_protected_document_is_drawn_with_its_password() {
    use_helper();
    let settings = Settings::default();
    let renderer: Renderer<Arc<_>> = Renderer::open(
        ENCRYPTED.to_vec(),
        Some("secret"),
        settings,
        Arc::new,
        |_| (),
    )
    .unwrap();
    let (_, updates) = std::sync::mpsc::channel();
    let document = renderer.document();
    let stage = Stage {
        renderer,
        updates,
        document,
    };
    let area = stage.show(&[0], 1.0)[0];
    assert_eq!(
        stage.wait_for_page(area, PATIENCE).state,
        PageState::Complete
    );
}

#[test]
fn what_lies_beside_the_pages_is_examined_outside_of_the_application() {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let harmless = open(with_hidden_link(1), Settings::default()).unwrap();
    assert_eq!(wait_for_verdict(&harmless), Verdict::Harmless);
    assert_eq!(harmless.document.links(0).len(), 1);

    let before = memory();
    let hostile = open(with_hidden_link(BOMB_MEGABYTES), Settings::default()).unwrap();
    assert_eq!(wait_for_verdict(&hostile), Verdict::Hostile);
    let growth = memory().saturating_sub(before);
    assert!(growth < 60 * 1024 * 1024, "{growth}");
    hostile
        .renderer
        .set_annotations(recto_render::Annotations::Hidden);
    let area = hostile.show(&[0], 1.5)[0];
    assert_eq!(
        hostile.wait_for_page(area, PATIENCE).state,
        PageState::Complete
    );
}

#[test]
fn helper_and_application_see_the_same_objects_after_a_repair() {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let mut plain = Packed::around(Packed::page_with(""));
    plain[0].1 = "<< /Type /Catalog /Pages 2 0 R /Outlines 7 0 R >>".to_owned();
    let two_faced = Packed {
        plain,
        packed: vec![(7, "<< /First 1 0 R >>".to_owned())],
        padding_megabytes: BOMB_MEGABYTES,
        misplaced: vec![5],
        unlisted: vec![(7, "<< /Count 0 >>".to_owned())],
        ..Packed::default()
    };
    let before = memory();
    let stage = open(two_faced.bytes(), Settings::default()).unwrap();
    if wait_for_verdict(&stage) == Verdict::Harmless {
        assert!(stage.document.outline().is_empty());
    }
    let growth = memory().saturating_sub(before);
    assert!(growth < 60 * 1024 * 1024, "{growth}");
}

#[test]
fn a_new_version_waits_for_its_own_verdict() {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let stage = open(harmless(), Settings::default()).unwrap();
    assert_eq!(wait_for_verdict(&stage), Verdict::Harmless);
    let hostile = open_document(with_hidden_link(BOMB_MEGABYTES), None).unwrap();
    stage.renderer.examine();
    stage.renderer.replace_document(hostile, &[0]);
    stage.renderer.examine();
    assert_eq!(stage.renderer.verdict(), Verdict::Pending);
    assert_eq!(wait_for_verdict(&stage), Verdict::Hostile);
    stage.updates.try_iter().for_each(drop);
    stage
        .renderer
        .replace_document(open_document(harmless(), None).unwrap(), &[0]);
    stage.renderer.examine();
    assert_eq!(wait_for_verdict(&stage), Verdict::Harmless);
}

#[test]
fn letters_come_from_the_helper_and_hostile_pages_have_none() {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    recto_render::assign_duties(Duties {
        examine: |_: &Document| (),
        read: |_| Box::new(|_| Vec::new()),
    });
    let stage = open(harmless(), Settings::default()).unwrap();
    let letters = stage.renderer.letters().expect("a helper is in use");
    let first = letters.on(0).expect("the first page can be read");
    assert_eq!(first[0], 3);
    assert_eq!(letters.on(1), None);
    assert_eq!(letters.on(2), None);
    assert_eq!(letters.on(0).map(|answer| answer[0]), Some(3));
    let area = stage.show(&[1], 1.5)[0];
    assert_eq!(
        stage.wait_for_page(area, PATIENCE).state,
        PageState::Complete
    );
    drop(stage);
    assert_eq!(letters.on(0), None);
}

#[test]
fn a_quiet_renderer_lowers_the_priority_of_its_helper() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let niceness = |settings: Settings| {
        let stage = open(harmless(), settings).unwrap();
        let area = stage.show(&[0], 1.5)[0];
        stage.wait_for_page(area, PATIENCE);
        niceness_of_painters()
    };
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let usual = niceness(Settings::default());
    assert!(
        !usual.is_empty() && !usual.contains(&LOWEST_PRIORITY),
        "{usual:?}"
    );
    let quiet = niceness(Settings {
        is_quiet: true,
        ..Settings::default()
    });
    assert!(quiet.contains(&LOWEST_PRIORITY), "{quiet:?}");
}

fn niceness_of_painters() -> BTreeSet<i64> {
    let own = std::process::id().to_string();
    let entries = |path: PathBuf| std::fs::read_dir(path).into_iter().flatten().flatten();
    entries("/proc".into())
        .flat_map(|process| entries(process.path().join("task")))
        .filter_map(|task| std::fs::read_to_string(task.path().join("stat")).ok())
        .filter_map(|stat| {
            let (name, rest) = stat.rsplit_once(')')?;
            let fields: Vec<&str> = rest.split_whitespace().collect();
            let is_painter = name.contains("recto-painter") && fields.get(1) == Some(&own.as_str());
            fields.get(16).filter(|_| is_painter)?.parse().ok()
        })
        .collect()
}
