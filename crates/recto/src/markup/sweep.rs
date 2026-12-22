use crate::motion::{Beat, Spring};
use recto_document::PagePoint;
use recto_edit::Quad;
use recto_text::TextQuad;

const FOLLOWING: f32 = 0.045;
const ROOM_ABOVE: f32 = 0.07;
const JOINING: f32 = 0.2;
const SWEEPING: f32 = 0.34;
const LEAVING: f32 = 0.14;
const ROW_DELAY: f32 = 0.07;
const LONGEST_DELAY: f32 = 0.28;
const TOLERANCE: f32 = 0.05;
const SAME_ROW: f32 = 0.6;
const JOINED_WITHIN: f32 = 0.35;
const THINNEST: f32 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Track {
    page: usize,
    direction: (f32, f32),
    down: (f32, f32),
    top: f32,
    bottom: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    track: Track,
    from: f32,
    to: f32,
}

impl Span {
    pub fn of(page: usize, quad: &TextQuad) -> Option<Self> {
        let across = (
            quad.top_end.x - quad.top_start.x,
            quad.top_end.y - quad.top_start.y,
        );
        let length = across.0.hypot(across.1);
        let height = (
            quad.bottom_start.x - quad.top_start.x,
            quad.bottom_start.y - quad.top_start.y,
        );
        let depth = height.0.hypot(height.1);
        if !(length > 1e-3 && depth > 1e-3) {
            return None;
        }
        let direction = (across.0 / length, across.1 / length);
        let down = (height.0 / depth, height.1 / depth);
        let from = quad.top_start.x * direction.0 + quad.top_start.y * direction.1;
        let top = quad.top_start.x * down.0 + quad.top_start.y * down.1;
        Some(Self {
            track: Track {
                page,
                direction,
                down,
                top,
                bottom: top + depth,
            },
            from,
            to: from + length,
        })
    }

    pub fn page(&self) -> usize {
        self.track.page
    }

    fn height(&self) -> f32 {
        self.track.bottom - self.track.top
    }

    fn continues(&self, other: &Self) -> bool {
        let reach = self.height() * JOINED_WITHIN;
        let near = |own: f32, other: f32| (own - other).abs() < reach;
        self.is_beside(other)
            && near(self.track.top, other.track.top)
            && near(self.track.bottom, other.track.bottom)
            && other.from < self.to + reach
            && other.to > self.from - reach
    }

    fn is_beside(&self, other: &Self) -> bool {
        let along = self.track.direction.0 * other.track.direction.0
            + self.track.direction.1 * other.track.direction.1;
        self.track.page == other.track.page && along > 0.999
    }

    fn is_same_row(&self, other: &Self) -> bool {
        let shared =
            self.track.bottom.min(other.track.bottom) - self.track.top.max(other.track.top);
        self.is_beside(other)
            && shared > self.height().min(other.height()) * SAME_ROW
            && self.from < other.to + self.height()
            && other.from < self.to + self.height()
    }

    pub fn quad(&self) -> Quad {
        let Track {
            direction,
            down,
            top,
            bottom,
            ..
        } = self.track;
        let at = |along: f32, across: f32| PagePoint {
            x: along * direction.0 + across * down.0,
            y: along * direction.1 + across * down.1,
        };
        Quad {
            top_left: at(self.from, top),
            top_right: at(self.to, top),
            bottom_left: at(self.from, bottom),
            bottom_right: at(self.to, bottom),
        }
    }

    pub fn with_room_above(mut self) -> Self {
        self.track.top -= self.height() * ROOM_ABOVE;
        self
    }
}

pub fn spans_of(page: usize, quads: &[TextQuad]) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for span in quads.iter().filter_map(|quad| Span::of(page, quad)) {
        match spans.last_mut().filter(|last| last.continues(&span)) {
            Some(last) => {
                last.from = last.from.min(span.from);
                last.to = last.to.max(span.to);
                last.track.top = last.track.top.min(span.track.top);
                last.track.bottom = last.track.bottom.max(span.track.bottom);
            }
            None => spans.push(span),
        }
    }
    spans
}

#[derive(Debug)]
struct Row {
    goal: Span,
    from: Spring,
    to: Spring,
    delay: f32,
    live: bool,
}

impl Row {
    fn at(goal: Span, start: f32, response: f32, delay: f32) -> Self {
        let edge = |to: f32| {
            let mut spring = Spring::with_tolerance(start, response, TOLERANCE);
            spring.aim(to);
            spring
        };
        Self {
            goal,
            from: edge(goal.from),
            to: edge(goal.to),
            delay,
            live: true,
        }
    }

    fn span(&self) -> Span {
        Span {
            from: self.from.value(),
            to: self.to.value(),
            ..self.goal
        }
    }
}

#[derive(Debug, Default)]
pub struct Sweep {
    rows: Vec<Row>,
}

impl Sweep {
    pub fn across(spans: &[Span]) -> Self {
        let step = ROW_DELAY.min(LONGEST_DELAY / spans.len().max(1) as f32);
        Self {
            rows: spans
                .iter()
                .enumerate()
                .map(|(index, span)| Row::at(*span, span.from, SWEEPING, index as f32 * step))
                .collect(),
        }
    }

