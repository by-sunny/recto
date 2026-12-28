#[path = "comfort.rs"]
mod comfort;
mod editing;
mod leaving;
mod printing;
mod recognition;

use gpui::{
    AnyWindowHandle, AppContext, HeadlessAppContext, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, WindowHandle,
    point, px, size,
};
use image::{Rgba, RgbaImage, imageops};
use recto::preferences::{Appearance, Preferences};
use recto::{Recto, prepare};
use recto_i18n::{Language, Texts};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const FRAME: Duration = Duration::from_nanos(8_333_333);
const SETTLING_FRAMES: usize = 400;
const FILM_TIMES: [u64; 8] = [0, 50, 100, 150, 200, 300, 450, 700];

type Outcome<T> = Result<T, Box<dyn Error>>;

struct Studio {
    cx: HeadlessAppContext,
    window: WindowHandle<Recto>,
    width: f32,
    scale: f32,
}

struct Set {
    width: f32,
    height: f32,
    scale: f32,
    dark: bool,
    language: Language,
    files: Vec<PathBuf>,
}

impl Studio {
    fn open(set: &Set) -> Outcome<Self> {
        let fonts = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("Inter"));
        let mut cx = HeadlessAppContext::with_platform(fonts, Arc::new(()), || {
            gpui_platform::current_headless_renderer()
        });
        cx.allow_parking();
        let texts = Texts::new(set.language);
        cx.update(prepare)?;
        let window = cx.open_window(size(px(set.width), px(set.height)), |window, cx| {
            cx.new(|cx| Recto::new(texts, window, cx))
        })?;
        let mut studio = Self {
            cx,
            window,
            width: set.width,
            scale: set.scale,
        };
        studio
            .cx
            .simulate_window_scale_factor_change(studio.handle(), set.scale);
        let dark = set.dark;
        studio.change(|recto, _, cx| {
            recto.set_preferences(preferences(dark), cx);
        })?;
        for file in &set.files {
            let file = file.clone();
            studio.change(|recto, window, cx| recto.open(file, window, cx))?;
        }
        studio.settle();
        Ok(studio)
    }

    fn handle(&self) -> AnyWindowHandle {
        self.window.into()
    }

    fn change(
        &mut self,
        change: impl FnOnce(&mut Recto, &mut gpui::Window, &mut gpui::Context<Recto>),
    ) -> Outcome<()> {
        self.window
            .update(&mut self.cx, |recto, window, cx| change(recto, window, cx))?;
        Ok(())
    }

    fn step(&mut self) -> usize {
        self.cx.advance_clock(FRAME);
        self.cx.run_until_parked();
        self.cx
            .update_window(self.handle(), |_, window, cx| {
                window.simulate_next_frame(cx)
            })
            .unwrap_or(0)
    }

    fn settle(&mut self) {
        let mut quiet = 0;
        for _ in 0..SETTLING_FRAMES {
            let running = self.step();
            quiet = if running == 0 { quiet + 1 } else { 0 };
            if quiet > 60 {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn resize(&mut self, width: f32, height: f32) -> Outcome<()> {
        self.width = width;
        self.cx.update_window(self.handle(), |_, window, _| {
            window.resize(size(px(width), px(height)));
        })?;
        let (handle, scale) = (self.handle(), self.scale);
        self.cx.simulate_window_scale_factor_change(handle, scale);
        self.cx.run_until_parked();
        Ok(())
    }

    fn send(&mut self, event: PlatformInput) -> Outcome<()> {
        self.cx.update_window(self.handle(), |_, window, cx| {
            window.dispatch_event(event, cx);
        })?;
        self.cx.run_until_parked();
        Ok(())
    }

    fn hover(&mut self, x: f32, y: f32) -> Outcome<()> {
        self.move_to(x, y, None)
    }

    fn move_to(&mut self, x: f32, y: f32, button: Option<MouseButton>) -> Outcome<()> {
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position: spot(x, y),
            pressed_button: button,
            modifiers: Modifiers::default(),
        }))
    }

    fn press(&mut self, x: f32, y: f32, clicks: usize) -> Outcome<()> {
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: spot(x, y),
            modifiers: Modifiers::default(),
            click_count: clicks,
            first_mouse: false,
        }))
    }

    fn release(&mut self, x: f32, y: f32, clicks: usize) -> Outcome<()> {
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: spot(x, y),
            modifiers: Modifiers::default(),
            click_count: clicks,
        }))
    }

    fn click(&mut self, x: f32, y: f32) -> Outcome<()> {
        self.hover(x, y)?;
        self.press(x, y, 1)?;
        self.release(x, y, 1)
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) -> Outcome<()> {
        self.press(from.0, from.1, 1)?;
        for step in 1..=8 {
            let share = step as f32 / 8.0;
            self.step();
            self.move_to(
                from.0 + (to.0 - from.0) * share,
                from.1 + (to.1 - from.1) * share,
                Some(MouseButton::Left),
            )?;
        }
        self.release(to.0, to.1, 1)
    }

    fn keys(&mut self, keys: &str) -> Outcome<()> {
        let os = self.cx.update(|cx| cx.platform_info().os);
        for key in keys.split(' ') {
            let keystroke = Keystroke::parse_with_os(key, os)?;
            self.cx.update_window(self.handle(), |_, window, cx| {
                window.dispatch_keystroke(keystroke, cx);
            })?;
            self.cx.run_until_parked();
        }
        Ok(())
    }

    fn write(&mut self, text: &str) -> Outcome<()> {
        let keys: Vec<String> = text
            .chars()
            .map(|character| match character {
                ' ' => "space".to_owned(),
                other => other.to_string(),
            })
            .collect();
        self.keys(&keys.join(" "))
    }

    fn picture(&mut self) -> Outcome<RgbaImage> {
        let handle = self.handle();
        Ok(self.cx.capture_screenshot(handle)?)
    }

    fn save(&mut self, path: &Path) -> Outcome<()> {
        self.picture()?.save(path)?;
        println!("{}", path.display());
        Ok(())
    }

    fn cut(&mut self, area: Area) -> Outcome<RgbaImage> {
        let scale = self.scale;
        let pixels = |value: f32| (value * scale).round() as u32;
        let mut picture = self.picture()?;
        Ok(imageops::crop(
            &mut picture,
            pixels(area.x),
            pixels(area.y),
            pixels(area.width),
            pixels(area.height),
        )
        .to_image())
    }

    fn film(&mut self, area: Area, columns: u32, path: &Path) -> Outcome<()> {
        self.film_with(area, columns, path, |_, _| Ok(()))
    }

    fn film_with(
        &mut self,
        area: Area,
        columns: u32,
        path: &Path,
        mut during: impl FnMut(&mut Self, u64) -> Outcome<()>,
    ) -> Outcome<()> {
        let mut pictures = Vec::new();
        let mut frame = 0;
        for time in FILM_TIMES {
            while frame * 25 / 3 < time {
                self.step();
                frame += 1;
                during(self, frame * 25 / 3)?;
            }
            pictures.push(self.cut(area)?);
        }
        sheet(&pictures, columns).save(path)?;
        println!("{}", path.display());
        Ok(())
    }

    fn search(&self) -> (f32, f32) {
        (self.width - 115.0, 37.0)
    }

    fn pen(&self) -> (f32, f32) {
        (self.width - 73.0, 37.0)
    }

    fn more(&self) -> (f32, f32) {
        (self.width - 37.0, 37.0)
    }
}

