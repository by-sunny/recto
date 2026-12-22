use super::writing::{Subject, script_of};
use crate::actions::{MenuDown, MenuUp};
use crate::app::frame::Scene;
use crate::app::parts::{Surface, drawing, glass, place, snapped};
use crate::app::{Recto, Tab};
use crate::chrome::{Mode, Rect};
use crate::controls::Control;
use crate::glass::{Backdrop, denser};
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::markup::beads::EditControl;
use crate::markup::inks::on_page;
use crate::motion::{Beat, Spring, unit};
use crate::scroller::Scroller;
use crate::theme::{blend, faded};
use crate::viewport::Spot;
use crate::writer::{Form, Hand, Writer, WriterEvent, ascent, descent};
use gpui::{
    AnyElement, BorderStyle, Bounds, Context, Corners, CursorStyle, Entity, FocusHandle, Pixels,
    Point, Role, ScrollDelta, SharedString, Toggled, Window, fill, point, prelude::*, px, quad,
    transparent_black,
};
use recto_document::{PagePoint, PageRect};
use recto_edit::{FieldId, FieldKind, FieldValue, FontFamily, FormField};
use std::rc::Rc;

const PADDING: f32 = 2.0;
const LINE_SPACING: f32 = 1.156;
const LOWEST_ASCENT: f32 = 0.8;
const DEFAULT_SIZE: f32 = 12.0;
const TINT: f32 = 0.09;
const TINT_UNDER_POINTER: f32 = 0.17;
const RING_WIDTH: f32 = 2.0;
const RING_AWAY: f32 = 2.0;
const RING_RADIUS: f32 = 4.0;
const RING_RESPONSE: f32 = 0.26;
const FARTHEST_GLIDE: f32 = 420.0;
const FIELD_TOP: f64 = 110.0;
const FIELD_BOTTOM: f64 = 120.0;
const FIELD_PLACE: f64 = 0.4;

const CHOICE_HEIGHT: f32 = 30.0;
const CHOICE_PADDING: f32 = 6.0;
const CHOICE_TEXT: f32 = 28.0;
const CHOICE_RADIUS: f32 = 9.0;
const MOST_CHOICES: f32 = 8.5;
const NARROWEST_CHOICES: f32 = 120.0;
const WIDEST_CHOICES: f32 = 420.0;
const CHOICES_RADIUS: f32 = 14.0;
const CHOICES_AWAY: f32 = 5.0;
const CHOICES_FROST: f32 = 0.55;
const EDGE: f32 = 10.0;
const LINE: f32 = 40.0;
pub(super) const CHOICES: &str = "Choices";

#[derive(Debug, Clone)]
pub(crate) struct FieldDraft {
    pub id: FieldId,
    pub widget: usize,
    pub page: usize,
    pub area: PageRect,
    form: Form,
    pub original: String,
    blank_from: u64,
    is_blank: bool,
    is_uncovered: bool,
}

pub(crate) struct Drying {
    pub writer: Entity<Writer>,
    pub page: usize,
    pub area: PageRect,
    pub revision: u64,
}

pub(crate) struct Choices {
    pub id: FieldId,
    page: usize,
    area: PageRect,
    options: Rc<Vec<SharedString>>,
    chosen: Vec<usize>,
    allows_several: bool,
    pointed: usize,
    typed: String,
    scroller: Scroller,
    focus: FocusHandle,
    is_open: bool,
    share: Spring,
}

pub(crate) struct FormDesk {
    pub active: Option<(FieldId, usize)>,
    pub hovered: Option<(FieldId, usize)>,
    pub choices: Option<Choices>,
    pub drying: Vec<Drying>,
    ring_page: usize,
    ring: [Spring; 4],
    ring_share: Spring,
    tint: Spring,
    glides: bool,
}

impl Default for FormDesk {
    fn default() -> Self {
        Self {
            active: None,
            hovered: None,
            choices: None,
            drying: Vec::new(),
            ring_page: 0,
            ring: std::array::from_fn(|_| Spring::with_tolerance(0.0, RING_RESPONSE, 0.05)),
            ring_share: Spring::share(0.0, 0.16),
            tint: Spring::share(0.0, 0.3),
            glides: false,
        }
    }
}

impl FormDesk {
    pub fn forget(&mut self) {
        self.active = None;
        self.hovered = None;
        self.choices = None;
        self.drying.clear();
        self.ring_share.jump(0.0);
        self.tint.jump(0.0);
    }

    fn aim_ring(&mut self, page: usize, area: PageRect) {
        let goal = [area.left, area.top, area.right, area.bottom];
        let distance = (goal[0] - self.ring[0].value()).hypot(goal[1] - self.ring[1].value());
        let starts_anew = !self.glides
            || self.ring_page != page
            || self.ring_share.value() < 0.05
            || distance > FARTHEST_GLIDE;
        for (edge, goal) in self.ring.iter_mut().zip(goal) {
            if starts_anew {
                edge.jump(goal);
            } else {
                edge.aim(goal);
            }
        }
        self.ring_page = page;
    }
}

