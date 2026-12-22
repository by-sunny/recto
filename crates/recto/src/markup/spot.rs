use crate::turns::Turns;
use gpui::{Bounds, Pixels, Point, point, px};
use recto_document::{PagePoint, PageRect, PageSize};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSpot {
    pub origin: Point<Pixels>,
    pub per_point: f32,
    pub turns: Turns,
    pub size: PageSize,
    pub dark: bool,
}

impl PageSpot {
    pub fn upright(origin: Point<Pixels>, per_point: f32, dark: bool) -> Self {
        Self {
            origin,
            per_point,
            turns: Turns::None,
            size: PageSize {
                width: 0.0,
                height: 0.0,
            },
            dark,
        }
    }

    pub fn window_point(&self, x: f32, y: f32) -> Point<Pixels> {
        let shown = self.turns.shown_point(PagePoint { x, y }, self.size);
        point(
            self.origin.x + px(shown.x * self.per_point),
            self.origin.y + px(shown.y * self.per_point),
        )
    }

    pub fn window_area(&self, area: PageRect) -> Bounds<Pixels> {
        let one = self.window_point(area.left, area.top);
        let other = self.window_point(area.right, area.bottom);
        Bounds::from_corners(
            point(one.x.min(other.x), one.y.min(other.y)),
            point(one.x.max(other.x), one.y.max(other.y)),
        )
    }

    pub fn window_way(&self, x: f32, y: f32) -> Point<Pixels> {
        let (x, y) = self.turns.shown_way(x, y);
        point(px(x * self.per_point), px(y * self.per_point))
    }

    pub fn page_point(&self, position: Point<Pixels>) -> PagePoint {
        let shown = PagePoint {
            x: (position.x - self.origin.x).as_f32() / self.per_point,
            y: (position.y - self.origin.y).as_f32() / self.per_point,
        };
        self.turns.page_point(shown, self.size)
    }

    pub fn page_area(&self, area: Bounds<Pixels>) -> PageRect {
        PageRect::from_corners(
            self.page_point(area.origin),
            self.page_point(area.bottom_right()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: PageSize = PageSize {
        width: 600.0,
        height: 800.0,
    };

    fn spots() -> [PageSpot; 4] {
        [0, 1, 2, 3].map(|quarters| PageSpot {
            turns: Turns::from_quarters(quarters),
            size: SIZE,
            ..PageSpot::upright(point(px(40.0), px(70.0)), 1.5, false)
        })
    }

    #[test]
    fn there_and_back_ends_at_the_same_place() {
        for spot in spots() {
            let at = spot.page_point(spot.window_point(120.0, 310.0));
            assert!((at.x - 120.0).abs() < 1e-3 && (at.y - 310.0).abs() < 1e-3);
            let area = PageRect {
                left: 50.0,
                top: 60.0,
                right: 250.0,
                bottom: 90.0,
            };
            let shown = spot.window_area(area);
            assert!(shown.size.width > px(0.0) && shown.size.height > px(0.0));
            let back = spot.page_area(shown);
            assert!((back.left - area.left).abs() < 1e-3);
            assert!((back.bottom - area.bottom).abs() < 1e-3);
        }
    }

    #[test]
    fn a_way_turns_with_the_page() {
        let ways = spots().map(|spot| spot.window_way(10.0, 0.0));
        assert_eq!(ways[0], point(px(15.0), px(0.0)));
        assert_eq!(ways[1], point(px(0.0), px(15.0)));
        assert_eq!(ways[2], point(px(-15.0), px(0.0)));
        assert_eq!(ways[3], point(px(0.0), px(-15.0)));
    }
}
