mod contents;
mod growth;
mod items;
mod paint;

use super::Recto;
use super::frame::Room;
use crate::chrome::{BUTTON, GROUP_MARGIN, GROUP_PADDING, Mode, Rect, Slot, TabId};
use crate::controls::Control;
use crate::facts::Facts;
use crate::field::FieldEvent;
use crate::glass::{CLEAREST, MOST_FROSTED};
use crate::keeper::Keeper;
use crate::lettering::Lettering;
use crate::licences::Licences;
use crate::memory::Memory;
use crate::motion::{Beat, Spring, mix};
use crate::preferences::Preferences;
use crate::scroller::Scroller;
use crate::viewport::Fit;
use contents::width_range;
use gpui::{Bounds, Context, FocusHandle, Focusable, Pixels, SharedString, Window};
use growth::Growth;
use items::{Act, Item, Kind};
pub(super) use paint::paint_switch;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

pub(super) const PADDING: f32 = 6.0;
const HEADER: f32 = 40.0;
const BELOW_BUTTON: f32 = 10.0;
const BELOW_BUTTON_IN_BAR: f32 = 16.0;
const EDGE: f32 = 10.0;
const SLIDE_RESPONSE: f32 = 0.34;
const KNOB_RESPONSE: f32 = 0.22;
const GLASS_STEP: f32 = 0.05;
const COLUMN_GAP: f32 = 18.0;
const FACT_GAP: f32 = 16.0;
const TEXT_BOTTOM: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Menu,
    Recent,
    View,
    Settings,
    Language,
    OpeningZoom,
    OpeningLayout,
    Shortcuts,
    Info,
    About,
    Components,
    Licence(usize),
}

#[derive(Debug, Clone)]
pub(super) struct Sheet {
    page: Page,
    title: Option<SharedString>,
    returns: bool,
    items: Vec<Item>,
    places: Vec<Rect>,
    fact_column: f32,
    width: f32,
    height: f32,
    scrolled: f32,
}

#[derive(Default)]
pub(super) struct Panel {
    stack: Vec<Page>,
    focus: Option<FocusHandle>,
    chosen: Option<usize>,
    by_keyboard: bool,
    growth: Growth,
    view: f32,
    sheet: Option<Sheet>,
    leaving: Option<Sheet>,
    slide: Option<Spring>,
    forward: bool,
    scroller: Scroller,
    knobs: HashMap<usize, Spring>,
    track: Rc<Cell<Bounds<Pixels>>>,
    pub is_sliding_glass: bool,
    facts: Option<(TabId, Facts)>,
    licences: Option<Licences>,
    licence_lines: Option<(usize, Vec<SharedString>)>,
}

impl Page {
    fn is_menu(self) -> bool {
        !matches!(
            self,
            Self::Settings | Self::Shortcuts | Self::Info | Self::Licence(_)
        )
    }
}

impl Sheet {
    fn arrange(&mut self, least: f32, most: f32, window: &Window) {
        let columns = self.items.iter().map(|item| item.column).max().unwrap_or(0) + 1;
        let mut widths = vec![0.0_f32; columns];
        for item in &self.items {
            widths[item.column] = widths[item.column].max(item.natural_width(window).ceil());
        }
        let labels = self.items.iter().filter_map(|item| match &item.kind {
            Kind::Fact { label, .. } => Some(label.as_ref()),
            _ => None,
        });
        self.fact_column = Self::fact_column(labels, window);
        let column = widths.into_iter().fold(0.0, f32::max);
        let gaps = COLUMN_GAP * (columns - 1) as f32;
        let natural = column * columns as f32 + gaps + PADDING * 2.0;
        self.width = natural.clamp(least, (most * columns as f32 + gaps).max(least));
        let column = (self.width - PADDING * 2.0 - gaps) / columns as f32;
        let top = if self.title.is_some() {
            HEADER
        } else {
            PADDING
        };
        let mut bottoms = vec![top; columns];
        self.places = self
            .items
            .iter()
            .map(|item| {
                let y = bottoms[item.column];
                bottoms[item.column] += item.height();
                let x = PADDING + item.column as f32 * (column + COLUMN_GAP);
                Rect::new(x, y, column, item.height())
            })
            .collect();
        let ends_with_text = self
            .items
            .last()
            .is_some_and(|item| !item.is_choosable() && !matches!(item.kind, Kind::Row { .. }));
        let bottom = if ends_with_text { TEXT_BOTTOM } else { PADDING };
        self.height = bottoms.into_iter().fold(0.0, f32::max) + bottom;
    }