pub(super) struct FieldTint {
    pub area: PageRect,
    pub strength: f32,
}

fn usual_extent(family: FontFamily) -> (f32, f32) {
    match family {
        FontFamily::Sans => (0.75, 0.21),
        FontFamily::Serif => (0.75, 0.22),
        FontFamily::Monospace => (0.7, 0.2),
    }
}

fn is_common(character: char) -> bool {
    matches!(character, '\n' | ' '..='~' | '\u{A0}'..='\u{FF}')
        || "€‚ƒ„…†‡ˆ‰Š‹ŒŽ‘’“”•–—˜™š›œžŸ".contains(character)
}

fn text_of(value: &FieldValue, field: &FormField) -> String {
    match value {
        FieldValue::Text(text) => text.clone(),
        FieldValue::Choices(_) => field.display_text(),
    }
}

impl Recto {
    pub fn active_field(&self) -> Option<&FormField> {
        let (id, _) = self.desk.form.active?;
        self.edits()?.field(id)
    }

    pub fn field_values(&self) -> Vec<(String, String)> {
        let fields = self.edits().map(|edits| edits.fields()).unwrap_or_default();
        fields
            .iter()
            .map(|field| (field.name.clone(), describe_value(field)))
            .collect()
    }

    pub(super) fn fields_take_pointer(&self) -> bool {
        self.mode != Mode::Markup || self.tool.marks_text()
    }

    pub(super) fn field_under(&self, page: usize, point: PagePoint) -> Option<(FieldId, usize)> {
        let edits = self.edits()?;
        if edits.fields().is_empty() || !edits.is_ready() {
            return None;
        }
        edits.session().field_at(page, point)
    }

    pub(super) fn cursor_of_field(&self) -> Option<CursorStyle> {
        let (id, _) = self.desk.form.hovered?;
        let field = self.edits()?.field(id)?;
        Some(match field.kind {
            _ if !field.is_fillable() => CursorStyle::Arrow,
            FieldKind::Text(_) => CursorStyle::IBeam,
            _ => CursorStyle::PointingHand,
        })
    }

    pub(super) fn place_of(&self, id: FieldId, widget: usize) -> Option<(usize, PageRect)> {
        let widget = self.edits()?.field(id)?.widgets.get(widget)?;
        Some((widget.page, widget.area))
    }

    pub(super) fn use_field(
        &mut self,
        id: FieldId,
        widget: usize,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_writing(window, cx);
        self.close_choices(cx);
        self.let_go(cx);
        let Some(field) = self.edits().and_then(|edits| edits.field(id)).cloned() else {
            return;
        };
        if !field.is_fillable() {
            let text = match field.kind {
                FieldKind::PushButton => self.texts.form_button_inactive(),
                FieldKind::Signature { .. } => self.texts.form_signature_unsupported(),
                _ => self.texts.form_locked(),
            };
            self.say(text, cx);
            return;
        }
        if !self.may_edit(cx) {
            return;
        }
        self.hint_before_editing(recto_edit::ChangeKind::FormFields, cx);
        self.desk.form.active = Some((id, widget));
        self.desk.form.glides = at.is_none();
        self.focus.focus(window, cx);
        match field.kind.clone() {
            FieldKind::Text(options) => {
                let form = match options.max_length {
                    Some(cells) if options.comb && cells > 0 => Form::Cells(cells),
                    _ if options.multiline => Form::Paragraphs,
                    _ => Form::Line,
                };
                self.write_field(&field, widget, form, options.max_length, at, window, cx);
            }
            FieldKind::DropDown {
                accepts_own_text: true,
                ..
            } => {
                self.write_field(&field, widget, Form::Line, None, at, window, cx);
                if at.is_some() {
                    self.open_choices(&field, widget, false, window, cx);
                }
            }
            FieldKind::DropDown { .. } | FieldKind::ListBox { .. } => {
                self.open_choices(&field, widget, true, window, cx);
            }
            FieldKind::CheckBox { .. } | FieldKind::RadioGroup { .. } => {
                if at.is_some() {
                    self.press_field(id, widget, cx);
                }
            }
            FieldKind::PushButton | FieldKind::Signature { .. } => {}
        }
        cx.notify();
    }

    fn press_field(&mut self, id: FieldId, widget: usize, cx: &mut Context<Self>) {
        self.change(|changes| changes.press(id, widget), cx);
        self.notice_calculations(cx);
    }

