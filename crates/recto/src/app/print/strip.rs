use super::{HINTS_AFTER, PATIENCE, Run, Stage, text_of};
use crate::app::Recto;
use crate::app::frame::Scene;
use crate::app::parts::{Surface, Touchable, drawing, glass, place, snapped};
use crate::chrome::{Rect, Zone};
use crate::controls::Control;
use crate::glass::{Backdrop, Pane, denser};
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::{Beat, Spring, unit};
use crate::printing::PrintControl;
use gpui::{AnyElement, Context, Role, SharedString, Window, prelude::*, px};
use recto_i18n::Texts;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

const LINE: f32 = 19.0;
const PADDING: f32 = 9.0;
const MARGIN: f32 = 16.0;
const EDGE: f32 = 12.0;
const WIDEST: f32 = 460.0;
const FROST: f32 = 0.55;
const RADIUS: f32 = 19.0;
const ACTION_HEIGHT: f32 = 28.0;
const GAP: f32 = 8.0;
const DRIFT: f32 = 10.0;
const COUNTS_AFTER: Duration = Duration::from_millis(300);

pub(super) struct Strip {
    share: Spring,
    width: Spring,
    height: Spring,
    is_open: bool,
    text: SharedString,
    hints: SharedString,
    pane: Rc<RefCell<Pane>>,
}

impl Default for Strip {
    fn default() -> Self {
        Self {
            share: Spring::share(0.0, 0.3),
            width: Spring::pixels(0.0, 0.3),
            height: Spring::pixels(0.0, 0.3),
            is_open: false,
            text: SharedString::default(),
            hints: SharedString::default(),
            pane: Rc::default(),
        }
    }
}

struct Lines {
    text: Vec<Lettering>,
    hints: Vec<Lettering>,
    action: Lettering,
    width: f32,
    height: f32,
}

impl Run {
    fn is_worth_showing(&self, now: Instant) -> bool {
        let patience = if self.hints.is_empty() {
            PATIENCE
        } else {
            HINTS_AFTER
        };
        !self.control.is_cancelled() && now.saturating_duration_since(self.began) >= patience
    }

    fn describe(&self, texts: Texts, now: Instant) -> SharedString {
        match (self.stage, self.progress) {
            (Stage::Sending(since), Some(progress))
                if now.saturating_duration_since(since) >= COUNTS_AFTER =>
            {
                texts.print_progress(progress.number, progress.count).into()
            }
            (Stage::Sending(_), None) => texts.print_connecting().into(),
            _ => texts.print_waiting().into(),
        }
    }
}

impl Recto {
    pub fn print_status(&self) -> Option<SharedString> {
        let strip = &self.printing.strip;
        strip.is_open.then(|| strip.text.clone())
    }

    pub(in crate::app) fn room_of_print_strip(&self) -> f32 {
        let strip = &self.printing.strip;
        unit(strip.share.value()) * (strip.height.value() + GAP)
    }

    pub(super) fn settle_strip(&mut self, beat: Beat, window: &Window, now: Instant) -> bool {
        let texts = self.texts;
        let shown = self
            .printing
            .run
            .as_ref()
            .filter(|run| run.is_worth_showing(now))
            .map(|run| {
                let hints: Vec<_> = run.hints.iter().map(|hint| text_of(*hint, texts)).collect();
                (run.describe(texts, now), hints.join(" "))
            });
        let strip = &mut self.printing.strip;
        strip.is_open = shown.is_some();
        if let Some((text, hints)) = shown {
            strip.text = text;
            strip.hints = hints.into();
        } else if strip.share.value() <= 0.0 {
            return false;
        }
        strip.share.aim(if strip.is_open { 1.0 } else { 0.0 });
        let is_new = strip.share.value() <= 0.0;
        let lines = self.lines_of_strip(window);
        let strip = &mut self.printing.strip;
        strip.width.aim(lines.width);
        strip.height.aim(lines.height);
        if is_new {
            strip.width.jump(lines.width);
            strip.height.jump(lines.height);
        }
        let mut moving = strip.share.advance(beat.for_fading());
        moving |= strip.width.advance(beat);
        moving |= strip.height.advance(beat);
        moving
    }

