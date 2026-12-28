mod support;

use gpui::{
    ExternalPaths, FileDropEvent, Modifiers, MouseButton, PinchEvent, ScrollDelta, ScrollEvent,
    TestAppContext, TouchPhase, point, px, size,
};
use recto::chrome::{Mode, Shade, TabId, Tool};
use recto::{Control, Page, Recto, SideView};
use std::time::Duration;
use support::frames::every_frame;
use support::{Sample, Stage, encrypted, file_with, quick_keys, quick_text};

#[gpui::test]
fn starts_empty_and_opens_a_chosen_file(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    assert!(stage.bounds(Control::Search).is_none());
    let file = Sample::of_pages(3).file("Report.pdf");
    stage.click(Control::ChooseFile);
    assert!(stage.cx.did_prompt_for_paths());
    stage
        .cx
        .simulate_path_prompt_response(|_| Some(vec![file.clone()]));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["Report"]);
    assert_eq!(stage.read(|recto| recto.page_position()), Some((0, 3)));
    assert_eq!(stage.cx.window_title().as_deref(), Some("Report · Recto"));
    assert!(stage.bounds(Control::Search).is_some());
}

#[gpui::test]
fn opens_dropped_files_as_tabs(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    let files = [
        Sample::of_pages(1).file("One.pdf"),
        Sample::of_pages(1).file("Two.pdf"),
    ];
    let position = point(px(600.0), px(400.0));
    stage.cx.simulate_event(FileDropEvent::Entered {
        position,
        paths: ExternalPaths(files.to_vec().into()),
    });
    stage.cx.simulate_event(FileDropEvent::Pending { position });
    stage.cx.simulate_event(FileDropEvent::Submit { position });
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["One", "Two"]);
}

#[gpui::test]
fn files_can_be_dropped_everywhere_right_after_a_key(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("First.pdf")]);
    stage.keys("f9");
    stage.settle();
    let on_page = point(px(700.0), px(400.0));
    let on_side = stage
        .bounds(Control::Thumbnail(1))
        .expect("a page")
        .center();
    let on_button = stage.bounds(Control::Search).expect("a button").center();
    for (name, position) in [
        ("Page.pdf", on_page),
        ("Side.pdf", on_side),
        ("Button.pdf", on_button),
    ] {
        stage.keys("home");
        stage.settle();
        let paths = ExternalPaths(vec![Sample::of_pages(3).file(name)].into());
        stage
            .cx
            .simulate_event(FileDropEvent::Entered { position, paths });
        stage.cx.simulate_event(FileDropEvent::Pending { position });
        assert!(stage.read(|recto| recto.awaits_drop()));
        stage.cx.simulate_event(FileDropEvent::Submit { position });
        stage.settle();
        assert!(!stage.read(|recto| recto.awaits_drop()));
    }
    assert_eq!(
        stage.read(|recto| recto.tab_titles()),
        ["First", "Page", "Side", "Button"]
    );
}

#[gpui::test]
fn the_drop_frame_leaves_with_the_files(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(1).file("Open.pdf")]);
    let position = point(px(600.0), px(400.0));
    let paths = || ExternalPaths(vec![Sample::of_pages(1).file("Other.pdf")].into());
    let enter = |stage: &mut Stage| {
        let paths = paths();
        stage
            .cx
            .simulate_event(FileDropEvent::Entered { position, paths });
        stage.cx.simulate_event(FileDropEvent::Pending { position });
        stage.frame();
    };
    enter(&mut stage);
    assert!(stage.read(|recto| recto.awaits_drop()));
    stage.cx.simulate_event(FileDropEvent::Exited);
    stage.frame();
    assert!(!stage.read(|recto| recto.awaits_drop()));
    stage.ready_to_edit();
    stage.keys("s");
    stage.wait_for("the signature panel", Recto::is_signing);
    enter(&mut stage);
    assert!(!stage.read(|recto| recto.awaits_drop()));
    stage.cx.simulate_event(FileDropEvent::Submit { position });
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["Open"]);
}

