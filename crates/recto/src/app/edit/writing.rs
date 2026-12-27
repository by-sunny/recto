use crate::app::frame::Scene;
use crate::app::parts::{drawing, place};
use crate::app::{Recto, Tab};
use crate::chrome::{Rect, Shade, Tool};
use crate::edits::Look;
use crate::lettering::{Lettering, Script};
use crate::markup::inks::{Inkwell, on_page};
use crate::motion::{Beat, Spring, mix, unit};
use crate::theme::faded;
use crate::turns::Turns;
use crate::writer::{Form, Hand, Writer, WriterEvent, ascent, extent};
use gpui::{
    AnyElement, App, BoxShadow, Context, Corners, Div, Entity, FocusHandle, Focusable, MouseButton,
    Role, Subscription, Window, fill, prelude::*, px,
};
use recto_document::{PagePoint, PageRect};
use recto_edit::{
    Alignment, Annotation, AnnotationContent, AnnotationId, Color, FieldValue, FontFamily,
    NOTE_SIZE, NewAnnotation, TextBox, text_box_height,
};
use std::rc::Rc;

const TEXT_MARGIN: f32 = 2.0;
const TEXT_SPACING: f32 = 1.2;
const ROUNDING_ROOM: f32 = 0.6;
const SAME_WIDTH_WITHIN: f32 = 0.75;
const NARROWEST_BOX: f32 = 12.0;
const EDGE_OF_PAGE: f32 = 8.0;

const CARD_WIDTH: f32 = 224.0;
const CARD_PADDING_ACROSS: f32 = 12.0;
const CARD_PADDING_DOWN: f32 = 10.0;
const CARD_LETTERS: f32 = 13.0;
const CARD_SPACING: f32 = 18.5;
const CARD_LINES: usize = 3;
const MOST_CARD_LINES: usize = 14;
const CARD_RADIUS: f32 = 10.0;
const CARD_AWAY: f32 = 8.0;
const CARD_EDGE: f32 = 12.0;
const CARD_TOP: f32 = 68.0;
const CARD_RESPONSE: f32 = 0.3;

