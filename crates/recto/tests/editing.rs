mod support;

use gpui::{Modifiers, TestAppContext, point, px};
use recto::chrome::{Mode, Shade, TabId, Tool};
use recto::edit_actions::SaveCopy;
use recto::markup::beads::{Bead, EditControl};
use recto::markup::pen::Thickness;
use recto::recto_edit::{
    Annotation, AnnotationContent, Color, EditSession, FieldValue, FontFamily, MarkupStyle,
    NewAnnotation, Picture, TextBox,
};
use recto::{Control, Page, SideView};
use recto_document::{Document, PagePoint, PageRect};
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::{Sample, Stage, file_with, form, quick_click, quick_text, signed_form};

const LEFT: f32 = (1280.0 - 793.0) / 2.0;
const TOP: f32 = 76.0;
const SCALE: f32 = 96.0 / 72.0;

fn on_page(x: f32, y: f32) -> (f32, f32) {
    (LEFT + x * SCALE, TOP + y * SCALE)
}

fn spot(x: f32, y: f32) -> gpui::Point<gpui::Pixels> {
    let (x, y) = on_page(x, y);
    point(px(x), px(y))
}

fn first_line() -> f32 {
    842.0 - 706.0
}

fn edit(control: EditControl) -> Control {
    Control::Edit(control)
}

fn open_sample<'a>(cx: &'a mut TestAppContext, pages: usize, name: &str) -> (Stage<'a>, PathBuf) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let path = Sample::of_pages(pages).file(name);
    stage.show(std::slice::from_ref(&path));
    stage.ready_to_edit();
    (stage, path)
}

fn mark_first_line(stage: &mut Stage) {
    let y = first_line();
    stage.drag(on_page(68.0, y), on_page(260.0, y));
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

fn saved_annotations(path: &Path) -> Vec<Annotation> {
    let document = Document::open(path, None).expect("the saved file opens");
    let pages = document.page_count();
    let session = EditSession::new(document);
    (0..pages)
        .flat_map(|page| session.annotations(page))
        .collect()
}

fn styles(stage: &mut Stage) -> Vec<MarkupStyle> {
    stage.read(|recto| {
        recto
            .annotations()
            .iter()
            .filter_map(|annotation| match annotation.content {
                AnnotationContent::Markup { style, .. } => Some(style),
                _ => None,
            })
            .collect()
    })
}

#[gpui::test]
fn the_bar_above_a_selection_marks_in_every_way(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 2, "Marks.pdf");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Green));
    stage.settle();
    for style in [
        MarkupStyle::Underline,
        MarkupStyle::StrikeOut,
        MarkupStyle::Squiggly,
    ] {
        mark_first_line(&mut stage);
        stage.click(edit(EditControl::MarkSelection(style)));
        stage.settle();
    }
    let mut found = styles(&mut stage);
    found.sort_by_key(|style| *style as u8);
    assert_eq!(
        found,
        [
            MarkupStyle::Highlight,
            MarkupStyle::Underline,
            MarkupStyle::StrikeOut,
            MarkupStyle::Squiggly,
        ]
    );
    let color = stage.read(|recto| {
        recto
            .annotations()
            .iter()
            .find(|annotation| {
                matches!(
                    annotation.content,
                    AnnotationContent::Markup {
                        style: MarkupStyle::Highlight,
                        ..
                    }
                )
            })
            .map(|annotation| annotation.color)
    });
    assert_eq!(color, Some(Color::new(0xb9, 0xec, 0xae)));
}

#[gpui::test]
fn the_marker_marks_while_it_is_dragged(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 2, "Marker.pdf");
    use_tool(&mut stage, Tool::Highlight);
    mark_first_line(&mut stage);
    assert_eq!(styles(&mut stage), [MarkupStyle::Highlight]);
    mark_first_line(&mut stage);
    assert_eq!(styles(&mut stage).len(), 1);
    stage.click(Control::Shade(Shade::Pink));
    mark_first_line(&mut stage);
    let colors: Vec<_> = stage.read(|recto| {
        recto
            .annotations()
            .iter()
            .map(|annotation| annotation.color)
            .collect()
    });
    assert_eq!(colors, [Color::new(0xff, 0xc2, 0xd8)]);
    stage.wait_for("the finished page", |recto| recto.is_settled_on_pages());
}

#[gpui::test]
fn undo_and_redo_go_through_every_kind_of_edit(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 2, "Undo.pdf");
    let count = |stage: &mut Stage| stage.read(|recto| recto.annotations().len());
    use_tool(&mut stage, Tool::Highlight);
    mark_first_line(&mut stage);
    use_tool(&mut stage, Tool::Draw);
    stage.drag(on_page(100.0, 300.0), on_page(250.0, 340.0));
    stage.settle();
    use_tool(&mut stage, Tool::Note);
    stage.click_at(spot(400.0, 300.0));
    stage.settle();
    stage.cx.simulate_input("Ask");
    stage.keys("escape");
    stage.settle();
    use_tool(&mut stage, Tool::Text);
    stage.click_at(spot(120.0, 400.0));
    stage.settle();
    stage.cx.simulate_input("Hello");
    stage.keys("escape");
    stage.settle();
    assert_eq!(count(&mut stage), 4);
    stage.keys("secondary-z");
    assert_eq!(count(&mut stage), 3);
    stage.click(Control::Undo);
    stage.keys("secondary-z");
    assert_eq!(count(&mut stage), 1);
    stage.keys("secondary-z");
    stage.keys("secondary-z");
    assert_eq!(count(&mut stage), 0);
    assert!(!stage.read(|recto| recto.has_unsaved_changes()));
    for expected in 1..=4 {
        stage.keys("secondary-shift-z");
        assert_eq!(count(&mut stage), expected);
    }
    stage.keys("secondary-y");
    assert_eq!(count(&mut stage), 4);
}