    fn stand_in_one_column(&mut self) {
        for item in &mut self.items {
            item.column = 0;
        }
    }

    fn stretch_to(&mut self, width: f32) {
        let columns = self.items.iter().map(|item| item.column).max().unwrap_or(0) + 1;
        let more = (width - self.width) / columns as f32;
        for (item, place) in self.items.iter().zip(&mut self.places) {
            place.x += more * item.column as f32;
            place.width = (place.width + more).max(0.0);
        }
        self.width = width;
    }

    fn fact_column<'a>(labels: impl Iterator<Item = &'a str>, window: &Window) -> f32 {
        let widest = labels
            .map(|label| Lettering::shape(label.to_owned(), items::FACE, window).width())
            .fold(0.0, f32::max);
        if widest > 0.0 { widest + FACT_GAP } else { 0.0 }
    }
}

impl Panel {
    pub fn is_open(&self) -> bool {
        !self.stack.is_empty()
    }

    fn returns(&self) -> bool {
        self.stack.len() > 1
    }

    pub fn page(&self) -> Option<Page> {
        self.stack.last().copied()
    }

    pub fn bounds(&self) -> Rect {
        self.growth.bounds()
    }

    pub fn goal(&self) -> Rect {
        self.growth.goal()
    }

    fn overflows(&self, sheet: &Sheet) -> bool {
        sheet.height - self.view.max(self.bounds().height) >= 1.0
    }

    fn slide(&self) -> f32 {
        self.slide.as_ref().map_or(1.0, Spring::value)
    }

    pub fn advance(&mut self, beat: Beat, now: Instant) -> bool {
        let mut moving = self.growth.advance(beat);
        moving |= self.scroller.advance(beat, now);
        for knob in self.knobs.values_mut() {
            moving |= knob.advance(beat);
        }
        if let Some(slide) = &mut self.slide {
            moving |= slide.advance(beat);
            if !slide.is_moving() {
                self.slide = None;
                self.leaving = None;
            }
        }
        moving
    }

    fn turn_to(&mut self, forward: bool) {
        let Some(sheet) = self.sheet.take() else {
            return;
        };
        let turns_around = self.leaving.as_ref().map(|leaving| leaving.page) == self.page()
            && self.forward != forward;
        let arrived = self.slide();
        let mut slide = Spring::share(0.0, SLIDE_RESPONSE);
        if turns_around {
            slide.jump(1.0 - arrived);
            slide.push(self.slide.as_ref().map_or(0.0, |slide| -slide.velocity()));
        }
        slide.aim(1.0);
        self.slide = Some(slide);
        self.leaving = Some(Sheet {
            scrolled: self.scroller.position() as f32,
            ..sheet
        });
        self.forward = forward;
        self.growth.hurry();
        self.chosen = None;
        self.knobs.clear();
        self.scroller = Scroller::default();
    }

    fn knob(&mut self, index: usize, target: f32) -> f32 {
        let knob = self
            .knobs
            .entry(index)
            .or_insert_with(|| Spring::share(target, KNOB_RESPONSE));
        knob.aim(target);
        knob.value()
    }
}

impl Recto {
    pub fn panel_page(&self) -> Option<Page> {
        self.panel.page()
    }

    pub fn panel_goal(&self) -> Rect {
        self.panel.goal()
    }

    pub fn entry_name(&self, index: usize) -> Option<SharedString> {
        self.panel.sheet.as_ref()?.items.get(index)?.spoken_label()
    }

