use gpui::profiler::FrameDurationSnapshot;
use gpui::{
    App, Entity, Keystroke, Modifiers, PlatformInput, Point, ScrollDelta, ScrollEvent,
    ScrollSource, TouchPhase, Window, point, px,
};
use recto::Recto;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

const SCROLLED_PIXELS: f32 = 40.0;
const NANOSECONDS_PER_MILLISECOND: f64 = 1e6;
const LATE_FROM: u64 = 12_500_000;
const IDLE_FROM: u64 = 60_000_000;

struct Phase {
    name: &'static str,
    frames: usize,
    keys: &'static [(usize, &'static str)],
    scroll: f32,
}

const fn pressing(
    name: &'static str,
    frames: usize,
    keys: &'static [(usize, &'static str)],
) -> Phase {
    Phase {
        name,
        frames,
        keys,
        scroll: 0.0,
    }
}

const fn scrolling(name: &'static str, frames: usize, scroll: f32) -> Phase {
    Phase {
        name,
        frames,
        keys: &[],
        scroll,
    }
}

const HELD_FOR: usize = 40;

const HELD_KEY: [(usize, &str); HELD_FOR + 6] = {
    let mut keys = [(0, "f9"); HELD_FOR + 6];
    keys[1] = (60, "ctrl-f");
    keys[2] = (90, "a");
    keys[3] = (94, "n");
    keys[4] = (98, "d");
    let mut at = 0;
    while at < HELD_FOR {
        keys[5 + at] = (200 + at * 4, "f3");
        at += 1;
    }
    keys[HELD_FOR + 5] = (480, "escape");
    keys
};

const PHASES: [Phase; 26] = [
    pressing("resting", 60, &[]),
    Phase {
        name: "scrolling down",
        frames: 600,
        keys: &[],
        scroll: SCROLLED_PIXELS,
    },
    Phase {
        name: "scrolling up fast",
        frames: 200,
        keys: &[],
        scroll: -SCROLLED_PIXELS * 4.0,
    },
    pressing(
        "zooming in and out",
        400,
        &[
            (0, "ctrl-+"),
            (40, "ctrl-+"),
            (80, "ctrl-+"),
            (200, "ctrl--"),
            (240, "ctrl--"),
            (280, "ctrl--"),
        ],
    ),
    pressing(
        "search opens and closes",
        200,
        &[(0, "ctrl-f"), (100, "escape")],
    ),
    pressing(
        "palette opens and closes",
        200,
        &[(0, "ctrl-e"), (100, "escape")],
    ),
    pressing(
        "palette interrupted",
        160,
        &[
            (0, "ctrl-e"),
            (14, "ctrl-e"),
            (28, "ctrl-e"),
            (42, "ctrl-e"),
        ],
    ),
    pressing("sidebar opens and closes", 200, &[(0, "f9"), (100, "f9")]),
    pressing("tabs change", 200, &[(0, "ctrl-tab"), (100, "ctrl-tab")]),
    pressing(
        "pages turn",
        300,
        &[(0, "right"), (100, "right"), (200, "left")],
    ),
    pressing("far jump", 200, &[(0, "end"), (100, "home")]),
    pressing(
        "layouts change",
        400,
        &[
            (0, "ctrl-6"),
            (100, "ctrl-5"),
            (200, "ctrl-7"),
            (300, "ctrl-6"),
        ],
    ),
    scrolling("scrolling two pages", 600, SCROLLED_PIXELS),
    pressing("one page", 120, &[(0, "ctrl-5")]),
    pressing(
        "single pages turn",
        300,
        &[(0, "right"), (80, "right"), (160, "right"), (240, "left")],
    ),
    pressing("continuous again", 120, &[(0, "ctrl-4")]),
    pressing("the view turns", 200, &[(0, "ctrl-r"), (100, "ctrl-r")]),
    pressing("the view turns on", 120, &[(0, "ctrl-r")]),
    scrolling("scrolling turned pages", 600, SCROLLED_PIXELS),
    pressing("the view turns back", 120, &[(0, "ctrl-r")]),
    pressing(
        "settings open and close",
        240,
        &[(0, "ctrl-,"), (120, "ctrl-,")],
    ),
    pressing(
        "settings a second time",
        240,
        &[(0, "ctrl-,"), (120, "ctrl-,")],
    ),
    pressing(
        "presentation",
        400,
        &[
            (0, "f5"),
            (160, "pagedown"),
            (200, "pagedown"),
            (240, "pageup"),
            (280, "escape"),
        ],
    ),
    pressing("hits with a held key", 520, &HELD_KEY),
    pressing(
        "pages beside the sidebar",
        500,
        &[
            (0, "right"),
            (80, "right"),
            (100, "right"),
            (120, "left"),
            (200, "end"),
            (300, "home"),
        ],
    ),
    scrolling("scrolling beside it", 600, SCROLLED_PIXELS),
];

