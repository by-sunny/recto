mod support;

use gpui::{Focusable, Pixels, Point, TestAppContext, point, px};
use recto::chrome::{Mode, Tool};
use recto::markup::beads::EditControl;
use recto::{Control, Page, Recto};
use std::time::Duration;
use support::frames::FRAME_OF_THE_DESKTOP;
use support::{
    Quick, Sample, Stage, encrypted, file_with, form, quick_click, quick_drag, quick_keys,
    quick_text,
};

const LEFT: f32 = (1280.0 - 793.0) / 2.0;
const TOP: f32 = 76.0;
const SCALE: f32 = 96.0 / 72.0;
const SENTENCE: &str = "Ask the teacher when it starts";

fn spot(x: f32, y: f32) -> Point<Pixels> {
    point(px(LEFT + x * SCALE), px(TOP + y * SCALE))
}

fn name() -> Point<Pixels> {
    spot(200.0, 150.0)
}

fn remarks() -> Point<Pixels> {
    spot(200.0, 220.0)
}

fn agree() -> Point<Pixels> {
    spot(82.0, 292.0)
}

fn empty_place() -> Point<Pixels> {
    spot(450.0, 420.0)
}

fn open_form<'a>(cx: &'a mut TestAppContext, title: &str) -> Stage<'a> {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&[file_with(title, &form())]);
    stage.ready_to_edit();
    stage
}

fn open_unready<'a>(cx: &'a mut TestAppContext, title: &str) -> Stage<'a> {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let path = file_with(title, &form());
    stage.change(|recto, window, cx| recto.open(path, window, cx));
    stage.wait_for("the document", |recto| recto.page_position().is_some());
    assert!(!stage.read(Recto::is_ready_to_edit));
    stage
}

fn value(stage: &mut Stage, field: &str) -> String {
    let values = stage.read(Recto::field_values);
    let found = values.into_iter().find(|(name, _)| name == field);
    found.map(|(_, value)| value).unwrap_or_default()
}

fn comments(stage: &mut Stage) -> Vec<String> {
    stage.read(|recto| {
        let annotations = recto.annotations();
        annotations
            .iter()
            .map(|annotation| annotation.comment.clone())
            .collect()
    })
}

fn leave(stage: &mut Stage) {
    stage.keys("escape");
    stage.settle();
}

fn join(parts: impl IntoIterator<Item = Vec<Quick>>) -> Vec<Quick> {
    parts.into_iter().flatten().collect()
}

#[gpui::test]
fn a_click_shorter_than_a_frame_opens_a_note(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Short click.pdf");
    stage.keys("n");
    stage.settle();
    stage.within_one_frame(quick_click(empty_place()));
    stage.within_one_frame(quick_text(SENTENCE));
    leave(&mut stage);
    assert_eq!(comments(&mut stage), [SENTENCE]);
    assert_eq!(stage.read(Recto::tool), Tool::Note);
    assert!(!stage.read(Recto::is_signing));
}

#[gpui::test]
fn a_click_shorter_than_a_frame_opens_a_text_box(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Short text.pdf");
    stage.keys("t");
    stage.settle();
    stage.within_one_frame(join([quick_click(empty_place()), quick_text(SENTENCE)]));
    stage.keys("escape");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.annotations().len()), 1);
    assert_eq!(stage.read(Recto::tool), Tool::Text);
}

#[gpui::test]
fn a_click_shorter_than_a_frame_ticks_a_box(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Short tick.pdf");
    stage.within_one_frame(quick_click(agree()));
    stage.settle();
    assert_eq!(value(&mut stage, "agree"), "Yes");
}

#[gpui::test]
fn a_dot_on_the_signature_pad_ends_with_the_button(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Dot.pdf");
    stage.keys("s");
    stage.settle();
    let middle = point(px(640.0), px(330.0));
    stage.within_one_frame(quick_click(middle));
    stage.settle();
    let sign = Control::Edit(EditControl::ClearSignature);
    assert!(stage.bounds(sign).is_some(), "the dot is a finished stroke");
}