#[derive(Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

fn preferences(dark: bool) -> Preferences {
    Preferences {
        appearance: if dark {
            Appearance::Dark
        } else {
            Appearance::Light
        },
        ..Preferences::default()
    }
}

fn spot(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn sheet(pictures: &[RgbaImage], columns: u32) -> RgbaImage {
    const GAP: u32 = 8;
    let (width, height) = pictures.first().map_or((1, 1), RgbaImage::dimensions);
    let rows = (pictures.len() as u32).div_ceil(columns);
    let mut whole = RgbaImage::from_pixel(
        width * columns + GAP * (columns - 1),
        height * rows + GAP * (rows - 1),
        Rgba([255, 0, 170, 255]),
    );
    for (index, picture) in pictures.iter().enumerate() {
        let index = index as u32;
        imageops::replace(
            &mut whole,
            picture,
            i64::from((index % columns) * (width + GAP)),
            i64::from((index / columns) * (height + GAP)),
        );
    }
    whole
}

fn states(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    studio.hover(640.0, 500.0)?;
    studio.settle();
    studio.save(&to("read"))?;
    let (x, y) = studio.pen();
    studio.click(x, y)?;
    studio.settle();
    studio.save(&to("palette"))?;
    studio.click(x, y)?;
    studio.settle();
    let (x, y) = studio.search();
    studio.click(x, y)?;
    studio.settle();
    studio.write("margin")?;
    studio.settle();
    studio.save(&to("search"))?;
    studio.keys("escape")?;
    studio.settle();
    studio.drag((405.0, 171.0), (760.0, 200.0))?;
    studio.settle();
    studio.save(&to("select"))?;
    studio.click(37.0, 37.0)?;
    studio.settle();
    studio.save(&to("side"))?;
    let (x, y) = studio.more();
    studio.click(x, y)?;
    studio.settle();
    studio.save(&to("menu"))?;
    studio.keys("escape")?;
    for _ in 0..260 {
        studio.step();
    }
    studio.save(&to("rest"))
}

fn narrow(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    studio.save(&to("read"))?;
    studio.keys("ctrl-e")?;
    studio.settle();
    studio.save(&to("palette"))?;
    studio.keys("escape ctrl-f")?;
    studio.write("margin")?;
    studio.settle();
    studio.save(&to("search"))
}

fn notices(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("{name}-{state}.png"));
    let none = Set {
        files: Vec::new(),
        language: set.language,
        ..*set
    };
    let mut studio = Studio::open(&none)?;
    studio.save(&to("welcome"))?;
    let file = |name: &str, bytes: &[u8]| -> Outcome<PathBuf> {
        let path = target.join(name);
        std::fs::write(&path, bytes)?;
        Ok(path)
    };
    let secret = include_bytes!("../../../recto-document/tests/files/encrypted.pdf");
    let path = file("Contract.pdf", secret)?;
    studio.change(|recto, window, cx| recto.open(path, window, cx))?;
    studio.settle();
    studio.save(&to("locked"))?;
    studio.write("wrong")?;
    studio.keys("enter")?;
    studio.settle();
    studio.save(&to("rejected"))?;
    let path = file("Holiday plan.pdf", b"%PDF-1.7 broken")?;
    studio.change(|recto, window, cx| recto.open(path, window, cx))?;
    studio.settle();
    studio.save(&to("failed"))?;
    for path in set.files.clone() {
        studio.change(|recto, window, cx| recto.open(path, window, cx))?;
    }
    studio.settle();
    studio.keys("f9")?;
    studio.settle();
    studio.save(&to("contents-pages"))?;
    studio.click(146.0, 26.0)?;
    studio.change(|recto, _, cx| recto.go_to_page(40, cx))?;
    studio.settle();
    studio.save(&to("contents"))?;
    studio.keys("ctrl-l")?;
    studio.settle();
    studio.save(&to("page-number"))?;
    studio.keys("escape")?;
    studio.change(|recto, _, cx| {
        recto.show_address(
            "https://www.ghostscript.com/documentation/index.html?version=10.6&topic=fonts",
            cx,
        )
    })?;
    studio.settle();
    studio.save(&to("link"))?;
    studio.change(|recto, _, cx| recto.show_address("file:///home/someone/.profile", cx))?;
    studio.settle();
    studio.save(&to("link-blocked"))?;
    let disguised = format!(
        "https://{}@evil.example/{}",
        "www.your-bank.example%20".repeat(12),
        "login/".repeat(60)
    );
    studio.change(|recto, _, cx| recto.show_address(&disguised, cx))?;
    studio.settle();
    studio.save(&to("link-disguised"))
}

