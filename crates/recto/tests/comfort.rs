mod support;

use gpui::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};
use recto::arrangement::PageLayout;
use recto::preferences::{Appearance, Preferences};
use recto::{Control, Page, remember_in};
use recto_i18n::Language;
use std::path::PathBuf;
use std::time::Duration;
use support::{Sample, Stage, encrypted, file_with};

fn own_folder() -> PathBuf {
    let file = file_with("marker", b"");
    file.parent().map(PathBuf::from).unwrap_or_default()
}

fn remember(stage: &mut Stage, folder: &std::path::Path) {
    stage.cx.update(|_, cx| remember_in(folder, cx));
    stage.settle();
}

fn wheel(stage: &mut Stage, lines: f32) {
    stage.cx.simulate_event(ScrollEvent {
        position: point(px(640.0), px(400.0)),
        delta: ScrollDelta::Lines(point(0.0, -lines)),
        ..ScrollEvent::default()
    });
}

#[gpui::test]
fn the_scroll_mark_appears_only_when_it_helps(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(50).file("Fifty.pdf")]);
    let shown = |stage: &mut Stage| stage.read(|recto| recto.scroll_mark_opacity());
    assert_eq!(shown(&mut stage), 0.0);
    wheel(&mut stage, 3.0);
    stage.play(Duration::from_millis(600));
    assert_eq!(shown(&mut stage), 1.0);
    stage.play(Duration::from_millis(3500));
    assert_eq!(shown(&mut stage), 0.0);
    stage
        .cx
        .simulate_mouse_move(point(px(1275.0), px(300.0)), None, Modifiers::default());
    stage.play(Duration::from_millis(600));
    assert_eq!(shown(&mut stage), 1.0);
}

#[gpui::test]
fn the_scroll_mark_leads_anywhere(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(500).file("Long.pdf")]);
    stage
        .cx
        .simulate_mouse_move(point(px(1275.0), px(100.0)), None, Modifiers::default());
    stage.settle();
    stage.drag((1275.0, 100.0), (1275.0, 400.0));
    stage.settle();
    let page = stage.read(|recto| recto.page_position()).map(|at| at.0);
    assert!(
        page.is_some_and(|page| (235..265).contains(&page)),
        "{page:?}"
    );
    stage.drag((1275.0, 400.0), (1275.0, 3000.0));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((499, 500)));
}
