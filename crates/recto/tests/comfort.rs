mod support;

use gpui::{
    AppContext, Context, Modifiers, MouseButton, MouseExitEvent, MouseMoveEvent, ScrollDelta,
    ScrollEvent, TestAppContext, Tiling, Window, WindowButton, WindowOptions, point, px, size,
};
use recto::arrangement::PageLayout;
use recto::chrome::TabId;
use recto::preferences::{Appearance, Preferences};
use recto::{Control, Page, Recto, SideView, WindowFrame, remember_in, remembered_session};
use recto_i18n::{Language, Texts};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::frames::{FRAME_OF_THE_DESKTOP, LeftToTheSystem, every_frame, frame_with};
use support::{Sample, Stage, encrypted, file_with};

fn own_folder() -> PathBuf {
    let file = file_with("marker", b"");
    file.parent().map(PathBuf::from).unwrap_or_default()
}

fn remember(stage: &mut Stage, folder: &Path) {
    let folder = folder.to_owned();
    stage.cx.update(|_, cx| remember_in(&folder, cx));
    stage.settle();
}

fn stored(folder: &Path, name: &str) -> String {
    fs::read_to_string(folder.join(name)).unwrap_or_default()
}

fn wait_until_written(stage: &mut Stage) {
    for _ in 0..4 {
        stage.play(Duration::from_millis(700));
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn wheel(stage: &mut Stage, lines: f32) {
    stage.cx.simulate_event(ScrollEvent {
        position: point(px(640.0), px(400.0)),
        delta: ScrollDelta::Lines(point(0.0, -lines)),
        ..ScrollEvent::default()
    });
}

fn page(stage: &mut Stage) -> usize {
    stage
        .read(|recto| recto.page_position())
        .map_or(usize::MAX, |at| at.0)
}

fn spoken(stage: &mut Stage) -> String {
    stage
        .cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap_or_default()
}

fn open_page(stage: &mut Stage, page: Page) {
    let app = stage.app.clone();
    stage.cx.update(|window, cx| {
        app.update(cx, |recto, cx| recto.toggle_panel(page, window, cx));
    });
    stage.settle();
}

fn frames_with(stage: &mut Stage, text: &str, instead: &str) -> usize {
    let mut frames = 0;
    loop {
        let tree = spoken(stage);
        assert!(!tree.contains(instead), "{instead} after {frames} frames");
        if !tree.contains(text) {
            return frames;
        }
        frames += 1;
        stage.frame();
    }
}

#[gpui::test]
fn the_number_of_hits_stays_while_the_search_fades(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.cx.simulate_accessibility_activation();
    stage.show(&[Sample::of_pages(3).file("Hits.pdf")]);
    stage.keys("secondary-f");
    stage.cx.simulate_input("dog");
    stage.wait_for("the hits", |recto| recto.hit_position() == Some((0, 3)));
    stage.settle();
    stage.click(Control::NextHit);
    stage.settle();
    stage.keys("escape");
    assert!(frames_with(&mut stage, "\"2 of 3\"", "\"0 of 0\"") > 5);
}

#[gpui::test]
fn the_page_number_stays_while_the_last_tab_closes(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(120).file("Closing.pdf")]);
    stage.keys("end");
    stage.settle();
    let shown = |stage: &mut Stage| {
        stage
            .bounds(Control::PageNumber)
            .map(|area| area.size.width)
    };
    let before = shown(&mut stage).expect("a page number");
    stage.keys("secondary-w");
    let mut frames = 0;
    while let Some(width) = shown(&mut stage) {
        assert_eq!(width, before);
        frames += 1;
        stage.frame();
    }
    assert!(frames > 5, "{frames} frames");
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
    stage.play(Duration::from_millis(3600));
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
    let middle = page(&mut stage);
    assert!((235..265).contains(&middle), "{middle}");
    stage.drag((1275.0, 400.0), (1275.0, 3000.0));
    stage.settle();
    assert_eq!(page(&mut stage), 499);
    stage.keys("secondary-5");
    stage.settle();
    stage.drag((1275.0, 790.0), (1275.0, 8.0));
    stage.settle();
    assert_eq!(page(&mut stage), 0);
}

#[gpui::test]
fn the_language_changes_at_once(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.cx.simulate_accessibility_activation();
    stage.show(&[Sample::of_pages(2).file("One.pdf")]);
    stage.keys("secondary-,");
    stage.settle();
    assert!(spoken(&mut stage).contains("Reduce motion"));
    stage.click(Control::Entry(0));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.panel_page()), Some(Page::Language));
    stage.click(Control::Entry(2));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.panel_page()), Some(Page::Settings));
    let tree = spoken(&mut stage);
    assert!(tree.contains("Bewegung reduzieren") && tree.contains("Suchen"));
    assert_eq!(
        stage.read(|recto| recto.preferences().language),
        Some(Language::De)
    );
}

