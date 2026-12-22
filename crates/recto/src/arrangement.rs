use crate::turns::Turns;
use recto_document::{Document, PageSize};
use std::ops::Range;

pub const PIXELS_PER_POINT: f64 = 96.0 / 72.0;
pub const GAP: f64 = 18.0;
const BETWEEN_PAIR: f64 = 6.0;
const SMALLEST_EDGE: f64 = 1.0;
const LARGEST_EDGE: f64 = 200_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageLayout {
    #[default]
    Continuous,
    Single,
    Pairs,
    PairsWithCover,
}

impl PageLayout {
    pub const ALL: [Self; 4] = [
        Self::Continuous,
        Self::Single,
        Self::Pairs,
        Self::PairsWithCover,
    ];

    pub fn tag(self) -> &'static str {
        match self {
            Self::Continuous => "continuous",
            Self::Single => "single",
            Self::Pairs => "two-pages",
            Self::PairsWithCover => "two-pages-with-cover",
        }
    }

    fn row_of(self, page: usize) -> usize {
        match self {
            Self::Continuous | Self::Single => page,
            Self::Pairs => page / 2,
            Self::PairsWithCover => page.div_ceil(2),
        }
    }

    fn pages_of(self, row: usize) -> Range<usize> {
        match self {
            Self::Continuous | Self::Single => row..row + 1,
            Self::Pairs => row * 2..row * 2 + 2,
            Self::PairsWithCover => (row * 2).saturating_sub(1)..row * 2 + 1,
        }
    }

    fn side_of(self, page: usize) -> Side {
        match self {
            Self::Continuous | Self::Single => Side::Middle,
            Self::Pairs if page.is_multiple_of(2) => Side::Left,
            Self::PairsWithCover if !page.is_multiple_of(2) => Side::Left,
            Self::Pairs | Self::PairsWithCover => Side::Right,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy)]
struct Row {
    top: f64,
    height: f64,
}

#[derive(Debug, Clone)]
pub struct Arrangement {
    sizes: Vec<PageSize>,
    layout: PageLayout,
    turns: Turns,
    pages: Vec<Extent>,
    rows: Vec<Row>,
    width: f64,
    height: f64,
}

impl Arrangement {
    pub fn of(document: &Document, layout: PageLayout, turns: Turns) -> Self {
        let sizes = (0..document.page_count()).filter_map(|page| document.page_size(page));
        Self::new(sizes.collect(), layout, turns)
    }

    pub fn new(sizes: Vec<PageSize>, layout: PageLayout, turns: Turns) -> Self {
        let pages: Vec<_> = sizes
            .iter()
            .map(|size| {
                let shown = turns.size(*size);
                Extent {
                    width: edge(shown.width),
                    height: edge(shown.height),
                }
            })
            .collect();
        let mut rows = Vec::new();
        let (mut width, mut height) = (0.0_f64, 0.0);
        let mut next = 0;
        while next < pages.len() {
            let row = layout.pages_of(rows.len());
            let end = row.end.min(pages.len());
            if !rows.is_empty() {
                height += GAP;
            }
            let mut tallest = 0.0_f64;
            for (page, extent) in pages.iter().enumerate().take(end).skip(next) {
                tallest = tallest.max(extent.height);
                width = width.max(match layout.side_of(page) {
                    Side::Middle => extent.width,
                    Side::Left | Side::Right => extent.width * 2.0 + BETWEEN_PAIR,
                });
            }
            rows.push(Row {
                top: height,
                height: tallest,
            });
            height += tallest;
            next = end;
        }
        Self {
            sizes,
            layout,
            turns,
            pages,
            rows,
            width,
            height,
        }
    }

    pub fn rearranged(&self, layout: PageLayout, turns: Turns) -> Self {
        Self::new(self.sizes.clone(), layout, turns)
    }

    pub fn layout(&self) -> PageLayout {
        self.layout
    }

