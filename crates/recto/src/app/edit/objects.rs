use super::{Act, Desk};
use crate::app::{Recto, Tab};
use crate::chrome::Rect;
use crate::edits::Look;
use crate::markup::beads::Bead;
use crate::motion::Spring;
use gpui::{Context, Pixels, Point, Window};
use recto_document::{PagePoint, PageRect, PageSize};
use recto_edit::{
    Annotation, AnnotationContent, AnnotationId, Drawing, EditError, NewAnnotation, Quad, TextBox,
    text_box_height,
};
use std::rc::Rc;

pub(super) const REACH: f32 = 4.0;
const SCALE_STEP: f32 = 1.1;
const GRIP_REACH: f32 = 13.0;
const CLICK_TRAVEL: f32 = 3.0;
const SMALLEST_SIDE: f32 = 8.0;
const NARROWEST_TEXT: f32 = 24.0;
const FRAME_RESPONSE: f32 = 0.2;
const KEPT_INSIDE: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Grip {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Left,
    Right,
}

impl Grip {
    pub fn place(self, area: PageRect) -> PagePoint {
        let middle = (area.top + area.bottom) / 2.0;
        let (x, y) = match self {
            Self::TopLeft => (area.left, area.top),
            Self::TopRight => (area.right, area.top),
            Self::BottomLeft => (area.left, area.bottom),
            Self::BottomRight => (area.right, area.bottom),
            Self::Left => (area.left, middle),
            Self::Right => (area.right, middle),
        };
        PagePoint { x, y }
    }

    pub fn outward(self) -> (f32, f32) {
        match self {
            Self::TopLeft => (-1.0, -1.0),
            Self::TopRight => (1.0, -1.0),
            Self::BottomLeft => (-1.0, 1.0),
            Self::BottomRight => (1.0, 1.0),
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
        }
    }

