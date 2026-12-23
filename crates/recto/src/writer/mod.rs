mod breaking;
mod draft;

use crate::keys::{main_key, word_key};
use crate::lettering::{Lettering, Script};
use crate::look::Look;
use crate::markup::spot::PageSpot;
use crate::theme::faded;
use crate::turns::Turns;
use breaking::broken;
use draft::Draft;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, IntoElement, KeyBinding, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, Rgba, Role, SharedString,
    Task, UTF16Selection, Window, actions, canvas, div, fill, point, prelude::*, px,
};
use recto_document::{PageRect, PageSize};
use recto_edit::Alignment;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::time::Duration;

actions!(
    writer,
    [
        Backspace,
        BackspaceWord,
        Delete,
        DeleteWord,
        Left,
        Right,
        Up,
        Down,
        WordLeft,
        WordRight,
        LineStart,
        LineEnd,
        TextStart,
        TextEnd,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectLineStart,
        SelectLineEnd,
        SelectTextStart,
        SelectTextEnd,
        SelectAll,
        Paste,
        Cut,
        Copy,
        Enter,
        Finish,
        Leave,
        Next,
        Previous,
        TakeBack,
        Repeat,
    ]
);

const CONTEXT: &str = "Writer";
const CARET_WIDTH: f32 = 1.5;
const BLINK: Duration = Duration::from_millis(530);
const MEASURED_AT: f32 = 1000.0;
const UNKNOWN_ADVANCE: f32 = 0.6;
const CARET_ABOVE: f32 = 0.92;
const CARET_BELOW: f32 = 0.24;
const FITS_WITHIN: f32 = 0.75;

