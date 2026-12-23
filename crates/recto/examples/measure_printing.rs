#[allow(dead_code)]
#[path = "../tests/support/office.rs"]
mod office;

use gpui::profiler::FrameDurationSnapshot;
use gpui::{Entity, Window};
use office::{PretendedOffice, two_printers};
use recto::Recto;
use recto::printing::PrintControl;
use recto::recto_print::OwnerWindow;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

const NANOSECONDS_PER_MILLISECOND: f64 = 1e6;
const LATE_FROM: u64 = 12_500_000;
const IDLE_FROM: u64 = 60_000_000;

enum Act {
    Print,
    Press(PrintControl),
}

use Act::{Press, Print};

struct Phase {
    name: &'static str,
    frames: usize,
    acts: &'static [(usize, Act)],
}

const PHASES: [Phase; 9] = [
    Phase {
        name: "resting",
        frames: 60,
        acts: &[],
    },
    Phase {
        name: "dialog opens",
        frames: 160,
        acts: &[(0, Print)],
    },
    Phase {
        name: "sheets are leafed",
        frames: 240,
        acts: &[
            (0, Press(PrintControl::NextSheet)),
            (20, Press(PrintControl::NextSheet)),
            (40, Press(PrintControl::NextSheet)),
            (120, Press(PrintControl::PreviousSheet)),
        ],
    },
    Phase {
        name: "sheets lie down and stand up",
        frames: 240,
        acts: &[
            (0, Press(PrintControl::Orientation(2))),
            (100, Press(PrintControl::Orientation(0))),
            (120, Press(PrintControl::Orientation(2))),
        ],
    },
    Phase {
        name: "both sides",
        frames: 200,
        acts: &[
            (0, Press(PrintControl::DoubleSided)),
            (100, Press(PrintControl::DoubleSided)),
        ],
    },
    Phase {
        name: "rows unfold and fold",
        frames: 240,
        acts: &[
            (0, Press(PrintControl::Pages(2))),
            (60, Press(PrintControl::FitToPaper)),
            (120, Press(PrintControl::Pages(0))),
            (160, Press(PrintControl::FitToPaper)),
        ],
    },
    Phase {
        name: "papers are listed",
        frames: 200,
        acts: &[
            (0, Press(PrintControl::Papers)),
            (100, Press(PrintControl::Back)),
        ],
    },
    Phase {
        name: "dialog closes",
        frames: 120,
        acts: &[(0, Press(PrintControl::Cancel))],
    },
    Phase {
        name: "dialog a second time",
        frames: 240,
        acts: &[(0, Print), (140, Press(PrintControl::Cancel))],
    },
];

#[derive(Default)]
struct Run {
    phase: usize,
    frame: usize,
    before: Option<FrameDurationSnapshot>,
}

fn main() {
    recto_render::initialize_for(recto::DUTIES);
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let folder = std::env::temp_dir().join(format!("recto-measure-{}", std::process::id()));
    let folders = recto::Folders::inside(&folder);
    recto::launch_in(Some(folders), paths, move |recto, window, cx| {
        let office = PretendedOffice::without_desktop_dialog(two_printers());
        office.finds_nearby(Vec::new());
        recto.update(cx, |recto, _| recto.print_with(office));
        wait_for_page(recto.clone(), window);
    });
}

fn wait_for_page(recto: Entity<Recto>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        if recto.read(cx).is_fully_drawn() {
            for _ in 0..3 {
                let start = Instant::now();
                let owner = OwnerWindow::of(window);
                println!("naming the window {:?}", start.elapsed());
                drop(owner);
            }
            play(recto, Rc::default(), window);
        } else {
            window.refresh();
            wait_for_page(recto, window);
        }
    });
}

fn play(recto: Entity<Recto>, run: Rc<RefCell<Run>>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        let mut state = run.borrow_mut();
        let Some(phase) = PHASES.get(state.phase) else {
            cx.quit();
            return;
        };
        if state.before.is_none() {
            state.before = Some(window.frame_duration_snapshot());
        }
        let frame = state.frame;
        state.frame += 1;
        if frame >= phase.frames {
            if let Some(before) = &state.before {
                report(phase.name, before, &window.frame_duration_snapshot());
            }
            *state = Run {
                phase: state.phase + 1,
                ..Run::default()
            };
        }
        drop(state);
        for (at, act) in phase.acts {
            if *at == frame {
                match act {
                    Print => {
                        let action = Box::new(recto::actions::Print);
                        window.dispatch_action(action, cx);
                    }
                    Press(control) => {
                        recto.update(cx, |recto, cx| recto.press_print(*control, window, cx));
                    }
                }
            }
        }
        window.refresh();
        play(recto, run, window);
    });
}

fn report(name: &str, before: &FrameDurationSnapshot, after: &FrameDurationSnapshot) {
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
        "{name:<30} frames {:>4} | draw median {:>5.2} p99 {:>5.2} longest {:>5.2} | interval median {:>5.2} late {late:>2}",
        drawing.len(),
        time(drawing.value_at_quantile(0.5)),
        time(drawing.value_at_quantile(0.99)),
        time(drawing.value_at_quantile(1.0)),
        time(intervals.value_at_quantile(0.5)),
    );
}
