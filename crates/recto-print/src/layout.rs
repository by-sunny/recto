use crate::paper::{Margins, Paper, points};
use crate::printer::{Orientation, Scaling};
use kurbo::Affine;

const WIDEST_SHEET: f64 = 14_400.0 * 100.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sheet {
    pub size: Size,
    pub margins: Margins,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Fit {
    WithinMargins,
    ActualSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delivery {
    AsFed,
    AsRead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Grid {
    pub pages: PagesPerSheet,
    pub order: GridOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PagesPerSheet {
    #[default]
    One,
    Two,
    Four,
    Six,
    Nine,
    Sixteen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct GridOrder {
    pub columns_first: bool,
    pub from_right: bool,
    pub from_bottom: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Layout {
    pub sheet: Option<Sheet>,
    pub orientation: Orientation,
    pub fit: Fit,
    pub factor: f64,
    pub delivery: Delivery,
    pub grid: Grid,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Arranged {
    pub size: Size,
    pub places: Vec<Affine>,
}

impl Size {
    pub fn is_landscape(self) -> bool {
        self.width > self.height
    }

    pub fn turned(self) -> Self {
        Self {
            width: self.height,
            height: self.width,
        }
    }
}

impl Sheet {
    pub fn is_landscape(self) -> bool {
        self.size.is_landscape()
    }

    fn turned(self) -> Self {
        Self {
            size: self.size.turned(),
            margins: Margins {
                left: self.margins.bottom,
                top: self.margins.left,
                right: self.margins.top,
                bottom: self.margins.right,
            },
        }
    }

    fn without_margins(self) -> Self {
        Self {
            size: self.size,
            margins: Margins::default(),
        }
    }

    fn printable(self) -> Size {
        Size {
            width: (self.size.width - self.margins.left - self.margins.right).max(1.0),
            height: (self.size.height - self.margins.top - self.margins.bottom).max(1.0),
        }
    }
}

impl From<&Paper> for Sheet {
    fn from(paper: &Paper) -> Self {
        Self {
            size: Size {
                width: points(paper.width),
                height: points(paper.height),
            },
            margins: Margins {
                left: points(paper.margins.left),
                top: points(paper.margins.top),
                right: points(paper.margins.right),
                bottom: points(paper.margins.bottom),
            },
        }
    }
}

impl PagesPerSheet {
    pub fn from_number(number: u32) -> Self {
        match number {
            2 => Self::Two,
            4 => Self::Four,
            6 => Self::Six,
            9 => Self::Nine,
            16 => Self::Sixteen,
            _ => Self::One,
        }
    }

    pub fn count(self) -> usize {
        let (columns, rows) = self.shape();
        columns * rows
    }

    fn shape(self) -> (usize, usize) {
        match self {
            Self::One => (1, 1),
            Self::Two => (1, 2),
            Self::Four => (2, 2),
            Self::Six => (2, 3),
            Self::Nine => (3, 3),
            Self::Sixteen => (4, 4),
        }
    }
}

impl GridOrder {
    pub fn from_name(name: &str) -> Self {
        Self {
            columns_first: name.starts_with(['t', 'b']),
            from_right: name.contains("rl"),
            from_bottom: name.contains("bt"),
        }
    }

    fn cell(self, index: usize, columns: usize, rows: usize) -> (usize, usize) {
        let (column, row) = if self.columns_first {
            (index / rows, index % rows)
        } else {
            (index % columns, index / columns)
        };
        (
            if self.from_right {
                columns - 1 - column
            } else {
                column
            },
            if self.from_bottom {
                rows - 1 - row
            } else {
                row
            },
        )
    }
}

impl Layout {
    pub fn unchanged() -> Self {
        Self {
            sheet: None,
            orientation: Orientation::Automatic,
            fit: Fit::ActualSize,
            factor: 1.0,
            delivery: Delivery::AsRead,
            grid: Grid::default(),
        }
    }

    pub fn on_paper(paper: &Paper, orientation: Orientation, scaling: Scaling) -> Self {
        let (fit, factor) = match scaling {
            Scaling::FitToPaper => (Fit::WithinMargins, 1.0),
            Scaling::Percent(percent) => (Fit::ActualSize, sensible_factor(percent / 100.0)),
        };
        Self {
            sheet: Some(Sheet::from(paper)),
            orientation,
            fit,
            factor,
            delivery: Delivery::AsFed,
            grid: Grid::default(),
        }
    }

    pub fn reads_landscape(&self, page: Size) -> bool {
        match self.orientation {
            Orientation::Automatic => page.is_landscape(),
            Orientation::Portrait => false,
            Orientation::Landscape => true,
        }
    }

    pub fn arrange(&self, pages: &[Size]) -> Arranged {
        let Some(first) = pages.first().copied() else {
            return self.arrange_nothing();
        };
        let sheet = self.sheet.unwrap_or(Sheet {
            size: first,
            margins: Margins::default(),
        });
        if self.grid.pages == PagesPerSheet::One {
            let turned = self.reads_landscape(first) != sheet.is_landscape();
            let read = if turned { sheet.turned() } else { sheet };
            let read = match self.fit {
                Fit::WithinMargins => read,
                Fit::ActualSize => read.without_margins(),
            };
            let place = self.place(first, read, (1, 1), (0, 0));
            self.deliver(read, turned, vec![place])
        } else {
            self.arrange_grid(sheet, first, pages)
        }
    }

    fn arrange_nothing(&self) -> Arranged {
        let sheet = self.sheet.unwrap_or(Sheet::from(&Paper::a4()));
        self.deliver(sheet, false, Vec::new())
    }

    fn arrange_grid(&self, sheet: Sheet, first: Size, pages: &[Size]) -> Arranged {
        let (columns, rows) = self.grid.pages.shape();
        let scale_with = |turned: bool, shape: (usize, usize)| {
            let read = if turned { sheet.turned() } else { sheet };
            scale_to_fit(first, cell_size(read, shape))
        };
        let choices = [false, true]
            .into_iter()
            .flat_map(|turned| [(turned, (columns, rows)), (turned, (rows, columns))]);
        let mut best = (false, (columns, rows));
        let mut best_scale = f64::MIN;
        for (turned, shape) in choices {
            let scale = scale_with(turned, shape);
            if scale > best_scale * 1.000_001 || best_scale == f64::MIN {
                best = (turned, shape);
                best_scale = scale;
            }
        }
        let (turned, shape) = best;
        let read = if turned { sheet.turned() } else { sheet };
        let places = pages
            .iter()
            .take(self.grid.pages.count())
            .enumerate()
            .map(|(index, page)| {
                let cell = self.grid.order.cell(index, shape.0, shape.1);
                self.place(*page, read, shape, cell)
            })
            .collect();
        self.deliver(read, turned, places)
    }

    fn place(
        &self,
        page: Size,
        read: Sheet,
        shape: (usize, usize),
        cell: (usize, usize),
    ) -> Affine {
        let room = cell_size(read, shape);
        let scale = if shape == (1, 1) && self.fit == Fit::ActualSize {
            self.factor
        } else {
            scale_to_fit(page, room) * self.factor
        };
        let left = read.margins.left + room.width * cell.0 as f64;
        let top = read.margins.top + room.height * cell.1 as f64;
        Affine::translate((
            left + (room.width - page.width * scale) / 2.0,
            top + (room.height - page.height * scale) / 2.0,
        )) * Affine::scale(scale)
    }

    fn deliver(&self, read: Sheet, turned: bool, places: Vec<Affine>) -> Arranged {
        let (size, to_paper) = if turned && self.delivery == Delivery::AsFed {
            (
                read.size.turned(),
                Affine::new([0.0, 1.0, 1.0, 0.0, 0.0, 0.0]),
            )
        } else {
            (
                read.size,
                Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, read.size.height]),
            )
        };
        Arranged {
            size,
            places: places.into_iter().map(|place| to_paper * place).collect(),
        }
    }
}

pub(crate) fn sensible_factor(factor: f64) -> f64 {
    if factor.is_finite() && factor > 0.0 {
        factor.clamp(0.01, 100.0)
    } else {
        1.0
    }
}

pub(crate) fn sensible_size(size: Size) -> Size {
    let edge = |edge: f64| {
        if edge.is_finite() {
            edge.clamp(1.0, WIDEST_SHEET)
        } else {
            1.0
        }
    };
    Size {
        width: edge(size.width),
        height: edge(size.height),
    }
}

fn cell_size(read: Sheet, (columns, rows): (usize, usize)) -> Size {
    let printable = read.printable();
    Size {
        width: printable.width / columns as f64,
        height: printable.height / rows as f64,
    }
}

fn scale_to_fit(page: Size, room: Size) -> f64 {
    (room.width / page.width).min(room.height / page.height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{Point, Rect};

    const A4: Size = Size {
        width: 595.0,
        height: 842.0,
    };

    fn sheet(margins: Margins) -> Sheet {
        Sheet { size: A4, margins }
    }

    fn layout(orientation: Orientation, fit: Fit) -> Layout {
        Layout {
            sheet: Some(sheet(Margins {
                left: 10.0,
                top: 20.0,
                right: 30.0,
                bottom: 40.0,
            })),
            orientation,
            fit,
            factor: 1.0,
            delivery: Delivery::AsFed,
            grid: Grid::default(),
        }
    }

    fn covered(place: Affine, page: Size) -> Rect {
        let rect = place.transform_rect_bbox(Rect::new(0.0, 0.0, page.width, page.height));
        Rect::new(
            rect.x0.round(),
            rect.y0.round(),
            rect.x1.round(),
            rect.y1.round(),
        )
    }

    #[test]
    fn a_page_of_the_same_size_lands_exactly_on_the_paper() {
        let arranged = layout(Orientation::Automatic, Fit::ActualSize).arrange(&[A4]);
        assert_eq!(arranged.size, A4);
        assert_eq!(
            covered(arranged.places[0], A4),
            Rect::new(0.0, 0.0, 595.0, 842.0)
        );
        assert_eq!(arranged.places[0] * Point::ZERO, Point::new(0.0, 842.0));
    }

    #[test]
    fn fitting_stays_within_the_margins() {
        let arranged = layout(Orientation::Automatic, Fit::WithinMargins).arrange(&[A4]);
        let covered = covered(arranged.places[0], A4);
        assert!(covered.x0 >= 10.0 && covered.x1 <= 565.0, "{covered:?}");
        assert!(covered.y0 >= 40.0 && covered.y1 <= 822.0, "{covered:?}");
        assert!(covered.height() > 780.0);
    }

    #[test]
    fn a_landscape_page_is_turned_onto_portrait_paper() {
        let page = A4.turned();
        let arranged = layout(Orientation::Automatic, Fit::ActualSize).arrange(&[page]);
        assert_eq!(arranged.size, A4);
        assert_eq!(
            covered(arranged.places[0], page),
            Rect::new(0.0, 0.0, 595.0, 842.0)
        );
        assert_eq!(arranged.places[0] * Point::ZERO, Point::ZERO);
        let top_right = Point::new(page.width, 0.0);
        assert_eq!(arranged.places[0] * top_right, Point::new(0.0, 842.0));
    }

    #[test]
    fn margins_turn_with_the_page() {
        let page = Size {
            width: 1000.0,
            height: 100.0,
        };
        let arranged = layout(Orientation::Automatic, Fit::WithinMargins).arrange(&[page]);
        let covered = covered(arranged.places[0], page);
        assert_eq!((covered.y0, covered.y1), (40.0, 822.0));
        assert!(covered.x0 >= 10.0 && covered.x1 <= 565.0);
    }

    #[test]
    fn a_file_shows_landscape_pages_upright() {
        let page = A4.turned();
        let arranged = Layout {
            delivery: Delivery::AsRead,
            ..layout(Orientation::Automatic, Fit::ActualSize)
        }
        .arrange(&[page]);
        assert_eq!(arranged.size, page);
        assert_eq!(arranged.places[0] * Point::ZERO, Point::new(0.0, 595.0));
    }

    #[test]
    fn a_chosen_orientation_wins_over_the_page() {
        let portrait = layout(Orientation::Portrait, Fit::WithinMargins).arrange(&[A4.turned()]);
        assert_eq!(covered(portrait.places[0], A4.turned()).width(), 555.0);
        let landscape = layout(Orientation::Landscape, Fit::WithinMargins).arrange(&[A4]);
        assert_eq!(covered(landscape.places[0], A4).width(), 555.0);
        assert!(covered(landscape.places[0], A4).height() < 420.0);
    }

    #[test]
    fn paper_that_is_fed_sideways_needs_no_turning() {
        let ledger = Layout {
            sheet: Some(Sheet {
                size: A4.turned(),
                margins: Margins::default(),
            }),
            ..layout(Orientation::Automatic, Fit::ActualSize)
        };
        let arranged = ledger.arrange(&[A4.turned()]);
        assert_eq!(arranged.size, A4.turned());
        assert_eq!(arranged.places[0] * Point::ZERO, Point::new(0.0, 595.0));
    }

    #[test]
    fn without_paper_the_sheet_is_the_page() {
        let page = Size {
            width: 300.0,
            height: 200.0,
        };
        let arranged = Layout::unchanged().arrange(&[page]);
        assert_eq!(arranged.size, page);
        assert_eq!(
            covered(arranged.places[0], page),
            Rect::new(0.0, 0.0, 300.0, 200.0)
        );
    }

    #[test]
    fn two_portrait_pages_share_a_turned_sheet() {
        let layout = Layout {
            sheet: Some(sheet(Margins::default())),
            grid: Grid {
                pages: PagesPerSheet::Two,
                order: GridOrder::default(),
            },
            ..layout(Orientation::Automatic, Fit::WithinMargins)
        };
        let arranged = layout.arrange(&[A4, A4]);
        assert_eq!(arranged.size, A4);
        let first = covered(arranged.places[0], A4);
        let second = covered(arranged.places[1], A4);
        assert!(first.y1 <= second.y0 + 1.0, "{first:?} {second:?}");
        assert!(first.height() > 410.0);
    }

    #[test]
    fn grid_orders_follow_their_names() {
        let cells = |name: &str| {
            let order = GridOrder::from_name(name);
            [0, 1, 2, 3].map(|index| order.cell(index, 2, 2))
        };
        assert_eq!(cells("lrtb"), [(0, 0), (1, 0), (0, 1), (1, 1)]);
        assert_eq!(cells("rltb"), [(1, 0), (0, 0), (1, 1), (0, 1)]);
        assert_eq!(cells("lrbt"), [(0, 1), (1, 1), (0, 0), (1, 0)]);
        assert_eq!(cells("tblr"), [(0, 0), (0, 1), (1, 0), (1, 1)]);
        assert_eq!(cells("btrl"), [(1, 1), (1, 0), (0, 1), (0, 0)]);
    }
}
