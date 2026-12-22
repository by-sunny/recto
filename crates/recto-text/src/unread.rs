use crate::glyphs::{GlyphText, PageGlyphs};
use kurbo::Rect;
use recto_document::{PageRect, PageSize};
use std::hash::{DefaultHasher, Hash, Hasher};

const CELLS_PER_SIDE: f64 = 128.0;
const SMALLEST_CELL: f64 = 5.0;
const MOST_CELLS_PER_SIDE: usize = 160;
const MOST_PICTURES: usize = 20_000;
const MOST_IDENTITIES: usize = 256;
const MOST_AREAS: usize = 2_000;
const MOST_OUTLINES: usize = 4_000;
const FEWEST_OUTLINES: usize = 16;
const POINTS_PER_OUTLINE: usize = 24;
const FEWEST_POINTS: usize = 6;
const OUTLINE_HEIGHTS: std::ops::Range<f64> = 2.0..90.0;
const GLYPHS_IN_SAMPLE: usize = 400;
const FEW_LETTERS: usize = 40;
const LETTERS_OF_A_READ_SCAN: usize = 30;
const LARGE_PICTURE: f64 = 0.25;
const CELLS_ON_EMPTY_PAGE: usize = 5;
const CELLS_BESIDE_TEXT: usize = 24;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Unread {
    pub areas: Vec<PageRect>,
    pub pictures: Vec<u64>,
    pub share_of_page: f32,
    pub letters_beside: usize,
    pub has_unknown_letters: bool,
}

impl Unread {
    pub(crate) fn memory(&self) -> usize {
        size_of::<Self>()
            + self.areas.capacity() * size_of::<PageRect>()
            + self.pictures.capacity() * size_of::<u64>()
    }
}

#[derive(Default)]
pub(crate) struct Sights {
    pictures: Vec<(Rect, u64)>,
    outlines: Vec<Rect>,
    outline_count: usize,
}

impl Sights {
    pub(crate) fn see_picture(&mut self, area: Rect, identity: u64) {
        if area.is_finite() && area.area() > 0.0 && self.pictures.len() < MOST_PICTURES {
            self.pictures.push((area, identity));
        }
    }

    pub(crate) fn wants_outline(&self, letters: usize, points: usize) -> bool {
        letters < FEW_LETTERS && points >= FEWEST_POINTS && self.outlines.len() < MOST_OUTLINES
    }

    pub(crate) fn see_outline(&mut self, area: Rect, points: usize) {
        if area.is_finite() && OUTLINE_HEIGHTS.contains(&area.height()) && area.width() > 0.5 {
            self.outlines.push(area);
            self.outline_count += 1 + points / POINTS_PER_OUTLINE;
        }
    }

    pub(crate) fn unread_beside(&self, page: &PageGlyphs, size: PageSize) -> Option<Unread> {
        let has_sights = !self.pictures.is_empty() || self.outline_count >= FEWEST_OUTLINES;
        if !has_sights && !has_unknown_letters_at_start(page) {
            return None;
        }
        let visible = Rect::new(0.0, 0.0, size.width.into(), size.height.into());
        let (mut letters, mut invisible_letters) = (0, 0);
        for glyph in page.glyphs.iter().filter(|glyph| is_readable(glyph.text)) {
            letters += 1;
            invisible_letters += usize::from(page.runs[glyph.run as usize].invisible);
        }
        let is_read_scan = invisible_letters >= LETTERS_OF_A_READ_SCAN;
        let unknown = page.glyphs.iter().filter(|glyph| is_unknown(glyph.text));
        let has_unknown_letters = has_unknown_letters(unknown.clone().count(), letters);
        let mut grid = Grid::over(visible)?;
        if has_unknown_letters {
            for glyph in unknown {
                grid.mark(page.area_of(glyph).intersect(visible), Cell::Unread);
            }
        }
        let mut pictures = Vec::new();
        for (area, identity) in &self.pictures {
            let shown = area.intersect(visible);
            let is_read = is_read_scan && shown.area() > visible.area() * LARGE_PICTURE;
            if shown.area() > 0.0 && !is_read {
                grid.mark(shown, Cell::Unread);
                pictures.push(*identity);
            }
        }
        let has_outlines = letters < FEW_LETTERS && self.outline_count >= FEWEST_OUTLINES;
        if has_outlines {
            for area in &self.outlines {
                grid.mark(area.intersect(visible), Cell::Unread);
            }
        }
        for glyph in page.glyphs.iter().filter(|glyph| is_readable(glyph.text)) {
            grid.mark(page.area_of(glyph).intersect(visible), Cell::Text);
        }
        let areas = grid.unread_areas(letters >= FEW_LETTERS);
        pictures.sort_unstable();
        pictures.dedup();
        if pictures.len() > MOST_IDENTITIES {
            let mut hasher = DefaultHasher::new();
            pictures.hash(&mut hasher);
            pictures = vec![hasher.finish()];
        }
        pictures.shrink_to_fit();
        let unread: f32 = areas.iter().map(|area| area.width() * area.height()).sum();
        (!areas.is_empty()).then_some(Unread {
            share_of_page: unread / visible.area() as f32,
            letters_beside: letters,
            has_unknown_letters: has_outlines || has_unknown_letters,
            areas,
            pictures,
        })
    }
}

