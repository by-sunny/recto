#[path = "support/office.rs"]
mod office;
mod support;

use gpui::{
    AppContext, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, WindowOptions, point, px,
};
use office::{Answer, PretendedOffice, abilities, simple_abilities, two_printers};
use recto::chrome::{Mode, Shade, TabId, Tool};
use recto::printing::PrintControl;
use recto::printing::choices::PageChoice;
use recto::recto_edit::{AnnotationContent, EditSession, FieldValue};
use recto::recto_print::{Abilities, Hint, Orientation, Pages, Paper, Printer, Scaling, Settings};
use recto::{Control, Recto, remember_in};
use recto_document::{Document, PageRect};
use recto_i18n::{Language, Texts};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use support::{Sample, Stage, encrypted, file_with, form};

fn at(control: PrintControl) -> Control {
    Control::Print(control)
}

fn hire(stage: &mut Stage, office: &Arc<PretendedOffice>) {
    let office = office.clone();
    stage.change(|recto, _, _| recto.print_with(office));
}

fn open<'a>(cx: &'a mut TestAppContext, path: &Path, office: &Arc<PretendedOffice>) -> Stage<'a> {
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    hire(&mut stage, office);
    stage.show(&[path.to_owned()]);
    stage
}

fn open_dialog<'a>(
    cx: &'a mut TestAppContext,
    path: &Path,
    office: &Arc<PretendedOffice>,
) -> Stage<'a> {
    let mut stage = open(cx, path, office);
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    stage
}

fn message(stage: &mut Stage) -> Option<String> {
    stage.read(|recto| recto.message().map(|text| text.to_string()))
}

fn status(stage: &mut Stage) -> Option<String> {
    stage.read(|recto| recto.print_status().map(|text| text.to_string()))
}

fn press(stage: &mut Stage, control: PrintControl) {
    stage.click(at(control));
    stage.settle();
}

fn only_order(office: &PretendedOffice) -> office::Order {
    let mut orders = office.orders();
    assert_eq!(orders.len(), 1);
    orders.remove(0)
}

fn printed_settings(office: &PretendedOffice) -> Settings {
    only_order(office).settings.expect("settings")
}

fn spoken(stage: &mut Stage) -> String {
    stage
        .cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap_or_default()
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

fn network_printer(name: &str) -> Printer {
    Printer::pretended(name, false, simple_abilities())
}

#[gpui::test]
fn the_window_stays_usable_while_the_desktop_asks(cx: &mut TestAppContext) {
    let office = PretendedOffice::with_desktop_dialog();
    let mut stage = open(cx, &Sample::of_pages(20).file("Long.pdf"), &office);
    stage.keys("secondary-p");
    stage.wait_for("the question", |_| office.times_asked() == 1);
    stage.play(Duration::from_millis(200));
    assert_eq!(status(&mut stage), None);
    stage.play(Duration::from_millis(600));
    assert_eq!(
        status(&mut stage).as_deref(),
        Some("Waiting for the print dialog")
    );
    stage.keys("pagedown");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((1, 20)));
    stage.keys("secondary-p");
    stage.settle();
    assert_eq!(office.times_asked(), 1);
    press(&mut stage, PrintControl::Stop);
    stage.wait_for("the end", |_| office.times_cancelled() == 1);
    stage.settle();
    assert_eq!((status(&mut stage), message(&mut stage)), (None, None));
    assert!(!stage.read(|recto| recto.is_printing()));
    stage.keys("secondary-p");
    stage.wait_for("another question", |_| office.times_asked() == 2);
    office.desktop_answers(Answer::Sent);
    stage.wait_for("the message", |recto| recto.message().is_some());
    assert_eq!(message(&mut stage).as_deref(), Some("Sent to printer"));
    assert_eq!(office.orders()[0].job.current_page, 1);
    assert_eq!(office.orders()[0].job.title, "Long");
}

#[gpui::test]
fn the_menu_and_the_shortcuts_know_printing(cx: &mut TestAppContext) {
    let office = PretendedOffice::with_desktop_dialog();
    let mut stage = open(cx, &Sample::of_pages(2).file("Menu.pdf"), &office);
    stage.cx.simulate_accessibility_activation();
    stage.click(Control::More);
    stage.settle();
    assert!(spoken(&mut stage).contains("Print…"));
    stage.click(Control::Entry(6));
    stage.wait_for("the question", |_| office.times_asked() == 1);
    assert_eq!(stage.read(|recto| recto.panel_page()), None);
    office.desktop_answers(Answer::Cancelled);
    stage.wait_for("the end", |recto| !recto.is_printing());
    stage.settle();
    assert_eq!(message(&mut stage), None);
    stage.keys("f1");
    stage.settle();
    assert!(spoken(&mut stage).contains("Print…"));
}