#[gpui::test]
fn everything_typed_after_a_click_arrives_in_order(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "In order.pdf");
    stage.within_one_frame(join([
        quick_click(name()),
        quick_text("Han"),
        vec![Quick::Frame],
        quick_text("nah Kuhn"),
        quick_keys("tab"),
        quick_text("short"),
        quick_click(name()),
        quick_text("!"),
        quick_click(remarks()),
        quick_text(" notes"),
    ]));
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "Hannah Kuhn!");
    assert_eq!(value(&mut stage, "remarks"), "short notes");
    assert_eq!(stage.read(Recto::mode), Mode::Read);
}

#[gpui::test]
fn a_click_into_written_text_puts_the_caret_there(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Caret.pdf");
    stage.click_at(name());
    stage.within_one_frame(quick_text("Kuhn"));
    leave(&mut stage);
    let first_letter = spot(74.0, 150.0);
    stage.within_one_frame(join([quick_click(first_letter), vec![Quick::Frame]]));
    stage.within_one_frame(quick_text("Hannah "));
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "Hannah Kuhn");
}

#[gpui::test]
fn a_click_right_after_a_letter_knows_the_new_text(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "New text.pdf");
    let far_right = spot(316.0, 150.0);
    stage.click_at(far_right);
    stage.within_one_frame(quick_text("Hannah"));
    stage.within_one_frame(join([
        quick_keys("backspace backspace backspace backspace"),
        quick_click(far_right),
        quick_text("ns"),
        quick_click(far_right),
        quick_text("el"),
    ]));
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "Hansel");
    stage.put_into(FRAME_OF_THE_DESKTOP);
    stage.keys("secondary-f");
    stage.settle();
    stage.within_one_frame(quick_text("Hansel and"));
    let end = point(px(1130.0), px(37.0));
    stage.within_one_frame(join([
        quick_keys("backspace backspace backspace backspace"),
        quick_click(end),
        quick_text("s"),
    ]));
    assert_eq!(stage.read(Recto::mode), Mode::Search);
}

#[gpui::test]
fn a_field_that_was_just_left_can_be_used_again_at_once(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Again.pdf");
    stage.click_at(name());
    stage.within_one_frame(join([
        quick_text("Lena"),
        quick_keys("enter"),
        quick_click(name()),
        quick_text(" Berger"),
    ]));
    stage.click_at(remarks());
    stage.within_one_frame(quick_text("later"));
    stage.click_at(name());
    stage.within_one_frame(quick_text("!"));
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "Lena Berger!");
    assert_eq!(value(&mut stage, "remarks"), "later");
}

#[gpui::test]
fn the_keyboard_stays_with_the_open_editor(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Rule.pdf");
    let take_away = |stage: &mut Stage| {
        stage.change(|recto, window, cx| recto.focus_handle(cx).focus(window, cx));
    };
    stage.click_at(name());
    take_away(&mut stage);
    stage.within_one_frame(quick_text("han"));
    stage.change(|_, window, cx| window.blur(cx));
    stage.within_one_frame(quick_text("nah"));
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "hannah");
    stage.keys("n");
    stage.settle();
    stage.click_at(empty_place());
    take_away(&mut stage);
    stage.within_one_frame(quick_text(SENTENCE));
    leave(&mut stage);
    assert_eq!(comments(&mut stage), [SENTENCE]);
}

#[gpui::test]
fn an_editor_outside_the_view_goes_on_writing(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Outside.pdf");
    stage.click_at(name());
    stage.within_one_frame(quick_text("dunk"));
    stage.keys("secondary-end");
    stage.settle();
    stage.within_one_frame(quick_text("haus"));
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "dunkhaus");
}