#[gpui::test]
fn switches_closes_and_reopens_tabs(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[
        Sample::of_pages(1).file("One.pdf"),
        Sample::of_pages(2).file("Two.pdf"),
        Sample::of_pages(3).file("Three.pdf"),
    ]);
    let title = |stage: &mut Stage| stage.read(|recto| recto.current_title());
    assert_eq!(title(&mut stage).as_deref(), Some("Three"));
    stage.click(Control::Tab(TabId(1)));
    stage.settle();
    assert_eq!(title(&mut stage).as_deref(), Some("One"));
    stage.keys("ctrl-shift-tab");
    assert_eq!(title(&mut stage).as_deref(), Some("Three"));
    stage.keys("secondary-w");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["One", "Two"]);
    assert_eq!(title(&mut stage).as_deref(), Some("Two"));
    stage.click(Control::CloseTab(TabId(1)));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["Two"]);
    stage.keys("secondary-shift-t");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["Two", "One"]);
    stage.keys("secondary-w");
    stage.keys("secondary-w");
    stage.settle();
    assert_eq!(title(&mut stage), None);
    assert!(stage.bounds(Control::ChooseFile).is_some());
}

#[gpui::test]
fn the_same_file_opens_only_once(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    let file = Sample::of_pages(1).file("One.pdf");
    stage.show(&[file.clone(), Sample::of_pages(1).file("Two.pdf"), file]);
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["One", "Two"]);
    let current = stage.read(|recto| recto.current_title());
    assert_eq!(current.as_deref(), Some("One"));
}

#[gpui::test]
fn asks_for_the_password_until_it_is_right(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[encrypted()]);
    assert_eq!(stage.read(|recto| recto.page_position()), None);
    stage.cx.simulate_input("wrong");
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), None);
    assert!(stage.bounds(Control::Unlock).is_some());
    stage.cx.simulate_input("secret");
    stage.click(Control::Unlock);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((0, 1)));
}

#[gpui::test]
fn a_broken_file_becomes_a_message(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[
        file_with("Broken.pdf", b"%PDF-1.7\nnothing useful"),
        file_with("Letter.pdf", b"Dear reader"),
        file_with("Empty.pdf", b""),
    ]);
    assert_eq!(stage.read(|recto| recto.page_position()), None);
    assert_eq!(stage.read(|recto| recto.tab_titles()).len(), 3);
    assert!(stage.bounds(Control::ChooseFile).is_some());
    stage.keys("secondary-f");
    stage.keys("secondary-e");
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Read);
}

#[gpui::test]
fn searches_while_typing_and_walks_through_the_hits(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(12).file("Fox.pdf")]);
    stage.keys("secondary-f");
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Search);
    stage.cx.simulate_input("fox");
    stage.wait_for("finding all foxes", |recto| {
        recto.hit_position() == Some((0, 12))
    });
    stage.keys("enter");
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.hit_position()), Some((2, 12)));
    assert_eq!(stage.read(|recto| recto.page_position()), Some((2, 12)));
    stage.keys("shift-enter");
    assert_eq!(stage.read(|recto| recto.hit_position()), Some((1, 12)));
    stage.click(Control::NextHit);
    assert_eq!(stage.read(|recto| recto.hit_position()), Some((2, 12)));
    stage.keys("escape");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Read);
    assert_eq!(stage.read(|recto| recto.hit_position()), None);
}

#[gpui::test]
fn arrow_keys_walk_through_the_hits(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(12).file("Fox.pdf")]);
    stage.keys("secondary-f");
    stage.keys("down");
    stage.keys("up");
    assert_eq!(stage.read(|recto| recto.hit_position()), None);
    assert_eq!(stage.read(|recto| recto.page_position()), Some((0, 12)));
    stage.cx.simulate_input("fox");
    stage.wait_for("finding all foxes", |recto| {
        recto.hit_position() == Some((0, 12))
    });
    for (key, hit) in [
        ("down", 1),
        ("down", 2),
        ("up", 1),
        ("up", 0),
        ("up", 11),
        ("down", 0),
    ] {
        stage.keys(key);
        assert_eq!(stage.read(|recto| recto.hit_position()), Some((hit, 12)));
        assert_eq!(stage.read(|recto| recto.page_position()), Some((hit, 12)));
        stage.settle();
        assert_eq!(stage.read(|recto| recto.page_position()), Some((hit, 12)));
    }
    stage.cx.simulate_input("es");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Search);
    assert_eq!(stage.read(|recto| recto.search_status()), "No results");
    stage.keys("down");
    assert_eq!(stage.read(|recto| recto.hit_position()), None);
}

