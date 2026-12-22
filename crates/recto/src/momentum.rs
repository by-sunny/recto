use crate::motion::Beat;
use std::time::{Duration, Instant};

pub const COASTING_TIME: f64 = 0.325;
const SLOWEST_COASTING: f64 = 24.0;
const SLOWEST_THROW: f64 = 180.0;
const FASTEST_THROW: f64 = 12_000.0;
const LIFTED_AFTER: Duration = Duration::from_millis(22);
const REMEMBERED_TOUCH: Duration = Duration::from_millis(48);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
}

impl Spot {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub fn times(self, factor: f64) -> Self {
        Self::new(self.x * factor, self.y * factor)
    }

    pub fn plus(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

#[derive(Debug, Clone, Copy)]
struct Touch {
    at: Instant,
    distance: Spot,
}

#[derive(Debug, Clone, Default)]
pub struct Momentum {
    touches: Vec<Touch>,
    coasting: Option<Spot>,
}

impl Momentum {
    pub fn touch(&mut self, distance: Spot, now: Instant) {
        self.coasting = None;
        self.touches
            .retain(|touch| now.saturating_duration_since(touch.at) < REMEMBERED_TOUCH);
        self.touches.push(Touch { at: now, distance });
    }

    pub fn stop(&mut self) {
        self.touches.clear();
        self.coasting = None;
    }

    pub fn is_active(&self) -> bool {
        self.coasting.is_some() || !self.touches.is_empty()
    }

    pub fn speed(&self) -> Option<Spot> {
        self.coasting
    }

    pub fn advance(&mut self, beat: Beat, now: Instant) -> Option<Spot> {
        if let Some(speed) = self.lifted(now)
            && !beat.instant
            && speed.length() >= SLOWEST_THROW
        {
            self.coasting = Some(speed.times((FASTEST_THROW / speed.length()).min(1.0)));
        }
        let speed = self.coasting?;
        let slowed = (-f64::from(beat.seconds) / COASTING_TIME).exp();
        let next = speed.times(slowed);
        self.coasting = (next.length() > SLOWEST_COASTING).then_some(next);
        Some(speed.times(COASTING_TIME * (1.0 - slowed)))
    }

    pub fn lifted(&mut self, now: Instant) -> Option<Spot> {
        let (first, last) = (self.touches.first()?, self.touches.last()?);
        if now.saturating_duration_since(last.at) < LIFTED_AFTER {
            return None;
        }
        let time = last.at.saturating_duration_since(first.at).as_secs_f64();
        let distance = self
            .touches
            .iter()
            .skip(1)
            .fold(Spot::new(0.0, 0.0), |sum, touch| sum.plus(touch.distance));
        self.touches.clear();
        Some(if time > 0.0 {
            distance.times(1.0 / time)
        } else {
            Spot::new(0.0, 0.0)
        })
    }
}