#[gpui::test]
fn settings_work_with_mouse_and_keyboard(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.keys("secondary-,");
    stage.settle();
    stage.click(Control::Segment(1, 2));
    stage.settle();
    let appearance = |stage: &mut Stage| stage.read(|recto| recto.preferences().appearance);
    assert_eq!(appearance(&mut stage), Appearance::Dark);
    assert_eq!(stage.read(|recto| recto.chrome().dark.value()), 1.0);
    let frost = |stage: &mut Stage| stage.read(|recto| recto.preferences().frost);
    let before = frost(&mut stage);
    let slider = stage.bounds(Control::Entry(3)).expect("the glass slider");
    let y = slider.center().y.as_f32();
    let right = slider.right().as_f32();
    stage.drag((right - 110.0, y), (right - 400.0, y));
    stage.settle();
    assert!(frost(&mut stage) < before && frost(&mut stage) >= 0.2);
    let after = frost(&mut stage);
    for _ in 0..4 {
        stage.keys("down");
    }
    stage.keys("right");
    stage.settle();
    assert!(frost(&mut stage) > after);
    stage.keys("up");
    stage.keys("space");
    assert!(!stage.read(|recto| recto.preferences().dark_pages));
    stage.keys("up");
    stage.keys("left");
    assert_eq!(appearance(&mut stage), Appearance::Light);
    for _ in 0..7 {
        stage.keys("tab");
    }
    stage.cx.simulate_input("Ada L");
    stage.settle();
    let author = stage.read(|recto| recto.preferences().author.clone());
    assert_eq!(author.as_ref(), "Ada L");
    stage.keys("tab");
    stage.keys("space");
    assert!(!stage.read(|recto| recto.preferences().recognizes));
    stage.keys("tab");
    stage.keys("tab");
    stage.keys("enter");
    stage.settle();
    assert_eq!(
        stage.read(|recto| recto.preferences().clone()),
        Preferences::default()
    );
    stage.keys("escape");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.panel_page()), None);
}

#[gpui::test]
fn settings_are_kept_and_a_damaged_file_does_no_harm(cx: &mut TestAppContext) {
    let folder = own_folder();
    fs::write(folder.join("settings.json"), "{\"glass\": 0.5, \"appea").expect("a damaged file");
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    assert_eq!(
        stage.read(|recto| recto.preferences().clone()),
        Preferences::default()
    );
    stage.keys("secondary-,");
    stage.settle();
    stage.click(Control::Segment(1, 2));
    wait_until_written(&mut stage);
    assert!(stored(&folder, "settings.json").contains("dark"));
    assert!(stored(&folder, "settings.damaged.json").contains("appea"));
    fs::write(
        folder.join("settings.json"),
        "{\"appearance\": \"dark\", \"glass\": 0.4, \"later\": [1]}",
    )
    .expect("a change by another window");
    stage.click(Control::Entry(8));
    wait_until_written(&mut stage);
    let whole = stored(&folder, "settings.json");
    assert!(whole.contains("later") && whole.contains("reopen-documents"));
    assert_eq!(stage.read(|recto| recto.preferences().frost), 0.4);
}

#[gpui::test]
fn a_document_opens_where_it_was_left(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    let path = Sample::of_pages(30).file("Book.pdf");
    stage.show(std::slice::from_ref(&path));
    stage.keys("secondary-6");
    stage.keys("secondary-+");
    stage.settle();
    for _ in 0..5 {
        stage.keys("pagedown");
    }
    wheel(&mut stage, 2.0);
    stage.settle();
    let left = stage.read(|recto| (recto.depth(), recto.zoom(), recto.page_layout()));
    assert_eq!(page(&mut stage), 10);
    stage.keys("secondary-w");
    stage.settle();
    stage.show(std::slice::from_ref(&path));
    let again = stage.read(|recto| (recto.depth(), recto.zoom(), recto.page_layout()));
    let close = |one: Option<f64>, other: Option<f64>| {
        (one.unwrap_or_default() - other.unwrap_or(f64::MAX)).abs() < 0.2
    };
    assert!(
        close(left.0, again.0) && close(left.1, again.1),
        "{left:?} {again:?}"
    );
    assert_eq!(again.2, Some(PageLayout::Pairs));
    stage.keys("secondary-w");
    fs::write(&path, Sample::of_pages(4).bytes()).expect("a shorter version");
    stage.show(std::slice::from_ref(&path));
    assert_eq!(stage.read(|recto| recto.page_position()), Some((2, 4)));
    wait_until_written(&mut stage);
    let history = stored(&folder, "history.json");
    assert!(history.contains("Book.pdf") && !history.contains("quick brown"));
}

#[gpui::test]
fn a_protected_document_leaves_no_trace(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    stage.show(&[Sample::of_pages(2).file("Open.pdf"), encrypted()]);
    stage.cx.simulate_input("secret");
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((0, 1)));
    stage.keys("secondary-w");
    wait_until_written(&mut stage);
    let history = stored(&folder, "history.json");
    assert!(history.contains("Open.pdf"));
    assert!(!history.to_lowercase().contains("secret"), "{history}");
}

