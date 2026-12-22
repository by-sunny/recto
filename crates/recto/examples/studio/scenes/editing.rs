use super::{Area, MouseButton, Outcome, Set, Studio, sheet};
use recto_document::PageRect;
use std::path::Path;

const PAGE: Area = Area {
    x: 330.0,
    y: 140.0,
    width: 560.0,
    height: 330.0,
};

impl Studio {
    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.step();
        }
    }

    fn sweep_over(
        &mut self,
        from: (f32, f32),
        to: (f32, f32),
        frames: usize,
        mut each: impl FnMut(&mut Self, usize) -> Outcome<()>,
    ) -> Outcome<()> {
        self.press(from.0, from.1, 1)?;
        for frame in 1..=frames {
            let share = frame as f32 / frames as f32;
            self.move_to(
                from.0 + (to.0 - from.0) * share,
                from.1 + (to.1 - from.1) * share,
                Some(MouseButton::Left),
            )?;
            self.step();
            each(self, frame)?;
        }
        self.release(to.0, to.1, 1)
    }

    fn scribble(&mut self, left: f32, top: f32) -> Outcome<()> {
        self.press(left, top, 1)?;
        for step in 1..=60 {
            let angle = step as f32 * 0.35;
            self.move_to(
                left + step as f32 * 3.2,
                top + angle.sin() * 22.0,
                Some(MouseButton::Left),
            )?;
            self.step();
        }
        self.release(left + 192.0, top, 1)
    }
}

pub(super) fn marks(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("marks-{name}-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    let (x, y) = studio.pen();
    studio.click(x, y)?;
    studio.settle();
    let mut film = Vec::new();
    studio.sweep_over((346.0, 171.0), (700.0, 236.0), 24, |studio, frame| {
        if frame % 3 == 0 {
            film.push(studio.cut(PAGE)?);
        }
        Ok(())
    })?;
    sheet(&film, 2).save(to("dragging"))?;
    film.clear();
    for _ in 0..10 {
        film.push(studio.cut(PAGE)?);
        studio.step();
    }
    sheet(&film, 2).save(to("handover"))?;
    studio.settle();
    studio.save(&to("highlighted"))?;
    studio.keys("escape")?;
    studio.settle();
    studio.drag((346.0, 440.0), (760.0, 470.0))?;
    studio.settle();
    studio.save(&to("bar"))?;
    Ok(())
}

fn tool_at(index: usize) -> (f32, f32) {
    (1242.0, 228.5 + index as f32 * 37.0)
}

pub(super) fn objects(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("objects-{name}-{state}.png"));
    let folder = target.join("signatures");
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| {
        recto.keep_signatures_in(folder);
        recto.go_to_page(2, cx);
    })?;
    studio.settle();
    let (x, y) = studio.pen();
    studio.click(x, y)?;
    studio.settle();
    let (x, y) = tool_at(1);
    studio.click(x, y)?;
    studio.settle();
    studio.save(&to("tray-lines"))?;
    let (x, y) = tool_at(2);
    studio.click(x, y)?;
    studio.settle();
    studio.save(&to("tray-draw"))?;
    studio.scribble(420.0, 320.0)?;
    studio.settle();
    studio.save(&to("drawn"))?;
    let (x, y) = tool_at(3);
    studio.click(x, y)?;
    studio.click(700.0, 330.0)?;
    studio.frames(4);
    studio.write("Ask about this")?;
    studio.settle();
    studio.save(&to("typing"))?;
    studio.keys("escape")?;
    studio.settle();
    studio.save(&to("typed"))?;
    let (x, y) = tool_at(4);
    studio.click(x, y)?;
    studio.click(880.0, 260.0)?;
    studio.settle();
    studio.write("Why sixteen and not twenty? Look at the folding again before the exam.")?;
    studio.settle();
    studio.save(&to("note"))?;
    studio.keys("escape")?;
    studio.settle();
    studio.save(&to("noted"))?;
    let (x, y) = tool_at(5);
    studio.click(x, y)?;
    studio.settle();
    studio.scribble(560.0, 330.0)?;
    studio.settle();
    studio.save(&to("signing"))?;
    studio.click(640.0, 221.0)?;
    studio.settle();
    studio.write("Lena Berger")?;
    studio.settle();
    studio.save(&to("signing-typed"))?;
    studio.keys("enter")?;
    studio.settle();
    studio.save(&to("signed"))?;
    studio.keys("escape")?;
    studio.settle();
    studio.click(470.0, 300.0)?;
    studio.settle();
    studio.save(&to("picked"))?;
    studio.click(720.0, 330.0)?;
    studio.settle();
    studio.save(&to("picked-text"))?;
    studio.keys("escape f9")?;
    studio.settle();
    studio.click(150.0, 37.0)?;
    studio.settle();
    studio.save(&to("list"))?;
    studio.keys("ctrl-w")?;
    studio.settle();
    studio.save(&to("question"))
}