    pub fn turns(&self) -> Turns {
        self.turns
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn last_page(&self) -> usize {
        self.pages.len().saturating_sub(1)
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

    pub fn row_extent(&self, page: usize) -> Extent {
        let row = self.row_pages(page);
        let extents = self.pages.get(row).unwrap_or_default();
        let widest = extents.iter().map(|page| page.width).fold(0.0, f64::max);
        Extent {
            width: match self.layout {
                PageLayout::Continuous | PageLayout::Single => widest,
                PageLayout::Pairs | PageLayout::PairsWithCover => widest * 2.0 + BETWEEN_PAIR,
            },
            height: extents.iter().map(|page| page.height).fold(0.0, f64::max),
        }
    }

    pub fn row_pages(&self, page: usize) -> Range<usize> {
        let row = self.layout.pages_of(self.layout.row_of(page));
        row.start.min(self.pages.len())..row.end.min(self.pages.len())
    }

    pub fn beside(&self, page: usize, steps: isize) -> usize {
        let last = self.rows.len().saturating_sub(1);
        let row = self.layout.row_of(page).saturating_add_signed(steps);
        self.layout.pages_of(row.min(last)).start
    }

    pub fn top(&self, page: usize) -> f64 {
        let (Some(row), Some(extent)) = (self.rows.get(self.layout.row_of(page)), self.page(page))
        else {
            return self.height;
        };
        row.top + (row.height - extent.height) / 2.0
    }

    pub fn middle(&self, page: usize) -> f64 {
        let half = self
            .page(page)
            .map_or(0.0, |extent| (extent.width + BETWEEN_PAIR) / 2.0);
        match self.layout.side_of(page) {
            Side::Left => -half,
            Side::Middle => 0.0,
            Side::Right => half,
        }
    }

    pub fn page_at(&self, depth: f64) -> usize {
        let row = self
            .rows
            .partition_point(|row| row.top <= depth)
            .saturating_sub(1);
        self.layout.pages_of(row).start
    }

    pub fn between(&self, from: f64, to: f64) -> Range<usize> {
        let first = self
            .rows
            .partition_point(|row| row.top + row.height <= from);
        let last = self.rows.partition_point(|row| row.top < to);
        let start = self.layout.pages_of(first).start.min(self.pages.len());
        if last <= first {
            return start..start;
        }
        start..self.layout.pages_of(last - 1).end.min(self.pages.len())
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

    fn sized(sizes: &[(f32, f32)], layout: PageLayout) -> Arrangement {
        let sizes = sizes
            .iter()
            .map(|(width, height)| PageSize {
                width: *width,
                height: *height,
            })
            .collect();
        Arrangement::new(sizes, layout, Turns::None)
    }

    const THREE: [(f32, f32); 3] = [(75.0, 75.0), (150.0, 75.0), (75.0, 150.0)];

    #[test]
    fn stacks_pages_with_gaps() {
        let pages = sized(&THREE, PageLayout::Continuous);
        assert_eq!(pages.top(1), 118.0);
        assert_eq!(pages.top(2), 236.0);
        assert_eq!((pages.width(), pages.height()), (200.0, 436.0));
    }

    #[test]
    fn finds_pages_by_depth() {
        let pages = sized(&THREE, PageLayout::Continuous);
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
    fn two_pages_lie_beside_each_other() {
        let pages = sized(&THREE, PageLayout::Pairs);
        assert_eq!(pages.top(0), pages.top(1));
        assert_eq!(pages.top(2), 118.0);
        assert_eq!(pages.middle(0), -53.0);
        assert_eq!(pages.middle(1), 103.0);
        assert_eq!(pages.width(), 406.0);
        assert_eq!(pages.between(0.0, 10.0), 0..2);
        assert_eq!(pages.between(0.0, 500.0), 0..3);
        assert_eq!(pages.beside(0, 1), 2);
        assert_eq!(pages.beside(1, 1), 2);
        assert_eq!(pages.beside(2, 1), 2);
        assert_eq!(pages.beside(2, -5), 0);
        assert_eq!(pages.row_pages(2), 2..3);
    }

    #[test]
    fn a_cover_stands_alone_on_the_right() {
        let pages = sized(&[(75.0, 75.0); 6], PageLayout::PairsWithCover);
        assert!(pages.middle(0) > 0.0);
        assert!(pages.middle(1) < 0.0 && pages.middle(2) > 0.0);
        assert_eq!(pages.row_pages(0), 0..1);
        assert_eq!(pages.row_pages(2), 1..3);
        assert_eq!(pages.row_pages(5), 5..6);
        assert_eq!(pages.page_at(120.0), 1);
        assert_eq!(pages.between(0.0, 119.0), 0..3);
    }

    #[test]
    fn turned_pages_swap_their_edges() {
        let upright = sized(&[(75.0, 150.0); 2], PageLayout::Continuous);
        let turned = upright.rearranged(PageLayout::Continuous, Turns::Right);
        assert_eq!((turned.width(), turned.height()), (200.0, 218.0));
        let back = turned.rearranged(PageLayout::Continuous, Turns::None);
        assert_eq!((back.width(), back.height()), (100.0, 418.0));
    }

    #[test]
    fn survives_absurd_sizes() {
        for layout in PageLayout::ALL {
            let pages = sized(&[(f32::NAN, f32::INFINITY), (-4.0, 1e30)], layout);
            assert!(pages.height().is_finite());
            assert!(pages.page(0).is_some_and(|page| page.width >= 1.0));
            assert_eq!(sized(&[], layout).between(0.0, 10.0), 0..0);
            assert_eq!(sized(&[], layout).beside(3, 1), 0);
        }
    }
}
