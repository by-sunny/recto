use crate::segments::Segment;
use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::ops::Range;

const SMALLEST_GUTTER: f32 = 0.6;
const SAME_ROW: f32 = 0.5;
const ALIGNED: f32 = 0.15;
const ALIGNED_WHEN_RECOGNIZED: f32 = 0.3;
const DEEPEST_NESTING: u32 = 12;
const SHORTEST_COLUMN: usize = 3;
const MOST_SEGMENTS: usize = 60_000;
const MOST_OPEN_GUTTERS: usize = 48;
const MOST_ROWS_BACK: usize = 400;
const MOST_EFFORT: u64 = 60_000_000;

#[derive(Debug, Clone)]
pub(crate) struct PlannedLine {
    pub(crate) segments: Range<u32>,
    pub(crate) block: u32,
    pub(crate) ends_cell: bool,
    pub(crate) in_table: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub(crate) order: Vec<u32>,
    pub(crate) lines: Vec<PlannedLine>,
    blocks: u32,
}

#[derive(Debug, Clone, Copy)]
struct Gutter {
    left: f32,
    right: f32,
    first: usize,
    last: usize,
}

impl Gutter {
    fn rows(&self) -> Range<usize> {
        self.first..self.last + 1
    }

    fn middle(&self) -> f32 {
        (self.left + self.right) / 2.0
    }

    fn within(&self, rows: Range<usize>) -> Self {
        Self {
            first: rows.start,
            last: rows.end - 1,
            ..*self
        }
    }
}

struct Candidate {
    score: usize,
    by_column: bool,
    gutter: Gutter,
}

impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        let width = |candidate: &Self| candidate.gutter.right - candidate.gutter.left;
        self.score
            .cmp(&other.score)
            .then(width(self).total_cmp(&width(other)))
            .then(other.gutter.first.cmp(&self.gutter.first))
    }
}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Candidate {}

struct Rows {
    ids: Vec<u32>,
    rows: Vec<Range<usize>>,
}

pub(crate) fn plan(segments: &[Segment]) -> Plan {
    let mut plan = Plan::default();
    let ids: Vec<u32> = (0..segments.len() as u32).collect();
    let rows = Rows::of(segments, ids);
    if segments.len() > MOST_SEGMENTS {
        plan.add_lines(&rows, 0..rows.rows.len());
    } else {
        let arranger = Arranger {
            segments,
            effort: Cell::new(0),
        };
        arranger.arrange(&rows, 0, &mut plan);
    }
    plan
}

impl Plan {
    fn add_lines(&mut self, rows: &Rows, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        for row in &rows.rows[range] {
            let start = self.order.len() as u32;
            self.order.extend_from_slice(&rows.ids[row.clone()]);
            self.lines.push(PlannedLine {
                segments: start..self.order.len() as u32,
                block: self.blocks,
                ends_cell: false,
                in_table: false,
            });
        }
        self.blocks += 1;
    }
}

impl Rows {
    fn of(segments: &[Segment], mut ids: Vec<u32>) -> Self {
        let at = |id: u32| &segments[id as usize];
        ids.sort_by(|&a, &b| at(a).baseline.total_cmp(&at(b).baseline));
        let mut rows: Vec<Range<usize>> = Vec::new();
        for index in 0..ids.len() {
            let segment = at(ids[index]);
            match rows.last_mut() {
                Some(row) if belongs_to_row(at(ids[row.start]), segment) => row.end = index + 1,
                _ => rows.push(index..index + 1),
            }
        }
        for row in &rows {
            ids[row.clone()].sort_by(|&a, &b| at(a).start.total_cmp(&at(b).start));
        }
        Self { ids, rows }
    }

    fn row<'s>(&'s self, segments: &'s [Segment], row: usize) -> impl Iterator<Item = &'s Segment> {
        self.ids[self.rows[row].clone()]
            .iter()
            .map(|&id| &segments[id as usize])
    }

