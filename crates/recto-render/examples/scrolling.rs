use recto_render::recto_document::{Document, PageRect};
use recto_render::{
    Glass, PageArea, PagePictures, PageState, Pixels, ReadingColors, Renderer, Settings, View,
};
use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const WINDOW_WIDTH: f32 = 2880.0;
const WINDOW_HEIGHT: f32 = 1620.0;
const PAGE_GAP: f32 = 20.0;
const FRAME: Duration = Duration::from_micros(8333);
const CONTROL_HEIGHT: f32 = 110.0;
const CONTROL_STRIP: f32 = 110.0;
const GLASS_LEAD: f32 = 700.0;
const PROBES: usize = 9;

type Pages = Renderer<Arc<Pixels>>;

#[derive(Clone, Copy)]
struct Camera {
    top: f32,
    scale: f32,
}

struct Layout {
    sizes: Vec<(f32, f32)>,
}

impl Layout {
    fn of(document: &Document) -> Self {
        Self {
            sizes: (0..document.page_count())
                .filter_map(|page| document.page_size(page))
                .map(|size| (size.width, size.height))
                .collect(),
        }
    }

    fn height(&self, scale: f32) -> f32 {
        self.sizes
            .iter()
            .map(|(_, height)| (height * scale).round() + PAGE_GAP)
            .sum()
    }

    fn top_of(&self, page: usize, scale: f32) -> f32 {
        self.sizes[..page]
            .iter()
            .map(|(_, height)| (height * scale).round() + PAGE_GAP)
            .sum()
    }

    fn within(&self, scale: f32, rect: PageRect) -> Vec<PageArea> {
        let mut top = 0.0;
        let mut found = Vec::new();
        for (page, (width, height)) in self.sizes.iter().enumerate() {
            let (page_width, page_height) = ((width * scale).round(), (height * scale).round());
            let left = ((WINDOW_WIDTH - page_width) / 2.0).round();
            if top + page_height > rect.top && top < rect.bottom {
                let area = PageRect {
                    left: ((rect.left - left) / scale).max(0.0),
                    top: ((rect.top - top) / scale).max(0.0),
                    right: ((rect.right - left) / scale).min(*width),
                    bottom: ((rect.bottom - top) / scale).min(*height),
                };
                if area.width() > 0.0 && area.height() > 0.0 {
                    found.push(PageArea { page, area, scale });
                }
            }
            top += page_height + PAGE_GAP;
            if top > rect.bottom {
                break;
            }
        }
        found
    }

    fn view(&self, camera: Camera, speed: f32) -> View {
        let window = PageRect {
            left: 0.0,
            top: camera.top,
            right: WINDOW_WIDTH,
            bottom: camera.top + WINDOW_HEIGHT,
        };
        let ahead = if speed >= 0.0 {
            PageRect {
                top: window.bottom,
                bottom: window.bottom + WINDOW_HEIGHT * 2.0,
                ..window
            }
        } else {
            PageRect {
                top: window.top - WINDOW_HEIGHT * 2.0,
                bottom: window.top,
                ..window
            }
        };
        let mut upcoming = self.within(camera.scale, ahead);
        if speed < 0.0 {
            upcoming.reverse();
        }
        let mut behind = Vec::new();
        let mut behind_soon = Vec::new();
        for control in controls(window) {
            behind.extend(self.within(camera.scale, control));
            let ahead = if speed >= 0.0 {
                PageRect {
                    top: control.bottom,
                    bottom: control.bottom + GLASS_LEAD,
                    ..control
                }
            } else {
                PageRect {
                    top: control.top - GLASS_LEAD,
                    bottom: control.top,
                    ..control
                }
            };
            behind_soon.extend(self.within(camera.scale, ahead));
        }
        View {
            visible: self.within(camera.scale, window),
            upcoming,
            glass: Glass {
                behind,
                upcoming: behind_soon,
                blur_pixels: 25.0,
                saturation: 1.7,
                ..Glass::default()
            },
            ..View::default()
        }
    }
}

fn controls(window: PageRect) -> [PageRect; 3] {
    [
        PageRect {
            bottom: window.top + CONTROL_HEIGHT,
            ..window
        },
        PageRect {
            top: window.bottom - CONTROL_HEIGHT,
            ..window
        },
        PageRect {
            left: window.right - CONTROL_STRIP,
            ..window
        },
    ]
}

fn has_blank_part(wanted: PageArea, shown: &PagePictures<Arc<Pixels>>) -> bool {
    let step = |start: f32, length: f32, index: usize| {
        start + length * (index as f32 + 0.5) / PROBES as f32
    };
    (0..PROBES * PROBES).any(|index| {
        let x = step(wanted.area.left, wanted.area.width(), index % PROBES);
        let y = step(wanted.area.top, wanted.area.height(), index / PROBES);
        !shown.placements.iter().any(|placement| {
            let area = placement.area;
            x >= area.left && x <= area.right && y >= area.top && y <= area.bottom
        })
    })
}