#[gpui::test]
fn strokes_written_together_become_one_drawing(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Draw.pdf");
    use_tool(&mut stage, Tool::Draw);
    stage.click(edit(EditControl::Tray(Bead::Thickness(Thickness::Thick))));
    for x in [100.0, 120.0, 140.0] {
        stage.drag(on_page(x, 300.0), on_page(x + 15.0, 330.0));
        stage.frame();
    }
    let strokes = |stage: &mut Stage| {
        stage.read(|recto| {
            recto
                .annotations()
                .iter()
                .filter_map(|annotation| match &annotation.content {
                    AnnotationContent::Ink { strokes, width } => Some((strokes.len(), *width)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(strokes(&mut stage), [(3, 5.0)]);
    stage.keys("secondary-z");
    assert_eq!(strokes(&mut stage), [(2, 5.0)]);
    stage.play(Duration::from_secs(3));
    stage.drag(on_page(160.0, 300.0), on_page(180.0, 330.0));
    stage.settle();
    assert_eq!(strokes(&mut stage).len(), 2);
}

#[gpui::test]
fn text_is_typed_changed_moved_and_removed(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Text.pdf");
    use_tool(&mut stage, Tool::Text);
    stage.click_at(spot(120.0, 400.0));
    stage.settle();
    stage.cx.simulate_input("shut and ß");
    stage.click(edit(EditControl::Bar(Bead::Family(FontFamily::Serif))));
    stage.click(edit(EditControl::Bar(Bead::Larger)));
    stage.click(edit(EditControl::Bar(Bead::Shade(Shade::Pink))));
    stage.keys("escape");
    stage.settle();
    let text = |stage: &mut Stage| {
        stage.read(|recto| {
            recto.annotations().first().map(|annotation| {
                let AnnotationContent::Text(text) = &annotation.content else {
                    panic!("not a text box");
                };
                (text.clone(), annotation.color)
            })
        })
    };
    let (before, color) = text(&mut stage).expect("a text box");
    assert_eq!(before.text, "shut and ß");
    assert_eq!((before.font, before.size), (FontFamily::Serif, 16.0));
    assert_eq!(color, Color::new(0xd6, 0x33, 0x2a));

    stage.click(Control::Pen);
    stage.settle();
    stage.click_at(spot(130.0, 400.0));
    stage.settle();
    assert!(stage.read(|recto| recto.picked_annotation().is_some()));
    stage.drag(on_page(130.0, 400.0), on_page(180.0, 460.0));
    stage.settle();
    let (moved, _) = text(&mut stage).expect("a text box");
    assert!((moved.area.left - before.area.left - 50.0).abs() < 0.6);
    assert!((moved.area.top - before.area.top - 60.0).abs() < 0.6);
    stage.keys("right");
    stage.keys("shift-down");
    let (nudged, _) = text(&mut stage).expect("a text box");
    assert!((nudged.area.left - moved.area.left - 1.0).abs() < 0.01);
    assert!((nudged.area.top - moved.area.top - 10.0).abs() < 0.01);
    stage.click(edit(EditControl::Bar(Bead::Larger)));
    stage.settle();
    let (larger, _) = text(&mut stage).expect("a text box");
    assert!(larger.size > nudged.size);
    assert!(larger.area.width() > nudged.area.width() * 1.05);
    assert!(larger.area.height() < larger.size * 2.0);
    stage.keys("enter");
    stage.settle();
    stage.cx.simulate_input("!");
    stage.keys("escape");
    stage.settle();
    assert_eq!(
        text(&mut stage).map(|(text, _)| text.text).as_deref(),
        Some("shut and ß!")
    );
    stage.click_at(spot(190.0, 470.0));
    stage.settle();
    stage.keys("delete");
    assert!(text(&mut stage).is_none());
}

#[gpui::test]
fn spaces_at_the_end_of_a_text_box_change_no_width(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Spaces.pdf");
    let mut boxes = Vec::new();
    for (row, text) in ["Hello", "Hello     "].into_iter().enumerate() {
        use_tool(&mut stage, Tool::Text);
        stage.click_at(spot(120.0, 400.0 + row as f32 * 60.0));
        stage.settle();
        stage.cx.simulate_input(text);
        stage.keys("escape");
        stage.settle();
    }
    for annotation in stage.read(|recto| recto.annotations()) {
        if let AnnotationContent::Text(text) = annotation.content {
            boxes.push((text.text, text.area.width(), text.area.height()));
        }
    }
    let [plain, spaced] = &boxes[..] else {
        panic!("two text boxes, not {boxes:?}");
    };
    assert_eq!(
        (plain.0.as_str(), spaced.0.as_str()),
        ("Hello", "Hello     ")
    );
    assert!((plain.1 - spaced.1).abs() < 0.01, "{boxes:?}");
    assert_eq!(plain.2, spaced.2);
}

#[gpui::test]
fn the_bar_of_an_object_keeps_its_size_while_it_fades(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Fading bar.pdf");
    stage.cx.simulate_accessibility_activation();
    use_tool(&mut stage, Tool::Text);
    stage.click_at(spot(120.0, 400.0));
    stage.cx.simulate_input("Hello");
    stage.settle();
    let size_on_bar = |stage: &mut Stage| {
        let tree = stage.cx.update(|window, _| window.debug_a11y_tree_json())?;
        let tree: Vec<&str> = tree.split('{').collect();
        let node = tree.iter().find(|node| node.contains("\"Text size\""))?;
        let mut digits = node.split('"').filter_map(|part| part.parse::<u32>().ok());
        digits.next_back()
    };
    assert_eq!(size_on_bar(&mut stage), Some(14));
    stage.keys("escape");
    let mut fading = 0;
    while let Some(size) = size_on_bar(&mut stage) {
        assert_eq!(size, 14);
        fading += 1;
        stage.frame();
    }
    assert!(fading > 5, "the bar fades, {fading} frames");
}

#[gpui::test]
fn an_empty_note_or_text_leaves_nothing_behind(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Empty.pdf");
    for tool in [Tool::Note, Tool::Text] {
        use_tool(&mut stage, tool);
        stage.click_at(spot(300.0, 400.0));
        stage.settle();
        stage.keys("escape");
        stage.settle();
    }
    assert!(stage.read(|recto| recto.annotations().is_empty()));
    assert!(!stage.read(|recto| recto.has_unsaved_changes()));
}

#[gpui::test]
fn a_mark_gets_a_comment_and_a_new_color(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Comment.pdf");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    stage.click_at(spot(120.0, first_line()));
    stage.settle();
    stage.click(edit(EditControl::Bar(Bead::Comment)));
    stage.settle();
    stage.cx.simulate_input("Important");
    stage.keys("secondary-enter");
    stage.settle();
    stage.click_at(spot(120.0, first_line()));
    stage.settle();
    stage.keys("escape");
    stage.settle();
    stage.click_at(spot(120.0, first_line()));
    stage.settle();
    stage.click(edit(EditControl::Bar(Bead::Shade(Shade::Blue))));
    stage.settle();
    let found = stage.read(|recto| recto.annotations());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].comment, "Important");
    assert_eq!(found[0].color, Color::new(0xb7, 0xd9, 0xff));
}

#[gpui::test]
fn a_drawing_is_resized_at_its_corner(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Resize.pdf");
    use_tool(&mut stage, Tool::Draw);
    stage.drag(on_page(100.0, 300.0), on_page(200.0, 350.0));
    stage.settle();
    stage.click(Control::Pen);
    stage.settle();
    stage.click_at(spot(150.0, 325.0));
    stage.settle();
    let area = |stage: &mut Stage| {
        stage
            .read(|recto| recto.annotations().first()?.content.area())
            .expect("a drawing")
    };
    let before = area(&mut stage);
    stage.drag(
        on_page(before.right, before.bottom),
        on_page(before.right + 100.0, before.bottom + 50.0),
    );
    stage.settle();
    let after = area(&mut stage);
    assert!(
        (after.width() / before.width() - 2.0).abs() < 0.05,
        "{after:?}"
    );
    assert!((after.left - before.left).abs() < 0.6);
    stage.keys("secondary-z");
    assert!((area(&mut stage).width() - before.width()).abs() < 0.01);
}

#[gpui::test]
fn a_signature_is_drawn_kept_and_placed_again(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Sign.pdf");
    let folder = std::env::temp_dir().join(format!("recto-sign-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let kept = folder.clone();
    stage.change(|recto, _, _| recto.keep_signatures_in(kept));
    use_tool(&mut stage, Tool::Signature);
    assert!(stage.read(|recto| recto.is_signing()));
    stage.drag((520.0, 360.0), (700.0, 420.0));
    stage.frame();
    stage.click(edit(EditControl::RememberSignature));
    stage.click(edit(EditControl::PlaceSignature));
    stage.settle();
    assert!(!stage.read(|recto| recto.is_signing()));
    assert_eq!(
        stage.read(|recto| recto.names_of_annotations()),
        ["Signature"]
    );
    assert!(stage.read(|recto| recto.picked_annotation().is_some()));
    stage.click_at(spot(200.0, 600.0));
    stage.settle();
    assert!(stage.read(|recto| recto.picked_annotation().is_none()));
    assert_eq!(stage.read(|recto| recto.annotations().len()), 1);
    stage.click_at(spot(200.0, 600.0));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.annotations().len()), 2);
    std::thread::sleep(Duration::from_millis(100));
    let files: Vec<_> = std::fs::read_dir(&folder)
        .expect("the folder")
        .flatten()
        .collect();
    assert_eq!(files.len(), 1);
    stage.keys("escape");
    stage.click(Control::Tool(Tool::Signature));
    stage.settle();
    stage.click(edit(EditControl::ForgetSignature(0)));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.signature_count()), 0);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(std::fs::read_dir(&folder).expect("the folder").count(), 0);
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test]
fn a_typed_signature_becomes_a_picture(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Typed.pdf");
    use_tool(&mut stage, Tool::Signature);
    stage.click(edit(EditControl::SignatureWay(1)));
    stage.settle();
    stage.cx.simulate_input("Lena Berger");
    stage.frame();
    stage.keys("f9");
    stage.settle();
    assert!(stage.bounds(edit(EditControl::ShowAnnotations)).is_none());
    stage.keys("enter");
    stage.settle();
    assert!(!stage.read(|recto| recto.is_signing()));
    let found: Vec<_> = stage.read(|recto| {
        recto
            .annotations()
            .iter()
            .map(|found| format!("{:?}", found.content))
            .collect()
    });
    assert!(
        found.len() == 1 && found[0].contains("picture: Some"),
        "{found:?}"
    );
}

#[gpui::test]
fn the_list_tells_signatures_from_other_pictures(cx: &mut TestAppContext) {
    let picture = Picture::from_rgba(2, 1, vec![0, 0, 0, 255, 0, 0, 0, 255]).expect("a picture");
    let content = |top: f32| AnnotationContent::Picture {
        area: PageRect {
            left: 80.0,
            top,
            right: 160.0,
            bottom: top + 40.0,
        },
        picture: Some(picture.clone()),
    };
    let document = Document::from_bytes(Sample::of_pages(1).bytes(), None).expect("it opens");
    let mut session = EditSession::new(document);
    session
        .add_annotation(NewAnnotation::new(0, content(100.0)))
        .expect("a stamp");
    session
        .add_annotation(NewAnnotation::new(0, content(200.0)).as_signature())
        .expect("a signature");
    let bytes = session.snapshot().to_bytes().expect("the file");
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[file_with("Stamps.pdf", &bytes)]);
    stage.ready_to_edit();
    assert_eq!(
        stage.read(|recto| recto.names_of_annotations()),
        ["Picture", "Signature"]
    );
}

#[gpui::test]
fn escape_leaves_the_signature_panel_from_every_way(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Leave.pdf");
    for way in 0..3 {
        use_tool(&mut stage, Tool::Signature);
        assert!(stage.read(|recto| recto.is_signing()));
        stage.click(edit(EditControl::SignatureWay(way)));
        stage.settle();
        stage.keys("tab shift-tab escape");
        stage.settle();
        assert!(!stage.read(|recto| recto.is_signing()), "way {way}");
        use_tool(&mut stage, Tool::Draw);
    }
    assert_eq!(stage.read(|recto| recto.annotations().len()), 0);
}

#[gpui::test]
fn saving_writes_the_file_and_clears_the_mark_on_the_tab(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 2, "Save.pdf");
    let original = std::fs::read(&path).expect("the file");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    assert!(stage.read(|recto| recto.has_unsaved_changes()));
    stage.keys("secondary-s");
    stage.wait_for("saving", |recto| !recto.has_unsaved_changes());
    assert_eq!(
        stage.read(|recto| recto.message()).as_deref(),
        Some("Saved")
    );
    let saved = std::fs::read(&path).expect("the file");
    assert!(saved.starts_with(&original) && saved.len() > original.len());
    let shown = stage.read(|recto| recto.file_size());
    assert_eq!(shown, Some(saved.len() as u64));
    assert_eq!(saved_annotations(&path).len(), 1);
    stage.keys("secondary-z");
    assert!(stage.read(|recto| recto.has_unsaved_changes()));
    stage.keys("secondary-s");
    stage.wait_for("saving again", |recto| !recto.has_unsaved_changes());
    assert_eq!(std::fs::read(&path).expect("the file"), original);
}