#[gpui::test]
fn arrow_keys_stay_on_a_single_hit(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(1).file("Fox.pdf")]);
    stage.keys("secondary-f");
    let in_one_frame = [
        quick_text("fo"),
        quick_keys("down up down"),
        quick_text("x"),
    ];
    stage.within_one_frame(in_one_frame.into_iter().flatten());
    stage.wait_for("the fox", |recto| recto.hit_position() == Some((0, 1)));
    stage.settle();
    let depth = stage.read(|recto| recto.depth());
    for key in ["down", "down", "up"] {
        stage.keys(key);
        stage.settle();
        assert_eq!(stage.read(|recto| recto.hit_position()), Some((0, 1)));
        assert_eq!(stage.read(|recto| recto.depth()), depth);
    }
}

#[gpui::test]
fn arrow_keys_scroll_again_on_the_pages(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(12).file("Fox.pdf")]);
    stage.keys("secondary-f");
    stage.cx.simulate_input("fox");
    stage.wait_for("finding all foxes", |recto| {
        recto.hit_position() == Some((0, 12))
    });
    stage.settle();
    stage.click_at(point(px(640.0), px(600.0)));
    let depth = stage.read(|recto| recto.depth()).unwrap_or_default();
    stage.keys("down");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.hit_position()), Some((0, 12)));
    let scrolled = stage.read(|recto| recto.depth()).unwrap_or_default() - depth;
    assert!((scrolled - 60.0).abs() < 0.5, "{scrolled}");
}

#[gpui::test]
fn the_palette_offers_tools_and_colours(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(2).file("Two.pdf")]);
    stage.click(Control::Pen);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Markup);
    stage.click(Control::Tool(Tool::Draw));
    stage.click(Control::Shade(Shade::Pink));
    stage.settle();
    let chosen = stage.read(|recto| (recto.tool(), recto.shade()));
    assert_eq!(chosen, (Tool::Draw, Shade::Pink));
    stage.click(Control::Pen);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Read);
    assert!(stage.bounds(Control::Tool(Tool::Draw)).is_none());
}

#[gpui::test]
fn an_interrupted_palette_turns_around_where_it_is(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(2).file("Two.pdf")]);
    stage.click(Control::Pen);
    stage.play(Duration::from_millis(120));
    let before = stage.read(|recto| recto.chrome().kit.bounds());
    stage.click(Control::Pen);
    let after = stage.read(|recto| recto.chrome().kit.bounds());
    assert!((before.y - after.y).abs() < 20.0);
    assert!((before.height - after.height).abs() < 40.0);
    let mut last = after.y;
    let mut turned = false;
    for _ in 0..200 {
        stage.frame();
        let y = stage.read(|recto| recto.chrome().kit.bounds()).y;
        assert!((y - last).abs() < 20.0);
        turned |= y < last;
        assert!(!turned || y <= last + 0.01);
        last = y;
    }
    assert!(turned);
    assert!(!stage.read(|recto| recto.chrome().kit.is_visible()));
}

#[gpui::test]
fn keys_turn_pages_and_change_the_zoom(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(9).file("Nine.pdf")]);
    let page = |stage: &mut Stage| stage.read(|recto| recto.page_position()).map(|at| at.0);
    stage.keys("pagedown");
    stage.keys("right");
    stage.settle();
    assert_eq!(page(&mut stage), Some(2));
    stage.keys("end");
    stage.settle();
    assert_eq!(page(&mut stage), Some(8));
    stage.keys("home");
    stage.settle();
    assert_eq!(page(&mut stage), Some(0));
    stage.keys("secondary-+");
    stage.settle();
    let zoom = stage.read(|recto| recto.zoom()).unwrap_or_default();
    assert!((zoom - 1.2).abs() < 0.01);
    stage.keys("secondary-1");
    stage.settle();
    let zoom = stage.read(|recto| recto.zoom()).unwrap_or_default();
    assert!((zoom - 1.0).abs() < 0.001);
    stage.keys("secondary-2");
    stage.settle();
    let zoom = stage.read(|recto| recto.zoom()).unwrap_or_default();
    assert!((zoom - 1224.0 / 793.33).abs() < 0.01);
}