pub(super) fn script_of(family: FontFamily) -> Script {
    match family {
        FontFamily::Sans => Script::Sans,
        FontFamily::Serif => Script::Serif,
        FontFamily::Monospace => Script::Monospace,
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TextDraft {
    pub id: Option<AnnotationId>,
    pub page: usize,
    pub area: PageRect,
    pub hanging: f32,
    pub has_own_width: bool,
    pub family: FontFamily,
    pub size: f32,
    pub alignment: Alignment,
    pub color: Color,
}

impl TextDraft {
    pub fn content(&self, text: &str) -> AnnotationContent {
        AnnotationContent::Text(TextBox {
            area: self.area,
            text: text.to_owned(),
            font: self.family,
            size: self.size,
            alignment: self.alignment,
        })
    }

    fn hand(&self, (per_point, turns): (f32, Turns), dark: bool, window: &Window) -> Hand {
        let script = script_of(self.family);
        Hand {
            script,
            size: self.size * per_point,
            color: on_page(self.color, dark),
            alignment: self.alignment,
            inset: TEXT_MARGIN * per_point,
            first_baseline: (TEXT_MARGIN + ascent(script, window) * self.size) * per_point,
            spacing: TEXT_SPACING * self.size * per_point,
            turns,
        }
    }

    fn of(annotation: &Annotation, text: &TextBox, page_width: f32, window: &Window) -> Self {
        let mut draft = Self {
            id: Some(annotation.id),
            page: annotation.page,
            area: text.area,
            hanging: 0.0,
            has_own_width: true,
            family: text.font,
            size: text.size,
            alignment: text.alignment,
            color: annotation.color,
        };
        let (natural, _) = draft.natural_width(&text.text, page_width, window);
        draft.has_own_width = draft.alignment != Alignment::Left
            || (natural - text.area.width()).abs() > SAME_WIDTH_WITHIN;
        draft
    }

    fn natural_width(&self, text: &str, page_width: f32, window: &Window) -> (f32, f32) {
        let room = (page_width - EDGE_OF_PAGE - self.area.left - TEXT_MARGIN * 2.0).max(1.0);
        let script = script_of(self.family);
        let needed = extent(text, script, self.size, room, window);
        let width = needed.width + TEXT_MARGIN * 2.0 + ROUNDING_ROOM;
        (width.max(NARROWEST_BOX), needed.hanging)
    }

    fn grow(&mut self, text: &str, page_width: f32, window: &Window) {
        if !self.has_own_width {
            let (width, hanging) = self.natural_width(text, page_width, window);
            self.area.right = self.area.left + width;
            self.hanging = hanging;
        }
        let height = text_box_height(text, self.family, self.size, self.area.width());
        self.area.bottom = self.area.top + height;
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NoteDraft {
    pub id: Option<AnnotationId>,
    pub page: usize,
    pub anchor: PageRect,
    pub color: Color,
    pub inkwell: Inkwell,
}

#[derive(Debug, Clone)]
pub(crate) enum Subject {
    Text(TextDraft),
    Note(NoteDraft),
    Field(super::forms::FieldDraft),
}

pub(crate) struct Writing {
    pub writer: Entity<Writer>,
    pub subject: Subject,
    _listening: Subscription,
}

pub(crate) struct Card {
    pub note: NoteDraft,
    text: Entity<Writer>,
    share: Spring,
}

impl Recto {
    pub(super) fn per_point(&self) -> f32 {
        self.current_tab()
            .and_then(Tab::reader)
            .map_or(1.0, |reader| reader.pixels_per_point() as f32)
    }

    pub(super) fn standing(&self) -> (f32, Turns) {
        let turns = self
            .current_tab()
            .and_then(Tab::reader)
            .map_or(Turns::None, |reader| reader.pages.turns());
        (self.per_point(), turns)
    }

    pub(super) fn begin_writing(
        &mut self,
        subject: Subject,
        text: &str,
        form: Form,
        hand: Hand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Writer> {
        let writer = cx.new(|cx| Writer::new(text, form, hand, cx));
        let listening = cx.subscribe_in(&writer, window, Self::writer_changed);
        writer.focus_handle(cx).focus(window, cx);
        self.desk.writing = Some(Writing {
            writer: writer.clone(),
            subject,
            _listening: listening,
        });
        cx.notify();
        writer
    }

    pub(super) fn begin_text(
        &mut self,
        page: usize,
        at: PagePoint,
        width: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let letters = self.desk.letters;
        let script = script_of(letters.family);
        let middle = TEXT_MARGIN + ascent(script, window) * letters.size * 0.65;
        let mut draft = TextDraft {
            id: None,
            page,
            area: PageRect {
                left: at.x - TEXT_MARGIN,
                right: at.x - TEXT_MARGIN + width.unwrap_or(NARROWEST_BOX),
                top: if width.is_some() { at.y } else { at.y - middle },
                bottom: at.y,
            },
            hanging: 0.0,
            has_own_width: width.is_some(),
            family: letters.family,
            size: letters.size,
            alignment: Alignment::Left,
            color: self.desk.color_of(Tool::Text),
        };
        let page_width = self.width_of_page(page);
        draft.grow("", page_width, window);
        self.write_text(draft, "", window, cx);
    }

    fn write_text(
        &mut self,
        draft: TextDraft,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hand = draft.hand(self.standing(), self.has_dark_pages(), window);
        let label = self.texts.annotate_text();
        let writer = self.begin_writing(
            Subject::Text(draft),
            text,
            Form::Paragraphs,
            hand,
            window,
            cx,
        );
        writer.update(cx, |writer, _| writer.describe(label, ""));
    }

    fn width_of_page(&self, page: usize) -> f32 {
        self.page_size(page).map_or(f32::MAX, |size| size.width)
    }

    pub(super) fn restyle_picked_text(
        &mut self,
        change: impl Fn(&mut FontFamily, &mut f32),
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(annotation) = self.picked_annotation() else {
            return;
        };
        let AnnotationContent::Text(text) = &annotation.content else {
            return;
        };
        let page_width = self.width_of_page(annotation.page);
        let mut draft = TextDraft::of(annotation, text, page_width, window);
        change(&mut draft.family, &mut draft.size);
        draft.grow(&text.text, page_width, window);
        let content = draft.content(&text.text);
        self.restyle_picked(|annotation| annotation.content = content, cx);
    }

    pub(super) fn open_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(annotation) = self.picked_annotation().cloned() else {
            return;
        };
        match &annotation.content {
            AnnotationContent::Text(text) if annotation.abilities.can_restyle => {
                let page_width = self.width_of_page(annotation.page);
                let draft = TextDraft::of(&annotation, text, page_width, window);
                let text = text.text.clone();
                self.write_text(draft, &text, window, cx);
            }
            AnnotationContent::Text(_) | AnnotationContent::Unsupported { .. } => {}
            _ if annotation.abilities.can_comment => self.open_card(&annotation, window, cx),
            _ => {}
        }
    }

    pub(super) fn open_card(
        &mut self,
        annotation: &Annotation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(area) = annotation.content.area() else {
            return;
        };
        let note = NoteDraft {
            id: Some(annotation.id),
            page: annotation.page,
            anchor: area,
            color: annotation.color,
            inkwell: Inkwell::of_content(&annotation.content),
        };
        self.write_note(note, &annotation.comment, window, cx);
    }

    pub(super) fn begin_note(
        &mut self,
        page: usize,
        at: PagePoint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(size) = self.page_size(page) else {
            return;
        };
        let left = (at.x - NOTE_SIZE / 2.0).clamp(0.0, (size.width - NOTE_SIZE).max(0.0));
        let top = (at.y - NOTE_SIZE / 2.0).clamp(0.0, (size.height - NOTE_SIZE).max(0.0));
        let note = NoteDraft {
            id: None,
            page,
            anchor: PageRect {
                left,
                top,
                right: left + NOTE_SIZE,
                bottom: top + NOTE_SIZE,
            },
            color: self.desk.color_of(Tool::Note),
            inkwell: Inkwell::Marker,
        };
        self.write_note(note, "", window, cx);
    }

    fn write_note(
        &mut self,
        note: NoteDraft,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hand = self.hand_of_card(&note);
        let placeholder = self.texts.note_placeholder();
        let label = self.texts.annotate_note();
        let writer = self.begin_writing(
            Subject::Note(note.clone()),
            text,
            Form::Paragraphs,
            hand,
            window,
            cx,
        );
        writer.update(cx, |writer, _| writer.describe(label, placeholder));
        let mut share = Spring::share(0.0, CARD_RESPONSE);
        share.aim(1.0);
        self.desk.card = Some(Card {
            note,
            text: writer,
            share,
        });
        cx.notify();
    }

    fn color_of_card(&self, note: &NoteDraft) -> (gpui::Rgba, gpui::Rgba) {
        let dark = self.has_dark_pages();
        let color = match note.inkwell {
            Inkwell::Marker => note.color,
            Inkwell::Pen => Inkwell::Marker.color(Shade::Yellow),
        };
        (
            on_page(color, dark),
            on_page(Color::new(0x1a, 0x1a, 0x1a), dark),
        )
    }

    fn hand_of_card(&self, note: &NoteDraft) -> Hand {
        Hand {
            script: Script::Interface,
            size: CARD_LETTERS,
            color: self.color_of_card(note).1,
            alignment: Alignment::Left,
            inset: 0.0,
            first_baseline: CARD_LETTERS,
            spacing: CARD_SPACING,
            turns: Turns::None,
        }
    }

    pub(super) fn close_card(&mut self, cx: &mut Context<Self>) {
        if let Some(card) = &mut self.desk.card {
            card.share.aim(0.0);
            cx.notify();
        }
    }

    fn writer_changed(
        &mut self,
        writer: &Entity<Writer>,
        event: &WriterEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_current = self
            .desk
            .writing
            .as_ref()
            .is_some_and(|writing| writing.writer == *writer);
        if !is_current {
            return;
        }
        if matches!(
            self.desk.writing.as_ref().map(|writing| &writing.subject),
            Some(Subject::Field(_))
        ) {
            self.field_writer_changed(event, window, cx);
            return;
        }
        match event {
            WriterEvent::Changed => {
                self.keep_changes(cx);
                self.fit_text(window, cx);
                cx.notify();
            }
            WriterEvent::Finished
            | WriterEvent::Left
            | WriterEvent::Next
            | WriterEvent::Previous => {
                self.finish_writing(window, cx);
                self.let_go(cx);
                self.focus.focus(window, cx);
            }
            WriterEvent::UndoOutside => {
                self.finish_writing(window, cx);
                self.focus.focus(window, cx);
                self.undo(cx);
            }
            WriterEvent::RedoOutside | WriterEvent::StepOutside { .. } => {}
        }
    }

    pub(super) fn fit_text(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (standing, dark) = (self.standing(), self.has_dark_pages());
        let Some(writing) = &self.desk.writing else {
            return;
        };
        let Subject::Text(draft) = &writing.subject else {
            return;
        };
        let mut draft = draft.clone();
        let page_width = self
            .page_size(draft.page)
            .map_or(f32::MAX, |size| size.width);
        let text = writing.writer.read(cx).text().to_owned();
        draft.grow(&text, page_width, window);
        let hand = draft.hand(standing, dark, window);
        writing
            .writer
            .clone()
            .update(cx, |writer, _| writer.set_hand(hand));
        if let Some(writing) = &mut self.desk.writing {
            writing.subject = Subject::Text(draft);
        }
    }

    pub(in crate::app) fn restyle_writing(
        &mut self,
        restyle: impl FnOnce(&mut TextDraft),
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(Writing {
            subject: Subject::Text(draft),
            ..
        }) = &mut self.desk.writing
        else {
            return false;
        };
        restyle(draft);
        self.fit_text(window, cx);
        cx.notify();
        true
    }

    pub(in crate::app) fn is_writing(&self) -> bool {
        self.desk.writing.is_some()
    }

    pub(in crate::app) fn focus_of_writer(&self, cx: &App) -> Option<FocusHandle> {
        let writing = self.desk.writing.as_ref()?;
        Some(writing.writer.focus_handle(cx))
    }

    pub(in crate::app) fn finish_writing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(writing) = self.desk.writing.take() else {
            return;
        };
        let text = writing.writer.read(cx).text().to_owned();
        let had_focus = writing.writer.focus_handle(cx).is_focused(window);
        writing.writer.update(cx, |writer, _| writer.retire());
        match writing.subject {
            Subject::Text(draft) => self.finish_text(&draft, &text, cx),
            Subject::Note(note) => self.finish_note(&note, &text, cx),
            Subject::Field(draft) => {
                let stays_visible = self.finish_field(&draft, &text, cx);
                self.leave_blank(None, cx);
                if stays_visible {
                    writing.writer.update(cx, |writer, _| writer.show_start());
                    self.dry(&draft, writing.writer.clone());
                }
            }
        }
        if had_focus {
            self.focus.focus(window, cx);
        }
        self.warn_about_characters(&text, cx);
        cx.notify();
    }

    fn finish_text(&mut self, draft: &TextDraft, text: &str, cx: &mut Context<Self>) {
        if !text.trim().is_empty() {
            self.keep_text(draft, text, cx);
        } else if draft.id.is_some() {
            self.remove_picked(cx);
        }
    }

    fn finish_note(&mut self, note: &NoteDraft, text: &str, cx: &mut Context<Self>) {
        self.close_card(cx);
        if note.id.is_some() || !text.trim().is_empty() {
            self.keep_note(note, text, cx);
        }
    }

    fn keep_text(
        &mut self,
        draft: &TextDraft,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnnotationId> {
        let content = draft.content(text);
        let color = draft.color;
        let new = NewAnnotation::new(draft.page, content.clone()).with_color(color);
        self.keep_written(draft.id, new, cx, |annotation| {
            annotation.content = content;
            annotation.color = color;
        })
    }

    fn keep_note(
        &mut self,
        note: &NoteDraft,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnnotationId> {
        let text = text.trim_end().to_owned();
        let position = PagePoint {
            x: note.anchor.left,
            y: note.anchor.top,
        };
        let new = NewAnnotation::new(note.page, AnnotationContent::Note { position })
            .with_color(note.color)
            .with_comment(text.clone());
        self.keep_written(note.id, new, cx, |annotation| annotation.comment = text)
    }

    fn keep_written(
        &mut self,
        id: Option<AnnotationId>,
        new: NewAnnotation,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Annotation),
    ) -> Option<AnnotationId> {
        let known = id.filter(|id| {
            self.edits()
                .is_some_and(|edits| edits.session().annotation(*id).is_some())
        });
        if let Some(id) = known {
            self.change(|changes| changes.change_with(id, change), cx)?;
            self.refresh_picked(cx);
            return Some(id);
        }
        let page = new.page;
        let drawing = self.edits()?.session().preview(&new);
        let id = self.change(|changes| changes.add(new), cx)?;
        if let (Some(drawing), Some(edits)) = (drawing, self.edits_mut()) {
            let look = Look::Drawing {
                drawing: Rc::new(drawing),
                drawn: Spring::share(1.0, 0.1),
            };
            edits.hold(id, page, look);
        }
        Some(id)
    }

    pub(super) fn has_unstored_text(&self, cx: &Context<Self>) -> bool {
        self.draft_in_progress(cx).is_some()
    }

    pub(super) fn store_writing(&mut self, cx: &mut Context<Self>) {
        let Some(writing) = &self.desk.writing else {
            return;
        };
        let text = writing.writer.read(cx).text().to_owned();
        match writing.subject.clone() {
            Subject::Text(draft) if !text.trim().is_empty() => {
                let id = self.keep_text(&draft, &text, cx);
                if let Some(id) = id.filter(|_| draft.id.is_none()) {
                    self.go_on_writing_in(id, cx);
                }
            }
            Subject::Note(note) if note.id.is_some() || !text.trim().is_empty() => {
                let id = self.keep_note(&note, &text, cx);
                if let Some(id) = id.filter(|_| note.id.is_none()) {
                    self.go_on_writing_in(id, cx);
                }
            }
            Subject::Text(_) | Subject::Note(_) => {}
            Subject::Field(draft) if text != draft.original => {
                let value = FieldValue::Text(text.clone());
                let is_filled = self
                    .change(|changes| changes.fill(draft.id, value), cx)
                    .is_some();
                if let Some(Writing {
                    subject: Subject::Field(draft),
                    ..
                }) = &mut self.desk.writing
                    && is_filled
                {
                    draft.original = text;
                }
            }
            Subject::Field(_) => {}
        }
    }

    fn go_on_writing_in(&mut self, id: AnnotationId, cx: &mut Context<Self>) {
        let writing = self.desk.writing.take();
        let card = self.desk.card.take();
        self.pick(id, cx);
        self.desk.writing = writing;
        self.desk.card = card;
        if let Some(edits) = self.edits_mut()
            && edits.lifted() == Some(id)
        {
            edits.drop_held(id);
        }
        match self
            .desk
            .writing
            .as_mut()
            .map(|writing| &mut writing.subject)
        {
            Some(Subject::Text(draft)) => draft.id = Some(id),
            Some(Subject::Note(note)) => {
                note.id = Some(id);
                if let Some(card) = &mut self.desk.card {
                    card.note.id = Some(id);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn new_note(&self) -> Option<&NoteDraft> {
        match self.desk.writing.as_ref().map(|writing| &writing.subject) {
            Some(Subject::Note(note)) if note.id.is_none() => Some(note),
            _ => None,
        }
    }

    pub(super) fn settle_card(&mut self, beat: Beat) -> bool {
        let Some(card) = &mut self.desk.card else {
            return false;
        };
        let moving = card.share.advance(beat);
        if card.share.target() <= 0.0 && !card.share.is_moving() {
            self.desk.card = None;
        }
        moving
    }

    pub(in crate::app) fn text_on_page(
        &mut self,
        side: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (standing, dark) = (self.standing(), self.has_dark_pages());
        let writing = self.desk.writing.as_ref()?;
        let Subject::Text(draft) = &writing.subject else {
            return None;
        };
        let hand = draft.hand(standing, dark, window);
        let mut area = draft.area;
        area.right += draft.hanging;
        let (page, writer) = (draft.page, writing.writer.clone());
        if writer.read(cx).hand() != hand {
            writer.update(cx, |writer, _| writer.set_hand(hand));
        }
        let mut rect = self.room_rect(page, area)?;
        rect.x -= side;
        let place = self.place_of_writer(rect, &writer, cx);
        Some(place.child(writer).into_any_element())
    }

    pub(super) fn place_of_writer(
        &self,
        rect: Rect,
        writer: &Entity<Writer>,
        cx: &mut Context<Self>,
    ) -> Div {
        let writer = writer.downgrade();
        place(rect).occlude().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |app, event, window, cx| {
                let is_open = app
                    .desk
                    .writing
                    .as_ref()
                    .is_some_and(|writing| writing.writer == writer);
                if !is_open {
                    app.press_page(event, window, cx);
                }
            }),
        )
    }

    pub(super) fn note_card(
        &mut self,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let card = self.desk.card.as_ref()?;
        let share = card.share.value();
        let note = card.note.clone();
        let writer = card.text.clone();
        let live = card.share.target() > 0.5;
        let anchor = self.room_rect(note.page, note.anchor)?;
        let room = CARD_WIDTH - CARD_PADDING_ACROSS * 2.0;
        let text = writer.read(cx).text().to_owned();
        let lines = extent(&text, Script::Interface, CARD_LETTERS, room, window).lines;
        let lines = lines.clamp(CARD_LINES, MOST_CARD_LINES);
        let height = lines as f32 * CARD_SPACING + CARD_PADDING_DOWN * 2.0;
        let is_mark = note.inkwell == Inkwell::Pen
            || note.anchor.width() > NOTE_SIZE * 1.5
            || note.anchor.height() > NOTE_SIZE * 1.5;
        let goal = card_place(anchor, is_mark, (CARD_WIDTH, height), scene);
        let start = Rect::new(
            anchor.x.max(goal.x).min(goal.right() - 12.0),
            anchor.y.max(goal.y).min(goal.bottom() - 12.0),
            anchor.width.min(24.0),
            anchor.height.min(24.0),
        );
        let bounds = if self.still {
            goal
        } else {
            Rect::new(
                mix(start.x, goal.x, share),
                mix(start.y, goal.y, share),
                mix(start.width, goal.width, share),
                mix(start.height, goal.height, share),
            )
        };
        let hand = self.hand_of_card(&note);
        if writer.read(cx).hand() != hand {
            writer.update(cx, |writer, _| writer.set_hand(hand));
        }
        let paper = self.color_of_card(&note).0;
        let palette = scene.palette;
        let opacity = unit(share * 1.8);
        let lift = opacity * opacity * opacity;
        let inner = Rect::new(
            CARD_PADDING_ACROSS,
            CARD_PADDING_DOWN,
            room,
            goal.height - CARD_PADDING_DOWN * 2.0,
        );
        let text_opacity = unit((share - 0.35) / 0.65);
        let written = if live {
            place(inner).child(writer).into_any_element()
        } else {
            let color = hand.color;
            let lines: Vec<Lettering> = text
                .lines()
                .take(MOST_CARD_LINES)
                .map(|line| {
                    Lettering::written(line.to_owned(), Script::Interface, CARD_LETTERS, window)
                })
                .collect();
            place(inner)
                .overflow_hidden()
                .child(drawing(move |bounds, window, _| {
                    for (index, line) in lines.iter().enumerate() {
                        let baseline = CARD_LETTERS + index as f32 * CARD_SPACING;
                        line.paint_on(
                            bounds.left(),
                            bounds.top() + px(baseline),
                            faded(color, 1.0),
                            window,
                        );
                    }
                }))
                .into_any_element()
        };
        let mut element = place(bounds)
            .id("note")
            .opacity(opacity)
            .occlude()
            .child(drawing(move |bounds, window, _| {
                let corners = Corners::all(px(CARD_RADIUS));
                window.paint_drop_shadows(
                    bounds,
                    corners,
                    &[
                        BoxShadow::new(px(0.0), px(8.0), faded(palette.shade, lift))
                            .blur_radius(px(11.0))
                            .spread_radius(px(-6.0)),
                        BoxShadow::new(px(0.0), px(1.0), faded(palette.shade, 0.35 * lift))
                            .blur_radius(px(1.5)),
                    ],
                );
                window.paint_quad(fill(bounds, paper).corner_radii(corners));
            }))
            .child(
                place(Rect::new(0.0, 0.0, bounds.width, bounds.height))
                    .overflow_hidden()
                    .opacity(text_opacity)
                    .child(written),
            );
        if live {
            element = element
                .role(Role::Group)
                .aria_label(self.texts.annotate_note());
        }
        Some(element.into_any_element())
    }
}

fn card_place(anchor: Rect, is_mark: bool, size: (f32, f32), scene: &Scene) -> Rect {
    let (width, height) = size;
    let right_edge = scene.room.width - CARD_EDGE;
    let lowest = (scene.room.height - height - CARD_EDGE).max(CARD_TOP);
    if is_mark {
        let left = anchor.x.min(right_edge - width).max(CARD_EDGE);
        let below = anchor.bottom() + CARD_AWAY;
        let top = if below <= lowest {
            below
        } else {
            (anchor.y - CARD_AWAY - height).max(CARD_TOP)
        };
        return Rect::new(left, top, width, height);
    }
    let beside = anchor.right() + CARD_AWAY;
    let left = if beside + width <= right_edge {
        beside
    } else {
        (anchor.x - CARD_AWAY - width).max(CARD_EDGE)
    };
    let top = anchor.y.min(lowest).max(CARD_TOP);
    Rect::new(left, top, width, height)
}