#[gpui::test]
fn save_as_moves_on_and_a_copy_does_not(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 1, "Original.pdf");
    let original = std::fs::read(&path).expect("the file");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    let copy = path.with_file_name("Copy");
    stage.change(|_, window, cx| {
        window.dispatch_action(Box::new(SaveCopy), cx);
    });
    let target = copy.clone();
    stage
        .cx
        .simulate_new_path_selection(|_| Some(target.clone()));
    stage.settle();
    std::thread::sleep(Duration::from_millis(100));
    stage.settle();
    assert_eq!(saved_annotations(&copy.with_extension("pdf")).len(), 1);
    assert!(stage.read(|recto| recto.has_unsaved_changes()));
    assert_eq!(
        stage.read(|recto| recto.current_title()).as_deref(),
        Some("Original")
    );

    let other = path.with_file_name("Other.pdf");
    stage.keys("secondary-shift-s");
    let target = other.clone();
    stage
        .cx
        .simulate_new_path_selection(|_| Some(target.clone()));
    stage.wait_for("saving", |recto| !recto.has_unsaved_changes());
    assert_eq!(
        stage.read(|recto| recto.current_title()).as_deref(),
        Some("Other")
    );
    assert_eq!(saved_annotations(&other).len(), 1);
    assert_eq!(std::fs::read(&path).expect("the file"), original);
}

#[gpui::test]
fn closing_a_tab_asks_about_unsaved_changes(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 1, "Close.pdf");
    let original = std::fs::read(&path).expect("the file");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    stage.click(Control::CloseTab(TabId(1)));
    stage.settle();
    assert_eq!(
        stage.read(|recto| recto.question()).as_deref(),
        Some("Save changes to “Close”?")
    );
    stage.keys("escape");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.question()), None);
    assert_eq!(stage.read(|recto| recto.tab_titles()).len(), 1);
    stage.keys("secondary-w");
    stage.settle();
    stage.click(edit(EditControl::Answer(0)));
    stage.settle();
    assert!(stage.read(|recto| recto.tab_titles().is_empty()));
    assert_eq!(std::fs::read(&path).expect("the file"), original);
}

#[gpui::test]
fn enter_saves_and_closes(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 1, "Enter.pdf");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    stage.keys("secondary-w");
    stage.settle();
    stage.keys("enter");
    stage.wait_for("closing", |recto| recto.tab_titles().is_empty());
    assert_eq!(saved_annotations(&path).len(), 1);
}

#[gpui::test]
fn closing_the_window_saves_every_document(cx: &mut TestAppContext) {
    let (mut stage, first) = open_sample(cx, 1, "First.pdf");
    let second = Sample::of_pages(1).file("Second.pdf");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    stage.show(std::slice::from_ref(&second));
    stage.ready_to_edit();
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Blue));
    stage.settle();
    assert!(!stage.cx.simulate_close());
    stage.settle();
    assert_eq!(
        stage.read(|recto| recto.question()).as_deref(),
        Some("Save changes to 2 documents?")
    );
    stage.cx.simulate_keystrokes("enter");
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(5));
        stage.cx.run_until_parked();
    }
    assert_eq!(saved_annotations(&first).len(), 1);
    assert_eq!(saved_annotations(&second).len(), 1);
}