    pub(super) fn toggle_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_panel(Page::Menu, window, cx);
    }

    pub fn toggle_panel(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.is_open() && (page == Page::Menu || self.panel.page() == Some(page)) {
            self.close_menu(cx);
            self.focus.focus(window, cx);
            return;
        }
        if self.is_presenting() {
            return;
        }
        self.hide_controls(false, cx);
        self.close_link(cx);
        self.hide_selection_bar(cx);
        if self.panel.is_open() {
            self.panel.stack = vec![page];
            self.panel.turn_to(true);
        } else {
            self.panel.stack = vec![page];
            self.panel.sheet = None;
            self.panel.leaving = None;
            self.panel.slide = None;
            self.panel.chosen = None;
            self.panel.facts = None;
            self.panel.knobs.clear();
            self.panel.scroller = Scroller::default();
        }
        let focus = self
            .panel
            .focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        focus.focus(window, cx);
        self.panel.by_keyboard = window.last_input_was_keyboard();
        if self.panel.by_keyboard {
            self.choose_first(window, cx);
        }
        cx.notify();
    }

    fn choose_first(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(page) = self.panel.page() else {
            return;
        };
        let room = window.viewport_size().width.as_f32();
        let items = self.items_of(page, room, window, cx);
        self.panel.chosen = items
            .iter()
            .position(|item| matches!(item.kind, Kind::Row { mark, .. } if mark.is_set()))
            .or_else(|| items.iter().position(Item::is_choosable));
    }

    pub(super) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.panel.is_open() {
            self.panel.stack.clear();
            self.panel.is_sliding_glass = false;
            cx.notify();
        }
    }

    pub(super) fn leave_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.stack.len() < 2 {
            self.close_menu(cx);
            self.focus.focus(window, cx);
            return;
        }
        let left = self.panel.stack.pop();
        self.panel.turn_to(false);
        self.focus_panel(window, cx);
        if self.panel.by_keyboard {
            let Some(page) = self.panel.page() else {
                return;
            };
            let room = window.viewport_size().width.as_f32();
            let items = self.items_of(page, room, window, cx);
            self.panel.chosen = items
                .iter()
                .position(|item| matches!(&item.act, Some(Act::Show(page)) if Some(*page) == left));
        }
        cx.notify();
    }

    pub fn show_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.panel.stack.push(page);
        self.panel.turn_to(true);
        self.focus_panel(window, cx);
        if self.panel.by_keyboard {
            self.choose_first(window, cx);
        }
        cx.notify();
    }

    pub(super) fn focus_of_panel(&self) -> Option<FocusHandle> {
        self.panel.focus.clone().filter(|_| self.panel.is_open())
    }

    fn focus_panel(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = &self.panel.focus {
            focus.focus(window, cx);
        }
    }

    pub(super) fn settle_panel(
        &mut self,
        room: Room,
        resized: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let more = self
            .chrome
            .row
            .center_from_right(Slot::More)
            .unwrap_or(BUTTON / 2.0);
        let narrow = self.chrome.narrow.value();
        let right = room.width
            - mix(
                GROUP_MARGIN + GROUP_PADDING,
                crate::chrome::BAR_PADDING,
                narrow,
            )
            - more
            + BUTTON / 2.0;
        let button_top = mix(GROUP_MARGIN + GROUP_PADDING, 10.0, narrow);
        let button = Rect::new(right - BUTTON, button_top, BUTTON, BUTTON);
        let Some(page) = self.panel.page() else {
            if !self.still {
                self.panel.growth.aim(button);
            }
            return;
        };
        let title = self.title_of_page(page);
        let items = self.items_of(page, room.width - EDGE * 2.0, window, cx);
        let mut sheet = Sheet {
            page,
            title,
            returns: self.panel.returns(),
            items,
            places: Vec::new(),
            fact_column: 0.0,
            width: 0.0,
            height: 0.0,
            scrolled: 0.0,
        };
        let (least, most) = width_range(page);
        let widest = room.width - EDGE * 2.0;
        sheet.arrange(least.min(widest), most.min(widest), window);
        if sheet.width > widest {
            sheet.stand_in_one_column();
            sheet.arrange(least.min(widest), most.min(widest), window);
        }
        let top = button_top + BUTTON + mix(BELOW_BUTTON, BELOW_BUTTON_IN_BAR, narrow);
        let height = sheet.height.min(room.height - top - EDGE).max(BUTTON);
        self.panel
            .scroller
            .measure(f64::from(sheet.height), f64::from(height));
        let left = (right - sheet.width).clamp(EDGE, (room.width - sheet.width - EDGE).max(EDGE));
        let goal = Rect::new(left, top, sheet.width, height);
        let is_new = self.chrome.menu.value() < 0.02 && self.chrome.menu.target() < 0.5;
        if is_new {
            self.panel
                .growth
                .jump(if self.still { goal } else { button });
        }
        if resized && !is_new && !self.panel.growth.is_moving() {
            self.panel.growth.jump(goal);
        }
        self.panel.growth.aim(goal);
        self.panel.view = height;
        self.panel.sheet = Some(sheet);
    }

    pub(super) fn choose_entry(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let act = self
            .panel
            .sheet
            .as_ref()
            .and_then(|sheet| sheet.items.get(index))
            .and_then(|item| match &item.kind {
                Kind::Segments {
                    options, chosen, ..
                } => options
                    .get((chosen + 1) % options.len().max(1))
                    .map(|(_, act)| act.clone()),
                _ => item.act.clone(),
            });
        if let Some(act) = act {
            self.perform(act, window, cx);
        }
    }

    pub(super) fn choose_segment(
        &mut self,
        index: usize,
        option: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let act = self
            .panel
            .sheet
            .as_ref()
            .and_then(|sheet| sheet.items.get(index))
            .and_then(|item| match &item.kind {
                Kind::Segments { options, .. } => options.get(option),
                _ => None,
            })
            .map(|(_, act)| act.clone());
        if let Some(act) = act {
            self.perform(act, window, cx);
        }
    }

    fn close_panel_for_good(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        if self.mode != Mode::Search {
            self.focus.focus(window, cx);
        }
    }

    fn perform(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::Show(page) => self.show_page(page, window, cx),
            Act::Open => {
                self.close_panel_for_good(window, cx);
                self.choose_files(window, cx);
            }
            Act::OpenRecent(path) => {
                self.close_panel_for_good(window, cx);
                self.open(path, window, cx);
            }
            Act::Save => {
                self.close_panel_for_good(window, cx);
                self.save_current(window, cx);
            }
            Act::SaveAs => {
                self.close_panel_for_good(window, cx);
                self.save_as(window, cx);
            }
            Act::SaveCopy => {
                self.close_panel_for_good(window, cx);
                self.save_copy(window, cx);
            }
            Act::Print => {
                self.close_panel_for_good(window, cx);
                self.print_document(window, cx);
            }
            Act::ClearRecent => Memory::clear(cx),
            Act::FitWidth => self.fit_width(cx),
            Act::FitPage => self.fit(Fit::Page, cx),
            Act::ActualSize => self.actual_size(cx),
            Act::Arrange(layout) => self.arrange_pages(layout, cx),
            Act::TurnLeft => self.turn_view(false, window, cx),
            Act::TurnRight => self.turn_view(true, window, cx),
            Act::DarkPages => Keeper::change(cx, |preferences| {
                preferences.dark_pages = !preferences.dark_pages;
            }),
            Act::FullScreen => {
                self.close_panel_for_good(window, cx);
                window.toggle_fullscreen();
            }
            Act::HideControls => {
                self.close_panel_for_good(window, cx);
                self.hide_controls(true, cx);
            }
            Act::Present => {
                self.close_panel_for_good(window, cx);
                self.present(window, cx);
            }
            Act::Language(language) => {
                Keeper::change(cx, |preferences| preferences.language = language);
                self.leave_page(window, cx);
            }
            Act::OpeningZoom(zoom) => {
                Keeper::change(cx, |preferences| preferences.opening_zoom = zoom);
                self.leave_page(window, cx);
            }
            Act::OpeningLayout(layout) => {
                Keeper::change(cx, |preferences| preferences.opening_layout = layout);
                self.leave_page(window, cx);
            }
            Act::Appearance(appearance) => {
                Keeper::change(cx, |preferences| preferences.appearance = appearance);
            }
            Act::Motion => Keeper::toggle_motion(cx),
            Act::Reopen => Keeper::change(cx, |preferences| {
                preferences.reopens = !preferences.reopens;
            }),
            Act::Recognize => Keeper::change(cx, |preferences| {
                preferences.recognizes = !preferences.recognizes;
            }),
            Act::ForgetRecognized => self.forget_recognized_text(cx),
            Act::Restore => {
                Keeper::change(cx, |preferences| *preferences = Preferences::default());
                self.author_field
                    .update(cx, |field, cx| field.set_text("", cx));
            }
            Act::Name => {
                self.author_field.focus_handle(cx).focus(window, cx);
                self.author_field
                    .update(cx, crate::field::Field::select_all);
            }
            Act::Glass => {}
            Act::ShowInFolder => {
                if let Some(tab) = self.current_tab() {
                    cx.reveal_path(&tab.path);
                }
            }
            Act::Visit(address) => cx.open_url(address),
        }
        cx.notify();
    }

    pub(super) fn step_choice(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sheet) = &self.panel.sheet else {
            return;
        };
        let count = sheet.items.len();
        if !sheet.items.iter().any(Item::is_choosable) {
            let distance = f64::from(items::TEXT_LINE) * if forward { 3.0 } else { -3.0 };
            self.panel.scroller.roll_by(distance);
            cx.notify();
            return;
        }
        let from = self
            .panel
            .chosen
            .unwrap_or(if forward { count - 1 } else { 0 });
        let mut next = from;
        loop {
            next = (next + if forward { 1 } else { count - 1 }) % count;
            if sheet.items[next].is_choosable() {
                break;
            }
        }
        let starts_over = if forward { next <= from } else { next >= from };
        if self.panel.chosen.is_some() && starts_over {
            let before = self.panel.scroller.goal();
            let distance = f64::from(items::TEXT_LINE) * if forward { 6.0 } else { -6.0 };
            self.panel.scroller.roll_by(distance);
            if (self.panel.scroller.goal() - before).abs() > 0.5 {
                cx.notify();
                return;
            }
        }
        let place = sheet.places[next];
        let view = self.panel.scroller.view();
        let header = if sheet.title.is_some() { HEADER } else { 0.0 };
        let (from, to) = (
            f64::from(place.y - header),
            f64::from(place.bottom() + PADDING),
        );
        if !self.panel.scroller.shows(from, to) {
            let goal = if from < self.panel.scroller.position() {
                from
            } else {
                to - view
            };
            self.panel.scroller.roll_to(goal);
        }
        let is_name = matches!(sheet.items[next].kind, Kind::Name { .. });
        self.panel.chosen = Some(next);
        self.panel.by_keyboard = true;
        if is_name {
            self.perform(Act::Name, window, cx);
        } else {
            self.focus_panel(window, cx);
        }
        cx.notify();
    }

    pub(super) fn move_sideways(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let chosen = self.panel.chosen.and_then(|index| {
            let sheet = self.panel.sheet.as_ref()?;
            Some((index, sheet.items.get(index)?.clone()))
        });
        match chosen {
            Some((
                index,
                Item {
                    kind:
                        Kind::Segments {
                            options, chosen, ..
                        },
                    ..
                },
            )) => {
                let next = if forward {
                    (chosen + 1).min(options.len().saturating_sub(1))
                } else {
                    chosen.saturating_sub(1)
                };
                self.choose_segment(index, next, window, cx);
            }
            Some((
                _,
                Item {
                    kind: Kind::Slider { .. },
                    ..
                },
            )) => {
                let step = if forward { GLASS_STEP } else { -GLASS_STEP };
                self.set_frost(self.preferences.frost + step, cx);
            }
            Some((
                _,
                Item {
                    act: Some(act @ Act::Show(_)),
                    ..
                },
            )) if forward => self.perform(act, window, cx),
            _ if !forward && self.panel.stack.len() > 1 => self.leave_page(window, cx),
            _ => {}
        }
    }

    fn set_frost(&mut self, frost: f32, cx: &mut Context<Self>) {
        let frost = frost.clamp(CLEAREST, MOST_FROSTED);
        Keeper::change(cx, |preferences| preferences.frost = frost);
    }

    pub(super) fn slide_glass(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let track = self.panel.track.get();
        let width = track.size.width.as_f32().max(1.0);
        let share = ((x - track.left()).as_f32() / width).clamp(0.0, 1.0);
        self.set_frost(CLEAREST + (MOST_FROSTED - CLEAREST) * share, cx);
    }

    pub(super) fn author_changed(
        &mut self,
        field: &gpui::Entity<crate::field::Field>,
        event: &FieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FieldEvent::Changed => {
                let name = SharedString::from(field.read(cx).text().trim().to_owned());
                Keeper::change(cx, |preferences| preferences.author = name);
            }
            FieldEvent::Submitted { .. } => self.focus_panel(window, cx),
            FieldEvent::Left => self.focus_panel(window, cx),
        }
    }

    pub(super) fn is_panel_control(control: Control) -> bool {
        matches!(
            control,
            Control::More | Control::Entry(_) | Control::Segment(..) | Control::Back
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet_of(height: f32) -> Sheet {
        Sheet {
            page: Page::Menu,
            title: None,
            returns: false,
            items: Vec::new(),
            places: Vec::new(),
            fact_column: 0.0,
            width: 240.0,
            height,
            scrolled: 0.0,
        }
    }

    #[test]
    fn a_closing_panel_gets_no_scroll_mark_that_it_never_had() {
        let mut panel = Panel {
            view: 500.0,
            ..Panel::default()
        };
        panel.growth.jump(Rect::new(0.0, 0.0, 34.0, 34.0));
        assert!(!panel.overflows(&sheet_of(500.0)));
        assert!(panel.overflows(&sheet_of(700.0)));
    }
}
