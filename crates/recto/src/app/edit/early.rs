use crate::app::{Recto, TabId};
use crate::chrome::{Mode, Tool};
use gpui::{
    App, Context, Keystroke, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, Subscription,
    WeakEntity, Window, point, px,
};
use recto_document::{PagePoint, PageRect};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(10);
const MOST_STEPS: usize = 1000;

#[derive(Debug, Clone, Copy)]
struct Press {
    page: usize,
    at: PagePoint,
    clicks: usize,
    modifiers: Modifiers,
    is_over: bool,
}

#[derive(Debug)]
enum Step {
    Press(Press),
    Key(Keystroke),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Progress {
    Waiting,
    Due,
    Playing,
}

#[derive(Debug)]
pub(super) struct Early {
    tab: TabId,
    hand: (Mode, Tool),
    began: Instant,
    progress: Progress,
    steps: VecDeque<Step>,
}

impl Recto {
    fn fields_are_unknown(&self) -> bool {
        self.has_document()
            && self.fields_take_pointer()
            && !self.is_ready_to_edit()
            && !self.refuses_to_edit()
    }

    pub(super) fn has_early_steps(&self) -> bool {
        self.desk.early.is_some()
    }

    fn is_early_wanted(&self, early: &Early, window: &Window, cx: &Context<Self>) -> bool {
        let now = cx.background_executor().now();
        self.current == Some(early.tab)
            && early.hand == (self.mode, self.tool)
            && now.saturating_duration_since(early.began) < PATIENCE
            && !self.is_presenting()
            && !self.panel.is_open()
            && self.focus_of_dialog(cx).is_none()
            && self.focus.is_focused(window)
    }

    fn is_playing_early(&self) -> bool {
        self.desk
            .early
            .as_ref()
            .is_some_and(|early| early.progress == Progress::Playing)
    }

    pub(in crate::app) fn hasten_editing(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.current {
            self.prepare_edits_after(id, Duration::ZERO, cx);
        }
    }

    pub(in crate::app) fn remember_early_press(
        &mut self,
        event: &MouseDownEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_playing_early() {
            return;
        }
        let known = self
            .desk
            .early
            .take()
            .filter(|early| self.is_early_wanted(early, window, cx));
        if known.is_none() && !self.fields_are_unknown() {
            return;
        }
        let place = self.page_under(event.position);
        let (Some(tab), Some((page, at, true))) = (self.current, place) else {
            return;
        };
        let mut early = known.unwrap_or_else(|| Early {
            tab,
            hand: (self.mode, self.tool),
            began: cx.background_executor().now(),
            progress: Progress::Waiting,
            steps: VecDeque::new(),
        });
        early.steps.push_back(Step::Press(Press {
            page,
            at,
            clicks: event.click_count,
            modifiers: event.modifiers,
            is_over: false,
        }));
        self.desk.early = Some(early);
    }

    pub(in crate::app) fn end_early_press(&mut self, is_answered: bool) {
        if self.is_playing_early() {
            return;
        }
        let Some(early) = &mut self.desk.early else {
            return;
        };
        if let Some(Step::Press(press)) = early.steps.back_mut() {
            press.is_over = true;
            if is_answered {
                early.steps.pop_back();
            }
        }
        if early.steps.is_empty() {
            self.desk.early = None;
        }
    }

    fn keep_early_key(
        &mut self,
        keystroke: &Keystroke,
        window: &Window,
        cx: &Context<Self>,
    ) -> bool {
        if self.is_playing_early() {
            return false;
        }
        let Some(mut early) = self.desk.early.take() else {
            return false;
        };
        if !self.is_early_wanted(&early, window, cx) {
            return false;
        }
        let is_kept = !keystroke.is_modifier_key();
        if is_kept && early.steps.len() < MOST_STEPS {
            early.steps.push_back(Step::Key(keystroke.clone()));
        }
        self.desk.early = Some(early);
        is_kept
    }

    pub(super) fn answer_early(&mut self, window: &Window, cx: &mut Context<Self>) {
        let is_ready = !self.fields_are_unknown();
        let Some(early) = &mut self.desk.early else {
            return;
        };
        if is_ready && early.progress == Progress::Waiting {
            early.progress = Progress::Due;
            play(cx.weak_entity(), window, cx);
        }
    }

    fn next_early_step(&mut self, window: &Window, cx: &Context<Self>) -> Option<Step> {
        let mut early = self.desk.early.take()?;
        if early.progress != Progress::Playing && !self.is_early_wanted(&early, window, cx) {
            return None;
        }
        early.progress = Progress::Playing;
        let step = early.steps.pop_front()?;
        self.desk.early = Some(early);
        Some(step)
    }

    fn place_in_window(&self, press: Press) -> Option<Point<Pixels>> {
        let area = PageRect::from_corners(press.at, press.at);
        let place = self.window_rect(press.page, area)?;
        Some(point(px(place.x), px(place.y)))
    }

    fn press_again(&mut self, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        let Some(position) = self.place_in_window(press) else {
            return;
        };
        self.drag = None;
        let event = MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: press.modifiers,
            click_count: press.clicks,
            first_mouse: false,
        };
        self.press_page(&event, window, cx);
        if press.is_over && self.holds_page() {
            self.release_page(position, window, cx);
        }
    }
}

fn play(app: WeakEntity<Recto>, window: &Window, cx: &mut App) {
    window.defer(cx, move |window, cx| {
        let step = app.update(cx, |app, cx| app.next_early_step(window, cx));
        match step {
            Ok(Some(Step::Press(press))) => {
                let _ = app.update(cx, |app, cx| app.press_again(press, window, cx));
            }
            Ok(Some(Step::Key(keystroke))) => {
                window.dispatch_keystroke(keystroke, cx);
            }
            Ok(None) | Err(_) => return,
        }
        play(app, window, cx);
    });
}

pub(in crate::app) fn keep_early_keys(window: &Window, cx: &mut Context<Recto>) -> Subscription {
    let (app, own) = (cx.weak_entity(), window.window_handle());
    cx.intercept_keystrokes(move |event, window, cx| {
        let is_kept = window.window_handle() == own
            && app
                .update(cx, |app, cx| {
                    app.keep_early_key(&event.keystroke, window, cx)
                })
                .unwrap_or(false);
        if is_kept {
            cx.stop_propagation();
        }
    })
}