    fn hand_of_field(
        &self,
        field: &FormField,
        widget: usize,
        form: Form,
        text: &str,
        window: &Window,
    ) -> Option<Hand> {
        let area = field.widgets.get(widget)?.area;
        let fit = self.edits()?.session().text_fit(field.id, widget, text);
        let size = fit
            .map(|fit| fit.size)
            .or(field.style.size)
            .filter(|size| *size > 0.1)
            .unwrap_or(DEFAULT_SIZE);
        let script = script_of(field.style.font);
        let (above, below) = if text.chars().all(is_common) {
            usual_extent(field.style.font)
        } else {
            (ascent(script, window), descent(script, window))
        };
        let first_baseline = if form == Form::Paragraphs {
            PADDING + above.max(LOWEST_ASCENT) * size
        } else {
            (area.height() + (above - below) * size) / 2.0
        };
        let per_point = self.per_point();
        Some(Hand {
            script,
            size: size * per_point,
            color: on_page(field.style.color, self.has_dark_pages()),
            alignment: field.style.alignment,
            inset: PADDING * per_point,
            first_baseline: first_baseline * per_point,
            spacing: LINE_SPACING * size * per_point,
        })
    }

    #[expect(clippy::too_many_arguments, reason = "one call from one place")]
    fn write_field(
        &mut self,
        field: &FormField,
        widget: usize,
        form: Form,
        longest: Option<usize>,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text_of(&field.value, field);
        let Some((page, area)) = self.place_of(field.id, widget) else {
            return;
        };
        let Some(hand) = self.hand_of_field(field, widget, form, &text, window) else {
            return;
        };
        let draft = FieldDraft {
            id: field.id,
            widget,
            page,
            area,
            form,
            original: text.clone(),
            blank_from: 0,
            is_blank: text.is_empty(),
            is_uncovered: text.is_empty(),
        };
        let is_empty = text.is_empty();
        let writer = self.begin_writing(Subject::Field(draft), &text, form, hand, window, cx);
        let label = self.name_of_field(field);
        writer.update(cx, |writer, cx| {
            writer.describe(label, "");
            writer.limit(longest);
            writer.cover(!is_empty);
            if at.is_none() {
                writer.select_all(cx);
            }
        });
        if let Some(at) = at {
            let writer = writer.clone();
            window.on_next_frame(move |_, cx| {
                writer.update(cx, |writer, cx| writer.put_caret_at(at, cx));
            });
        }
        if !is_empty {
            self.leave_blank(Some(field.id), cx);
        }
    }

    pub(super) fn leave_blank(&mut self, id: Option<FieldId>, cx: &mut Context<Self>) {
        if let Some(edits) = self.edits_mut() {
            edits.leave_blank(id);
        }
        let revision = self.edits().map_or(0, |edits| edits.revision());
        if let Some(super::writing::Writing {
            subject: Subject::Field(draft),
            ..
        }) = &mut self.desk.writing
        {
            draft.blank_from = revision;
        }
        self.order_display(cx);
    }

    pub(super) fn follow_drawn_fields(
        &mut self,
        is_drawn: impl Fn(usize) -> bool,
        cx: &mut Context<Self>,
    ) {
        let handed = self.edits().map_or(u64::MAX, |edits| edits.handed());
        if let Some(super::writing::Writing {
            subject: Subject::Field(draft),
            writer,
            ..
        }) = &mut self.desk.writing
            && draft.blank_from <= handed
            && !draft.is_blank
            && is_drawn(draft.page)
        {
            draft.is_blank = true;
            draft.is_uncovered = true;
            writer.update(cx, |writer, _| writer.cover(false));
        }
        self.desk
            .form
            .drying
            .retain(|drying| drying.revision > handed || !is_drawn(drying.page));
    }

