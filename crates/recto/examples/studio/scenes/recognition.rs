use super::{Area, Outcome, Set, Studio};
use recto::recto_ocr::{ReadingState, Setup};
use recto::{Page, Recto, recognize_with};
use std::path::Path;
use std::time::Duration;

const PAUSE: Duration = Duration::from_millis(4);
const LONGEST_READING: usize = 60_000;

impl Studio {
    fn wait_until(&mut self, done: impl Fn(&Recto) -> bool) -> Outcome<()> {
        for _ in 0..LONGEST_READING {
            self.step();
            if self
                .window
                .update(&mut self.cx, |recto, _, _| done(recto))?
            {
                return Ok(());
            }
            std::thread::sleep(PAUSE);
        }
        Err("the pages were not read".into())
    }
}

fn is_done(recto: &Recto) -> bool {
    recto
        .recognition_progress()
        .is_some_and(|progress| progress.state == ReadingState::Finished)
}

fn has_read(recto: &Recto, pages: usize) -> bool {
    recto
        .recognition_progress()
        .is_some_and(|progress| progress.state == ReadingState::Reading && progress.read >= pages)
}

pub fn search(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let empty = Set {
        files: Vec::new(),
        ..*set
    };
    let mut studio = Studio::open(&empty)?;
    studio.cx.update(|cx| {
        let setup = Setup {
            store: None,
            ..Setup::default()
        };
        recognize_with(setup, cx);
    });
    studio.change(|recto, _, cx| {
        let without = recto::preferences::Preferences {
            recognizes: false,
            ..recto.preferences().clone()
        };
        recto.set_preferences(without, cx);
    })?;
    studio.settle();
    let dark = set.dark;
    studio.change(|recto, _, cx| recto.set_preferences(super::preferences(dark), cx))?;
    for file in &set.files {
        let file = file.clone();
        studio.change(|recto, window, cx| recto.open(file, window, cx))?;
    }
    studio.settle();
    studio.keys("ctrl-f")?;
    studio.write("Kosinussatz")?;
    studio.wait_until(|recto| has_read(recto, 2))?;
    studio.save(&to("reading"))?;
    let right = Area {
        x: set.width - 470.0,
        y: 0.0,
        width: 470.0,
        height: 80.0,
    };
    studio.wait_until(|recto| recto.hit_position().is_some())?;
    studio.film(right, 2, &to("film-first-hit"))?;
    studio.settle();
    studio.save(&to("hit-while-reading"))?;
    studio.wait_until(is_done)?;
    studio.film(right, 2, &to("film-finished"))?;
    studio.settle();
    studio.save(&to("finished"))?;
    studio.keys("ctrl-a")?;
    studio.write("Sinussatz")?;
    studio.settle();
    studio.save(&to("exact"))?;
    for _ in 0..20 {
        let is_similar = studio
            .window
            .update(&mut studio.cx, |recto, _, _| recto.hit_is_similar())?;
        if is_similar {
            break;
        }
        studio.keys("enter")?;
    }
    studio.settle();
    studio.save(&to("similar"))?;
    studio.keys("ctrl-a")?;
    studio.write("Quaste")?;
    studio.settle();
    studio.save(&to("none"))?;
    studio.keys("escape")?;
    studio.change(|recto, _, cx| recto.go_to_page(0, cx))?;
    studio.settle();
    studio.drag((330.0, 470.0), (760.0, 620.0))?;
    studio.settle();
    studio.save(&to("selected"))?;
    studio.keys("h")?;
    studio.settle();
    studio.save(&to("marked"))?;
    studio.change(|recto, window, cx| recto.toggle_panel(Page::Settings, window, cx))?;
    studio.settle();
    studio.save(&to("settings"))
}

pub fn settings(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let mut studio = Studio::open(set)?;
    studio.change(|recto, window, cx| recto.toggle_panel(Page::Settings, window, cx))?;
    studio.settle();
    studio.save(&target.join(format!("{name}-settings.png")))
}