#[gpui::test]
fn recent_documents_can_be_opened_forgotten_and_cleared(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    let files = ["One.pdf", "Two.pdf", "Three.pdf"].map(|name| Sample::of_pages(2).file(name));
    stage.show(&files);
    for _ in 0..3 {
        stage.keys("secondary-w");
        stage.settle();
    }
    assert!(stage.bounds(Control::RecentDocument(2)).is_some());
    let folder_of_newest = files[2].parent().expect("a folder");
    let elsewhere = folder_of_newest.with_extension("unplugged");
    fs::rename(folder_of_newest, &elsewhere).expect("the drive is unplugged");
    stage.click(Control::RecentDocument(0));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["Three"]);
    stage.keys("secondary-w");
    stage.settle();
    assert!(stage.bounds(Control::RecentDocument(2)).is_some());
    fs::rename(&elsewhere, folder_of_newest).expect("the drive is back");
    fs::write(folder_of_newest.join("Neighbour.pdf"), "").expect("a neighbour");
    fs::remove_file(&files[2]).expect("the newest file disappears");
    stage.click(Control::RecentDocument(0));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), None);
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["Three"]);
    stage.keys("secondary-w");
    stage.settle();
    assert!(stage.bounds(Control::RecentDocument(2)).is_none());
    stage.click(Control::RecentDocument(1));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["One"]);
    open_page(&mut stage, Page::Recent);
    stage.keys("up");
    stage.keys("enter");
    stage.keys("escape");
    stage.keys("secondary-w");
    wait_until_written(&mut stage);
    assert!(stage.bounds(Control::RecentDocument(0)).is_none());
    assert!(!stored(&folder, "history.json").contains(".pdf"));
}

#[gpui::test]
fn the_last_documents_wait_until_they_are_needed(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    stage.show(&[
        Sample::of_pages(3).file("One.pdf"),
        Sample::of_pages(4).file("Two.pdf"),
        file_with("Broken.pdf", b"%PDF-1.7"),
    ]);
    stage.click(Control::Tab(TabId(2)));
    wait_until_written(&mut stage);
    let session = remembered_session(&folder);
    let names: Vec<_> = session
        .paths
        .iter()
        .filter_map(|path| path.file_name()?.to_str())
        .collect();
    assert_eq!((names, session.current), (vec!["One.pdf", "Two.pdf"], 1));
    let mut later = stage.cx.cx.new_app();
    let mut later = Stage::open(&mut later, 1280.0, 800.0);
    let app = later.app.clone();
    later
        .cx
        .update(|_, cx| app.update(cx, |recto, cx| recto.lay_asleep(session, cx)));
    later.settle();
    assert_eq!(later.read(|recto| recto.tab_titles()), ["One", "Two"]);
    assert_eq!(later.read(|recto| recto.page_position()), None);
    later.click(Control::Tab(TabId(1)));
    later.settle();
    assert_eq!(later.read(|recto| recto.page_position()), Some((0, 3)));
}

#[gpui::test]
fn layouts_change_in_the_middle_of_a_movement(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(40).file("Forty.pdf")]);
    stage.keys("secondary-l");
    stage.cx.simulate_input("13");
    stage.keys("enter");
    stage.settle();
    for keys in [
        "secondary-6",
        "secondary-r",
        "secondary-5",
        "secondary-+",
        "secondary-7",
        "secondary-shift-r",
        "secondary-3",
        "secondary-4",
        "secondary-5",
        "pagedown",
        "secondary-6",
    ] {
        stage.keys(keys);
        stage.play(Duration::from_millis(70));
        assert!(stage.read(|recto| recto.zoom()).is_some_and(f64::is_finite));
    }
    stage.settle();
    assert_eq!(
        stage.read(|recto| recto.page_layout()),
        Some(PageLayout::Pairs)
    );
    assert_eq!(stage.read(|recto| recto.quarter_turns()), Some(0));
    assert!(
        (12..=14).contains(&page(&mut stage)),
        "{}",
        page(&mut stage)
    );
    stage.play(Duration::from_secs(4));
    std::thread::sleep(Duration::from_millis(300));
    stage.play(Duration::from_secs(1));
    let asked: usize = (0..120).map(|_| stage.frame()).sum();
    assert_eq!(asked, 0);
}

#[gpui::test]
fn text_can_be_found_and_copied_on_a_turned_page(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 1000.0);
    stage.show(&[Sample::of_pages(12).file("Fox.pdf")]);
    stage.keys("secondary-r");
    stage.settle();
    let zoom = stage.read(|recto| recto.zoom()).unwrap_or(1.0) as f32 * 4.0 / 3.0;
    let left = (1280.0 - 842.0 * zoom) / 2.0;
    let x = left + (842.0 - (842.0 - 706.0)) * zoom;
    let top = 76.0 + 72.0 * zoom;
    stage.drag((x, top - 4.0), (x, top + 260.0));
    stage.settle();
    stage.click(Control::CopySelection);
    stage.settle();
    let copied = stage
        .cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default();
    assert_eq!(copied.trim(), "The quick brown fox");
    stage.keys("secondary-5");
    stage.keys("secondary-f");
    stage.cx.simulate_input("fox");
    stage.wait_for("finding all foxes", |recto| {
        recto.hit_position() == Some((0, 12))
    });
    for _ in 0..4 {
        stage.keys("enter");
        stage.settle();
    }
    assert_eq!(page(&mut stage), 4);
}

