use crate::chrome::Rect;
use crate::motion::{Beat, Spring, advance_all};

const RESPONSE: f32 = 0.32;
const HURRIED_RESPONSE: f32 = 0.24;

#[derive(Debug)]
pub struct Growth {
    x: Spring,
    y: Spring,
    right: Spring,
    bottom: Spring,
}

impl Default for Growth {
    fn default() -> Self {
        Self {
            x: Spring::pixels(0.0, RESPONSE),
            y: Spring::pixels(0.0, RESPONSE),
            right: Spring::pixels(0.0, RESPONSE),
            bottom: Spring::pixels(0.0, RESPONSE),
        }
    }
}

impl Growth {
    pub fn jump(&mut self, to: Rect) {
        for edge in [&mut self.x, &mut self.y, &mut self.right, &mut self.bottom] {
            edge.answer_in(RESPONSE);
        }
        self.x.jump(to.x);
        self.y.jump(to.y);
        self.right.jump(to.right());
        self.bottom.jump(to.bottom());
    }

    pub fn aim(&mut self, to: Rect) {
        self.x.aim(to.x);
        self.y.aim(to.y);
        self.right.aim(to.right());
        self.bottom.aim(to.bottom());
    }

    pub fn hurry(&mut self) {
        for edge in [&mut self.x, &mut self.y, &mut self.right, &mut self.bottom] {
            edge.answer_in(HURRIED_RESPONSE);
        }
    }

    pub fn is_moving(&self) -> bool {
        self.x.is_moving() || self.bottom.is_moving()
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let edges = [&mut self.x, &mut self.y, &mut self.right, &mut self.bottom];
        advance_all(edges, beat)
    }

    pub fn goal(&self) -> Rect {
        let (x, y) = (self.x.target(), self.y.target());
        Rect::new(x, y, self.right.target() - x, self.bottom.target() - y)
    }

    pub fn bounds(&self) -> Rect {
        let (x, y) = (self.x.value(), self.y.value());
        Rect::new(
            x,
            y,
            (self.right.value() - x).max(0.0),
            (self.bottom.value() - y).max(0.0),
        )
    }
}
