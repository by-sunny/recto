use super::{Area, Outcome, Set, Studio};
use recto::Page;
use recto::arrangement::PageLayout;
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
