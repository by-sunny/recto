use super::{Area, Outcome, Set, Studio, preferences, sheet};
use recto::Page;
use std::path::Path;

const EVERY: usize = 2;

fn above(width: f32, height: f32) -> Area {
    Area {
        x: 0.0,
        y: 0.0,
        width,
        height,
    }
}

impl Studio {
    fn every_other_frame(
        &mut self,
        area: Area,
        pictures: usize,
        columns: u32,
        path: &Path,
    ) -> Outcome<()> {
        let mut shown = Vec::new();
        for _ in 0..pictures {
            for _ in 0..EVERY {
                self.step();
            }
            shown.push(self.cut(area)?);
        }
        sheet(&shown, columns).save(path)?;
        println!("{}", path.display());
        Ok(())
    }
}

pub(super) fn bars(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |what: &str| target.join(format!("leaving-{name}-{what}.png"));
    let mut studio = Studio::open(set)?;
    studio.settle();
    studio.keys("t")?;
    studio.settle();
    studio.click(520.0, 420.0)?;
    studio.write("Hello")?;
    studio.settle();
    let around = Area {
        x: 330.0,
        y: 330.0,
        width: 460.0,
        height: 120.0,
    };
    studio.save(&to("text-before"))?;
    studio.keys("escape")?;
    studio.every_other_frame(around, 12, 3, &to("text"))?;
    studio.settle();
    studio.keys("d")?;
    studio.drag((480.0, 420.0), (600.0, 440.0))?;
    studio.settle();
    studio.keys("n escape")?;
    studio.settle();
    studio.click(540.0, 430.0)?;
    studio.settle();
    studio.save(&to("drawing-before"))?;
    studio.keys("escape")?;
    studio.every_other_frame(around, 12, 3, &to("drawing"))?;
    studio.settle();
    let right = Area {
        x: set.width - 420.0,
        y: 0.0,
        width: 420.0,
        height: 80.0,
    };
    studio.keys("ctrl-f")?;
    studio.write("page")?;
    studio.settle();
    studio.save(&to("search-before"))?;
    studio.keys("escape")?;
    studio.every_other_frame(right, 12, 3, &to("search"))
}

const LONG_NOTE: &str =
    "a note with so many words that they fill more than a single row of the card";

pub(super) fn surfaces(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |what: &str| target.join(format!("leaving-{name}-{what}.png"));
    let area = |x: f32, y: f32, width: f32, height: f32| Area {
        x,
        y,
        width,
        height,
    };
    let mut studio = Studio::open(set)?;
    studio.settle();
    let leave = |studio: &mut Studio, what: &str, keys: &str, area: Area| -> Outcome<()> {
        studio.settle();
        let before = studio.cut(area)?;
        let mut shown = vec![before];
        studio.keys(keys)?;
        for _ in 0..7 {
            studio.step();
            studio.step();
            shown.push(studio.cut(area)?);
        }
        sheet(&shown, 4).save(to(what))?;
        println!("{}", to(what).display());
        studio.settle();
        Ok(())
    };
    let right = area(set.width - 340.0, 0.0, 340.0, 420.0);
    let middle = area(set.width / 2.0 - 260.0, 160.0, 520.0, 380.0);
    studio.click(set.width - 37.0, 37.0)?;
    leave(&mut studio, "menu", "escape", right)?;
    studio.change(|recto, window, cx| recto.toggle_panel(Page::Settings, window, cx))?;
    leave(&mut studio, "settings", "escape", right)?;
    studio.change(|recto, _, cx| recto.show_address("https://example.com/some/page", cx))?;
    leave(&mut studio, "link", "escape", middle)?;
    studio.keys("s")?;
    leave(&mut studio, "signing", "escape", middle)?;
    studio.keys("escape n")?;
    studio.click(520.0, 420.0)?;
    studio.write(LONG_NOTE)?;
    let note = area(500.0, 360.0, 320.0, 160.0);
    leave(&mut studio, "note", "escape", note)?;
    studio.keys("escape ctrl-w")?;
    leave(&mut studio, "question", "escape", middle)?;
    studio.keys("f9")?;
    leave(&mut studio, "side", "f9", area(0.0, 0.0, 480.0, 420.0))?;
    studio.keys("ctrl-l")?;
    let foot = area(set.width / 2.0 - 160.0, set.height - 90.0, 320.0, 90.0);
    leave(&mut studio, "page-number", "escape", foot)?;
    leave(&mut studio, "foot", "ctrl-w enter", foot)
}