#[gpui::test]
fn failures_are_explained_and_can_be_repeated(cx: &mut TestAppContext) {
    let office = PretendedOffice::with_desktop_dialog();
    let mut stage = open(cx, &Sample::of_pages(2).file("Fails.pdf"), &office);
    let answers = [
        (
            Answer::Gone,
            "Printing failed: The printer is no longer available.",
        ),
        (
            Answer::Refuses,
            "Printing failed: The printer does not accept documents at the moment.",
        ),
        (
            Answer::Stopped("filter failed"),
            "Printing failed: filter failed",
        ),
    ];
    stage.keys("secondary-p");
    for (index, (answer, text)) in answers.into_iter().enumerate() {
        stage.wait_for("the question", |_| office.times_asked() == index + 1);
        office.desktop_answers(answer);
        stage.wait_for("the message", |recto| recto.message().is_some());
        stage.settle();
        assert_eq!(message(&mut stage).as_deref(), Some(text));
        stage.click(Control::Edit(recto::markup::beads::EditControl::Strip));
        stage.settle();
    }
    stage.wait_for("the last question", |_| office.times_asked() == 4);
    office.fails_later(Answer::Stopped("out of paper"));
    office.desktop_answers(Answer::Sent);
    stage.wait_for("the late failure", |recto| {
        recto
            .message()
            .is_some_and(|text| text.as_ref() == "Printing failed: out of paper")
    });
}

#[gpui::test]
fn a_saved_file_is_named_and_loses_its_password(cx: &mut TestAppContext) {
    let office = PretendedOffice::with_desktop_dialog();
    let mut stage = open(cx, &encrypted(), &office);
    stage.cx.simulate_input("secret");
    stage.keys("enter");
    stage.settle();
    stage.keys("secondary-p");
    stage.wait_for("the hint", |recto| recto.print_status().is_some());
    stage.settle();
    let order_hints = |office: &PretendedOffice| office.orders()[0].job.hints();
    office.desktop_answers(Answer::Saved(PathBuf::from("/tmp/Copy.pdf")));
    stage.wait_for("the message", |recto| recto.message().is_some());
    assert_eq!(
        message(&mut stage).as_deref(),
        Some("Saved as “Copy”. The password does not protect this file.")
    );
    assert_eq!(order_hints(&office), [Hint::PrintedWithoutPassword]);
}

#[gpui::test]
fn both_hints_are_shown_and_stop_nothing(cx: &mut TestAppContext) {
    let restricted = include_bytes!("files/no-printing.pdf");
    let both = include_bytes!("files/secret-no-printing.pdf");
    let author = "The author did not intend this document to be printed.";
    let password = "The password does not protect the printed pages";
    for (bytes, needs_password) in [(&restricted[..], false), (&both[..], true)] {
        for has_dialog in [true, false] {
            let mut app = cx.new_app();
            let office = if has_dialog {
                PretendedOffice::with_desktop_dialog()
            } else {
                PretendedOffice::without_desktop_dialog(two_printers())
            };
            let mut stage = open(&mut app, &file_with("Restricted.pdf", bytes), &office);
            stage.cx.simulate_accessibility_activation();
            if needs_password {
                stage.cx.simulate_input("secret");
                stage.keys("enter");
                stage.settle();
            }
            stage.keys("secondary-p");
            stage.wait_for("the hints", |recto| {
                recto.print_status().is_some() || recto.is_choosing_print()
            });
            stage.settle();
            let shown = spoken(&mut stage);
            assert!(shown.contains(author));
            assert_eq!(shown.contains(password), needs_password);
            if has_dialog {
                office.desktop_answers(Answer::Sent);
            } else {
                office.prints(Answer::Sent);
                press(&mut stage, PrintControl::Start);
            }
            stage.wait_for("the message", |recto| recto.message().is_some());
            assert_eq!(message(&mut stage).as_deref(), Some("Sent to printer"));
        }
    }
}

#[gpui::test]
fn everything_in_the_own_dialog_works_with_the_mouse(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let path = Sample::of_pages(12).file("Twelve.pdf");
    let mut stage = open_dialog(cx, &path, &office);
    let printer = stage.read(|recto| {
        let choices = recto.print_choices().expect("choices");
        choices.printer().map(|printer| printer.name.clone())
    });
    assert_eq!(printer.as_deref(), Some("Office LaserJet"));
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((0, 12)));
    press(&mut stage, PrintControl::MoreCopies);
    press(&mut stage, PrintControl::MoreCopies);
    press(&mut stage, PrintControl::FewerCopies);
    press(&mut stage, PrintControl::Pages(2));
    stage.cx.simulate_input("2-6, 9");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((0, 6)));
    press(&mut stage, PrintControl::Papers);
    press(&mut stage, PrintControl::Listed(1));
    press(&mut stage, PrintControl::Orientation(2));
    press(&mut stage, PrintControl::FitToPaper);
    press(&mut stage, PrintControl::Smaller);
    press(&mut stage, PrintControl::DoubleSided);
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((0, 3)));
    press(&mut stage, PrintControl::Grayscale);
    press(&mut stage, PrintControl::NextSheet);
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((1, 3)));
    stage.wait_for("a preview", Recto::has_print_preview);
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the message", |recto| recto.message().is_some());
    assert_eq!(message(&mut stage).as_deref(), Some("Sent to printer"));
    assert!(!stage.read(|recto| recto.is_choosing_print()));
    let settings = printed_settings(&office);
    assert_eq!(settings.copies, 2);
    let Pages::Ranges(ranges) = &settings.pages else {
        panic!("ranges were typed");
    };
    assert_eq!(ranges.iter().collect::<Vec<_>>(), [1, 2, 3, 4, 5, 8]);
    assert_eq!(settings.paper.name.as_deref(), Some("A5"));
    assert_eq!(settings.orientation, Orientation::Landscape);
    assert_eq!(settings.scaling, Scaling::Percent(95.0));
    assert!(settings.double_sided && settings.grayscale);
}

