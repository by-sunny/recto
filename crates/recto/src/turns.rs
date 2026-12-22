use recto_document::{PagePoint, PageRect, PageSize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Turns {
    #[default]
    None,
    Right,
    Over,
    Left,
}

impl Turns {
    const ALL: [Self; 4] = [Self::None, Self::Right, Self::Over, Self::Left];

    pub fn from_quarters(quarters: i64) -> Self {
        Self::ALL[quarters.rem_euclid(4) as usize]
    }

    pub fn quarters(self) -> i64 {
        self as i64
    }

    pub fn to_the_right(self) -> Self {
        Self::from_quarters(self.quarters() + 1)
    }

    pub fn to_the_left(self) -> Self {
        Self::from_quarters(self.quarters() - 1)
    }

    pub fn lies_down(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }

    pub fn size(self, page: PageSize) -> PageSize {
        if self.lies_down() {
            PageSize {
                width: page.height,
                height: page.width,
            }
        } else {
            page
        }
    }

    pub fn shown_point(self, point: PagePoint, page: PageSize) -> PagePoint {
        let PagePoint { x, y } = point;
        let (x, y) = match self {
            Self::None => (x, y),
            Self::Right => (page.height - y, x),
            Self::Over => (page.width - x, page.height - y),
            Self::Left => (y, page.width - x),
        };
        PagePoint { x, y }
    }

    pub fn shown_way(self, x: f32, y: f32) -> (f32, f32) {
        match self {
            Self::None => (x, y),
            Self::Right => (-y, x),
            Self::Over => (-x, -y),
            Self::Left => (y, -x),
        }
    }

    pub fn page_way(self, x: f32, y: f32) -> (f32, f32) {
        Self::from_quarters(-self.quarters()).shown_way(x, y)
    }

    pub fn page_point(self, shown: PagePoint, page: PageSize) -> PagePoint {
        Self::from_quarters(-self.quarters()).shown_point(shown, self.size(page))
    }

    pub fn shown_rect(self, area: PageRect, page: PageSize) -> PageRect {
        let corner = |x, y| self.shown_point(PagePoint { x, y }, page);
        PageRect::from_corners(corner(area.left, area.top), corner(area.right, area.bottom))
    }

    pub fn page_rect(self, shown: PageRect, page: PageSize) -> PageRect {
        Self::from_quarters(-self.quarters()).shown_rect(shown, self.size(page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: PageSize = PageSize {
        width: 600.0,
        height: 800.0,
    };

    #[test]
    fn a_turn_to_the_right_brings_the_left_edge_to_the_top() {
        let top_left = Turns::Right.shown_point(PagePoint { x: 0.0, y: 0.0 }, PAGE);
        assert_eq!((top_left.x, top_left.y), (800.0, 0.0));
        let bottom_left = Turns::Right.shown_point(PagePoint { x: 0.0, y: 800.0 }, PAGE);
        assert_eq!((bottom_left.x, bottom_left.y), (0.0, 0.0));
        assert_eq!(Turns::Right.size(PAGE).width, 800.0);
    }

    #[test]
    fn every_turn_can_be_undone() {
        for turns in Turns::ALL {
            let point = PagePoint { x: 120.0, y: 35.0 };
            let shown = turns.shown_point(point, PAGE);
            let size = turns.size(PAGE);
            assert!(shown.x >= 0.0 && shown.x <= size.width);
            assert!(shown.y >= 0.0 && shown.y <= size.height);
            let back = turns.page_point(shown, PAGE);
            assert_eq!((back.x, back.y), (point.x, point.y));
            let area = PageRect {
                left: 10.0,
                top: 20.0,
                right: 110.0,
                bottom: 60.0,
            };
            assert_eq!(turns.page_rect(turns.shown_rect(area, PAGE), PAGE), area);
        }
        assert_eq!(Turns::None.to_the_left(), Turns::Left);
        assert_eq!(Turns::Left.to_the_right(), Turns::None);
        assert_eq!(Turns::from_quarters(i64::MIN), Turns::None);
    }
}
