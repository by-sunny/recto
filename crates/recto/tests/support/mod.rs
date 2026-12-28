#![allow(dead_code, reason = "every test file uses its own part")]

pub mod frames;

use gpui::{
    App, Bounds, Context, Entity, InputEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point, TestAppContext,
    VisualTestContext, Window, point, px, size,
};
use recto::{Control, Recto, prepare};
use recto_i18n::{Language, Texts};
use std::collections::VecDeque;
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub const FRAME: Duration = Duration::from_micros(8333);
const LONGEST_WAIT: Duration = Duration::from_secs(240);
const CHAIN_OF_EFFECTS: usize = 6;

pub struct Sample {
    pages: Vec<Vec<&'static str>>,
    link: Option<&'static str>,
    sections: Vec<(&'static str, usize, Option<usize>)>,
}

impl Sample {
    pub fn of_pages(count: usize) -> Self {
        Self {
            pages: vec![vec!["The quick brown fox", "jumps over the lazy dog"]; count],
            link: None,
            sections: Vec::new(),
        }
    }

    pub fn without_text() -> Self {
        Self {
            pages: vec![Vec::new(); 2],
            link: None,
            sections: Vec::new(),
        }
    }

    pub fn saying_on_every(mut self, distance: usize, line: &'static str) -> Self {
        for page in self.pages.iter_mut().step_by(distance) {
            page.push(line);
        }
        self
    }

    pub fn linking_to(mut self, address: &'static str) -> Self {
        self.link = Some(address);
        self
    }