#[gpui::test]
fn a_presentation_obeys_keys_mouse_and_remotes(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(9).file("Talk.pdf")]);
    stage.keys("secondary-+");
    stage.keys("pagedown");
    stage.settle();
    let before = stage.read(|recto| recto.zoom()).unwrap_or_default();
    stage.keys("f5");
    stage.settle();
    assert!(stage.read(|recto| recto.is_presenting()));
    assert!(stage.cx.update(|window, _| window.is_fullscreen()));
    assert!(stage.bounds(Control::Search).is_none());
    assert_eq!(page(&mut stage), 1);
    for (key, wanted) in [
        ("pagedown", 2),
        ("space", 3),
        ("right", 4),
        ("pageup", 3),
        ("end", 8),
        ("right", 8),
        ("home", 0),
        ("left", 0),
    ] {
        stage.keys(key);
        assert_eq!(page(&mut stage), wanted, "{key}");
        stage.play(Duration::from_millis(40));
    }
    let middle = point(px(640.0), px(400.0));
    stage.click_at(middle);
    stage.click_at(middle);
    assert_eq!(page(&mut stage), 2);
    stage
        .cx
        .simulate_mouse_down(middle, MouseButton::Right, Modifiers::default());
    stage
        .cx
        .simulate_mouse_up(middle, MouseButton::Right, Modifiers::default());
    assert_eq!(page(&mut stage), 1);
    wheel(&mut stage, 3.0);
    wheel(&mut stage, 3.0);
    assert_eq!(page(&mut stage), 3);
    stage.keys("b");
    stage.settle();
    assert!(stage.read(|recto| recto.is_blackened()));
    stage.keys("pagedown");
    assert!(!stage.read(|recto| recto.is_blackened()));
    assert_eq!(page(&mut stage), 3);
    for key in [
        "secondary-f",
        "secondary-e",
        "secondary-,",
        "f9",
        "secondary-+",
    ] {
        stage.keys(key);
    }
    stage.settle();
    assert!(stage.read(|recto| recto.is_presenting()));
    stage.keys("escape");
    stage.settle();
    assert!(!stage.read(|recto| recto.is_presenting()));
    assert!(!stage.cx.update(|window, _| window.is_fullscreen()));
    assert_eq!(page(&mut stage), 3);
    let after = stage.read(|recto| recto.zoom()).unwrap_or_default();
    assert!((before - after).abs() < 1e-6);
    assert_eq!(
        stage.read(|recto| recto.page_layout()),
        Some(PageLayout::Continuous)
    );
}

#[gpui::test]
fn leaving_the_full_screen_ends_the_presentation(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("Talk.pdf")]);
    stage.keys("f5");
    stage.settle();
    stage.cx.update(|window, _| {
        window.toggle_fullscreen();
        window.refresh();
    });
    stage.settle();
    assert!(!stage.read(|recto| recto.is_presenting()));
    assert!(!stage.cx.update(|window, _| window.is_fullscreen()));
}

#[gpui::test]
fn tabs_are_moved_by_hand_and_by_keys(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    let files = ["One.pdf", "Two.pdf", "Three.pdf"].map(|name| Sample::of_pages(1).file(name));
    stage.show(&files);
    let center = |stage: &mut Stage, id: u64| {
        let bounds = stage.bounds(Control::Tab(TabId(id))).expect("a tab");
        (bounds.center().x.as_f32(), bounds.center().y.as_f32())
    };
    let (from, to) = (center(&mut stage, 1), center(&mut stage, 3));
    stage.drag(from, (to.0 + 5.0, to.1));
    stage.settle();
    assert_eq!(
        stage.read(|recto| recto.tab_titles()),
        ["Two", "Three", "One"]
    );
    assert_eq!(
        stage.read(|recto| recto.current_title()).as_deref(),
        Some("One")
    );
    stage.keys("ctrl-shift-pageup");
    stage.settle();
    assert_eq!(
        stage.read(|recto| recto.tab_titles()),
        ["Two", "One", "Three"]
    );
    let (x, y) = center(&mut stage, 2);
    let spot = point(px(x), px(y));
    stage
        .cx
        .simulate_mouse_down(spot, MouseButton::Middle, Modifiers::default());
    stage
        .cx
        .simulate_mouse_up(spot, MouseButton::Middle, Modifiers::default());
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["One", "Three"]);
}