pub(super) fn forms(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("forms-{name}-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.settle();
    studio.save(&to("open"))?;
    studio.keys("tab")?;
    studio.write("Lena Berger")?;
    studio.settle();
    studio.save(&to("typing"))?;
    studio.keys("tab")?;
    studio.settle();
    studio.save(&to("selected"))?;
    studio.write("Graz")?;
    studio.keys("tab")?;
    studio.write("First line of the remarks, long enough to be broken into a second one")?;
    studio.keys("enter")?;
    studio.write("And a new paragraph")?;
    studio.settle();
    studio.save(&to("paragraphs"))?;
    studio.keys("tab")?;
    studio.write("AT123456")?;
    studio.settle();
    studio.save(&to("cells"))?;
    studio.keys("tab tab space")?;
    studio.settle();
    studio.save(&to("checked"))?;
    studio.keys("tab right")?;
    studio.settle();
    studio.keys("tab")?;
    studio.settle();
    studio.save(&to("menu"))?;
    studio.keys("escape")?;
    studio.settle();
    studio.click(720.0, 400.0)?;
    studio.settle();
    studio.save(&to("list"))?;
    studio.keys("escape")?;
    studio.click(850.0, 385.0)?;
    studio.settle();
    studio.save(&to("button"))
}

const fn area(x: f32, y: f32, width: f32, height: f32) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

pub(super) fn films(set: &Set, target: &Path) -> Outcome<()> {
    let to = |name: &str| target.join(format!("film-{name}.png"));
    let folder = target.join("signatures");
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| {
        recto.keep_signatures_in(folder);
        recto.go_to_page(2, cx);
    })?;
    studio.settle();
    studio.drag((346.0, 250.0), (760.0, 309.0))?;
    studio.settle();
    studio.click(536.0, 219.0)?;
    studio.film(area(330.0, 190.0, 620.0, 140.0), 2, &to("sweep"))?;
    studio.settle();
    studio.keys("ctrl-z")?;
    studio.settle();
    let (x, y) = studio.pen();
    studio.click(x, y)?;
    studio.settle();
    let palette = area(1020.0, 190.0, 260.0, 420.0);
    let (x, y) = tool_at(1);
    studio.click(x, y)?;
    studio.film(palette, 4, &to("tray"))?;
    let (x, y) = tool_at(2);
    studio.click(x, y)?;
    studio.film(palette, 4, &to("tray-switch"))?;
    studio.click(x, y)?;
    studio.film(palette, 4, &to("tray-back"))?;
    studio.settle();
    studio.click(x, y)?;
    studio.film_with(palette, 4, &to("tray-interrupted"), |studio, time| {
        if time == 116 {
            studio.click(x, y)?;
        }
        Ok(())
    })?;
    studio.scribble(420.0, 320.0)?;
    let page = area(380.0, 240.0, 420.0, 150.0);
    studio.film(page, 2, &to("stroke-handover"))?;
    studio.settle();
    studio.keys("ctrl-z")?;
    studio.settle();
    studio.scribble(420.0, 320.0)?;
    studio.film(area(0.0, 0.0, 330.0, 70.0), 2, &to("unsaved"))?;
    let mut frames = Vec::new();
    for stroke in 0..4 {
        let x = 560.0 + stroke as f32 * 50.0;
        studio.drag((x, 330.0), (x + 30.0, 370.0))?;
        for _ in 0..3 {
            frames.push(studio.cut(area(540.0, 310.0, 230.0, 80.0))?);
            studio.step();
        }
    }
    sheet(&frames, 3).save(to("strokes-quickly"))?;
    studio.settle();
    studio.keys("ctrl-z")?;
    studio.settle();
    let (x, y) = tool_at(4);
    studio.click(x, y)?;
    studio.settle();
    studio.click(860.0, 340.0)?;
    let note = area(820.0, 300.0, 330.0, 150.0);
    studio.film(note, 2, &to("note-opens"))?;
    studio.write("Why sixteen?")?;
    studio.settle();
    studio.keys("escape")?;
    studio.film(note, 2, &to("note-closes"))?;
    studio.settle();
    studio.keys("escape")?;
    studio.settle();
    studio.click(470.0, 300.0)?;
    studio.film(area(330.0, 220.0, 420.0, 140.0), 2, &to("pick"))?;
    studio.settle();
    studio.keys("s")?;
    studio.settle();
    studio.scribble(540.0, 330.0)?;
    studio.settle();
    studio.click(822.0, 537.0)?;
    studio.film(area(480.0, 280.0, 340.0, 200.0), 2, &to("signature"))?;
    studio.settle();
    studio.keys("escape escape f9")?;
    studio.settle();
    studio.click(146.0, 37.0)?;
    studio.film(area(0.0, 0.0, 330.0, 220.0), 4, &to("list"))?;
    studio.settle();
    studio.keys("ctrl-w")?;
    studio.film(area(400.0, 230.0, 480.0, 230.0), 2, &to("question"))
}