#[gpui::test]
fn a_click_before_the_document_is_ready_is_carried_out_later(cx: &mut TestAppContext) {
    let mut stage = open_unready(cx, "Early.pdf");
    stage.within_one_frame(join([
        quick_click(name()),
        quick_text("Hannah Kuhn"),
        quick_keys("backspace tab"),
        quick_text("since then"),
        quick_click(name()),
        quick_text("n!"),
    ]));
    let depth = stage.read(Recto::depth);
    stage.ready_to_edit();
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "Hannah Kuhn!");
    assert_eq!(value(&mut stage, "remarks"), "since then");
    assert_eq!(stage.read(Recto::mode), Mode::Read);
    assert_eq!(stage.read(Recto::depth), depth);
}

#[gpui::test]
fn a_note_before_the_document_is_ready_is_written_later(cx: &mut TestAppContext) {
    let mut stage = open_unready(cx, "Early note.pdf");
    stage.keys("n");
    stage.within_one_frame(join([quick_click(empty_place()), quick_text(SENTENCE)]));
    stage.ready_to_edit();
    leave(&mut stage);
    assert_eq!(comments(&mut stage), [SENTENCE]);
    assert_eq!(stage.read(Recto::tool), Tool::Note);
}

fn act_before_the_document_arrives(stage: &mut Stage, title: &str, inputs: Vec<Quick>) {
    let path = file_with(title, &form());
    let app = stage.app.clone();
    stage.cx.update(|window, cx| {
        app.update(cx, |recto, cx| recto.open(path, window, cx));
    });
    assert!(stage.read(|recto| recto.page_position().is_none()));
    stage.within_one_frame(inputs);
}

#[gpui::test]
fn a_click_before_the_document_arrives_is_carried_out_later(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let inputs = join([quick_click(name()), quick_text("Hannah Kuhn")]);
    act_before_the_document_arrives(&mut stage, "Awaited.pdf", inputs);
    stage.ready_to_edit();
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "Hannah Kuhn");
    assert_eq!(stage.read(Recto::mode), Mode::Read);
}

#[gpui::test]
fn a_click_before_the_document_arrives_changes_nothing_unseen(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let inputs = join([
        quick_click(agree()),
        quick_text("hund"),
        quick_click(empty_place()),
        quick_text("n"),
    ]);
    act_before_the_document_arrives(&mut stage, "Unseen.pdf", inputs);
    stage.ready_to_edit();
    assert_ne!(value(&mut stage, "agree"), "Yes");
    assert_eq!(stage.read(Recto::mode), Mode::Read);
}

#[gpui::test]
fn an_early_click_beside_the_page_keeps_what_was_typed_before(cx: &mut TestAppContext) {
    let mut stage = open_unready(cx, "Beside the page.pdf");
    let beside = point(px(40.0), px(450.0));
    stage.within_one_frame(join([
        quick_click(name()),
        quick_text("Hannah"),
        quick_click(beside),
    ]));
    stage.ready_to_edit();
    assert_eq!(value(&mut stage, "name"), "Hannah");
}

#[gpui::test]
fn an_early_click_that_slips_a_little_is_carried_out_later(cx: &mut TestAppContext) {
    let mut stage = open_unready(cx, "Slipping.pdf");
    let slipped = name() + point(px(7.0), px(3.0));
    stage.within_one_frame(join([quick_drag(name(), slipped), quick_text("Hannah")]));
    stage.ready_to_edit();
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "Hannah");
    assert_eq!(stage.read(Recto::mode), Mode::Read);
}

#[gpui::test]
fn tab_before_the_document_is_ready_enters_the_form(cx: &mut TestAppContext) {
    let mut stage = open_unready(cx, "Early tab.pdf");
    stage.within_one_frame(join([
        quick_keys("tab"),
        quick_text("Hannah"),
        quick_keys("tab"),
        quick_text("notes"),
    ]));
    stage.ready_to_edit();
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "Hannah");
    assert_eq!(value(&mut stage, "remarks"), "notes");
    assert_eq!(stage.read(Recto::mode), Mode::Read);
}