pub(super) fn last_tab(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |what: &str| target.join(format!("leaving-{name}-{what}.png"));
    let mut studio = Studio::open(set)?;
    studio.keys("ctrl-- ctrl--")?;
    studio.settle();
    studio.save(&to("tab-before"))?;
    studio.keys("ctrl-w")?;
    studio.every_other_frame(above(set.width, 90.0), 12, 2, &to("tab"))
}

pub(super) fn turning_dark(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |what: &str| target.join(format!("turning-{name}-{what}.png"));
    let turn = |studio: &mut Studio, dark: bool| {
        studio.change(|recto, _, cx| recto.set_preferences(preferences(dark), cx))
    };
    let area = above(set.width, 100.0);
    let mut studio = Studio::open(set)?;
    studio.keys("ctrl-e down down down")?;
    studio.settle();
    for (what, dark) in [("dark", true), ("bright", false)] {
        turn(&mut studio, dark)?;
        studio.every_other_frame(area, 16, 1, &to(what))?;
        studio.settle();
    }
    let mut shown = Vec::new();
    for turned in 0..7 {
        turn(&mut studio, turned % 2 == 0)?;
        for _ in 0..4 {
            studio.step();
            shown.push(studio.cut(area)?);
        }
    }
    for _ in 0..12 {
        studio.step();
        shown.push(studio.cut(area)?);
    }
    sheet(&shown, 1).save(to("quickly"))?;
    studio.settle();
    studio.cut(area)?.save(to("quickly-at-rest"))?;
    let dark = Set {
        dark: true,
        files: set.files.clone(),
        ..*set
    };
    let mut fresh = Studio::open(&dark)?;
    fresh.keys("ctrl-e down down down")?;
    fresh.settle();
    fresh.cut(area)?.save(to("always-dark"))?;
    println!("{}", to("quickly").display());
    Ok(())
}

pub(super) fn spaces(set: &Set, target: &Path) -> Outcome<()> {
    let mut studio = Studio::open(set)?;
    studio.settle();
    let mut shown = Vec::new();
    studio.keys("tab")?;
    for row in 0..6 {
        let field = Area {
            x: 425.0,
            y: 184.0 + row as f32 * 80.0,
            width: 120.0,
            height: 72.0,
        };
        studio.write("Hamburg")?;
        studio.settle();
        shown.push(studio.cut(field)?);
        for _ in 0..3 {
            studio.write(" ")?;
            studio.settle();
            shown.push(studio.cut(field)?);
        }
        studio.keys(if row < 5 { "tab" } else { "escape" })?;
        studio.settle();
        shown.push(studio.cut(field)?);
    }
    let path = target.join("spaces-in-fields.png");
    sheet(&shown, 5).save(&path)?;
    println!("{}", path.display());
    studio.keys("t")?;
    studio.settle();
    studio.click(700.0, 400.0)?;
    let around = Area {
        x: 670.0,
        y: 380.0,
        width: 140.0,
        height: 40.0,
    };
    let mut shown = Vec::new();
    for text in ["Hamburg", " ", " ", " ", "i", " ", " "] {
        studio.write(text)?;
        studio.settle();
        shown.push(studio.cut(around)?);
    }
    studio.keys("escape")?;
    studio.settle();
    shown.push(studio.cut(around)?);
    let path = target.join("spaces-in-a-text-box.png");
    sheet(&shown, 4).save(&path)?;
    println!("{}", path.display());
    Ok(())
}