#[gpui::test]
fn a_pinch_zooms_by_the_distance_of_the_fingers(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("Three.pdf")]);
    let pinch = |stage: &mut Stage, delta: f32, phase| {
        stage.cx.simulate_event(PinchEvent {
            position: point(px(640.0), px(400.0)),
            delta,
            modifiers: Modifiers::default(),
            phase,
        });
    };
    pinch(&mut stage, 0.0, TouchPhase::Started);
    for _ in 0..10 {
        pinch(&mut stage, 0.1, TouchPhase::Moved);
    }
    pinch(&mut stage, 0.0, TouchPhase::Ended);
    let zoom = stage.read(|recto| recto.zoom()).unwrap_or_default();
    assert!((zoom - 2.0).abs() < 0.001, "{zoom}");
}

#[gpui::test]
fn a_trackpad_moves_the_page_at_once_and_a_wheel_glides(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(9).file("Nine.pdf")]);
    let scroll = |stage: &mut Stage, delta| {
        stage.cx.simulate_event(ScrollEvent {
            position: point(px(640.0), px(400.0)),
            delta,
            ..ScrollEvent::default()
        });
    };
    let depth = |stage: &mut Stage| stage.read(|recto| recto.depth()).unwrap_or_default();
    scroll(&mut stage, ScrollDelta::Pixels(point(px(0.0), px(-50.0))));
    assert_eq!(depth(&mut stage), 50.0);
    stage.settle();
    assert_eq!(depth(&mut stage), 50.0);
    scroll(&mut stage, ScrollDelta::Lines(point(0.0, -3.0)));
    stage.frame();
    let under_way = depth(&mut stage);
    assert!(under_way > 50.0 && under_way < 100.0, "{under_way}");
    stage.settle();
    assert_eq!(depth(&mut stage), 158.0);
}

#[gpui::test]
fn a_typed_page_number_leads_to_the_page(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(30).file("Thirty.pdf")]);
    stage.click(Control::PageNumber);
    stage.frame();
    stage.cx.simulate_input("17x");
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((16, 30)));
    stage.keys("secondary-l");
    stage.cx.simulate_input("999");
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((29, 30)));
}

#[gpui::test]
fn the_tab_key_visits_the_controls_in_reading_order(cx: &mut TestAppContext) {
    for frame in every_frame() {
        let mut app = cx.new_app();
        let mut stage = Stage::open(&mut app, 1280.0, 800.0);
        stage.put_into(frame);
        stage.show(&[
            Sample::of_pages(3).file("One.pdf"),
            Sample::of_pages(3).file("Two.pdf"),
        ]);
        let mut visited = Vec::new();
        for _ in 0..12 {
            stage.keys("tab");
            visited.extend(stage.focused());
        }
        assert_eq!(
            visited[..10],
            [
                Control::Sidebar,
                Control::Tab(TabId(1)),
                Control::CloseTab(TabId(1)),
                Control::Tab(TabId(2)),
                Control::CloseTab(TabId(2)),
                Control::Search,
                Control::Pen,
                Control::More,
                Control::PageNumber,
                Control::ZoomOut,
            ],
            "{frame:?}"
        );
    }
}

#[gpui::test]
fn the_palette_follows_the_top_groups_in_the_focus_order(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    stage.click(Control::Pen);
    stage.settle();
    let mut visited = Vec::new();
    for _ in 0..8 {
        stage.keys("tab");
        visited.extend(stage.focused());
    }
    assert_eq!(visited.first(), Some(&Control::Sidebar));
    let place = |control| visited.iter().position(|visited| *visited == control);
    assert!(place(Control::More) < place(Control::Tool(Tool::Highlight)));
    assert!(place(Control::Tool(Tool::Highlight)).is_some());
}