struct Run {
    started: Instant,
    phases: usize,
    phase: usize,
    frame: usize,
    before: Option<FrameDurationSnapshot>,
    unsharp: usize,
}

fn milliseconds(from: Instant) -> f64 {
    from.elapsed().as_secs_f64() * 1e3
}

fn main() {
    recto_render::initialize_for(recto::DUTIES);
    recto_ocr::initialize();
    let started = Instant::now();
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    recto::launch_in(Some(trial_folders()), paths, move |recto, window, _| {
        println!("window created {:.0} ms", milliseconds(started));
        let phases = std::env::var("RECTO_PHASES").ok();
        let run = Rc::new(RefCell::new(Run {
            started,
            phases: phases
                .and_then(|count| count.parse().ok())
                .unwrap_or(PHASES.len()),
            phase: 0,
            frame: 0,
            before: None,
            unsharp: 0,
        }));
        wait_for_page(recto.clone(), run, window);
    });
}

fn wait_for_page(recto: Entity<Recto>, run: Rc<RefCell<Run>>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        if recto.read(cx).is_fully_drawn() {
            let time = milliseconds(run.borrow().started);
            println!("first page on screen {time:.0} ms");
            if std::env::var_os("RECTO_ONLY_START").is_some() {
                cx.quit();
                return;
            }
            play(recto, run, window);
        } else {
            window.refresh();
            wait_for_page(recto, run, window);
        }
    });
}

fn play(recto: Entity<Recto>, run: Rc<RefCell<Run>>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        let mut state = run.borrow_mut();
        let Some(phase) = PHASES
            .get(state.phase)
            .filter(|_| state.phase < state.phases)
        else {
            cx.quit();
            return;
        };
        if state.before.is_none() {
            state.before = Some(window.frame_duration_snapshot());
        }
        state.unsharp += usize::from(!recto.read(cx).is_fully_drawn());
        let frame = state.frame;
        state.frame += 1;
        if frame >= phase.frames {
            let read = recto.read(cx).recognition_progress();
            let read = read.map_or(0, |progress| progress.read);
            report(phase, &state, &window.frame_duration_snapshot(), read);
            state.phase += 1;
            state.frame = 0;
            state.unsharp = 0;
            state.before = None;
        }
        drop(state);
        if frame < phase.frames {
            act(phase, frame, window, cx);
        }
        play(recto, run, window);
    });
}

fn act(phase: &Phase, frame: usize, window: &mut Window, cx: &mut App) {
    let os = cx.platform_info().os;
    for (at, key) in phase.keys {
        if *at == frame
            && let Ok(keystroke) = Keystroke::parse_with_os(key, os)
        {
            window.dispatch_keystroke(keystroke, cx);
        }
    }
    if phase.scroll != 0.0 {
        let position: Point<_> = point(px(640.0), px(400.0));
        let distance = ScrollDelta::Pixels(point(px(0.0), px(-phase.scroll)));
        window.dispatch_event(
            PlatformInput::Scroll(ScrollEvent {
                position,
                delta: distance,
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
                source: ScrollSource::Pointer,
            }),
            cx,
        );
    }
}

fn report(phase: &Phase, run: &Run, after: &FrameDurationSnapshot, read: usize) {
    let Some(before) = &run.before else {
        return;
    };
    let mut drawing = after.draw_duration_histogram.clone();
    let mut intervals = after.present_interval_histogram.clone();
    let subtracted = drawing.subtract(&before.draw_duration_histogram).is_ok()
        && intervals
            .subtract(&before.present_interval_histogram)
            .is_ok();
    if !subtracted {
        return;
    }
    let late = intervals.count_between(LATE_FROM, IDLE_FROM);
    let time = |nanoseconds: u64| nanoseconds as f64 / NANOSECONDS_PER_MILLISECOND;
    println!(
        "{:<26} frames {:>4} | draw median {:>5.2} p99 {:>5.2} longest {:>5.2} | interval median {:>5.2} p95 {:>5.2} late {:>2} | not sharp {} | recognized {read}",
        phase.name,
        drawing.len(),
        time(drawing.value_at_quantile(0.5)),
        time(drawing.value_at_quantile(0.99)),
        time(drawing.value_at_quantile(1.0)),
        time(intervals.value_at_quantile(0.5)),
        time(intervals.value_at_quantile(0.95)),
        late,
        run.unsharp,
    );
}

fn trial_folders() -> recto::Folders {
    let own = std::env::var_os("RECTO_HOME").map(PathBuf::from);
    let folder = own.unwrap_or_else(|| {
        std::env::temp_dir().join(format!("recto-measure-{}", std::process::id()))
    });
    recto::Folders::inside(&folder)
}