#[gpui::test]
fn window_buttons_exist_only_without_a_title_bar(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    let close = Control::Window(WindowButton::Close);
    assert_eq!(stage.bounds(close).is_some(), cfg!(windows));
    let buttons = [
        Some(WindowButton::Minimize),
        Some(WindowButton::Close),
        None,
    ];
    stage.put_into(WindowFrame::Mac);
    assert!(stage.bounds(close).is_none());
    stage.put_into(FRAME_OF_THE_DESKTOP);
    assert!(stage.bounds(close).is_none());
    stage.put_into(frame_with(buttons, Tiling::default()));
    let button = stage.bounds(close).expect("a close button");
    assert!(button.right().as_f32() < 1280.0 - 16.0);
    stage.show(&[Sample::of_pages(9).file("Nine.pdf")]);
    assert!(stage.bounds(close).is_some());
    let left = 16.0 + (1248.0 - 793.0) / 2.0 + 72.0 * 1.333;
    let line = 16.0 + 76.0 + (842.0 - 706.0) * 1.333;
    stage.drag((left - 4.0, line), (left + 260.0, line));
    stage.settle();
    stage.click(Control::CopySelection);
    stage.settle();
    let copied = stage
        .cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap_or_default();
    assert_eq!(copied.trim(), "The quick brown fox");
    stage.put_into(frame_with(buttons, Tiling::tiled()));
    assert!(stage.bounds(close).is_none());
}

#[gpui::test]
fn windows_itself_presses_the_buttons_and_moves_the_window(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.put_into(WindowFrame::Windows);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    let mut right = 0.0;
    for button in [
        WindowButton::Minimize,
        WindowButton::Maximize,
        WindowButton::Close,
    ] {
        let bounds = stage.bounds(Control::Window(button)).expect("a button");
        assert!(bounds.left().as_f32() >= right, "{button:?}");
        right = bounds.right().as_f32();
        let left = stage.click_and_see_what_is_left(bounds.center());
        assert_eq!(left, LeftToTheSystem::WHOLE_CLICK, "{button:?}");
        assert!(!stage.cx.update(|window, _| window.is_maximized()));
    }
    assert!((1240.0..1280.0).contains(&right), "{right}");
    let beside_the_controls = point(px(640.0), px(30.0));
    let left = stage.click_and_see_what_is_left(beside_the_controls);
    assert_eq!(left, LeftToTheSystem::WHOLE_CLICK);
    let tab = stage.bounds(Control::Tab(TabId(1))).expect("a tab");
    assert!(stage.click_and_see_what_is_left(tab.center()).press);
    let more = stage.bounds(Control::More).expect("a button");
    assert!(!stage.click_and_see_what_is_left(more.center()).release);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.panel_page()), Some(Page::Menu));
}

#[gpui::test]
fn dark_pages_are_offered_only_where_they_have_an_effect(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.cx.simulate_accessibility_activation();
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    open_page(&mut stage, Page::View);
    assert!(!spoken(&mut stage).contains("Dark pages"));
    stage.keys("escape");
    let app = stage.app.clone();
    stage.cx.update(|_, cx| {
        app.update(cx, |recto, cx| {
            let preferences = Preferences {
                appearance: Appearance::Dark,
                ..Preferences::default()
            };
            recto.set_preferences(preferences, cx);
        });
    });
    open_page(&mut stage, Page::View);
    assert!(spoken(&mut stage).contains("Dark pages"));
}

#[gpui::test]
fn every_page_of_the_panel_opens_everywhere(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.cx.simulate_accessibility_activation();
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    for (width, height) in [(1280.0, 800.0), (480.0, 360.0), (2400.0, 1400.0)] {
        stage.cx.simulate_resize(size(px(width), px(height)));
        for page in [
            Page::Menu,
            Page::Recent,
            Page::View,
            Page::Settings,
            Page::Language,
            Page::OpeningZoom,
            Page::OpeningLayout,
            Page::Shortcuts,
            Page::Info,
            Page::About,
            Page::Components,
            Page::Licence(7),
            Page::Licence(usize::MAX),
        ] {
            open_page(&mut stage, page);
            assert_eq!(stage.read(|recto| recto.panel_page()), Some(page));
            for key in ["down", "down", "up", "right", "left", "end"] {
                stage.keys(key);
            }
            while stage.read(|recto| recto.panel_page()).is_some() {
                stage.keys("escape");
            }
        }
    }
}

#[gpui::test]
fn the_shortcuts_fit_into_every_window(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    let in_every_language = Language::ALL.into_iter().map(|language| (language, 700.0));
    let in_german = [480.0, 660.0, 740.0, 1280.0].map(|width| (Language::De, width));
    for (language, width) in in_every_language.chain(in_german) {
        stage.change(|recto, _, cx| {
            let preferences = Preferences {
                language: Some(language),
                ..Preferences::default()
            };
            recto.set_preferences(preferences, cx);
        });
        stage.cx.simulate_resize(size(px(width), px(700.0)));
        open_page(&mut stage, Page::Shortcuts);
        let panel = stage.read(|recto| recto.panel_goal());
        assert!(
            panel.x >= 0.0 && panel.right() <= width,
            "{language:?} at {width}: {panel:?}"
        );
        stage.keys("escape");
        stage.settle();
    }
}

#[gpui::test]
fn no_line_is_lost_on_a_screen_with_a_broken_scale(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    let handle = stage.cx.update(|window, _| window.window_handle());
    for page in [Page::Menu, Page::View, Page::Settings, Page::Info] {
        let lines = [2.0, 1.0, 1.25, 1.5, 1.75].map(|scale| {
            stage.cx.simulate_window_scale_factor_change(handle, scale);
            stage.settle();
            open_page(&mut stage, page);
            let quads = stage.cx.update(|window, _| window.painted_quads());
            let count = quads
                .iter()
                .map(|quad| quad.bounds.size)
                .filter(|size| {
                    (size.height.as_f32() - 1.0).abs() < 0.01 && size.width.as_f32() > 100.0
                })
                .count();
            stage.keys("escape");
            stage.settle();
            count
        });
        assert!(lines[0] > 0, "{page:?}");
        assert_eq!(lines, [lines[0]; 5], "{page:?}");
    }
}