#[gpui::test]
fn a_window_without_changes_closes_at_once(cx: &mut TestAppContext) {
    let (stage, _) = open_sample(cx, 1, "Plain.pdf");
    assert!(stage.cx.simulate_close());
}

fn foreign_change(path: &Path, pages: usize) {
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(path, Sample::of_pages(pages).bytes()).expect("a foreign change");
}

#[gpui::test]
fn a_file_changed_elsewhere_is_loaded_again(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 5, "Paper.pdf");
    stage.keys("pagedown");
    stage.settle();
    foreign_change(&path, 7);
    stage.wait_for("reloading", |recto| {
        recto.page_position().is_some_and(|(_, count)| count == 7)
    });
    assert_eq!(stage.read(|recto| recto.page_position()), Some((1, 7)));
    assert_eq!(
        stage.read(|recto| recto.message()).as_deref(),
        Some("Document reloaded")
    );
    stage.ready_to_edit();
    mark_first_line(&mut stage);
}

#[gpui::test]
fn a_foreign_change_never_costs_own_changes(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 2, "Both.pdf");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    foreign_change(&path, 3);
    stage.wait_for("the question", |recto| recto.question().is_some());
    assert_eq!(
        stage.read(|recto| recto.question()).as_deref(),
        Some("“Both” was changed by another program")
    );
    stage.settle();
    stage.click(edit(EditControl::Answer(1)));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.annotations().len()), 1);
    stage.keys("secondary-s");
    stage.wait_for("the second question", |recto| recto.question().is_some());
    stage.settle();
    let foreign = std::fs::read(&path).expect("the file");
    assert_eq!(foreign, Sample::of_pages(3).bytes());
    stage.click(edit(EditControl::Answer(1)));
    stage.wait_for("overwriting", |recto| !recto.has_unsaved_changes());
    assert_eq!(saved_annotations(&path).len(), 1);
}

#[gpui::test]
fn a_deleted_file_is_written_again(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 1, "Gone.pdf");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    std::fs::remove_file(&path).expect("deleted");
    stage.play(Duration::from_secs(5));
    let message = stage.read(|recto| recto.message()).unwrap_or_default();
    assert!(message.contains("was moved or deleted"), "{message}");
    stage.keys("secondary-s");
    stage.wait_for("saving", |recto| !recto.has_unsaved_changes());
    assert_eq!(saved_annotations(&path).len(), 1);
}

#[cfg(unix)]
#[gpui::test]
fn a_write_protected_file_offers_another_name(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let (mut stage, path) = open_sample(cx, 1, "Protected.pdf");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).expect("protected");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    stage.keys("secondary-s");
    stage.wait_for("the question", |recto| recto.question().is_some());
    assert_eq!(
        stage.read(|recto| recto.question()).as_deref(),
        Some("“Protected” was not saved")
    );
    stage.settle();
    stage.click(edit(EditControl::Answer(1)));
    let other = path.with_file_name("Free.pdf");
    let target = other.clone();
    stage
        .cx
        .simulate_new_path_selection(|_| Some(target.clone()));
    stage.wait_for("saving", |recto| !recto.has_unsaved_changes());
    assert_eq!(saved_annotations(&other).len(), 1);
}

#[gpui::test]
fn work_survives_a_crash(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("recto-crash-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let path = {
        let (mut stage, path) = open_sample(cx, 2, "Crash.pdf");
        let kept = folder.clone();
        stage.change(|recto, _, _| recto.keep_recovery_copies_in(kept));
        mark_first_line(&mut stage);
        stage.click(Control::MarkWith(Shade::Yellow));
        stage.settle();
        use_tool(&mut stage, Tool::Text);
        stage.click_at(spot(120.0, 400.0));
        stage.settle();
        stage.cx.simulate_input("not finished yet");
        for _ in 0..8 {
            stage.play(Duration::from_millis(600));
            std::thread::sleep(Duration::from_millis(60));
        }
        stage.cx.update(|window, _| window.remove_window());
        stage.cx.run_until_parked();
        path
    };
    let original = std::fs::read(&path).expect("the file");
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let kept = folder.clone();
    stage.change(|recto, window, cx| {
        recto.keep_recovery_copies_in(kept);
        recto.restore_unsaved(window, cx);
    });
    stage.wait_for("the rescued document", |recto| {
        recto.tab_titles().len() == 1 && recto.is_ready_to_edit()
    });
    let texts: Vec<String> = stage.read(|recto| {
        recto
            .annotations()
            .iter()
            .filter_map(|annotation| match &annotation.content {
                AnnotationContent::Text(text) => Some(text.text.clone()),
                _ => None,
            })
            .collect()
    });
    assert_eq!(texts, ["not finished yet"]);
    assert_eq!(stage.read(|recto| recto.annotations().len()), 2);
    assert!(stage.read(|recto| recto.has_unsaved_changes()));
    assert_eq!(std::fs::read(&path).expect("the file"), original);
    stage.keys("secondary-s");
    stage.wait_for("saving", |recto| !recto.has_unsaved_changes());
    assert_eq!(saved_annotations(&path).len(), 2);
    stage.play(Duration::from_secs(3));
    std::thread::sleep(Duration::from_millis(100));
    stage.play(Duration::from_secs(3));
    assert_eq!(std::fs::read_dir(&folder).expect("the folder").count(), 0);
    let _ = std::fs::remove_dir_all(folder);
}

fn open_form<'a>(cx: &'a mut TestAppContext, bytes: &[u8], name: &str) -> (Stage<'a>, PathBuf) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let path = file_with(name, bytes);
    stage.show(std::slice::from_ref(&path));
    stage.ready_to_edit();
    (stage, path)
}

fn value(stage: &mut Stage, name: &str) -> String {
    let values = stage.read(|recto| recto.field_values());
    values
        .into_iter()
        .find(|(known, _)| known == name)
        .map(|(_, value)| value)
        .unwrap_or_else(|| panic!("no field {name}"))
}

fn active(stage: &mut Stage) -> Option<String> {
    stage.read(|recto| recto.active_field().map(|field| field.name.clone()))
}

#[gpui::test]
fn a_form_is_filled_in_with_the_keyboard_alone(cx: &mut TestAppContext) {
    let (mut stage, path) = open_form(cx, &form(), "Form.pdf");
    stage.keys("tab");
    stage.settle();
    assert_eq!(active(&mut stage).as_deref(), Some("name"));
    stage.cx.simulate_input("Lena Berger");
    stage.keys("tab");
    stage.settle();
    assert_eq!(value(&mut stage, "name"), "Lena Berger");
    assert_eq!(active(&mut stage).as_deref(), Some("remarks"));
    stage.cx.simulate_input("One");
    stage.keys("enter");
    stage.cx.simulate_input("Two");
    stage.keys("tab");
    stage.settle();
    assert_eq!(value(&mut stage, "remarks"), "One\nTwo");
    assert_eq!(active(&mut stage).as_deref(), Some("agree"));
    stage.keys("space");
    assert_eq!(value(&mut stage, "agree"), "Yes");
    stage.keys("tab");
    stage.settle();
    assert_eq!(active(&mut stage).as_deref(), Some("country"));
    stage.keys("down");
    stage.keys("enter");
    stage.settle();
    assert_eq!(value(&mut stage, "country"), "Poland");
    stage.keys("shift-tab");
    stage.settle();
    assert_eq!(active(&mut stage).as_deref(), Some("agree"));
    stage.keys("secondary-z");
    assert_eq!(value(&mut stage, "country"), "Austria");
    stage.keys("secondary-s");
    stage.wait_for("saving", |recto| !recto.has_unsaved_changes());
    let session = EditSession::new(Document::open(&path, None).expect("opens"));
    let name = session
        .fields()
        .into_iter()
        .find(|field| field.name == "name");
    assert_eq!(
        name.map(|field| field.value),
        Some(FieldValue::Text("Lena Berger".into()))
    );
}