#[gpui::test]
fn everything_in_the_own_dialog_works_with_the_keyboard(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let path = Sample::of_pages(9).file("Nine.pdf");
    let mut stage = open_dialog(cx, &path, &office);
    stage.keys("right");
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((1, 9)));
    stage.keys("tab");
    assert_eq!(stage.focused(), Some(at(PrintControl::Printers)));
    stage.press_and_release("enter");
    stage.settle();
    assert_eq!(stage.focused(), Some(at(PrintControl::Listed(1))));
    stage.keys("up");
    stage.keys("down");
    stage.keys("escape");
    stage.settle();
    assert!(stage.read(|recto| recto.is_choosing_print()));
    assert_eq!(stage.focused(), Some(at(PrintControl::Printers)));
    stage.keys("tab");
    stage.cx.simulate_input("4");
    stage.keys("up");
    stage.keys("tab");
    assert_eq!(stage.focused(), Some(at(PrintControl::Pages(0))));
    stage.keys("right");
    assert_eq!(stage.focused(), Some(at(PrintControl::Pages(1))));
    stage.settle();
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((0, 1)));
    stage.keys("right");
    stage.settle();
    stage.cx.simulate_input("3-");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((0, 7)));
    stage.keys("tab");
    assert_eq!(stage.focused(), Some(at(PrintControl::Papers)));
    stage.keys("tab");
    stage.keys("right");
    assert_eq!(stage.focused(), Some(at(PrintControl::Orientation(1))));
    stage.keys("tab");
    stage.press_and_release("space");
    stage.settle();
    assert!(!stage.read(|recto| {
        let choices = recto.print_choices().expect("choices");
        choices.wishes().fits
    }));
    stage.keys("tab");
    stage.cx.simulate_input("71");
    stage.settle();
    office.prints(Answer::Sent);
    stage.keys("enter");
    stage.wait_for("the message", |recto| recto.message().is_some());
    let settings = printed_settings(&office);
    assert_eq!(settings.copies, 5);
    assert_eq!(settings.orientation, Orientation::Portrait);
    assert_eq!(settings.scaling, Scaling::Percent(71.0));
    stage.settle();
    stage.keys("pagedown");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((1, 9)));
}

#[gpui::test]
fn a_wrong_range_is_explained_after_a_pause_and_is_not_printed(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open_dialog(cx, &Sample::of_pages(4).file("Four.pdf"), &office);
    stage.cx.simulate_accessibility_activation();
    press(&mut stage, PrintControl::Pages(2));
    stage.cx.simulate_input("2-9");
    stage.play(Duration::from_millis(300));
    let can_print = |stage: &mut Stage| {
        stage.read(|recto| {
            let choices = recto.print_choices().expect("choices");
            choices.order().is_some()
        })
    };
    assert!(!can_print(&mut stage));
    stage.keys("enter");
    stage.settle();
    assert!(office.orders().is_empty());
    assert!(stage.read(|recto| recto.is_choosing_print()));
    stage.keys("backspace");
    stage.cx.simulate_input("3");
    stage.settle();
    assert!(can_print(&mut stage));
    press(&mut stage, PrintControl::Cancel);
    assert!(!stage.read(|recto| recto.is_choosing_print()));
    assert_eq!(message(&mut stage), None);
}

#[gpui::test]
fn too_many_copies_become_the_most_the_printer_can(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open_dialog(cx, &Sample::of_pages(1).file("One.pdf"), &office);
    stage.keys("tab");
    stage.keys("tab");
    stage.cx.simulate_input("5000");
    stage.settle();
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the message", |recto| recto.message().is_some());
    assert_eq!(printed_settings(&office).copies, 99);
}

#[gpui::test]
fn printers_nearby_are_added_and_connected_when_chosen(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open_dialog(cx, &Sample::of_pages(3).file("Near.pdf"), &office);
    press(&mut stage, PrintControl::DoubleSided);
    press(&mut stage, PrintControl::Printers);
    let before = stage.bounds(at(PrintControl::Listed(1)));
    office.finds_nearby(vec![network_printer("Hall"), network_printer("Attic")]);
    stage.wait_for("a new printer", |recto| {
        recto
            .print_choices()
            .is_some_and(|choices| choices.printers().len() == 3)
    });
    stage.settle();
    assert_eq!(stage.bounds(at(PrintControl::Listed(1))), before);
    press(&mut stage, PrintControl::Listed(2));
    let is_ready = |recto: &Recto| {
        recto
            .print_choices()
            .is_some_and(|choices| choices.order().is_some())
    };
    assert!(!stage.read(is_ready));
    assert!(stage.bounds(at(PrintControl::DoubleSided)).is_some());
    office.connects(Some(Printer::pretended("Hall", true, simple_abilities())));
    stage.wait_for("the connection", is_ready);
    stage.settle();
    assert!(stage.bounds(at(PrintControl::DoubleSided)).is_none());
    assert!(stage.bounds(at(PrintControl::Grayscale)).is_none());
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((0, 3)));
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the message", |recto| recto.message().is_some());
    let order = only_order(&office);
    assert_eq!(
        order.printer.map(|printer| printer.name).as_deref(),
        Some("Hall")
    );
}

