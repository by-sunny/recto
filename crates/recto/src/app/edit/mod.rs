pub(super) mod bar;
pub(super) mod display;
pub(super) mod early;
pub(super) mod finding;
pub(super) mod forms;
pub mod keys;
pub(super) mod list;
pub(super) mod marking;
pub(super) mod messages;
pub(super) mod objects;
pub(super) mod overlay;
pub(super) mod recovering;
pub(super) mod saving;
pub(super) mod signing;
pub(super) mod watching;
pub(super) mod writing;

use super::frame::Scene;
use super::pages::PageSheet;
use super::{Recto, Tab};
use crate::chrome::{Mode, Rect, Shade, Tool};
use crate::glass::{Backdrop, Pane};
use crate::keeper::Keeper;
use crate::markup::beads::EditControl;
use crate::markup::inks::Inkwell;
use crate::markup::pen::Thickness;
use crate::markup::pens::{Letters, Pens};
use crate::markup::sweep::Sweep;
use crate::markup::tracing::Stamps;
use crate::motion::{Beat, Spring};
use crate::recovery::Rescued;
use crate::signatures::Kept;
use bar::{Bar, Tray, beads_of_tool};
use early::Early;
use forms::FormDesk;
use gpui::{AnyElement, Context, CursorStyle, MouseDownEvent, Pixels, Point, Task, Window};
use list::ListView;
use marking::{InkRun, LiveStroke};
use messages::{Message, Question};
use objects::{Moving, Picked, REACH, Resizing};
use recovering::Safety;
use recto_document::PagePoint;
use recto_edit::{AnnotationContent, ChangeKind, Color, FieldId, MarkupStyle};
use signing::Signing;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use writing::{Card, Writing};

pub(in crate::app) const UNSAVED_ROOM: f32 = 13.0;
pub(in crate::app) const UNSAVED_DOT: f32 = 2.75;
const DOT_RESPONSE: f32 = 0.35;
const CLICK_TRAVEL: f32 = 4.0;
const WIDE_ENOUGH_FOR_A_BOX: f32 = 24.0;

#[derive(Debug, Clone)]
pub(super) struct Placing {
    page: usize,
    from: PagePoint,
    start: Point<Pixels>,
    at: PagePoint,
    travelled: bool,
}

#[derive(Debug)]
pub(super) enum Act {
    Stroke(LiveStroke),
    Move(Moving),
    Resize(Resizing),
    Place(Placing),
    Field {
        id: FieldId,
        widget: usize,
        start: Point<Pixels>,
    },
}

#[derive(Default)]
pub(super) struct DeskPanes {
    pub tray: Rc<RefCell<Pane>>,
    pub bar: Rc<RefCell<Pane>>,
    pub choices: Rc<RefCell<Pane>>,
    pub message: Rc<RefCell<Pane>>,
    pub question: Rc<RefCell<Pane>>,
    pub signing: Rc<RefCell<Pane>>,
}

pub(super) struct Desk {
    pub shades: [Shade; Tool::ALL.len()],
    pub line: MarkupStyle,
    pub thickness: Thickness,
    pub letters: Letters,
    pub inkwell: Spring,
    pub act: Option<Act>,
    early: Option<Early>,
    pub marking: Option<Sweep>,
    pub ink_run: Option<InkRun>,
    pub picked: Option<Picked>,
    pub writing: Option<Writing>,
    pub card: Option<Card>,
    pub tray: Tray,
    pub bar: Bar,
    pub form: FormDesk,
    pub list: ListView,
    pub message: Option<Message>,
    pub question: Option<Question>,
    pub signing: Option<Signing>,
    pub signatures: Vec<Kept>,
    pub signature: Option<usize>,
    pub signature_folder: Option<PathBuf>,
    pub has_read_signatures: bool,
    pub safety: Safety,
    pub keeping: Option<Task<()>>,
    pub rescued: Vec<(super::TabId, Rescued)>,
    unsaved: Vec<(super::TabId, Spring)>,
    pub stamps: Rc<RefCell<Stamps>>,
    pub panes: DeskPanes,
    pub undo_flow: Spring,
    pub over_object: bool,
}