    fn ids_in(&self, rows: Range<usize>) -> &[u32] {
        match (
            self.rows.get(rows.start),
            self.rows.get(rows.end.wrapping_sub(1)),
        ) {
            (Some(first), Some(last)) if first.start < last.end => &self.ids[first.start..last.end],
            _ => &[],
        }
    }
}

fn belongs_to_row(first: &Segment, segment: &Segment) -> bool {
    segment.baseline - first.baseline <= first.size.min(segment.size) * SAME_ROW
}

struct Arranger<'s> {
    segments: &'s [Segment],
    effort: Cell<u64>,
}

impl Arranger<'_> {
    fn arrange(&self, rows: &Rows, depth: u32, plan: &mut Plan) {
        let mut next_row = 0;
        if depth < DEEPEST_NESTING {
            for gutter in self.find_gutters(rows) {
                plan.add_lines(rows, next_row..gutter.first);
                self.arrange_band(rows, &gutter, depth, plan);
                next_row = gutter.last + 1;
            }
        }
        plan.add_lines(rows, next_row..rows.rows.len());
    }

    fn find_gutters(&self, rows: &Rows) -> Vec<Gutter> {
        let mut open: Vec<Gutter> = Vec::new();
        let mut closed: Vec<Gutter> = Vec::new();
        for index in 0..rows.rows.len() {
            if self.effort.get() > MOST_EFFORT {
                return Vec::new();
            }
            let smallest = self.smallest_gutter(rows, index);
            open.retain_mut(|gutter| {
                match self.widest_opening(rows, index, gutter.left, gutter.right, smallest) {
                    Some((left, right)) => {
                        (gutter.left, gutter.right, gutter.last) = (left, right, index);
                        true
                    }
                    None => {
                        closed.push(*gutter);
                        false
                    }
                }
            });
            if let Some((left, right)) = self.opening_between_rows(rows, index)
                && right - left >= smallest
                && open.len() < MOST_OPEN_GUTTERS
                && !open
                    .iter()
                    .any(|gutter| gutter.left < right && gutter.right > left)
            {
                open.push(self.extend_upwards(rows, index, left, right));
            }
            let mut previous_end = f32::INFINITY;
            for segment in rows.row(self.segments, index) {
                let (left, right) = (previous_end, segment.start);
                previous_end = if previous_end.is_finite() {
                    previous_end.max(segment.end)
                } else {
                    segment.end
                };
                let known = |gutter: &Gutter| gutter.left < right && gutter.right > left;
                if right - left < smallest
                    || open.iter().any(known)
                    || open.len() >= MOST_OPEN_GUTTERS
                {
                    continue;
                }
                open.push(self.extend_upwards(rows, index, left, right));
            }
        }
        closed.append(&mut open);

        let mut candidates: Vec<Candidate> = Vec::new();
        for gutter in closed {
            self.add_candidates(rows, gutter, &mut candidates);
        }
        self.choose(rows, candidates)
    }

    fn add_candidates(&self, rows: &Rows, gutter: Gutter, candidates: &mut Vec<Candidate>) {
        let Some(whole) = self.trim(rows, gutter) else {
            return;
        };
        let gutter = whole.gutter;
        if whole.by_column {
            candidates.push(whole);
            return;
        }
        let pieces = pieces_of(&gutter, &self.clean_cuts(rows, gutter.rows()));
        let columns: Vec<Candidate> = pieces
            .into_iter()
            .filter(|piece| piece.len() >= SHORTEST_COLUMN)
            .filter_map(|piece| self.trim(rows, gutter.within(piece)))
            .filter(|piece| piece.by_column && piece.score >= SHORTEST_COLUMN)
            .collect();
        if columns.is_empty() {
            candidates.push(whole);
            return;
        }
        let mut next_row = gutter.first;
        for column in columns {
            let between = next_row..column.gutter.first;
            candidates.extend(self.trim_within(rows, &gutter, between));
            next_row = column.gutter.last + 1;
            candidates.push(column);
        }
        candidates.extend(self.trim_within(rows, &gutter, next_row..gutter.last + 1));
    }

    fn trim_within(&self, rows: &Rows, gutter: &Gutter, range: Range<usize>) -> Option<Candidate> {
        (range.len() >= 2)
            .then(|| self.trim(rows, gutter.within(range)))
            .flatten()
    }

    fn choose(&self, rows: &Rows, candidates: Vec<Candidate>) -> Vec<Gutter> {
        let mut candidates = BinaryHeap::from(candidates);
        let mut taken = vec![false; rows.rows.len()];
        let mut chosen: Vec<Gutter> = Vec::new();
        while let Some(Candidate { gutter, .. }) = candidates.pop() {
            if self.effort.get() > MOST_EFFORT {
                break;
            }
            self.spend(gutter.rows().len());
            if !taken[gutter.rows()].contains(&true) {
                taken[gutter.rows()].fill(true);
                chosen.push(gutter);
                continue;
            }
            let mut start = gutter.first;
            for free in taken[gutter.rows()].split(|&used| used) {
                candidates.extend(self.trim_within(rows, &gutter, start..start + free.len()));
                start += free.len() + 1;
            }
        }
        chosen.sort_by_key(|gutter| gutter.first);
        chosen
    }

    fn spend(&self, effort: usize) {
        self.effort.set(self.effort.get() + effort as u64);
    }

    fn opening_between_rows(&self, rows: &Rows, row: usize) -> Option<(f32, f32)> {
        let above = row.checked_sub(1)?;
        let extent = |row: usize| {
            rows.row(self.segments, row).fold(
                (f32::INFINITY, f32::NEG_INFINITY),
                |(start, end), segment| (start.min(segment.start), end.max(segment.end)),
            )
        };
        let (upper, lower) = (extent(above), extent(row));
        let overlap = self.row_extent(rows, above).1 - self.row_extent(rows, row).0;
        if overlap <= 0.0 {
            None
        } else if upper.1 < lower.0 {
            Some((upper.1, lower.0))
        } else if lower.1 < upper.0 {
            Some((lower.1, upper.0))
        } else {
            None
        }
    }

    fn smallest_gutter(&self, rows: &Rows, row: usize) -> f32 {
        let size = rows
            .row(self.segments, row)
            .map(|segment| segment.size)
            .fold(f32::INFINITY, f32::min);
        size * SMALLEST_GUTTER
    }

    fn widest_opening(
        &self,
        rows: &Rows,
        row: usize,
        left: f32,
        right: f32,
        smallest: f32,
    ) -> Option<(f32, f32)> {
        self.spend(rows.rows[row].len());
        let mut best: Option<(f32, f32)> = None;
        let mut free_from = left;
        let mut consider = |from: f32, to: f32| {
            let is_better = best.is_none_or(|(start, end)| to - from > end - start);
            if to - from >= smallest && is_better {
                best = Some((from, to));
            }
        };
        for segment in rows.row(self.segments, row) {
            if segment.end <= free_from {
                continue;
            }
            if segment.start >= right {
                break;
            }
            consider(free_from, segment.start.min(right));
            free_from = free_from.max(segment.end);
        }
        consider(free_from, right);
        best
    }

    fn extend_upwards(&self, rows: &Rows, row: usize, left: f32, right: f32) -> Gutter {
        let mut gutter = Gutter {
            left,
            right,
            first: row,
            last: row,
        };
        for above in (row.saturating_sub(MOST_ROWS_BACK)..row).rev() {
            let smallest = self.smallest_gutter(rows, above);
            let opening = self.widest_opening(rows, above, gutter.left, gutter.right, smallest);
            let Some((left, right)) = opening else {
                break;
            };
            (gutter.left, gutter.right, gutter.first) = (left, right, above);
        }
        gutter
    }

    fn sides(&self, rows: &Rows, gutter: &Gutter, row: usize) -> (bool, bool) {
        let middle = gutter.middle();
        rows.row(self.segments, row)
            .fold((false, false), |(left, right), segment| {
                let is_left = segment.end <= middle;
                (left || is_left, right || !is_left)
            })
    }

    fn trim(&self, rows: &Rows, mut gutter: Gutter) -> Option<Candidate> {
        self.spend(rows.ids_in(gutter.rows()).len());
        self.trim_end(rows, &mut gutter);
        self.trim_start(rows, &mut gutter);
        let (mut left_rows, mut right_rows) = (0, 0);
        let (mut left_span, mut right_span) = ((usize::MAX, 0), (usize::MAX, 0));
        for row in gutter.first..=gutter.last {
            let (left, right) = self.sides(rows, &gutter, row);
            if left {
                left_rows += 1;
                left_span = (left_span.0.min(row), row);
            }
            if right {
                right_rows += 1;
                right_span = (right_span.0.min(row), row);
            }
        }
        let side_by_side = left_span.0 <= right_span.1 && right_span.0 <= left_span.1;
        let score = left_rows.min(right_rows);
        let is_one_row = left_rows + right_rows < 3;
        let by_column = self.is_written_by_column(rows, &gutter);
        let required = match (score, by_column) {
            (0, _) | (1, false) => return None,
            _ if is_one_row => return None,
            (1, true) => 1.6,
            (2, true) => 1.3,
            (_, true) => 1.0,
            (2, false) => 2.5,
            (3, false) => 1.8,
            (4..=6, false) => 1.3,
            (_, false) => 1.0,
        };
        let is_wide =
            gutter.right - gutter.left >= required * self.smallest_gutter(rows, gutter.first);
        (is_wide && side_by_side).then_some(Candidate {
            score,
            by_column,
            gutter,
        })
    }

    fn is_written_by_column(&self, rows: &Rows, gutter: &Gutter) -> bool {
        let middle = gutter.middle();
        let (mut left, mut right) = ((u32::MAX, 0), (u32::MAX, 0));
        for &id in rows.ids_in(gutter.rows()) {
            let segment = &self.segments[id as usize];
            let side = if segment.end <= middle {
                &mut left
            } else {
                &mut right
            };
            side.0 = side.0.min(segment.first_order);
            side.1 = side.1.max(segment.last_order);
        }
        left.1 < right.0 || right.1 < left.0
    }

    fn row_extent(&self, rows: &Rows, row: usize) -> (f32, f32) {
        rows.row(self.segments, row).fold(
            (f32::INFINITY, f32::NEG_INFINITY),
            |(top, bottom), segment| (top.min(segment.top), bottom.max(segment.bottom)),
        )
    }

    fn orders(&self, rows: &Rows, range: Range<usize>) -> (u32, u32) {
        rows.ids_in(range)
            .iter()
            .map(|&id| &self.segments[id as usize])
            .fold((u32::MAX, 0), |(first, last), segment| {
                (first.min(segment.first_order), last.max(segment.last_order))
            })
    }

    fn wide_gap_after(&self, rows: &Rows, row: usize) -> bool {
        let (top, bottom) = self.row_extent(rows, row);
        let (next_top, _) = self.row_extent(rows, row + 1);
        next_top - bottom > (bottom - top) * 1.2
    }

    fn trim_end(&self, rows: &Rows, gutter: &mut Gutter) {
        let mut row = gutter.last;
        while row > gutter.first && self.sides(rows, gutter, row) != (true, true) {
            if self.wide_gap_after(rows, row - 1)
                && !self.continues_between_columns(
                    rows,
                    gutter,
                    gutter.first..row,
                    row..gutter.last + 1,
                )
            {
                gutter.last = row - 1;
            }
            row -= 1;
        }
    }

    fn trim_start(&self, rows: &Rows, gutter: &mut Gutter) {
        let mut row = gutter.first;
        while row < gutter.last && self.sides(rows, gutter, row) != (true, true) {
            if self.wide_gap_after(rows, row)
                && !self.continues_between_columns(
                    rows,
                    gutter,
                    row + 1..gutter.last + 1,
                    gutter.first..row + 1,
                )
            {
                gutter.first = row + 1;
            }
            row += 1;
        }
    }

    fn continues_between_columns(
        &self,
        rows: &Rows,
        gutter: &Gutter,
        body: Range<usize>,
        tail: Range<usize>,
    ) -> bool {
        let middle = gutter.middle();
        let (tail_first, tail_last) = self.orders(rows, tail);
        let (mut left_last, mut right_first) = (0, u32::MAX);
        for &id in rows.ids_in(body) {
            let segment = &self.segments[id as usize];
            if segment.end <= middle {
                left_last = left_last.max(segment.last_order);
            } else {
                right_first = right_first.min(segment.first_order);
            }
        }
        left_last < tail_first && tail_last < right_first
    }

    fn arrange_band(&self, rows: &Rows, gutter: &Gutter, depth: u32, plan: &mut Plan) {
        let band = gutter.rows();
        let middle = gutter.middle();
        let (left, right): (Vec<u32>, Vec<u32>) = rows
            .ids_in(band.clone())
            .iter()
            .partition(|&&id| self.segments[id as usize].end <= middle);

        let left_column = Column::of(self.segments, &left);
        let right_column = Column::of(self.segments, &right);
        let cuts = self.clean_cuts(rows, band.clone());
        let is_prose = left_column.is_prose() && right_column.is_prose();
        let cut_at_every_row = cuts.len() * 5 >= (band.len() - 1) * 3;

        if self.has_unknown_order(rows, band.clone()) {
            if !is_prose && self.is_aligned(rows, gutter) && self.is_mostly_shared(rows, gutter) {
                plan.add_lines(rows, band);
                return;
            }
        } else if !self.is_written_by_column(rows, gutter) {
            if !cuts.is_empty() && !(is_prose && cut_at_every_row) {
                self.arrange_pieces(rows, gutter, &cuts, depth, plan);
                return;
            }
            if !is_prose && self.is_aligned(rows, gutter) {
                plan.add_lines(rows, band);
                return;
            }
        }
        let right_to_left = (left_column.right_to_left + right_column.right_to_left) * 2
            > left_column.letters + right_column.letters;
        let columns = if right_to_left {
            [right, left]
        } else {
            [left, right]
        };
        for column in columns {
            self.arrange(&Rows::of(self.segments, column), depth + 1, plan);
        }
    }

    fn clean_cuts(&self, rows: &Rows, band: Range<usize>) -> Vec<usize> {
        let mut first_after = vec![u32::MAX; band.len()];
        let mut first = u32::MAX;
        for (position, row) in band.clone().enumerate().rev() {
            first = first.min(self.orders(rows, row..row + 1).0);
            first_after[position] = first;
        }
        let mut cuts = Vec::new();
        let mut last = 0;
        for (position, row) in band.enumerate() {
            if position > 0 && last < first_after[position] {
                cuts.push(row);
            }
            last = last.max(self.orders(rows, row..row + 1).1);
        }
        cuts
    }

    fn arrange_pieces(
        &self,
        rows: &Rows,
        gutter: &Gutter,
        cuts: &[usize],
        depth: u32,
        plan: &mut Plan,
    ) {
        let pieces = pieces_of(gutter, cuts);
        let has_both_sides = |piece: &&Range<usize>| {
            let sides = (*piece).clone().map(|row| self.sides(rows, gutter, row));
            let (left, right) = sides.fold((false, false), |a, b| (a.0 || b.0, a.1 || b.1));
            left && right
        };
        let is_table = pieces.iter().filter(has_both_sides).nth(1).is_some();

        let first_line = plan.lines.len();
        let mut single_rows = gutter.first..gutter.first;
        for piece in pieces {
            if piece.len() == 1 {
                single_rows.end = piece.end;
                continue;
            }
            plan.add_lines(rows, single_rows);
            single_rows = piece.end..piece.end;
            let first_line = plan.lines.len();
            let piece = Rows::of(self.segments, rows.ids_in(piece).to_vec());
            self.arrange(&piece, depth + 1, plan);
            if is_table {
                mark_cells(&mut plan.lines[first_line..]);
            }
        }
        plan.add_lines(rows, single_rows);
        for line in &mut plan.lines[first_line..] {
            line.in_table |= is_table;
        }
    }

    fn has_unknown_order(&self, rows: &Rows, band: Range<usize>) -> bool {
        rows.ids_in(band)
            .iter()
            .any(|&id| self.segments[id as usize].recognized)
    }

    fn is_mostly_shared(&self, rows: &Rows, gutter: &Gutter) -> bool {
        let (mut left_rows, mut right_rows, mut shared) = (0, 0, 0);
        for row in gutter.rows() {
            let (left, right) = self.sides(rows, gutter, row);
            left_rows += usize::from(left);
            right_rows += usize::from(right);
            shared += usize::from(left && right);
        }
        shared * 3 >= left_rows.min(right_rows) * 2
    }

    fn is_aligned(&self, rows: &Rows, gutter: &Gutter) -> bool {
        let tolerance = if self.has_unknown_order(rows, gutter.rows()) {
            ALIGNED_WHEN_RECOGNIZED
        } else {
            ALIGNED
        };
        let (mut shared, mut aligned) = (0, 0);
        for row in gutter.first..=gutter.last {
            if self.sides(rows, gutter, row) != (true, true) {
                continue;
            }
            shared += 1;
            let (lowest, highest, size) = rows.row(self.segments, row).fold(
                (f32::INFINITY, f32::NEG_INFINITY, 0.0_f32),
                |(lowest, highest, size), segment| {
                    (
                        lowest.min(segment.baseline),
                        highest.max(segment.baseline),
                        size.max(segment.size),
                    )
                },
            );
            if highest - lowest <= size * tolerance {
                aligned += 1;
            }
        }
        shared > 0 && aligned * 10 >= shared * 7
    }
}

