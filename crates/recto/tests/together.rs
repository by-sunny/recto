mod support;

use gpui::{
    AppContext, Modifiers, MouseButton, TestAppContext, WindowButton, WindowOptions, point, px,
};
use recto::arrangement::PageLayout;
use recto::chrome::{Mode, Shade, TabId, Tool};
use recto::markup::beads::EditControl;
use recto::preferences::Preferences;
use recto::recto_edit::{Annotation, AnnotationContent, EditSession, FieldValue};
use recto::{Control, Page, Recto, WindowFrame, remember_in};
use recto_document::{Document, PageRect};
use recto_i18n::{Language, Texts};
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::frames::{LeftToTheSystem, own_frame};
use support::{Sample, Stage, file_with, form};

fn open_file<'a>(cx: &'a mut TestAppContext, path: &Path) -> Stage<'a> {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&[path.to_owned()]);
    stage.ready_to_edit();
    stage
}

fn mark_words(stage: &mut Stage, page: usize) {
    let (from, to) = (on(stage, page, 68.0, 136.0), on(stage, page, 262.0, 136.0));
    stage.drag(from, to);
    stage.settle();
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
}

fn on(stage: &mut Stage, page: usize, x: f32, y: f32) -> (f32, f32) {
    let spot = PageRect {
        left: x,
        right: x,
        top: y,
        bottom: y,
    };
    let rect = stage
        .read(|recto| recto.window_rect(page, spot))
        .expect("the page is there");
    (rect.x, rect.y)
}

fn click_on(stage: &mut Stage, page: usize, x: f32, y: f32) {
    let (x, y) = on(stage, page, x, y);
    stage.click_at(point(px(x), px(y)));
    stage.settle();
}

fn drag_on(stage: &mut Stage, page: usize, from: (f32, f32), to: (f32, f32)) {
    let from = on(stage, page, from.0, from.1);
    let to = on(stage, page, to.0, to.1);
    stage.drag(from, to);
    stage.settle();
}

fn use_tool(stage: &mut Stage, tool: Tool) {
    if stage.read(|recto| recto.mode()) != Mode::Markup {
        stage.click(Control::Pen);
        stage.settle();
    }
    stage.click(Control::Tool(tool));
    stage.settle();
}

fn save(stage: &mut Stage) {
    stage.keys("secondary-s");
    stage.wait_for("saving", |recto| {
        !recto.has_unsaved_changes() && !recto.is_saving()
    });
}

fn saved(path: &Path) -> Vec<Annotation> {
    let document = Document::open(path, None).expect("the saved file opens");
    let pages = document.page_count();
    let session = EditSession::new(document);
    (0..pages)
        .flat_map(|page| session.annotations(page))
        .collect()
}

fn turn(stage: &mut Stage, quarters: usize) {
    for _ in 0..quarters {
        stage.keys("secondary-r");
        stage.settle();
    }
}

fn is_close(one: PageRect, other: PageRect, within: f32) -> bool {
    [
        one.left - other.left,
        one.top - other.top,
        one.right - other.right,
        one.bottom - other.bottom,
    ]
    .iter()
    .all(|difference| difference.abs() <= within)
}

fn work_on_the_page(stage: &mut Stage, page: usize) {
    mark_words(stage, page);
    use_tool(stage, Tool::Draw);
    drag_on(stage, page, (120.0, 300.0), (260.0, 360.0));
    use_tool(stage, Tool::Text);
    click_on(stage, page, 120.0, 460.0);
    stage.cx.simulate_input("Hello world");
    stage.settle();
    click_on(stage, page, 119.0, 460.0);
    stage.cx.simulate_input("Oh. ");
    stage.keys("secondary-enter");
    stage.settle();
    use_tool(stage, Tool::Note);
    click_on(stage, page, 400.0, 560.0);
    stage.cx.simulate_input("Look here");
    stage.keys("escape");
    stage.settle();
    drag_on(stage, page, (190.0, 330.0), (230.0, 390.0));
    stage.keys("escape");
    stage.settle();
}