#[gpui::test]
fn enter_presses_the_focused_control(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    stage.keys("tab");
    assert_eq!(stage.focused(), Some(Control::Sidebar));
    stage.press_and_release("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.chrome().side.value()), 204.0);
}

#[gpui::test]
fn a_narrow_window_becomes_a_toolbar_and_back(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    assert_eq!(stage.read(|recto| recto.chrome().narrow.value()), 0.0);
    stage.cx.simulate_resize(size(px(640.0), px(800.0)));
    stage.frame();
    let share = stage.read(|recto| recto.chrome().narrow.value());
    assert!(share > 0.0 && share < 0.2);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.chrome().narrow.value()), 1.0);
    stage.click(Control::Pen);
    stage.settle();
    assert!(!stage.read(|recto| recto.chrome().kit.is_visible()));
    stage.click(Control::Tool(Tool::Note));
    assert_eq!(stage.read(|recto| recto.tool()), Tool::Note);
    stage.cx.simulate_resize(size(px(1280.0), px(800.0)));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.chrome().narrow.value()), 0.0);
    assert!(stage.read(|recto| recto.chrome().kit.is_visible()));
}

#[gpui::test]
fn a_web_link_shows_its_address_first(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 1400.0);
    stage.show(&[Sample::of_pages(1)
        .linking_to("https://bank.example@evil.example/")
        .file("Link.pdf")]);
    let left = (1280.0 - 793.0) / 2.0;
    let spot = point(px(left + 150.0 * 1.333), px(76.0 + 422.0 * 1.333));
    stage.click_at(spot);
    stage.settle();
    assert_eq!(stage.cx.opened_url(), None);
    let shown = stage.read(|recto| recto.shown_address().map(str::to_owned));
    assert_eq!(shown.as_deref(), Some("https://bank.example@evil.example/"));
    stage.keys("escape");
    stage.settle();
    assert_eq!(stage.cx.opened_url(), None);
    stage.click_at(spot);
    stage.settle();
    stage.click(Control::OpenLink);
    assert_eq!(
        stage.cx.opened_url().as_deref(),
        Some("https://bank.example@evil.example/")
    );
}

#[gpui::test]
fn a_link_to_a_program_is_never_followed(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 1400.0);
    stage.show(&[Sample::of_pages(1)
        .linking_to("file:///usr/bin/true")
        .file("Link.pdf")]);
    let left = (1280.0 - 793.0) / 2.0;
    stage.click_at(point(px(left + 150.0 * 1.333), px(76.0 + 422.0 * 1.333)));
    stage.settle();
    assert!(stage.bounds(Control::CopyLink).is_some());
    assert!(stage.bounds(Control::OpenLink).is_none());
    assert_eq!(stage.cx.opened_url(), None);
}

#[gpui::test]
fn selected_text_can_be_copied(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(2).file("Fox.pdf")]);
    let left = (1280.0 - 793.0) / 2.0 + 72.0 * 1.333;
    let line = 76.0 + (842.0 - 706.0) * 1.333;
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
}

#[gpui::test]
fn the_sidebar_shows_pages_and_contents(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(20)
        .with_sections(&[("Beginning", 0), ("Middle", 9), ("End", 19)])
        .file("Book.pdf")]);
    stage.keys("f9");
    stage.settle();
    stage.click(Control::Thumbnail(2));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((2, 20)));
    stage.click(Control::ShowContents);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.side_view()), SideView::Contents);
    stage.click(Control::Section(1));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((9, 20)));
}

#[gpui::test]
fn the_menu_opens_works_by_keyboard_and_closes(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    stage.click(Control::More);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.chrome().menu.value()), 1.0);
    for _ in 0..7 {
        stage.keys("down");
    }
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.panel_page()), Some(Page::View));
    stage.keys("up");
    stage.keys("up");
    stage.keys("enter");
    stage.keys("escape");
    stage.keys("escape");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.chrome().menu.value()), 0.0);
    let zoom = stage.read(|recto| recto.zoom()).unwrap_or_default();
    assert!(zoom > 1.4, "{zoom}");
    stage.click(Control::More);
    stage.settle();
    stage.click(Control::More);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.chrome().menu.value()), 0.0);
}

#[gpui::test]
fn controls_can_be_hidden_and_come_back(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    stage.keys("secondary-shift-h");
    stage.settle();
    assert!(stage.bounds(Control::Search).is_none());
    stage.keys("escape");
    stage.settle();
    assert!(stage.bounds(Control::Search).is_some());
}

