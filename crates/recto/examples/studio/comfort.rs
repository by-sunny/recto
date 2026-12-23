use super::{Area, MouseButton, Outcome, Set, Studio};
use recto::Page;
use recto::arrangement::PageLayout;
use recto_document::PageRect;
use std::path::Path;

fn panel_area(set: &Set) -> Area {
    Area {
        x: set.width - 470.0,
        y: 0.0,
        width: 470.0,
        height: set.height.min(620.0),
    }
}

pub fn pages(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    for (page, state) in [
        (Page::Menu, "menu"),
        (Page::Recent, "recent"),
        (Page::View, "view"),
        (Page::Settings, "settings"),
        (Page::Language, "language"),
        (Page::OpeningLayout, "opening-layout"),
        (Page::Shortcuts, "shortcuts"),
        (Page::Info, "info"),
        (Page::About, "about"),
        (Page::Components, "components"),
        (Page::Licence(0), "licence"),
    ] {
        studio.change(|recto, window, cx| recto.toggle_panel(page, window, cx))?;
        studio.settle();
        studio.save(&to(state))?;
        studio.keys("escape")?;
        studio.settle();
    }
    Ok(())
}

pub fn films(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("film-{name}-{state}.png"));
    let area = panel_area(set);
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    let (x, y) = studio.more();
    studio.click(x, y)?;
    studio.film(area, 4, &to("menu-opens"))?;
    studio.settle();
    studio.change(|recto, window, cx| recto.show_page(Page::Settings, window, cx))?;
    studio.film(area, 4, &to("menu-becomes-settings"))?;
    studio.settle();
    studio.change(|recto, window, cx| recto.show_page(Page::Language, window, cx))?;
    studio.film(area, 4, &to("settings-becomes-languages"))?;
    studio.settle();
    studio.keys("escape")?;
    studio.film(area, 4, &to("languages-go-back"))?;
    studio.settle();
    studio.click(x, y)?;
    studio.film(area, 4, &to("settings-close"))?;
    studio.settle();
    studio.keys("ctrl-,")?;
    studio.film(area, 4, &to("settings-open"))
}

pub fn layouts(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let whole = Area {
        x: 0.0,
        y: 0.0,
        width: set.width,
        height: set.height,
    };
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    for (layout, state) in [
        (PageLayout::Pairs, "two-pages"),
        (PageLayout::PairsWithCover, "two-pages-cover"),
        (PageLayout::Single, "single"),
        (PageLayout::Continuous, "continuous"),
    ] {
        studio.change(|recto, _, cx| recto.arrange_pages(layout, cx))?;
        studio.film(whole, 4, &to(&format!("film-{state}")))?;
        studio.settle();
        studio.save(&to(state))?;
    }
    studio.change(|recto, window, cx| recto.turn_view(true, window, cx))?;
    studio.film(whole, 4, &to("film-turned"))?;
    studio.settle();
    studio.save(&to("turned"))?;
    studio.keys("f9")?;
    studio.settle();
    studio.save(&to("turned-side"))
}

const REMEMBERED: &str = r#"{"documents": [
    {"path": "/home/ada/Documents/University/Linear Algebra Script.pdf", "opened": 9, "page": 41},
    {"path": "/home/ada/Documents/Contracts/Rental agreement.pdf", "opened": 8, "page": 1},
    {"path": "/home/ada/Downloads/Notes on the Printed Page.pdf", "opened": 7, "page": 3},
    {"path": "/home/ada/Documents/A very long file name that somebody forgot to shorten before sending it to everyone.pdf", "opened": 6, "page": 3},
    {"path": "/home/ada/Documents/Taxes/2025/Invoice 2025-114.pdf", "opened": 5, "page": 3},
    {"path": "/home/ada/Desktop/Boarding pass.pdf", "opened": 4, "page": 1}
]}"#;

fn whole(set: &Set) -> Area {
    Area {
        x: 0.0,
        y: 0.0,
        width: set.width,
        height: set.height,
    }
}

fn with_memory(set: &Set, target: &Path) -> Outcome<Studio> {
    let folder = target.join("memory");
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("history.json"), REMEMBERED)?;
    let empty = Set {
        files: Vec::new(),
        ..*set
    };
    let mut studio = Studio::open(&empty)?;
    studio.change(|_, _, cx| recto::remember_in(&folder, cx))?;
    let dark = set.dark;
    studio.change(|recto, _, cx| recto.set_preferences(super::preferences(dark), cx))?;
    studio.settle();
    Ok(studio)
}

pub fn start(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let mut studio = with_memory(set, target)?;
    studio.save(&to("start"))?;
    studio.hover(set.width / 2.0, set.height * 0.72)?;
    studio.settle();
    studio.save(&to("start-hover"))?;
    let (x, y) = studio.more();
    studio.click(x, y)?;
    studio.settle();
    studio.save(&to("start-menu"))?;
    studio.change(|recto, window, cx| recto.show_page(Page::Recent, window, cx))?;
    studio.settle();
    studio.save(&to("start-menu-recent"))
}

pub fn stage(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    studio.keys("f5")?;
    studio.film(whole(set), 4, &to("film-stage-begins"))?;
    studio.settle();
    studio.save(&to("stage"))?;
    studio.keys("pagedown")?;
    studio.film(whole(set), 4, &to("film-stage-next"))?;
    studio.settle();
    studio.keys("b")?;
    studio.film(whole(set), 4, &to("film-stage-black"))?;
    studio.settle();
    studio.keys("b escape")?;
    studio.film(whole(set), 4, &to("film-stage-ends"))
}