#[gpui::test]
fn every_tool_works_on_turned_pages_in_every_layout(cx: &mut TestAppContext) {
    let mut wanted: Option<Vec<Annotation>> = None;
    for (key, layout) in [
        ("secondary-4", PageLayout::Continuous),
        ("secondary-5", PageLayout::Single),
        ("secondary-6", PageLayout::Pairs),
    ] {
        for quarters in 0..4 {
            let mut app = cx.new_app();
            let path = Sample::of_pages(4).file("Turned.pdf");
            let mut stage = open_file(&mut app, &path);
            stage.keys(key);
            stage.settle();
            turn(&mut stage, quarters);
            stage.change(|recto, _, cx| recto.go_to_page(2, cx));
            stage.settle();
            stage.keys("secondary-3");
            stage.settle();
            assert_eq!(stage.read(|recto| recto.page_layout()), Some(layout));
            work_on_the_page(&mut stage, 2);
            save(&mut stage);
            let found = saved(&path);
            let name = format!("{layout:?} turned {quarters} times");
            let kinds: Vec<_> = found
                .iter()
                .map(|annotation| (annotation.page, std::mem::discriminant(&annotation.content)))
                .collect();
            let Some(wanted) = &wanted else {
                assert_eq!(found.len(), 4, "{name}: {found:?}");
                wanted = Some(found);
                continue;
            };
            let same: Vec<_> = wanted
                .iter()
                .map(|annotation| (annotation.page, std::mem::discriminant(&annotation.content)))
                .collect();
            assert_eq!(kinds, same, "{name}");
            for (one, other) in found.iter().zip(wanted) {
                let areas = (one.content.area(), other.content.area());
                let (Some(own), Some(first)) = areas else {
                    panic!("{name}: an annotation without a place");
                };
                assert!(is_close(own, first, 3.0), "{name}: {own:?} {first:?}");
                assert_eq!(one.comment, other.comment, "{name}");
                if let (AnnotationContent::Text(own), AnnotationContent::Text(first)) =
                    (&one.content, &other.content)
                {
                    assert_eq!(own.text, first.text, "{name}");
                    assert_eq!(own.text, "Oh. Hello world", "{name}");
                }
            }
        }
    }
}

#[gpui::test]
fn a_text_box_is_widened_by_its_grip_on_turned_pages(cx: &mut TestAppContext) {
    for quarters in 0..4 {
        let mut app = cx.new_app();
        let path = Sample::of_pages(1).file("Grip.pdf");
        let mut stage = open_file(&mut app, &path);
        turn(&mut stage, quarters);
        stage.keys("secondary-3");
        stage.settle();
        use_tool(&mut stage, Tool::Text);
        click_on(&mut stage, 0, 120.0, 460.0);
        stage.cx.simulate_input("Wide");
        stage.keys("secondary-enter");
        stage.settle();
        click_on(&mut stage, 0, 126.0, 460.0);
        let area = stage
            .read(|recto| {
                recto
                    .picked_annotation()
                    .and_then(|picked| picked.content.area())
            })
            .expect("the box is picked");
        let middle = (area.top + area.bottom) / 2.0;
        drag_on(
            &mut stage,
            0,
            (area.right, middle),
            (area.right + 80.0, middle),
        );
        let wider = stage
            .read(|recto| {
                recto
                    .picked_annotation()
                    .and_then(|picked| picked.content.area())
            })
            .expect("the box is picked");
        assert!((wider.right - area.right - 80.0).abs() < 3.0, "{quarters}");
        assert!((wider.left - area.left).abs() < 0.1, "{quarters}");
        stage.keys("right");
        stage.settle();
        let moved = stage
            .read(|recto| {
                recto
                    .picked_annotation()
                    .and_then(|picked| picked.content.area())
            })
            .expect("the box is picked");
        let way = (moved.left - wider.left, moved.top - wider.top);
        let expected = [(1.0, 0.0), (0.0, -1.0), (-1.0, 0.0), (0.0, 1.0)][quarters];
        assert!(
            (way.0 - expected.0).abs() < 0.01 && (way.1 - expected.1).abs() < 0.01,
            "{quarters}: {way:?}"
        );
    }
}

#[gpui::test]
fn a_form_is_filled_in_on_turned_pages(cx: &mut TestAppContext) {
    for quarters in 0..4 {
        let mut app = cx.new_app();
        let path = file_with("Form.pdf", &form());
        let mut stage = open_file(&mut app, &path);
        turn(&mut stage, quarters);
        stage.keys("secondary-3");
        stage.settle();
        click_on(&mut stage, 0, 150.0, 150.0);
        stage.cx.simulate_input("Berger");
        stage.settle();
        click_on(&mut stage, 0, 74.5, 150.0);
        stage.cx.simulate_input("Lena ");
        click_on(&mut stage, 0, 82.0, 292.0);
        click_on(&mut stage, 0, 150.0, 331.0);
        stage.keys("down");
        stage.keys("enter");
        stage.settle();
        save(&mut stage);
        let session = EditSession::new(Document::open(&path, None).expect("opens"));
        let value = |name: &str| {
            let field = session
                .fields()
                .into_iter()
                .find(|field| field.name == name);
            field.map(|field| field.value)
        };
        let name = FieldValue::Text("Lena Berger".into());
        assert_eq!(value("name"), Some(name), "{quarters}");
        let read = |name: &str| {
            let values = stage
                .app
                .read_with(stage.cx, |recto, _| recto.field_values());
            values.into_iter().find(|(known, _)| known == name)
        };
        assert_eq!(
            read("agree").map(|(_, value)| value).as_deref(),
            Some("Yes")
        );
        assert_eq!(
            read("country").map(|(_, value)| value).as_deref(),
            Some("Poland")
        );
    }
}