pub(super) fn form_films(set: &Set, target: &Path) -> Outcome<()> {
    let to = |name: &str| target.join(format!("film-{name}.png"));
    let mut studio = Studio::open(set)?;
    studio.settle();
    let form = area(370.0, 220.0, 540.0, 330.0);
    studio.keys("tab")?;
    studio.settle();
    studio.write("Lena")?;
    studio.settle();
    studio.keys("tab")?;
    let mut frames = Vec::new();
    for _ in 0..8 {
        frames.push(studio.cut(area(480.0, 240.0, 420.0, 50.0))?);
        studio.step();
    }
    sheet(&frames, 2).save(to("field-handover"))?;
    studio.settle();
    studio.keys("shift-tab")?;
    studio.film(form, 2, &to("field-ring"))?;
    studio.settle();
    studio.click(720.0, 400.0)?;
    studio.film(area(620.0, 360.0, 280.0, 240.0), 4, &to("choices"))?;
    studio.settle();
    studio.keys("escape")?;
    studio.settle();
    studio.click(850.0, 385.0)?;
    studio.film(area(470.0, 660.0, 380.0, 140.0), 2, &to("message"))
}

fn foreign_change(path: &Path) -> Outcome<()> {
    let mut bytes = std::fs::read(path)?;
    bytes.extend_from_slice(b"\n% changed by another program\n");
    std::fs::write(path, bytes)?;
    Ok(())
}

