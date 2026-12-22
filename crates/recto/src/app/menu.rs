use super::Recto;
use super::frame::Scene;
use super::parts::{Surface, drawing, glass, place, snapped};
use crate::actions::{MENU, MenuDown, MenuUp};
use crate::chrome::{BUTTON, GROUP_MARGIN, GROUP_PADDING, Mode, Rect, Slot};
use crate::controls::Control;
use crate::glass::{Backdrop, denser};
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::{mix, unit};
use crate::preferences::Appearance;
use crate::theme::{blend, faded};
use gpui::{
    AnyElement, Context, FocusHandle, MouseButton, Role, SharedString, Window, fill, point,
    prelude::*, px,
};
use std::rc::Rc;

const NARROWEST: f32 = 216.0;
const BETWEEN_TEXTS: f32 = 24.0;
const PADDING: f32 = 6.0;
const ENTRY_HEIGHT: f32 = 32.0;
const ENTRY_RADIUS: f32 = 10.0;
const ENTRY_PADDING: f32 = 12.0;
const RULE_HEIGHT: f32 = 10.5;
const RADIUS: f32 = 16.0;
const BELOW_BUTTON: f32 = 10.0;
const EDGE: f32 = 10.0;
const EXTRA_FROST: f32 = 0.47;
const FACE: Face = Face::PLAIN;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Open,
    Save,
    SaveAs,
    SaveCopy,
    Rule,
    FitWidth,
    ActualSize,
    Appearance,
    DarkPages,
    HideControls,
}

const ENTRIES: [Entry; 12] = [
    Entry::Open,
    Entry::Rule,
    Entry::Save,
    Entry::SaveAs,
    Entry::SaveCopy,
    Entry::Rule,
    Entry::FitWidth,
    Entry::ActualSize,
    Entry::Rule,
    Entry::Appearance,
    Entry::DarkPages,
    Entry::HideControls,
];

pub(super) struct OpenMenu {
    focus: FocusHandle,
    chosen: Option<usize>,
}

fn height_of(entry: Entry) -> f32 {
    if entry == Entry::Rule {
        RULE_HEIGHT
    } else {
        ENTRY_HEIGHT
    }
}

impl Recto {
    pub(super) fn toggle_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_some() {
            self.close_menu(cx);
            self.focus.focus(window, cx);
            return;
        }
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let chosen = window.last_input_was_keyboard().then_some(0);
        self.menu = Some(OpenMenu { focus, chosen });
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn choose_entry(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = ENTRIES.get(index) else {
            return;
        };
        if *entry == Entry::Appearance {
            self.preferences.appearance = self.preferences.appearance.next();
            cx.notify();
            return;
        }
        self.close_menu(cx);
        if self.mode != Mode::Search {
            self.focus.focus(window, cx);
        }
        match entry {
            Entry::Open => self.choose_files(window, cx),
            Entry::Save => self.save_current(window, cx),
            Entry::SaveAs => self.save_as(window, cx),
            Entry::SaveCopy => self.save_copy(window, cx),
            Entry::FitWidth => self.fit_width(cx),
            Entry::ActualSize => self.actual_size(cx),
            Entry::DarkPages => {
                self.preferences.dark_pages = !self.preferences.dark_pages;
                cx.notify();
            }
            Entry::HideControls => self.hide_controls(true, cx),
            Entry::Appearance | Entry::Rule => {}
        }
    }

    fn step_entry(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        let count = ENTRIES.len();
        let mut next = menu.chosen.unwrap_or(if down { count - 1 } else { 0 });
        loop {
            next = (next + if down { 1 } else { count - 1 }) % count;
            if ENTRIES[next] != Entry::Rule {
                break;
            }
        }
        menu.chosen = Some(next);
        cx.notify();
    }

    fn entry_texts(&self, entry: Entry) -> (SharedString, SharedString) {
        let texts = self.texts;
        let on_off = |on: bool| {
            if on {
                texts.common_on()
            } else {
                texts.common_off()
            }
        };
        match entry {
            Entry::Open => (texts.file_open().into(), self.keys("O")),
            Entry::Save => (texts.file_save().into(), self.keys("S")),
            Entry::SaveAs => {
                let shift = texts.key_shift();
                (
                    texts.file_save_as().into(),
                    self.keys(&format!("{shift}+S")),
                )
            }
            Entry::SaveCopy => (texts.file_save_copy().into(), SharedString::default()),
            Entry::Rule => Default::default(),
            Entry::FitWidth => (texts.view_fit_width().into(), self.keys("2")),
            Entry::ActualSize => (texts.view_actual_size().into(), self.keys("1")),
            Entry::Appearance => (
                texts.settings_appearance().into(),
                match self.preferences.appearance {
                    Appearance::System => texts.settings_appearance_system(),
                    Appearance::Light => texts.settings_appearance_light(),
                    Appearance::Dark => texts.settings_appearance_dark(),
                }
                .into(),
            ),
            Entry::DarkPages => (
                texts.view_dark_pages().into(),
                on_off(self.preferences.dark_pages).into(),
            ),
            Entry::HideControls => (texts.view_hide_controls().into(), texts.key_escape().into()),
        }
    }

    fn menu_width(&self, window: &Window) -> f32 {
        let widest = ENTRIES
            .into_iter()
            .map(|entry| {
                let (label, hint) = self.entry_texts(entry);
                Lettering::shape(label, FACE, window).width()
                    + Lettering::shape(hint, FACE, window).width()
            })
            .fold(0.0, f32::max);
        (widest + BETWEEN_TEXTS + (PADDING + ENTRY_PADDING) * 2.0)
            .ceil()
            .max(NARROWEST)
    }