#[gpui::test]
fn escape_keeps_what_was_typed_and_undo_takes_it_back(cx: &mut TestAppContext) {
    let (mut stage, _) = open_form(cx, &form(), "Escape.pdf");
    stage.keys("tab");
    stage.cx.simulate_input("Lena");
    stage.keys("escape");
    stage.settle();
    assert_eq!(value(&mut stage, "name"), "Lena");
    assert_eq!(active(&mut stage), None);
    stage.keys("secondary-z");
    stage.settle();
    assert_eq!(value(&mut stage, "name"), "");
    assert!(!stage.read(|recto| recto.has_unsaved_changes()));
}

#[gpui::test]
fn required_fields_are_mentioned_after_saving(cx: &mut TestAppContext) {
    let (mut stage, _) = open_form(cx, &form(), "Required.pdf");
    stage.keys("tab");
    stage.keys("tab");
    stage.settle();
    stage.cx.simulate_input("Only a remark");
    stage.keys("secondary-s");
    stage.wait_for("saving", |recto| !recto.has_unsaved_changes());
    stage.settle();
    let message = stage.read(|recto| recto.message()).unwrap_or_default();
    assert!(message.contains("1 required field is empty"), "{message}");
    stage.click(edit(EditControl::Strip));
    stage.settle();
    assert_eq!(active(&mut stage).as_deref(), Some("name"));
}

fn message_after_filling_in(cx: &mut TestAppContext, bytes: &[u8]) -> Option<String> {
    let (mut stage, _) = open_form(cx, bytes, "Sums.pdf");
    stage.keys("tab");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.message()), None);
    stage.cx.simulate_input("12");
    stage.keys("tab");
    stage.settle();
    assert_eq!(value(&mut stage, "name"), "12");
    stage
        .read(|recto| recto.message())
        .map(|message| message.to_string())
}

#[gpui::test]
fn sums_in_the_xfa_part_are_mentioned_once_a_field_is_filled_in(cx: &mut TestAppContext) {
    let template = |script: &str| {
        format!(
            "<template><field name=\"remarks\"><calculate>{script}</calculate></field></template>"
        )
    };
    let sums = support::form_with_template(&template("<script>Sum(name)</script>"));
    let message = message_after_filling_in(&mut cx.new_app(), &sums).unwrap_or_default();
    assert!(message.contains("Check the totals"), "{message}");
    let without_sums = support::form_with_template(&template(""));
    assert_eq!(
        message_after_filling_in(&mut cx.new_app(), &without_sums),
        None
    );
    assert_eq!(message_after_filling_in(cx, &form()), None);
}

#[gpui::test]
fn typing_is_undone_word_by_word_and_then_with_the_document(cx: &mut TestAppContext) {
    let (mut stage, _) = open_form(cx, &form(), "Words.pdf");
    stage.keys("tab");
    stage.cx.simulate_input("first");
    stage.keys("tab");
    stage.settle();
    for letter in "one two".chars() {
        stage.cx.simulate_input(&letter.to_string());
    }
    stage.keys("secondary-z");
    stage.keys("tab");
    stage.settle();
    assert_eq!(value(&mut stage, "remarks"), "one ");
    stage.keys("shift-tab");
    stage.settle();
    stage.keys("secondary-z");
    assert_eq!(value(&mut stage, "remarks"), "");
    stage.keys("secondary-z");
    assert_eq!(value(&mut stage, "name"), "");
}

#[gpui::test]
fn searching_finds_what_was_typed(cx: &mut TestAppContext) {
    let (mut stage, _) = open_form(cx, &form(), "Search.pdf");
    stage.keys("tab");
    stage.cx.simulate_input("Schönbrunn");
    stage.keys("tab");
    stage.settle();
    stage.keys("escape");
    use_tool(&mut stage, Tool::Text);
    stage.click_at(point(px(640.0), px(700.0)));
    stage.settle();
    stage.cx.simulate_input("near SCHONBRUNN");
    stage.keys("escape");
    stage.settle();
    stage.keys("secondary-f");
    stage.cx.simulate_input("schönb");
    stage.wait_for("two hits", |recto| recto.hit_position() == Some((0, 2)));
}

#[gpui::test]
fn a_document_without_text_says_so(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&[Sample::without_text().file("Scan.pdf")]);
    stage.ready_to_edit();
    stage.keys("secondary-f");
    stage.cx.simulate_input("fox");
    stage.wait_for("the explanation", |recto| {
        recto
            .message()
            .is_some_and(|message| message.contains("no searchable text"))
    });
}

#[gpui::test]
fn a_signed_document_warns_before_it_is_changed(cx: &mut TestAppContext) {
    let (mut stage, path) = open_form(cx, &signed_form(), "Signed.pdf");
    let original = std::fs::read(&path).expect("the file");
    stage.keys("tab");
    stage.settle();
    let message = stage.read(|recto| recto.message()).unwrap_or_default();
    assert!(message.contains("digitally signed"), "{message}");
    stage.cx.simulate_input("Lena");
    stage.keys("secondary-s");
    stage.settle();
    assert_eq!(
        stage.read(|recto| recto.question()).as_deref(),
        Some("This document is digitally signed")
    );
    assert_eq!(std::fs::read(&path).expect("the file"), original);
    stage.click(edit(EditControl::Answer(1)));
    stage.wait_for("saving", |recto| !recto.has_unsaved_changes());
    assert!(
        std::fs::read(&path)
            .expect("the file")
            .starts_with(&original)
    );
}

fn document_info(cx: &mut TestAppContext, bytes: &[u8]) -> String {
    let (mut stage, _) = open_form(cx, bytes, "Info.pdf");
    stage.cx.simulate_accessibility_activation();
    stage.change(|recto, window, cx| recto.toggle_panel(Page::Info, window, cx));
    stage.settle();
    stage
        .cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap_or_default()
}

#[gpui::test]
fn a_signature_is_named_in_the_document_info_as_not_checked(cx: &mut TestAppContext) {
    let signed = document_info(&mut cx.new_app(), &signed_form());
    assert!(signed.contains("Digital signature"), "{signed}");
    assert!(signed.contains("Present, not checked"), "{signed}");
    let plain = document_info(cx, &form());
    assert!(plain.contains("Page size"), "{plain}");
    assert!(!plain.contains("ignature"), "{plain}");
}

