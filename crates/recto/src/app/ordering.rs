use super::Recto;
use crate::chrome::TabId;
use gpui::{Context, Entity, MouseMoveEvent, Pixels, Point, Window};

const STARTS_FROM: f32 = 5.0;
const OVERHANG: f32 = 6.0;

#[derive(Debug, Clone, Copy)]
pub(super) struct HeldTab {
    id: TabId,
    from: Point<Pixels>,
    grabbed_at: f32,
    is_moving: bool,
}

impl Recto {
    pub(super) fn is_moving_tabs(&self) -> bool {
        self.held_tab.is_some_and(|held| held.is_moving)
    }

    pub(super) fn only_tab_moves_the_window(&self) -> bool {
        self.tabs.len() == 1 && self.casing.can_be_moved
    }

    pub(super) fn take_tab(&mut self, id: TabId, position: Point<Pixels>) {
        if self.only_tab_moves_the_window() {
            if !self.casing.leaves_the_mouse_to_the_system() {
                self.moves_window_from = Some(position);
            }
            return;
        }
        let left = self
            .chrome
            .tabs
            .placed()
            .into_iter()
            .find(|tab| tab.label.id == id)
            .map_or(0.0, |tab| tab.x);
        self.held_tab = Some(HeldTab {
            id,
            from: position,
            grabbed_at: position.x.as_f32() - self.tabs_left - left,
            is_moving: false,
        });
    }

    fn move_tab(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut held) = self.held_tab else {
            return;
        };
        if !held.is_moving {
            if (position.x - held.from.x).as_f32().abs() < STARTS_FROM {
                return;
            }
            held.is_moving = true;
            self.held_tab = Some(held);
            self.activate(held.id, window, cx);
            self.held_tab = Some(held);
        }
        let strip = &self.chrome.tabs;
        let width = strip
            .placed()
            .into_iter()
            .find(|tab| tab.label.id == held.id)
            .map_or(0.0, |tab| tab.width);
        let farthest = (strip.width() - width + OVERHANG).max(-OVERHANG);
        let x = position.x.as_f32() - self.tabs_left - held.grabbed_at;
        let x = x.clamp(-OVERHANG, farthest);
        let order = strip.order_at(held.id, x);
        self.chrome.tabs.hold(held.id, x);
        if let (Some(from), Some(to)) = (self.position_of(held.id), order) {
            self.reorder(from, to);
        }
        cx.notify();
    }

    fn reorder(&mut self, from: usize, to: usize) {
        let to = to.min(self.tabs.len().saturating_sub(1));
        if from != to && from < self.tabs.len() {
            let tab = self.tabs.remove(from);
            self.tabs.insert(to, tab);
        }
    }

    pub(super) fn release_tab(&mut self, cx: &mut Context<Self>) {
        if self.held_tab.take().is_some_and(|held| held.is_moving) {
            self.chrome.tabs.let_go();
            self.note_session(cx);
            cx.notify();
        }
    }

    pub(super) fn shift_tab(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(from) = self.current.and_then(|id| self.position_of(id)) else {
            return;
        };
        self.reorder(from, from.saturating_add_signed(step));
        self.note_session(cx);
        cx.notify();
    }
}

pub(super) fn follow_tab(app: &Entity<Recto>, window: &mut Window) {
    let moving = app.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase.capture() {
            moving.update(cx, |app, cx| app.move_tab(event.position, window, cx));
        }
    });
}