#[derive(Default)]
struct Record {
    frames: usize,
    complete: usize,
    stand_in: usize,
    blank: usize,
    glass_blank: usize,
    waits: Vec<Duration>,
    calls: Vec<Duration>,
    evicted: usize,
}

impl Record {
    fn report(&mut self, name: &str) {
        self.waits.sort();
        self.calls.sort();
        let at = |values: &[Duration], share: f64| {
            values
                .get(((values.len() as f64 * share) as usize).min(values.len().saturating_sub(1)))
                .map_or(0.0, |value| value.as_secs_f64() * 1000.0)
        };
        println!(
            "{name:<34} frames {:>4}  sharp {:>5.1}%  stand-in {:>5.1}%  blank {:>5.1}%  glass missing {:>5.1}%",
            self.frames,
            share(self.complete, self.frames),
            share(self.stand_in, self.frames),
            share(self.blank, self.frames),
            share(self.glass_blank, self.frames),
        );
        println!(
            "{:<34} waits {:>5}  median {:.1} ms  p95 {:.1} ms  max {:.1} ms  calls per frame median {:.3} ms, max {:.3} ms  evicted {}",
            "",
            self.waits.len(),
            at(&self.waits, 0.5),
            at(&self.waits, 0.95),
            at(&self.waits, 1.0),
            at(&self.calls, 0.5),
            at(&self.calls, 1.0),
            self.evicted,
        );
    }
}

fn share(part: usize, whole: usize) -> f64 {
    part as f64 * 100.0 / whole.max(1) as f64
}

struct Session {
    renderer: Pages,
    layout: Layout,
}

impl Session {
    fn play(&self, frames: usize, mut camera_at: impl FnMut(usize) -> (Camera, f32)) -> Record {
        let mut record = Record::default();
        let mut waiting: HashMap<(usize, u32), Instant> = HashMap::new();
        let start = Instant::now();
        for frame in 0..frames {
            let due = start + FRAME * frame as u32;
            thread::sleep(due.saturating_duration_since(Instant::now()));
            let (camera, speed) = camera_at(frame);
            let view = self.layout.view(camera, speed);
            let visible = view.visible.clone();
            let behind = view.glass.behind.clone();

            let began = Instant::now();
            record.evicted += self.renderer.take_evicted().len();
            self.renderer.show(view);
            let shown: Vec<_> = visible
                .iter()
                .map(|area| self.renderer.pictures(*area))
                .collect();
            let blurred: Vec<_> = behind
                .iter()
                .map(|area| self.renderer.blurred(*area))
                .collect();
            record.calls.push(began.elapsed());

            record.frames += 1;
            let blank = visible
                .iter()
                .zip(&shown)
                .any(|(area, shown)| has_blank_part(*area, shown));
            if blank {
                record.blank += 1;
            } else if shown.iter().all(|shown| shown.state == PageState::Complete) {
                record.complete += 1;
            } else {
                record.stand_in += 1;
            }
            if behind
                .iter()
                .zip(&blurred)
                .any(|(area, shown)| has_blank_part(*area, shown))
            {
                record.glass_blank += 1;
            }
            let key = |area: &PageArea| (area.page, area.scale.to_bits());
            waiting.retain(|wanted, _| visible.iter().any(|area| key(area) == *wanted));
            for (area, shown) in visible.iter().zip(&shown) {
                if shown.state == PageState::Complete {
                    waiting.remove(&key(area));
                } else {
                    waiting.entry(key(area)).or_insert(began);
                }
            }
            while !waiting.is_empty() && Instant::now() < due + FRAME {
                waiting.retain(|wanted, since| {
                    let done = visible
                        .iter()
                        .filter(|area| key(area) == *wanted)
                        .all(|area| self.renderer.pictures(*area).state == PageState::Complete);
                    if done {
                        record.waits.push(since.elapsed());
                    }
                    !done
                });
                thread::sleep(Duration::from_micros(100));
            }
        }
        record
    }

    fn settle(&self) {
        thread::sleep(Duration::from_millis(400));
    }

    fn time_until_complete(&self, camera: Camera) -> (Duration, Duration) {
        let view = self.layout.view(camera, 1.0);
        let visible = view.visible.clone();
        let behind = view.glass.behind.clone();
        let began = Instant::now();
        self.renderer.show(view);
        let done = |blurred: bool| {
            let areas = if blurred { &behind } else { &visible };
            areas.iter().all(|area| {
                let shown = if blurred {
                    self.renderer.blurred(*area)
                } else {
                    self.renderer.pictures(*area)
                };
                shown.state != PageState::Drawing
            })
        };
        while !done(false) {
            thread::sleep(Duration::from_micros(50));
        }
        let sharp = began.elapsed();
        while !done(true) {
            thread::sleep(Duration::from_micros(50));
        }
        (sharp, began.elapsed())
    }
}

fn median(mut values: Vec<Duration>) -> f64 {
    values.sort();
    values
        .get(values.len() / 2)
        .map_or(0.0, |value| value.as_secs_f64() * 1000.0)
}