    fn lines_of_strip(&self, window: &Window) -> Lines {
        let strip = &self.printing.strip;
        let action = Lettering::shape(self.texts.common_cancel(), Face::STRONG, window);
        let side = self.chrome.side.value();
        let extra = action.width() + 24.0;
        let widest = WIDEST.min(self.room(window).width - side - EDGE * 2.0);
        let room = widest - MARGIN * 2.0 - extra;
        let text = Self::paragraph(&strip.text, room, window);
        let hints = Self::paragraph(&strip.hints, room, window);
        let longest = text
            .iter()
            .chain(&hints)
            .map(Lettering::width)
            .fold(0.0, f32::max);
        Lines {
            width: (longest + MARGIN * 2.0 + extra - 6.0).ceil(),
            height: (text.len() + hints.len()) as f32 * LINE + PADDING * 2.0,
            text,
            hints,
            action,
        }
    }

    pub(super) fn glass_of_strip(&self, scene: &Scene) -> Option<Rect> {
        let is_shown = self.printing.strip.is_open || self.printing.strip.share.value() > 0.0;
        is_shown.then(|| Rect::new(0.0, scene.room.height - 230.0, scene.room.width, 200.0))
    }

    pub(in crate::app) fn print_strip(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let strip = &self.printing.strip;
        let share = strip.share.value();
        if share <= 0.0 {
            return None;
        }
        let live = strip.is_open;
        let pane = strip.pane.clone();
        let (width, height) = (strip.width.value(), strip.height.value());
        let (text, hints) = (strip.text.clone(), strip.hints.clone());
        let lines = self.lines_of_strip(window);
        let palette = scene.palette;
        let drift = if self.still {
            0.0
        } else {
            (1.0 - share) * DRIFT
        };
        let bounds = snapped(
            Rect::new(
                (scene.room.width + self.chrome.side.value() - width) / 2.0,
                scene.room.height - self.bottom_of_messages() - height + drift,
                width,
                height,
            ),
            window,
        );
        let action = lines.action.clone();
        let action_width = action.width() + 20.0;
        let what = Touchable {
            rect: Rect::new(
                bounds.width - 6.0 - action_width,
                (bounds.height - ACTION_HEIGHT) / 2.0,
                action_width,
                ACTION_HEIGHT,
            ),
            radius: ACTION_HEIGHT / 2.0,
            tip: false,
            ..Touchable::round(
                Control::Print(PrintControl::Stop),
                self.texts.common_cancel(),
                0.0,
                0.0,
            )
        }
        .arriving(1.0, live)
        .within(Zone::Foot);
        let cancel = self.touchable(
            what,
            move |bounds, _, window, _| {
                let left = bounds.center().x - px(action.width() / 2.0);
                action.paint(left, bounds.center().y, Ink::new(palette.accent), window);
            },
            window,
            cx,
        );
        let opacity = unit(share * 1.3);
        let radius = RADIUS.min(bounds.height / 2.0);
        let surface =
            Surface::round(radius, denser(self.preferences.frost, FROST)).appearing(opacity);
        let content = lines.height;
        Some(
            place(bounds)
                .id("print-status")
                .role(Role::Status)
                .aria_label(text)
                .aria_description(hints)
                .opacity(opacity)
                .occlude()
                .child(glass(&pane, surface, backdrop, palette))
                .child(drawing(move |bounds, window, _| {
                    let left = bounds.left() + px(MARGIN);
                    let mut middle = bounds.center().y - px(content / 2.0 - PADDING - LINE / 2.0);
                    for line in &lines.text {
                        line.paint(left, middle, Ink::new(palette.ink), window);
                        middle += px(LINE);
                    }
                    for line in &lines.hints {
                        line.paint(left, middle, Ink::new(palette.second), window);
                        middle += px(LINE);
                    }
                }))
                .child(cancel)
                .into_any_element(),
        )
    }
}
