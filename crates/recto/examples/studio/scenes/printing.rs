#[allow(dead_code)]
#[path = "../../../tests/support/office.rs"]
mod office;

use super::{Area, Outcome, Set, Studio};
use office::{Answer, PretendedOffice, abilities, simple_abilities, two_printers};
use recto::printing::PrintControl;
use recto::recto_print::Printer;
use recto_i18n::Language;
use std::path::Path;
use std::sync::Arc;

fn whole(set: &Set) -> Area {
    Area {
        x: 0.0,
        y: 0.0,
        width: set.width,
        height: set.height,
    }
}

fn middle(set: &Set) -> Area {
    Area {
        x: (set.width - 760.0) / 2.0,
        y: 120.0,
        width: 760.0,
        height: 560.0,
    }
}

fn studio_with(set: &Set, office: &Arc<PretendedOffice>) -> Outcome<Studio> {
    let mut studio = Studio::open(set)?;
    let office = office.clone();
    studio.change(|recto, _, _| recto.print_with(office))?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    Ok(studio)
}

fn press(studio: &mut Studio, control: PrintControl) -> Outcome<()> {
    studio.change(|recto, window, cx| recto.press_print(control, window, cx))
}

fn network_printers() -> Vec<Printer> {
    [
        "HP Color LaserJet Pro M283",
        "Brother in the hall",
        "EPSON WF-2850",
    ]
    .map(|name| Printer::pretended(name, false, simple_abilities()))
    .to_vec()
}

pub fn dialog(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut studio = studio_with(set, &office)?;
    studio.keys("ctrl-p")?;
    studio.settle();
    studio.save(&to("dialog"))?;
    press(&mut studio, PrintControl::Printers)?;
    studio.settle();
    studio.save(&to("printers"))?;
    office.finds_nearby(network_printers());
    studio.settle();
    studio.save(&to("printers-found"))?;
    press(&mut studio, PrintControl::Back)?;
    press(&mut studio, PrintControl::Papers)?;
    studio.settle();
    studio.save(&to("papers"))?;
    press(&mut studio, PrintControl::Listed(1))?;
    press(&mut studio, PrintControl::Orientation(2))?;
    studio.settle();
    studio.save(&to("small-landscape"))?;
    press(&mut studio, PrintControl::Papers)?;
    press(&mut studio, PrintControl::Listed(0))?;
    press(&mut studio, PrintControl::Orientation(0))?;
    press(&mut studio, PrintControl::DoubleSided)?;
    press(&mut studio, PrintControl::Grayscale)?;
    studio.settle();
    studio.save(&to("double-sided"))?;
    press(&mut studio, PrintControl::Pages(2))?;
    studio.write("2-900")?;
    press(&mut studio, PrintControl::FitToPaper)?;
    studio.settle();
    studio.settle();
    studio.save(&to("range"))?;
    studio.keys("escape")?;
    studio.settle();
    let desktop = PretendedOffice::with_desktop_dialog();
    studio.change(|recto, _, _| recto.print_with(desktop.clone()))?;
    studio.keys("ctrl-p")?;
    studio.settle();
    studio.save(&to("waiting"))?;
    desktop.desktop_answers(Answer::Gone);
    studio.settle();
    studio.save(&to("failed"))
}

pub fn small(set: &Set, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("narrow-{state}.png"));
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut studio = studio_with(set, &office)?;
    studio.keys("ctrl-p")?;
    studio.settle();
    studio.save(&to("dialog"))?;
    press(&mut studio, PrintControl::Printers)?;
    studio.settle();
    studio.save(&to("printers"))?;
    press(&mut studio, PrintControl::Back)?;
    studio.resize(900.0, 420.0)?;
    studio.settle();
    studio.save(&to("low"))
}

pub fn languages(set: &Set, target: &Path) -> Outcome<()> {
    for language in Language::ALL {
        let set = Set {
            language,
            files: set.files.clone(),
            ..*set
        };
        let office = PretendedOffice::without_desktop_dialog(two_printers());
        let mut studio = studio_with(&set, &office)?;
        studio.keys("ctrl-p")?;
        press(&mut studio, PrintControl::Pages(2))?;
        press(&mut studio, PrintControl::FitToPaper)?;
        studio.settle();
        studio.save(&target.join(format!("language-{}.png", language.tag())))?;
    }
    Ok(())
}

pub fn films(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("film-{name}-{state}.png"));
    let office = PretendedOffice::without_desktop_dialog(two_printers());
    let mut studio = studio_with(set, &office)?;
    studio.keys("ctrl-p")?;
    studio.film(whole(set), 4, &to("opens"))?;
    studio.settle();
    let steps = [
        (PrintControl::Orientation(2), "lies-down"),
        (PrintControl::Orientation(0), "stands-up"),
        (PrintControl::NextSheet, "next-sheet"),
        (PrintControl::DoubleSided, "both-sides"),
        (PrintControl::DoubleSided, "one-side"),
        (PrintControl::Pages(2), "range-unfolds"),
        (PrintControl::Pages(0), "range-folds"),
        (PrintControl::Printers, "printers"),
    ];
    for (control, state) in steps {
        press(&mut studio, control)?;
        studio.film(middle(set), 4, &to(state))?;
        studio.settle();
    }
    office.finds_nearby(network_printers());
    std::thread::sleep(std::time::Duration::from_millis(20));
    studio.film(middle(set), 4, &to("printers-arrive"))?;
    studio.settle();
    press(&mut studio, PrintControl::Listed(2))?;
    studio.settle();
    office.connects(Some(Printer::pretended("HP", true, abilities())));
    std::thread::sleep(std::time::Duration::from_millis(20));
    studio.film(middle(set), 4, &to("printer-connects"))?;
    studio.settle();
    studio.keys("escape")?;
    studio.film(whole(set), 4, &to("closes"))
}