#[gpui::test]
fn a_printer_that_cannot_be_reached_is_named_and_another_one_works(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open_dialog(cx, &Sample::of_pages(3).file("Far.pdf"), &office);
    office.finds_nearby(vec![network_printer("Hall")]);
    stage.wait_for("the network", |recto| {
        recto
            .print_choices()
            .is_some_and(|choices| choices.printers().len() == 3)
    });
    press(&mut stage, PrintControl::Printers);
    press(&mut stage, PrintControl::Listed(2));
    office.connects(None);
    stage.settle();
    stage.keys("enter");
    stage.settle();
    assert!(office.orders().is_empty());
    press(&mut stage, PrintControl::Printers);
    press(&mut stage, PrintControl::Listed(0));
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the message", |recto| recto.message().is_some());
    let order = only_order(&office);
    assert_eq!(
        order.printer.map(|printer| printer.name).as_deref(),
        Some("Attic")
    );
}

#[gpui::test]
fn without_printers_or_service_the_dialog_says_so(cx: &mut TestAppContext) {
    let nobody = PretendedOffice::without_desktop_dialog(Vec::new());
    nobody.finds_nearby(Vec::new());
    let mut stage = open_dialog(cx, &Sample::of_pages(1).file("Alone.pdf"), &nobody);
    stage.cx.simulate_accessibility_activation();
    stage.settle();
    assert!(spoken(&mut stage).contains("No printer found"));
    stage.keys("enter");
    stage.settle();
    assert!(nobody.orders().is_empty());
    stage.keys("escape");
    stage.settle();
    let silent = PretendedOffice::without_desktop_dialog(two_printers());
    silent.has_no_service();
    hire(&mut stage, &silent);
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    assert!(stage.bounds(at(PrintControl::Papers)).is_none());
    press(&mut stage, PrintControl::Printers);
    press(&mut stage, PrintControl::Back);
    stage.keys("escape");
    stage.settle();
    assert!(!stage.read(|recto| recto.is_choosing_print()));
}

#[gpui::test]
fn the_dialog_opens_before_a_slow_service_answers(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    office.falls_asleep();
    let mut stage = open_dialog(cx, &Sample::of_pages(3).file("Slow.pdf"), &office);
    stage.cx.simulate_accessibility_activation();
    stage.settle();
    assert!(spoken(&mut stage).contains("Looking for printers…"));
    press(&mut stage, PrintControl::Pages(1));
    stage.keys("enter");
    stage.settle();
    assert!(office.orders().is_empty());
    office.wakes_up();
    stage.wait_for("the printers", |recto| {
        recto
            .print_choices()
            .is_some_and(|choices| choices.order().is_some())
    });
    stage.settle();
    office.prints(Answer::Sent);
    stage.keys("enter");
    stage.wait_for("the message", |recto| recto.message().is_some());
    assert_eq!(printed_settings(&office).pages, Pages::Current);
}

#[gpui::test]
fn a_long_list_shows_the_chosen_paper_and_follows_the_keyboard(cx: &mut TestAppContext) {
    let papers = (0..60)
        .filter_map(|number| {
            Paper::from_standard_name(&format!("custom_p{number}_{}x250mm", 100 + number))
        })
        .collect();
    let many = Abilities {
        papers,
        default_paper: 45,
        ..abilities()
    };
    let printer = Printer::pretended("Wide", true, many);
    let office = PretendedOffice::without_desktop_dialog(vec![printer]);
    let mut stage = open_dialog(cx, &Sample::of_pages(1).file("Papers.pdf"), &office);
    for _ in 0..4 {
        stage.keys("tab");
    }
    assert_eq!(stage.focused(), Some(at(PrintControl::Papers)));
    stage.press_and_release("enter");
    stage.settle();
    assert_eq!(stage.focused(), Some(at(PrintControl::Listed(45))));
    for _ in 0..12 {
        stage.keys("down");
        stage.frame();
    }
    stage.settle();
    assert_eq!(stage.focused(), Some(at(PrintControl::Listed(57))));
    let row = stage.bounds(at(PrintControl::Listed(57))).expect("the row");
    let start = stage.bounds(at(PrintControl::Start)).expect("the button");
    assert!(row.bottom() < start.top());
    stage.press_and_release("enter");
    stage.settle();
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the message", |recto| recto.message().is_some());
    assert_eq!(printed_settings(&office).paper.width, 157.0);
}

#[gpui::test]
fn a_failed_print_comes_back_with_the_same_choices(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let path = Sample::of_pages(5).file("Again.pdf");
    let mut stage = open_dialog(cx, &path, &office);
    press(&mut stage, PrintControl::MoreCopies);
    press(&mut stage, PrintControl::Pages(2));
    stage.cx.simulate_input("2-3");
    office.prints(Answer::Gone);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the message", |recto| recto.message().is_some());
    stage.settle();
    stage.click(Control::Edit(recto::markup::beads::EditControl::Strip));
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the second order", |_| office.orders().len() == 2);
    let again = office.orders()[1].settings.clone().expect("settings");
    assert_eq!(again.copies, 2);
    assert!(matches!(again.pages, Pages::Ranges(_)));
    stage.wait_for("the end", |recto| !recto.is_printing());
    stage.keys("secondary-p");
    stage.wait_for("a new dialog", Recto::is_choosing_print);
    let (copies, pages) = stage.read(|recto| {
        let choices = recto.print_choices().expect("choices");
        (choices.copies(), choices.wishes().page_choice)
    });
    assert_eq!((copies, pages), (1, PageChoice::All));
}