#[gpui::test]
fn letters_after_an_early_click_beside_the_fields_stay_shortcuts(cx: &mut TestAppContext) {
    let mut stage = open_unready(cx, "Beside.pdf");
    stage.within_one_frame(join([quick_click(empty_place()), quick_text("d")]));
    stage.ready_to_edit();
    let state = stage.read(|recto| (recto.mode(), recto.tool()));
    assert_eq!(state, (Mode::Markup, Tool::Draw));
}

#[gpui::test]
fn every_key_after_an_early_click_keeps_its_place(cx: &mut TestAppContext) {
    let mut stage = open_unready(cx, "Every key.pdf");
    stage.within_one_frame(join([
        quick_click(name()),
        quick_text("Hannah"),
        quick_keys("escape n"),
        quick_click(empty_place()),
        quick_text(SENTENCE),
        quick_keys("escape escape secondary-f"),
        quick_text("Hannah"),
    ]));
    stage.ready_to_edit();
    stage.wait_for("the hit", |recto| recto.hit_position() == Some((0, 1)));
    assert_eq!(value(&mut stage, "name"), "Hannah");
    assert_eq!(comments(&mut stage), [SENTENCE]);
    assert_eq!(stage.read(Recto::mode), Mode::Search);
}

#[gpui::test]
fn letters_after_a_click_into_any_field_start_no_tool(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Any field.pdf");
    for place in [agree(), spot(150.0, 331.0)] {
        stage.within_one_frame(join([quick_click(place), quick_text("hunds")]));
        stage.settle();
        assert_eq!(stage.read(Recto::mode), Mode::Read);
        leave(&mut stage);
    }
    stage.keys("d");
    assert_eq!(stage.read(Recto::mode), Mode::Markup);
}

#[gpui::test]
fn letters_after_a_click_into_a_locked_field_start_no_tool(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&[file_with("Locked.pdf", &support::signed_form())]);
    stage.ready_to_edit();
    let signature = spot(425.0, 312.0);
    stage.within_one_frame(join([quick_click(signature), quick_text("hunds")]));
    assert_eq!(stage.read(Recto::mode), Mode::Read);
    stage.click_at(empty_place());
    stage.keys("d");
    assert_eq!(stage.read(Recto::mode), Mode::Markup);
}

#[gpui::test]
fn the_page_number_takes_digits_at_once(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(20).file("Pages.pdf")]);
    stage.play(Duration::from_secs(4));
    stage.within_one_frame(join([quick_keys("secondary-l"), quick_text("17")]));
    stage.within_one_frame(quick_keys("enter"));
    stage.settle();
    assert_eq!(stage.read(Recto::page_position), Some((16, 20)));
    stage.keys("secondary-shift-h");
    stage.play(Duration::from_secs(4));
    stage.within_one_frame(join([quick_keys("secondary-l"), quick_text("4")]));
    stage.within_one_frame(quick_keys("enter"));
    stage.settle();
    assert_eq!(stage.read(Recto::page_position), Some((3, 20)));
}

#[gpui::test]
fn the_search_takes_letters_at_once(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    stage.show(&[Sample::of_pages(3).file("Fox.pdf")]);
    stage.ready_to_edit();
    stage.within_one_frame(join([quick_keys("secondary-f"), quick_text("dog")]));
    stage.wait_for("the hits", |recto| recto.hit_position() == Some((0, 3)));
    leave(&mut stage);
    stage.keys("secondary-shift-h");
    stage.play(Duration::from_secs(4));
    stage.within_one_frame(join([quick_keys("secondary-f"), quick_text("brown")]));
    stage.wait_for("the hits", |recto| recto.hit_position() == Some((0, 3)));
    assert_eq!(stage.read(Recto::mode), Mode::Search);
}