#[gpui::test]
fn random_comfort_never_breaks_anything(cx: &mut TestAppContext) {
    const KEYS: [&str; 34] = [
        "f5",
        "f1",
        "f11",
        "f9",
        "b",
        "secondary-,",
        "secondary-i",
        "secondary-r",
        "secondary-shift-r",
        "secondary-1",
        "secondary-2",
        "secondary-3",
        "secondary-4",
        "secondary-5",
        "secondary-6",
        "secondary-7",
        "secondary-w",
        "secondary-shift-t",
        "secondary-e",
        "secondary-f",
        "secondary-+",
        "ctrl-tab",
        "ctrl-shift-pageup",
        "ctrl-shift-pagedown",
        "up",
        "down",
        "left",
        "right",
        "pagedown",
        "space",
        "end",
        "tab",
        "enter",
        "escape",
    ];
    let folder = own_folder();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    let files = [
        Sample::of_pages(1).file("One.pdf"),
        Sample::of_pages(60)
            .with_sections(&[("A", 0), ("B", 20)])
            .file("Sixty.pdf"),
        encrypted(),
        file_with("Broken.pdf", b"%PDF-1.7"),
    ];
    stage.show(&files);
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % limit
    };
    for _ in 0..600 {
        let position = point(px(random(1280) as f32), px(random(800) as f32));
        match random(12) {
            0..6 => {
                let key = KEYS[random(KEYS.len())];
                let closes_the_window =
                    key == "secondary-w" && stage.read(|recto| recto.tab_titles().is_empty());
                if !closes_the_window {
                    stage.keys(key);
                }
            }
            6..8 => stage.click_at(position),
            8 => {
                let to = (random(1280) as f32, random(800) as f32);
                stage.drag((position.x.as_f32(), position.y.as_f32()), to);
            }
            9 => {
                let (width, height) = (300 + random(1500), 200 + random(1000));
                stage
                    .cx
                    .simulate_resize(size(px(width as f32), px(height as f32)));
            }
            10 => {
                let distance = random(900) as f32 - 450.0;
                stage.cx.simulate_event(ScrollEvent {
                    position,
                    delta: if random(2) == 0 {
                        ScrollDelta::Pixels(point(px(0.0), px(distance)))
                    } else {
                        ScrollDelta::Lines(point(0.0, distance / 80.0))
                    },
                    ..ScrollEvent::default()
                });
            }
            _ => stage.show(&[files[random(files.len())].clone()]),
        }
        stage.frame();
    }
    for _ in 0..5 {
        stage.keys("escape");
    }
    stage.play(Duration::from_secs(4));
    std::thread::sleep(Duration::from_millis(300));
    stage.play(Duration::from_secs(2));
    let asked: usize = (0..120).map(|_| stage.frame()).sum();
    assert_eq!(asked, 0);
}

fn act(stage: &mut Stage, act: impl FnOnce(&mut Recto, &mut Window, &mut Context<Recto>)) {
    let app = stage.app.clone();
    stage
        .cx
        .update(|window, cx| app.update(cx, |recto, cx| act(recto, window, cx)));
    stage.settle();
}

fn clear_the_list(stage: &mut Stage) {
    open_page(stage, Page::Recent);
    stage.keys("up");
    stage.keys("enter");
    stage.keys("escape");
    stage.settle();
}

fn move_to(stage: &mut Stage, x: f32, y: f32, pressed: Option<MouseButton>) {
    stage.cx.simulate_event(MouseMoveEvent {
        position: point(px(x), px(y)),
        pressed_button: pressed,
        modifiers: Modifiers::default(),
    });
    stage.frame();
}

fn press_at(stage: &mut Stage, x: f32, y: f32) {
    let position = point(px(x), px(y));
    stage
        .cx
        .simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
    stage.frame();
}

fn release_at(stage: &mut Stage, x: f32, y: f32) {
    let position = point(px(x), px(y));
    stage
        .cx
        .simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
    stage.settle();
}

fn middle_of(stage: &mut Stage, control: Control) -> (f32, f32) {
    let middle = stage.bounds(control).expect("a control").center();
    (middle.x.as_f32(), middle.y.as_f32())
}

#[gpui::test]
fn a_locked_document_is_not_written_while_it_waits(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    stage.show(&[Sample::of_pages(2).file("Known.pdf"), encrypted()]);
    wait_until_written(&mut stage);
    let history = stored(&folder, "history.json");
    assert!(history.contains("Known"), "{history}");
    assert!(!history.contains("Secret"), "{history}");
}

