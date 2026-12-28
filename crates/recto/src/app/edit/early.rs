use crate::app::{Recto, TabId};
use crate::chrome::{Mode, Tool};
use crate::session::Stage;
use gpui::{
    App, Context, Keystroke, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, Subscription,
    WeakEntity, Window, point, px,
};
use recto_document::{PagePoint, PageRect};
use recto_edit::FieldKind;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(10);
const MOST_STEPS: usize = 1000;

#[derive(Debug, Clone, Copy)]
enum Place {
    OnPage(usize, PagePoint),
    BeforeAnyPage(Point<Pixels>),
}

#[derive(Debug, Clone, Copy)]
struct Press {
    place: Place,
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
    touched: Instant,
    progress: Progress,
    steps: VecDeque<Step>,
}

fn is_command(keystroke: &Keystroke) -> bool {
    let held = keystroke.modifiers;
    held.platform || held.control != held.alt
}

fn is_letter(keystroke: &Keystroke) -> bool {
    let letter = keystroke.key_char.as_deref();
    !is_command(keystroke) && letter.is_some_and(|letter| !letter.trim().is_empty())
}

impl Early {
    fn is_written_in(&self) -> bool {
        self.steps
            .iter()
            .any(|step| matches!(step, Step::Key(key) if is_letter(key)))
    }

    fn keep(&mut self, keystroke: &Keystroke, now: Instant) -> bool {
        let writes = !is_command(keystroke) && (is_letter(keystroke) || self.is_written_in());
        let is_patient = now.saturating_duration_since(self.touched) < PATIENCE;
        if keystroke.is_modifier_key() || !(writes || is_patient) {
            return false;
        }
        if writes {
            self.touched = now;
        }
        if self.steps.len() < MOST_STEPS {
            self.steps.push_back(Step::Key(keystroke.clone()));
        }
        true
    }
}

impl Recto {
    fn awaits_document(&self) -> bool {
        self.current_tab()
            .is_some_and(|tab| matches!(tab.stage, Stage::Opening))
    }

    fn fields_are_unknown(&self) -> bool {
        let is_unexamined =
            self.has_document() && !self.is_ready_to_edit() && !self.refuses_to_edit();
        self.fields_take_pointer() && (is_unexamined || self.awaits_document())
    }

    pub(super) fn has_early_steps(&self) -> bool {
        self.desk.early.is_some()
    }

    fn is_early_wanted(&self, early: &Early, window: &Window, cx: &Context<Self>) -> bool {
        self.current == Some(early.tab)
            && early.hand == (self.mode, self.tool)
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

    fn new_early(&self, cx: &Context<Self>) -> Option<Early> {
        Some(Early {
            tab: self.current?,
            hand: (self.mode, self.tool),
            touched: cx.background_executor().now(),
            progress: Progress::Waiting,
            steps: VecDeque::new(),
        })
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
        let place = match self.page_under(event.position) {
            Some((_, _, false)) if known.is_none() => return,
            Some((page, at, _)) => Place::OnPage(page, at),
            None => Place::BeforeAnyPage(event.position),
        };
        let Some(mut early) = known.or_else(|| self.new_early(cx)) else {
            return;
        };
        early.touched = cx.background_executor().now();
        early.steps.push_back(Step::Press(Press {
            place,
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
        let held = early
            .steps
            .iter()
            .rposition(|step| matches!(step, Step::Press(press) if !press.is_over));
        if let Some(held) = held {
            if is_answered {
                early.steps.remove(held);
            } else if let Some(Step::Press(press)) = early.steps.get_mut(held) {
                press.is_over = true;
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
        let is_kept = early.keep(keystroke, cx.background_executor().now());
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
        match press.place {
            Place::OnPage(page, at) => {
                let place = self.window_rect(page, PageRect::from_corners(at, at))?;
                Some(point(px(place.x), px(place.y)))
            }
            Place::BeforeAnyPage(position) => self.is_over_text_field(position).then_some(position),
        }
    }

    fn is_over_text_field(&self, position: Point<Pixels>) -> bool {
        self.page_under(position)
            .and_then(|(page, at, _)| self.field_under(page, at))
            .and_then(|(id, _)| self.edits()?.field(id))
            .is_some_and(|field| matches!(field.kind, FieldKind::Text(_)) && field.is_fillable())
    }

    fn drop_early_keys(&mut self) {
        if let Some(early) = &mut self.desk.early {
            while let Some(Step::Key(_)) = early.steps.front() {
                early.steps.pop_front();
            }
        }
    }

    fn press_again(&mut self, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        let Some(position) = self.place_in_window(press) else {
            self.drop_early_keys();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(letter: &str) -> Keystroke {
        Keystroke {
            key: letter.to_owned(),
            key_char: Some(letter.to_owned()),
            ..Keystroke::default()
        }
    }

    fn key(name: &'static str) -> Keystroke {
        Keystroke::parse(name).expect("a key")
    }

    fn clicked_at(touched: Instant) -> Early {
        Early {
            tab: TabId(1),
            hand: (Mode::Read, Tool::Highlight),
            touched,
            progress: Progress::Waiting,
            steps: VecDeque::new(),
        }
    }

    #[test]
    fn what_is_written_is_kept_however_long_it_takes() {
        let begin = Instant::now();
        let mut early = clicked_at(begin);
        let mut now = begin;
        for written in [letter("h"), key("space"), key("backspace"), letter("a")] {
            now += PATIENCE * 3;
            assert!(early.keep(&written, now), "{written:?}");
        }
        assert_eq!(early.steps.len(), 4);
    }

    #[test]
    fn commands_wait_only_so_long_and_leave_what_was_written() {
        let begin = Instant::now();
        let mut early = clicked_at(begin);
        let (soon, later) = (begin + PATIENCE / 2, begin + PATIENCE * 2);
        assert!(early.keep(&key("pagedown"), soon));
        assert!(!early.keep(&key("pagedown"), later));
        assert!(early.keep(&letter("h"), later));
        assert!(early.keep(&key("ctrl-s"), later + PATIENCE / 2));
        assert!(!early.keep(&key("ctrl-w"), later + PATIENCE));
        assert_eq!(early.steps.len(), 3);
    }

    #[test]
    fn letters_written_with_two_held_keys_are_no_command() {
        let mut sign = letter("@");
        sign.modifiers.control = true;
        sign.modifiers.alt = true;
        assert!(!is_command(&sign));
        sign.modifiers.alt = false;
        assert!(is_command(&sign));
    }
}