#[gpui::test]
fn the_last_printer_is_remembered_but_not_the_copies(cx: &mut TestAppContext) {
    let marker = file_with("marker", b"");
    let folder = marker.parent().map(PathBuf::from).unwrap_or_default();
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let path = Sample::of_pages(2).file("Habits.pdf");
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    hire(&mut stage, &office);
    let home = folder.clone();
    stage.change(|recto, _, _| recto.remember_printing_in(&home));
    stage.cx.update(|_, cx| remember_in(&folder, cx));
    stage.show(&[path]);
    let choose = |stage: &mut Stage| {
        stage.keys("secondary-p");
        stage.wait_for("the own dialog", Recto::is_choosing_print);
        stage.settle();
    };
    choose(&mut stage);
    press(&mut stage, PrintControl::Grayscale);
    press(&mut stage, PrintControl::DoubleSided);
    press(&mut stage, PrintControl::MoreCopies);
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the message", |recto| recto.message().is_some());
    choose(&mut stage);
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the second order", |_| office.orders().len() == 2);
    let settings = office.orders()[1].settings.clone().expect("settings");
    assert!(settings.grayscale && settings.double_sided);
    assert_eq!(settings.copies, 1);
    let stored = std::fs::read_to_string(folder.join("printing.json")).expect("the habits");
    assert!(stored.contains("Office_LaserJet") && !stored.contains("Habits"));
}

fn shown_field(document: &Document, name: &str) -> Option<FieldValue> {
    EditSession::new(document.clone())
        .fields()
        .into_iter()
        .find(|field| field.name == name)
        .map(|field| field.value)
}

#[gpui::test]
fn unsaved_work_and_the_text_being_typed_are_printed(cx: &mut TestAppContext) {
    let office = PretendedOffice::with_desktop_dialog();
    let path = file_with("Form.pdf", &form());
    let before = std::fs::read(&path).expect("the file");
    let mut stage = open(cx, &path, &office);
    stage.ready_to_edit();
    click_on(&mut stage, 0, 150.0, 150.0);
    stage.cx.simulate_input("Lena Berger");
    stage.settle();
    stage.keys("secondary-p");
    stage.wait_for("the question", |_| office.times_asked() == 1);
    office.desktop_answers(Answer::Sent);
    stage.wait_for("the message", |recto| recto.message().is_some());
    let printed = office.orders()[0].job.document.clone();
    assert_eq!(
        shown_field(&printed, "name"),
        Some(FieldValue::Text("Lena Berger".into()))
    );
    stage.cx.simulate_input("!");
    stage.keys("escape");
    stage.settle();
    let values = stage
        .app
        .read_with(stage.cx, |recto, _| recto.field_values());
    assert!(values.contains(&("name".to_owned(), "Lena Berger!".to_owned())));
    assert_eq!(std::fs::read(&path).expect("the file"), before);
}

#[gpui::test]
fn printing_a_half_written_text_box_changes_nothing(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open(cx, &Sample::of_pages(2).file("Written.pdf"), &office);
    stage.ready_to_edit();
    let (from, to) = (
        on(&mut stage, 0, 68.0, 136.0),
        on(&mut stage, 0, 262.0, 136.0),
    );
    stage.drag(from, to);
    stage.settle();
    stage.click(Control::MarkWith(Shade::Yellow));
    stage.settle();
    stage.click(Control::Pen);
    stage.settle();
    stage.click(Control::Tool(Tool::Text));
    stage.settle();
    click_on(&mut stage, 0, 200.0, 300.0);
    stage.cx.simulate_input("Half a sen");
    stage.settle();
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    stage.keys("tab");
    stage.keys("tab");
    stage.cx.simulate_input("12");
    stage.settle();
    press(&mut stage, PrintControl::Pages(2));
    stage.cx.simulate_input("1");
    stage.settle();
    office.prints(Answer::Sent);
    stage.keys("enter");
    stage.wait_for("the message", |recto| recto.message().is_some());
    let settings = printed_settings(&office);
    assert_eq!(settings.copies, 12);
    assert!(matches!(settings.pages, Pages::Ranges(_)));
    let session = EditSession::new(only_order(&office).job.document);
    let printed = session.annotations(0);
    assert_eq!(printed.len(), 2);
    let has_text = printed.iter().any(|annotation| {
        matches!(&annotation.content, AnnotationContent::Text(text) if text.text == "Half a sen")
    });
    assert!(has_text);
    assert_eq!(stage.read(|recto| recto.annotations().len()), 1);
    stage.cx.simulate_input("tence");
    stage.keys("escape");
    stage.settle();
    let texts: Vec<_> = stage.read(|recto| {
        recto
            .annotations()
            .into_iter()
            .filter_map(|annotation| match annotation.content {
                AnnotationContent::Text(text) => Some(text.text),
                _ => None,
            })
            .collect()
    });
    assert_eq!(texts, ["Half a sentence"]);
}

