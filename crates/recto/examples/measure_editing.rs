use gpui::profiler::FrameDurationSnapshot;
use gpui::{
    App, Entity, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, Point, ScrollDelta, ScrollEvent, Window, point, px,
};
use recto::Recto;
use recto::recto_edit::{
    Alignment, AnnotationContent, Color, EditSession, FontFamily, MarkupStyle, NewAnnotation,
    TextBox,
};
use recto_document::{Document, PagePoint, PageRect};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

const NANOSECONDS_PER_MILLISECOND: f64 = 1e6;
const LATE_FROM: u64 = 12_500_000;
const IDLE_FROM: u64 = 60_000_000;
const MOST_WAITING: usize = 600;
const TEXT_PAGE: usize = 12;

#[derive(Debug)]
enum Step {
    Phase(&'static str),
    Keys(&'static str),
    Press(f32, f32),
    Move(f32, f32),
    Release(f32, f32),
    Scroll(f32),
    Frames(usize),
    WaitForPage,
}

struct Run {
    steps: std::vec::IntoIter<Step>,
    phase: Option<(&'static str, FrameDurationSnapshot)>,
    handling: Vec<f64>,
    waiting: usize,
    resting: usize,
    since: Instant,
    opened: Instant,
    slow: Option<SlowFrames>,
}

struct SlowFrames {
    from: f64,
    before: FrameDurationSnapshot,
    last_step: String,
    frames_since: usize,
}

fn milliseconds(from: Instant) -> f64 {
    from.elapsed().as_secs_f64() * 1e3
}

fn drawn(steps: &mut Vec<Step>, name: &'static str) {
    steps.push(Step::Phase(name));
    for stroke in 0..6 {
        let (left, top) = (420.0 + stroke as f32 * 24.0, 260.0 + stroke as f32 * 30.0);
        steps.push(Step::Press(left, top));
        for index in 1..=110 {
            let angle = index as f32 * 0.24;
            steps.push(Step::Move(
                left + index as f32 * 2.6,
                top + angle.sin() * 26.0,
            ));
        }
        steps.push(Step::Release(left + 286.0, top));
        steps.push(Step::Frames(6));
    }
}

fn script(kind: &str) -> Vec<Step> {
    let mut steps = vec![Step::Frames(60)];
    if matches!(kind, "draw" | "mark" | "move") {
        for _ in 0..TEXT_PAGE {
            steps.extend([Step::Keys("right"), Step::Frames(20)]);
        }
        steps.push(Step::Frames(80));
    }
    match kind {
        "draw" => {
            steps.extend([Step::Keys("d"), Step::Frames(80)]);
            drawn(&mut steps, "drawing six strokes");
            steps.push(Step::Frames(30));
            for index in 0..5 {
                let y = 300.0 + index as f32 * 40.0;
                steps.extend([Step::Press(450.0, y), Step::Move(520.0, y + 20.0)]);
                steps.push(Step::Release(600.0, y));
                steps.push(Step::WaitForPage);
                steps.push(Step::Frames(20));
            }
            steps.extend([
                Step::Phase("one very long stroke"),
                Step::Press(420.0, 300.0),
            ]);
            for index in 1..=1200 {
                let angle = index as f32 * 0.09;
                steps.push(Step::Move(
                    640.0 + angle.cos() * (80.0 + index as f32 * 0.1),
                    420.0 + angle.sin() * (60.0 + index as f32 * 0.12),
                ));
            }
            steps.extend([Step::Release(640.0, 420.0), Step::Frames(10)]);
        }
        "mark" => {
            steps.extend([
                Step::Keys("h"),
                Step::Frames(80),
                Step::Phase("marking text"),
            ]);
            for index in 0..6 {
                let y = 250.0 + index as f32 * 60.0;
                steps.push(Step::Press(400.0, y));
                for step in 1..=60 {
                    steps.push(Step::Move(400.0 + step as f32 * 7.0, y + step as f32 * 0.5));
                }
                steps.push(Step::Release(820.0, y + 30.0));
                steps.push(Step::WaitForPage);
                steps.push(Step::Frames(20));
            }
        }
        "move" => {
            steps.extend([Step::Keys("d"), Step::Frames(80)]);
            drawn(&mut steps, "drawing first");
            steps.extend([Step::Keys("escape"), Step::Keys("escape"), Step::Frames(80)]);
            steps.extend([Step::Press(420.0, 260.0), Step::Release(420.0, 260.0)]);
            steps.extend([Step::Frames(60), Step::Phase("dragging a drawing")]);
            steps.push(Step::Press(500.0, 330.0));
            for index in 1..=300 {
                let angle = index as f32 * 0.05;
                steps.push(Step::Move(
                    500.0 + angle.sin() * 90.0,
                    330.0 + index as f32 * 0.5,
                ));
            }
            steps.extend([Step::Release(500.0, 480.0), Step::Frames(40)]);
        }
        "form" => {
            steps.extend([
                Step::Keys("tab"),
                Step::Frames(40),
                Step::Phase("typing into fields"),
            ]);
            for _ in 0..12 {
                for key in ["l", "e", "n", "a", "space", "b", "e", "r", "g", "e", "r"] {
                    steps.extend([Step::Keys(key), Step::Frames(3)]);
                }
                steps.push(Step::Keys("tab"));
                steps.push(Step::Frames(20));
            }
            scrolled(&mut steps, "scrolling a large form");
        }
        "search" => {
            steps.extend([Step::Keys("ctrl-f"), Step::Frames(80)]);
            steps.push(Step::Phase("typing a search"));
            for _ in 0..5 {
                for key in ["b", "e", "r", "g", "e", "r"] {
                    steps.extend([Step::Keys(key), Step::Frames(5)]);
                }
                steps.extend([Step::Keys("ctrl-a"), Step::Frames(5)]);
            }
        }
        "save" => {
            steps.extend([Step::Keys("d"), Step::Frames(80)]);
            steps.push(Step::Phase("saving while scrolling"));
            for index in 0..10 {
                let y = 300.0 + index as f32 * 20.0;
                steps.extend([Step::Press(450.0, y), Step::Move(520.0, y + 20.0)]);
                steps.extend([Step::Release(600.0, y), Step::Keys("ctrl-s")]);
                steps.extend((0..40).map(|_| Step::Scroll(24.0)));
            }
        }
        _ => scrolled(&mut steps, "scrolling with annotations"),
    }
    steps
}

fn scrolled(steps: &mut Vec<Step>, name: &'static str) {
    steps.extend([Step::Phase(name)]);
    steps.extend((0..500).map(|_| Step::Scroll(40.0)));
    steps.push(Step::Phase("the same fast"));
    steps.extend((0..200).map(|_| Step::Scroll(-160.0)));
    steps.extend([
        Step::Phase("zooming"),
        Step::Keys("ctrl-+"),
        Step::Frames(60),
    ]);
    steps.extend([Step::Keys("ctrl-+"), Step::Frames(60), Step::Keys("ctrl--")]);
    steps.push(Step::Frames(80));
}

fn main() {
    recto_render::initialize_for(recto::DUTIES);
    recto_ocr::initialize();
    let mut arguments = std::env::args().skip(1);
    let usage = "usage: measure_editing <draw|mark|move|form|scroll|search|save|parts|samples> <file or folder>";
    let (Some(kind), Some(target)) = (arguments.next(), arguments.next()) else {
        eprintln!("{usage}");
        return;
    };
    let target = PathBuf::from(target);
    if kind == "samples" {
        let source = arguments.next().map(PathBuf::from);
        if let Err(error) = samples(&target, source.as_deref()) {
            eprintln!("{error}");
        }
        return;
    }
    if kind == "parts" {
        if let Err(error) = parts(&target) {
            eprintln!("{error}");
        }
        return;
    }
    let steps = script(&kind);
    let opened = Instant::now();
    recto::launch_in(Some(trial_folders()), [target], move |recto, window, _| {
        let run = Run {
            steps: steps.into_iter(),
            phase: None,
            handling: Vec::new(),
            waiting: 0,
            resting: 0,
            since: Instant::now(),
            opened,
            slow: std::env::var("RECTO_NAME_FRAMES_ABOVE")
                .ok()
                .and_then(|from| from.parse().ok())
                .map(|from| SlowFrames {
                    from,
                    before: window.frame_duration_snapshot(),
                    last_step: String::new(),
                    frames_since: 0,
                }),
        };
        wait_until_ready(recto.clone(), run, window);
    });
}

fn wait_until_ready(recto: Entity<Recto>, run: Run, window: &Window) {
    window.on_next_frame(move |window, cx| {
        if recto.read(cx).is_ready_to_edit() && recto.read(cx).is_fully_drawn() {
            println!("ready to edit after {:.0} ms", milliseconds(run.opened));
            play(recto, Rc::new(RefCell::new(run)), window);
        } else {
            window.refresh();
            wait_until_ready(recto, run, window);
        }
    });
}

fn play(recto: Entity<Recto>, run: Rc<RefCell<Run>>, window: &Window) {
    window.on_next_frame(move |window, cx| {
        let goes_on = advance(&recto, &mut run.borrow_mut(), window, cx);
        if goes_on {
            window.refresh();
            play(recto, run, window);
        } else {
            window.remove_window();
            std::process::exit(0);
        }
    });
}

fn name_slow_frame(slow: &mut SlowFrames, window: &Window) {
    let now = window.frame_duration_snapshot();
    let mut drawn = now.draw_duration_histogram.clone();
    if drawn.subtract(&slow.before.draw_duration_histogram).is_ok() && !drawn.is_empty() {
        let longest = drawn.value_at_quantile(1.0) as f64 / NANOSECONDS_PER_MILLISECOND;
        if longest > slow.from {
            println!(
                "  frame of {longest:.1} ms, {} frames after {}",
                slow.frames_since, slow.last_step
            );
        }
    }
    slow.before = now;
    slow.frames_since += 1;
}

fn advance(recto: &Entity<Recto>, run: &mut Run, window: &mut Window, cx: &mut App) -> bool {
    if let Some(slow) = &mut run.slow {
        name_slow_frame(slow, window);
    }
    if run.resting > 0 {
        run.resting -= 1;
        return true;
    }
    if run.waiting > 0 {
        run.waiting -= 1;
        if !recto.read(cx).is_settled_on_pages() && run.waiting > 0 {
            return true;
        }
        println!(
            "  until the finished page {:.1} ms",
            milliseconds(run.since)
        );
        run.waiting = 0;
    }
    loop {
        let Some(step) = run.steps.next() else {
            report(run, window);
            return false;
        };
        let started = Instant::now();
        if let (Some(slow), Step::Keys(_) | Step::Release(..) | Step::Phase(_)) =
            (&mut run.slow, &step)
        {
            slow.last_step = format!("{step:?}");
            slow.frames_since = 0;
        }
        match step {
            Step::Phase(name) => {
                report(run, window);
                run.phase = Some((name, window.frame_duration_snapshot()));
                continue;
            }
            Step::Frames(count) => {
                run.resting = count;
                return true;
            }
            Step::WaitForPage => {
                run.waiting = MOST_WAITING;
                return true;
            }
            Step::Keys(key) => {
                let os = cx.platform_info().os;
                if let Ok(keystroke) = Keystroke::parse_with_os(key, os) {
                    window.dispatch_keystroke(keystroke, cx);
                }
            }
            Step::Press(x, y) => send(window, cx, press(x, y)),
            Step::Move(x, y) => send(window, cx, moved(x, y)),
            Step::Release(x, y) => {
                run.since = Instant::now();
                send(window, cx, release(x, y));
            }
            Step::Scroll(distance) => send(window, cx, scroll(distance)),
        }
        run.handling.push(milliseconds(started));
        return true;
    }
}

fn send(window: &mut Window, cx: &mut App, event: PlatformInput) {
    window.dispatch_event(event, cx);
}

fn spot(x: f32, y: f32) -> Point<gpui::Pixels> {
    point(px(x), px(y))
}

fn press(x: f32, y: f32) -> PlatformInput {
    PlatformInput::MouseDown(MouseDownEvent {
        button: MouseButton::Left,
        position: spot(x, y),
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    })
}

fn moved(x: f32, y: f32) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent {
        position: spot(x, y),
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::default(),
    })
}

fn release(x: f32, y: f32) -> PlatformInput {
    PlatformInput::MouseUp(MouseUpEvent {
        button: MouseButton::Left,
        position: spot(x, y),
        modifiers: Modifiers::default(),
        click_count: 1,
    })
}

fn scroll(distance: f32) -> PlatformInput {
    PlatformInput::Scroll(ScrollEvent {
        position: spot(640.0, 400.0),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-distance))),
        ..ScrollEvent::default()
    })
}

