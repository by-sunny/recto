use crate::actions::{Escape, FocusNext, FocusPrevious};
use crate::app::frame::Scene;
use crate::app::parts::{Pill, Surface, Touchable, drawing, glass, place, snapped};
use crate::app::{Recto, TabId};
use crate::chrome::{FOOT_HEIGHT, FOOT_MARGIN, Rect, Zone};
use crate::controls::Control;
use crate::glass::{Backdrop, denser};
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::markup::beads::EditControl;
use crate::motion::{Beat, Spring, unit};
use crate::theme::{faded, laid_over};
use gpui::{
    AnyElement, Context, FocusHandle, MouseButton, Role, SharedString, Task, Window, fill,
    prelude::*, px,
};
use recto_edit::{ChangeKind, EditError, FieldId, SignatureEffect, Xfa};
use recto_render::Verdict;
use std::rc::Rc;
use std::time::Duration;

const MESSAGE_LINE: f32 = 19.0;
const MESSAGE_PADDING: f32 = 9.0;
const MESSAGE_MARGIN: f32 = 16.0;
const MESSAGE_ABOVE: f32 = 10.0;
const WIDEST_MESSAGE: f32 = 520.0;
const MESSAGE_FROST: f32 = 0.55;
const MESSAGE_RADIUS: f32 = 19.0;
const CLOSE: f32 = 26.0;
const ACTION_HEIGHT: f32 = 28.0;
const SHORTEST_STAY: u64 = 1900;
const STAY_PER_LETTER: u64 = 42;
const LONG_STAY: Duration = Duration::from_secs(11);

const QUESTION_WIDTH: f32 = 420.0;
const QUESTION_PADDING: f32 = 20.0;
const QUESTION_RADIUS: f32 = 20.0;
const QUESTION_TITLE: f32 = 22.0;
const QUESTION_LINE: f32 = 19.0;
const QUESTION_FROST: f32 = 0.8;
const BUTTON_HEIGHT: f32 = 34.0;
const BUTTON_SPACE: f32 = 8.0;
const DIM: f32 = 0.12;
const EDGE: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MessageAction {
    ShowField(FieldId),
    SaveCopy,
    PrintAgain,
}

pub(crate) struct Message {
    text: SharedString,
    action: Option<(SharedString, MessageAction)>,
    can_be_closed: bool,
    is_open: bool,
    share: Spring,
    _leaving: Task<()>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    Cancel,
    Save,
    SaveAll,
    Discard,
    SaveAs,
    SaveCopy,
    SaveAnyway,
    Write(super::saving::How),
    Reload,
    KeepOpen,
}

pub(super) struct Asked {
    pub tab: Option<TabId>,
    pub after: super::saving::After,
    pub title: SharedString,
    pub text: SharedString,
    pub answers: Vec<(&'static str, Answer)>,
}

pub(crate) struct Question {
    pub tab: Option<TabId>,
    pub after: super::saving::After,
    title: SharedString,
    text: SharedString,
    answers: Vec<(SharedString, Answer)>,
    focus: FocusHandle,
    pub is_open: bool,
    share: Spring,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Hints {
    pub signed: bool,
    pub restricted: bool,
    pub calculated: bool,
}

impl Recto {
    pub fn message(&self) -> Option<SharedString> {
        self.desk
            .message
            .as_ref()
            .filter(|message| message.is_open)
            .map(|message| message.text.clone())
    }

    pub fn question(&self) -> Option<SharedString> {
        self.desk
            .question
            .as_ref()
            .filter(|question| question.is_open)
            .map(|question| question.title.clone())
    }

    pub(in crate::app) fn say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        let stay = SHORTEST_STAY + text.chars().count() as u64 * STAY_PER_LETTER;
        self.show_message(text, None, false, Duration::from_millis(stay), cx);
    }

    pub(in crate::app) fn tell(
        &mut self,
        text: impl Into<SharedString>,
        action: Option<(SharedString, MessageAction)>,
        cx: &mut Context<Self>,
    ) {
        self.show_message(text.into(), action, true, LONG_STAY, cx);
    }

    fn show_message(
        &mut self,
        text: SharedString,
        action: Option<(SharedString, MessageAction)>,
        can_be_closed: bool,
        stay: Duration,
        cx: &mut Context<Self>,
    ) {
        let leaving = cx.spawn(async move |app, cx| {
            cx.background_executor().timer(stay).await;
            let _ = app.update(cx, |app, cx| app.close_message(cx));
        });
        let start = self
            .desk
            .message
            .take()
            .map_or(0.0, |message| message.share.value() * 0.6);
        let mut share = Spring::share(start, 0.3);
        share.aim(1.0);
        self.desk.message = Some(Message {
            text,
            action,
            can_be_closed,
            is_open: true,
            share,
            _leaving: leaving,
        });
        cx.notify();
    }