#[gpui::test]
fn views_decide_what_the_current_page_is_and_how_it_lies(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open(cx, &Sample::of_pages(8).file("Views.pdf"), &office);
    stage.keys("secondary-7");
    stage.settle();
    for _ in 0..2 {
        stage.keys("pagedown");
        stage.settle();
    }
    let page = stage.read(|recto| recto.page_position()).map(|at| at.0);
    stage.keys("secondary-r");
    stage.settle();
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    press(&mut stage, PrintControl::Pages(1));
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the message", |recto| recto.message().is_some());
    let order = only_order(&office);
    assert_eq!(Some(order.job.current_page), page);
    assert_eq!(order.job.quarter_turns, 1);
    let settings = order.settings.expect("settings");
    assert_eq!(settings.pages, Pages::Current);
    let view = settings.view_of(&order.job, order.job.current_page);
    assert!(view.width > view.height);
}

#[gpui::test]
fn nothing_is_printed_from_a_presentation_or_without_a_document(cx: &mut TestAppContext) {
    let office = PretendedOffice::with_desktop_dialog();
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    hire(&mut stage, &office);
    stage.keys("secondary-p");
    stage.settle();
    stage.show(&[Sample::of_pages(3).file("Slides.pdf")]);
    stage.keys("f5");
    stage.settle();
    stage.keys("secondary-p");
    stage.settle();
    assert_eq!(office.times_asked(), 0);
    stage.keys("escape");
    stage.settle();
    stage.show(&[encrypted()]);
    stage.keys("secondary-p");
    stage.settle();
    assert_eq!(office.times_asked(), 0);
}

#[gpui::test]
fn closing_a_tab_takes_its_question_away_but_not_its_pages(cx: &mut TestAppContext) {
    let office = PretendedOffice::with_desktop_dialog();
    let files = ["One.pdf", "Two.pdf"].map(|name| Sample::of_pages(2).file(name));
    let mut stage = open(cx, &files[0], &office);
    stage.show(&files[1..]);
    stage.keys("secondary-p");
    stage.wait_for("the question", |_| office.times_asked() == 1);
    stage.click(Control::CloseTab(TabId(1)));
    stage.settle();
    assert_eq!(office.times_cancelled(), 0);
    stage.keys("secondary-w");
    stage.wait_for("the end", |_| office.times_cancelled() == 1);
    let own = PretendedOffice::without_desktop_dialog(two_printers());
    hire(&mut stage, &own);
    stage.show(&files[..1]);
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the order", |_| own.orders().len() == 1);
    stage.keys("secondary-w");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.tab_titles().len()), 0);
    assert!(stage.read(|recto| recto.is_printing()));
    own.prints(Answer::Sent);
    stage.wait_for("the message", |recto| recto.message().is_some());
    assert_eq!(message(&mut stage).as_deref(), Some("Sent to printer"));
}

#[gpui::test]
fn leaving_waits_for_the_pages_but_not_for_a_question(cx: &mut TestAppContext) {
    let mut app = cx.new_app();
    let asking = PretendedOffice::with_desktop_dialog();
    let path = Sample::of_pages(2).file("Leave.pdf");
    let mut stage = open(&mut app, &path, &asking);
    stage.keys("secondary-p");
    stage.wait_for("the question", |_| asking.times_asked() == 1);
    assert!(stage.cx.simulate_close());
    stage.wait_for("the end", |_| asking.times_cancelled() == 1);

    let mut app = cx.new_app();
    let own = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open_dialog(&mut app, &path, &own);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the order", |_| own.orders().len() == 1);
    assert!(!stage.cx.simulate_close());
    stage.settle();
    assert!(stage.read(|recto| recto.is_printing()));
    assert_eq!(stage.cx.cx.windows().len(), 1);
    own.prints(Answer::Sent);
    for _ in 0..200 {
        stage.cx.run_until_parked();
        if stage.cx.cx.windows().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(stage.cx.cx.windows().is_empty());
}

#[gpui::test]
fn every_window_prints_on_its_own(cx: &mut TestAppContext) {
    let office = PretendedOffice::with_desktop_dialog();
    let mut stage = open(cx, &Sample::of_pages(1).file("First.pdf"), &office);
    stage.keys("secondary-p");
    stage.wait_for("the question", |_| office.times_asked() == 1);
    let opened = stage.cx.update(|_, cx| {
        cx.open_window(WindowOptions::default(), |window, cx| {
            cx.new(|cx| Recto::new(Texts::new(Language::En), window, cx))
        })
    });
    stage.settle();
    drop(opened);
    let own = stage.cx.update(|window, _| window.window_handle());
    let other = stage
        .cx
        .cx
        .windows()
        .into_iter()
        .filter(|window| *window != own)
        .find_map(|window| window.downcast::<Recto>())
        .expect("a second window");
    let second = PretendedOffice::without_desktop_dialog(two_printers());
    let path = Sample::of_pages(1).file("Second.pdf");
    let hired = second.clone();
    other
        .update(stage.cx, |recto, window, cx| {
            recto.print_with(hired);
            recto.open(path, window, cx);
        })
        .expect("the second window is there");
    stage.settle();
    let mut elsewhere = gpui::VisualTestContext::from_window(other.into(), stage.cx);
    elsewhere.simulate_keystrokes("secondary-p");
    stage.wait_for("the other window's dialog", |_| second.times_asked() == 1);
    office.desktop_answers(Answer::Sent);
    stage.wait_for("the message", |recto| recto.message().is_some());
    assert!(!stage.read(|recto| recto.is_choosing_print()));
    let is_choosing = other.read_with(stage.cx, |recto, _| recto.is_choosing_print());
    assert!(matches!(is_choosing, Ok(true)));
}

#[gpui::test]
fn sheets_are_leafed_with_the_wheel_and_the_dialog_rests(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    office.finds_nearby(Vec::new());
    let mut stage = open_dialog(cx, &Sample::of_pages(6).file("Wheel.pdf"), &office);
    stage.wait_for("a preview", Recto::has_print_preview);
    let arrow = stage
        .bounds(at(PrintControl::NextSheet))
        .expect("the arrow")
        .center();
    let over_sheet = arrow - point(px(80.0), px(140.0));
    stage
        .cx
        .simulate_mouse_move(over_sheet, None, Modifiers::default());
    for _ in 0..3 {
        stage.cx.simulate_event(ScrollEvent {
            position: over_sheet,
            delta: ScrollDelta::Lines(point(0.0, -1.0)),
            ..ScrollEvent::default()
        });
    }
    stage.settle();
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((3, 6)));
    assert_eq!(stage.read(|recto| recto.page_position()), Some((0, 6)));
    stage.play(Duration::from_secs(3));
    let asked: usize = (0..120).map(|_| stage.frame()).sum();
    assert_eq!(asked, 0);
}

