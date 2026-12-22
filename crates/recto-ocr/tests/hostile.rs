mod support;

use recto_ocr::{Models, Picture, Recognizer, Request};
use std::time::{Duration, Instant};
use support::models_folder;
use support::pictures::Dice;

const PATIENCE: Duration = Duration::from_secs(90);

fn recognizer() -> Option<Recognizer> {
    let folder = models_folder();
    if folder.is_none() {
        eprintln!("skipped, the models are not in crates/recto-ocr/models");
    }
    let models = Models::in_folder(&folder?).expect("the models are complete");
    Some(Recognizer::new(models, 4).expect("the models can be loaded"))
}

fn picture(width: u32, height: u32, mut tone: impl FnMut(u32, u32) -> u8) -> Picture {
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height {
        for x in 0..width {
            rgb.extend([tone(x, y); 3]);
        }
    }
    Picture::from_rgb(width, height, rgb).expect("the size fits")
}

#[test]
fn strange_pictures_end_in_time_and_yield_little() {
    let Some(recognizer) = recognizer() else {
        return;
    };
    let mut dice = Dice::new(11);
    let pictures = [
        ("one pixel", picture(1, 1, |_, _| 0)),
        ("a black page", picture(1400, 2000, |_, _| 0)),
        (
            "noise",
            picture(1400, 2000, |_, _| (dice.roll() * 255.0) as u8),
        ),
        (
            "a very long strip",
            picture(400_000, 3, |x, _| if x % 7 < 3 { 0 } else { 255 }),
        ),
        (
            "a very tall strip",
            picture(5, 300_000, |_, y| if y % 9 < 4 { 0 } else { 255 }),
        ),
        (
            "thousands of dots",
            picture(
                1400,
                2000,
                |x, y| if x % 12 < 5 && y % 12 < 7 { 0 } else { 255 },
            ),
        ),
        (
            "stripes",
            picture(1400, 2000, |_, y| if y % 20 < 9 { 0 } else { 255 }),
        ),
    ];
    for (name, picture) in &pictures {
        let started = Instant::now();
        let lines = recognizer
            .read(picture, &Request::whole_page(170.0 / 72.0))
            .expect("the picture is only strange");
        let letters: usize = lines.iter().map(|line| line.characters.len()).sum();
        let time = started.elapsed();
        eprintln!("{name}: {letters} letters after {time:.1?}");
        assert!(time < PATIENCE, "{name} took {time:?}");
        assert!(letters < 3_000, "{name} yields {letters} letters");
    }
}

#[test]
fn strange_scales_and_areas_are_harmless() {
    let Some(recognizer) = recognizer() else {
        return;
    };
    let page = picture(
        600,
        800,
        |x, y| if x % 40 < 20 && y % 50 < 14 { 0 } else { 255 },
    );
    let keep_going = || true;
    let area = |edge: f32| recto_document::PageRect {
        left: edge,
        top: edge,
        right: edge,
        bottom: edge,
    };
    for pixels_per_point in [0.01, 1.0e9] {
        for unread in [vec![area(f32::NAN)], vec![area(1.0e30); 500]] {
            let request = Request {
                pixels_per_point,
                unread: &unread,
                keep_going: &keep_going,
            };
            let lines = recognizer.read(&page, &request);
            assert!(lines.is_ok(), "{pixels_per_point}");
        }
    }
}

#[test]
fn cancelling_stops_the_work() {
    let Some(recognizer) = recognizer() else {
        return;
    };
    let page = picture(
        600,
        800,
        |x, y| if x % 40 < 20 && y % 50 < 14 { 0 } else { 255 },
    );
    let request = Request {
        pixels_per_point: 1.0,
        unread: &[],
        keep_going: &|| false,
    };
    assert!(recognizer.read(&page, &request).is_err());
}