fn annotated_file() -> PathBuf {
    let document = Document::from_bytes(Sample::of_pages(30).bytes(), None).expect("a document");
    let mut session = EditSession::new(document);
    let line = |page: usize| {
        let area = PageRect {
            left: 72.0,
            top: 124.0,
            right: 200.0,
            bottom: 142.0,
        };
        NewAnnotation::new(page, AnnotationContent::highlight([area]))
    };
    session.add_annotation(line(0)).expect("added");
    session
        .add_annotation(line(12).with_comment("Look here"))
        .expect("added");
    let position = PagePoint { x: 300.0, y: 300.0 };
    let note = NewAnnotation::new(20, AnnotationContent::Note { position });
    session
        .add_annotation(note.with_comment("A thought"))
        .expect("added");
    let text = AnnotationContent::Text(TextBox {
        area: PageRect {
            left: 100.0,
            top: 300.0,
            right: 250.0,
            bottom: 320.0,
        },
        text: "Typed earlier".into(),
        font: FontFamily::Sans,
        size: 12.0,
        alignment: Default::default(),
    });
    session
        .add_annotation(NewAnnotation::new(20, text))
        .expect("added");
    let bytes = session.snapshot().to_bytes().expect("bytes");
    file_with("Annotated.pdf", &bytes)
}

#[gpui::test]
fn the_list_leads_to_every_annotation(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&[annotated_file()]);
    stage.ready_to_edit();
    stage.keys("f9");
    stage.settle();
    stage.click(edit(EditControl::ShowAnnotations));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.side_view()), SideView::Annotations);
    assert_eq!(stage.read(|recto| recto.listed_annotations()), 4);
    let ids: Vec<_> = stage.read(|recto| {
        recto
            .annotations()
            .iter()
            .map(|annotation| annotation.id)
            .collect()
    });
    stage.click(edit(EditControl::Annotation(ids[2])));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((20, 30)));
    stage.keys("escape");
    stage.settle();
    stage.click(edit(EditControl::Annotation(ids[1])));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((12, 30)));
    stage.keys("delete");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.listed_annotations()), 3);
    assert!(
        !stage
            .read(|recto| recto.annotations())
            .iter()
            .any(|found| found.id == ids[1])
    );
}

#[gpui::test]
fn letters_choose_tools_and_mark_the_selection(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Letters.pdf");
    stage.keys("d");
    stage.settle();
    assert_eq!(
        stage.read(|recto| (recto.mode(), recto.tool())),
        (Mode::Markup, Tool::Draw)
    );
    stage.keys("escape");
    stage.keys("escape");
    stage.settle();
    mark_first_line(&mut stage);
    stage.keys("shift-left");
    stage.keys("k");
    stage.settle();
    assert_eq!(styles(&mut stage), [MarkupStyle::StrikeOut]);
    stage.keys("n");
    stage.settle();
    stage.keys("enter");
    stage.settle();
    stage.cx.simulate_input("a note with n and d and h");
    stage.keys("escape");
    stage.settle();
    let comments: Vec<_> = stage.read(|recto| {
        recto
            .annotations()
            .iter()
            .map(|annotation| annotation.comment.clone())
            .filter(|comment| !comment.is_empty())
            .collect()
    });
    assert_eq!(comments, ["a note with n and d and h"]);
}

#[gpui::test]
fn every_part_of_editing_has_a_name(cx: &mut TestAppContext) {
    let (mut stage, _) = open_form(cx, &form(), "Names.pdf");
    stage.cx.simulate_accessibility_activation();
    stage.settle();
    mark_first_line(&mut stage);
    let tree = |stage: &mut Stage| {
        stage
            .cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap_or_default()
    };
    let shown = tree(&mut stage);
    for name in [
        "Full name, Required",
        "remarks",
        "agree",
        "country",
        "Austria",
    ] {
        assert!(shown.contains(name), "{name} is missing");
    }
    use_tool(&mut stage, Tool::Underline);
    let shown = tree(&mut stage);
    for name in ["Strike out", "Squiggly underline", "Black", "Red"] {
        assert!(shown.contains(name), "{name} is missing");
    }
}

#[gpui::test]
fn a_page_at_rest_with_edits_asks_for_no_frames(cx: &mut TestAppContext) {
    let (mut stage, _) = open_form(cx, &form(), "Rest.pdf");
    stage.keys("tab");
    stage.cx.simulate_input("Lena");
    stage.keys("tab");
    stage.settle();
    stage.keys("escape");
    use_tool(&mut stage, Tool::Draw);
    stage.drag((500.0, 600.0), (700.0, 640.0));
    stage.keys("escape");
    stage.keys("escape");
    for _ in 0..4 {
        stage.play(Duration::from_secs(4));
        std::thread::sleep(Duration::from_millis(150));
    }
    let asked: usize = (0..100).map(|_| stage.frame()).sum();
    assert_eq!(asked, 0);
}

fn wait_for_the_recovery_copy(stage: &mut Stage) {
    for _ in 0..8 {
        stage.play(Duration::from_millis(600));
        std::thread::sleep(Duration::from_millis(60));
    }
}

fn crash_with_marks_in(cx: &mut TestAppContext, folder: &Path, files: &[PathBuf]) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let kept = folder.to_owned();
    stage.change(|recto, _, _| recto.keep_recovery_copies_in(kept));
    for file in files {
        stage.show(std::slice::from_ref(file));
        stage.ready_to_edit();
        mark_first_line(&mut stage);
        stage.click(Control::MarkWith(Shade::Yellow));
        stage.settle();
    }
    wait_for_the_recovery_copy(&mut stage);
    stage.cx.update(|window, _| window.remove_window());
    stage.cx.run_until_parked();
}

fn recovery_folder(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("recto-recovery-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

#[gpui::test(iterations = 8)]
fn recovered_work_survives_when_the_same_file_is_still_opening(cx: &mut TestAppContext) {
    let folder = recovery_folder("race");
    let first = Sample::of_pages(1).file("Race first.pdf");
    let crashed = Sample::of_pages(2).file("Race crashed.pdf");
    crash_with_marks_in(cx, &folder, std::slice::from_ref(&crashed));
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let kept = folder.clone();
    let paths = [first, crashed];
    stage.change(|recto, window, cx| {
        for path in paths {
            recto.open(path, window, cx);
        }
        recto.keep_recovery_copies_in(kept);
        recto.restore_unsaved(window, cx);
    });
    stage.ready_to_edit();
    stage.play(Duration::from_secs(6));
    assert_eq!(stage.read(|recto| recto.annotations().len()), 1);
    assert!(stage.read(|recto| recto.has_unsaved_changes()));
    assert_eq!(std::fs::read_dir(&folder).expect("the folder").count(), 1);
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test]
fn closing_a_recovered_tab_in_the_background_asks_first(cx: &mut TestAppContext) {
    let folder = recovery_folder("background");
    let files = [
        Sample::of_pages(1).file("Behind.pdf"),
        Sample::of_pages(1).file("Front.pdf"),
    ];
    crash_with_marks_in(cx, &folder, &files);
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let kept = folder.clone();
    stage.change(|recto, window, cx| {
        recto.keep_recovery_copies_in(kept);
        recto.restore_unsaved(window, cx);
    });
    stage.wait_for("both documents", |recto| recto.tab_titles().len() == 2);
    stage.ready_to_edit();
    stage.click(Control::CloseTab(TabId(1)));
    stage.settle();
    assert!(stage.read(|recto| recto.question()).is_some());
    assert_eq!(stage.read(|recto| recto.tab_titles().len()), 2);
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test]
fn trying_again_after_a_failed_save_as_leaves_the_original_alone(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 1, "Untouched.pdf");
    let original = std::fs::read(&path).expect("the file");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    let target = path.with_file_name("A folder.pdf");
    let _ = std::fs::create_dir(&target);
    stage.keys("secondary-shift-s");
    let chosen = target.clone();
    stage
        .cx
        .simulate_new_path_selection(|_| Some(chosen.clone()));
    stage.wait_for("the question", |recto| recto.question().is_some());
    stage.settle();
    stage.click(edit(EditControl::Answer(2)));
    stage.settle();
    std::thread::sleep(Duration::from_millis(100));
    stage.settle();
    assert_eq!(std::fs::read(&path).expect("the file"), original);
    let _ = std::fs::remove_dir(target);
}

fn crash_with_a_name_in(cx: &mut TestAppContext, folder: &Path, file: &Path) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let kept = folder.to_owned();
    stage.change(|recto, _, _| recto.keep_recovery_copies_in(kept));
    stage.show(&[file.to_owned()]);
    stage.ready_to_edit();
    stage.click_at(spot(200.0, 150.0));
    stage.cx.simulate_input("Hannah");
    stage.keys("escape");
    wait_for_the_recovery_copy(&mut stage);
    stage.cx.update(|window, _| window.remove_window());
    stage.cx.run_until_parked();
}