#[gpui::test]
fn a_small_window_scrolls_to_what_is_focused(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = Stage::open(cx, 480.0, 360.0);
    hire(&mut stage, &office);
    stage.show(&[Sample::of_pages(3).file("Small.pdf")]);
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    let printer = stage
        .bounds(at(PrintControl::Printers))
        .expect("the printer");
    assert!(printer.top() >= px(0.0) && printer.bottom() < px(180.0));
    for _ in 0..7 {
        stage.keys("tab");
    }
    stage.settle();
    assert_eq!(stage.focused(), Some(at(PrintControl::DoubleSided)));
    let row = stage
        .bounds(at(PrintControl::DoubleSided))
        .expect("the row");
    let start = stage.bounds(at(PrintControl::Start)).expect("the button");
    assert!(row.bottom() <= start.top());
    assert!(row.top() >= px(0.0) && start.bottom() <= px(360.0));
    press(&mut stage, PrintControl::DoubleSided);
    assert!(stage.read(|recto| {
        let choices = recto.print_choices().expect("choices");
        choices.is_double_sided()
    }));
}

#[gpui::test]
fn the_keyboard_stays_with_the_dialog_when_the_focused_part_leaves(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open_dialog(cx, &Sample::of_pages(2).file("Keys.pdf"), &office);
    press(&mut stage, PrintControl::Pages(2));
    stage.cx.simulate_input("1");
    press(&mut stage, PrintControl::Pages(0));
    stage.keys("tab");
    assert_eq!(stage.focused(), Some(at(PrintControl::Printers)));
    press(&mut stage, PrintControl::Pages(2));
    press(&mut stage, PrintControl::Pages(0));
    stage.keys("escape");
    stage.settle();
    assert!(!stage.read(|recto| recto.is_choosing_print()));
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    while stage.focused() != Some(at(PrintControl::NextSheet)) {
        stage.keys("tab");
    }
    stage.press_and_release("enter");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((1, 2)));
    stage.keys("left");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((0, 2)));
    stage.keys("escape");
    stage.settle();
    assert!(!stage.read(|recto| recto.is_choosing_print()));
    stage.keys("pagedown");
    stage.settle();
    assert_eq!(stage.read(|recto| recto.page_position()), Some((1, 2)));
}

#[gpui::test]
fn a_number_that_cannot_be_used_is_corrected_before_anything_is_printed(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open_dialog(cx, &Sample::of_pages(2).file("Numbers.pdf"), &office);
    press(&mut stage, PrintControl::FitToPaper);
    for _ in 0..7 {
        stage.keys("tab");
    }
    stage.cx.simulate_input("5");
    stage.keys("enter");
    stage.settle();
    assert!(office.orders().is_empty());
    assert!(stage.read(|recto| recto.is_choosing_print()));
    stage.keys("shift-tab");
    for _ in 0..4 {
        stage.keys("shift-tab");
    }
    stage.cx.simulate_input("0");
    stage.keys("enter");
    stage.settle();
    assert!(office.orders().is_empty());
    office.prints(Answer::Sent);
    stage.keys("enter");
    stage.wait_for("the message", |recto| recto.message().is_some());
    let settings = printed_settings(&office);
    assert_eq!(settings.copies, 1);
    assert_eq!(settings.scaling, Scaling::Percent(10.0));
}

#[gpui::test]
fn trying_again_prints_the_same_document_even_from_another_tab(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let files = ["First.pdf", "Second.pdf"].map(|name| Sample::of_pages(6).file(name));
    let mut stage = open(cx, &files[1], &office);
    stage.show(&files[..1]);
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    press(&mut stage, PrintControl::Pages(2));
    stage.cx.simulate_input("4-5");
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the order", |_| office.orders().len() == 1);
    stage.click(Control::Tab(TabId(1)));
    stage.settle();
    office.prints(Answer::Gone);
    stage.wait_for("the message", |recto| recto.message().is_some());
    stage.settle();
    stage.click(Control::Edit(recto::markup::beads::EditControl::Strip));
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    let title = stage.read(|recto| recto.current_title());
    assert_eq!(title.as_deref(), Some("First"));
    office.prints(Answer::Sent);
    press(&mut stage, PrintControl::Start);
    stage.wait_for("the second order", |_| office.orders().len() == 2);
    let again = office.orders()[1].clone();
    assert_eq!(again.job.title, "First");
    assert!(matches!(
        again.settings.expect("settings").pages,
        Pages::Ranges(_)
    ));
}