#[gpui::test]
fn work_is_right_inside_the_own_frame(cx: &mut TestAppContext) {
    let path = Sample::of_pages(1).file("Framed.pdf");
    let mut stage = open_file(cx, &path);
    stage.put_into(own_frame());
    turn(&mut stage, 1);
    work_on_the_page(&mut stage, 0);
    save(&mut stage);
    let found = saved(&path);
    assert_eq!(found.len(), 4);
    let text = found
        .iter()
        .find(|annotation| matches!(annotation.content, AnnotationContent::Text(_)))
        .and_then(|annotation| annotation.content.area())
        .expect("the text box");
    assert!((text.left - 118.0).abs() < 4.0 && (text.top..text.bottom).contains(&460.0));
}

fn close_with_the_button_of_windows(stage: &mut Stage) {
    stage.put_into(WindowFrame::Windows);
    let close = stage.bounds(Control::Window(WindowButton::Close));
    let close = close.expect("a close button").center();
    let left = stage.click_and_see_what_is_left(close);
    assert_eq!(left, LeftToTheSystem::WHOLE_CLICK);
    assert!(!stage.read(|recto| recto.waits_for_an_answer()));
    assert!(!stage.cx.simulate_close());
}

#[gpui::test]
fn no_way_out_loses_unsaved_work(cx: &mut TestAppContext) {
    type Way = (&'static str, fn(&mut Stage));
    let ways: [Way; 9] = [
        ("Ctrl+W", |stage| stage.keys("secondary-w")),
        ("Ctrl+Q", |stage| stage.keys("secondary-q")),
        ("the button of the tab", |stage| {
            stage.click(Control::CloseTab(TabId(1)));
        }),
        ("the middle button", |stage| {
            let tab = stage
                .bounds(Control::Tab(TabId(1)))
                .expect("a tab")
                .center();
            let nothing = Modifiers::default();
            stage
                .cx
                .simulate_mouse_down(tab, MouseButton::Middle, nothing);
            stage
                .cx
                .simulate_mouse_up(tab, MouseButton::Middle, nothing);
        }),
        ("the button of the window", |stage| {
            stage.click(Control::Window(WindowButton::Close));
        }),
        (
            "the button of the window on Windows",
            close_with_the_button_of_windows,
        ),
        ("the desktop", |stage| assert!(!stage.cx.simulate_close())),
        ("Ctrl+W in a presentation", |stage| {
            stage.keys("f5");
            stage.settle();
            stage.keys("secondary-w");
        }),
        ("Ctrl+Q from the menu", |stage| {
            stage.keys("f10");
            stage.settle();
            stage.keys("secondary-q");
        }),
    ];
    for (name, leave) in ways {
        let mut app = cx.new_app();
        let path = Sample::of_pages(1).file("Unsaved.pdf");
        let before = std::fs::read(&path).expect("the file");
        let mut stage = open_file(&mut app, &path);
        stage.put_into(own_frame());
        mark_words(&mut stage, 0);
        leave(&mut stage);
        stage.settle();
        assert!(stage.read(|recto| recto.waits_for_an_answer()), "{name}");
        assert!(
            stage
                .bounds(Control::Edit(EditControl::Answer(0)))
                .is_some()
        );
        stage.keys("escape");
        stage.settle();
        assert!(!stage.read(|recto| recto.waits_for_an_answer()), "{name}");
        assert!(stage.read(|recto| recto.has_unsaved_changes()), "{name}");
        assert_eq!(std::fs::read(&path).expect("the file"), before, "{name}");
        leave(&mut stage);
        stage.settle();
        stage.click(Control::Edit(EditControl::Answer(2)));
        for _ in 0..200 {
            if saved(&path).len() == 1 {
                break;
            }
            stage.cx.executor().advance_clock(Duration::from_millis(20));
            stage.cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(saved(&path).len(), 1, "{name}");
    }
}

#[gpui::test]
fn leaving_asks_every_window_before_anything_is_dropped(cx: &mut TestAppContext) {
    let first = Sample::of_pages(1).file("First.pdf");
    let mut stage = open_file(cx, &first);
    mark_words(&mut stage, 0);
    let second = stage.cx.update(|_, cx| {
        cx.open_window(WindowOptions::default(), |window, cx| {
            cx.new(|cx| Recto::new(Texts::new(Language::En), window, cx))
        })
    });
    stage.settle();
    drop(second);
    let own = stage.cx.update(|window, _| window.window_handle());
    let other = stage
        .cx
        .cx
        .windows()
        .into_iter()
        .filter(|window| *window != own)
        .find_map(|window| window.downcast::<Recto>())
        .expect("a second window");
    let path = Sample::of_pages(1).file("Second.pdf");
    other
        .update(stage.cx, |recto, window, cx| {
            recto.open(path, window, cx);
            let named = Preferences {
                author: "Ada".into(),
                ..recto.preferences().clone()
            };
            recto.set_preferences(named, cx);
        })
        .expect("the second window is there");
    stage.settle();
    stage.keys("secondary-q");
    stage.settle();
    assert!(stage.read(|recto| recto.waits_for_an_answer()));
    stage.click(Control::Edit(EditControl::Answer(0)));
    stage.settle();
    assert!(!stage.read(|recto| recto.has_unsaved_changes()));
}

#[gpui::test]
fn recovered_work_wins_over_the_last_session(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("recto-together-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let recovery = folder.join("recovery");
    let paths: Vec<PathBuf> = ["Lost.pdf", "Other.pdf"]
        .map(|name| Sample::of_pages(1).file(name))
        .into();
    {
        let mut earlier = cx.new_app();
        let mut stage = Stage::open(&mut earlier, 1280.0, 900.0);
        let (memory, kept) = (folder.clone(), recovery.clone());
        stage.cx.update(|_, cx| remember_in(&memory, cx));
        stage.change(|recto, _, _| recto.keep_recovery_copies_in(kept));
        stage.show(&paths);
        stage.keys("ctrl-tab");
        stage.ready_to_edit();
        mark_words(&mut stage, 0);
        for _ in 0..8 {
            stage.play(Duration::from_millis(600));
            std::thread::sleep(Duration::from_millis(60));
        }
        stage.cx.update(|window, _| window.remove_window());
        stage.cx.run_until_parked();
    }
    let session = recto::remembered_session(&folder);
    assert_eq!(session.paths, paths);
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let kept = recovery.clone();
    stage.change(|recto, window, cx| {
        recto.lay_asleep(session, cx);
        recto.keep_recovery_copies_in(kept);
        recto.restore_unsaved(window, cx);
    });
    stage.wait_for("the rescued document", Recto::is_ready_to_edit);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["Lost", "Other"]);
    assert_eq!(stage.read(|recto| recto.annotations().len()), 1);
    assert!(stage.read(|recto| recto.has_unsaved_changes()));
    let kept = recovery.clone();
    let second = stage.cx.update(|_, cx| {
        cx.open_window(WindowOptions::default(), |window, cx| {
            cx.new(|cx| {
                let mut recto = Recto::new(Texts::new(Language::En), window, cx);
                recto.keep_recovery_copies_in(kept);
                recto.restore_unsaved(window, cx);
                recto
            })
        })
    });
    stage.settle();
    drop(second);
    let own = stage.cx.update(|window, _| window.window_handle());
    let windows = stage.cx.cx.windows();
    for window in windows.into_iter().filter(|window| *window != own) {
        let window = window.downcast::<Recto>().expect("a window");
        let titles = window
            .update(stage.cx, |recto, _, _| recto.tab_titles())
            .expect("the window is there");
        assert!(titles.is_empty(), "{titles:?}");
    }
    assert!(std::fs::read_dir(&recovery).expect("the folder").count() > 0);
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test]
fn a_presentation_has_no_tools_and_keeps_the_changes(cx: &mut TestAppContext) {
    let path = Sample::of_pages(3).file("Talk.pdf");
    let mut stage = open_file(cx, &path);
    mark_words(&mut stage, 0);
    use_tool(&mut stage, Tool::Draw);
    stage.keys("f5");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Read);
    for key in ["d", "h", "t", "s", "enter"] {
        stage.keys(key);
        stage.settle();
        assert_eq!(stage.read(|recto| recto.mode()), Mode::Read, "{key}");
        assert!(stage.read(|recto| recto.is_presenting()), "{key}");
        assert!(!stage.read(|recto| recto.waits_for_an_answer()), "{key}");
    }
    stage.drag((500.0, 300.0), (700.0, 500.0));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.annotations().len()), 1);
    stage.keys("escape");
    stage.settle();
    assert!(stage.read(|recto| recto.has_unsaved_changes()));
    save(&mut stage);
    assert_eq!(saved(&path).len(), 1);
}