    pub fn with_sections(mut self, sections: &[(&'static str, usize)]) -> Self {
        self.sections = sections
            .iter()
            .map(|(title, page)| (*title, *page, None))
            .collect();
        self
    }

    pub fn with_sections_on_lines(mut self, sections: &[(&'static str, usize, usize)]) -> Self {
        self.sections = sections
            .iter()
            .map(|(title, page, down)| (*title, *page, Some(*down)))
            .collect();
        self
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut objects: Vec<String> = Vec::new();
        let page_id = |page: usize| 4 + page * 2;
        let count = self.pages.len();
        let link_id = 4 + count * 2;
        let outline_id = link_id + 1;
        let kids: Vec<_> = (0..count)
            .map(|page| format!("{} 0 R", page_id(page)))
            .collect();
        let outlines = if self.sections.is_empty() {
            String::new()
        } else {
            format!("/Outlines {outline_id} 0 R")
        };
        objects.push(format!("<</Type/Catalog/Pages 2 0 R{outlines}>>"));
        objects.push(format!(
            "<</Type/Pages/Kids[{}]/Count {count}/MediaBox[0 0 595 842]>>",
            kids.join(" ")
        ));
        objects.push("<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_owned());
        for (page, lines) in self.pages.iter().enumerate() {
            let annotations = if self.link.is_some() && page == 0 {
                format!("/Annots[{link_id} 0 R]")
            } else {
                String::new()
            };
            objects.push(format!(
                "<</Type/Page/Parent 2 0 R/Resources<</Font<</F 3 0 R>>>>/Contents {} 0 R{annotations}>>",
                page_id(page) + 1
            ));
            let mut content = String::from("BT /F 18 Tf 22 TL 72 700 Td ");
            for line in lines {
                let _ = write!(content, "({line}) Tj T* ");
            }
            content.push_str("ET");
            objects.push(format!(
                "<</Length {}>>stream\n{content}\nendstream",
                content.len()
            ));
        }
        objects.push(format!(
            "<</Type/Annot/Subtype/Link/Rect[72 400 300 440]/A<</S/URI/URI({})>>>>",
            self.link.unwrap_or("https://example.com/")
        ));
        if !self.sections.is_empty() {
            let last = outline_id + self.sections.len();
            objects.push(format!(
                "<</First {} 0 R/Last {last} 0 R/Count {}>>",
                outline_id + 1,
                self.sections.len()
            ));
            for (index, (title, page, down)) in self.sections.iter().enumerate() {
                let own = outline_id + 1 + index;
                let next = if own < last {
                    format!("/Next {} 0 R", own + 1)
                } else {
                    String::new()
                };
                let view = down.map_or_else(
                    || "/Fit".to_owned(),
                    |down| format!("/XYZ 0 {} null", 842 - down),
                );
                objects.push(format!(
                    "<</Title({title})/Parent {outline_id} 0 R{next}/Dest[{} 0 R{view}]>>",
                    page_id(*page)
                ));
            }
        }
        let mut file = String::from("%PDF-1.7\n");
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(file.len());
            let _ = write!(file, "{} 0 obj\n{object}\nendobj\n", index + 1);
        }
        let table = file.len();
        let _ = write!(file, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for offset in offsets {
            let _ = writeln!(file, "{offset:010} 00000 n ");
        }
        let _ = write!(
            file,
            "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n",
            objects.len() + 1
        );
        file.into_bytes()
    }

    pub fn file(&self, name: &str) -> PathBuf {
        file_with(name, &self.bytes())
    }
}

pub fn file_with(name: &str, bytes: &[u8]) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = std::env::temp_dir().join(format!(
        "recto-app-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&folder).expect("a folder for test files");
    let path = folder.join(name);
    std::fs::write(&path, bytes).expect("a test file");
    path
}

#[derive(Debug, Clone)]
pub enum Quick {
    Pointer(PlatformInput),
    Key(String),
    Letter(Keystroke),
    Frame,
}

pub fn quick_click(position: Point<Pixels>) -> Vec<Quick> {
    quick_drag(position, position)
}

pub fn quick_drag(from: Point<Pixels>, to: Point<Pixels>) -> Vec<Quick> {
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    let moved = |position, pressed_button| MouseMoveEvent {
        position,
        pressed_button,
        modifiers,
    };
    let pressed = MouseDownEvent {
        position: from,
        button,
        modifiers,
        click_count: 1,
        first_mouse: false,
    };
    let released = MouseUpEvent {
        position: to,
        button,
        modifiers,
        click_count: 1,
    };
    let mut inputs = vec![
        Quick::Pointer(moved(from, None).to_platform_input()),
        Quick::Pointer(pressed.to_platform_input()),
    ];
    if from != to {
        inputs.push(Quick::Pointer(moved(to, Some(button)).to_platform_input()));
    }
    inputs.push(Quick::Pointer(released.to_platform_input()));
    inputs
}

pub fn quick_keys(keys: &str) -> Vec<Quick> {
    keys.split(' ')
        .map(|key| Quick::Key(key.to_owned()))
        .collect()
}

pub fn quick_text(text: &str) -> Vec<Quick> {
    text.chars()
        .map(|letter| {
            let key = match letter {
                ' ' => "space".to_owned(),
                letter => letter.to_lowercase().to_string(),
            };
            Quick::Letter(Keystroke {
                modifiers: Modifiers {
                    shift: letter.is_uppercase(),
                    ..Modifiers::default()
                },
                key,
                key_char: Some(letter.to_string()),
            })
        })
        .collect()
}

fn take_quickly(mut inputs: VecDeque<Quick>, window: &mut Window, cx: &mut App) {
    match inputs.pop_front() {
        Some(Quick::Pointer(input)) => {
            window.dispatch_event(input, cx);
        }
        Some(Quick::Key(key)) => {
            let system = cx.platform_info().os;
            let keystroke = Keystroke::parse_with_os(&key, system).expect("a key");
            window.dispatch_keystroke(keystroke, cx);
        }
        Some(Quick::Letter(keystroke)) => {
            window.dispatch_keystroke(keystroke, cx);
        }
        Some(Quick::Frame) => {
            window.simulate_next_frame(cx);
        }
        None => return,
    }
    after_consequences(CHAIN_OF_EFFECTS, inputs, window, cx);
}

fn after_consequences(links: usize, inputs: VecDeque<Quick>, window: &Window, cx: &mut App) {
    window.defer(cx, move |window, cx| match links {
        0 => take_quickly(inputs, window, cx),
        links => after_consequences(links - 1, inputs, window, cx),
    });
}

pub struct Stage<'a> {
    pub app: Entity<Recto>,
    pub cx: &'a mut VisualTestContext,
    has_quit: bool,
}

impl Drop for Stage<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.quit();
        }
    }
}

impl<'a> Stage<'a> {
    pub fn open(cx: &'a mut TestAppContext, width: f32, height: f32) -> Self {
        Self::open_after(cx, width, height, |_| ())
    }

    pub fn open_after(
        cx: &'a mut TestAppContext,
        width: f32,
        height: f32,
        prepare_more: impl FnOnce(&mut App),
    ) -> Self {
        cx.executor().allow_parking();
        let texts = Texts::new(Language::En);
        cx.update(prepare).expect("fonts load");
        cx.update(prepare_more);
        let (app, cx) = cx.add_window_view(|window, cx| Recto::new(texts, window, cx));
        cx.simulate_resize(size(px(width), px(height)));
        let mut stage = Self {
            app,
            cx,
            has_quit: false,
        };
        stage.play(Duration::from_millis(900));
        stage
    }

    pub fn quit(&mut self) {
        if !std::mem::replace(&mut self.has_quit, true) {
            let context = self.cx.cx.clone();
            context.quit();
        }
    }

    pub fn show(&mut self, files: &[PathBuf]) {
        for file in files {
            let file = file.clone();
            self.cx.update(|window, cx| {
                self.app
                    .update(cx, |recto, cx| recto.open(file, window, cx));
            });
            self.cx.run_until_parked();
        }
        self.play(Duration::from_millis(900));
    }

    pub fn frame(&mut self) -> usize {
        self.cx.executor().advance_clock(FRAME);
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.simulate_next_frame(cx))
    }

    pub fn play(&mut self, time: Duration) {
        let frames = time.as_micros() / FRAME.as_micros();
        for _ in 0..frames {
            self.frame();
        }
    }

    pub fn settle(&mut self) {
        self.play(Duration::from_millis(1200));
    }

    pub fn wait_for(&mut self, what: &str, mut done: impl FnMut(&Recto) -> bool) {
        for _ in 0..600 {
            self.frame();
            if self.app.read_with(self.cx, |recto, _| done(recto)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("{what} did not happen");
    }

    pub fn wait_long_for(&mut self, what: &str, mut done: impl FnMut(&Recto) -> bool) {
        let started = Instant::now();
        while started.elapsed() < LONGEST_WAIT {
            self.frame();
            if self.app.read_with(self.cx, |recto, _| done(recto)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        panic!("{what} did not happen");
    }

    pub fn bounds(&mut self, control: Control) -> Option<Bounds<Pixels>> {
        let name: &'static str = Box::leak(format!("{control:?}").into_boxed_str());
        self.cx.debug_bounds(name)
    }

    pub fn click(&mut self, control: Control) {
        let bounds = self
            .bounds(control)
            .unwrap_or_else(|| panic!("{control:?} is on screen"));
        self.click_at(bounds.center());
    }

    pub fn click_at(&mut self, position: Point<Pixels>) {
        self.cx
            .simulate_mouse_move(position, None, Modifiers::default());
        self.cx.simulate_click(position, Modifiers::default());
    }

    pub fn within_one_frame(&mut self, inputs: impl IntoIterator<Item = Quick>) {
        let inputs = inputs.into_iter().collect();
        self.cx
            .update(|window, cx| take_quickly(inputs, window, cx));
        self.cx.run_until_parked();
    }

    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.hold(from, to);
        self.release(to);
    }

    pub fn hold(&mut self, from: (f32, f32), to: (f32, f32)) {
        let modifiers = Modifiers::default();
        self.cx.simulate_event(MouseDownEvent {
            position: point(px(from.0), px(from.1)),
            button: MouseButton::Left,
            modifiers,
            click_count: 1,
            first_mouse: false,
        });
        for step in 1..=4 {
            let share = step as f32 / 4.0;
            self.frame();
            self.cx.simulate_event(MouseMoveEvent {
                position: point(
                    px(from.0 + (to.0 - from.0) * share),
                    px(from.1 + (to.1 - from.1) * share),
                ),
                pressed_button: Some(MouseButton::Left),
                modifiers,
            });
        }
    }

    pub fn release(&mut self, at: (f32, f32)) {
        self.cx.simulate_event(MouseUpEvent {
            position: point(px(at.0), px(at.1)),
            button: MouseButton::Left,
            modifiers: Modifiers::default(),
            click_count: 1,
        });
    }

    pub fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.frame();
    }

    pub fn press_and_release(&mut self, key: &str) {
        self.cx.simulate_keystrokes(key);
        let keystroke = Keystroke {
            modifiers: Modifiers::default(),
            key: key.to_owned(),
            key_char: None,
        };
        self.cx.simulate_event(KeyUpEvent { keystroke });
        self.frame();
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Recto, &mut Window, &mut Context<Recto>)) {
        self.cx.update(|window, cx| {
            self.app.update(cx, |recto, cx| change(recto, window, cx));
        });
        self.cx.run_until_parked();
        self.frame();
    }

    pub fn ready_to_edit(&mut self) {
        self.wait_for("the edit session", Recto::is_ready_to_edit);
        self.settle();
    }

    pub fn read<R>(&mut self, read: impl FnOnce(&Recto) -> R) -> R {
        self.app.read_with(self.cx, |recto, _| read(recto))
    }

    pub fn focused(&mut self) -> Option<Control> {
        let app = self.app.clone();
        self.cx
            .update(|window, cx| app.read(cx).focused_control(window))
    }
}

pub fn encrypted() -> PathBuf {
    let bytes = include_bytes!("../../../recto-document/tests/files/encrypted.pdf");
    file_with("Secret.pdf", bytes)
}

fn file_of(objects: &[String]) -> Vec<u8> {
    let mut file = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(file.len());
        let _ = write!(file, "{} 0 obj\n{object}\nendobj\n", index + 1);
    }
    let table = file.len();
    let _ = write!(file, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        let _ = writeln!(file, "{offset:010} 00000 n ");
    }
    let _ = write!(
        file,
        "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n",
        objects.len() + 1
    );
    file.into_bytes()
}

fn form_with(extra: Option<&str>, template: Option<&str>) -> Vec<u8> {
    let widget = |rest: &str, area: &str| {
        format!("<</Type/Annot/Subtype/Widget/P 3 0 R/F 4/Rect[{area}]/DA(/Helv 12 Tf 0 g){rest}>>")
    };
    let empty = "<</Type/XObject/Subtype/Form/BBox[0 0 20 20]/Length 0>>stream\n\nendstream";
    let mut fields = vec!["5 0 R", "6 0 R", "7 0 R", "8 0 R"];
    if extra.is_some() {
        fields.push("10 0 R");
    }
    let fields = fields.join(" ");
    let xfa = template.map_or_else(String::new, |_| {
        format!("/XFA[(template) {} 0 R]", 10 + usize::from(extra.is_some()))
    });
    let mut objects = vec![
        format!(
            "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[{fields}]{xfa}/DA(/Helv 12 Tf 0 g)/DR<</Font<</Helv 4 0 R>>>>>>>>"
        ),
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>".to_owned(),
        format!("<</Type/Page/Parent 2 0 R/Resources<</Font<</F 4 0 R>>>>/Annots[{fields}]>>"),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_owned(),
        widget("/FT/Tx/T(name)/TU(Full name)/Ff 2", "72 680 320 704"),
        widget("/FT/Tx/T(remarks)/Ff 4096", "72 580 320 660"),
        widget(
            "/FT/Btn/T(agree)/AS/Off/V/Off/MK<</CA(4)/BC[0]>>/AP<</N<</Yes 9 0 R/Off 9 0 R>>>>",
            "72 540 92 560",
        ),
        widget(
            "/FT/Ch/T(country)/Ff 131072/Opt[(Austria)(Poland)(Turkey)]/V(Austria)",
            "72 500 220 522",
        ),
        empty.to_owned(),
    ];
    objects.extend(extra.map(|rest| widget(rest, "350 500 500 560")));
    objects.extend(template.map(|template| {
        format!(
            "<</Length {}>>stream\n{template}\nendstream",
            template.len()
        )
    }));
    file_of(&objects)
}

pub fn form() -> Vec<u8> {
    form_with(None, None)
}

pub fn form_with_template(template: &str) -> Vec<u8> {
    form_with(None, Some(template))
}

pub fn signed_form() -> Vec<u8> {
    form_with(
        Some(
            "/FT/Sig/T(signature)/V<</Type/Sig/Filter/Adobe.PPKLite/Name(Someone)/ByteRange[0 10 20 30]/Contents<00>>>",
        ),
        None,
    )
}
