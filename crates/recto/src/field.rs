use crate::keys::{main_key, word_key};
use crate::lettering::{Face, Ink, Lettering};
use crate::look::Look;
use crate::theme::faded;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, IntoElement, KeyBinding, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, Role, SharedString, Task,
    UTF16Selection, Window, actions, canvas, div, fill, point, prelude::*, px, size,
};
use std::ops::Range;
use std::time::Duration;
use unicode_segmentation::UnicodeSegmentation;

actions!(
    field,
    [
        Backspace,
        BackspaceWord,
        Delete,
        DeleteWord,
        Left,
        Right,
        WordLeft,
        WordRight,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectToStart,
        SelectToEnd,
        SelectAll,
        ToStart,
        ToEnd,
        Paste,
        Cut,
        Copy,
        Submit,
        SubmitBackwards,
        Leave,
    ]
);

const CONTEXT: &str = "Field";
const CARET_WIDTH: f32 = 1.25;
const CARET_HEIGHT: f32 = 17.0;
const BLINK: Duration = Duration::from_millis(530);
const LONGEST_TEXT: usize = 2000;
const VEIL: &str = "•";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some(CONTEXT)),
        KeyBinding::new("shift-backspace", Backspace, Some(CONTEXT)),
        KeyBinding::new(word_key!("backspace"), BackspaceWord, Some(CONTEXT)),
        KeyBinding::new("delete", Delete, Some(CONTEXT)),
        KeyBinding::new(word_key!("delete"), DeleteWord, Some(CONTEXT)),
        KeyBinding::new("left", Left, Some(CONTEXT)),
        KeyBinding::new("right", Right, Some(CONTEXT)),
        KeyBinding::new(word_key!("left"), WordLeft, Some(CONTEXT)),
        KeyBinding::new(word_key!("right"), WordRight, Some(CONTEXT)),
        KeyBinding::new("shift-left", SelectLeft, Some(CONTEXT)),
        KeyBinding::new("shift-right", SelectRight, Some(CONTEXT)),
        KeyBinding::new(word_key!("shift-left"), SelectWordLeft, Some(CONTEXT)),
        KeyBinding::new(word_key!("shift-right"), SelectWordRight, Some(CONTEXT)),
        KeyBinding::new("shift-home", SelectToStart, Some(CONTEXT)),
        KeyBinding::new("shift-end", SelectToEnd, Some(CONTEXT)),
        KeyBinding::new("home", ToStart, Some(CONTEXT)),
        KeyBinding::new("end", ToEnd, Some(CONTEXT)),
        KeyBinding::new(main_key!("a"), SelectAll, Some(CONTEXT)),
        KeyBinding::new(main_key!("v"), Paste, Some(CONTEXT)),
        KeyBinding::new(main_key!("x"), Cut, Some(CONTEXT)),
        KeyBinding::new(main_key!("c"), Copy, Some(CONTEXT)),
        KeyBinding::new("enter", Submit, Some(CONTEXT)),
        KeyBinding::new("shift-enter", SubmitBackwards, Some(CONTEXT)),
        KeyBinding::new("escape", Leave, Some(CONTEXT)),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldEvent {
    Changed,
    Submitted { backwards: bool },
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Number,
    Secret,
}

pub struct Field {
    focus: FocusHandle,
    kind: Kind,
    face: Face,
    centered: bool,
    label: SharedString,
    placeholder: SharedString,
    content: String,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    scrolled: f32,
    lettering: Option<Lettering>,
    bounds: Option<Bounds<Pixels>>,
    dragging: bool,
    caret_shown: bool,
    caret_used: bool,
    is_blinking: bool,
    blinking: Option<Task<()>>,
}

impl EventEmitter<FieldEvent> for Field {}

impl Focusable for Field {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Field {
    pub fn new(kind: Kind, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            kind,
            face: Face::PLAIN,
            centered: false,
            label: SharedString::default(),
            placeholder: SharedString::default(),
            content: String::new(),
            selected: 0..0,
            reversed: false,
            marked: None,
            scrolled: 0.0,
            lettering: None,
            bounds: None,
            dragging: false,
            caret_shown: true,
            caret_used: false,
            is_blinking: false,
            blinking: None,
        }
    }