    pub(in crate::app) fn close_message(&mut self, cx: &mut Context<Self>) {
        if let Some(message) = &mut self.desk.message {
            message.is_open = false;
            message.share.aim(0.0);
            cx.notify();
        }
    }

    pub(super) fn act_on_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let action = self
            .desk
            .message
            .as_ref()
            .and_then(|message| message.action.as_ref())
            .map(|(_, action)| *action);
        self.close_message(cx);
        match action {
            Some(MessageAction::ShowField(id)) => {
                self.use_field(id, 0, None, window, cx);
                self.reveal_field(id, 0, cx);
            }
            Some(MessageAction::SaveCopy) => self.save_copy(window, cx),
            Some(MessageAction::PrintAgain) => self.print_again(window, cx),
            None => {}
        }
    }

    pub(in crate::app) fn hint_before_editing(&mut self, kind: ChangeKind, cx: &mut Context<Self>) {
        let texts = self.texts;
        let Some(reader) = self.current_tab().and_then(super::super::Tab::reader) else {
            return;
        };
        let Some(facts) = &reader.facts else {
            return;
        };
        let effect = facts.signatures.effect_of(kind);
        let permissions = facts.permissions;
        let is_restricted = !permissions.opened_as_owner
            && match kind {
                ChangeKind::Annotations => !permissions.annotate,
                ChangeKind::FormFields => !permissions.fill_forms,
            };
        let hints = reader.hints.clone();
        if effect != SignatureEffect::None && !hints.signed {
            let text = match effect {
                SignatureEffect::BreaksCertification => texts.signed_text(),
                _ => texts.signed_text_later_change(),
            };
            let text = format!("{}. {text}", texts.signed_title());
            self.with_reader(|reader| reader.hints.signed = true);
            let action = (
                SharedString::from(texts.signed_save_copy()),
                MessageAction::SaveCopy,
            );
            self.tell(text, Some(action), cx);
        } else if is_restricted && !hints.restricted {
            self.with_reader(|reader| reader.hints.restricted = true);
            self.tell(texts.restricted_hint(), None, cx);
        }
    }

    pub(in crate::app) fn may_edit(&mut self, cx: &mut Context<Self>) -> bool {
        let reader = self.current_tab().and_then(super::super::Tab::reader);
        if reader.is_some_and(|reader| reader.renderer.verdict() == Verdict::Pending) {
            return false;
        }
        let obstacle = reader.and_then(|reader| reader.facts.as_ref()?.obstacle.clone());
        if let Some(obstacle) = obstacle {
            self.explain_obstacle(&obstacle, cx);
            return false;
        }
        self.edits().is_some()
    }

    pub(super) fn explain_refusal(&mut self, error: &EditError, cx: &mut Context<Self>) {
        let texts = self.texts;
        let text = match error {
            EditError::UnknownPage | EditError::PageNotEditable => texts.edit_refused_page(),
            EditError::NotAllowed => texts.edit_refused_annotation(),
            EditError::NotFillable => texts.form_locked(),
            _ => return,
        };
        self.say(text, cx);
    }

    pub(in crate::app) fn notice_calculations(&mut self, cx: &mut Context<Self>) {
        let is_new = self
            .with_reader(|reader| {
                let calculates = reader
                    .facts
                    .as_ref()
                    .is_some_and(|facts| !facts.notices.calculated_fields.is_empty());
                calculates && !std::mem::replace(&mut reader.hints.calculated, true)
            })
            .unwrap_or(false);
        if is_new {
            self.tell(self.texts.form_calculated(), None, cx);
        }
    }

    pub(super) fn notice_form(&mut self, xfa: Xfa, cx: &mut Context<Self>) {
        if xfa == Xfa::Only {
            let texts = self.texts;
            let text = format!(
                "{}. {}",
                texts.form_unsupported_title(),
                texts.form_unsupported_text()
            );
            self.tell(text, None, cx);
        }
    }

    pub(super) fn warn_about_characters(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.desk.card.is_some() {
            return;
        }
        let missing = recto_edit::unsupported_characters(text);
        if !missing.is_empty() {
            let shown: String = missing.iter().take(12).collect();
            self.tell(self.texts.annotate_missing_characters(&shown), None, cx);
        }
    }