pub fn rail(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(120, cx))?;
    studio.settle();
    studio.save(&to("rail"))?;
    let edge = Area {
        x: set.width - 240.0,
        y: 0.0,
        width: 240.0,
        height: 420.0,
    };
    studio.hover(set.width - 5.0, 300.0)?;
    studio.film(edge, 4, &to("film-rail-near"))?;
    studio.settle();
    studio.press(set.width - 5.0, 330.0, 1)?;
    studio.film(edge, 4, &to("film-rail-grabbed"))?;
    studio.settle();
    studio.save(&to("rail-grabbed"))?;
    studio.release(set.width - 5.0, 330.0, 1)?;
    studio.hover(400.0, 330.0)?;
    for _ in 0..200 {
        studio.step();
    }
    studio.film(edge, 4, &to("film-rail-leaves"))
}

pub fn busy(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(1, cx))?;
    let mut pictures = Vec::new();
    for _ in 0..8 {
        for _ in 0..12 {
            studio.step();
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        pictures.push(studio.cut(whole(set))?);
    }
    super::sheet(&pictures, 4).save(target.join(format!("{name}-film-busy.png")))?;
    Ok(())
}

fn frame_of_ones_own() -> recto::WindowFrame {
    let tiling = gpui::Tiling::default();
    let layout = gpui::WindowButtonLayout {
        left: [None; 3],
        right: [
            Some(gpui::WindowButton::Minimize),
            Some(gpui::WindowButton::Maximize),
            Some(gpui::WindowButton::Close),
        ],
    };
    recto::WindowFrame::Desktop(gpui::Decorations::Client { tiling }, Some(layout))
}

pub fn casing(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-casing-{state}.png"));
    let empty = Set {
        files: Vec::new(),
        ..*set
    };
    let mut studio = Studio::open(&empty)?;
    studio.change(|recto, _, cx| recto.pretend_decorations(frame_of_ones_own(), cx))?;
    studio.settle();
    studio.save(&to("start"))?;
    for file in set.files.clone() {
        studio.change(|recto, window, cx| recto.open(file, window, cx))?;
    }
    studio.settle();
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    studio.save(&to("read"))?;
    studio.keys("ctrl-2")?;
    studio.settle();
    studio.save(&to("wide-page"))?;
    studio.keys("f9 ctrl-f")?;
    studio.settle();
    studio.save(&to("side"))?;
    studio.keys("escape ctrl-,")?;
    studio.settle();
    studio.save(&to("settings"))
}

pub fn tabs(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-film-tab-{state}.png"));
    let area = Area {
        x: 0.0,
        y: 0.0,
        width: 640.0,
        height: 80.0,
    };
    let mut studio = Studio::open(set)?;
    let from = (120.0, 37.0);
    studio.hover(from.0, from.1)?;
    studio.press(from.0, from.1, 1)?;
    studio.film_with(area, 2, &to("moves"), |studio, time| {
        let x = from.0 + (time as f32 * 0.5).min(230.0);
        studio.move_to(x, from.1, Some(MouseButton::Left))
    })?;
    studio.release(from.0 + 230.0, from.1, 1)?;
    studio.film(area, 2, &to("falls"))
}

pub fn turning(set: &Set, target: &Path) -> Outcome<()> {
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    studio.change(|recto, window, cx| recto.turn_view(true, window, cx))?;
    for _ in 0..14 {
        studio.step();
    }
    studio.save(&target.join("turning.png"))
}

impl Studio {
    fn on_page(&mut self, (x, y): (f32, f32)) -> (f32, f32) {
        let spot = PageRect {
            left: x,
            right: x,
            top: y,
            bottom: y,
        };
        let mut shown = None;
        let asked = self.change(|recto, _, _| shown = recto.window_rect(0, spot));
        let shown = asked.ok().and(shown);
        shown.map_or((0.0, 0.0), |shown| (shown.x, shown.y))
    }
}

pub fn turned_work(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    for (quarters, side) in [(1, "right"), (2, "over"), (3, "left")] {
        let picture = |state: &str| target.join(format!("work-{name}-{side}-{state}.png"));
        let mut studio = Studio::open(set)?;
        studio.settle();
        for _ in 0..quarters {
            studio.change(|recto, window, cx| recto.turn_view(true, window, cx))?;
            studio.settle();
        }
        studio.keys("secondary-3")?;
        studio.settle();
        let places = [
            ("d", (120.0, 300.0), (330.0, 360.0)),
            ("n", (420.0, 180.0), (420.0, 180.0)),
            ("t", (120.0, 460.0), (120.0, 460.0)),
        ];
        for (key, from, to) in places {
            studio.keys(key)?;
            studio.settle();
            let (from, to) = (studio.on_page(from), studio.on_page(to));
            studio.press(from.0, from.1, 1)?;
            for step in 1..=20 {
                let share = step as f32 / 20.0;
                let swing = (share * 9.0).sin() * (to.0 - from.0).abs().min(14.0);
                studio.move_to(
                    from.0 + (to.0 - from.0) * share + swing,
                    from.1 + (to.1 - from.1) * share + swing,
                    Some(MouseButton::Left),
                )?;
                studio.step();
            }
            studio.release(to.0, to.1, 1)?;
            studio.settle();
            if key == "n" {
                studio.write("Ask the landlord about this")?;
                studio.settle();
                studio.save(&picture("note"))?;
                studio.keys("escape")?;
            }
            if key == "t" {
                studio.write("Written on a turned page")?;
                studio.settle();
                studio.save(&picture("writing"))?;
                studio.keys("secondary-enter")?;
            }
            studio.settle();
        }
        let at = studio.on_page((130.0, 460.0));
        studio.click(at.0, at.1)?;
        studio.settle();
        studio.save(&picture("picked"))?;
    }
    Ok(())
}