fn is_unknown(text: GlyphText) -> bool {
    matches!(
        text,
        GlyphText::Character(char::REPLACEMENT_CHARACTER) | GlyphText::UnknownCode(_)
    )
}

fn has_unknown_letters(unknown: usize, letters: usize) -> bool {
    unknown >= FEWEST_OUTLINES && unknown * 2 >= letters
}

fn has_unknown_letters_at_start(page: &PageGlyphs) -> bool {
    let start = &page.glyphs[..page.glyphs.len().min(GLYPHS_IN_SAMPLE)];
    let unknown = start.iter().filter(|glyph| is_unknown(glyph.text)).count();
    let letters = start.iter().filter(|glyph| is_readable(glyph.text)).count();
    has_unknown_letters(unknown, letters)
}

pub(crate) fn is_readable(text: GlyphText) -> bool {
    match text {
        GlyphText::Character(character) => !matches!(character, ' ' | char::REPLACEMENT_CHARACTER),
        GlyphText::Several(_) => true,
        GlyphText::Removed | GlyphText::Continuation | GlyphText::UnknownCode(_) => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    Empty,
    Unread,
    Text,
}

struct Grid {
    side: f64,
    columns: usize,
    rows: usize,
    cells: Vec<Cell>,
    visible: Rect,
}

impl Grid {
    fn over(visible: Rect) -> Option<Self> {
        let longest = visible.width().max(visible.height());
        if !(longest.is_finite() && longest > 0.0) {
            return None;
        }
        let side = (longest / CELLS_PER_SIDE).max(SMALLEST_CELL);
        let count = |length: f64| ((length / side).ceil() as usize).clamp(1, MOST_CELLS_PER_SIDE);
        let (columns, rows) = (count(visible.width()), count(visible.height()));
        Some(Self {
            side,
            columns,
            rows,
            cells: vec![Cell::Empty; columns * rows],
            visible,
        })
    }

    fn mark(&mut self, area: Rect, mark: Cell) {
        if area.width() < 0.0 || area.height() < 0.0 {
            return;
        }
        let first = |start: f64| (start / self.side).max(0.0) as usize;
        let end = |end: f64, count: usize| ((end / self.side).ceil().max(0.0) as usize).min(count);
        for row in first(area.y0)..end(area.y1, self.rows) {
            for column in first(area.x0)..end(area.x1, self.columns) {
                self.cells[row * self.columns + column] = mark;
            }
        }
    }

    fn is_unread(&self, column: usize, row: usize) -> bool {
        let at = |column: usize, row: usize| self.cells[row * self.columns + column];
        at(column, row) == Cell::Unread
            && (column == 0 || at(column - 1, row) != Cell::Text)
            && (column + 1 == self.columns || at(column + 1, row) != Cell::Text)
            && (row == 0 || at(column, row - 1) != Cell::Text)
            && (row + 1 == self.rows || at(column, row + 1) != Cell::Text)
    }

    fn unread_areas(&self, is_beside_text: bool) -> Vec<PageRect> {
        let mut roomy = 0;
        let mut count = 0;
        let mut open: Vec<Run> = Vec::new();
        let mut finished: Vec<Run> = Vec::new();
        for row in 0..self.rows {
            let mut runs: Vec<Run> = Vec::new();
            for column in 0..self.columns {
                if !self.is_unread(column, row) {
                    continue;
                }
                count += 1;
                match runs.last_mut() {
                    Some(run) if run.end == column => run.end += 1,
                    _ => runs.push(Run {
                        start: column,
                        end: column + 1,
                        top: row,
                        bottom: row + 1,
                    }),
                }
            }
            for run in &mut runs {
                let above = open
                    .iter()
                    .position(|above| above.start == run.start && above.end == run.end);
                if let Some(above) = above {
                    run.top = open.swap_remove(above).top;
                }
            }
            roomy += runs
                .iter()
                .map(|run| (run.end - run.start).saturating_sub(2))
                .sum::<usize>();
            finished.append(&mut open);
            open = runs;
        }
        finished.append(&mut open);
        let is_enough = if is_beside_text {
            roomy >= CELLS_BESIDE_TEXT
        } else {
            count >= CELLS_ON_EMPTY_PAGE
        };
        if !is_enough {
            return Vec::new();
        }
        let areas = finished.iter().map(|run| self.area_of(run));
        if finished.len() > MOST_AREAS {
            return areas
                .reduce(|all, area| all.union(&area))
                .into_iter()
                .collect();
        }
        areas.collect()
    }

    fn area_of(&self, run: &Run) -> PageRect {
        let side = self.side;
        PageRect {
            left: (run.start as f64 * side) as f32,
            top: (run.top as f64 * side) as f32,
            right: (run.end as f64 * side).min(self.visible.x1) as f32,
            bottom: (run.bottom as f64 * side).min(self.visible.y1) as f32,
        }
    }
}

struct Run {
    start: usize,
    end: usize,
    top: usize,
    bottom: usize,
}