#[gpui::test]
fn a_recovered_document_never_takes_the_place_of_new_work(cx: &mut TestAppContext) {
    let folder = recovery_folder("beside");
    let path = file_with("Beside.pdf", &form());
    crash_with_a_name_in(cx, &folder, &path);
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&[path]);
    stage.ready_to_edit();
    stage.click_at(spot(200.0, 150.0));
    stage.cx.simulate_input("Ku");
    let kept = folder.clone();
    stage.change(|recto, window, cx| {
        recto.keep_recovery_copies_in(kept);
        recto.restore_unsaved(window, cx);
    });
    stage.wait_for("the recovered document", |recto| {
        recto.tab_titles().len() == 2
    });
    stage.play(Duration::from_secs(1));
    stage.cx.simulate_input("hn");
    stage.keys("escape");
    stage.settle();
    assert_eq!(value(&mut stage, "name"), "Kuhn");
    stage.click(Control::Tab(TabId(2)));
    stage.ready_to_edit();
    assert_eq!(value(&mut stage, "name"), "Hannah");
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test(iterations = 8)]
fn an_early_click_goes_into_the_recovered_document(cx: &mut TestAppContext) {
    let folder = recovery_folder("early");
    let path = file_with("Early.pdf", &form());
    crash_with_a_name_in(cx, &folder, &path);
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let kept = folder.clone();
    let app = stage.app.clone();
    stage.cx.update(|window, cx| {
        app.update(cx, |recto, cx| {
            recto.open(path, window, cx);
            recto.keep_recovery_copies_in(kept);
            recto.restore_unsaved(window, cx);
        });
    });
    let mut inputs = quick_click(spot(300.0, 150.0));
    inputs.extend(quick_text(" Kuhn"));
    stage.within_one_frame(inputs);
    stage.play(Duration::from_secs(2));
    stage.ready_to_edit();
    stage.keys("escape");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles().len()), 1);
    assert_eq!(value(&mut stage, "name"), "Hannah Kuhn");
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui::test]
fn a_name_without_an_ending_never_replaces_another_document(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 1, "Ending.pdf");
    let other = Sample::of_pages(4).file("Already there.pdf");
    let before = std::fs::read(&other).expect("the other file");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    stage.keys("secondary-shift-s");
    let chosen = path.with_file_name("Already there");
    stage
        .cx
        .simulate_new_path_selection(|_| Some(chosen.clone()));
    stage.settle();
    std::thread::sleep(Duration::from_millis(100));
    stage.settle();
    assert_eq!(std::fs::read(&other).expect("the other file"), before);
}

#[gpui::test]
fn saving_brings_a_deleted_file_back_even_without_changes(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 1, "Vanished.pdf");
    std::fs::remove_file(&path).expect("deleted");
    stage.play(Duration::from_secs(5));
    let message = stage.read(|recto| recto.message()).unwrap_or_default();
    assert!(
        message.contains("Saving creates the file again"),
        "{message}"
    );
    stage.keys("secondary-s");
    stage.settle();
    std::thread::sleep(Duration::from_millis(100));
    stage.settle();
    assert!(path.exists());
}

fn written_texts(stage: &mut Stage) -> Vec<String> {
    stage.read(|recto| {
        recto
            .annotations()
            .iter()
            .filter_map(|annotation| match &annotation.content {
                AnnotationContent::Text(text) => Some(text.text.clone()),
                _ => None,
            })
            .collect()
    })
}

#[gpui::test]
fn the_undo_button_never_costs_words_that_are_being_typed(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Undo button.pdf");
    use_tool(&mut stage, Tool::Text);
    stage.click_at(spot(120.0, 400.0));
    stage.settle();
    stage.cx.simulate_input("Hello");
    stage.keys("escape");
    stage.settle();
    for _ in 0..2 {
        stage.click_at(spot(130.0, 400.0));
        stage.settle();
    }
    stage.keys("end");
    stage.cx.simulate_input(" world");
    stage.settle();
    stage.click(Control::Undo);
    stage.settle();
    stage.click_at(spot(400.0, 650.0));
    stage.keys("escape");
    stage.settle();
    let texts = written_texts(&mut stage);
    assert!(
        texts.iter().any(|text| text.starts_with("Hello")),
        "{texts:?}"
    );
}

#[gpui::test]
fn saving_in_the_middle_of_a_sentence_goes_on_writing(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Sentence.pdf");
    use_tool(&mut stage, Tool::Text);
    stage.click_at(spot(120.0, 400.0));
    stage.settle();
    stage.cx.simulate_input("one");
    stage.keys("secondary-s");
    stage.settle();
    stage.cx.simulate_input(" and then");
    stage.keys("escape");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tool()), Tool::Text);
    assert_eq!(written_texts(&mut stage), ["one and then"]);
}

#[gpui::test]
fn an_annotation_chosen_in_the_list_with_the_keyboard_can_be_deleted(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&[annotated_file()]);
    stage.ready_to_edit();
    stage.keys("f9");
    stage.settle();
    stage.click(edit(EditControl::ShowAnnotations));
    stage.settle();
    let first = stage.read(|recto| recto.annotations()[0].id);
    let row = Control::Edit(EditControl::Annotation(first));
    for _ in 0..60 {
        if stage.focused() == Some(row) {
            break;
        }
        stage.keys("tab");
    }
    assert_eq!(stage.focused(), Some(row));
    stage.press_and_release("enter");
    stage.settle();
    stage.keys("delete");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.annotations().len()), 3);
}

#[gpui::test]
fn the_name_of_a_changed_tab_says_so(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Changed.pdf");
    let title = |stage: &mut Stage| stage.cx.window_title().unwrap_or_default();
    assert_eq!(title(&mut stage), "Changed · Recto");
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    assert_eq!(title(&mut stage), "Changed (Edited) · Recto");
    stage.keys("secondary-z");
    stage.settle();
    assert_eq!(title(&mut stage), "Changed · Recto");
}

#[gpui::test]
fn a_mark_that_is_given_up_leaves_nothing_behind(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Given up.pdf");
    for key in ["escape", "d"] {
        use_tool(&mut stage, Tool::Highlight);
        let y = first_line();
        let (from, to) = (on_page(68.0, y), on_page(260.0, y));
        stage.hold(from, to);
        stage.keys(key);
        stage.frame();
        assert!(!stage.read(|recto| recto.is_marking()), "{key}");
        stage.release(to);
        stage.settle();
        assert_eq!(stage.read(|recto| recto.annotations().len()), 0, "{key}");
    }
}