    pub(super) fn field_writer_changed(
        &mut self,
        event: &WriterEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            WriterEvent::Changed => {
                self.keep_changes(cx);
                self.fit_field(window, cx);
            }
            WriterEvent::Finished | WriterEvent::Left => {
                self.finish_writing(window, cx);
                self.close_choices(cx);
                self.leave_field(window, cx);
            }
            WriterEvent::Next | WriterEvent::Previous => {
                self.step_field(*event == WriterEvent::Next, window, cx);
            }
            WriterEvent::UndoOutside => {
                self.finish_writing(window, cx);
                self.leave_field(window, cx);
                self.undo(cx);
            }
            WriterEvent::RedoOutside => {}
            WriterEvent::StepOutside { down } => {
                if let Some(field) = self.active_field().cloned()
                    && matches!(field.kind, FieldKind::DropDown { .. })
                {
                    let widget = self.desk.form.active.map_or(0, |(_, widget)| widget);
                    self.finish_writing(window, cx);
                    self.open_choices(&field, widget, true, window, cx);
                } else {
                    self.step_field(*down, window, cx);
                }
            }
        }
    }

    fn fit_field(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(writing) = &mut self.desk.writing else {
            return;
        };
        let Subject::Field(draft) = &mut writing.subject else {
            return;
        };
        draft.is_uncovered = true;
        let (id, widget, form) = (draft.id, draft.widget, draft.form);
        let writer = writing.writer.clone();
        writer.update(cx, |writer, _| writer.cover(false));
        let text = writer.read(cx).text().to_owned();
        let field = self.edits().and_then(|edits| edits.field(id)).cloned();
        if let Some(field) = field
            && let Some(hand) = self.hand_of_field(&field, widget, form, &text, window)
        {
            writer.update(cx, |writer, _| writer.set_hand(hand));
        }
        cx.notify();
    }

    pub(super) fn finish_field(
        &mut self,
        draft: &FieldDraft,
        text: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_unchanged = text == draft.original;
        let written = (!is_unchanged)
            .then(|| {
                let value = FieldValue::Text(text.to_owned());
                self.change(|changes| changes.fill(draft.id, value), cx)
            })
            .flatten();
        if written.is_none() {
            if !is_unchanged {
                self.say(self.texts.form_locked(), cx);
            }
            return !draft.original.is_empty();
        }
        self.notice_calculations(cx);
        true
    }

    pub(super) fn dry(&mut self, draft: &FieldDraft, writer: Entity<Writer>) {
        let Some(revision) = self.edits().map(|edits| edits.revision()) else {
            return;
        };
        self.desk.form.drying.push(Drying {
            writer,
            page: draft.page,
            area: draft.area,
            revision,
        });
    }

    pub(in crate::app) fn leave_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let was_active = self.desk.form.active.take().is_some();
        if was_active {
            self.close_choices(cx);
            self.focus.focus(window, cx);
            cx.notify();
        }
        was_active
    }

    fn stops_from(&self, page: usize, forward: bool) -> Vec<(FieldId, usize)> {
        let Some(edits) = self.edits() else {
            return Vec::new();
        };
        let mut stops: Vec<(FieldId, usize)> = Vec::new();
        for (id, widget) in edits.stops(page).iter().copied() {
            let Some(field) = edits.field(id).filter(|field| field.is_fillable()) else {
                continue;
            };
            if let FieldKind::RadioGroup { choices, .. } = &field.kind {
                let own = match &field.value {
                    FieldValue::Choices(chosen) => chosen
                        .first()
                        .and_then(|choice| choices.get(*choice)?.widgets.first().copied()),
                    FieldValue::Text(_) => None,
                };
                let is_main = own.map_or_else(
                    || !stops.iter().any(|(known, _)| *known == id),
                    |own| own == widget,
                );
                if !is_main {
                    continue;
                }
            }
            stops.push((id, widget));
        }
        if !forward {
            stops.reverse();
        }
        stops
    }

    pub(in crate::app) fn step_field(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(count) = self.edits().map(|edits| {
            if edits.fields().is_empty() {
                0
            } else {
                edits.page_count()
            }
        }) else {
            return false;
        };
        if count == 0 {
            return false;
        }
        let start = match self.desk.form.active {
            Some((id, widget)) => self.place_of(id, widget).map(|(page, _)| page),
            None => self
                .current_tab()
                .and_then(Tab::reader)
                .map(crate::session::Reader::page),
        };
        let start = start.unwrap_or_default();
        self.finish_writing(window, cx);
        self.close_choices(cx);
        let own = self.stops_from(start, forward);
        let after_active = self
            .desk
            .form
            .active
            .and_then(|active| own.iter().position(|stop| *stop == active))
            .map_or(0, |position| position + 1);
        let pages: Vec<usize> = if forward {
            (start + 1..count).collect()
        } else {
            (0..start).rev().collect()
        };
        let next = own.get(after_active).copied().or_else(|| {
            pages
                .into_iter()
                .find_map(|page| self.stops_from(page, forward).first().copied())
        });
        let Some((id, widget)) = next else {
            self.leave_field(window, cx);
            return false;
        };
        self.use_field(id, widget, None, window, cx);
        self.reveal_field(id, widget, cx);
        true
    }

    pub(super) fn reveal_field(&mut self, id: FieldId, widget: usize, cx: &mut Context<Self>) {
        if let Some((page, area)) = self.place_of(id, widget) {
            self.reveal(page, area, cx);
        }
    }

    pub(super) fn reveal(&mut self, page: usize, area: PageRect, cx: &mut Context<Self>) {
        self.stir(cx);
        self.with_reader(|reader| {
            let zoom = reader.viewport.target_zoom();
            let pixels = crate::arrangement::PIXELS_PER_POINT * zoom;
            let depth = reader.pages.top(page) * zoom + f64::from(area.top) * pixels;
            let frame = reader.viewport.frame();
            let goal = reader.viewport.goal();
            let top = depth + frame.top - goal.y;
            let bottom = top + f64::from(area.height()) * pixels;
            let shown = reader.view_rect(page, area);
            let is_beside = f64::from(shown.x) < 0.0 || f64::from(shown.x) > frame.width;
            let across = if is_beside {
                goal.x + f64::from(shown.x) - frame.width * FIELD_PLACE
            } else {
                goal.x
            };
            if top < FIELD_TOP || bottom > frame.height - FIELD_BOTTOM || is_beside {
                let down = depth + frame.top - frame.height * FIELD_PLACE;
                reader
                    .viewport
                    .scroll_to(Spot::new(across, down), &reader.pages);
            }
        });
        cx.notify();
    }

    pub(in crate::app) fn use_active_button(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((id, widget)) = self.desk.form.active else {
            return false;
        };
        let is_button = self.active_field().is_some_and(|field| {
            matches!(
                field.kind,
                FieldKind::CheckBox { .. } | FieldKind::RadioGroup { .. }
            )
        });
        if is_button {
            self.press_field(id, widget, cx);
        }
        is_button
    }

    pub(in crate::app) fn step_radio(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let Some((id, widget)) = self.desk.form.active else {
            return false;
        };
        let Some(field) = self.active_field() else {
            return false;
        };
        let FieldKind::RadioGroup { choices, .. } = &field.kind else {
            return false;
        };
        let widgets: Vec<usize> = choices
            .iter()
            .flat_map(|choice| choice.widgets.iter().copied())
            .collect();
        let count = widgets.len();
        let Some(own) = widgets.iter().position(|known| *known == widget) else {
            return false;
        };
        let next = widgets[(own + if forward { 1 } else { count - 1 }) % count];
        self.desk.form.active = Some((id, next));
        self.press_field(id, next, cx);
        true
    }

    pub(in crate::app) fn name_of_field(&self, field: &FormField) -> String {
        let name = field
            .label
            .clone()
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| field.name.clone());
        let name = if name.trim().is_empty() {
            self.texts.form_unnamed_field().to_owned()
        } else {
            name
        };
        if field.required {
            format!("{name}, {}", self.texts.form_required())
        } else {
            name
        }
    }

    fn open_choices(
        &mut self,
        field: &FormField,
        widget: usize,
        takes_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (options, allows_several) = match &field.kind {
            FieldKind::DropDown { options, .. } => (options, false),
            FieldKind::ListBox {
                options,
                allows_several,
            } => (options, *allows_several),
            _ => return,
        };
        let Some((page, area)) = self.place_of(field.id, widget) else {
            return;
        };
        if options.is_empty() {
            return;
        }
        let chosen = match &field.value {
            FieldValue::Choices(chosen) => chosen.clone(),
            FieldValue::Text(_) => Vec::new(),
        };
        let focus = cx.focus_handle();
        if takes_focus {
            focus.focus(window, cx);
        }
        let pointed = chosen.first().copied().unwrap_or_default();
        let mut scroller = Scroller::default();
        let height = f64::from(options.len() as f32 * CHOICE_HEIGHT);
        let view = f64::from((options.len() as f32).min(MOST_CHOICES) * CHOICE_HEIGHT);
        scroller.measure(height, view);
        scroller.jump_to(f64::from(pointed as f32 * CHOICE_HEIGHT) - view * 0.4);
        let mut share = Spring::share(0.0, 0.22);
        share.aim(1.0);
        self.desk.form.choices = Some(Choices {
            id: field.id,
            page,
            area,
            options: Rc::new(
                options
                    .iter()
                    .map(|option| SharedString::from(option.clone()))
                    .collect(),
            ),
            chosen,
            allows_several,
            pointed,
            typed: String::new(),
            scroller,
            focus,
            is_open: true,
            share,
        });
        cx.notify();
    }

    pub(super) fn close_choices(&mut self, cx: &mut Context<Self>) {
        if let Some(choices) = &mut self.desk.form.choices {
            choices.is_open = false;
            choices.share.aim(0.0);
            cx.notify();
        }
    }

    pub(super) fn choose_option(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(choices) = &mut self.desk.form.choices else {
            return;
        };
        choices.pointed = index;
        let id = choices.id;
        if choices.allows_several {
            match choices.chosen.iter().position(|chosen| *chosen == index) {
                Some(position) => {
                    choices.chosen.remove(position);
                }
                None => choices.chosen.push(index),
            }
        } else {
            choices.chosen = vec![index];
        }
        let (chosen, stays) = (choices.chosen.clone(), choices.allows_several);
        if self.is_writing() {
            self.desk.writing = None;
            self.leave_blank(None, cx);
        }
        self.change(|changes| changes.fill(id, FieldValue::Choices(chosen)), cx);
        self.notice_calculations(cx);
        if !stays {
            self.close_choices(cx);
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    fn point_at_option(&mut self, index: usize, follows: bool, cx: &mut Context<Self>) {
        let Some(choices) = &mut self.desk.form.choices else {
            return;
        };
        choices.pointed = index.min(choices.options.len().saturating_sub(1));
        if follows {
            let top = f64::from(choices.pointed as f32 * CHOICE_HEIGHT);
            let bottom = top + f64::from(CHOICE_HEIGHT);
            if !choices.scroller.shows(top, bottom) {
                let goal = if top < choices.scroller.position() {
                    top
                } else {
                    bottom - choices.scroller.view()
                };
                choices.scroller.scroll_to(goal);
            }
        }
        cx.notify();
    }

    fn step_option(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(choices) = &self.desk.form.choices else {
            return;
        };
        let count = choices.options.len();
        let next = (choices.pointed + if down { 1 } else { count - 1 }) % count;
        self.point_at_option(next, true, cx);
    }

    fn type_in_choices(&mut self, letters: &str, cx: &mut Context<Self>) {
        let Some(choices) = &mut self.desk.form.choices else {
            return;
        };
        choices.typed.push_str(&letters.to_lowercase());
        let starts_with = |typed: &str| {
            choices
                .options
                .iter()
                .position(|option| option.to_lowercase().starts_with(typed))
        };
        let found = starts_with(&choices.typed).or_else(|| {
            let last = letters.to_lowercase();
            starts_with(&last)
        });
        if found.is_none() {
            choices.typed.clear();
        }
        if let Some(found) = found {
            self.point_at_option(found, true, cx);
        }
    }

    pub(super) fn settle_form(&mut self, beat: Beat, now: std::time::Instant) -> bool {
        let active = self
            .desk
            .form
            .active
            .and_then(|(id, widget)| self.place_of(id, widget));
        let has_fields = self
            .edits()
            .is_some_and(|edits| edits.is_ready() && !edits.fields().is_empty());
        let form = &mut self.desk.form;
        if let Some((page, area)) = active {
            form.aim_ring(page, area);
        }
        form.ring_share
            .aim(if active.is_some() { 1.0 } else { 0.0 });
        form.tint.aim(if has_fields { 1.0 } else { 0.0 });
        let mut moving = form.ring_share.advance(beat.for_fading());
        moving |= form.tint.advance(beat.for_fading());
        for edge in &mut form.ring {
            moving |= edge.advance(beat);
        }
        if let Some(choices) = &mut form.choices {
            moving |= choices.share.advance(beat.for_fading());
            moving |= choices.scroller.advance(beat, now);
            if !choices.is_open && !choices.share.is_moving() {
                form.choices = None;
            }
        }
        moving
    }

    pub(super) fn tints_on(&self, page: usize) -> Vec<FieldTint> {
        let share = self.desk.form.tint.value();
        let Some(edits) = self.edits().filter(|_| share > 0.0) else {
            return Vec::new();
        };
        let hovered = self.desk.form.hovered;
        edits
            .stops(page)
            .iter()
            .filter_map(|(id, widget)| {
                let field = edits.field(*id)?;
                let area = field.widgets.get(*widget)?.area;
                field.is_fillable().then(|| FieldTint {
                    area,
                    strength: share
                        * if hovered == Some((*id, *widget)) {
                            TINT_UNDER_POINTER
                        } else {
                            TINT
                        },
                })
            })
            .collect()
    }

    pub(super) fn ring_on(&self, page: usize) -> Option<(PageRect, f32)> {
        let form = &self.desk.form;
        let share = form.ring_share.value();
        (form.ring_page == page && share > 0.01).then(|| {
            let [left, top, right, bottom] = [0, 1, 2, 3].map(|edge| form.ring[edge].value());
            (
                PageRect {
                    left,
                    top,
                    right,
                    bottom,
                },
                share,
            )
        })
    }

    pub(in crate::app) fn field_on_page(
        &mut self,
        side: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut elements = Vec::new();
        let dried: Vec<_> = self
            .desk
            .form
            .drying
            .iter()
            .map(|drying| (drying.writer.clone(), drying.page, drying.area))
            .collect();
        for (writer, page, area) in dried {
            if let Some(mut rect) = self.window_rect(page, area) {
                rect.x -= side;
                elements.push(place(rect).child(writer).into_any_element());
            }
        }
        let Some(writing) = &self.desk.writing else {
            return elements;
        };
        let Subject::Field(draft) = &writing.subject else {
            return elements;
        };
        let (draft, writer) = (draft.clone(), writing.writer.clone());
        let covers = draft.is_uncovered && !draft.is_blank;
        let text = writer.read(cx).text().to_owned();
        let field = self
            .edits()
            .and_then(|edits| edits.field(draft.id))
            .cloned();
        if let Some(field) = field
            && let Some(hand) = self.hand_of_field(&field, draft.widget, draft.form, &text, window)
            && writer.read(cx).hand() != hand
        {
            writer.update(cx, |writer, _| writer.set_hand(hand));
        }
        if let Some(mut rect) = self.window_rect(draft.page, draft.area) {
            rect.x -= side;
            let paper = on_page(recto_edit::Color::WHITE, self.has_dark_pages());
            elements.push(
                place(rect)
                    .occlude()
                    .child(drawing(move |bounds, window, _| {
                        if covers {
                            window.paint_quad(fill(bounds.dilate(px(-1.5)), paper));
                        }
                    }))
                    .child(writer)
                    .into_any_element(),
            );
        }
        elements
    }

    pub(in crate::app) fn spoken_fields(
        &self,
        page: usize,
        side: f32,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(edits) = self.edits() else {
            return Vec::new();
        };
        edits
            .stops(page)
            .iter()
            .filter_map(|(id, widget)| {
                let (id, widget) = (*id, *widget);
                let field = edits.field(id)?;
                let mut rect = self.window_rect(page, field.widgets.get(widget)?.area)?;
                rect.x -= side;
                let element = place(rect)
                    .id(SharedString::from(format!("field {id:?} {widget}")))
                    .aria_label(self.name_of_field(field));
                let is_on = is_shown_as_chosen(field, widget);
                let toggled = if is_on { Toggled::True } else { Toggled::False };
                let element = match &field.kind {
                    FieldKind::Text(options) if options.multiline => element
                        .role(Role::MultilineTextInput)
                        .aria_value(field.display_text()),
                    FieldKind::Text(_) => element
                        .role(Role::TextInput)
                        .aria_value(field.display_text()),
                    FieldKind::CheckBox { .. } => {
                        element.role(Role::CheckBox).aria_toggled(toggled)
                    }
                    FieldKind::RadioGroup { .. } => {
                        element.role(Role::RadioButton).aria_toggled(toggled)
                    }
                    FieldKind::DropDown { .. } => element
                        .role(Role::ComboBox)
                        .aria_value(field.display_text()),
                    FieldKind::ListBox { .. } => {
                        element.role(Role::ListBox).aria_value(field.display_text())
                    }
                    FieldKind::PushButton | FieldKind::Signature { .. } => {
                        element.role(Role::Button)
                    }
                };
                Some(
                    element
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.use_field(id, widget, None, window, cx);
                            app.use_active_button(cx);
                        }))
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn choices_place(&self, scene: &Scene, window: &Window) -> Option<(Rect, bool)> {
        let choices = self.desk.form.choices.as_ref()?;
        let anchor = self.window_rect(choices.page, choices.area)?;
        let widest = choices
            .options
            .iter()
            .take(200)
            .map(|option| Lettering::shape(option.clone(), Face::PLAIN, window).width())
            .fold(0.0, f32::max);
        let width = (widest + CHOICE_TEXT + CHOICE_PADDING * 2.0 + 14.0)
            .max(anchor.width)
            .clamp(NARROWEST_CHOICES, WIDEST_CHOICES);
        let rows = (choices.options.len() as f32).min(MOST_CHOICES);
        let height = rows * CHOICE_HEIGHT + CHOICE_PADDING * 2.0;
        let left = anchor
            .x
            .clamp(EDGE, (scene.room.width - width - EDGE).max(EDGE));
        let below = anchor.bottom() + CHOICES_AWAY;
        let fits_below = below + height + EDGE <= scene.room.height;
        let top = if fits_below {
            below
        } else {
            (anchor.y - CHOICES_AWAY - height).max(EDGE)
        };
        Some((Rect::new(left, top, width, height), fits_below))
    }

    pub(super) fn glass_of_choices(&self, scene: &Scene, window: &Window) -> Option<Rect> {
        self.choices_place(scene, window).map(|(place, _)| place)
    }

    pub(super) fn choices(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (goal, is_below) = self.choices_place(scene, window)?;
        let choices = self.desk.form.choices.as_ref()?;
        let share = choices.share.value();
        let palette = scene.palette;
        let live = choices.is_open;
        let drift = if self.still {
            0.0
        } else {
            (1.0 - share) * if is_below { -6.0 } else { 6.0 }
        };
        let bounds = snapped(
            Rect {
                y: goal.y + drift,
                ..goal
            },
            window,
        );
        let position = choices.scroller.position() as f32;
        let first = (position / CHOICE_HEIGHT).floor().max(0.0) as usize;
        let count = MOST_CHOICES.ceil() as usize + 1;
        let mut rows = Vec::new();
        let inner_width = goal.width - CHOICE_PADDING * 2.0;
        for (index, option) in choices.options.iter().enumerate().skip(first).take(count) {
            let is_pointed = choices.pointed == index;
            let is_chosen = choices.chosen.contains(&index);
            let text = Lettering::shape(option.clone(), Face::PLAIN, window);
            let row = Rect::new(
                0.0,
                index as f32 * CHOICE_HEIGHT - position,
                inner_width,
                CHOICE_HEIGHT,
            );
            let element = place(row)
                .id(("choice", index))
                .debug_selector(move || format!("{:?}", Control::Edit(EditControl::Choice(index))))
                .child(drawing(move |bounds, window, _| {
                    if is_pointed {
                        window.paint_quad(
                            fill(bounds, palette.accent_fill).corner_radii(px(CHOICE_RADIUS)),
                        );
                    }
                    let ink = if is_pointed {
                        palette.on_accent
                    } else {
                        blend(palette.ink, palette.ink, 0.0)
                    };
                    let middle = bounds.center().y;
                    if is_chosen {
                        Stamp {
                            scale: 0.72,
                            ..Stamp::new(Icon::Check, ink)
                        }
                        .paint(point(bounds.left() + px(CHOICE_TEXT / 2.0), middle), window);
                    }
                    let room = bounds.size.width.as_f32() - CHOICE_TEXT - 8.0;
                    let ink = Ink::new(ink);
                    let ink = if text.width() > room {
                        ink.fading(room, 18.0)
                    } else {
                        ink
                    };
                    text.paint(bounds.left() + px(CHOICE_TEXT), middle, ink, window);
                }))
                .role(Role::ListBoxOption)
                .aria_label(option.clone())
                .aria_selected(is_chosen);
            rows.push(if live {
                element
                    .on_mouse_move(cx.listener(move |app, _, _, cx| {
                        app.point_at_option(index, false, cx);
                    }))
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.choose_option(index, window, cx);
                    }))
                    .into_any_element()
            } else {
                element.into_any_element()
            });
        }
        let opacity = unit(share * 1.4);
        let surface = Surface::round(
            CHOICES_RADIUS,
            denser(self.preferences.frost, CHOICES_FROST),
        )
        .appearing(opacity);
        let focus = choices.focus.clone();
        let mut element = place(bounds)
            .id("choices")
            .opacity(opacity)
            .occlude()
            .child(glass(&self.desk.panes.choices, surface, backdrop, palette))
            .child(
                place(Rect::new(
                    CHOICE_PADDING,
                    CHOICE_PADDING,
                    inner_width,
                    goal.height - CHOICE_PADDING * 2.0,
                ))
                .overflow_hidden()
                .children(rows),
            );
        if live {
            element = element
                .role(Role::ListBox)
                .aria_label(self.texts.form_choose())
                .key_context(CHOICES)
                .track_focus(&focus)
                .on_scroll(cx.listener(|app, event: &gpui::ScrollEvent, _, cx| {
                    let now = cx.background_executor().now();
                    if let Some(choices) = &mut app.desk.form.choices {
                        match event.delta {
                            ScrollDelta::Pixels(distance) => choices
                                .scroller
                                .drag_by(-f64::from(distance.y.as_f32()), now),
                            ScrollDelta::Lines(lines) => {
                                choices.scroller.roll_by(-f64::from(lines.y * LINE));
                            }
                        }
                    }
                    cx.notify();
                }))
                .on_action(cx.listener(|app, _: &MenuDown, _, cx| app.step_option(true, cx)))
                .on_action(cx.listener(|app, _: &MenuUp, _, cx| app.step_option(false, cx)))
                .on_key_down(cx.listener(|app, event: &gpui::KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    let typed = event.keystroke.key_char.clone().filter(|typed| {
                        !typed.trim().is_empty() && !event.keystroke.modifiers.control
                    });
                    match key {
                        "enter" | "space" => {
                            let pointed = app.desk.form.choices.as_ref().map(|c| c.pointed);
                            if let Some(pointed) = pointed {
                                app.choose_option(pointed, window, cx);
                            }
                        }
                        "escape" => {
                            app.close_choices(cx);
                            app.focus.focus(window, cx);
                        }
                        _ => match typed {
                            Some(typed) => app.type_in_choices(&typed, cx),
                            None => return,
                        },
                    }
                    cx.stop_propagation();
                }))
                .on_mouse_down_out(cx.listener(|app, _, _, cx| app.close_choices(cx)));
        }
        Some(element.into_any_element())
    }

    pub(in crate::app) fn missing_fields(&self) -> Vec<FieldId> {
        let fields = self.edits().map(|edits| edits.fields()).unwrap_or_default();
        fields
            .iter()
            .filter(|field| field.required && field.is_fillable() && field.value.is_empty())
            .map(|field| field.id)
            .collect()
    }
}

