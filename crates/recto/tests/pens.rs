mod support;

use gpui::{AppContext, Pixels, Point, TestAppContext, WindowOptions, point, px};
use recto::chrome::{Mode, Shade, Tool};
use recto::markup::beads::{Bead, EditControl};
use recto::markup::pen::Thickness;
use recto::preferences::Preferences;
use recto::recto_edit::{AnnotationContent, Color, FontFamily, MarkupStyle, TextBox};
use recto::{Control, Page, Recto, remember_in};
use recto_i18n::{Language, Texts};
use std::path::{Path, PathBuf};
use std::time::Duration;
use support::{Sample, Stage, file_with};

const LEFT: f32 = (1280.0 - 793.0) / 2.0;
const TOP: f32 = 76.0;
const SCALE: f32 = 96.0 / 72.0;
const BLUE: Color = Color::new(0x0b, 0x6f, 0xe8);
const RED: Color = Color::new(0xd6, 0x33, 0x2a);
const YELLOW: Color = Color::new(0xff, 0xe2, 0x7a);

fn on_page(x: f32, y: f32) -> (f32, f32) {
    (LEFT + x * SCALE, TOP + y * SCALE)
}

fn spot(x: f32, y: f32) -> Point<Pixels> {
    let (x, y) = on_page(x, y);
    point(px(x), px(y))
}

fn own_folder() -> PathBuf {
    let file = file_with("marker", b"");
    file.parent().map(PathBuf::from).unwrap_or_default()
}

fn stored(folder: &Path) -> String {
    std::fs::read_to_string(folder.join("settings.json")).unwrap_or_default()
}

fn wait_until_written(stage: &mut Stage) {
    for _ in 0..4 {
        stage.play(Duration::from_millis(700));
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn start<'a>(cx: &'a mut TestAppContext, folder: &Path) -> Stage<'a> {
    let mut stage = Stage::open_after(cx, 1280.0, 900.0, |cx| remember_in(folder, cx));
    stage.show(&[Sample::of_pages(1).file("Pens.pdf")]);
    stage.ready_to_edit();
    stage
}

fn tray(bead: Bead) -> Control {
    Control::Edit(EditControl::Tray(bead))
}

fn bar(bead: Bead) -> Control {
    Control::Edit(EditControl::Bar(bead))
}

fn use_tool(stage: &mut Stage, tool: Tool) {
    if stage.read(|recto| recto.mode()) != Mode::Markup {
        stage.click(Control::Pen);
        stage.settle();
    }
    stage.click(Control::Tool(tool));
    stage.settle();
}

fn take(stage: &mut Stage, tool: Tool) {
    use_tool(stage, tool);
    if tool == Tool::Signature {
        stage.keys("escape");
        stage.settle();
    }
}

fn write(stage: &mut Stage, y: f32, text: &str) {
    use_tool(stage, Tool::Text);
    stage.click_at(spot(120.0, y));
    stage.settle();
    stage.cx.simulate_input(text);
    stage.settle();
}

fn finish(stage: &mut Stage) {
    stage.keys("escape");
    stage.settle();
}

fn draw(stage: &mut Stage, y: f32) {
    use_tool(stage, Tool::Draw);
    stage.drag(on_page(350.0, y), on_page(450.0, y + 40.0));
    stage.settle();
}

fn last_text(stage: &mut Stage) -> (TextBox, Color) {
    let found = stage.read(|recto| recto.annotations());
    let mut texts = found
        .into_iter()
        .filter_map(|annotation| match annotation.content {
            AnnotationContent::Text(text) => Some((text, annotation.color)),
            _ => None,
        });
    texts.next_back().expect("a text")
}

fn last_drawing(stage: &mut Stage) -> (f32, Color) {
    let found = stage.read(|recto| recto.annotations());
    let mut drawings = found
        .into_iter()
        .filter_map(|annotation| match annotation.content {
            AnnotationContent::Ink { width, .. } => Some((width, annotation.color)),
            _ => None,
        });
    drawings.next_back().expect("a drawing")
}

#[gpui::test]
fn every_tool_is_the_same_after_a_restart(cx: &mut TestAppContext) {
    let folder = own_folder();
    let chosen = [
        (Tool::Highlight, Shade::Pink),
        (Tool::Underline, Shade::Green),
        (Tool::Draw, Shade::Pink),
        (Tool::Text, Shade::Yellow),
        (Tool::Note, Shade::Blue),
        (Tool::Signature, Shade::Yellow),
    ];
    {
        let mut earlier = cx.new_app();
        let mut stage = start(&mut earlier, &folder);
        for (tool, shade) in chosen {
            take(&mut stage, tool);
            stage.click(Control::Shade(shade));
            stage.settle();
        }
        use_tool(&mut stage, Tool::Underline);
        stage.click(tray(Bead::Line(MarkupStyle::Squiggly)));
        stage.settle();
        use_tool(&mut stage, Tool::Draw);
        stage.click(tray(Bead::Thickness(Thickness::Thick)));
        stage.settle();
        write(&mut stage, 400.0, "new");
        stage.click(bar(Bead::Larger));
        stage.click(bar(Bead::Family(FontFamily::Serif)));
        finish(&mut stage);
        wait_until_written(&mut stage);
    }
    let kept = stored(&folder);
    for entry in [
        "\"highlight-color\": \"pink\"",
        "\"underline-color\": \"green\"",
        "\"drawing-color\": \"red\"",
        "\"text-color\": \"black\"",
        "\"note-color\": \"blue\"",
        "\"signature-color\": \"black\"",
        "\"line-style\": \"squiggly\"",
        "\"drawing-thickness\": \"thick\"",
        "\"text-font\": \"serif\"",
        "\"text-size\": 16.0",
    ] {
        assert!(kept.contains(entry), "{entry} in {kept}");
    }

    let mut stage = start(cx, &folder);
    assert_eq!(stage.read(|recto| recto.tool()), Tool::Highlight);
    for (tool, shade) in chosen {
        take(&mut stage, tool);
        assert_eq!(stage.read(|recto| recto.shade()), shade, "{tool:?}");
    }
    draw(&mut stage, 300.0);
    assert_eq!(last_drawing(&mut stage), (5.0, RED));
    write(&mut stage, 400.0, "again");
    finish(&mut stage);
    let (text, color) = last_text(&mut stage);
    assert_eq!((text.font, text.size), (FontFamily::Serif, 16.0));
    assert_eq!(color, Color::new(0x1a, 0x1a, 0x1a));
}