    fn opposite(self) -> Self {
        match self {
            Self::TopLeft => Self::BottomRight,
            Self::TopRight => Self::BottomLeft,
            Self::BottomLeft => Self::TopRight,
            Self::BottomRight => Self::TopLeft,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    pub fn of(annotation: &Annotation) -> &'static [Self] {
        if !annotation.abilities.can_resize {
            return &[];
        }
        match annotation.content {
            AnnotationContent::Ink { .. } | AnnotationContent::Picture { .. } => &[
                Self::TopLeft,
                Self::TopRight,
                Self::BottomLeft,
                Self::BottomRight,
            ],
            AnnotationContent::Text(_) => &[Self::Left, Self::Right],
            _ => &[],
        }
    }
}

#[derive(Debug)]
pub(crate) struct Picked {
    pub id: AnnotationId,
    pub page: usize,
    pub annotation: Annotation,
    pub drawing: Option<Rc<Drawing>>,
    pub offset: (f32, f32),
    pub share: Spring,
    pub drawn: Spring,
}

impl Picked {
    pub fn is_editable(&self) -> bool {
        let abilities = self.annotation.abilities;
        abilities.can_move || abilities.can_remove || abilities.can_comment
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Moving {
    pub start: Point<Pixels>,
    pub from: PagePoint,
    pub travelled: bool,
    pub was_picked: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Resizing {
    pub grip: Grip,
    pub original: AnnotationContent,
}

fn resized(
    original: &AnnotationContent,
    grip: Grip,
    to: PagePoint,
    page: PageSize,
) -> Option<AnnotationContent> {
    let area = original.area()?;
    let fixed = grip.opposite().place(area);
    let mut content = original.clone();
    match &mut content {
        AnnotationContent::Text(text) => {
            let (left, right) = if grip == Grip::Left {
                (
                    to.x.clamp(0.0, (area.right - NARROWEST_TEXT).max(0.0)),
                    area.right,
                )
            } else {
                let widest = page.width.max(area.left + NARROWEST_TEXT);
                (area.left, to.x.clamp(area.left + NARROWEST_TEXT, widest))
            };
            let height = text_box_height(&text.text, text.font, text.size, right - left);
            text.area = PageRect {
                left,
                right,
                top: area.top,
                bottom: area.top + height,
            };
        }
        AnnotationContent::Ink { strokes, width } => {
            let factor = factor_of(area, grip, fixed, to);
            for point in strokes.iter_mut().flatten() {
                point.x = fixed.x + (point.x - fixed.x) * factor;
                point.y = fixed.y + (point.y - fixed.y) * factor;
            }
            *width *= factor;
        }
        AnnotationContent::Picture { area: own, .. } => {
            let factor = factor_of(area, grip, fixed, to);
            let stretch = |value: f32, fixed: f32| fixed + (value - fixed) * factor;
            *own = PageRect {
                left: stretch(area.left, fixed.x),
                right: stretch(area.right, fixed.x),
                top: stretch(area.top, fixed.y),
                bottom: stretch(area.bottom, fixed.y),
            };
        }
        _ => return None,
    }
    Some(content)
}

fn factor_of(area: PageRect, grip: Grip, fixed: PagePoint, to: PagePoint) -> f32 {
    let corner = grip.place(area);
    let (across, down) = (corner.x - fixed.x, corner.y - fixed.y);
    let length = (across * across + down * down).max(f32::EPSILON);
    let along = ((to.x - fixed.x) * across + (to.y - fixed.y) * down) / length;
    let smallest = SMALLEST_SIDE / area.width().max(area.height()).max(f32::EPSILON);
    along.max(smallest)
}

fn kept_on_page(area: PageRect, offset: (f32, f32), page: PageSize) -> (f32, f32) {
    let keep = |from: f32, to: f32, offset: f32, end: f32| {
        let lowest = KEPT_INSIDE.min(to - from) - to;
        let highest = end - KEPT_INSIDE.min(to - from) - from;
        offset.clamp(lowest.min(highest), highest.max(lowest))
    };
    (
        keep(area.left, area.right, offset.0, page.width),
        keep(area.top, area.bottom, offset.1, page.height),
    )
}

impl Desk {
    pub fn picked_content(&self) -> Option<&AnnotationContent> {
        self.picked
            .as_ref()
            .map(|picked| &picked.annotation.content)
    }
}

impl Recto {
    pub fn picked_annotation(&self) -> Option<&Annotation> {
        self.desk.picked.as_ref().map(|picked| &picked.annotation)
    }

    pub fn page_size(&self, page: usize) -> Option<PageSize> {
        self.current_tab()?.reader()?.document.page_size(page)
    }

    pub(in crate::app) fn room_rect(&self, page: usize, area: PageRect) -> Option<Rect> {
        let reader = self.current_tab().and_then(Tab::reader)?;
        let mut rect = reader.view_rect(page, area);
        rect.x += self.chrome.side.value();
        Some(rect)
    }

    pub fn window_rect(&self, page: usize, area: PageRect) -> Option<Rect> {
        let mut rect = self.room_rect(page, area)?;
        let origin = self.casing.origin();
        rect.x += origin.x.as_f32();
        rect.y += origin.y.as_f32();
        Some(rect)
    }

    pub(in crate::app) fn pick(&mut self, id: AnnotationId, cx: &mut Context<Self>) {
        if self
            .desk
            .picked
            .as_ref()
            .is_some_and(|picked| picked.id == id)
        {
            return;
        }
        self.let_go(cx);
        let Some(edits) = self.edits_mut() else {
            return;
        };
        let Some(annotation) = edits.session().annotation(id) else {
            return;
        };
        let floats = annotation.abilities.can_move
            && !matches!(annotation.content, AnnotationContent::Markup { .. });
        let drawing = edits.session().drawing(id).filter(|_| floats).map(Rc::new);
        if drawing.is_some() {
            edits.lift(Some(id));
        }
        let mut share = Spring::share(0.0, FRAME_RESPONSE);
        share.aim(1.0);
        let page = annotation.page;
        self.desk.picked = Some(Picked {
            id,
            page,
            annotation,
            drawing,
            offset: (0.0, 0.0),
            share,
            drawn: Spring::share(1.0, 0.1),
        });
        self.desk.ink_run = None;
        self.order_display(cx);
        cx.notify();
    }

    pub(in crate::app) fn let_go(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(picked) = self.desk.picked.take() else {
            return false;
        };
        self.close_card(cx);
        if let Some(edits) = self.edits_mut()
            && edits.lifted() == Some(picked.id)
        {
            edits.lift(None);
            if let Some(drawing) = picked.drawing {
                let look = Look::Drawing {
                    drawing,
                    drawn: Spring::share(1.0, 0.1),
                };
                edits.hold(picked.id, picked.page, look);
            }
        }
        self.order_display(cx);
        cx.notify();
        true
    }

    pub(in crate::app) fn refresh_picked(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.desk.picked.as_ref().map(|picked| picked.id) else {
            return;
        };
        let current = self.edits().and_then(|edits| {
            let annotation = edits.session().annotation(id)?;
            Some((annotation, edits.session().drawing(id)))
        });
        match (current, &mut self.desk.picked) {
            (Some((annotation, drawing)), Some(picked)) => {
                if let Some(card) = &mut self.desk.card
                    && card.note.id == Some(id)
                {
                    card.note.color = annotation.color;
                }
                picked.annotation = annotation;
                if picked.drawing.is_some() {
                    picked.drawing = drawing.map(Rc::new);
                }
            }
            _ => {
                self.desk.picked = None;
                self.close_card(cx);
                if let Some(edits) = self.edits_mut() {
                    edits.lift(None);
                }
                self.order_display(cx);
            }
        }
        cx.notify();
    }

    pub(super) fn grip_at(&self, position: Point<Pixels>) -> Option<Grip> {
        let picked = self.desk.picked.as_ref()?;
        let area = picked.annotation.content.area()?;
        let (x, y) = (position.x.as_f32(), position.y.as_f32());
        Grip::of(&picked.annotation).iter().copied().find(|grip| {
            let at = grip.place(area);
            let spot = PageRect {
                left: at.x,
                right: at.x,
                top: at.y,
                bottom: at.y,
            };
            self.window_rect(picked.page, spot)
                .is_some_and(|spot| (spot.x - x).hypot(spot.y - y) < GRIP_REACH)
        })
    }

    pub(super) fn is_on_picked(&self, page: usize, point: PagePoint, reach: f32) -> bool {
        self.desk.picked.as_ref().is_some_and(|picked| {
            picked.page == page
                && picked.annotation.abilities.can_move
                && picked.annotation.content.area().is_some_and(|area| {
                    PageRect {
                        left: area.left - reach,
                        top: area.top - reach,
                        right: area.right + reach,
                        bottom: area.bottom + reach,
                    }
                    .contains(point)
                })
        })
    }

    pub(super) fn drag_object(
        &mut self,
        moving: &mut Moving,
        position: Point<Pixels>,
        point: PagePoint,
    ) {
        let distance = position - moving.start;
        moving.travelled |= distance.x.as_f32().hypot(distance.y.as_f32()) > CLICK_TRAVEL;
        if !moving.travelled {
            return;
        }
        let page = self.desk.picked.as_ref().map(|picked| picked.page);
        let size = page.and_then(|page| self.page_size(page));
        if let (Some(picked), Some(size)) = (&mut self.desk.picked, size)
            && let Some(area) = picked.annotation.content.area()
        {
            let wanted = (point.x - moving.from.x, point.y - moving.from.y);
            picked.offset = kept_on_page(area, wanted, size);
        }
    }

    pub(super) fn drop_object(
        &mut self,
        moving: &Moving,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !moving.travelled {
            if moving.was_picked {
                self.open_picked(window, cx);
            }
            return;
        }
        let Some((id, offset)) = self.desk.picked.as_mut().map(|picked| {
            let offset = std::mem::take(&mut picked.offset);
            (picked.id, offset)
        }) else {
            return;
        };
        self.shift_picked(id, offset, cx);
    }

    fn shift_picked(&mut self, id: AnnotationId, offset: (f32, f32), cx: &mut Context<Self>) {
        let ghost = self
            .desk
            .picked
            .as_ref()
            .filter(|picked| picked.drawing.is_none())
            .and_then(|picked| Some((picked.page, picked.annotation.content.area()?)));
        let moved = self.change(|changes| changes.shift(id, offset.0, offset.1), cx);
        if moved.is_some()
            && let Some((page, source)) = ghost
            && let Some(edits) = self.edits_mut()
        {
            edits.hold(id, page, Look::Copy { source, offset });
        }
        self.refresh_picked(cx);
    }

    pub(in crate::app) fn nudge_picked(&mut self, x: f32, y: f32, cx: &mut Context<Self>) -> bool {
        let Some(picked) = &self.desk.picked else {
            return false;
        };
        if !picked.annotation.abilities.can_move {
            return false;
        }
        let (id, page) = (picked.id, picked.page);
        let (x, y) = self
            .current_tab()
            .and_then(Tab::reader)
            .map_or((x, y), |reader| reader.pages.turns().page_way(x, y));
        let area = picked.annotation.content.area();
        if let (Some(area), Some(size)) = (area, self.page_size(page)) {
            let offset = kept_on_page(area, (x, y), size);
            if offset != (0.0, 0.0) {
                self.shift_picked(id, offset, cx);
            }
        }
        true
    }

    pub(super) fn drag_grip(&mut self, resizing: &Resizing, point: PagePoint) {
        let size = self
            .desk
            .picked
            .as_ref()
            .and_then(|picked| self.page_size(picked.page));
        let content = size
            .and_then(|size| resized(&resizing.original, resizing.grip, point, size))
            .filter(|content| Some(content) != self.desk.picked_content());
        let Some(content) = content else {
            return;
        };
        let drawing = self.desk.picked.as_ref().and_then(|picked| {
            picked.drawing.as_ref()?;
            let new = NewAnnotation::new(picked.page, content.clone())
                .with_color(picked.annotation.color)
                .with_opacity(picked.annotation.opacity);
            self.edits()?.session().preview(&new)
        });
        if let Some(picked) = &mut self.desk.picked {
            picked.annotation.content = content;
            if let Some(drawing) = drawing {
                picked.drawing = Some(Rc::new(drawing));
            }
        }
    }

    pub(in crate::app) fn scale_picked(
        &mut self,
        grows: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picked) = &self.desk.picked else {
            return;
        };
        if matches!(picked.annotation.content, AnnotationContent::Text(_)) {
            let bead = if grows { Bead::Larger } else { Bead::Smaller };
            self.press_bead(bead, false, window, cx);
            return;
        }
        let area = picked.annotation.content.area();
        let (Some(area), Some(size)) = (area, self.page_size(picked.page)) else {
            return;
        };
        if !Grip::of(&picked.annotation).contains(&Grip::BottomRight) {
            return;
        }
        let factor = if grows { SCALE_STEP } else { 1.0 / SCALE_STEP };
        let corner = PagePoint {
            x: area.left + area.width() * factor,
            y: area.top + area.height() * factor,
        };
        let original = picked.annotation.content.clone();
        if let Some(content) = resized(&original, Grip::BottomRight, corner, size) {
            self.restyle_picked(|annotation| annotation.content = content, cx);
        }
    }

    pub(super) fn drop_grip(&mut self, cx: &mut Context<Self>) {
        let Some(changed) = self
            .desk
            .picked
            .as_ref()
            .map(|picked| picked.annotation.clone())
        else {
            return;
        };
        self.change(|changes| changes.change(&changed), cx);
        self.refresh_picked(cx);
    }

    pub(in crate::app) fn restyle_picked(
        &mut self,
        restyle: impl FnOnce(&mut Annotation),
        cx: &mut Context<Self>,
    ) {
        let Some(mut changed) = self
            .desk
            .picked
            .as_ref()
            .map(|picked| picked.annotation.clone())
        else {
            return;
        };
        restyle(&mut changed);
        if let AnnotationContent::Text(TextBox {
            area,
            text,
            font,
            size,
            ..
        }) = &mut changed.content
        {
            area.bottom = area.top + text_box_height(text, *font, *size, area.width());
        }
        self.change(|changes| changes.change(&changed), cx);
        self.refresh_picked(cx);
    }

    pub(in crate::app) fn remove_picked(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(picked) = &self.desk.picked else {
            return false;
        };
        if !picked.annotation.abilities.can_remove {
            return false;
        }
        let id = picked.id;
        self.desk.picked = None;
        self.close_card(cx);
        if let Some(edits) = self.edits_mut() {
            edits.lift(None);
        }
        self.change(
            |changes| match changes.remove(id) {
                Err(EditError::UnknownAnnotation) => Ok(()),
                result => result,
            },
            cx,
        );
        true
    }

    pub(super) fn frames_of_picked(&self) -> Vec<PageRect> {
        let Some(picked) = &self.desk.picked else {
            return Vec::new();
        };
        if let AnnotationContent::Markup { quads, .. } = &picked.annotation.content {
            return quads.iter().filter_map(Quad::bounds).collect();
        }
        let (x, y) = picked.offset;
        picked
            .annotation
            .content
            .area()
            .map(|area| PageRect {
                left: area.left + x,
                right: area.right + x,
                top: area.top + y,
                bottom: area.bottom + y,
            })
            .into_iter()
            .collect()
    }
}

impl Act {
    pub fn is_shaping(&self) -> bool {
        match self {
            Self::Move(moving) => moving.travelled,
            Self::Resize(_) => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: PageSize = PageSize {
        width: 600.0,
        height: 800.0,
    };

    fn area(left: f32, top: f32, right: f32, bottom: f32) -> PageRect {
        PageRect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_corner_keeps_the_proportions_and_the_other_corner() {
        let ink = AnnotationContent::Ink {
            strokes: vec![vec![
                PagePoint { x: 100.0, y: 100.0 },
                PagePoint { x: 200.0, y: 150.0 },
            ]],
            width: 0.0,
        };
        let to = PagePoint { x: 300.0, y: 200.0 };
        let larger = resized(&ink, Grip::BottomRight, to, PAGE).and_then(|ink| ink.area());
        assert_eq!(larger, Some(area(100.0, 100.0, 300.0, 200.0)));
        let to = PagePoint { x: 900.0, y: 900.0 };
        let smallest = resized(&ink, Grip::TopLeft, to, PAGE).and_then(|ink| ink.area());
        let smallest = smallest.expect("an area");
        assert!((smallest.width() - 8.0).abs() < 0.01 && smallest.right == 200.0);
    }

    #[test]
    fn an_object_never_leaves_its_page() {
        let own = area(100.0, 100.0, 200.0, 150.0);
        assert_eq!(kept_on_page(own, (10.0, -20.0), PAGE), (10.0, -20.0));
        assert_eq!(kept_on_page(own, (-900.0, 900.0), PAGE), (-188.0, 688.0));
    }
}
