use gpui::{SpringConfig, SpringState};
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

const SHARE_TOLERANCE: f32 = 0.002;
const PIXEL_TOLERANCE: f32 = 0.1;
const LONGEST_STEP: f32 = 0.034;
const FALLBACK_REFRESH: f32 = 1.0 / 120.0;
const FASTEST_REFRESH: f32 = 1.0 / 480.0;
const SLOWEST_REFRESH: f32 = 1.0 / 30.0;
const TOLERATED_JITTER: f32 = 0.35;

#[derive(Debug, Clone)]
pub struct Spring {
    state: SpringState,
    target: f32,
    config: SpringConfig,
    tolerance: f32,
}

impl Spring {
    pub fn share(value: f32, response: f32) -> Self {
        Self::with_tolerance(value, response, SHARE_TOLERANCE)
    }

    pub fn pixels(value: f32, response: f32) -> Self {
        Self::with_tolerance(value, response, PIXEL_TOLERANCE)
    }

    pub fn with_tolerance(value: f32, response: f32, tolerance: f32) -> Self {
        Self {
            state: SpringState {
                position: value,
                velocity: 0.0,
            },
            target: value,
            config: critically_damped(response),
            tolerance,
        }
    }

    pub fn value(&self) -> f32 {
        self.state.position
    }

    pub fn velocity(&self) -> f32 {
        self.state.velocity
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn is_moving(&self) -> bool {
        self.state.position != self.target || self.state.velocity != 0.0
    }

    pub fn aim(&mut self, target: f32) {
        self.target = target;
    }

    pub fn aim_with(&mut self, target: f32, response: f32) {
        self.target = target;
        self.config = critically_damped(response);
    }

    pub fn answer_in(&mut self, response: f32) {
        self.config = critically_damped(response);
    }

    pub fn jump(&mut self, value: f32) {
        self.target = value;
        self.state = SpringState {
            position: value,
            velocity: 0.0,
        };
    }

    pub fn jump_keeping_speed(&mut self, value: f32) {
        self.state.position = value;
    }

    pub fn carry(&mut self, distance: f32) {
        self.state.position += distance;
        self.target += distance;
    }

    pub fn push(&mut self, velocity: f32) {
        self.state.velocity = velocity;
    }

    pub fn stretch(&mut self, factor: f32) {
        self.state.position *= factor;
        self.state.velocity *= factor;
        self.target *= factor;
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        if !self.is_moving() {
            return false;
        }
        if beat.instant {
            self.jump(self.target);
            return true;
        }
        self.state = self.config.step(self.state, self.target, beat.seconds);
        if self
            .config
            .is_settled(self.state, self.target, self.tolerance)
        {
            self.jump(self.target);
        }
        true
    }
}

fn critically_damped(response: f32) -> SpringConfig {
    let frequency = TAU / response;
    SpringConfig::new(frequency * frequency, 2.0 * frequency, 1.0)
}

pub fn advance_all<'a>(springs: impl IntoIterator<Item = &'a mut Spring>, beat: Beat) -> bool {
    let mut moving = false;
    for spring in springs {
        moving |= spring.advance(beat);
    }
    moving
}

#[derive(Debug, Clone, Copy)]
pub struct Beat {
    pub seconds: f32,
    pub instant: bool,
}

impl Beat {
    pub fn for_fading(self) -> Self {
        Self {
            instant: self.instant && self.seconds <= 0.0,
            ..self
        }
    }
}

#[derive(Debug, Default)]
pub struct Metronome {
    previous: Option<Instant>,
    behind: f32,
}

impl Metronome {
    pub fn beat(&mut self, now: Instant, refresh: Option<Duration>) -> f32 {
        let refresh = refresh.map_or(FALLBACK_REFRESH, |refresh| {
            refresh
                .as_secs_f32()
                .clamp(FASTEST_REFRESH, SLOWEST_REFRESH)
        });
        let Some(previous) = self.previous.replace(now) else {
            self.behind = 0.0;
            return refresh;
        };
        let elapsed = now.saturating_duration_since(previous).as_secs_f32();
        if elapsed >= LONGEST_STEP {
            self.behind = 0.0;
            return LONGEST_STEP;
        }
        let due = elapsed + self.behind;
        let whole = (due / refresh).round() * refresh;
        let seconds = if whole > 0.0 && (due - whole).abs() < refresh * TOLERATED_JITTER {
            whole
        } else {
            due.max(0.0)
        };
        self.behind = due - seconds;
        seconds
    }

    pub fn rest(&mut self) {
        self.previous = None;
    }
}

pub fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

pub fn unit(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Beat = Beat {
        seconds: 1.0 / 120.0,
        instant: false,
    };

    fn run(spring: &mut Spring, frames: usize) -> Vec<f32> {
        (0..frames)
            .map(|_| {
                spring.advance(FRAME);
                spring.value()
            })
            .collect()
    }

    #[test]
    fn reaches_its_target_without_overshoot() {
        let mut spring = Spring::share(0.0, 0.4);
        spring.aim(1.0);
        let values = run(&mut spring, 200);
        assert!(values.is_sorted());
        assert!(values.iter().all(|value| *value <= 1.0));
        assert_eq!(spring.value(), 1.0);
        assert!(!spring.is_moving());
    }

    #[test]
    fn keeps_position_and_speed_when_interrupted() {
        let mut spring = Spring::pixels(0.0, 0.4);
        spring.aim(300.0);
        run(&mut spring, 12);
        let (position, velocity) = (spring.value(), spring.velocity());
        spring.aim(0.0);
        assert_eq!((spring.value(), spring.velocity()), (position, velocity));
        spring.advance(FRAME);
        assert!(spring.value() > position);
        run(&mut spring, 200);
        assert_eq!(spring.value(), 0.0);
    }

    #[test]
    fn follows_the_same_curve_at_any_frame_rate() {
        let (mut fine, mut coarse) = (Spring::share(0.0, 0.42), Spring::share(0.0, 0.42));
        fine.aim(1.0);
        coarse.aim(1.0);
        run(&mut fine, 12);
        for _ in 0..3 {
            coarse.advance(Beat {
                seconds: 4.0 / 120.0,
                instant: false,
            });
        }
        assert!((fine.value() - coarse.value()).abs() < 1e-4);
    }

    #[test]
    fn arrives_at_once_when_motion_is_reduced() {
        let mut spring = Spring::share(0.0, 0.42);
        spring.aim(1.0);
        spring.advance(Beat {
            seconds: 0.0,
            instant: true,
        });
        assert_eq!(spring.value(), 1.0);
    }

    #[test]
    fn evens_out_small_jitter_without_losing_time() {
        let mut metronome = Metronome::default();
        let refresh = Duration::from_micros(8333);
        let start = Instant::now();
        metronome.beat(start, Some(refresh));
        let mut played = 0.0;
        for frame in 1..=120_u32 {
            let jitter = if frame % 2 == 0 { 900 } else { 0 };
            let now = start + refresh * frame + Duration::from_micros(jitter);
            let step = metronome.beat(now, Some(refresh));
            assert!((step - refresh.as_secs_f32()).abs() < 1e-5);
            played += step;
        }
        assert!((played - 1.0).abs() < 0.01);
    }
}