impl Desk {
    pub fn with(pens: Pens) -> Self {
        Self {
            shades: pens.shades,
            line: pens.line,
            thickness: pens.thickness,
            letters: pens.letters,
            inkwell: Spring::share(0.0, 0.26),
            act: None,
            early: None,
            marking: None,
            ink_run: None,
            picked: None,
            writing: None,
            card: None,
            tray: Tray::default(),
            bar: Bar::default(),
            form: FormDesk::default(),
            list: ListView::default(),
            message: None,
            question: None,
            signing: None,
            signatures: Vec::new(),
            signature: None,
            signature_folder: None,
            has_read_signatures: false,
            safety: Safety::default(),
            keeping: None,
            rescued: Vec::new(),
            unsaved: Vec::new(),
            stamps: Rc::default(),
            panes: DeskPanes::default(),
            undo_flow: Spring::share(1.0, 0.42),
            over_object: false,
        }
    }

    pub fn shade_of(&self, tool: Tool) -> Shade {
        self.shades[tool as usize]
    }

    pub fn color_of(&self, tool: Tool) -> Color {
        Inkwell::of_tool(tool).color(self.shade_of(tool))
    }

    pub fn style_of(&self, tool: Tool) -> MarkupStyle {
        if tool == Tool::Highlight {
            MarkupStyle::Highlight
        } else {
            self.line
        }
    }
}