    pub fn follow(&mut self, spans: &[Span], backwards: bool) {
        let is_first = self.rows.is_empty();
        for row in &mut self.rows {
            row.live = false;
        }
        for span in spans {
            let known = self
                .rows
                .iter_mut()
                .find(|row| !row.live && row.goal.is_same_row(span));
            if let Some(row) = known {
                row.live = true;
                row.goal = *span;
                row.from.aim_with(span.from, FOLLOWING);
                row.to.aim_with(span.to, FOLLOWING);
                continue;
            }
            let start = if backwards { span.to } else { span.from };
            let response = if is_first { FOLLOWING } else { JOINING };
            self.rows.push(Row::at(*span, start, response, 0.0));
        }
        for row in self.rows.iter_mut().filter(|row| !row.live) {
            let end = if backwards {
                row.goal.to
            } else {
                row.goal.from
            };
            row.from.aim_with(end, LEAVING);
            row.to.aim_with(end, LEAVING);
        }
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let mut moving = false;
        for row in &mut self.rows {
            if row.delay > 0.0 && !beat.instant {
                row.delay -= beat.seconds;
                moving = true;
                continue;
            }
            moving |= row.from.advance(beat);
            moving |= row.to.advance(beat);
        }
        self.rows
            .retain(|row| row.live || row.from.is_moving() || row.to.is_moving());
        moving
    }

    pub fn is_moving(&self) -> bool {
        self.rows
            .iter()
            .any(|row| row.delay > 0.0 || row.from.is_moving() || row.to.is_moving())
    }

    pub fn spans_on(&self, page: usize) -> impl Iterator<Item = Span> {
        self.rows
            .iter()
            .map(Row::span)
            .filter(move |span| span.track.page == page && span.to - span.from > THINNEST)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Beat = Beat {
        seconds: 1.0 / 120.0,
        instant: false,
    };

    fn quad(left: f32, top: f32, right: f32) -> TextQuad {
        let at = |x, y| PagePoint { x, y };
        TextQuad {
            top_start: at(left, top),
            top_end: at(right, top),
            bottom_end: at(right, top + 12.0),
            bottom_start: at(left, top + 12.0),
        }
    }

    fn width(sweep: &Sweep) -> f32 {
        sweep.spans_on(0).map(|span| span.to - span.from).sum()
    }

    #[test]
    fn words_of_a_line_become_one_span() {
        let spans = spans_of(
            0,
            &[
                quad(10.0, 5.0, 40.0),
                quad(41.0, 5.0, 80.0),
                quad(10.0, 25.0, 60.0),
                quad(200.0, 25.0, 240.0),
            ],
        );
        let widths: Vec<_> = spans.iter().map(|span| span.to - span.from).collect();
        assert_eq!(widths, [70.0, 50.0, 40.0]);
        assert_eq!(spans[0].quad().top_left, PagePoint { x: 10.0, y: 5.0 });
        assert_eq!(spans[0].quad().bottom_right, PagePoint { x: 80.0, y: 17.0 });
    }

    #[test]
    fn a_turned_line_keeps_its_corners() {
        let at = |x, y| PagePoint { x, y };
        let turned = TextQuad {
            top_start: at(50.0, 100.0),
            top_end: at(50.0, 40.0),
            bottom_end: at(62.0, 40.0),
            bottom_start: at(62.0, 100.0),
        };
        let span = Span::of(0, &turned).expect("a span");
        let quad = span.quad();
        assert_eq!(
            (quad.top_left, quad.bottom_right),
            (at(50.0, 100.0), at(62.0, 40.0))
        );
    }

    #[test]
    fn the_mark_grows_from_the_start_of_each_line() {
        let spans = spans_of(0, &[quad(10.0, 5.0, 110.0), quad(10.0, 25.0, 60.0)]);
        let mut sweep = Sweep::across(&spans);
        let mut last = 0.0;
        for _ in 0..200 {
            sweep.advance(FRAME);
            let now = width(&sweep);
            assert!(now >= last - 1e-3);
            last = now;
        }
        assert!(!sweep.is_moving());
        assert_eq!(last, 150.0);
    }

    #[test]
    fn the_mark_follows_the_pointer_in_both_directions() {
        let mut sweep = Sweep::default();
        sweep.follow(&spans_of(0, &[quad(10.0, 5.0, 60.0)]), false);
        for _ in 0..4 {
            sweep.advance(FRAME);
        }
        assert!(width(&sweep) > 25.0);
        sweep.follow(
            &spans_of(0, &[quad(10.0, 5.0, 200.0), quad(10.0, 25.0, 40.0)]),
            false,
        );
        for _ in 0..100 {
            sweep.advance(FRAME);
        }
        assert_eq!(width(&sweep), 220.0);
        sweep.follow(&spans_of(0, &[quad(10.0, 5.0, 30.0)]), false);
        for _ in 0..100 {
            sweep.advance(FRAME);
        }
        assert_eq!((width(&sweep), sweep.rows.len()), (20.0, 1));
    }
}
