mod support;

use gpui::{
    Modifiers, ScrollDelta, ScrollEvent, ScrollSource, TestAppContext, TouchPhase, point, px,
};
use recto::arrangement::PageLayout;
use recto::{Control, Recto};
use std::time::Duration;
use support::{Sample, Stage};

const PAGE_PITCH: f32 = 203.0;
const LONGEST_FILM: usize = 240;

#[derive(Debug, Clone, Copy)]
struct Look {
    depth: f64,
    row: usize,
    top: f32,
}

fn look(recto: &Recto) -> Look {
    let (row, top) = recto.marked_page().expect("a marked page");
    Look {
        depth: recto.depth().expect("a document"),
        row,
        top,
    }
}

fn film(stage: &mut Stage) -> Vec<Look> {
    let mut frames = Vec::new();
    for _ in 0..LONGEST_FILM {
        stage.frame();
        frames.push(stage.read(look));
    }
    frames
}

fn shares(frames: &[Look], from: Look) -> Vec<(f64, f64)> {
    let last = *frames.last().expect("frames");
    let share = |from: f64, now: f64, to: f64| (now - from) / (to - from);
    frames
        .iter()
        .map(|now| {
            (
                share(from.depth, now.depth, last.depth),
                share(from.top.into(), now.top.into(), last.top.into()),
            )
        })
        .collect()
}