#[gpui::test]
fn the_page_number_rests_and_wakes(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    stage.play(Duration::from_millis(3200));
    assert_eq!(stage.read(|recto| recto.chrome().foot.value()), 0.0);
    stage
        .cx
        .simulate_mouse_move(point(px(500.0), px(300.0)), None, Default::default());
    stage.settle();
    assert_eq!(stage.read(|recto| recto.chrome().foot.value()), 1.0);
}

#[gpui::test]
fn the_contents_are_back_after_a_document_without_them(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[
        Sample::of_pages(3).file("Plain.pdf"),
        Sample::of_pages(20)
            .with_sections(&[("Beginning", 0), ("End", 19)])
            .file("Book.pdf"),
    ]);
    stage.keys("f9");
    stage.settle();
    stage.click(Control::ShowContents);
    stage.settle();
    stage.keys("ctrl-tab");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.side_view()), SideView::Pages);
    stage.keys("ctrl-tab");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.side_view()), SideView::Contents);
}

#[gpui::test]
fn the_page_number_stays_while_it_has_the_keyboard(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    stage.play(Duration::from_millis(3200));
    for _ in 0..7 {
        stage.keys("tab");
        stage.settle();
    }
    assert_eq!(stage.focused(), Some(Control::PageNumber));
    stage.play(Duration::from_millis(3200));
    assert_eq!(stage.read(|recto| recto.chrome().foot.value()), 1.0);
}

#[gpui::test]
fn a_window_at_rest_asks_for_no_frames(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(30).file("One.pdf")]);
    stage.keys("f9");
    stage.play(Duration::from_secs(4));
    std::thread::sleep(Duration::from_millis(300));
    stage.play(Duration::from_secs(1));
    let asked: usize = (0..120).map(|_| stage.frame()).sum();
    assert_eq!(asked, 0);
}

#[gpui::test]
fn reduced_motion_arrives_at_once(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    stage.cx.update(|_, cx| cx.set_reduce_motion(true));
    stage.click(Control::Pen);
    stage.frame();
    assert_eq!(stage.read(|recto| recto.chrome().pen.value()), 1.0);
}

#[gpui::test]
fn every_control_has_a_name_and_a_role(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.cx.simulate_accessibility_activation();
    stage.show(&[Sample::of_pages(3).file("One.pdf")]);
    stage.click(Control::Pen);
    stage.settle();
    let tree = stage
        .cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap_or_default();
    for name in [
        "Show sidebar",
        "Open documents",
        "Search",
        "Done",
        "More",
        "Annotation tools",
        "Highlight",
        "Yellow",
        "Undo",
        "Zoom in",
        "Page 1 of 3",
        "The quick brown fox",
    ] {
        assert!(tree.contains(name), "{name} is missing");
    }
}

fn closes_the_tab_with_the_keyboard(stage: &mut Stage) -> bool {
    stage.settle();
    stage.keys("secondary-w");
    stage.settle();
    stage.read(|recto| recto.tab_titles().is_empty())
}

#[gpui::test]
fn the_keyboard_works_after_a_page_number_in_a_tiny_window(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 500.0, 800.0);
    stage.show(&[Sample::of_pages(9).file("Nine.pdf")]);
    stage.keys("secondary-l");
    stage.cx.simulate_input("4");
    stage.keys("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((3, 9)));
    assert!(closes_the_tab_with_the_keyboard(&mut stage));
}

#[gpui::test]
fn the_keyboard_works_after_the_focused_control_is_gone(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 1400.0);
    let file = Sample::of_pages(9)
        .linking_to("https://example.com/")
        .file("Nine.pdf");
    stage.show(std::slice::from_ref(&file));
    stage.keys("secondary-l");
    stage.keys("secondary-shift-h");
    stage.settle();
    stage.keys("escape");
    stage.settle();
    assert!(stage.bounds(Control::Search).is_some());
    assert!(closes_the_tab_with_the_keyboard(&mut stage));

    stage.show(std::slice::from_ref(&file));
    let left = (1280.0 - 793.0) / 2.0;
    stage.click_at(point(px(left + 150.0 * 1.333), px(76.0 + 422.0 * 1.333)));
    stage.settle();
    while stage.focused() != Some(Control::CopyLink) {
        stage.keys("tab");
    }
    stage.press_and_release("enter");
    assert!(closes_the_tab_with_the_keyboard(&mut stage));

    stage.show(std::slice::from_ref(&file));
    stage.keys("f9");
    stage.settle();
    while !matches!(stage.focused(), Some(Control::Thumbnail(_))) {
        stage.keys("tab");
    }
    stage.keys("f9");
    assert!(closes_the_tab_with_the_keyboard(&mut stage));
}

