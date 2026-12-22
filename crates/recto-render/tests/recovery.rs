#![cfg(target_os = "linux")]

#[path = "../src/sample.rs"]
#[allow(dead_code)]
mod sample;
#[path = "support/stage.rs"]
#[allow(dead_code)]
mod stage;

use recto_render::recto_document::Document;
use recto_render::{PageState, Settings};
use sample::{Sample, colorful_photo};
use stage::{Stage, use_helper};
use std::fs;
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(30);

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    use_helper();
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

fn helpers() -> Vec<u32> {
    let own = std::process::id();
    let processes = fs::read_dir("/proc").expect("the process list is readable");
    processes
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .filter(|process: &u32| {
            let state = fs::read_to_string(format!("/proc/{process}/stat")).unwrap_or_default();
            let fields: Vec<&str> = state
                .rsplit(')')
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .collect();
            fields.first() != Some(&"Z")
                && fields.get(1).and_then(|parent| parent.parse().ok()) == Some(own)
        })
        .collect()
}

fn photo_pages(count: usize) -> Document {
    let mut sample = Sample::new();
    let photo = colorful_photo(700, 500);
    for number in 0..count {
        let image = sample.add_image(700, 500, &photo);
        sample.add_page(
            300,
            400,
            &format!("/XObject << /Photo {image} 0 R >>"),
            &format!("q 250 0 0 180 25 100 cm /Photo Do Q BT /F1 20 Tf 40 340 Td ({number}) Tj ET"),
        );
    }
    sample.document()
}

#[test]
fn a_killed_helper_is_replaced_and_nobody_is_blamed() {
    let _guard = alone();
    let stage = Stage::open(photo_pages(40), Settings::default());
    for page in 0..40 {
        let area = stage.show(&[page], 2.0)[0];
        for helper in helpers().into_iter().filter(|_| page % 4 == 0) {
            let killed = Command::new("kill")
                .args(["-KILL", &helper.to_string()])
                .status();
            assert!(killed.is_ok());
        }
        assert_eq!(
            stage.wait_for_page(area, PATIENCE).state,
            PageState::Complete,
            "page {page}"
        );
    }
}

#[test]
fn a_crash_of_the_helper_costs_only_time() {
    let _guard = alone();
    for _ in 0..5 {
        let stage = Stage::open(photo_pages(6), Settings::default());
        let areas = stage.show(&[0, 1, 2, 3, 4, 5], 3.0);
        for helper in helpers() {
            let aborted = Command::new("kill")
                .args(["-ABRT", &helper.to_string()])
                .status();
            assert!(aborted.is_ok());
        }
        for area in areas {
            assert_eq!(
                stage.wait_for_page(area, PATIENCE).state,
                PageState::Complete
            );
        }
    }
}

#[test]
fn a_tight_memory_limit_does_not_fail_good_pages() {
    let _guard = alone();
    let settings = Settings {
        drawing_memory_limit: 64 * 1024 * 1024,
        ..Settings::default()
    };
    let stage = Stage::open(photo_pages(60), settings);
    for page in 0..60 {
        let area = stage.show(&[page], 4.0)[0];
        assert_eq!(
            stage.wait_for_page(area, PATIENCE).state,
            PageState::Complete,
            "page {page}"
        );
    }
}

#[test]
fn no_helper_outlives_its_renderer() {
    let _guard = alone();
    for _ in 0..5 {
        let stage = Stage::open(photo_pages(3), Settings::default());
        let area = stage.show(&[0], 1.0)[0];
        stage.wait_for_page(area, PATIENCE);
        assert!(!helpers().is_empty());
        drop(stage);
    }
    let gone = (0..200).any(|_| {
        thread::sleep(Duration::from_millis(10));
        helpers().is_empty()
    });
    assert!(gone, "{:?}", helpers());
}

#[test]
#[ignore = "takes half a minute"]
fn the_helper_rests_when_there_is_nothing_to_do() {
    let _guard = alone();
    let stage = Stage::open(photo_pages(3), Settings::default());
    let area = stage.show(&[0], 1.0)[0];
    stage.wait_for_page(area, PATIENCE);
    thread::sleep(Duration::from_secs(33));
    assert!(helpers().is_empty());
    let area = stage.show(&[1], 1.7)[0];
    assert_eq!(
        stage.wait_for_page(area, PATIENCE).state,
        PageState::Complete
    );
}