#[gpui::test]
fn the_password_takes_letters_at_once(cx: &mut TestAppContext) {
    let mut stage = Stage::open(cx, 1280.0, 800.0);
    let path = encrypted();
    stage.change(|recto, window, cx| recto.open(path, window, cx));
    stage.wait_for("the question", |recto| {
        recto.current_tab().is_some() && recto.page_position().is_none()
    });
    for _ in 0..200 {
        stage.frame();
        std::thread::sleep(Duration::from_millis(1));
    }
    stage.within_one_frame(join([quick_text("secret"), quick_keys("enter")]));
    stage.wait_for("the document", |recto| recto.page_position().is_some());
}

#[gpui::test]
fn the_name_in_the_settings_takes_letters_at_once(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Author.pdf");
    stage.change(|recto, window, cx| recto.toggle_panel(Page::Settings, window, cx));
    stage.settle();
    let above = stage.bounds(Control::Entry(8)).expect("the row above");
    let place = point(
        above.right() - px(40.0),
        above.bottom() + above.size.height / 2.0,
    );
    stage.within_one_frame(join([quick_click(place), quick_text("Hannah")]));
    assert_eq!(
        stage.read(|recto| recto.preferences().author.to_string()),
        "Hannah"
    );
    assert_eq!(stage.read(Recto::mode), Mode::Read);
}

#[gpui::test]
fn the_typed_signature_takes_letters_at_once(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Signature.pdf");
    stage.within_one_frame(quick_keys("s"));
    stage.settle();
    let typed = Control::Edit(EditControl::SignatureWay(1));
    let place = stage.bounds(typed).expect("the switch").center();
    stage.within_one_frame(join([quick_click(place), quick_text("Hannah Kuhn")]));
    assert!(stage.read(Recto::is_signing));
    let clear = Control::Edit(EditControl::ClearSignature);
    stage.settle();
    assert!(stage.bounds(clear).is_some(), "the name was written");
}

#[gpui::test]
fn a_click_with_a_screen_reader_acts_once(cx: &mut TestAppContext) {
    let mut stage = open_form(cx, "Spoken.pdf");
    stage.cx.simulate_accessibility_activation();
    stage.settle();
    stage.click_at(name());
    stage.within_one_frame(quick_text("Kuhn"));
    leave(&mut stage);
    stage.click_at(spot(74.0, 150.0));
    stage.within_one_frame(quick_text("Hannah "));
    leave(&mut stage);
    assert_eq!(value(&mut stage, "name"), "Hannah Kuhn");
    stage.click_at(agree());
    stage.settle();
    assert_eq!(value(&mut stage, "agree"), "Yes");
}

#[gpui::test]
fn no_letter_is_lost_wherever_the_frames_fall(cx: &mut TestAppContext) {
    const WORDS: [&str; 6] = ["hns ", "kud ", "wst ", "n s ", "dhk ", "Tuw "];
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % limit
    };
    for round in 0..24 {
        let path = file_with(&format!("Random {round}.pdf"), &form());
        stage.change(|recto, window, cx| recto.open(path, window, cx));
        stage.wait_for("the document", |recto| recto.page_position().is_some());
        if round % 3 == 0 {
            stage.ready_to_edit();
        }
        let mut expected = [String::new(), String::new()];
        let places = [spot(316.0, 150.0), spot(316.0, 220.0)];
        let mut inputs = Vec::new();
        for _ in 0..8 {
            let field = random(2);
            let word = WORDS[random(WORDS.len())];
            inputs.extend(quick_click(places[field]));
            inputs.extend(quick_text(word));
            expected[field].push_str(word);
        }
        while !inputs.is_empty() {
            let count = (random(6) + 1).min(inputs.len());
            stage.within_one_frame(inputs.drain(..count));
            for _ in 0..random(4) {
                stage.frame();
            }
        }
        stage.ready_to_edit();
        leave(&mut stage);
        assert_eq!(value(&mut stage, "name"), expected[0], "round {round}");
        assert_eq!(value(&mut stage, "remarks"), expected[1], "round {round}");
        assert_eq!(stage.read(Recto::mode), Mode::Read, "round {round}");
    }
}
