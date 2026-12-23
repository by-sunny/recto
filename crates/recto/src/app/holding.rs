use super::Recto;
use gpui::{Context, Entity, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window};

impl Recto {
    fn holds_something(&self) -> bool {
        self.holds_page()
            || self.pressed.is_some()
            || self.held_tab.is_some()
            || self.rail.is_grabbed()
            || self.panel.is_sliding_glass
    }

    pub(super) fn holds_page(&self) -> bool {
        self.drag.is_some() || self.desk.act.is_some()
    }

    fn notice_loose_pointer(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.holds_something() {
            return;
        }
        if self.holds_page() {
            self.release_page(position, window, cx);
        }
        self.release_held(cx);
    }

    fn notice_release(&mut self, cx: &mut Context<Self>) {
        if self.holds_something() {
            self.release_held(cx);
        }
    }

    pub(super) fn release_held(&mut self, cx: &mut Context<Self>) {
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
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase.capture() && event.pressed_button != Some(MouseButton::Left) {
            moving.update(cx, |app, cx| {
                app.notice_loose_pointer(event.position, window, cx);
            });
        }
    });
    let app = app.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase.capture() && event.button == MouseButton::Left {
            app.update(cx, |app, cx| {
                app.notice_release(cx);
                app.open_arrived(window, cx);
            });
        }
    });
}