#[gpui::test]
fn a_cleared_list_stays_empty_with_two_windows(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    stage.show(&[Sample::of_pages(2).file("First.pdf")]);
    let second = stage.cx.update(|_, cx| {
        cx.open_window(WindowOptions::default(), |window, cx| {
            cx.new(|cx| Recto::new(Texts::new(Language::En), window, cx))
        })
    });
    stage.settle();
    drop(second);
    let other = stage
        .cx
        .cx
        .windows()
        .into_iter()
        .filter_map(|window| window.downcast::<Recto>())
        .next_back()
        .expect("a second window");
    for name in ["One.pdf", "Two.pdf"] {
        let file = Sample::of_pages(2).file(name);
        other
            .update(stage.cx, |recto, window, cx| recto.open(file, window, cx))
            .expect("the second window is there");
        stage.settle();
    }
    wait_until_written(&mut stage);
    let history = stored(&folder, "history.json");
    assert!(history.contains("First") && history.contains("Two"));
    clear_the_list(&mut stage);
    other
        .update(stage.cx, |recto, window, cx| {
            recto.activate(TabId(1), window, cx);
        })
        .expect("the second window is there");
    stage.settle();
    wait_until_written(&mut stage);
    let history = stored(&folder, "history.json");
    assert!(!history.contains(".pdf"), "{history}");
}

#[cfg(unix)]
#[gpui::test]
fn clearing_is_made_up_for_after_a_failed_write(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let folder = own_folder();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    stage.show(&[Sample::of_pages(2).file("Known.pdf")]);
    wait_until_written(&mut stage);
    assert!(stored(&folder, "history.json").contains("Known"));
    let allow = |mode| {
        fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).expect("the own folder");
    };
    allow(0o500);
    clear_the_list(&mut stage);
    wait_until_written(&mut stage);
    allow(0o700);
    for _ in 0..3 {
        wait_until_written(&mut stage);
    }
    let history = stored(&folder, "history.json");
    assert!(!history.contains("Known"), "{history}");
}

#[gpui::test]
fn no_copy_keeps_a_cleared_list(cx: &mut TestAppContext) {
    let folder = own_folder();
    let damaged = "{\"documents\":[{\"path\":\"/home/ada/Old.pdf\"}],\"session\":[";
    fs::write(folder.join("history.json"), damaged).expect("a damaged file");
    fs::write(folder.join("history.unfinished"), damaged).expect("a file from a crash");
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    stage.show(&[Sample::of_pages(2).file("Known.pdf")]);
    wait_until_written(&mut stage);
    clear_the_list(&mut stage);
    wait_until_written(&mut stage);
    for entry in fs::read_dir(&folder).expect("the own folder").flatten() {
        let content = fs::read_to_string(entry.path()).unwrap_or_default();
        assert!(!content.contains(".pdf\""), "{:?}", entry.path());
    }
}

#[gpui::test]
fn a_setting_changed_back_during_the_write_stays_changed(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    remember(&mut stage, &folder);
    let set = |stage: &mut Stage, reopens: bool| {
        let app = stage.app.clone();
        stage.cx.update(|_, cx| {
            app.update(cx, |recto, cx| {
                let preferences = Preferences {
                    reopens,
                    ..recto.preferences().clone()
                };
                recto.set_preferences(preferences, cx);
            });
        });
    };
    set(&mut stage, true);
    let is_written = || stored(&folder, "settings.json").contains("true");
    for _ in 0..100 {
        let executor = stage.cx.executor();
        while !is_written() && executor.tick() {}
        if let Some(clock) = executor.dispatcher().as_test() {
            clock.advance_clock_to_next_timer();
        }
        if is_written() {
            break;
        }
    }
    assert!(is_written());
    set(&mut stage, false);
    wait_until_written(&mut stage);
    wait_until_written(&mut stage);
    assert!(!stage.read(|recto| recto.preferences().reopens));
    assert!(!stored(&folder, "settings.json").contains("true"));
}

#[gpui::test]
fn nothing_follows_the_pointer_without_a_button(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    let files = ["One.pdf", "Two.pdf", "Three.pdf"].map(|name| Sample::of_pages(1).file(name));
    stage.show(&files);
    let (first, last) = (
        middle_of(&mut stage, Control::Tab(TabId(1))),
        middle_of(&mut stage, Control::Tab(TabId(3))),
    );
    press_at(&mut stage, first.0, first.1);
    move_to(&mut stage, first.0 + 20.0, 400.0, None);
    move_to(&mut stage, last.0 + 5.0, 400.0, None);
    stage.settle();
    let titles = stage.read(|recto| recto.tab_titles());
    assert_eq!(titles, ["One", "Two", "Three"]);

    press_at(&mut stage, last.0, last.1);
    stage.keys("f5");
    stage.settle();
    release_at(&mut stage, last.0, last.1);
    stage.keys("escape");
    stage.settle();
    move_to(&mut stage, last.0 - 20.0, 400.0, None);
    move_to(&mut stage, first.0 - 5.0, 400.0, None);
    stage.settle();
    let titles = stage.read(|recto| recto.tab_titles());
    assert_eq!(titles, ["One", "Two", "Three"]);
}

