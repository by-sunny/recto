use crate::momentum::{Momentum, Spot};
use crate::motion::{Beat, Spring};
use std::time::Instant;

const WHEEL_RESPONSE: f32 = 0.24;
const GLIDE_RESPONSE: f32 = 0.5;
const TOLERANCE: f32 = 0.3;
const LONGEST_GLIDE: f64 = 1600.0;

#[derive(Debug)]
pub struct Scroller {
    position: f64,
    length: f64,
    view: f64,
    glide: Option<(f64, Spring)>,
    momentum: Momentum,
}

impl Default for Scroller {
    fn default() -> Self {
        Self {
            position: 0.0,
            length: 0.0,
            view: 0.0,
            glide: None,
            momentum: Momentum::default(),
        }
    }
}

impl Scroller {
    pub fn position(&self) -> f64 {
        self.position
    }

    pub fn goal(&self) -> f64 {
        self.glide.as_ref().map_or(self.position, |(goal, _)| *goal)
    }

    pub fn view(&self) -> f64 {
        self.view
    }

    pub fn length(&self) -> f64 {
        self.length
    }

    pub fn measure(&mut self, length: f64, view: f64) {
        self.length = length;
        self.view = view;
        self.position = self.within(self.position);
    }

    fn within(&self, position: f64) -> f64 {
        position.clamp(0.0, (self.length - self.view).max(0.0))
    }

    pub fn drag_by(&mut self, distance: f64, now: Instant) {
        self.glide = None;
        self.momentum.touch(Spot::new(0.0, distance), now);
        self.position = self.within(self.position + distance);
    }

    pub fn roll_by(&mut self, distance: f64) {
        let from = self.glide.as_ref().map_or(self.position, |(goal, _)| *goal);
        self.glide_to(from + distance, WHEEL_RESPONSE);
    }

    pub fn roll_to(&mut self, goal: f64) {
        self.glide_to(goal, WHEEL_RESPONSE);
    }

    pub fn scroll_to(&mut self, goal: f64) {
        self.scroll_at_pace(goal, GLIDE_RESPONSE);
    }

    pub fn scroll_at_pace(&mut self, goal: f64, response: f32) {
        self.glide_to(goal, response);
    }

    pub fn flip_to(&mut self, goal: f64, response: f32) {
        let flipped = self.position + self.within(goal) - self.goal();
        self.position = self.within(flipped);
        if self.position != flipped {
            self.glide = None;
        }
        self.glide_to(goal, response);
    }

    pub fn jump_to(&mut self, goal: f64) {
        self.glide = None;
        self.momentum.stop();
        self.position = self.within(goal);
    }

    pub fn shows(&self, from: f64, to: f64) -> bool {
        let goal = self.glide.as_ref().map_or(self.position, |(goal, _)| *goal);
        from >= goal && to <= goal + self.view
    }

    fn glide_to(&mut self, goal: f64, response: f32) {
        self.momentum.stop();
        let goal = self.within(goal);
        let distance = goal - self.position;
        if distance.abs() > LONGEST_GLIDE {
            self.position = goal - LONGEST_GLIDE.copysign(distance);
        }
        let speed = self
            .glide
            .as_ref()
            .map_or(0.0, |(_, spring)| spring.velocity());
        let mut spring = Spring::with_tolerance((goal - self.position) as f32, response, TOLERANCE);
        spring.push(speed);
        spring.aim(0.0);
        self.glide = Some((goal, spring));
    }

    pub fn advance(&mut self, beat: Beat, now: Instant) -> bool {
        let mut moving = false;
        if let Some((goal, mut spring)) = self.glide.take() {
            moving = true;
            spring.advance(beat);
            self.position = self.within(goal - f64::from(spring.value()));
            if spring.is_moving() {
                self.glide = Some((goal, spring));
            }
        }
        if let Some(distance) = self.momentum.advance(beat, now) {
            moving = true;
            let wanted = self.position + distance.y;
            self.position = self.within(wanted);
            if self.position != wanted {
                self.momentum.stop();
            }
        }
        moving || self.momentum.is_active()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flipping_keeps_the_way_that_is_left() {
        let mut scroller = Scroller::default();
        scroller.measure(90_000.0, 400.0);
        let (now, beat) = (
            Instant::now(),
            Beat {
                seconds: 1.0 / 120.0,
                instant: false,
            },
        );
        scroller.scroll_to(9000.0);
        scroller.advance(beat, now);
        let left = scroller.goal() - scroller.position();
        for goal in [20_000.0, 5000.0, 60_000.0] {
            scroller.flip_to(goal, 0.5);
            assert!((scroller.goal() - scroller.position() - left).abs() < 0.01);
        }
        scroller.flip_to(0.0, 0.5);
        assert_eq!(scroller.position(), 0.0);
    }

    #[test]
    fn glides_to_a_place_and_stays_inside() {
        let mut scroller = Scroller::default();
        scroller.measure(1000.0, 400.0);
        scroller.scroll_to(5000.0);
        let now = Instant::now();
        let beat = Beat {
            seconds: 1.0 / 120.0,
            instant: false,
        };
        while scroller.advance(beat, now) {}
        assert_eq!(scroller.position(), 600.0);
        assert!(scroller.shows(700.0, 900.0));
        assert!(!scroller.shows(500.0, 900.0));
        scroller.measure(500.0, 400.0);
        assert_eq!(scroller.position(), 100.0);
    }
}