pub(super) fn messages(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("messages-{name}-{state}.png"));
    let folder = target.join(format!("messages-{name}"));
    std::fs::create_dir_all(&folder)?;
    let mut copies = Vec::new();
    for file in &set.files {
        let copy = folder.join(file.file_name().ok_or("a file name")?);
        std::fs::copy(file, &copy)?;
        copies.push(copy);
    }
    let [notes, registration, contract, scan, restricted] = copies.as_slice() else {
        return Err("notes, registration, contract, scan and restricted".into());
    };
    let open = |file: &std::path::PathBuf| {
        Studio::open(&Set {
            files: vec![file.clone()],
            language: set.language,
            ..*set
        })
    };
    let mut studio = open(registration)?;
    studio.frames(40);
    studio.keys("tab")?;
    studio.write("Lena Berger")?;
    studio.keys("tab")?;
    studio.settle();
    studio.save(&to("calculated"))?;
    studio.keys("ctrl-s")?;
    studio.frames(30);
    studio.save(&to("required"))?;
    let mut studio = open(contract)?;
    studio.frames(40);
    studio.keys("tab")?;
    studio.write("Lena Berger")?;
    studio.keys("tab")?;
    studio.settle();
    studio.save(&to("signed-hint"))?;
    studio.keys("ctrl-s")?;
    studio.settle();
    studio.save(&to("signed"))?;
    let mut studio = open(restricted)?;
    studio.frames(40);
    studio.keys("tab")?;
    studio.write("Lena Berger")?;
    studio.settle();
    studio.save(&to("restricted"))?;
    let mut studio = open(scan)?;
    studio.settle();
    studio.keys("ctrl-f")?;
    studio.write("printed")?;
    studio.settle();
    studio.save(&to("no-text"))?;
    let mut studio = open(notes)?;
    let shelter = folder.join("recovery");
    studio.change(|recto, _, cx| {
        recto.keep_recovery_copies_in(shelter.clone());
        recto.go_to_page(2, cx);
    })?;
    studio.settle();
    studio.drag((346.0, 250.0), (760.0, 309.0))?;
    studio.settle();
    studio.click(376.0, 219.0)?;
    studio.settle();
    foreign_change(notes)?;
    studio.frames(300);
    studio.save(&to("changed"))?;
    studio.keys("ctrl-s")?;
    studio.settle();
    studio.save(&to("changed-question"))?;
    studio.keys("escape")?;
    std::fs::remove_file(notes)?;
    studio.frames(300);
    studio.save(&to("deleted"))
}

pub(super) fn narrow(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("slim-{name}-{state}.png"));
    let folder = target.join("signatures-slim");
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| {
        recto.keep_signatures_in(folder);
        recto.go_to_page(2, cx);
    })?;
    studio.settle();
    let (x, y) = studio.pen();
    studio.click(x, y)?;
    studio.settle();
    studio.save(&to("palette"))?;
    studio.keys("d")?;
    studio.settle();
    studio.save(&to("tray"))?;
    studio.keys("s")?;
    studio.settle();
    studio.save(&to("signing"))
}