#[gpui::test]
fn a_drag_ends_when_the_tab_changes(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 1400.0);
    stage.show(&[
        Sample::of_pages(1)
            .linking_to("https://example.com/")
            .file("Link.pdf"),
        Sample::of_pages(1).file("Plain.pdf"),
    ]);
    let left = (1280.0 - 793.0) / 2.0;
    let spot = point(px(left + 150.0 * 1.333), px(76.0 + 422.0 * 1.333));
    stage
        .cx
        .simulate_mouse_down(spot, MouseButton::Left, Modifiers::default());
    stage.keys("ctrl-tab");
    stage.settle();
    stage
        .cx
        .simulate_mouse_up(spot, MouseButton::Left, Modifiers::default());
    stage.settle();
    assert_eq!(
        stage.read(|recto| recto.shown_address().map(str::to_owned)),
        None
    );
}

#[gpui::test]
fn a_file_that_failed_is_tried_again(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    let path = file_with("Late.pdf", b"%PDF-1.7 half written");
    stage.show(std::slice::from_ref(&path));
    assert_eq!(stage.read(|recto| recto.page_position()), None);
    std::fs::write(&path, Sample::of_pages(2).bytes()).expect("the finished file");
    stage.show(std::slice::from_ref(&path));
    assert_eq!(stage.read(|recto| recto.page_position()), Some((0, 2)));
    assert_eq!(stage.read(|recto| recto.tab_titles()).len(), 1);
}

#[gpui::test]
fn random_use_never_breaks_anything(cx: &mut TestAppContext) {
    const KEYS: [&str; 26] = [
        "secondary-f",
        "secondary-e",
        "secondary-w",
        "secondary-shift-t",
        "ctrl-tab",
        "ctrl-shift-tab",
        "secondary-+",
        "secondary--",
        "secondary-1",
        "secondary-2",
        "secondary-l",
        "secondary-a",
        "secondary-c",
        "secondary-g",
        "secondary-shift-h",
        "f9",
        "escape",
        "enter",
        "tab",
        "shift-tab",
        "pagedown",
        "end",
        "home",
        "space",
        "7",
        "o",
    ];
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.stay_in_place();
    let files = [
        Sample::of_pages(1)
            .linking_to("https://example.com/")
            .file("One.pdf"),
        Sample::of_pages(40)
            .with_sections(&[("A", 0), ("B", 20)])
            .file("Forty.pdf"),
        encrypted(),
        file_with("Broken.pdf", b"%PDF-1.7"),
    ];
    stage.show(&files);
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % limit
    };
    for _ in 0..1500 {
        let position = point(px(random(1280) as f32), px(random(800) as f32));
        match random(12) {
            0..5 => {
                let key = KEYS[random(KEYS.len())];
                let closes_the_window =
                    key == "secondary-w" && stage.read(|recto| recto.tab_titles().is_empty());
                if !closes_the_window {
                    stage.keys(key);
                }
            }
            5..7 => stage.click_at(position),
            7 => {
                let to = (random(1280) as f32, random(800) as f32);
                stage.drag((position.x.as_f32(), position.y.as_f32()), to);
            }
            8 => {
                let (width, height) = (300 + random(1500), 200 + random(1000));
                stage
                    .cx
                    .simulate_resize(size(px(width as f32), px(height as f32)));
            }
            9 => stage.cx.simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.0), px(random(900) as f32 - 450.0))),
                ..ScrollEvent::default()
            }),
            10 => stage.show(&[files[random(files.len())].clone()]),
            _ => stage.play(Duration::from_millis(random(300) as u64)),
        }
        stage.frame();
    }
    stage.keys("escape");
    stage.keys("escape");
    stage.keys("escape");
    stage.play(Duration::from_secs(4));
    std::thread::sleep(Duration::from_millis(300));
    stage.play(Duration::from_secs(1));
    let asked: usize = (0..120).map(|_| stage.frame()).sum();
    assert_eq!(asked, 0);
}