fn main() -> Result<(), Box<dyn Error>> {
    if std::env::var_os("RECTO_WITHOUT_HELPER").is_none() {
        recto_render::initialize();
    }
    let mut arguments = std::env::args().skip(1);
    let path = arguments
        .next()
        .ok_or("usage: scrolling <file> [scale] [painters]")?;
    let scale: f32 = arguments.next().map_or(Ok(2.5), |value| value.parse())?;
    let defaults = Settings::default();
    let painters = arguments
        .next()
        .map_or(Ok(defaults.painters), |value| value.parse())?;

    let began = Instant::now();
    let document = Document::open(Path::new(&path), None)?;
    let opened = began.elapsed();
    let session = Session {
        layout: Layout::of(&document),
        renderer: Renderer::start(
            document,
            Settings {
                painters,
                ..defaults
            },
            Arc::new,
            |_| {},
        ),
    };
    let start = Camera { top: 0.0, scale };
    let (first, first_glass) = session.time_until_complete(start);
    println!(
        "{path}: {} pages at {scale} pixels per point, {painters} painters",
        session.layout.sizes.len()
    );
    println!(
        "opened in {opened:.1?}, first view sharp after {first:.1?}, glass after {first_glass:.1?}"
    );

    let height = session.layout.height(scale) - WINDOW_HEIGHT;
    let travel = |speed: f32| {
        move |frame: usize| {
            let distance = speed * frame as f32 * FRAME.as_secs_f32();
            let top = if speed >= 0.0 {
                distance
            } else {
                height + distance
            };
            (
                Camera {
                    top: top.rem_euclid(height.max(1.0)),
                    scale,
                },
                speed,
            )
        }
    };
    session.settle();
    session
        .play(600, travel(3000.0))
        .report("reading, 3000 px/s");
    session
        .play(600, travel(15_000.0))
        .report("flick, 15000 px/s");
    session
        .play(600, travel(-15_000.0))
        .report("flick back, 15000 px/s");
    let rush = height / 5.0;
    session
        .play(600, travel(rush))
        .report(&format!("whole document in 5 s, {rush:.0} px/s"));

    let page_count = session.layout.sizes.len();
    let landings: Vec<_> = (1..40)
        .map(|index| {
            let page = index * 7919 % page_count;
            let top = session.layout.top_of(page, scale).min(height.max(0.0));
            let times = session.time_until_complete(Camera { top, scale });
            thread::sleep(Duration::from_millis(60));
            times
        })
        .collect();
    println!(
        "{:<34} sharp median {:.1} ms, max {:.1} ms  glass median {:.1} ms",
        "jumps to far pages",
        median(landings.iter().map(|times| times.0).collect()),
        landings
            .iter()
            .map(|times| times.0.as_secs_f64() * 1000.0)
            .fold(0.0, f64::max),
        median(landings.iter().map(|times| times.1).collect()),
    );

    let middle = page_count / 2;
    let zoomed = |frame: usize, frames: usize| {
        let progress = frame as f32 / frames as f32;
        let scale = scale * 2.0_f32.powf(progress * 3.0 - 1.0);
        let top = session.layout.top_of(middle, scale) + 300.0 * scale;
        Camera { top, scale }
    };
    session.settle();
    session
        .play(240, |frame| (zoomed(frame, 240), 0.0))
        .report("zooming 0.5x to 4x in 2 s");
    let (sharp, glass) = session.time_until_complete(zoomed(239, 240));
    println!("after the zoom stopped             sharp {sharp:.1?}  glass {glass:.1?}");
    session
        .play(240, |frame| (zoomed(239 - frame, 240), 0.0))
        .report("zooming back");

    let resting = Camera {
        top: session.layout.top_of(middle, scale),
        scale,
    };
    let deep = Camera {
        top: session.layout.top_of(middle, 64.0) + 20_000.0,
        scale: 64.0,
    };
    session.time_until_complete(resting);
    let (sharp, glass) = session.time_until_complete(deep);
    println!("zoom to 6400%                      sharp {sharp:.1?}  glass {glass:.1?}");
    session.time_until_complete(resting);
    session.settle();
    session.renderer.set_colors(Some(ReadingColors::DARK));
    let (sharp, glass) = session.time_until_complete(resting);
    println!("switch to dark                     sharp {sharp:.1?}  glass {glass:.1?}");

    session.renderer.set_colors(None);
    session.time_until_complete(resting);
    session.settle();
    let mut bytes = session.renderer.document().pdf().data().as_ref().to_vec();
    let mut edits = Vec::new();
    for _ in 0..20 {
        bytes.extend_from_slice(b"\n% edited\n");
        let document = Document::from_bytes(bytes.clone(), None)?;
        let changed: Vec<usize> = session
            .layout
            .view(resting, 1.0)
            .visible
            .iter()
            .map(|area| area.page)
            .collect();
        let began = Instant::now();
        session.renderer.replace_document(document, &changed);
        session.time_until_complete(resting);
        edits.push(began.elapsed());
        thread::sleep(Duration::from_millis(100));
    }
    println!(
        "edit until visible with glass      median {:.1} ms",
        median(edits)
    );
    println!(
        "picture memory in use {} MB",
        session.renderer.memory_used() / 1_000_000
    );
    Ok(())
}