    pub(super) fn menu(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let share = self.chrome.menu.value();
        if share < 0.02 && self.menu.is_none() {
            return None;
        }
        let palette = scene.palette;
        let more = self
            .chrome
            .row
            .center_from_right(Slot::More)
            .unwrap_or(BUTTON / 2.0);
        let anchor = scene.groups.right.right() - scene.groups.right_padding - more;
        let height = PADDING * 2.0 + ENTRIES.map(height_of).iter().sum::<f32>();
        let width = self.menu_width(window);
        let left = (anchor + BUTTON / 2.0 - width)
            .clamp(EDGE, (scene.room.width - width - EDGE).max(EDGE));
        let top = mix(GROUP_MARGIN + GROUP_PADDING, 10.0, scene.narrow) + BUTTON + BELOW_BUTTON;
        let scale = if self.still { 1.0 } else { 0.86 + 0.14 * share };
        let origin = anchor - left;
        let bounds = snapped(
            Rect::new(
                left + origin * (1.0 - scale),
                top,
                width * scale,
                height * scale,
            ),
            window,
        );
        let live = self.menu.is_some();
        let chosen = self.menu.as_ref().and_then(|menu| menu.chosen);
        let mut y = PADDING;
        let mut entries = Vec::new();
        for (index, entry) in ENTRIES.into_iter().enumerate() {
            let row = Rect::new(
                PADDING * scale,
                y * scale,
                (width - PADDING * 2.0) * scale,
                height_of(entry) * scale,
            );
            y += height_of(entry);
            if entry == Entry::Rule {
                entries.push(
                    place(row)
                        .child(drawing(move |bounds, window, _| {
                            let line = gpui::Bounds {
                                origin: point(
                                    bounds.left() + px(ENTRY_PADDING * scale),
                                    bounds.center().y,
                                ),
                                size: gpui::size(
                                    bounds.size.width - px(ENTRY_PADDING * 2.0 * scale),
                                    px(1.0 / window.scale_factor()),
                                ),
                            };
                            window.paint_quad(fill(line, faded(palette.line, 0.8)));
                        }))
                        .into_any_element(),
                );
                continue;
            }
            let (label, hint) = self.entry_texts(entry);
            let shaped = (
                Lettering::shape(label.clone(), FACE, window),
                Lettering::shape(hint.clone(), FACE, window),
            );
            let is_chosen = chosen == Some(index);
            let mut element =
                place(row)
                    .id(("entry", index))
                    .child(drawing(move |bounds, window, _| {
                        if is_chosen {
                            window.paint_quad(
                                fill(bounds, palette.accent_fill)
                                    .corner_radii(px(ENTRY_RADIUS * scale)),
                            );
                        }
                        let (ink, second) = if is_chosen {
                            (
                                palette.on_accent,
                                blend(palette.accent_fill, palette.on_accent, 0.75),
                            )
                        } else {
                            (palette.ink, palette.second)
                        };
                        let middle = bounds.center().y;
                        let left = bounds.left() + px(ENTRY_PADDING * scale);
                        let right = bounds.right() - px((ENTRY_PADDING + shaped.1.width()) * scale);
                        shaped
                            .0
                            .paint(left, middle, Ink::new(ink).scaled(scale), window);
                        shaped
                            .1
                            .paint(right, middle, Ink::new(second).scaled(scale), window);
                    }));
            if live {
                element = element
                    .role(Role::MenuItem)
                    .aria_label(label)
                    .aria_description(hint)
                    .on_mouse_move(cx.listener(move |app, _, _, cx| {
                        if let Some(menu) = &mut app.menu
                            && menu.chosen != Some(index)
                        {
                            menu.chosen = Some(index);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.press(Control::Entry(index), window, cx);
                    }));
            }
            entries.push(element.into_any_element());
        }
        let opacity = unit(share * 1.3);
        let surface = Surface::round(RADIUS * scale, denser(self.preferences.frost, EXTRA_FROST))
            .appearing(opacity);
        let mut element = place(bounds)
            .id("menu")
            .opacity(opacity)
            .occlude()
            .child(glass(&self.panes.menu, surface, backdrop, palette))
            .children(entries);
        if let Some(menu) = &self.menu {
            element = element
                .role(Role::Menu)
                .aria_label(self.texts.common_more())
                .key_context(MENU)
                .track_focus(&menu.focus)
                .on_action(cx.listener(|app, _: &MenuDown, _, cx| app.step_entry(true, cx)))
                .on_action(cx.listener(|app, _: &MenuUp, _, cx| app.step_entry(false, cx)))
                .on_key_down(cx.listener(|app, event: &gpui::KeyDownEvent, window, cx| {
                    let chosen = app.menu.as_ref().and_then(|menu| menu.chosen);
                    if matches!(event.keystroke.key.as_str(), "enter" | "space")
                        && let Some(index) = chosen
                    {
                        app.press(Control::Entry(index), window, cx);
                        cx.stop_propagation();
                    }
                }))
                .on_hover(cx.listener(|app, over: &bool, _, cx| {
                    if !over && let Some(menu) = &mut app.menu {
                        menu.chosen = None;
                        cx.notify();
                    }
                }))
                .on_mouse_down_out(
                    cx.listener(|app, event: &gpui::MouseDownEvent, window, cx| {
                        if event.button == MouseButton::Left
                            && app.controls.is_hovered(Control::More)
                        {
                            return;
                        }
                        app.close_menu(cx);
                        app.focus.focus(window, cx);
                    }),
                );
        }
        Some(element.into_any_element())
    }
}