#[gpui::test]
fn a_found_word_is_marked_with_the_keyboard(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Found.pdf");
    stage.keys("secondary-f");
    stage.settle();
    stage.cx.simulate_input("fox");
    stage.wait_for("a hit", |recto| recto.hit_position().is_some());
    stage.keys("escape");
    stage.settle();
    stage.keys("h");
    stage.settle();
    assert_eq!(styles(&mut stage), [MarkupStyle::Highlight]);
}

#[gpui::test]
fn a_picked_drawing_grows_and_shrinks_with_the_keyboard(cx: &mut TestAppContext) {
    let (mut stage, _) = open_sample(cx, 1, "Scale.pdf");
    use_tool(&mut stage, Tool::Draw);
    stage.drag(on_page(100.0, 300.0), on_page(180.0, 360.0));
    stage.settle();
    stage.click(Control::Pen);
    stage.settle();
    stage.click_at(spot(140.0, 330.0));
    stage.settle();
    let width = |stage: &mut Stage| {
        stage.read(|recto| {
            let annotation = recto.picked_annotation().expect("picked");
            annotation.content.area().map_or(0.0, |area| area.width())
        })
    };
    let before = width(&mut stage);
    stage.keys("+");
    let larger = width(&mut stage);
    assert!(larger > before * 1.05, "{before} {larger}");
    stage.keys("- -");
    assert!(width(&mut stage) < before);
}

#[gpui::test]
fn words_typed_after_an_undo_survive_a_crash(cx: &mut TestAppContext) {
    let folder = recovery_folder("undone");
    let path = {
        let (mut stage, path) = open_sample(cx, 1, "Undone.pdf");
        let kept = folder.clone();
        stage.change(|recto, _, _| recto.keep_recovery_copies_in(kept));
        mark_first_line(&mut stage);
        stage.click(Control::MarkWith(Shade::Yellow));
        stage.settle();
        stage.keys("secondary-z");
        use_tool(&mut stage, Tool::Text);
        stage.click_at(spot(120.0, 400.0));
        stage.settle();
        stage.cx.simulate_input("after an undo");
        wait_for_the_recovery_copy(&mut stage);
        stage.cx.update(|window, _| window.remove_window());
        stage.cx.run_until_parked();
        path
    };
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let kept = folder.clone();
    stage.change(|recto, window, cx| {
        recto.keep_recovery_copies_in(kept);
        recto.restore_unsaved(window, cx);
    });
    stage.wait_for("the rescued document", |recto| {
        recto.tab_titles().len() == 1 && recto.is_ready_to_edit()
    });
    assert_eq!(written_texts(&mut stage), ["after an undo"]);
    let _ = std::fs::remove_dir_all(folder);
    let _ = std::fs::remove_file(path);
}

#[gpui::test]
fn leaving_waits_for_a_copy_that_is_being_written(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 1, "Copied.pdf");
    let copy = path.with_file_name(format!("Copied twice {}.pdf", std::process::id()));
    stage.cx.dispatch_action(SaveCopy);
    let chosen = copy.clone();
    stage
        .cx
        .simulate_new_path_selection(|_| Some(chosen.clone()));
    for _ in 0..200 {
        if stage.read(|recto| recto.is_saving()) {
            break;
        }
        stage.cx.executor().tick();
    }
    assert!(stage.read(|recto| recto.is_saving()));
    assert!(!stage.cx.simulate_close());
    assert!(!copy.exists());
    stage.cx.run_until_parked();
    assert_eq!(saved_annotations(&copy).len(), 0);
    assert!(stage.cx.windows().is_empty());
    let _ = std::fs::remove_file(copy);
}

#[gpui::test]
fn two_saves_at_once_end_in_the_right_files(cx: &mut TestAppContext) {
    let (mut stage, path) = open_sample(cx, 1, "Twice.pdf");
    let other = path.with_file_name(format!("Twice elsewhere {}.pdf", std::process::id()));
    mark_first_line(&mut stage);
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    let original = std::fs::read(&path).expect("the file");
    stage.keys("secondary-shift-s");
    let chosen = other.clone();
    stage
        .cx
        .simulate_new_path_selection(|_| Some(chosen.clone()));
    stage.keys("secondary-s secondary-s");
    stage.wait_for("saving", |recto| !recto.has_unsaved_changes());
    stage.settle();
    let title = stage.read(|recto| recto.current_title());
    if title.is_some_and(|title| title.contains("elsewhere")) {
        assert_eq!(saved_annotations(&other).len(), 1);
    } else {
        assert_ne!(std::fs::read(&path).expect("the file"), original);
    }
    stage.keys("secondary-z");
    stage.settle();
    stage.keys("secondary-s");
    stage.wait_for("saving again", |recto| !recto.has_unsaved_changes());
    let title = stage
        .read(|recto| recto.current_title())
        .unwrap_or_default();
    let shown = if title.contains("elsewhere") {
        &other
    } else {
        &path
    };
    assert_eq!(saved_annotations(shown).len(), 0);
    let _ = std::fs::remove_file(other);
}

#[gpui::test]
fn random_editing_never_breaks_anything(cx: &mut TestAppContext) {
    const KEYS: [&str; 34] = [
        "secondary-e",
        "secondary-z",
        "secondary-shift-z",
        "secondary-s",
        "secondary-w",
        "ctrl-tab",
        "tab",
        "shift-tab",
        "escape",
        "escape",
        "enter",
        "space",
        "delete",
        "backspace",
        "left",
        "right",
        "up",
        "down",
        "shift-right",
        "shift-down",
        "h",
        "u",
        "k",
        "w",
        "d",
        "t",
        "n",
        "s",
        "secondary-a",
        "secondary-v",
        "secondary-+",
        "secondary-f",
        "f9",
        "pagedown",
    ];
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.stay_in_place();
    let folder = std::env::temp_dir().join(format!("recto-random-{}", std::process::id()));
    let kept = folder.clone();
    stage.change(|recto, _, _| recto.keep_recovery_copies_in(kept));
    let files = [
        file_with("Random form.pdf", &form()),
        annotated_file(),
        Sample::of_pages(3).file("Random.pdf"),
    ];
    stage.show(&files);
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % limit
    };
    for round in 0..1200 {
        let from = (random(1280) as f32, random(900) as f32);
        match random(11) {
            0..5 => {
                let key = KEYS[random(KEYS.len())];
                let closes_the_window =
                    key == "secondary-w" && stage.read(|recto| recto.tab_titles().is_empty());
                if !closes_the_window {
                    stage.keys(key);
                }
            }
            5 | 6 => stage.click_at(point(px(from.0), px(from.1))),
            7 | 8 => {
                let to = (random(1280) as f32, random(900) as f32);
                stage.drag(from, to);
            }
            9 => stage
                .cx
                .simulate_input(["a", "Łódź", "\n", " and more", "漢字"][random(5)]),
            _ => stage.play(Duration::from_millis(random(400) as u64)),
        }
        stage.frame();
        if stage.cx.did_prompt_for_new_path() {
            stage.cx.simulate_new_path_selection(|_| None);
        }
        if round % 100 == 99 {
            stage.show(&[files[random(files.len())].clone()]);
        }
    }
    for _ in 0..4 {
        stage.play(Duration::from_secs(3));
        std::thread::sleep(Duration::from_millis(150));
    }
    stage
        .cx
        .simulate_mouse_move(point(px(5.0), px(500.0)), None, Modifiers::default());
    let _ = std::fs::remove_dir_all(folder);
}