fn report(run: &mut Run, window: &Window) {
    let mut handling = std::mem::take(&mut run.handling);
    let Some((name, before)) = run.phase.take() else {
        return;
    };
    let after = window.frame_duration_snapshot();
    let mut drawing = after.draw_duration_histogram.clone();
    let mut intervals = after.present_interval_histogram.clone();
    let is_measured = drawing.subtract(&before.draw_duration_histogram).is_ok()
        && intervals
            .subtract(&before.present_interval_histogram)
            .is_ok();
    if !is_measured || handling.is_empty() {
        return;
    }
    handling.sort_by(f64::total_cmp);
    let at = |share: f64| handling[((handling.len() - 1) as f64 * share) as usize];
    let time = |nanoseconds: u64| nanoseconds as f64 / NANOSECONDS_PER_MILLISECOND;
    println!(
        "{name:<28} frames {:>4} | event median {:>5.2} p99 {:>5.2} longest {:>5.2} | draw median {:>5.2} p99 {:>5.2} longest {:>5.2} | interval median {:>5.2} p95 {:>5.2} late {:>2}",
        drawing.len(),
        at(0.5),
        at(0.99),
        at(1.0),
        time(drawing.value_at_quantile(0.5)),
        time(drawing.value_at_quantile(0.99)),
        time(drawing.value_at_quantile(1.0)),
        time(intervals.value_at_quantile(0.5)),
        time(intervals.value_at_quantile(0.95)),
        intervals.count_between(LATE_FROM, IDLE_FROM),
    );
}