#[gpui::test]
fn changing_an_object_leaves_the_pens_alone(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = start(cx, &folder);
    write(&mut stage, 300.0, "old");
    finish(&mut stage);
    stage.click_at(spot(125.0, 300.0));
    stage.settle();
    assert!(stage.read(|recto| recto.picked_annotation().is_some()));
    stage.click(bar(Bead::Larger));
    stage.click(bar(Bead::Family(FontFamily::Serif)));
    stage.click(bar(Bead::Shade(Shade::Green)));
    stage.click(Control::Shade(Shade::Pink));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.shade()), Shade::Pink);
    let (text, color) = last_text(&mut stage);
    assert_eq!((text.font, text.size), (FontFamily::Serif, 16.0));
    assert_eq!(color, RED);
    stage.keys("enter");
    stage.settle();
    stage.click(bar(Bead::Larger));
    stage.click(bar(Bead::Shade(Shade::Yellow)));
    finish(&mut stage);
    assert_eq!(last_text(&mut stage).0.size, 18.0);
    assert_eq!(stage.read(|recto| recto.shade()), Shade::Blue);
    write(&mut stage, 500.0, "new");
    finish(&mut stage);
    let (text, color) = last_text(&mut stage);
    assert_eq!((text.font, text.size), (FontFamily::Sans, 14.0));
    assert_eq!(color, BLUE);

    draw(&mut stage, 300.0);
    use_tool(&mut stage, Tool::Note);
    stage.click_at(spot(400.0, 320.0));
    stage.settle();
    stage.click(bar(Bead::Thickness(Thickness::Thick)));
    stage.click(bar(Bead::Shade(Shade::Pink)));
    stage.settle();
    assert_eq!(last_drawing(&mut stage), (5.0, RED));
    stage.keys("escape");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.shade()), Shade::Yellow);
    draw(&mut stage, 500.0);
    assert_eq!(last_drawing(&mut stage), (2.0, BLUE));
    wait_until_written(&mut stage);
    assert_eq!(stored(&folder), "");
}

#[gpui::test]
fn an_open_window_keeps_its_pens_and_the_next_one_gets_the_last_choice(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = start(cx, &folder);
    stage.change(|recto, _, cx| {
        let mut elsewhere: Preferences = recto.preferences().clone();
        elsewhere.pens.shades[Tool::Highlight as usize] = Shade::Pink;
        recto.set_preferences(elsewhere, cx);
    });
    assert_eq!(stage.read(|recto| recto.shade()), Shade::Yellow);
    let line = 842.0 - 706.0;
    stage.drag(on_page(68.0, line), on_page(260.0, line));
    stage.settle();
    stage.keys("h");
    stage.settle();
    let marked = stage.read(|recto| recto.annotations());
    assert_eq!(marked[0].color, YELLOW);
    stage.keys("k");
    stage.settle();
    use_tool(&mut stage, Tool::Draw);
    stage.click(tray(Bead::Thickness(Thickness::Thin)));
    wait_until_written(&mut stage);
    let kept = stored(&folder);
    assert!(kept.contains("\"highlight-color\": \"pink\""), "{kept}");
    assert!(kept.contains("\"line-style\": \"strike-out\""), "{kept}");
    assert!(kept.contains("\"drawing-thickness\": \"thin\""), "{kept}");
    let own = stage.cx.update(|window, _| window.window_handle());
    let next = stage.cx.update(|_, cx| {
        cx.open_window(WindowOptions::default(), |window, cx| {
            cx.new(|cx| Recto::new(Texts::new(Language::En), window, cx))
        })
    });
    stage.settle();
    drop(next);
    let shade = stage
        .cx
        .cx
        .windows()
        .into_iter()
        .filter(|window| *window != own)
        .find_map(|window| window.downcast::<Recto>())
        .expect("a second window")
        .update(stage.cx, |recto, _, _| recto.shade())
        .expect("the second window is there");
    assert_eq!(shade, Shade::Pink);
}

#[gpui::test]
fn restoring_the_settings_keeps_the_pens(cx: &mut TestAppContext) {
    let folder = own_folder();
    let mut stage = start(cx, &folder);
    stage.change(|recto, _, cx| {
        let mut changed = recto.preferences().clone();
        changed.reopens = true;
        recto.set_preferences(changed, cx);
    });
    use_tool(&mut stage, Tool::Draw);
    stage.click(Control::Shade(Shade::Pink));
    stage.change(|recto, window, cx| recto.toggle_panel(Page::Settings, window, cx));
    stage.settle();
    stage.keys("up");
    stage.keys("enter");
    stage.settle();
    let preferences = stage.read(|recto| recto.preferences().clone());
    assert!(!preferences.reopens);
    assert_eq!(preferences.pens.shades[Tool::Draw as usize], Shade::Pink);
}