impl Recto {
    pub(super) fn pick_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_marking();
        self.finish_writing(window, cx);
        self.let_go(cx);
        self.leave_field(window, cx);
        let was_same = self.tool == tool;
        self.tool = tool;
        self.desk.ink_run = None;
        if tool == Tool::Signature {
            if was_same && self.desk.tray.is_open {
                self.close_tray(cx);
            } else {
                self.close_tray(cx);
                self.begin_signature_tool(window, cx);
            }
        } else {
            let has_options = !beads_of_tool(tool, 0).is_empty();
            self.desk.tray.toggle(tool, has_options);
        }
        cx.notify();
    }

    pub(super) fn pick_shade(&mut self, shade: Shade, window: &Window, cx: &mut Context<Self>) {
        self.desk.ink_run = None;
        if self.has_object_to_color() {
            self.recolor_object(shade, window, cx);
        } else {
            self.choose_shade(self.tool, shade, cx);
        }
        cx.notify();
    }

    fn has_object_to_color(&self) -> bool {
        self.is_writing_text()
            || self.picked_annotation().is_some_and(|annotation| {
                !matches!(annotation.content, AnnotationContent::Picture { .. })
            })
    }

    pub(super) fn shade_in_use(&self) -> Shade {
        self.chosen_shade()
            .filter(|_| self.has_object_to_color())
            .unwrap_or_else(|| self.desk.shade_of(self.tool))
    }

    pub(super) fn choose_shade(&mut self, tool: Tool, shade: Shade, cx: &mut Context<Self>) {
        self.desk.shades[tool as usize] = shade;
        Keeper::change(cx, |known| known.pens.shades[tool as usize] = shade);
    }

    pub(super) fn choose_line(&mut self, line: MarkupStyle, cx: &mut Context<Self>) {
        self.desk.line = line;
        Keeper::change(cx, |known| known.pens.line = line);
    }

    pub(super) fn choose_thickness(&mut self, thickness: Thickness, cx: &mut Context<Self>) {
        self.desk.thickness = thickness;
        self.desk.ink_run = None;
        Keeper::change(cx, |known| known.pens.thickness = thickness);
    }

    pub(super) fn choose_letters(&mut self, letters: Letters, cx: &mut Context<Self>) {
        self.desk.letters = letters;
        Keeper::change(cx, |known| known.pens.letters = letters);
    }

    pub(super) fn highlight_selection(&mut self, shade: Shade, cx: &mut Context<Self>) {
        self.choose_shade(Tool::Highlight, shade, cx);
        self.mark_selection_with(MarkupStyle::Highlight, cx);
    }

    pub(super) fn mark_selection_with(&mut self, style: MarkupStyle, cx: &mut Context<Self>) {
        self.hide_selection_bar(cx);
        let tool = if style == MarkupStyle::Highlight {
            Tool::Highlight
        } else {
            Tool::Underline
        };
        self.mark_selected_text(style, self.desk.color_of(tool), None, cx);
    }

    pub(super) fn press_edit(
        &mut self,
        control: EditControl,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match control {
            EditControl::Tray(bead) => self.press_bead(bead, true, window, cx),
            EditControl::Bar(bead) => self.press_bead(bead, false, window, cx),
            EditControl::MarkSelection(style) => self.mark_selection_with(style, cx),
            EditControl::Answer(index) => self.answer(index, window, cx),
            EditControl::Strip => self.act_on_message(window, cx),
            EditControl::CloseStrip => self.close_message(cx),
            EditControl::Field(id, widget) => self.use_field(id, widget, None, window, cx),
            EditControl::Choice(index) => self.choose_option(index, window, cx),
            EditControl::Annotation(id) => self.show_listed(id, window, cx),
            EditControl::ShowAnnotations => self.show_annotations(cx),
            EditControl::SignatureWay(index) => self.choose_way(index, window, cx),
            EditControl::ClearSignature => self.clear_signature(window, cx),
            EditControl::ChooseSignaturePicture => self.choose_signature_picture(window, cx),
            EditControl::RememberSignature => self.toggle_remembering(cx),
            EditControl::PlaceSignature => self.accept_signature(window, cx),
            EditControl::CancelSignature => self.close_signing(window, cx),
            EditControl::ForgetSignature(index) => self.forget_signature(index, cx),
        }
    }

    fn page_under(&self, position: Point<Pixels>) -> Option<(usize, PagePoint, bool)> {
        let reader = self.current_tab().and_then(Tab::reader)?;
        let (page, point) = reader.place_at(self.view_spot(position));
        Some((page, point, reader.is_on_page(page, point)))
    }

    pub(super) fn press_tool(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.finish_writing(window, cx);
        self.close_tray(cx);
        self.close_choices(cx);
        self.leave_field(window, cx);
        let Some((page, point, is_on_page)) =
            self.page_under(event.position).filter(|_| self.can_edit())
        else {
            if self.mode == Mode::Markup {
                self.may_edit(cx);
            }
            return false;
        };
        if let Some(grip) = self.grip_at(event.position)
            && let Some(original) = self.desk.picked_content().cloned()
        {
            self.desk.act = Some(Act::Resize(Resizing { grip, original }));
            cx.notify();
            return true;
        }
        let tool = (self.mode == Mode::Markup).then_some(self.tool);
        let reach = REACH / self.per_point().max(0.01);
        let places = matches!(tool, Some(Tool::Text | Tool::Note | Tool::Signature));
        let moving = |was_picked| {
            Act::Move(Moving {
                start: event.position,
                from: point,
                travelled: false,
                was_picked,
            })
        };
        if self.is_on_picked(page, point, reach) {
            self.desk.act = Some(moving(true));
            cx.notify();
            return true;
        }
        let hit = self
            .edits()
            .filter(|_| tool != Some(Tool::Draw))
            .and_then(|edits| edits.annotation_at(page, point, reach))
            .filter(|hit| {
                places
                    && hit.abilities.can_move
                    && !matches!(hit.content, AnnotationContent::Markup { .. })
            });
        let left_signature = tool == Some(Tool::Signature) && self.desk.picked.is_some();
        self.let_go(cx);
        if let Some(hit) = hit {
            self.pick(hit.id, cx);
            self.desk.act = Some(moving(false));
            cx.notify();
            return true;
        }
        if self.fields_take_pointer()
            && let Some((id, widget)) = self.field_under(page, point)
        {
            let writes = self
                .edits()
                .and_then(|edits| edits.field(id))
                .is_some_and(|field| {
                    matches!(field.kind, recto_edit::FieldKind::Text(_)) && field.is_fillable()
                });
            if writes {
                self.use_field(id, widget, Some(event.position), window, cx);
            } else {
                self.desk.act = Some(Act::Field {
                    id,
                    widget,
                    start: event.position,
                });
            }
            cx.notify();
            return true;
        }
        if left_signature {
            cx.notify();
            return true;
        }
        match tool {
            Some(Tool::Draw) => {
                if is_on_page {
                    self.hint_before_editing(ChangeKind::Annotations, cx);
                    self.begin_stroke(page, point);
                }
            }
            Some(Tool::Text | Tool::Note | Tool::Signature) => {
                if is_on_page {
                    self.hint_before_editing(ChangeKind::Annotations, cx);
                    self.desk.act = Some(Act::Place(Placing {
                        page,
                        from: point,
                        start: event.position,
                        at: point,
                        travelled: false,
                    }));
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(super) fn drag_tool(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(mut act) = self.desk.act.take() else {
            return false;
        };
        let view = self.view_spot(position);
        let on_page = |app: &Self, page: usize| {
            app.current_tab()
                .and_then(Tab::reader)
                .map(|reader| reader.place_on_page(page, view))
        };
        match &mut act {
            Act::Stroke(stroke) => self.extend_stroke(stroke, view),
            Act::Move(moving) => {
                let page = self.desk.picked.as_ref().map(|picked| picked.page);
                if let Some(point) = page.and_then(|page| on_page(self, page)) {
                    self.drag_object(moving, position, point);
                }
            }
            Act::Resize(resizing) => {
                let page = self.desk.picked.as_ref().map(|picked| picked.page);
                if let Some(point) = page.and_then(|page| on_page(self, page)) {
                    self.drag_grip(resizing, point);
                }
            }
            Act::Place(placing) => {
                let distance = position - placing.start;
                let far = distance.x.as_f32().hypot(distance.y.as_f32()) > CLICK_TRAVEL;
                placing.travelled |= far;
                if let Some(point) = on_page(self, placing.page) {
                    placing.at = point;
                }
            }
            Act::Field { .. } => {}
        }
        self.desk.act = Some(act);
        cx.notify();
        true
    }

    pub(super) fn release_tool(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.drag_tool(position, cx);
        let Some(act) = self.desk.act.take() else {
            return false;
        };
        match act {
            Act::Stroke(stroke) => self.finish_stroke(&stroke, cx),
            Act::Move(moving) => {
                self.drop_object(&moving, window, cx);
                if !moving.travelled && !moving.was_picked {
                    self.open_note_of_picked(window, cx);
                }
            }
            Act::Resize(_) => self.drop_grip(cx),
            Act::Place(placing) => self.finish_placing(&placing, window, cx),
            Act::Field { id, widget, start } => {
                let distance = position - start;
                if distance.x.as_f32().hypot(distance.y.as_f32()) < CLICK_TRAVEL * 2.0 {
                    self.use_field(id, widget, Some(position), window, cx);
                }
            }
        }
        cx.notify();
        true
    }

    fn box_being_drawn(&self, placing: &Placing, page: usize) -> Option<overlay::Outline> {
        let is_box = placing.travelled && placing.page == page && self.tool == Tool::Text;
        is_box.then(|| overlay::Outline::Box {
            area: recto_document::PageRect::from_corners(placing.from, placing.at),
        })
    }

    fn finish_placing(&mut self, placing: &Placing, window: &mut Window, cx: &mut Context<Self>) {
        let page = placing.page;
        match self.tool {
            Tool::Text => {
                let width = (placing.at.x - placing.from.x).abs();
                let is_box = placing.travelled && width > WIDE_ENOUGH_FOR_A_BOX;
                let at = if is_box {
                    PagePoint {
                        x: placing.from.x.min(placing.at.x),
                        y: placing.from.y.min(placing.at.y),
                    }
                } else {
                    placing.from
                };
                self.begin_text(page, at, is_box.then_some(width), window, cx);
            }
            Tool::Note => self.begin_note(page, placing.at, window, cx),
            Tool::Signature => {
                let is_placed = self.place_signature(page, placing.at, cx);
                if !is_placed {
                    self.open_signing(window, cx);
                }
            }
            _ => {}
        }
    }

    fn open_note_of_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opens = self.picked_annotation().is_some_and(|annotation| {
            matches!(annotation.content, AnnotationContent::Note { .. })
                || (!annotation.comment.is_empty()
                    && !matches!(annotation.content, AnnotationContent::Text(_)))
        });
        if opens {
            self.open_picked(window, cx);
        }
    }

    pub(super) fn pick_at(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let reach = REACH / self.per_point().max(0.01);
        let hit = self
            .page_under(position)
            .filter(|_| self.can_edit())
            .and_then(|(page, point, _)| self.edits()?.annotation_at(page, point, reach));
        let Some(hit) = hit else {
            return false;
        };
        self.with_reader(|reader| reader.selection = None);
        self.pick(hit.id, cx);
        self.open_note_of_picked(window, cx);
        true
    }

    pub(super) fn look_under_tool(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((page, point, _)) = self.page_under(position) else {
            return;
        };
        let field = self
            .fields_take_pointer()
            .then(|| self.field_under(page, point))
            .flatten();
        let reach = REACH / self.per_point().max(0.01);
        let draws = self.mode == Mode::Markup && self.tool == Tool::Draw;
        let over = !draws
            && self
                .edits()
                .is_some_and(|edits| edits.annotation_at(page, point, reach).is_some());
        let over = over || self.is_on_picked(page, point, reach);
        if self.desk.form.hovered != field || self.desk.over_object != over {
            self.desk.form.hovered = field;
            self.desk.over_object = over;
            cx.notify();
        }
    }

    pub(super) fn cursor_on_page(&self) -> CursorStyle {
        match &self.desk.act {
            Some(Act::Move(moving)) if moving.travelled => return CursorStyle::ClosedHand,
            Some(Act::Stroke(_) | Act::Place(_)) => return CursorStyle::Crosshair,
            _ => {}
        }
        let tool = (self.mode == Mode::Markup && self.can_edit()).then_some(self.tool);
        if tool == Some(Tool::Draw) && !self.desk.over_object {
            return CursorStyle::Crosshair;
        }
        if let Some(cursor) = self.cursor_of_field() {
            return cursor;
        }
        if self.desk.over_object {
            return if self.desk.picked.is_some() {
                CursorStyle::OpenHand
            } else {
                CursorStyle::PointingHand
            };
        }
        match tool {
            Some(Tool::Text) => CursorStyle::IBeam,
            Some(Tool::Note | Tool::Signature | Tool::Draw) => CursorStyle::Crosshair,
            _ => self.under.cursor(),
        }
    }

    pub(super) fn follow_drawn_pages(&mut self, sheets: &[PageSheet], cx: &mut Context<Self>) {
        let is_settled = |sheet: &PageSheet| sheet.complete || sheet.failure.is_some();
        if let Some(id) = self.current
            && !sheets.is_empty()
            && sheets.iter().all(is_settled)
        {
            self.prepare_edits(id, cx);
            self.begin_recognizing(id, cx);
        }
        let is_drawn = |page: usize| {
            sheets
                .iter()
                .find(|sheet| sheet.page == page)
                .is_none_or(|sheet| sheet.complete)
        };
        if let Some(edits) = self.edits_mut() {
            edits.release(is_drawn);
        }
        self.follow_drawn_fields(is_drawn, cx);
    }

    pub(super) fn settle_desk(
        &mut self,
        beat: Beat,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let now = cx.background_executor().now();
        self.answer_early(window, cx);
        let mut moving = self.settle_edits(beat);
        moving |= self.settle_rows(beat, window);
        moving |= self.settle_card(beat);
        moving |= self.settle_form(beat, now);
        moving |= self.settle_messages(beat);
        moving |= self.settle_signing(beat);
        moving |= self.settle_printing(beat, window, cx);
        moving |= self.desk.undo_flow.advance(beat);
        moving |= self.settle_unsaved(beat);
        let panel_is_gone = self.desk.signing.as_ref().is_none_or(Signing::is_gone);
        if let Some(picked) = &mut self.desk.picked {
            if panel_is_gone {
                moving |= picked.drawn.advance(beat);
            } else {
                moving |= picked.drawn.is_moving();
            }
            if !picked.drawn.is_moving() {
                moving |= picked.share.advance(beat.for_fading());
            }
        }
        if !self.desk.rescued.is_empty() {
            self.forget_rescued_folders(cx);
        }
        moving
    }

    pub(super) fn desk_glass(&self, scene: &Scene, window: &Window) -> Vec<Rect> {
        let mut places = self.glass_of_rows(scene);
        places.extend(self.glass_of_choices(scene, window));
        places.extend(self.glass_of_messages(scene));
        places.extend(self.glass_of_signing(scene));
        places.extend(self.glass_of_printing(scene));
        places
    }

    pub(super) fn dialogs(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        [
            self.signing_panel(scene, backdrop, window, cx),
            self.print_card(scene, backdrop, window, cx),
            self.question_element(scene, backdrop, window, cx),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub(super) fn desk_elements(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        [
            self.note_card(scene, window, cx),
            self.object_bar(scene, backdrop, window, cx),
            self.choices(scene, backdrop, window, cx),
            self.tray(scene, backdrop, window, cx),
            self.message_element(scene, backdrop, window, cx),
            self.print_strip(scene, backdrop, window, cx),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub(super) fn drop_everything_picked(&mut self) {
        self.desk.act = None;
        self.desk.early = None;
        self.desk.marking = None;
        self.desk.ink_run = None;
        self.desk.picked = None;
        self.desk.card = None;
        self.desk.bar.is_open = false;
        self.desk.form.forget();
    }

    pub(super) fn drop_everything_but_early_steps(&mut self) {
        let early = self.desk.early.take();
        self.drop_everything_picked();
        self.desk.early = early;
    }

    pub(super) fn leave_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_writing(window, cx);
        self.let_go(cx);
        self.close_tray(cx);
        self.drop_everything_picked();
    }
}

pub(super) fn guard_window(window: &Window, cx: &Context<Recto>) {
    let app = cx.weak_entity();
    window.on_window_should_close(cx, move |window, cx| {
        app.update(cx, |app, cx| app.may_leave(false, window, cx))
            .unwrap_or(true)
    });
}

impl Recto {
    pub(super) fn written_on_pages(
        &mut self,
        side: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut written = self.field_on_page(side, window, cx);
        written.extend(self.text_on_page(side, window, cx));
        written
    }

    pub(super) fn unsaved_share(&self, id: super::TabId) -> f32 {
        self.desk
            .unsaved
            .iter()
            .find(|(tab, _)| *tab == id)
            .map_or(0.0, |(_, share)| share.value())
    }

    fn settle_unsaved(&mut self, beat: Beat) -> bool {
        let mut moving = false;
        let mut dots = std::mem::take(&mut self.desk.unsaved);
        dots.retain(|(id, _)| self.position_of(*id).is_some());
        for tab in &self.tabs {
            let share = if self.is_changed(tab.id) { 1.0 } else { 0.0 };
            match dots.iter_mut().find(|(id, _)| *id == tab.id) {
                Some((_, dot)) => {
                    dot.aim(share);
                    moving |= dot.advance(beat);
                }
                None if share > 0.0 => {
                    let mut dot = Spring::share(0.0, DOT_RESPONSE);
                    dot.aim(share);
                    dots.push((tab.id, dot));
                    moving = true;
                }
                None => {}
            }
        }
        self.desk.unsaved = dots;
        moving
    }

    pub(super) fn leave_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_asking() {
            self.cancel_question(window, cx);
            return true;
        }
        if self.is_signing() {
            self.close_signing(window, cx);
            return true;
        }
        if self.is_writing() {
            self.finish_writing(window, cx);
            return true;
        }
        self.leave_field(window, cx) || self.let_go(cx) || self.close_tray(cx)
    }

    pub(super) fn enter_form(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.focus.is_focused(window) && self.fields_take_pointer() && {
            self.stir(cx);
            self.step_field(forward, window, cx)
        }
    }
}

impl Recto {
    pub(super) fn look_of_undo(
        &self,
        share: f32,
        palette: &crate::theme::Palette,
    ) -> (f32, gpui::Rgba) {
        let can_undo = self.is_writing() || self.edits().is_some_and(crate::edits::Edits::can_undo);
        let ink = crate::theme::laid_over(palette.ink, palette.tint);
        let ink = if can_undo {
            ink
        } else {
            crate::theme::blend(ink, palette.tint, 0.62)
        };
        (share.min(self.desk.undo_flow.value()), ink)
    }
}