pub(super) fn saving(set: &Set, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("saving-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.settle();
    studio.keys("d")?;
    studio.settle();
    studio.scribble(420.0, 320.0)?;
    studio.settle();
    studio.keys("ctrl-s")?;
    studio.settle();
    studio.save(&to("result"))?;
    println!(
        "unsaved: {}",
        studio
            .window
            .update(&mut studio.cx, |recto, _, _| recto.has_unsaved_changes())?
    );
    Ok(())
}

const FIRST_LINE: (f32, f32) = (29.0, 54.0);

pub(super) fn gallery(set: &Set, target: &Path) -> Outcome<()> {
    let folder = target.join("gallery");
    std::fs::create_dir_all(&folder)?;
    for file in &set.files {
        let name = file.file_stem().and_then(|name| name.to_str());
        let name = name.ok_or("a file name")?;
        let copy = folder.join(format!("{name}.pdf"));
        std::fs::copy(file, &copy)?;
        let mut studio = Studio::open(&Set {
            files: vec![copy],
            language: set.language,
            ..*set
        })?;
        studio.settle();
        if name.starts_with("form") {
            studio.fill_in()?;
        } else {
            for page in 0..4 {
                studio.annotate(page)?;
            }
        }
        studio.keys("escape escape escape")?;
        studio.settle();
        studio.keys("ctrl-s")?;
        studio.settle();
        for page in 0..if name.starts_with("form") { 1 } else { 4 } {
            studio.change(|recto, _, cx| recto.go_to_page(page, cx))?;
            studio.settle();
            let area = studio.page_area(page)?;
            println!("{name} {page} {} {}", area.width, area.height);
            studio
                .cut(area)?
                .save(folder.join(format!("{name}-{page}-window.png")))?;
        }
    }
    Ok(())
}

impl Studio {
    fn page_area(&mut self, page: usize) -> Outcome<Area> {
        self.window
            .update(&mut self.cx, |recto, _, _| {
                let size = recto.page_size(page)?;
                let whole = PageRect {
                    left: 0.0,
                    top: 0.0,
                    right: size.width,
                    bottom: size.height,
                };
                let rect = recto.window_rect(page, whole)?;
                Some(area(rect.x, rect.y, rect.width, rect.height))
            })?
            .ok_or_else(|| "a page".into())
    }

    fn fill_in(&mut self) -> Outcome<()> {
        self.keys("tab")?;
        self.write("Zoë Grüber")?;
        self.keys("tab")?;
        self.write("Graz")?;
        self.keys("tab")?;
        self.write("First line of the remarks, long enough to be broken into a second one")?;
        self.keys("enter")?;
        self.write("And a new paragraph")?;
        self.keys("tab")?;
        self.write("AT123456")?;
        self.keys("tab tab space tab right tab down enter")?;
        self.settle();
        Ok(())
    }

    fn annotate(&mut self, page: usize) -> Outcome<()> {
        self.change(|recto, _, cx| recto.go_to_page(page, cx))?;
        self.settle();
        let page = self.page_area(page)?;
        let size = self
            .window
            .update(&mut self.cx, |recto, _, _| recto.zoom().unwrap_or(1.0))?
            as f32;
        let per_point = 96.0 / 72.0 * size;
        let at = |x: f32, y: f32| {
            (
                page.x + (FIRST_LINE.0 + x) * per_point,
                page.y + (FIRST_LINE.1 + y) * per_point,
            )
        };
        for (key, from, to) in [
            ("h", at(1.0, 0.0), at(270.0, 0.0)),
            ("u", at(1.0, 24.5), at(110.0, 24.5)),
            ("k", at(130.0, 24.5), at(240.0, 24.5)),
            ("w", at(1.0, 49.0), at(200.0, 49.0)),
        ] {
            self.keys(key)?;
            self.settle();
            self.sweep_over(from, to, 12, |_, _| Ok(()))?;
            self.settle();
        }
        self.keys("d")?;
        self.settle();
        let (x, y) = at(10.0, 95.0);
        self.scribble(x, y)?;
        self.settle();
        self.keys("t")?;
        self.settle();
        let (x, y) = at(5.0, 135.0);
        self.click(x, y)?;
        self.write("Grüße an Łukasz")?;
        self.keys("escape")?;
        self.settle();
        self.keys("n")?;
        self.settle();
        let (x, y) = at(190.0, 80.0);
        self.click(x, y)?;
        self.settle();
        self.write("A note")?;
        self.keys("escape")?;
        self.settle();
        self.keys("s")?;
        self.settle();
        let is_signing = self
            .window
            .update(&mut self.cx, |recto, _, _| recto.is_signing())?;
        if is_signing {
            self.click(640.0, 221.0)?;
            self.settle();
            self.write("Lena")?;
            self.keys("enter")?;
            self.settle();
            self.keys("delete")?;
            self.settle();
        }
        let (x, y) = at(130.0, 150.0);
        self.click(x, y)?;
        self.settle();
        self.keys("escape")?;
        self.settle();
        Ok(())
    }
}