fn scroll(stage: &mut Stage, x: f32, distance: f32) {
    stage.cx.simulate_event(ScrollEvent {
        position: point(px(x), px(400.0)),
        delta: ScrollDelta::Pixels(point(px(0.0), px(-distance))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
}

fn open_book<'a>(cx: &'a mut TestAppContext, sample: &Sample) -> Stage<'a> {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[sample.file("Book.pdf")]);
    stage.keys("f9");
    stage.settle();
    stage
}

#[gpui::test]
fn a_click_moves_the_page_and_its_frame_together(cx: &mut TestAppContext) {
    let mut stage = open_book(cx, &Sample::of_pages(30));
    let before = stage.read(look);
    stage.click(Control::Thumbnail(1));
    let frames = film(&mut stage);
    assert_eq!(frames[0].row, 1);
    assert!((frames.last().expect("frames").top - before.top - PAGE_PITCH).abs() < 1.0);
    for (index, (page, frame)) in shares(&frames, before).into_iter().enumerate() {
        assert!((page - frame).abs() < 0.01, "{index}: {page} {frame}");
    }
}

#[gpui::test]
fn keys_and_hits_move_the_page_and_its_frame_together(cx: &mut TestAppContext) {
    let mut stage = open_book(cx, &Sample::of_pages(30));
    for key in ["right", "right", "left"] {
        let before = stage.read(look);
        stage.cx.simulate_keystrokes(key);
        let frames = film(&mut stage);
        for (page, frame) in shares(&frames, before) {
            assert!((page - frame).abs() < 0.01, "{key}: {page} {frame}");
        }
    }
    stage.keys("home");
    stage.settle();
    stage.keys("secondary-f");
    stage.cx.simulate_input("fox");
    stage.wait_for("all foxes", |recto| recto.hit_position() == Some((0, 30)));
    stage.settle();
    let before = stage.read(look);
    stage.cx.simulate_keystrokes("enter");
    let frames = film(&mut stage);
    assert_eq!(frames[0].row, 1);
    for (page, frame) in shares(&frames, before) {
        assert!((page - frame).abs() < 0.01, "a hit: {page} {frame}");
    }
}

#[gpui::test]
fn a_frame_from_far_away_comes_in_at_the_edge(cx: &mut TestAppContext) {
    let mut stage = open_book(cx, &Sample::of_pages(60));
    scroll(&mut stage, 100.0, PAGE_PITCH * 40.0);
    stage.settle();
    assert!(stage.read(look).top < -7000.0);
    let goal = stage
        .bounds(Control::Thumbnail(41))
        .expect("a page further down")
        .top()
        .as_f32();
    stage.click(Control::Thumbnail(41));
    let frames = film(&mut stage);
    assert_eq!(frames[0].row, 41);
    assert!(frames[0].top > -180.0 && frames[0].top < goal);
    assert!(frames[4].top > -167.0, "{:?}", frames[4]);
    assert!(frames.windows(2).all(|pair| pair[0].top <= pair[1].top));
    let last = frames.last().expect("frames");
    assert!((last.top - goal).abs() < 0.5);
    let left = |share: usize| {
        let whole = f64::from(last.top - frames[0].top);
        let page = (last.depth - frames[share].depth) / (last.depth - frames[0].depth);
        (page, f64::from(last.top - frames[share].top) / whole)
    };
    for index in 0..frames.len() {
        let (page, frame) = left(index);
        assert!((page - frame).abs() < 0.01, "{index}: {page} {frame}");
    }
}

#[gpui::test]
fn the_frame_stays_on_screen_while_the_list_flies_by(cx: &mut TestAppContext) {
    let mut stage = open_book(cx, &Sample::of_pages(200));
    for key in ["end", "home"] {
        let mut before = stage.read(look).top;
        stage.cx.simulate_keystrokes(key);
        for now in film(&mut stage) {
            assert!((now.top - before).abs() < 60.0, "{key}: {before} {now:?}");
            assert!(now.top > -10.0 && now.top < 800.0, "{key}: {now:?}");
            before = now.top;
        }
    }
}

#[gpui::test]
fn quick_clicks_never_lose_the_frame(cx: &mut TestAppContext) {
    let mut stage = open_book(cx, &Sample::of_pages(60));
    let mut before = stage.read(look).top;
    for page in [1, 2, 0, 2, 3] {
        stage.click(Control::Thumbnail(page));
        for _ in 0..10 {
            stage.frame();
            let now = stage.read(look);
            assert_eq!(now.row, page);
            assert!((now.top - before).abs() < 60.0, "{before} {now:?}");
            before = now.top;
        }
    }
    stage.settle();
    let shown = stage.bounds(Control::Thumbnail(3)).expect("page 4").top();
    assert!((stage.read(look).top - shown.as_f32()).abs() < 0.5);
    assert_eq!(stage.read(|recto| recto.page_position()), Some((3, 60)));
}

#[gpui::test]
fn a_held_key_flips_through_far_hits(cx: &mut TestAppContext) {
    let mut stage = open_book(cx, &Sample::of_pages(200).saying_on_every(20, "A lantern"));
    stage.keys("secondary-f");
    stage.cx.simulate_input("lantern");
    stage.wait_for("all lanterns", |recto| {
        recto.hit_position() == Some((0, 10))
    });
    stage.settle();
    let resting = stage.read(look);
    for step in 1..=40 {
        stage.cx.simulate_keystrokes("down");
        for _ in 0..4 {
            stage.frame();
        }
        let now = stage.read(look);
        assert_eq!(now.row, (step % 10) * 20);
        assert_eq!(
            stage.read(|recto| recto.hit_position()),
            Some((step % 10, 10))
        );
        assert!(now.top > -10.0 && now.top < 800.0, "{now:?}");
        if step > 12 && now.row > 0 {
            let page = now.row as f64 * (842.0 * 4.0 / 3.0 + 18.0);
            let away = now.depth - page - (resting.depth);
            assert!(away.abs() < 400.0, "{step}: {away}");
        }
    }
    stage.settle();
    assert_eq!(stage.read(look).row, 0);
}

#[gpui::test]
fn the_frame_follows_a_hand(cx: &mut TestAppContext) {
    let mut stage = open_book(cx, &Sample::of_pages(60));
    for _ in 0..90 {
        scroll(&mut stage, 800.0, 90.0);
        stage.frame();
        let (now, page) = stage.read(|recto| (look(recto), recto.page_position()));
        assert_eq!(Some(now.row), page.map(|page| page.0));
        assert!(now.top > -100.0 && now.top < 760.0, "{now:?}");
    }
    stage.settle();
    let now = stage.read(look);
    assert!(now.row > 5);
    let shown = stage.bounds(Control::Thumbnail(now.row)).expect("the page");
    assert!((now.top - shown.top().as_f32()).abs() < 0.5);
}

#[gpui::test]
fn the_clicked_one_of_two_pages_gets_the_frame(cx: &mut TestAppContext) {
    let mut stage = open_book(cx, &Sample::of_pages(30));
    stage.change(|recto, _, cx| recto.arrange_pages(PageLayout::Pairs, cx));
    stage.settle();
    stage.click(Control::Thumbnail(3));
    stage.settle();
    assert_eq!(stage.read(look).row, 3);
    assert_eq!(stage.read(|recto| recto.page_position()), Some((3, 30)));
    stage.keys("pagedown");
    stage.settle();
    assert_eq!(stage.read(look).row, 4);
}

#[gpui::test]
fn a_page_that_cannot_reach_the_top_keeps_the_frame(cx: &mut TestAppContext) {
    let mut stage = open_book(cx, &Sample::of_pages(8));
    for _ in 0..8 {
        stage.keys("secondary--");
        stage.settle();
    }
    stage.keys("end");
    stage.settle();
    assert_eq!(stage.read(look).row, 7);
    let bottom = stage.read(look).depth;
    stage.keys("pageup");
    stage.settle();
    assert_eq!(stage.read(look).row, 6);
    assert_eq!(stage.read(look).depth, bottom);
    scroll(&mut stage, 800.0, 500.0);
    stage.play(Duration::from_millis(500));
    assert_eq!(stage.read(look).row, 6);
    scroll(&mut stage, 800.0, -500.0);
    stage.settle();
    assert!(stage.read(look).row < 6);
}

#[gpui::test]
fn the_clicked_section_is_marked_and_stays_marked(cx: &mut TestAppContext) {
    let sections = [
        ("Beginning", 0),
        ("Harbour", 4),
        ("Lantern", 4),
        ("Keeper", 4),
        ("End", 9),
    ];
    let mut stage = open_book(cx, &Sample::of_pages(20).with_sections(&sections));
    stage.click(Control::ShowContents);
    stage.settle();
    for row in [2, 1, 3] {
        let before = stage.read(|recto| (recto.depth(), recto.marked_section()));
        stage.click(Control::Section(row));
        let marked = stage.read(Recto::marked_section).expect("a section");
        assert_eq!(marked.0, row, "{before:?}");
        stage.settle();
        assert_eq!(stage.read(|recto| recto.page_position()), Some((4, 20)));
        let top = stage.bounds(Control::Section(row)).expect("a row").top();
        let marked = stage.read(Recto::marked_section).expect("a section");
        assert_eq!(marked.0, row);
        assert!((marked.1 - top.as_f32()).abs() < 0.5);
    }
    stage.keys("end");
    stage.settle();
    assert_eq!(stage.read(Recto::marked_section).map(|at| at.0), Some(4));
}

#[gpui::test]
fn the_marked_section_is_the_one_that_is_read(cx: &mut TestAppContext) {
    let sections = [
        ("Harbour", 1, 40),
        ("Lantern", 1, 400),
        ("Keeper", 1, 700),
        ("End", 3, 0),
    ];
    let sample = Sample::of_pages(8).with_sections_on_lines(&sections);
    let mut stage = open_book(cx, &sample);
    stage.click(Control::ShowContents);
    stage.settle();
    let row = |stage: &mut Stage| stage.read(Recto::marked_section).map(|at| at.0);
    assert_eq!(row(&mut stage), None);
    stage.click(Control::Section(1));
    stage.settle();
    assert_eq!(row(&mut stage), Some(1));
    stage.click(Control::Section(0));
    stage.settle();
    assert_eq!(row(&mut stage), Some(0));
    let mut seen = vec![0];
    for _ in 0..60 {
        scroll(&mut stage, 800.0, 50.0);
        stage.play(Duration::from_millis(50));
        let marked = row(&mut stage).expect("a section");
        if seen.last() != Some(&marked) {
            seen.push(marked);
        }
    }
    assert_eq!(seen, [0, 1, 2, 3]);
}