#[gpui::test]
fn a_dialog_that_comes_too_late_stays_away_from_the_stage(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    office.hesitates();
    let mut stage = open(cx, &Sample::of_pages(3).file("Late.pdf"), &office);
    stage.keys("secondary-p");
    stage.wait_for("the question", |_| office.times_asked() == 1);
    stage.keys("f5");
    stage.settle();
    office.makes_up_its_mind();
    for _ in 0..40 {
        stage.frame();
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(stage.read(|recto| recto.is_presenting() && !recto.is_choosing_print()));
    stage.keys("escape");
    stage.settle();
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
}

#[gpui::test]
fn the_preview_begins_with_the_page_that_is_read(cx: &mut TestAppContext) {
    let usual = Abilities {
        usually_double_sided: true,
        ..abilities()
    };
    let office =
        PretendedOffice::without_desktop_dialog(vec![Printer::pretended("Both", true, usual)]);
    let mut stage = open(cx, &Sample::of_pages(10).file("Reading.pdf"), &office);
    for _ in 0..4 {
        stage.keys("pagedown");
        stage.settle();
    }
    stage.keys("secondary-p");
    stage.wait_for("the own dialog", Recto::is_choosing_print);
    stage.settle();
    assert_eq!(stage.read(|recto| recto.previewed_sheet()), Some((2, 5)));
}

#[gpui::test]
fn what_stops_printing_is_spoken(cx: &mut TestAppContext) {
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut stage = open_dialog(cx, &Sample::of_pages(4).file("Spoken.pdf"), &office);
    stage.cx.simulate_accessibility_activation();
    press(&mut stage, PrintControl::Pages(2));
    stage.cx.simulate_input("2-9");
    stage.settle();
    stage.settle();
    assert!(spoken(&mut stage).contains("The document has only 4 pages."));
    press(&mut stage, PrintControl::Printers);
    assert!(spoken(&mut stage).contains("Looking for printers…"));
    press(&mut stage, PrintControl::Listed(0));
    assert!(spoken(&mut stage).contains("The printer is paused."));
}

#[gpui::test]
fn random_printing_never_breaks_anything(cx: &mut TestAppContext) {
    const KEYS: [&str; 22] = [
        "secondary-p",
        "secondary-p",
        "secondary-p",
        "tab",
        "shift-tab",
        "tab",
        "enter",
        "space",
        "escape",
        "left",
        "right",
        "up",
        "down",
        "pagedown",
        "pageup",
        "secondary-r",
        "secondary-6",
        "f5",
        "f9",
        "secondary-e",
        "secondary-z",
        "ctrl-tab",
    ];
    const DIGITS: [&str; 6] = ["1", "7", "-", ",", " ", "x"];
    let files = [
        Sample::of_pages(1).file("One.pdf"),
        Sample::of_pages(30).file("Thirty.pdf"),
        file_with("Form.pdf", &form()),
    ];
    let mut stage = Stage::open(cx, 1280.0, 900.0);
    stage.show(&files);
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = |limit: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) as usize % limit
    };
    let hire_somebody = |stage: &mut Stage, number: usize| {
        let office = match number % 3 {
            0 => PretendedOffice::with_desktop_dialog(),
            1 => PretendedOffice::without_desktop_dialog(two_printers()),
            _ => PretendedOffice::without_desktop_dialog(Vec::new()),
        };
        hire(stage, &office);
        office
    };
    let mut office = hire_somebody(&mut stage, 1);
    let mut orders = 0;
    for step in 0..500 {
        let position = point(px(random(1280) as f32), px(random(900) as f32));
        match random(14) {
            0..6 => stage.keys(KEYS[random(KEYS.len())]),
            6 | 7 => stage.click_at(point(
                px(280.0 + random(720) as f32),
                px(150.0 + random(560) as f32),
            )),
            8 => stage.click_at(position),
            9 => stage.cx.simulate_input(DIGITS[random(DIGITS.len())]),
            10 => {
                office.desktop_answers([Answer::Sent, Answer::Gone][random(2)].clone());
                office.prints([Answer::Sent, Answer::Refuses][random(2)].clone());
            }
            11 => office.finds_nearby(vec![network_printer("Hall")]),
            12 => office
                .connects((random(2) == 0).then(|| Printer::pretended("Hall", true, abilities()))),
            _ => {
                let (width, height) = (480 + random(1000), 360 + random(700));
                let size = gpui::size(px(width as f32), px(height as f32));
                stage.cx.simulate_resize(size);
            }
        }
        stage.frame();
        if step % 90 == 89 {
            orders += office.orders().len();
            office = hire_somebody(&mut stage, random(3));
        }
    }
    assert!(orders > 0);
    for _ in 0..6 {
        stage.keys("escape");
        stage.settle();
    }
    if stage.bounds(at(PrintControl::Stop)).is_some() {
        press(&mut stage, PrintControl::Stop);
    }
    stage.wait_for("the end", |recto| {
        !recto.is_choosing_print() && recto.print_status().is_none()
    });
    assert_ne!(stage.read(|recto| recto.mode()), Mode::Search);
}