pub fn bind_keys(cx: &mut App) {
    let here = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, here),
        KeyBinding::new("shift-backspace", Backspace, here),
        KeyBinding::new(word_key!("backspace"), BackspaceWord, here),
        KeyBinding::new("delete", Delete, here),
        KeyBinding::new(word_key!("delete"), DeleteWord, here),
        KeyBinding::new("left", Left, here),
        KeyBinding::new("right", Right, here),
        KeyBinding::new("up", Up, here),
        KeyBinding::new("down", Down, here),
        KeyBinding::new(word_key!("left"), WordLeft, here),
        KeyBinding::new(word_key!("right"), WordRight, here),
        KeyBinding::new("home", LineStart, here),
        KeyBinding::new("end", LineEnd, here),
        KeyBinding::new(main_key!("home"), TextStart, here),
        KeyBinding::new(main_key!("end"), TextEnd, here),
        KeyBinding::new("shift-left", SelectLeft, here),
        KeyBinding::new("shift-right", SelectRight, here),
        KeyBinding::new("shift-up", SelectUp, here),
        KeyBinding::new("shift-down", SelectDown, here),
        KeyBinding::new(word_key!("shift-left"), SelectWordLeft, here),
        KeyBinding::new(word_key!("shift-right"), SelectWordRight, here),
        KeyBinding::new("shift-home", SelectLineStart, here),
        KeyBinding::new("shift-end", SelectLineEnd, here),
        KeyBinding::new(main_key!("shift-home"), SelectTextStart, here),
        KeyBinding::new(main_key!("shift-end"), SelectTextEnd, here),
        KeyBinding::new(main_key!("a"), SelectAll, here),
        KeyBinding::new(main_key!("v"), Paste, here),
        KeyBinding::new(main_key!("x"), Cut, here),
        KeyBinding::new(main_key!("c"), Copy, here),
        KeyBinding::new("enter", Enter, here),
        KeyBinding::new("shift-enter", Enter, here),
        KeyBinding::new(main_key!("enter"), Finish, here),
        KeyBinding::new("escape", Leave, here),
        KeyBinding::new("tab", Next, here),
        KeyBinding::new("shift-tab", Previous, here),
        KeyBinding::new(main_key!("z"), TakeBack, here),
        KeyBinding::new(main_key!("shift-z"), Repeat, here),
        KeyBinding::new(main_key!("y"), Repeat, here),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriterEvent {
    Changed,
    Finished,
    Left,
    Next,
    Previous,
    UndoOutside,
    RedoOutside,
    StepOutside { down: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Line,
    Paragraphs,
    Cells(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hand {
    pub script: Script,
    pub size: f32,
    pub color: Rgba,
    pub alignment: Alignment,
    pub inset: f32,
    pub first_baseline: f32,
    pub spacing: f32,
    pub turns: Turns,
}

impl Hand {
    fn write(
        &self,
        letters: &Lettering,
        (left, baseline): (f32, f32),
        board: PageSpot,
        color: gpui::Hsla,
        window: &mut Window,
    ) {
        if self.turns == Turns::None {
            let at = board.window_point(left, baseline);
            letters.paint_on(at.x, at.y, color, window);
        } else {
            letters.paint_turned((left, baseline), self.script, board, color, window);
        }
    }
}

fn cell_width(board: PageSpot, cells: usize) -> f32 {
    board.size.width / cells.max(1) as f32
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    pub width: f32,
    pub lines: usize,
}

#[derive(Clone)]
struct Line {
    range: Range<usize>,
    letters: Lettering,
    x: f32,
}

#[derive(Clone, PartialEq)]
struct Fingerprint {
    edition: u64,
    width: f32,
    size: f32,
    script: Script,
    alignment: Alignment,
    form: Form,
}

struct Laid {
    fingerprint: Fingerprint,
    lines: Vec<Line>,
}

pub struct Writer {
    focus: FocusHandle,
    draft: Draft,
    edition: u64,
    form: Form,
    hand: Hand,
    label: SharedString,
    placeholder: SharedString,
    laid: Option<Laid>,
    bounds: Option<Bounds<Pixels>>,
    scrolled: Point<f32>,
    wanted_x: Option<f32>,
    dragging: bool,
    is_covered: bool,
    is_retired: bool,
    clicked: Option<Point<Pixels>>,
    caret_shown: bool,
    caret_used: bool,
    is_blinking: bool,
    blinking: Option<Task<()>>,
}

impl EventEmitter<WriterEvent> for Writer {}

impl Focusable for Writer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

thread_local! {
    static ADVANCES: RefCell<HashMap<(Script, char), f32>> = RefCell::default();
}

pub fn advance(script: Script, character: char, window: &Window) -> f32 {
    ADVANCES.with_borrow_mut(|known| {
        *known.entry((script, character)).or_insert_with(|| {
            let text_system = window.text_system();
            let font = text_system.resolve_font(&script.font());
            text_system
                .advance(font, px(MEASURED_AT), character)
                .map_or(UNKNOWN_ADVANCE, |advance| {
                    advance.width.as_f32() / MEASURED_AT
                })
        })
    })
}

pub fn extent(text: &str, script: Script, size: f32, room: f32, window: &Window) -> Extent {
    let measure = |character| advance(script, character, window);
    let lines = broken(text, room / size, measure);
    let width = lines
        .iter()
        .map(|line| {
            let line = text[line.clone()].trim_end_matches(' ');
            line.chars().map(measure).sum::<f32>() * size
        })
        .fold(0.0, f32::max);
    Extent {
        width,
        lines: lines.len(),
    }
}

pub fn ascent(script: Script, window: &Window) -> f32 {
    let text_system = window.text_system();
    let font = text_system.resolve_font(&script.font());
    text_system.ascent(font, px(MEASURED_AT)).as_f32() / MEASURED_AT
}

pub fn descent(script: Script, window: &Window) -> f32 {
    let text_system = window.text_system();
    let font = text_system.resolve_font(&script.font());
    text_system.descent(font, px(MEASURED_AT)).as_f32().abs() / MEASURED_AT
}

impl Writer {
    pub fn new(text: &str, form: Form, hand: Hand, cx: &mut Context<Self>) -> Self {
        let mut draft = Draft::new(text);
        draft.accepts_lines = form == Form::Paragraphs;
        if let Form::Cells(cells) = form {
            draft.longest = Some(cells);
        }
        Self {
            focus: cx.focus_handle().tab_stop(true),
            draft,
            edition: 0,
            form,
            hand,
            label: SharedString::default(),
            placeholder: SharedString::default(),
            laid: None,
            bounds: None,
            scrolled: point(0.0, 0.0),
            wanted_x: None,
            dragging: false,
            is_covered: false,
            is_retired: false,
            clicked: None,
            caret_shown: true,
            caret_used: false,
            is_blinking: false,
            blinking: None,
        }
    }

    pub fn describe(&mut self, label: impl Into<SharedString>, placeholder: &'static str) {
        self.label = label.into();
        self.placeholder = placeholder.into();
    }

    pub fn limit(&mut self, longest: Option<usize>) {
        self.draft.longest = match (self.draft.longest, longest) {
            (Some(own), Some(longest)) => Some(own.min(longest)),
            (own, longest) => own.or(longest),
        };
    }

    pub fn text(&self) -> &str {
        self.draft.text()
    }

    pub fn hand(&self) -> Hand {
        self.hand
    }

    pub fn set_hand(&mut self, hand: Hand) {
        self.hand = hand;
    }

    pub fn cover(&mut self, is_covered: bool) {
        self.is_covered = is_covered;
    }

    pub fn retire(&mut self) {
        self.is_retired = true;
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.draft.select_all();
        self.show_caret(cx);
    }

    pub fn put_caret_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.clicked = Some(position);
        self.show_caret(cx);
    }

    fn follow_click(&mut self) {
        if let Some(position) = self.clicked.take() {
            let offset = self.offset_at(position);
            self.draft.move_to(offset);
        }
    }

    fn show_caret(&mut self, cx: &mut Context<Self>) {
        self.start_blinking(cx);
        cx.notify();
    }

    fn start_blinking(&mut self, cx: &mut Context<Self>) {
        self.caret_shown = true;
        self.caret_used = true;
        self.is_blinking = true;
        self.blinking = Some(cx.spawn(async move |writer, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let goes_on = writer.update(cx, |writer, cx| {
                    writer.is_blinking = std::mem::take(&mut writer.caret_used);
                    writer.caret_shown = !writer.is_blinking || !writer.caret_shown;
                    if writer.is_blinking {
                        cx.notify();
                    }
                    writer.is_blinking
                });
                if !matches!(goes_on, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn moved(&mut self, to: usize, selects: bool, window: &Window, cx: &mut Context<Self>) {
        self.wanted_x = None;
        self.go(to, selects, window, cx);
    }

    fn go(&mut self, to: usize, selects: bool, window: &Window, cx: &mut Context<Self>) {
        if selects {
            self.draft.select_to(to);
        } else {
            self.draft.move_to(to);
        }
        window.notify_text_selection_changed(&self.focus);
        self.show_caret(cx);
    }

    fn sideways(&mut self, right: bool, selects: bool, window: &Window, cx: &mut Context<Self>) {
        let selected = self.draft.selected();
        let caret = self.draft.caret();
        let to = match (selected.is_empty() || selects, right) {
            (true, true) => self.draft.letter_after(caret),
            (true, false) => self.draft.letter_before(caret),
            (false, true) => selected.end,
            (false, false) => selected.start,
        };
        self.moved(to, selects, window, cx);
    }

    fn line_of(&self, offset: usize) -> Option<usize> {
        let lines = &self.laid.as_ref()?.lines;
        let after = lines.partition_point(|line| line.range.start <= offset);
        Some(after.saturating_sub(1))
    }

    fn x_in(line: &Line, offset: usize) -> f32 {
        let inside = offset
            .saturating_sub(line.range.start)
            .min(line.range.len());
        line.x + line.letters.x_of(inside)
    }

    fn vertically(&mut self, down: bool, selects: bool, window: &Window, cx: &mut Context<Self>) {
        let caret = self.draft.caret();
        let Some((lines, own)) = self
            .laid
            .as_ref()
            .map(|laid| &laid.lines)
            .zip(self.line_of(caret))
        else {
            return;
        };
        let x = self
            .wanted_x
            .unwrap_or_else(|| lines.get(own).map_or(0.0, |line| Self::x_in(line, caret)));
        let next = if down { own + 1 } else { own.wrapping_sub(1) };
        let to = match lines.get(next) {
            Some(line) => self.offset_in(line, x),
            None if self.form == Form::Paragraphs => {
                if down {
                    self.draft.text().len()
                } else {
                    0
                }
            }
            None => {
                cx.emit(WriterEvent::StepOutside { down });
                return;
            }
        };
        self.go(to, selects, window, cx);
        self.wanted_x = Some(x);
    }

    fn offset_in(&self, line: &Line, x: f32) -> usize {
        let inside = line.letters.index_near(x - line.x).min(line.range.len());
        let offset = line.range.start + inside;
        let wraps = self
            .draft
            .text()
            .get(line.range.end..)
            .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('\n'));
        if wraps && offset == line.range.end && !line.range.is_empty() {
            self.draft.letter_before(offset)
        } else {
            offset
        }
    }

    fn line_edge(&self, end: bool) -> usize {
        let caret = self.draft.caret();
        let line = self
            .line_of(caret)
            .and_then(|line| self.laid.as_ref()?.lines.get(line));
        match line {
            Some(line) if end => self.offset_in(line, f32::MAX),
            Some(line) => line.range.start,
            None if end => self.draft.text().len(),
            None => 0,
        }
    }

    fn written(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clicked = None;
        self.edition += 1;
        self.wanted_x = None;
        window.notify_text_input_changed(&self.focus);
        self.show_caret(cx);
        cx.emit(WriterEvent::Changed);
    }

    fn erase_to(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.erase_to(offset);
        self.written(window, cx);
    }

    pub fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.write(None, text);
        self.written(window, cx);
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        if self.form == Form::Paragraphs {
            self.insert("\n", window, cx);
        } else {
            cx.emit(WriterEvent::Finished);
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.insert(&text, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let selected = self.draft.selected();
        if !selected.is_empty() {
            let text = self.draft.text()[selected].to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        self.copy(&Copy, window, cx);
        if !self.draft.selected().is_empty() {
            self.erase_to(0, window, cx);
        }
    }

    fn take_back(&mut self, _: &TakeBack, window: &mut Window, cx: &mut Context<Self>) {
        self.step_back(window, cx);
    }

    pub fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.undo() {
            self.written(window, cx);
        } else {
            cx.emit(WriterEvent::UndoOutside);
        }
    }

    fn repeat(&mut self, _: &Repeat, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.redo() {
            self.written(window, cx);
        } else {
            cx.emit(WriterEvent::RedoOutside);
        }
    }

    fn board(&self, bounds: Bounds<Pixels>) -> PageSpot {
        let turns = self.hand.turns;
        let shown = PageSize {
            width: bounds.size.width.as_f32(),
            height: bounds.size.height.as_f32(),
        };
        PageSpot {
            turns,
            size: turns.size(shown),
            ..PageSpot::upright(bounds.origin, 1.0, false)
        }
    }

    fn first_cell(&self, cells: usize) -> usize {
        let count = self.draft.text().chars().count();
        match self.hand.alignment {
            Alignment::Left => 0,
            Alignment::Center => cells.saturating_sub(count) / 2,
            Alignment::Right => cells.saturating_sub(count),
        }
    }

    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.bounds else {
            return self.draft.text().len();
        };
        let board = self.board(bounds);
        let at = board.page_point(position);
        let (x, y) = (at.x + self.scrolled.x, at.y + self.scrolled.y);
        if let Form::Cells(cells) = self.form {
            let cell = (x / cell_width(board, cells)).round().max(0.0) as usize;
            let letter = cell.saturating_sub(self.first_cell(cells));
            let mut places = self.draft.text().char_indices().map(|(index, _)| index);
            return places.nth(letter).unwrap_or(self.draft.text().len());
        }
        let Some(laid) = &self.laid else {
            return self.draft.text().len();
        };
        let top = self.hand.first_baseline - self.hand.size * CARET_ABOVE;
        let row = ((y - top) / self.hand.spacing.max(1.0)).floor().max(0.0) as usize;
        let line = laid.lines.get(row).or(laid.lines.last());
        line.map_or(self.draft.text().len(), |line| self.offset_in(line, x))
    }

    fn pressed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_retired {
            return;
        }
        self.focus.focus(window, cx);
        self.lay_out_again(window);
        let offset = self.offset_at(event.position);
        self.dragging = event.click_count == 1;
        match event.click_count {
            1 => self.moved(offset, event.modifiers.shift, window, cx),
            2 => {
                let word = self.draft.word_around(offset);
                self.draft.select(word);
                self.show_caret(cx);
            }
            _ => self.select_all(cx),
        }
        cx.stop_propagation();
    }

    fn dragged(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging {
            self.lay_out_again(window);
            let offset = self.offset_at(event.position);
            self.moved(offset, true, window, cx);
        }
        cx.stop_propagation();
    }

    fn released(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.dragging = false;
    }

    fn lay_out_again(&mut self, window: &Window) {
        if let Some(bounds) = self.bounds {
            self.lay_out(self.board(bounds).size.width, window);
        }
    }

    fn lay_out(&mut self, width: f32, window: &Window) {
        let fingerprint = Fingerprint {
            edition: self.edition,
            width,
            size: self.hand.size,
            script: self.hand.script,
            alignment: self.hand.alignment,
            form: self.form,
        };
        if self
            .laid
            .as_ref()
            .is_some_and(|laid| laid.fingerprint == fingerprint)
        {
            return;
        }
        let (text, hand) = (self.draft.text(), self.hand);
        let room = (width - hand.inset * 2.0).max(1.0);
        let limit = if self.form == Form::Paragraphs {
            room / hand.size
        } else {
            f32::INFINITY
        };
        let ranges = broken(text, limit, |character| {
            advance(hand.script, character, window)
        });
        let lines = ranges
            .into_iter()
            .map(|range| {
                let shape = |text: &str| {
                    Lettering::written(text.to_owned(), hand.script, hand.size, window)
                };
                let letters = shape(&text[range.clone()]);
                let visible = text[range.clone()].trim_end_matches(' ');
                let free = if visible.len() == range.len() {
                    room - letters.width()
                } else {
                    room - letters.x_of(visible.len())
                };
                let indent = match hand.alignment {
                    _ if free <= 0.0 => 0.0,
                    Alignment::Left => 0.0,
                    Alignment::Center => free / 2.0,
                    Alignment::Right => free,
                };
                Line {
                    range,
                    letters,
                    x: hand.inset + indent,
                }
            })
            .collect();
        self.laid = Some(Laid { fingerprint, lines });
    }

    fn keep_caret_visible(&mut self, (width, height): (f32, f32)) {
        if matches!(self.form, Form::Cells(_)) {
            self.scrolled = point(0.0, 0.0);
            return;
        }
        let caret = self.draft.caret();
        let row = self.line_of(caret).unwrap_or_default();
        let Some(laid) = &self.laid else {
            return;
        };
        let Some(line) = laid.lines.get(row) else {
            return;
        };
        let x = Self::x_in(line, caret);
        let inset = self.hand.inset;
        let widest = laid
            .lines
            .iter()
            .map(|line| line.x + line.letters.width())
            .fold(0.0, f32::max);
        let overhang = widest + inset + CARET_WIDTH - width;
        let across = if widest + inset <= width + FITS_WITHIN {
            0.0
        } else {
            let lowest = (x + inset + CARET_WIDTH - width).max(0.0);
            let highest = (x - inset).max(lowest);
            self.scrolled
                .x
                .clamp(lowest, highest)
                .min(overhang.max(0.0))
        };
        let baseline = self.hand.first_baseline + row as f32 * self.hand.spacing;
        let top = baseline - self.hand.size * CARET_ABOVE;
        let bottom = baseline + self.hand.size * CARET_BELOW;
        let first_top = self.hand.first_baseline - self.hand.size * CARET_ABOVE;
        let lowest = (bottom - height).max(0.0);
        let highest = (top - first_top.max(0.0)).max(lowest);
        let down = if self.form == Form::Paragraphs {
            self.scrolled.y.clamp(lowest, highest)
        } else {
            0.0
        };
        self.scrolled = point(across, down);
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let palette = Look::of(cx).palette;
        let focused = self.focus.is_focused(window);
        self.caret_used |= focused;
        if focused && !self.is_blinking {
            self.start_blinking(cx);
        }
        self.bounds = Some(bounds);
        let board = self.board(bounds);
        self.lay_out(board.size.width, window);
        self.follow_click();
        self.keep_caret_visible((board.size.width, board.size.height));
        let selected = self.draft.selected();
        let caret = self.draft.caret();
        let shows_caret = focused && self.caret_shown && selected.is_empty();
        let hand = self.hand;
        let color = faded(hand.color, 1.0);
        let ground = faded(palette.accent, 0.28);
        let mask = gpui::ContentMask {
            bounds: bounds.dilate(px(CARET_WIDTH)),
        };
        window.with_content_mask(Some(mask), |window| {
            if let Form::Cells(cells) = self.form {
                self.paint_cells(board, cells, shows_caret, ground, window);
                return;
            }
            let Some(laid) = &self.laid else {
                return;
            };
            let (left, top) = (-self.scrolled.x, -self.scrolled.y);
            let own_row = self.line_of(caret);
            for (row, line) in laid.lines.iter().enumerate() {
                let baseline = top + hand.first_baseline + row as f32 * hand.spacing;
                let strip = |from: f32, to: f32| PageRect {
                    left: left + from,
                    right: left + to,
                    top: baseline - hand.size * CARET_ABOVE,
                    bottom: baseline + hand.size * CARET_BELOW,
                };
                let from = selected.start.max(line.range.start);
                let to = selected.end.min(line.range.end);
                if focused && from < to {
                    let area = strip(Self::x_in(line, from), Self::x_in(line, to));
                    window.paint_quad(fill(board.window_area(area), ground));
                }
                if let Some(marked) = self.draft.marked() {
                    let from = marked.start.max(line.range.start);
                    let to = marked.end.min(line.range.end);
                    if from < to {
                        let mut area = strip(Self::x_in(line, from), Self::x_in(line, to));
                        area.top = area.bottom - 1.0;
                        window.paint_quad(fill(board.window_area(area), color));
                    }
                }
                if !self.is_covered {
                    hand.write(
                        &line.letters,
                        (left + line.x, baseline),
                        board,
                        color,
                        window,
                    );
                }
                if shows_caret && own_row == Some(row) {
                    let x = Self::x_in(line, caret) - CARET_WIDTH / 2.0;
                    let caret = board.window_area(strip(x, x + CARET_WIDTH));
                    window.paint_quad(fill(caret, color));
                }
            }
            if self.draft.text().is_empty() && !self.placeholder.is_empty() {
                let hint =
                    Lettering::written(self.placeholder.clone(), hand.script, hand.size, window);
                let at = (left + hand.inset + CARET_WIDTH, top + hand.first_baseline);
                hand.write(&hint, at, board, faded(hand.color, 0.5), window);
            }
        });
    }

    fn paint_cells(
        &self,
        board: PageSpot,
        cells: usize,
        shows_caret: bool,
        ground: gpui::Hsla,
        window: &mut Window,
    ) {
        let width = cell_width(board, cells);
        let first = self.first_cell(cells);
        let hand = self.hand;
        let color = faded(hand.color, 1.0);
        let selected = self.draft.selected();
        let place = |cell: usize, wide: f32, from: f32| {
            let left = cell as f32 * width + from;
            board.window_area(PageRect {
                left,
                right: left + wide,
                top: hand.first_baseline - hand.size * CARET_ABOVE,
                bottom: hand.first_baseline + hand.size * CARET_BELOW,
            })
        };
        let mut caret_cell = first;
        for (index, (offset, character)) in self.draft.text().char_indices().enumerate() {
            let cell = first + index;
            if offset < self.draft.caret() {
                caret_cell = cell + 1;
            }
            if selected.contains(&offset) {
                window.paint_quad(fill(place(cell, width, 0.0), ground));
            }
            if self.is_covered || character == ' ' {
                continue;
            }
            let letter = Lettering::written(character.to_string(), hand.script, hand.size, window);
            let left = cell as f32 * width + (width - letter.width()) / 2.0;
            hand.write(&letter, (left, hand.first_baseline), board, color, window);
        }
        if shows_caret {
            let is_full = caret_cell >= cells;
            let cell = caret_cell.min(cells.saturating_sub(1));
            let from = if is_full {
                width - CARET_WIDTH - 1.0
            } else {
                (width * 0.2).min(3.0)
            };
            window.paint_quad(fill(place(cell, CARET_WIDTH, from), color));
        }
    }
}

impl EntityInputHandler for Writer {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.draft.bytes_of(&range);
        actual.replace(self.draft.units_of(&range));
        Some(self.draft.text()[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.draft.units_of(&self.draft.selected()),
            reversed: self.draft.is_reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.draft
            .marked()
            .map(|marked| self.draft.units_of(&marked))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.draft.unmark();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.draft.bytes_of(&range));
        self.draft.write(range, text);
        self.written(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.draft.bytes_of(&range));
        self.draft.compose(range, text, selected);
        self.written(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.draft.bytes_of(&range);
        let row = self.line_of(range.start)?;
        let line = self.laid.as_ref()?.lines.get(row)?;
        let baseline = self.hand.first_baseline + row as f32 * self.hand.spacing;
        let baseline = baseline - self.scrolled.y;
        let (from, to) = (Self::x_in(line, range.start), Self::x_in(line, range.end));
        let left = from - self.scrolled.x;
        Some(self.board(bounds).window_area(PageRect {
            left,
            right: left + (to - from).max(1.0),
            top: baseline - self.hand.size * CARET_ABOVE,
            bottom: baseline + self.hand.size * CARET_BELOW,
        }))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let offset = self.offset_at(point);
        Some(self.draft.units_of(&(0..offset)).end)
    }
}

impl Render for Writer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity: Entity<Self> = cx.entity();
        let role = if self.form == Form::Paragraphs {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        };
        let painter = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let focus = entity.read(cx).focus.clone();
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
                entity.update(cx, |writer, cx| writer.paint(bounds, window, cx));
            },
        )
        .size_full();
        let element = div().id("writer").size_full();
        if self.is_retired {
            return element.child(painter);
        }
        element
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .role(role)
            .aria_label(self.label.clone())
            .aria_placeholder(self.placeholder.clone())
            .aria_value(self.draft.text().to_owned())
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(|writer, _: &Backspace, window, cx| {
                writer.erase_to(writer.draft.letter_before(writer.draft.caret()), window, cx);
            }))
            .on_action(cx.listener(|writer, _: &BackspaceWord, window, cx| {
                writer.erase_to(writer.draft.word_before(writer.draft.caret()), window, cx);
            }))
            .on_action(cx.listener(|writer, _: &Delete, window, cx| {
                writer.erase_to(writer.draft.letter_after(writer.draft.caret()), window, cx);
            }))
            .on_action(cx.listener(|writer, _: &DeleteWord, window, cx| {
                writer.erase_to(writer.draft.word_after(writer.draft.caret()), window, cx);
            }))
            .on_action(cx.listener(|writer, _: &Left, window, cx| {
                writer.sideways(false, false, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &Right, window, cx| {
                writer.sideways(true, false, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &SelectLeft, window, cx| {
                writer.sideways(false, true, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &SelectRight, window, cx| {
                writer.sideways(true, true, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &Up, window, cx| {
                writer.vertically(false, false, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &Down, window, cx| {
                writer.vertically(true, false, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &SelectUp, window, cx| {
                writer.vertically(false, true, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &SelectDown, window, cx| {
                writer.vertically(true, true, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &WordLeft, window, cx| {
                writer.moved(
                    writer.draft.word_before(writer.draft.caret()),
                    false,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|writer, _: &WordRight, window, cx| {
                writer.moved(
                    writer.draft.word_after(writer.draft.caret()),
                    false,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|writer, _: &SelectWordLeft, window, cx| {
                writer.moved(
                    writer.draft.word_before(writer.draft.caret()),
                    true,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|writer, _: &SelectWordRight, window, cx| {
                writer.moved(
                    writer.draft.word_after(writer.draft.caret()),
                    true,
                    window,
                    cx,
                );
            }))
            .on_action(cx.listener(|writer, _: &LineStart, window, cx| {
                writer.moved(writer.line_edge(false), false, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &LineEnd, window, cx| {
                writer.moved(writer.line_edge(true), false, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &SelectLineStart, window, cx| {
                writer.moved(writer.line_edge(false), true, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &SelectLineEnd, window, cx| {
                writer.moved(writer.line_edge(true), true, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &TextStart, window, cx| {
                writer.moved(0, false, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &TextEnd, window, cx| {
                writer.moved(writer.draft.text().len(), false, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &SelectTextStart, window, cx| {
                writer.moved(0, true, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &SelectTextEnd, window, cx| {
                writer.moved(writer.draft.text().len(), true, window, cx);
            }))
            .on_action(cx.listener(|writer, _: &SelectAll, _, cx| writer.select_all(cx)))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(|_, _: &Finish, _, cx| cx.emit(WriterEvent::Finished)))
            .on_action(cx.listener(|_, _: &Leave, _, cx| cx.emit(WriterEvent::Left)))
            .on_action(cx.listener(|_, _: &Next, _, cx| cx.emit(WriterEvent::Next)))
            .on_action(cx.listener(|_, _: &Previous, _, cx| cx.emit(WriterEvent::Previous)))
            .on_action(cx.listener(Self::take_back))
            .on_action(cx.listener(Self::repeat))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_move(cx.listener(Self::dragged))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::released))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::released))
            .child(painter)
    }
}