fn parts(source: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let timed = |name: &str, started: Instant| {
        println!("{name:<44} {:>8.2} ms", milliseconds(started));
    };
    for points in [300, 1200, 6000] {
        let at = |index: usize| {
            let angle = index as f32 * 0.09;
            PagePoint {
                x: 300.0 + angle.cos() * (80.0 + index as f32 * 0.02),
                y: 420.0 + angle.sin() * (60.0 + index as f32 * 0.02),
            }
        };
        let mut stroke = recto::markup::pen::Stroke::begin(at(0), 1.33);
        for index in 1..points {
            stroke.extend(at(index));
        }
        let started = Instant::now();
        let finished = stroke.finish();
        timed(&format!("finishing a stroke of {points} points"), started);
        println!("  {} points are left", finished.len());
    }
    let started = Instant::now();
    let document = Document::open(source, None)?;
    timed("opening", started);
    let mut session = EditSession::new(document.clone());
    let started = Instant::now();
    let _ = session.snapshot().document()?;
    timed("first display document", started);
    let started = Instant::now();
    let count: usize = (0..document.page_count())
        .map(|page| session.annotations(page).len())
        .sum();
    timed("reading the annotations of all pages again", started);
    println!("  {count} annotations, {} fields", session.fields().len());
    let new = NewAnnotation::new(
        0,
        AnnotationContent::Ink {
            strokes: vec![
                (0..400)
                    .map(|step| PagePoint {
                        x: 100.0 + step as f32,
                        y: 200.0 + (step as f32 * 0.2).sin() * 30.0,
                    })
                    .collect(),
            ],
            width: 2.0,
        },
    );
    let started = Instant::now();
    let _ = session.preview(&new);
    timed("preview of a drawing", started);
    let started = Instant::now();
    session.add_annotation(new)?;
    timed("adding a drawing", started);
    let started = Instant::now();
    let _ = session.annotations(0);
    let _ = session.fields();
    timed("reading page and fields after it", started);
    let started = Instant::now();
    let _ = session.snapshot().document()?;
    timed("display document after it", started);
    let started = Instant::now();
    let _ = session.snapshot().to_bytes()?;
    timed("bytes for a recovery copy", started);
    Ok(())
}

