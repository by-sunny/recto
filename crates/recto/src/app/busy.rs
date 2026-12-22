use super::frame::Scene;
use super::parts::{drawing, place};
use super::{Recto, Tab};
use crate::chrome::{Rect, TabId};
use crate::icons::paint_stroked;
use crate::motion::{Beat, Spring};
use crate::session::Stage;
use crate::theme::faded;
use gpui::{AnyElement, Context, Role, Task, Window, prelude::*};
use kurbo::{Arc, Shape};
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_millis(450);
const SIZE: f32 = 30.0;
const RADIUS: f64 = 7.6;
const WIDTH: f32 = 1.7;
const SCALE: f32 = 1.35;
const OPENING: f64 = 0.27;
const SECONDS_PER_TURN: f32 = 0.95;
const SECONDS_PER_PULSE: f32 = 1.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Work {
    Opening(TabId),
    Drawing(TabId, usize),
}

pub(super) struct Busy {
    work: Option<(Work, Instant)>,
    show: Spring,
    turned: f32,
    place: Option<(f32, f32)>,
    waiting: Option<Task<()>>,
}

impl Default for Busy {
    fn default() -> Self {
        Self {
            work: None,
            show: Spring::share(0.0, 0.4),
            turned: 0.0,
            place: None,
            waiting: None,
        }
    }
}

impl Busy {
    pub fn advance(&mut self, beat: Beat) -> bool {
        let is_shown = self.show.value() > 0.0 || self.show.target() > 0.0;
        if !is_shown {
            return false;
        }
        self.turned = (self.turned + beat.seconds) % (SECONDS_PER_TURN * SECONDS_PER_PULSE * 100.0);
        self.show.advance(beat.for_fading());
        true
    }
}

impl Recto {
    pub fn busy_opacity(&self) -> f32 {
        self.busy.show.value()
    }

    pub(super) fn watch_work(
        &mut self,
        unfinished: Option<(usize, (f32, f32))>,
        scene: &Scene,
        cx: &mut Context<Self>,
    ) {
        let now = cx.background_executor().now();
        let side = self.chrome.side.value();
        let middle = (
            side + (scene.room.width - side) / 2.0,
            scene.room.height * 0.46,
        );
        let found = self
            .current_tab()
            .and_then(|tab: &Tab| match (&tab.stage, unfinished) {
                (Stage::Opening, _) => Some((Work::Opening(tab.id), middle)),
                (Stage::Open(_), Some((page, at))) => Some((Work::Drawing(tab.id, page), at)),
                _ => None,
            });
        let Some((work, at)) = found else {
            self.busy.work = None;
            self.busy.waiting = None;
            self.busy.show.aim(0.0);
            return;
        };
        let since = match self.busy.work {
            Some((known, since)) if known == work => since,
            _ => {
                self.busy.waiting = Some(cx.spawn(async move |app, cx| {
                    cx.background_executor().timer(PATIENCE).await;
                    let _ = app.update(cx, |_, cx| cx.notify());
                }));
                now
            }
        };
        self.busy.work = Some((work, since));
        if now.saturating_duration_since(since) >= PATIENCE {
            self.busy.place = Some(at);
            self.busy.show.aim(1.0);
        } else if self.busy.show.value() <= 0.0 {
            self.busy.show.aim(0.0);
        }
    }

    pub(super) fn busy_sign(&self, scene: &Scene, window: &Window) -> Option<AnyElement> {
        let share = self.busy.show.value();
        let (x, y) = self.busy.place?;
        if share <= 0.0 {
            return None;
        }
        if self.busy.show.is_moving() || self.busy.show.target() > 0.0 {
            window.request_animation_frame();
        }
        let label = match self.busy.work {
            Some((Work::Opening(_), _)) => self.texts.open_running(),
            _ => self.texts.draw_running(),
        };
        let (turn, strength) = if self.still {
            let pulse = (self.busy.turned / SECONDS_PER_PULSE * TAU).cos();
            (0.0, 0.7 + 0.3 * pulse)
        } else {
            (self.busy.turned / SECONDS_PER_TURN * TAU, 1.0)
        };
        let color = faded(scene.palette.second, share * strength);
        let area = Rect::new(x - SIZE / 2.0, y - SIZE / 2.0, SIZE, SIZE);
        let ring = drawing(move |bounds, window, _| {
            let full = f64::from(TAU);
            let arc = Arc::new(
                (10.0, 10.0),
                (RADIUS, RADIUS),
                f64::from(turn),
                full * (1.0 - OPENING),
                0.0,
            );
            paint_stroked(
                &arc.to_path(0.05),
                bounds.center(),
                SCALE,
                WIDTH,
                color,
                window,
            );
        });
        Some(
            place(area)
                .id("busy")
                .role(Role::Status)
                .aria_label(label)
                .child(ring)
                .into_any_element(),
        )
    }
}
