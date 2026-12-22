use recto_document::{Document, PageSize};
use std::ops::Range;

pub const PIXELS_PER_POINT: f64 = 96.0 / 72.0;
pub const GAP: f64 = 18.0;
const SMALLEST_EDGE: f64 = 1.0;
const LARGEST_EDGE: f64 = 200_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
pub struct Arrangement {
    tops: Vec<f64>,
    pages: Vec<Extent>,
    width: f64,
    height: f64,
}

impl Arrangement {
    pub fn of(document: &Document) -> Self {
        Self::from_sizes((0..document.page_count()).filter_map(|page| document.page_size(page)))
    }

    pub fn from_sizes(sizes: impl IntoIterator<Item = PageSize>) -> Self {
        let mut arrangement = Self {
            tops: Vec::new(),
            pages: Vec::new(),
            width: 0.0,
            height: 0.0,
        };
        for size in sizes {
            let extent = Extent {
                width: edge(size.width),
                height: edge(size.height),
            };
            if !arrangement.pages.is_empty() {
                arrangement.height += GAP;
            }
            arrangement.tops.push(arrangement.height);
            arrangement.pages.push(extent);
            arrangement.height += extent.height;
            arrangement.width = arrangement.width.max(extent.width);
        }
        arrangement
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    pub fn height(&self) -> f64 {
        self.height
    }

    pub fn page(&self, page: usize) -> Option<Extent> {
        self.pages.get(page).copied()
    }

    pub fn top(&self, page: usize) -> f64 {
        self.tops.get(page).copied().unwrap_or(self.height)
    }

    pub fn page_at(&self, depth: f64) -> usize {
        self.tops
            .partition_point(|top| *top <= depth)
            .saturating_sub(1)
    }

    pub fn between(&self, from: f64, to: f64) -> Range<usize> {
        let first = self.page_at(from);
        let starts_before = self
            .page(first)
            .is_some_and(|page| self.top(first) + page.height > from);
        let first = if starts_before { first } else { first + 1 };
        let last = self.tops.partition_point(|top| *top < to);
        first.min(last)..last
    }
}

fn edge(points: f32) -> f64 {
    let pixels = f64::from(points) * PIXELS_PER_POINT;
    if pixels.is_finite() {
        pixels.clamp(SMALLEST_EDGE, LARGEST_EDGE)
    } else {
        SMALLEST_EDGE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three_pages() -> Arrangement {
        Arrangement::from_sizes(
            [(75.0, 75.0), (150.0, 75.0), (75.0, 150.0)]
                .map(|(width, height)| PageSize { width, height }),
        )
    }

    #[test]
    fn stacks_pages_with_gaps() {
        let pages = three_pages();
        assert_eq!(pages.top(1), 118.0);
        assert_eq!(pages.top(2), 236.0);
        assert_eq!((pages.width(), pages.height()), (200.0, 436.0));
    }

    #[test]
    fn finds_pages_by_depth() {
        let pages = three_pages();
        assert_eq!(pages.page_at(-5.0), 0);
        assert_eq!(pages.page_at(117.0), 0);
        assert_eq!(pages.page_at(118.0), 1);
        assert_eq!(pages.page_at(9999.0), 2);
        assert_eq!(pages.between(0.0, 100.0), 0..1);
        assert_eq!(pages.between(99.0, 119.0), 0..2);
        assert_eq!(pages.between(101.0, 117.0), 1..1);
        assert_eq!(pages.between(500.0, 900.0), 3..3);
    }

    #[test]
    fn survives_absurd_sizes() {
        let pages = Arrangement::from_sizes(
            [(f32::NAN, f32::INFINITY), (-4.0, 1e30)]
                .map(|(width, height)| PageSize { width, height }),
        );
        assert!(pages.height().is_finite());
        assert!(pages.page(0).is_some_and(|page| page.width >= 1.0));
    }
}
