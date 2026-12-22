use crate::momentum::Spot;
use crate::motion::{Beat, Spring};
use std::collections::BTreeMap;

const RESPONSE: f32 = 0.46;
const PIXELS: f32 = 0.2;
const GROWTH: f32 = 0.0005;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leaf {
    pub center: Spot,
    pub zoom: f64,
}

#[derive(Debug, Clone)]
struct Drift {
    across: Spring,
    down: Spring,
    growth: Spring,
}

impl Drift {
    fn springs(&mut self) -> [&mut Spring; 3] {
        [&mut self.across, &mut self.down, &mut self.growth]
    }
}

#[derive(Debug, Clone, Default)]
pub struct Drifts {
    moves: BTreeMap<usize, Drift>,
}

fn restarted(before: Option<&Spring>, distance: f64, tolerance: f32) -> Spring {
    let mut spring = Spring::with_tolerance(distance as f32, RESPONSE, tolerance);
    spring.push(before.map_or(0.0, Spring::velocity));
    spring.aim(0.0);
    spring
}

impl Drifts {
    pub fn start(&mut self, page: usize, from: Leaf, to: Leaf, farthest: f64) {
        let distance = Spot::new(from.center.x - to.center.x, from.center.y - to.center.y);
        let shortened = distance.times((farthest / distance.length().max(1.0)).min(1.0));
        let before = self.moves.get(&page);
        let drift = Drift {
            across: restarted(before.map(|drift| &drift.across), shortened.x, PIXELS),
            down: restarted(before.map(|drift| &drift.down), shortened.y, PIXELS),
            growth: restarted(
                before.map(|drift| &drift.growth),
                (from.zoom / to.zoom).log2(),
                GROWTH,
            ),
        };
        self.moves.insert(page, drift);
    }

    pub fn shown(&self, page: usize, rest: Leaf) -> Leaf {
        self.moves.get(&page).map_or(rest, |drift| Leaf {
            center: Spot::new(
                rest.center.x + f64::from(drift.across.value()),
                rest.center.y + f64::from(drift.down.value()),
            ),
            zoom: rest.zoom * f64::from(drift.growth.value()).exp2(),
        })
    }

    pub fn pages(&self) -> impl Iterator<Item = usize> {
        self.moves.keys().copied()
    }

    pub fn is_moving(&self) -> bool {
        !self.moves.is_empty()
    }

    pub fn stop(&mut self) {
        self.moves.clear();
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let moving = self.is_moving();
        self.moves.retain(|_, drift| {
            let mut goes_on = false;
            for spring in drift.springs() {
                spring.advance(beat);
                goes_on |= spring.is_moving();
            }
            goes_on
        });
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Beat = Beat {
        seconds: 1.0 / 120.0,
        instant: false,
    };

    fn leaf(x: f64, y: f64, zoom: f64) -> Leaf {
        Leaf {
            center: Spot::new(x, y),
            zoom,
        }
    }

    #[test]
    fn a_page_starts_at_its_old_place_and_arrives_at_the_new_one() {
        let mut drifts = Drifts::default();
        let (from, to) = (leaf(400.0, 900.0, 1.0), leaf(700.0, 300.0, 0.5));
        drifts.start(3, from, to, 5000.0);
        let shown = drifts.shown(3, to);
        assert!((shown.center.y - 900.0).abs() < 0.01 && (shown.zoom - 1.0).abs() < 1e-6);
        while drifts.advance(FRAME) {}
        assert_eq!(drifts.shown(3, to), to);
    }

    #[test]
    fn a_change_of_plan_keeps_place_and_speed() {
        let mut drifts = Drifts::default();
        let to = leaf(700.0, 300.0, 0.5);
        drifts.start(0, leaf(400.0, 900.0, 1.0), to, 5000.0);
        let mut last = drifts.shown(0, to);
        let mut step = 0.0;
        for _ in 0..12 {
            drifts.advance(FRAME);
            let shown = drifts.shown(0, to);
            step = shown.center.y - last.center.y;
            last = shown;
        }
        let back = leaf(400.0, 900.0, 1.0);
        drifts.start(0, last, back, 5000.0);
        assert!((drifts.shown(0, back).center.y - last.center.y).abs() < 0.01);
        drifts.advance(FRAME);
        let next = drifts.shown(0, back).center.y - last.center.y;
        assert!(
            (next - step).abs() < step.abs() * 0.25,
            "{next} after {step}"
        );
    }

    #[test]
    fn pages_from_far_away_come_from_nearby() {
        let mut drifts = Drifts::default();
        let to = leaf(0.0, 0.0, 1.0);
        drifts.start(9, leaf(0.0, -90_000.0, 1.0), to, 1000.0);
        assert!((drifts.shown(9, to).center.y + 1000.0).abs() < 0.1);
    }
}