fn samples(folder: &Path, source: Option<&Path>) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join("large-form.pdf"), large_form(24, 220))?;
    if let Some(source) = source {
        let document = Document::open(source, None)?;
        let mut session = EditSession::new(document);
        for page in 0..session.snapshot().document()?.page_count().min(40) {
            for index in 0..120 {
                annotate(&mut session, page, index)?;
            }
        }
        std::fs::write(
            folder.join("many-annotations.pdf"),
            session.snapshot().to_bytes()?,
        )?;
    }
    Ok(())
}

fn annotate(
    session: &mut EditSession,
    page: usize,
    index: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let (left, top) = (
        60.0 + (index % 4) as f32 * 120.0,
        60.0 + (index / 4) as f32 * 22.0,
    );
    let area = PageRect {
        left,
        top,
        right: left + 100.0,
        bottom: top + 12.0,
    };
    let content = match index % 4 {
        0 => AnnotationContent::highlight([area]),
        1 => AnnotationContent::markup(MarkupStyle::Squiggly, [area]),
        2 => AnnotationContent::Ink {
            strokes: vec![
                (0..40)
                    .map(|step| PagePoint {
                        x: left + step as f32 * 2.4,
                        y: top + (step as f32 * 0.6).sin() * 6.0,
                    })
                    .collect(),
            ],
            width: 1.5,
        },
        _ => AnnotationContent::Text(TextBox {
            area: PageRect {
                bottom: top + 16.0,
                ..area
            },
            text: format!("Remark {index}"),
            font: FontFamily::Sans,
            size: 10.0,
            alignment: Alignment::Left,
        }),
    };
    session
        .add_annotation(NewAnnotation::new(page, content).with_color(Color::new(200, 60, 40)))?;
    Ok(())
}

