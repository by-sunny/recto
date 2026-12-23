use recto_document::{Document, PageRect};
use recto_ocr::{Reading, ReadingRoom, Setup};
use recto_render::{Glass, PageArea, PageState, Pixels, Renderer, Settings, View};
use recto_text::TextLayers;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const WINDOW: (f32, f32) = (2880.0, 1620.0);
const GAP: f32 = 20.0;
const FRAME: Duration = Duration::from_micros(8_333);
const LATE: Duration = Duration::from_micros(12_500);
const FRAMES: usize = 720;
const ROUNDS: usize = 5;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    NoReading,
    ReadingRests,
    ReadingGoesOn,
}

fn areas(document: &Document, scale: f32, top: f32) -> Vec<PageArea> {
    let mut page_top = 0.0;
    let mut found = Vec::new();
    for page in 0..document.page_count() {
        let Some(size) = document.page_size(page) else {
            continue;
        };
        let height = (size.height * scale).round();
        let (from, to) = (top - page_top, top + WINDOW.1 - page_top);
        if to > 0.0 && from < height {
            found.push(PageArea {
                page,
                area: PageRect {
                    left: 0.0,
                    top: (from / scale).max(0.0),
                    right: size.width,
                    bottom: (to / scale).min(size.height),
                },
                scale,
            });
        }
        page_top += height + GAP;
    }
    found
}

struct Outcome {
    slowest: Duration,
    median: Duration,
    late: usize,
    not_sharp: usize,
    blank: usize,
    read_meanwhile: usize,
}

fn scroll(document: &Document, speed: f32, mode: Mode) -> Outcome {
    let renderer: Renderer<Arc<Pixels>> =
        Renderer::start(document.clone(), Settings::default(), Arc::new, |_| ());
    let room = ReadingRoom::open(Setup {
        store: None,
        ..Setup::default()
    });
    let layers = TextLayers::new(document.clone());
    let reading: Option<Reading> =
        (mode != Mode::NoReading).then(|| room.read(layers, None, |_| ()));
    let scale = WINDOW.0 * 0.6 / document.page_size(0).map_or(600.0, |size| size.width);
    let view = |top: f32| {
        let visible = areas(document, scale, top);
        View {
            upcoming: [1.0, 2.0]
                .into_iter()
                .flat_map(|step| areas(document, scale, top + step * WINDOW.1))
                .collect(),
            visible,
            thumbnails: Vec::new(),
            thumbnail_edge: 256,
            fills_idle_time: true,
            glass: Glass::default(),
        }
    };
    renderer.show(view(0.0));
    thread::sleep(Duration::from_millis(3_000));
    let read_before = reading
        .as_ref()
        .map_or(0, |reading| reading.progress().read);
    let mut intervals = Vec::with_capacity(FRAMES);
    let (mut not_sharp, mut blank) = (0, 0);
    let mut last = Instant::now();
    let mut next = last + FRAME;
    for frame in 0..FRAMES {
        thread::sleep(next.saturating_duration_since(Instant::now()));
        next += FRAME;
        let now = Instant::now();
        intervals.push(now - last);
        last = now;
        let top = frame as f32 * speed * FRAME.as_secs_f32();
        if let Some(reading) = &reading {
            if mode == Mode::ReadingRests {
                reading.user_is_active();
            }
            let visible = areas(document, scale, top);
            if let (Some(first), Some(end)) = (visible.first(), visible.last()) {
                reading.look_at(first.page..end.page + 1);
            }
        }
        drop(renderer.take_evicted());
        let view = view(top);
        let visible = view.visible.clone();
        renderer.show(view);
        let pictures: Vec<_> = visible
            .iter()
            .map(|area| renderer.pictures(*area))
            .collect();
        not_sharp += usize::from(pictures.iter().any(|p| p.state != PageState::Complete));
        blank += usize::from(pictures.iter().any(|p| p.placements.is_empty()));
    }
    let read_meanwhile = reading
        .as_ref()
        .map_or(0, |reading| reading.progress().read - read_before);
    intervals.sort();
    Outcome {
        slowest: intervals[FRAMES - 1],
        median: intervals[FRAMES / 2],
        late: intervals
            .iter()
            .filter(|interval| **interval > LATE)
            .count(),
        not_sharp,
        blank,
        read_meanwhile,
    }
}

fn main() {
    recto_render::initialize();
    recto_ocr::initialize();
    let mut arguments = std::env::args().skip(1);
    let path = arguments
        .next()
        .expect("usage: scroll_while_reading FILE [PIXELS PER SECOND]");
    let speed = arguments
        .next()
        .and_then(|speed| speed.parse().ok())
        .unwrap_or(3_000.0);
    let document = Document::open(Path::new(&path), None).expect("the file should open");
    println!("{FRAMES} frames each, {ROUNDS} rounds in turn");
    for _ in 0..ROUNDS {
        for (name, mode) in [
            ("without reading", Mode::NoReading),
            ("reading, rests while scrolling", Mode::ReadingRests),
            ("reading, never rests", Mode::ReadingGoesOn),
        ] {
            let outcome = scroll(&document, speed, mode);
            println!(
                "{name:<32} median {:.2} ms, slowest {:.2} ms, late {}, not sharp {}, blank {}, pages read meanwhile {}",
                outcome.median.as_secs_f64() * 1e3,
                outcome.slowest.as_secs_f64() * 1e3,
                outcome.late,
                outcome.not_sharp,
                outcome.blank,
                outcome.read_meanwhile,
            );
        }
    }
}