fn details(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("detail-{name}-{state}.png"));
    let top = Area {
        x: 0.0,
        y: 0.0,
        width: set.width,
        height: 120.0,
    };
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    let (x, y) = studio.pen();
    studio.hover(x, y)?;
    for _ in 0..110 {
        studio.step();
    }
    studio.cut(top)?.save(to("tip"))?;
    studio.hover(640.0, 400.0)?;
    studio.settle();
    for (index, state) in ["one", "two", "three", "four", "five", "six"]
        .iter()
        .enumerate()
    {
        studio.keys("tab")?;
        studio.settle();
        if index != 2 {
            studio.cut(top)?.save(to(&format!("focus-{state}")))?;
        }
    }
    studio.keys("tab tab tab")?;
    studio.settle();
    studio.save(&to("focus-foot"))
}

fn languages(set: &Set, target: &Path) -> Outcome<()> {
    for language in Language::ALL {
        let set = Set {
            files: set.files.clone(),
            language,
            ..*set
        };
        let to = |state: &str| target.join(format!("language-{}-{state}.png", language.tag()));
        let mut studio = Studio::open(&set)?;
        studio.keys("f9")?;
        let (x, y) = studio.more();
        studio.click(x, y)?;
        studio.settle();
        studio.save(&to("menu"))?;
        studio.keys("escape")?;
        studio.change(|recto, _, cx| recto.show_address("https://www.ghostscript.com/", cx))?;
        studio.keys("ctrl-f")?;
        studio.write("zzzz")?;
        studio.change(|recto, _, cx| recto.show_address("https://www.ghostscript.com/", cx))?;
        studio.settle();
        studio.save(&to("link"))?;
    }
    Ok(())
}

