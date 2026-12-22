use hayro_syntax::page::Page;
use kurbo::{Affine, Point, Rect};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PagePoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl PageRect {
    pub fn from_corners(first: PagePoint, second: PagePoint) -> Self {
        Self {
            left: first.x.min(second.x),
            top: first.y.min(second.y),
            right: first.x.max(second.x),
            bottom: first.y.max(second.y),
        }
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    pub fn contains(&self, point: PagePoint) -> bool {
        point.x >= self.left
            && point.x <= self.right
            && point.y >= self.top
            && point.y <= self.bottom
    }

    pub fn union(&self, other: &Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PageGeometry {
    size: PageSize,
    to_page: Affine,
    to_user_space: Affine,
}

impl PageGeometry {
    pub(crate) fn of(page: &Page<'_>) -> Self {
        let (width, height) = page.render_dimensions();
        let to_page = Affine::new(page.initial_transform(true).as_coeffs());
        Self {
            size: PageSize { width, height },
            to_page,
            to_user_space: to_page.inverse(),
        }
    }

    pub fn size(&self) -> PageSize {
        self.size
    }

    pub fn user_space_to_page(&self) -> Affine {
        self.to_page
    }

    pub fn page_to_user_space(&self) -> Affine {
        self.to_user_space
    }

    pub fn point_to_page(&self, user_space: Point) -> PagePoint {
        let point = self.to_page * user_space;
        PagePoint {
            x: point.x as f32,
            y: point.y as f32,
        }
    }

    pub fn rect_to_page(&self, user_space: Rect) -> PageRect {
        PageRect::from_corners(
            self.point_to_page(Point::new(user_space.x0, user_space.y0)),
            self.point_to_page(Point::new(user_space.x1, user_space.y1)),
        )
    }

    pub fn point_to_user_space(&self, point: PagePoint) -> Point {
        self.to_user_space * Point::new(point.x.into(), point.y.into())
    }

    pub fn rect_to_user_space(&self, rect: PageRect) -> Rect {
        Rect::from_points(
            self.point_to_user_space(PagePoint {
                x: rect.left,
                y: rect.top,
            }),
            self.point_to_user_space(PagePoint {
                x: rect.right,
                y: rect.bottom,
            }),
        )
    }
}
