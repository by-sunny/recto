use super::Recto;
use gpui::{Context, Entity, MouseButton, MouseMoveEvent, MouseUpEvent, Window};

impl Recto {
    pub(super) fn holds_something(&self) -> bool {
        self.pressed.is_some()
            || self.held_tab.is_some()
            || self.rail.is_grabbed()
            || self.panel.is_sliding_glass
    }

    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) {
        if !self.holds_something() {
            return;
        }
        self.pressed = None;
        self.panel.is_sliding_glass = false;
        self.release_tab(cx);
        if self.rail.is_grabbed() {
            self.release_rail(cx);
        }
        cx.notify();
    }
}

pub(super) fn hear_release(app: &Entity<Recto>, window: &mut Window) {
    let moving = app.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase.capture() && event.pressed_button != Some(MouseButton::Left) {
            moving.update(cx, |app, cx| app.let_go(cx));
        }
    });
    let app = app.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase.capture() && event.button == MouseButton::Left {
            app.update(cx, |app, cx| app.let_go(cx));
        }
    });
}