fn seams(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let to = |state: &str| target.join(format!("seam-{name}-{state}.png"));
    let mut studio = Studio::open(set)?;
    studio.keys("ctrl-f")?;
    studio.write("the the the the the")?;
    studio.settle();
    studio.save(&to("hits"))?;
    studio.keys("escape ctrl-a")?;
    studio.settle();
    studio.save(&to("selection"))
}

fn failing(set: &Set, name: &str, target: &Path) -> Outcome<()> {
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(1, cx))?;
    for _ in 0..200 {
        studio.step();
        std::thread::sleep(Duration::from_millis(100));
    }
    studio.save(&target.join(format!("{name}-page-failed.png")))
}

fn widths(set: &Set, target: &Path) -> Outcome<()> {
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    for width in [
        1200.0, 1040.0, 960.0, 900.0, 860.0, 820.0, 780.0, 700.0, 600.0, 500.0,
    ] {
        studio.resize(width, 800.0)?;
        studio.settle();
        let picture = studio.cut(Area {
            x: 0.0,
            y: 0.0,
            width,
            height: 330.0,
        })?;
        let path = target.join(format!("width-{width}.png"));
        picture.save(&path)?;
        println!("{}", path.display());
    }
    Ok(())
}

fn switching(set: &Set, target: &Path) -> Outcome<()> {
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    for (name, from, to) in [("narrowing", 940.0, 820.0), ("widening", 820.0, 940.0)] {
        studio.resize(from, 800.0)?;
        studio.settle();
        studio.resize(to, 800.0)?;
        studio.film(
            Area {
                x: 0.0,
                y: 0.0,
                width: 820.0,
                height: 130.0,
            },
            2,
            &target.join(format!("film-{name}.png")),
        )?;
    }
    Ok(())
}

fn films(set: &Set, target: &Path) -> Outcome<()> {
    let to = |name: &str| target.join(format!("film-{name}.png"));
    let width = set.width;
    let right = Area {
        x: width - 420.0,
        y: 0.0,
        width: 420.0,
        height: 80.0,
    };
    let side = Area {
        x: width - 260.0,
        y: 0.0,
        width: 260.0,
        height: 620.0,
    };
    let left = Area {
        x: 0.0,
        y: 0.0,
        width: 460.0,
        height: 80.0,
    };
    let mut studio = Studio::open(set)?;
    studio.change(|recto, _, cx| recto.go_to_page(2, cx))?;
    studio.settle();
    let (x, y) = studio.search();
    studio.click(x, y)?;
    studio.film(right, 2, &to("search"))?;
    studio.settle();
    studio.keys("escape")?;
    studio.film(right, 2, &to("searchback"))?;
    studio.settle();
    let (x, y) = studio.pen();
    studio.click(x, y)?;
    studio.film(side, 4, &to("palette"))?;
    studio.settle();
    studio.click(x, y)?;
    studio.film(side, 4, &to("paletteback"))?;
    studio.settle();
    studio.click(x, y)?;
    studio.film_with(side, 4, &to("interrupted"), |studio, time| {
        if time == 116 {
            studio.click(x, y)?;
        }
        Ok(())
    })?;
    studio.settle();
    studio.click(120.0, 37.0)?;
    studio.film(left, 2, &to("tabs"))?;
    studio.settle();
    studio.click(280.0, 37.0)?;
    studio.settle();
    studio.click(37.0, 37.0)?;
    studio.film(
        Area {
            x: 0.0,
            y: 0.0,
            width: 640.0,
            height: 400.0,
        },
        4,
        &to("side"),
    )?;
    studio.settle();
    let (x, y) = studio.more();
    studio.click(x, y)?;
    studio.film(
        Area {
            x: width - 300.0,
            y: 0.0,
            width: 300.0,
            height: 340.0,
        },
        4,
        &to("menu"),
    )?;
    Ok(())
}