#[gpui::test]
fn letters_go_to_the_field_and_not_to_the_tools(cx: &mut TestAppContext) {
    let path = Sample::of_pages(1).file("Letters.pdf");
    let mut stage = open_file(cx, &path);
    stage.keys("f10");
    stage.settle();
    stage.keys("d");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Read);
    stage.keys("escape");
    stage.change(|recto, window, cx| recto.toggle_panel(Page::Settings, window, cx));
    stage.settle();
    for _ in 0..8 {
        stage.keys("down");
    }
    stage.settle();
    stage.cx.simulate_input("Thad");
    stage.settle();
    assert_eq!(
        stage.read(|recto| recto.preferences().author.clone()),
        "Thad"
    );
    assert_eq!(stage.read(|recto| recto.mode()), Mode::Read);
    stage.keys("escape");
    stage.keys("escape");
    stage.settle();
    mark_words(&mut stage, 0);
    save(&mut stage);
    assert_eq!(saved(&path)[0].author.as_deref(), Some("Thad"));
}

#[gpui::test]
fn a_moved_tab_keeps_its_work_and_its_save(cx: &mut TestAppContext) {
    let paths = ["One.pdf", "Two.pdf"].map(|name| Sample::of_pages(1).file(name));
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&paths);
    stage.ready_to_edit();
    mark_words(&mut stage, 0);
    stage.keys("ctrl-shift-pageup");
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["Two", "One"]);
    stage.keys("secondary-s");
    stage.keys("ctrl-shift-pagedown");
    stage.wait_for("saving", |recto| {
        !recto.has_unsaved_changes() && !recto.is_saving()
    });
    assert_eq!(stage.read(|recto| recto.tab_titles()), ["One", "Two"]);
    assert_eq!(saved(&paths[1]).len(), 1);
    assert_eq!(saved(&paths[0]).len(), 0);
}