    pub fn with_face(mut self, face: Face) -> Self {
        self.face = face;
        self
    }

    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }

    pub fn describe(&mut self, label: &'static str, placeholder: &'static str) {
        self.label = SharedString::from(label);
        self.placeholder = SharedString::from(placeholder);
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    pub fn scrolled(&self) -> f32 {
        self.scrolled
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.content = text.to_owned();
        self.selected = 0..self.content.len();
        self.reversed = false;
        self.marked = None;
        self.scrolled = 0.0;
        cx.notify();
    }

    pub fn correct_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.set_text(text, cx);
        self.selected = self.content.len()..self.content.len();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selected = 0..self.content.len();
        self.reversed = false;
        self.show_caret(cx);
    }

    fn show_caret(&mut self, cx: &mut Context<Self>) {
        self.start_blinking(cx);
        cx.notify();
    }

    fn start_blinking(&mut self, cx: &mut Context<Self>) {
        self.caret_shown = true;
        self.caret_used = true;
        self.is_blinking = true;
        self.blinking = Some(cx.spawn(async move |field, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let goes_on = field.update(cx, |field, cx| {
                    field.is_blinking = std::mem::take(&mut field.caret_used);
                    field.caret_shown = !field.is_blinking || !field.caret_shown;
                    if field.is_blinking {
                        cx.notify();
                    }
                    field.is_blinking
                });
                if !matches!(goes_on, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn caret(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected = offset..offset;
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        self.show_caret(cx);
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        window.notify_text_selection_changed(&self.focus);
        self.show_caret(cx);
    }

    fn letter_before(&self, offset: usize) -> usize {
        self.content[..offset]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn letter_after(&self, offset: usize) -> usize {
        self.content[offset..]
            .graphemes(true)
            .next()
            .map_or(offset, |letter| offset + letter.len())
    }

    fn word_before(&self, offset: usize) -> usize {
        if self.kind == Kind::Secret {
            return 0;
        }
        self.content[..offset]
            .unicode_word_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn word_after(&self, offset: usize) -> usize {
        if self.kind == Kind::Secret {
            return self.content.len();
        }
        self.content[offset..]
            .unicode_word_indices()
            .next()
            .map_or(self.content.len(), |(index, word)| {
                offset + index + word.len()
            })
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected.is_empty() {
            self.letter_before(self.caret())
        } else {
            self.selected.start
        };
        self.move_to(to, window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected.is_empty() {
            self.letter_after(self.caret())
        } else {
            self.selected.end
        };
        self.move_to(to, window, cx);
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word_before(self.caret()), window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.word_after(self.caret()), window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.letter_before(self.caret()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.letter_after(self.caret()), window, cx);
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(self.word_before(self.caret()), window, cx);
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(self.word_after(self.caret()), window, cx);
    }

    fn select_to_start(&mut self, _: &SelectToStart, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(0, window, cx);
    }

    fn select_to_end(&mut self, _: &SelectToEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.content.len(), window, cx);
    }

    fn jump_to_start(&mut self, _: &ToStart, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn jump_to_end(&mut self, _: &ToEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn select_everything(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.select_all(cx);
    }

    fn erase_to(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.select_to(offset, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        self.erase_to(self.letter_before(self.caret()), window, cx);
    }

    fn backspace_word(&mut self, _: &BackspaceWord, window: &mut Window, cx: &mut Context<Self>) {
        self.erase_to(self.word_before(self.caret()), window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        self.erase_to(self.letter_after(self.caret()), window, cx);
    }

    fn delete_word(&mut self, _: &DeleteWord, window: &mut Window, cx: &mut Context<Self>) {
        self.erase_to(self.word_after(self.caret()), window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() && self.kind != Kind::Secret {
            let text = self.content[self.selected.clone()].to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        self.copy(&Copy, window, cx);
        if !self.selected.is_empty() && self.kind != Kind::Secret {
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    fn submit(&mut self, _: &Submit, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(FieldEvent::Submitted { backwards: false });
    }

    fn submit_backwards(&mut self, _: &SubmitBackwards, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(FieldEvent::Submitted { backwards: true });
    }

    fn leave(&mut self, _: &Leave, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(FieldEvent::Left);
    }

    fn shown_text(&self) -> String {
        match self.kind {
            Kind::Secret => VEIL.repeat(self.content.chars().count()),
            Kind::Plain | Kind::Number => self.content.clone(),
        }
    }

    fn shape(&mut self, window: &Window) -> Lettering {
        let lettering = Lettering::shape(self.shown_text(), self.face, window);
        self.lettering = Some(lettering.clone());
        lettering
    }

    fn shown_offset(&self, offset: usize) -> usize {
        match self.kind {
            Kind::Secret => self.content[..offset].chars().count() * VEIL.len(),
            Kind::Plain | Kind::Number => offset,
        }
    }

    fn offset_of_shown(&self, shown: usize) -> usize {
        match self.kind {
            Kind::Secret => self
                .content
                .char_indices()
                .nth(shown / VEIL.len())
                .map_or(self.content.len(), |(index, _)| index),
            Kind::Plain | Kind::Number => shown,
        }
    }

    fn offset_at(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(lettering)) = (self.bounds, &self.lettering) else {
            return 0;
        };
        let x = (position.x - bounds.left()).as_f32() + self.scrolled - self.inset(bounds);
        self.offset_of_shown(lettering.index_near(x))
    }

    fn inset(&self, bounds: Bounds<Pixels>) -> f32 {
        let width = self.lettering.as_ref().map_or(0.0, Lettering::width);
        if self.centered {
            ((bounds.size.width.as_f32() - width) / 2.0).max(0.0)
        } else {
            0.0
        }
    }

    fn pressed(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.shape(window);
        self.dragging = true;
        let offset = self.offset_at(event.position);
        match event.click_count {
            1 if event.modifiers.shift => self.select_to(offset, window, cx),
            1 => self.move_to(offset, window, cx),
            2 => {
                self.dragging = false;
                let end = self.word_after(self.word_before(offset));
                self.move_to(self.word_before(self.letter_after(offset)), window, cx);
                self.select_to(end.max(self.caret()), window, cx);
            }
            _ => {
                self.dragging = false;
                self.select_all(cx);
            }
        }
        cx.stop_propagation();
    }

    fn dragged(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging {
            self.shape(window);
            self.select_to(self.offset_at(event.position), window, cx);
        }
    }

    fn released(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.dragging = false;
    }

    fn bytes_of(&self, range: &Range<usize>) -> Range<usize> {
        let find = |wanted: usize| {
            let mut units = 0;
            self.content
                .char_indices()
                .find(|(_, character)| {
                    let reached = units >= wanted;
                    units += character.len_utf16();
                    reached
                })
                .map_or(self.content.len(), |(index, _)| index)
        };
        let start = find(range.start);
        start..find(range.end).max(start)
    }

    fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let count = |offset: usize| self.content[..offset].encode_utf16().count();
        count(range.start)..count(range.end)
    }

    fn acceptable(&self, text: &str) -> String {
        text.chars()
            .filter(|character| match self.kind {
                Kind::Number => character.is_ascii_digit(),
                Kind::Plain | Kind::Secret => !character.is_control(),
            })
            .collect()
    }

    fn replace(&mut self, range: Option<Range<usize>>, text: &str) -> Range<usize> {
        let range = range
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selected.clone());
        let mut text = self.acceptable(text);
        let room = LONGEST_TEXT.saturating_sub(self.content.len() - range.len());
        while text.len() > room {
            text.pop();
        }
        self.content.replace_range(range.clone(), &text);
        range.start..range.start + text.len()
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let palette = Look::of(cx).palette;
        let focused = self.focus.is_focused(window);
        self.caret_used |= focused;
        if focused && !self.is_blinking {
            self.start_blinking(cx);
        }
        let lettering = self.shape(window);
        let caret_x = lettering.x_of(self.shown_offset(self.caret()));
        let selection = (
            lettering.x_of(self.shown_offset(self.selected.start)),
            lettering.x_of(self.shown_offset(self.selected.end)),
        );
        let room = bounds.size.width.as_f32() - CARET_WIDTH;
        self.scrolled = self
            .scrolled
            .clamp((caret_x - room).max(0.0), caret_x.max(0.0))
            .min((lettering.width() - room).max(0.0));
        self.bounds = Some(bounds);
        let left = bounds.left() + px(self.inset(bounds) - self.scrolled);
        let middle = bounds.center().y;
        let strip = |from: f32, to: f32| Bounds {
            origin: point(left + px(from), middle - px(CARET_HEIGHT / 2.0)),
            size: size(px(to - from), px(CARET_HEIGHT)),
        };
        let mask = gpui::ContentMask { bounds };
        window.with_content_mask(Some(mask), |window| {
            if focused && !self.selected.is_empty() {
                window.paint_quad(
                    fill(strip(selection.0, selection.1), faded(palette.accent, 0.28))
                        .corner_radii(px(2.0)),
                );
            }
            if self.content.is_empty() {
                Lettering::shape(self.placeholder.clone(), self.face, window).paint(
                    left,
                    middle,
                    Ink::new(palette.second),
                    window,
                );
            } else {
                lettering.paint(left, middle, Ink::new(palette.ink), window);
            }
            if let Some(marked) = &self.marked {
                let (from, to) = (
                    lettering.x_of(self.shown_offset(marked.start)),
                    lettering.x_of(self.shown_offset(marked.end)),
                );
                let line = Bounds {
                    origin: point(left + px(from), middle + px(CARET_HEIGHT / 2.0 - 1.0)),
                    size: size(px(to - from), px(1.0)),
                };
                window.paint_quad(fill(line, faded(palette.ink, 1.0)));
            }
            if focused && self.caret_shown && self.selected.is_empty() {
                window.paint_quad(fill(
                    strip(caret_x, caret_x + CARET_WIDTH),
                    faded(palette.ink, 1.0),
                ));
            }
        });
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        if self.kind == Kind::Secret {
            return None;
        }
        let range = self.bytes_of(&range);
        actual.replace(self.to_utf16(&range));
        Some(self.content[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.to_utf16(&self.selected),
            reversed: self.reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|range| self.to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.bytes_of(&range));
        let written = self.replace(range, text);
        self.selected = written.end..written.end;
        self.reversed = false;
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        self.show_caret(cx);
        cx.emit(FieldEvent::Changed);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.bytes_of(&range));
        let written = self.replace(range, text);
        self.marked = (!written.is_empty()).then(|| written.clone());
        let start = self.content[..written.start].encode_utf16().count();
        self.selected = selected.map_or(written.end..written.end, |selected| {
            let range = self.bytes_of(&(start + selected.start..start + selected.end));
            range.start.min(written.end)..range.end.min(written.end)
        });
        self.reversed = false;
        window.notify_text_input_changed(&self.focus);
        self.show_caret(cx);
        cx.emit(FieldEvent::Changed);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.bytes_of(&range);
        let lettering = self.lettering.as_ref()?;
        let left = bounds.left() + px(self.inset(bounds) - self.scrolled);
        Some(Bounds::from_corners(
            point(
                left + px(lettering.x_of(self.shown_offset(range.start))),
                bounds.top(),
            ),
            point(
                left + px(lettering.x_of(self.shown_offset(range.end))),
                bounds.bottom(),
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let offset = self.offset_at(point);
        Some(self.content[..offset].encode_utf16().count())
    }
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity: Entity<Self> = cx.entity();
        let role = match self.kind {
            Kind::Plain => Role::SearchInput,
            Kind::Number => Role::TextInput,
            Kind::Secret => Role::PasswordInput,
        };
        let spoken = match self.kind {
            Kind::Secret => String::new(),
            Kind::Plain | Kind::Number => self.content.clone(),
        };
        div()
            .id("field")
            .size_full()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .role(role)
            .aria_label(self.label.clone())
            .aria_placeholder(self.placeholder.clone())
            .aria_value(spoken)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::backspace_word))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_to_start))
            .on_action(cx.listener(Self::select_to_end))
            .on_action(cx.listener(Self::select_everything))
            .on_action(cx.listener(Self::jump_to_start))
            .on_action(cx.listener(Self::jump_to_end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::submit_backwards))
            .on_action(cx.listener(Self::leave))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_move(cx.listener(Self::dragged))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::released))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::released))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        let focus = entity.read(cx).focus.clone();
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                        entity.update(cx, |field, cx| field.paint(bounds, window, cx));
                    },
                )
                .size_full(),
            )
    }
}