pub fn run() -> Outcome<()> {
    recto_render::initialize_for(recto::DUTIES);
    recto_ocr::initialize();
    let mut arguments = std::env::args().skip(1);
    let usage = "usage: studio <states|narrow|notices|details|languages|seams|failing|widths|switching|films|panel|panel-films|layouts|start|stage|rail|busy|casing|tabs|turning|turned-work|marks|objects|forms|messages|slim|gallery|saving|edit-films|form-films|leaving|turning-dark|spaces|printing|print-films|print-languages|recognition> <folder> <file.pdf>...";
    let (Some(kind), Some(target)) = (arguments.next(), arguments.next()) else {
        return Err(usage.into());
    };
    let target = PathBuf::from(target);
    std::fs::create_dir_all(&target)?;
    let files: Vec<_> = arguments.map(PathBuf::from).collect();
    let set = |width: f32, scale: f32, dark: bool| Set {
        width,
        height: 800.0,
        scale,
        dark,
        language: Language::En,
        files: files.clone(),
    };
    match kind.as_str() {
        "states" => {
            states(&set(1280.0, 1.5, false), "light", &target)?;
            states(&set(1280.0, 1.5, true), "dark", &target)
        }
        "narrow" => {
            narrow(&set(760.0, 1.5, false), "narrow-light", &target)?;
            narrow(&set(760.0, 1.5, true), "narrow-dark", &target)
        }
        "notices" => {
            notices(&set(1280.0, 1.5, false), "light", &target)?;
            notices(&set(1280.0, 1.5, true), "dark", &target)
        }
        "details" => {
            details(&set(1280.0, 1.5, false), "light", &target)?;
            details(&set(1280.0, 1.5, true), "dark", &target)
        }
        "languages" => languages(&set(1280.0, 1.0, false), &target),
        "seams" => {
            seams(&set(1280.0, 1.5, false), "light", &target)?;
            seams(&set(1280.0, 1.5, true), "dark", &target)
        }
        "failing" => {
            failing(&set(1280.0, 1.5, false), "light", &target)?;
            failing(&set(1280.0, 1.5, true), "dark", &target)
        }
        "widths" => widths(&set(1200.0, 1.25, false), &target),
        "switching" => switching(&set(900.0, 2.0, false), &target),
        "films" => films(&set(1280.0, 2.0, false), &target),
        "leaving" => {
            leaving::bars(&set(1280.0, 1.5, false), "wide", &target)?;
            leaving::surfaces(&set(1280.0, 1.0, false), "wide", &target)?;
            leaving::last_tab(&set(600.0, 1.5, false), "narrow", &target)
        }
        "spaces" => leaving::spaces(&set(1280.0, 2.0, false), &target),
        "turning-dark" => {
            leaving::turning_dark(&set(1280.0, 1.5, false), "wide", &target)?;
            leaving::turning_dark(&set(760.0, 1.5, false), "narrow", &target)
        }
        "panel" => {
            comfort::pages(&set(1280.0, 1.5, false), "panel-light", &target)?;
            comfort::pages(&set(1280.0, 1.5, true), "panel-dark", &target)?;
            let german = Set {
                language: Language::De,
                ..set(1280.0, 1.5, false)
            };
            comfort::pages(&german, "panel-german", &target)?;
            comfort::pages(&set(520.0, 1.5, false), "panel-narrow", &target)
        }
        "panel-films" => {
            comfort::films(&set(1280.0, 1.5, false), "light", &target)?;
            comfort::films(&set(1280.0, 1.5, true), "dark", &target)
        }
        "layouts" => {
            comfort::layouts(&set(1280.0, 1.0, false), "layout-light", &target)?;
            comfort::layouts(&set(1280.0, 1.0, true), "layout-dark", &target)
        }
        "start" => {
            comfort::start(&set(1280.0, 1.5, false), "light", &target)?;
            comfort::start(&set(1280.0, 1.5, true), "dark", &target)?;
            let german = Set {
                language: Language::De,
                ..set(560.0, 1.5, false)
            };
            comfort::start(&german, "narrow-german", &target)
        }
        "stage" => {
            comfort::stage(&set(1280.0, 1.0, false), "light", &target)?;
            comfort::stage(&set(1280.0, 1.0, true), "dark", &target)
        }
        "rail" => {
            comfort::rail(&set(1280.0, 1.5, false), "light", &target)?;
            comfort::rail(&set(1280.0, 1.5, true), "dark", &target)?;
            comfort::rail(&set(600.0, 1.5, false), "narrow", &target)
        }
        "casing" => {
            comfort::casing(&set(1100.0, 1.5, false), "light", &target)?;
            comfort::casing(&set(1100.0, 1.5, true), "dark", &target)?;
            comfort::casing(&set(640.0, 1.5, false), "narrow", &target)
        }
        "tabs" => {
            comfort::tabs(&set(1280.0, 2.0, false), "light", &target)?;
            comfort::tabs(&set(1280.0, 2.0, true), "dark", &target)
        }
        "turned-work" => {
            comfort::turned_work(&set(1280.0, 1.25, false), "light", &target)?;
            comfort::turned_work(&set(1280.0, 1.25, true), "dark", &target)
        }
        "turning" => comfort::turning(&set(1280.0, 1.25, false), &target),
        "busy" => {
            comfort::busy(&set(900.0, 1.0, false), "light", &target)?;
            comfort::busy(&set(900.0, 1.0, true), "dark", &target)
        }
        "objects" => {
            editing::objects(&set(1280.0, 1.5, false), "light", &target)?;
            editing::objects(&set(1280.0, 1.5, true), "dark", &target)
        }
        "forms" => {
            editing::forms(&set(1280.0, 1.5, false), "light", &target)?;
            editing::forms(&set(1280.0, 1.5, true), "dark", &target)
        }
        "messages" => {
            editing::messages(&set(1280.0, 1.5, false), "light", &target)?;
            editing::messages(&set(1280.0, 1.5, true), "dark", &target)
        }
        "slim" => {
            editing::narrow(&set(560.0, 1.5, false), "light", &target)?;
            editing::narrow(&set(560.0, 1.5, true), "dark", &target)
        }
        "recognition" => {
            recognition::search(&set(1280.0, 1.5, false), "light", &target)?;
            recognition::search(&set(1280.0, 1.5, true), "dark", &target)?;
            for language in Language::ALL {
                let set = Set {
                    language,
                    ..set(1280.0, 1.0, false)
                };
                recognition::settings(&set, language.tag(), &target)?;
            }
            recognition::search(&set(560.0, 1.5, false), "narrow", &target)
        }
        "saving" => editing::saving(&set(1280.0, 1.5, false), &target),
        "gallery" => editing::gallery(&set(1280.0, 2.0, false), &target),
        "edit-films" => editing::films(&set(1280.0, 2.0, false), &target),
        "form-films" => editing::form_films(&set(1280.0, 2.0, false), &target),
        "printing" => {
            printing::dialog(&set(1280.0, 1.5, false), "light", &target)?;
            printing::dialog(&set(1280.0, 1.5, true), "dark", &target)?;
            let german = Set {
                language: Language::De,
                ..set(1280.0, 1.5, false)
            };
            printing::dialog(&german, "german", &target)?;
            printing::small(&set(560.0, 1.5, false), &target)
        }
        "print-films" => {
            printing::films(&set(1280.0, 1.5, false), "light", &target)?;
            printing::films(&set(1280.0, 1.5, true), "dark", &target)
        }
        "print-languages" => printing::languages(&set(900.0, 1.0, false), &target),
        "marks" => {
            editing::marks(&set(1280.0, 2.0, false), "light", &target)?;
            editing::marks(&set(1280.0, 2.0, true), "dark", &target)
        }
        _ => Err(usage.into()),
    }
}
