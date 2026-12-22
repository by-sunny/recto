use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

pub(crate) type Place = (f32, f32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Slab {
    pub(crate) center: Place,
    pub(crate) along: Place,
    pub(crate) length: f32,
    pub(crate) height: f32,
}

impl Slab {
    pub(crate) fn down(&self) -> Place {
        (-self.along.1, self.along.0)
    }

    pub(crate) fn angle(&self) -> f32 {
        self.along.1.atan2(self.along.0)
    }

    pub(crate) fn elongation(&self) -> f32 {
        self.length / self.height.max(f32::MIN_POSITIVE)
    }

    pub(crate) fn turned(&self, quarters: u8) -> Self {
        let (x, y) = self.along;
        let along = match quarters % 4 {
            0 => (x, y),
            1 => (-y, x),
            2 => (-x, -y),
            _ => (y, -x),
        };
        let (length, height) = if quarters.is_multiple_of(2) {
            (self.length, self.height)
        } else {
            (self.height, self.length)
        };
        Self {
            along,
            length,
            height,
            ..*self
        }
    }

    pub(crate) fn grown(&self, by: f32) -> Self {
        Self {
            length: self.length + 2.0 * by,
            height: self.height + 2.0 * by,
            ..*self
        }
    }

    pub(crate) fn scaled(&self, across: f32, down: f32) -> Self {
        let along = (self.along.0 * across, self.along.1 * down);
        let stretch = along.0.hypot(along.1);
        let side = self.down();
        Self {
            center: (self.center.0 * across, self.center.1 * down),
            along: (along.0 / stretch, along.1 / stretch),
            length: self.length * stretch,
            height: self.height * (side.0 * across).hypot(side.1 * down),
        }
    }

    pub(crate) fn point(&self, along: f32, down: f32) -> Place {
        let side = self.down();
        (
            self.center.0 + along * self.along.0 + down * side.0,
            self.center.1 + along * self.along.1 + down * side.1,
        )
    }
}

pub(crate) fn hull_of(mut points: Vec<Place>) -> Vec<Place> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turns_left = |chain: &[Place], next: Place| match chain {
        [.., from, over] => {
            (over.0 - from.0) * (next.1 - from.1) - (over.1 - from.1) * (next.0 - from.0) > 0.0
        }
        _ => true,
    };
    let half = |points: &mut dyn Iterator<Item = Place>| {
        let mut chain: Vec<Place> = Vec::new();
        for point in points {
            while !turns_left(&chain, point) {
                chain.pop();
            }
            chain.push(point);
        }
        chain.pop();
        chain
    };
    let mut hull = half(&mut points.iter().copied());
    hull.extend(half(&mut points.iter().rev().copied()));
    hull
}

pub(crate) fn slab_along(hull: &[Place], along: Place) -> Slab {
    let side = (-along.1, along.0);
    let (mut start, mut end) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
    for point in hull {
        let forward = point.0 * along.0 + point.1 * along.1;
        let across = point.0 * side.0 + point.1 * side.1;
        (start, end) = (start.min(forward), end.max(forward));
        (top, bottom) = (top.min(across), bottom.max(across));
    }
    let (forward, across) = ((start + end) / 2.0, (top + bottom) / 2.0);
    Slab {
        center: (
            forward * along.0 + across * side.0,
            forward * along.1 + across * side.1,
        ),
        along,
        length: end - start,
        height: bottom - top,
    }
}

pub(crate) fn tightest_slab(hull: &[Place]) -> Option<Slab> {
    if hull.is_empty() {
        return None;
    }
    let mut best = slab_along(hull, (1.0, 0.0));
    for (index, from) in hull.iter().enumerate() {
        let to = hull[(index + 1) % hull.len()];
        let (x, y) = (to.0 - from.0, to.1 - from.1);
        let length = x.hypot(y);
        if length < f32::EPSILON {
            continue;
        }
        let slab = slab_along(hull, (x / length, y / length));
        if slab.length * slab.height < best.length * best.height * 0.999 {
            best = slab;
        }
    }
    if best.height > best.length {
        best = best.turned(1);
    }
    Some(facing_right(best))
}

fn facing_right(slab: Slab) -> Slab {
    let angle = slab.angle();
    if angle.abs() > FRAC_PI_2 + 1.0e-3 {
        slab.turned(2)
    } else {
        slab
    }
}

pub(crate) fn direction_of(angle: f32) -> Place {
    (angle.cos(), angle.sin())
}

pub(crate) fn skew_of(angle: f32) -> f32 {
    let turned = (angle + FRAC_PI_4).rem_euclid(FRAC_PI_2) - FRAC_PI_4;
    if turned < -FRAC_PI_4 + 1.0e-4 {
        FRAC_PI_4
    } else {
        turned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(center: Place, angle: f32, length: f32, height: f32) -> Slab {
        Slab {
            center,
            along: direction_of(angle),
            length,
            height,
        }
    }

    fn corners(slab: &Slab) -> Vec<Place> {
        let (half, up) = (slab.length / 2.0, slab.height / 2.0);
        vec![
            slab.point(-half, -up),
            slab.point(half, -up),
            slab.point(half, up),
            slab.point(-half, up),
            slab.point(0.0, 0.0),
        ]
    }

    fn is_near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn tilted_rectangles_are_found_again() {
        for degrees in [-80.0_f32, -30.0, -2.0, 0.0, 5.0, 44.0, 89.0] {
            let wanted = rectangle((50.0, 40.0), degrees.to_radians(), 60.0, 8.0);
            let found = tightest_slab(&hull_of(corners(&wanted))).unwrap();
            assert!(is_near(found.length, 60.0), "{degrees}: {found:?}");
            assert!(is_near(found.height, 8.0), "{degrees}: {found:?}");
            assert!(
                is_near(found.angle(), wanted.angle()),
                "{degrees}: {found:?}"
            );
            assert!(is_near(found.center.0, 50.0) && is_near(found.center.1, 40.0));
        }
    }

    #[test]
    fn degenerate_shapes_have_a_slab_too() {
        assert!(tightest_slab(&[]).is_none());
        let point = tightest_slab(&hull_of(vec![(3.0, 4.0); 5])).unwrap();
        assert_eq!((point.length, point.height), (0.0, 0.0));
        let line = tightest_slab(&hull_of(vec![(0.0, 0.0), (10.0, 0.0), (5.0, 0.0)])).unwrap();
        assert!(is_near(line.length, 10.0) && is_near(line.height, 0.0));
    }

    #[test]
    fn turning_and_scaling_keep_the_same_area() {
        let slab = rectangle((10.0, 20.0), 0.3, 40.0, 10.0);
        let turned = slab.turned(1);
        assert_eq!((turned.length, turned.height), (10.0, 40.0));
        assert!(is_near(turned.turned(3).angle(), slab.angle()));
        let doubled = slab.scaled(2.0, 2.0);
        assert!(is_near(doubled.length, 80.0) && is_near(doubled.height, 20.0));
        assert!(is_near(doubled.center.0, 20.0) && is_near(doubled.angle(), 0.3));
    }

    #[test]
    fn skew_ignores_quarter_turns() {
        for quarter in 0..4 {
            let angle = 0.1 + FRAC_PI_2 * quarter as f32;
            assert!(is_near(skew_of(angle), 0.1));
        }
    }
}