fn large_form(pages: usize, fields: usize) -> Vec<u8> {
    let mut objects = vec![String::new(), String::new()];
    objects.push("<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_owned());
    let mut kids = Vec::new();
    let mut all = Vec::new();
    for page in 0..pages {
        let own = objects.len() + 1;
        kids.push(format!("{own} 0 R"));
        let widgets: Vec<String> = (0..fields)
            .map(|field| format!("{} 0 R", own + 1 + field))
            .collect();
        objects.push(format!(
            "<</Type/Page/Parent 2 0 R/Annots[{}]>>",
            widgets.join(" ")
        ));
        all.extend(widgets);
        for field in 0..fields {
            let (left, bottom) = (40 + (field % 5) * 105, 800 - (field / 5) * 17);
            objects.push(format!(
                "<</Type/Annot/Subtype/Widget/FT/Tx/T(p{page}f{field})/F 4/P {own} 0 R/Rect[{left} {bottom} {} {}]/DA(/Helv 10 Tf 0 g)/MK<</BC[0.6]>>>>",
                left + 98,
                bottom + 14
            ));
        }
    }
    objects[0] = format!(
        "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[{}]/DA(/Helv 10 Tf 0 g)/DR<</Font<</Helv 3 0 R>>>>>>>>",
        all.join(" ")
    );
    objects[1] = format!(
        "<</Type/Pages/Kids[{}]/Count {pages}/MediaBox[0 0 595 842]>>",
        kids.join(" ")
    );
    let mut file = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(file.len());
        file.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let table = file.len();
    file.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objects.len() + 1
    ));
    for offset in offsets {
        file.push_str(&format!("{offset:010} 00000 n \n"));
    }
    file.push_str(&format!(
        "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n",
        objects.len() + 1
    ));
    file.into_bytes()
}

fn trial_folders() -> recto::Folders {
    let own = std::env::var_os("RECTO_HOME").map(PathBuf::from);
    let folder = own.unwrap_or_else(|| {
        std::env::temp_dir().join(format!("recto-measure-{}", std::process::id()))
    });
    recto::Folders::inside(&folder)
}