fn is_shown_as_chosen(field: &FormField, widget: usize) -> bool {
    let (FieldKind::CheckBox { choices } | FieldKind::RadioGroup { choices, .. }) = &field.kind
    else {
        return false;
    };
    let FieldValue::Choices(chosen) = &field.value else {
        return false;
    };
    chosen
        .iter()
        .filter_map(|choice| choices.get(*choice))
        .any(|choice| choice.widgets.contains(&widget))
}

fn describe_value(field: &FormField) -> String {
    match (&field.kind, &field.value) {
        (
            FieldKind::CheckBox { choices } | FieldKind::RadioGroup { choices, .. },
            FieldValue::Choices(chosen),
        ) => chosen
            .iter()
            .filter_map(|index| choices.get(*index))
            .map(|choice| choice.label.clone())
            .collect::<Vec<_>>()
            .join(", "),
        _ => field.display_text(),
    }
}

pub(super) fn paint_field_ring(
    bounds: Bounds<Pixels>,
    share: f32,
    palette: &crate::theme::Palette,
    window: &mut Window,
) {
    let ring = bounds.dilate(px(RING_AWAY + (1.0 - share) * 3.0));
    window.paint_quad(quad(
        ring,
        Corners::all(px(RING_RADIUS)),
        transparent_black(),
        px(RING_WIDTH),
        faded(palette.accent, share),
        BorderStyle::Solid,
    ));
}