#[gpui::test]
fn the_scroll_mark_is_let_go_in_every_case(cx: &mut TestAppContext) {
    for (height, key, back) in [
        (1400.0, "ctrl-tab", "ctrl-tab"),
        (800.0, "ctrl-tab", "ctrl-tab"),
        (800.0, "f5", "escape"),
    ] {
        let mut app = cx.new_app();
        let mut stage = Stage::open(&mut app, 1280.0, height);
        stage.show(&[
            Sample::of_pages(1).file("Short.pdf"),
            Sample::of_pages(500).file("Long.pdf"),
        ]);
        move_to(&mut stage, 1275.0, 60.0, None);
        stage.settle();
        press_at(&mut stage, 1275.0, 60.0);
        move_to(&mut stage, 1275.0, 100.0, Some(MouseButton::Left));
        assert!(page(&mut stage) > 0);
        stage.keys(key);
        stage.settle();
        release_at(&mut stage, 1275.0, 100.0);
        stage.keys(back);
        stage.settle();
        let before = page(&mut stage);
        move_to(&mut stage, 1275.0, 300.0, None);
        move_to(&mut stage, 640.0, 600.0, None);
        stage.settle();
        assert_eq!(page(&mut stage), before, "{height} {key}");
    }
}

#[gpui::test]
fn the_glass_slider_is_let_go_with_its_page(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    open_page(&mut stage, Page::Menu);
    act(&mut stage, |recto, window, cx| {
        recto.show_page(Page::Settings, window, cx);
    });
    let row = stage.bounds(Control::Entry(3)).expect("the slider");
    let (x, y) = (row.right().as_f32() - 100.0, row.center().y.as_f32());
    press_at(&mut stage, x, y);
    stage.keys("escape");
    stage.settle();
    release_at(&mut stage, x, y);
    act(&mut stage, |recto, window, cx| {
        recto.show_page(Page::Settings, window, cx);
    });
    let before = stage.read(|recto| recto.preferences().frost);
    move_to(&mut stage, 300.0, 500.0, None);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.preferences().frost), before);
}

#[gpui::test]
fn the_scroll_mark_goes_when_the_pointer_leaves(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(50).file("Fifty.pdf")]);
    move_to(&mut stage, 1275.0, 300.0, None);
    stage.play(Duration::from_millis(500));
    assert!(stage.read(|recto| recto.scroll_mark_opacity()) > 0.9);
    stage.cx.simulate_event(MouseExitEvent {
        position: point(px(1281.0), px(300.0)),
        pressed_button: None,
        modifiers: Modifiers::default(),
    });
    stage.play(Duration::from_secs(5));
    assert_eq!(stage.read(|recto| recto.scroll_mark_opacity()), 0.0);
}

#[gpui::test]
fn one_swipe_turns_one_slide(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(40).file("Talk.pdf")]);
    stage.keys("f5");
    stage.settle();
    let swipe = |stage: &mut Stage, distance: f32| {
        for _ in 0..20 {
            stage.cx.simulate_event(ScrollEvent {
                position: point(px(640.0), px(400.0)),
                delta: ScrollDelta::Pixels(point(px(0.0), px(-distance))),
                ..ScrollEvent::default()
            });
            stage.frame();
        }
    };
    swipe(&mut stage, 25.0);
    assert_eq!(page(&mut stage), 1);
    swipe(&mut stage, -25.0);
    assert_eq!(page(&mut stage), 0);
    for slide in 1..=3 {
        stage.play(Duration::from_millis(300));
        swipe(&mut stage, 25.0);
        assert_eq!(page(&mut stage), slide);
    }
}

#[gpui::test]
fn the_sidebar_switch_works_below_every_frame(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1600.0, 900.0);
    let sections = [("A", 0), ("B", 20)];
    stage.show(&[Sample::of_pages(30)
        .with_sections(&sections)
        .file("Sections.pdf")]);
    stage.keys("f9");
    for frame in every_frame() {
        stage.put_into(frame);
        for (control, view) in [
            (Control::ShowContents, SideView::Contents),
            (Control::ShowPages, SideView::Pages),
        ] {
            stage.click(control);
            stage.settle();
            assert_eq!(stage.read(|recto| recto.side_view()), view, "{frame:?}");
        }
    }
}

#[gpui::test]
fn commands_choices_and_switches_are_told_apart(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.cx.simulate_accessibility_activation();
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    open_page(&mut stage, Page::View);
    let tree = spoken(&mut stage);
    let role_of = |name: &str| {
        let at = tree.find(&format!("\"{name}\"")).expect("an entry");
        let from = tree[..at].rfind("\"role\"").expect("a role");
        tree[from..]
            .split('"')
            .nth(3)
            .unwrap_or_default()
            .to_owned()
    };
    let roles = ["Rotate left", "Single page", "Full screen"].map(role_of);
    assert!(roles[0].eq_ignore_ascii_case("menuItem"), "{roles:?}");
    assert!(roles[1].eq_ignore_ascii_case("menuItemRadio"), "{roles:?}");
    assert!(
        roles[2].eq_ignore_ascii_case("menuItemCheckBox"),
        "{roles:?}"
    );
}