#[gpui::test]
fn a_file_changed_elsewhere_keeps_layout_and_rotation(cx: &mut TestAppContext) {
    let path = Sample::of_pages(4).file("Elsewhere.pdf");
    let mut stage = open_file(cx, &path);
    stage.keys("secondary-6");
    turn(&mut stage, 1);
    let before = stage.read(|recto| (recto.page_layout(), recto.quarter_turns()));
    std::fs::write(&path, Sample::of_pages(6).bytes()).expect("another program writes");
    stage.wait_for("the new pages", |recto| {
        recto.page_position().is_some_and(|(_, count)| count == 6)
    });
    stage.settle();
    let after = stage.read(|recto| (recto.page_layout(), recto.quarter_turns()));
    assert_eq!(before, after);
    assert_eq!(after, (Some(PageLayout::Pairs), Some(1)));
    stage.ready_to_edit();
    mark_words(&mut stage, 0);
    assert_eq!(stage.read(|recto| recto.annotations().len()), 1);
}

#[gpui::test]
fn an_end_from_outside_keeps_the_last_change(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("recto-logout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let path = Sample::of_pages(1).file("Logout.pdf");
    let mut stage = open_file(cx, &path);
    let kept = folder.clone();
    stage.change(|recto, _, _| recto.keep_recovery_copies_in(kept));
    let (from, to) = (
        on(&mut stage, 0, 68.0, 136.0),
        on(&mut stage, 0, 262.0, 136.0),
    );
    stage.drag(from, to);
    stage.settle();
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.frame();
    assert!(!folder.exists());
    stage.quit();
    assert_eq!(std::fs::read_dir(&folder).expect("the folder").count(), 1);
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test]
fn a_picked_drawing_turns_with_its_page(cx: &mut TestAppContext) {
    let path = Sample::of_pages(2).file("Turning.pdf");
    let mut stage = open_file(cx, &path);
    use_tool(&mut stage, Tool::Draw);
    drag_on(&mut stage, 0, (120.0, 300.0), (260.0, 360.0));
    use_tool(&mut stage, Tool::Text);
    click_on(&mut stage, 0, 190.0, 330.0);
    assert!(stage.read(|recto| recto.picked_annotation().is_some()));
    stage.keys("secondary-r");
    stage.keys("secondary-r");
    assert!(stage.read(|recto| recto.picked_annotation().is_none()));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.quarter_turns()), Some(2));
    assert!(stage.read(|recto| recto.is_settled_on_pages()));
    click_on(&mut stage, 0, 190.0, 330.0);
    assert!(stage.read(|recto| recto.picked_annotation().is_some()));
}