    pub(super) fn ask(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(cx);
        self.close_link(cx);
        self.close_message(cx);
        self.close_choices(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let start = self
            .desk
            .question
            .take()
            .map_or(0.0, |question| question.share.value() * 0.6);
        let mut share = Spring::share(start, 0.26);
        share.aim(1.0);
        self.desk.question = Some(Question {
            tab: asked.tab,
            after: asked.after,
            title: asked.title,
            text: asked.text,
            answers: asked
                .answers
                .into_iter()
                .map(|(label, answer)| (SharedString::from(label), answer))
                .collect(),
            focus,
            is_open: true,
            share,
        });
        cx.notify();
    }

    pub(super) fn answer(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self
            .desk
            .question
            .as_mut()
            .filter(|question| question.is_open)
        else {
            return;
        };
        let Some((_, answer)) = question.answers.get(index).cloned() else {
            return;
        };
        question.is_open = false;
        question.share.aim(0.0);
        let (tab, after) = (question.tab, question.after.clone());
        self.controls
            .forget(|control| matches!(control, Control::Edit(EditControl::Answer(_))));
        self.focus.focus(window, cx);
        self.follow_answer(answer, tab, after, window, cx);
        cx.notify();
    }

    pub(super) fn cancel_question(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cancel = self.desk.question.as_ref().and_then(|question| {
            question
                .answers
                .iter()
                .position(|(_, answer)| matches!(answer, Answer::Cancel | Answer::KeepOpen))
        });
        if let Some(cancel) = cancel {
            self.answer(cancel, window, cx);
        }
    }

    pub(in crate::app) fn is_asking(&self) -> bool {
        self.desk
            .question
            .as_ref()
            .is_some_and(|question| question.is_open)
    }

    pub(super) fn focus_of_question(&self) -> Option<FocusHandle> {
        let question = self.desk.question.as_ref()?;
        question.is_open.then(|| question.focus.clone())
    }

    pub(super) fn settle_messages(&mut self, beat: Beat) -> bool {
        let mut moving = false;
        if let Some(message) = &mut self.desk.message {
            moving |= message.share.advance(beat.for_fading());
            if !message.is_open && !message.share.is_moving() {
                self.desk.message = None;
            }
        }
        if let Some(question) = &mut self.desk.question {
            moving |= question.share.advance(beat.for_fading());
            if !question.is_open && !question.share.is_moving() {
                self.desk.question = None;
            }
        }
        moving
    }

    pub(super) fn glass_of_messages(&self, scene: &Scene) -> Vec<Rect> {
        let mut places = Vec::new();
        if self.desk.message.is_some() {
            places.push(Rect::new(
                0.0,
                scene.room.height - 270.0,
                scene.room.width,
                230.0,
            ));
        }
        if self.desk.question.is_some() {
            places.push(Rect::new(
                (scene.room.width - QUESTION_WIDTH) / 2.0,
                scene.room.height * 0.2,
                QUESTION_WIDTH,
                scene.room.height * 0.5,
            ));
        }
        places
    }

    pub(in crate::app) fn bottom_of_messages(&self) -> f32 {
        if self.is_wide() && self.has_document() {
            FOOT_MARGIN + FOOT_HEIGHT + MESSAGE_ABOVE
        } else {
            FOOT_MARGIN
        }
    }

    pub(super) fn message_element(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let message = self.desk.message.as_ref()?;
        let share = message.share.value();
        let live = message.is_open;
        let (text, action, can_be_closed) = (
            message.text.clone(),
            message.action.clone(),
            message.can_be_closed,
        );
        let palette = scene.palette;
        let side = self.chrome.side.value();
        let action_width = action.as_ref().map_or(0.0, |(label, _)| {
            Lettering::shape(label.clone(), Face::STRONG, window).width() + 24.0
        });
        let extra = action_width + if can_be_closed { CLOSE + 2.0 } else { 0.0 };
        let widest = WIDEST_MESSAGE.min(scene.room.width - side - EDGE * 2.0);
        let lines = Self::paragraph(&text, widest - MESSAGE_MARGIN * 2.0 - extra, window);
        let text_width = lines.iter().map(Lettering::width).fold(0.0, f32::max);
        let width = (text_width + MESSAGE_MARGIN * 2.0 + extra
            - if extra > 0.0 { 6.0 } else { 0.0 })
        .ceil();
        let height = lines.len() as f32 * MESSAGE_LINE + MESSAGE_PADDING * 2.0;
        let bottom = self.bottom_of_messages() + self.room_of_print_strip();
        let drift = if self.still {
            0.0
        } else {
            (1.0 - share) * 10.0
        };
        let bounds = snapped(
            Rect::new(
                (scene.room.width + side - width) / 2.0,
                scene.room.height - bottom - height + drift,
                width,
                height,
            ),
            window,
        );
        let mut controls = Vec::new();
        let mut right = width - 6.0;
        if can_be_closed {
            let what = Touchable {
                rect: Rect::new(right - CLOSE, (height - CLOSE) / 2.0, CLOSE, CLOSE),
                radius: CLOSE / 2.0,
                tip: false,
                ..Touchable::round(
                    Control::Edit(EditControl::CloseStrip),
                    self.texts.common_close(),
                    0.0,
                    0.0,
                )
            }
            .arriving(1.0, live)
            .within(Zone::Foot);
            let color = laid_over(palette.second, palette.tint);
            controls.push(
                self.touchable(
                    what,
                    move |bounds, _, window, _| {
                        Stamp {
                            scale: 0.66,
                            ..Stamp::new(Icon::Close, color)
                        }
                        .paint(bounds.center(), window);
                    },
                    window,
                    cx,
                )
                .into_any_element(),
            );
            right -= CLOSE + 2.0;
        }
        if let Some((label, _)) = action {
            let shaped = Lettering::shape(label.clone(), Face::STRONG, window);
            let what = Touchable {
                rect: Rect::new(
                    right - action_width + 4.0,
                    (height - ACTION_HEIGHT) / 2.0,
                    action_width - 4.0,
                    ACTION_HEIGHT,
                ),
                radius: ACTION_HEIGHT / 2.0,
                tip: false,
                ..Touchable::round(Control::Edit(EditControl::Strip), label, 0.0, 0.0)
            }
            .arriving(1.0, live)
            .within(Zone::Foot);
            controls.push(
                self.touchable(
                    what,
                    move |bounds, _, window, _| {
                        let left = bounds.center().x - px(shaped.width() / 2.0);
                        shaped.paint(left, bounds.center().y, Ink::new(palette.accent), window);
                    },
                    window,
                    cx,
                )
                .into_any_element(),
            );
        }
        let opacity = unit(share * 1.3);
        let surface = Surface::round(
            MESSAGE_RADIUS.min(height / 2.0),
            denser(self.preferences.frost, MESSAGE_FROST),
        )
        .appearing(opacity);
        Some(
            place(bounds)
                .id("message")
                .role(Role::Status)
                .aria_label(text)
                .opacity(opacity)
                .occlude()
                .child(glass(&self.desk.panes.message, surface, backdrop, palette))
                .child(drawing(move |bounds, window, _| {
                    let mut middle = bounds.top() + px(MESSAGE_PADDING + MESSAGE_LINE / 2.0);
                    for line in &lines {
                        let left = bounds.left() + px(MESSAGE_MARGIN);
                        line.paint(left, middle, Ink::new(palette.ink), window);
                        middle += px(MESSAGE_LINE);
                    }
                }))
                .children(controls)
                .into_any_element(),
        )
    }

    pub(super) fn question_element(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let question = self.desk.question.as_ref()?;
        let share = question.share.value();
        let live = question.is_open;
        let (title, text) = (question.title.clone(), question.text.clone());
        let answers = question.answers.clone();
        let focus = question.focus.clone();
        let palette = scene.palette;
        let widths: Vec<f32> = answers
            .iter()
            .map(|(label, _)| {
                (Lettering::shape(label.clone(), Face::STRONG, window).width() + 32.0).ceil()
            })
            .collect();
        let row: f32 =
            widths.iter().sum::<f32>() + BUTTON_SPACE * answers.len().saturating_sub(1) as f32;
        let widest = (scene.room.width - EDGE * 2.0).max(200.0);
        let width = QUESTION_WIDTH.max(row + QUESTION_PADDING * 2.0).min(widest);
        let is_stacked = row + QUESTION_PADDING * 2.0 > width;
        let room = width - QUESTION_PADDING * 2.0;
        let heading = Self::paragraph_in(&title, room, Face::STRONG.sized(15.0), window);
        let body = Self::paragraph(&text, room, window);
        let text_height =
            heading.len() as f32 * QUESTION_TITLE + 6.0 + body.len() as f32 * QUESTION_LINE;
        let buttons_height = if is_stacked {
            answers.len() as f32 * (BUTTON_HEIGHT + BUTTON_SPACE) - BUTTON_SPACE
        } else {
            BUTTON_HEIGHT
        };
        let height = QUESTION_PADDING * 2.0 + text_height + 18.0 + buttons_height;
        let scale = if self.still { 1.0 } else { 0.96 + 0.04 * share };
        let bounds = snapped(
            Rect::new(
                (scene.room.width - width) / 2.0,
                ((scene.room.height - height) * 0.42).max(EDGE) + (1.0 - scale) * 160.0,
                width,
                height,
            ),
            window,
        );
        let mut buttons = Vec::new();
        let last = answers.len().saturating_sub(1);
        let mut right = width - QUESTION_PADDING;
        let mut y = height - QUESTION_PADDING - BUTTON_HEIGHT;
        for (index, ((label, answer), own)) in answers.iter().zip(&widths).enumerate().rev() {
            let rect = if is_stacked {
                let rect = Rect::new(QUESTION_PADDING, y, room, BUTTON_HEIGHT);
                y -= BUTTON_HEIGHT + BUTTON_SPACE;
                rect
            } else {
                let is_apart = *answer == Answer::Discard && index == 0 && answers.len() > 2;
                let left = if is_apart {
                    QUESTION_PADDING
                } else {
                    right - own
                };
                right -= own + BUTTON_SPACE;
                Rect::new(left, y, *own, BUTTON_HEIGHT)
            };
            let pill = if index == last {
                Pill::main_named(label.clone(), rect)
            } else {
                Pill::quiet_named(label.clone(), rect)
            };
            let control = Control::Edit(EditControl::Answer(index));
            buttons.push(self.pill(control, pill, live, window, cx));
        }
        let opacity = unit(share * 1.3);
        let surface = Surface::round(
            QUESTION_RADIUS,
            denser(self.preferences.frost, QUESTION_FROST),
        )
        .appearing(opacity);
        let card = place(bounds)
            .opacity(opacity)
            .occlude()
            .child(glass(&self.desk.panes.question, surface, backdrop, palette))
            .child(drawing(move |bounds, window, _| {
                let left = bounds.left() + px(QUESTION_PADDING);
                let mut top = bounds.top() + px(QUESTION_PADDING);
                for line in &heading {
                    let middle = top + px(QUESTION_TITLE / 2.0);
                    line.paint(left, middle, Ink::new(palette.ink), window);
                    top += px(QUESTION_TITLE);
                }
                top += px(6.0);
                for line in &body {
                    let middle = top + px(QUESTION_LINE / 2.0);
                    line.paint(left, middle, Ink::new(palette.second), window);
                    top += px(QUESTION_LINE);
                }
            }))
            .children(buttons);
        let whole = Rect::new(0.0, 0.0, scene.room.width, scene.room.height);
        let shade = gpui::Rgba {
            a: DIM,
            ..gpui::rgb(0)
        };
        let count = answers.len();
        let mut element = place(whole)
            .id("question")
            .child(drawing(move |bounds, window, _| {
                window.paint_quad(fill(bounds, faded(shade, share)));
            }));
        if live {
            element = element
                .occlude()
                .role(Role::AlertDialog)
                .aria_label(title)
                .aria_description(text)
                .track_focus(&focus)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_action(cx.listener(move |app, _: &FocusNext, window, cx| {
                    app.focus_answer(count, true, window, cx);
                }))
                .on_action(cx.listener(move |app, _: &FocusPrevious, window, cx| {
                    app.focus_answer(count, false, window, cx);
                }))
                .on_action(cx.listener(|app, _: &Escape, window, cx| {
                    app.cancel_question(window, cx);
                }))
                .on_key_down(
                    cx.listener(move |app, event: &gpui::KeyDownEvent, window, cx| {
                        let is_plain = event.keystroke.key == "enter"
                            && !matches!(
                                app.controls.focused(window),
                                Some(Control::Edit(EditControl::Answer(_)))
                            );
                        if is_plain {
                            app.answer(last, window, cx);
                            cx.stop_propagation();
                        }
                    }),
                );
        }
        Some(element.child(card).into_any_element())
    }

    fn focus_answer(
        &mut self,
        count: usize,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = match self.controls.focused(window) {
            Some(Control::Edit(EditControl::Answer(index))) => Some(index),
            _ => None,
        };
        let next = match (current, forward) {
            (Some(index), true) => (index + 1) % count,
            (Some(index), false) => (index + count - 1) % count,
            (None, true) => 0,
            (None, false) => count - 1,
        };
        let focus = self.focus_of(Control::Edit(EditControl::Answer(next)), cx);
        focus.focus(window, cx);
        cx.notify();
    }
}