fn pieces_of(gutter: &Gutter, cuts: &[usize]) -> Vec<Range<usize>> {
    let starts = [gutter.first].into_iter().chain(cuts.iter().copied());
    let ends = cuts.iter().copied().chain([gutter.last + 1]);
    starts.zip(ends).map(|(start, end)| start..end).collect()
}

fn mark_cells(lines: &mut [PlannedLine]) {
    for index in 1..lines.len() {
        if lines[index - 1].block != lines[index].block {
            lines[index - 1].ends_cell = true;
        }
    }
}

struct Column {
    letters: u32,
    right_to_left: u32,
    full_lines: usize,
    lines: usize,
}

impl Column {
    fn of(segments: &[Segment], ids: &[u32]) -> Self {
        let mut column = Self {
            letters: 0,
            right_to_left: 0,
            full_lines: 0,
            lines: 0,
        };
        let (mut start, mut end) = (f32::INFINITY, f32::NEG_INFINITY);
        for &id in ids {
            let segment = &segments[id as usize];
            column.letters += segment.letters;
            column.right_to_left += segment.right_to_left;
            start = start.min(segment.start);
            end = end.max(segment.end);
        }
        let rows = Rows::of(segments, ids.to_vec());
        column.lines = rows.rows.len();
        column.full_lines = (0..rows.rows.len())
            .filter(|&row| {
                let covered: f32 = rows
                    .row(segments, row)
                    .map(|segment| segment.end - segment.start)
                    .sum();
                covered >= (end - start) * 0.85
            })
            .count();
        column
    }

    fn is_prose(&self) -> bool {
        self.lines >= 4
            && self.letters as usize >= self.lines * 22
            && self.full_lines * 10 >= self.lines * 7
    }
}
