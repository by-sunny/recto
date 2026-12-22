use recto_document::{PagePoint, PageRect};

const AXIS_TOLERANCE: f32 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextQuad {
    pub top_start: PagePoint,
    pub top_end: PagePoint,
    pub bottom_end: PagePoint,
    pub bottom_start: PagePoint,
}

impl TextQuad {
    pub fn corners(&self) -> [PagePoint; 4] {
        [
            self.top_start,
            self.top_end,
            self.bottom_end,
            self.bottom_start,
        ]
    }

    pub fn bounds(&self) -> PageRect {
        PageRect::from_corners(self.top_start, self.bottom_end)
            .union(&PageRect::from_corners(self.top_end, self.bottom_start))
    }

    pub fn is_axis_aligned(&self) -> bool {
        let straight = |from: PagePoint, to: PagePoint| {
            (from.x - to.x).abs() < AXIS_TOLERANCE || (from.y - to.y).abs() < AXIS_TOLERANCE
        };
        straight(self.top_start, self.top_end) && straight(self.top_start, self.bottom_start)
    }

    pub fn contains(&self, point: PagePoint) -> bool {
        let corners = self.corners();
        let side = |index: usize| {
            let from = corners[index];
            let to = corners[(index + 1) % 4];
            (to.x - from.x) * (point.y - from.y) - (to.y - from.y) * (point.x - from.x)
        };
        let sides = [side(0), side(1), side(2), side(3)];
        sides.iter().all(|&side| side >= 0.0) || sides.iter().all(|&side| side <= 0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Tilt {
    pub(crate) slope: f32,
    pub(crate) pivot: f32,
}

impl Tilt {
    pub(crate) fn at(&self, along: f32) -> f32 {
        self.slope * (along - self.pivot)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    pub(crate) direction: (f32, f32),
    pub(crate) down: (f32, f32),
}

impl Frame {
    pub(crate) fn new(direction: (f32, f32), mirrored: bool) -> Self {
        let down = if mirrored {
            (direction.1, -direction.0)
        } else {
            (-direction.1, direction.0)
        };
        Self { direction, down }
    }

    pub(crate) fn along(&self, x: f32, y: f32) -> f32 {
        x * self.direction.0 + y * self.direction.1
    }

    pub(crate) fn across(&self, x: f32, y: f32) -> f32 {
        x * self.down.0 + y * self.down.1
    }

    pub(crate) fn point(&self, along: f32, across: f32) -> PagePoint {
        PagePoint {
            x: along * self.direction.0 + across * self.down.0,
            y: along * self.direction.1 + across * self.down.1,
        }
    }

    pub(crate) fn quad(&self, start: f32, end: f32, top: f32, bottom: f32) -> TextQuad {
        self.tilted_quad((start, end), (top, bottom), Tilt::default())
    }

    pub(crate) fn tilted_quad(
        &self,
        (start, end): (f32, f32),
        (top, bottom): (f32, f32),
        tilt: Tilt,
    ) -> TextQuad {
        let (first, last) = (tilt.at(start), tilt.at(end));
        TextQuad {
            top_start: self.point(start, top + first),
            top_end: self.point(end, top + last),
            bottom_end: self.point(end, bottom + last),
            bottom_start: self.point(start, bottom + first),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_convert_back_and_forth() {
        for mirrored in [false, true] {
            let angle = 0.7_f32;
            let frame = Frame::new((angle.cos(), angle.sin()), mirrored);
            let point = PagePoint { x: 31.0, y: 77.0 };
            let restored = frame.point(
                frame.along(point.x, point.y),
                frame.across(point.x, point.y),
            );
            assert!((restored.x - point.x).abs() < 0.001);
            assert!((restored.y - point.y).abs() < 0.001);
        }
    }

    #[test]
    fn quads_know_their_bounds_and_contents() {
        let upright = Frame::new((1.0, 0.0), false).quad(10.0, 50.0, 20.0, 30.0);
        assert!(upright.is_axis_aligned());
        assert_eq!(
            upright.bounds(),
            PageRect {
                left: 10.0,
                top: 20.0,
                right: 50.0,
                bottom: 30.0
            }
        );
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let tilted = Frame::new((half, half), false).quad(0.0, 100.0, 0.0, 10.0);
        assert!(!tilted.is_axis_aligned());
        assert!(tilted.contains(PagePoint { x: 30.0, y: 35.0 }));
        assert!(!tilted.contains(PagePoint { x: 35.0, y: 30.0 }));
    }
}
