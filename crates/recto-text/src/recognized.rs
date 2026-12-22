use crate::area::{Frame, Tilt};
use crate::glyphs::{Glyph, GlyphText, PageGlyphs, Recognized, Run};
use crate::unread::is_readable;
use kurbo::Rect;
use recto_document::{PagePoint, PageSize};

pub const MOST_ALTERNATIVES: usize = 2;

const MOST_LINES: usize = 5_000;
const MOST_CHARACTERS: usize = 100_000;
const SIZES: std::ops::RangeInclusive<f32> = 0.5..=5_000.0;
const FARTHEST: f32 = 1.0e6;
const SAME_DIRECTION_DEGREES: f32 = 6.0;
const NEARLY_STRAIGHT_DEGREES: f32 = 0.5;
const ASCENT: f32 = 0.75;
const DESCENT: f32 = 0.24;
const COVER_CELLS: usize = 512;
const SMALLEST_COVER_CELL: f64 = 1.5;

#[derive(Debug, Clone, PartialEq)]
pub struct RecognizedLine {
    pub origin: PagePoint,
    pub direction: (f32, f32),
    pub size: f32,
    pub characters: Vec<RecognizedCharacter>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecognizedCharacter {
    pub value: char,
    pub start: f32,
    pub end: f32,
    pub certainty: f32,
    pub alternatives: [Option<char>; MOST_ALTERNATIVES],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Doubt {
    pub(crate) certainty: u8,
    pub(crate) recognized: bool,
    pub(crate) alternatives: [Option<char>; MOST_ALTERNATIVES],
}

impl Doubt {
    pub(crate) const NONE: Self = Self {
        certainty: u8::MAX,
        recognized: false,
        alternatives: [None; MOST_ALTERNATIVES],
    };

    pub(crate) const RECOGNIZED_SPACE: Self = Self {
        recognized: true,
        ..Self::NONE
    };

    fn of(character: &RecognizedCharacter) -> Self {
        Self {
            certainty: (character.certainty.clamp(0.0, 1.0) * 255.0).round() as u8,
            recognized: true,
            alternatives: character.alternatives,
        }
    }
}

impl RecognizedLine {
    pub fn text(&self) -> String {
        self.characters
            .iter()
            .map(|character| character.value)
            .collect()
    }

    fn degrees(&self) -> f32 {
        self.direction.1.atan2(self.direction.0).to_degrees()
    }

    fn length(&self) -> f32 {
        let start = self.characters.first().map_or(0.0, |first| first.start);
        let end = self.characters.last().map_or(0.0, |last| last.end);
        (end - start).max(0.0)
    }

    pub(crate) fn is_usable(&self) -> bool {
        let is_near = |value: f32| value.is_finite() && value.abs() < FARTHEST;
        SIZES.contains(&self.size)
            && is_near(self.origin.x)
            && is_near(self.origin.y)
            && (0.9..1.1).contains(&self.direction.0.hypot(self.direction.1))
            && self
                .characters
                .iter()
                .all(|c| is_near(c.start) && is_near(c.end) && c.start <= c.end)
    }
}

fn turn_between(first: f32, second: f32) -> f32 {
    (second - first + 180.0).rem_euclid(360.0) - 180.0
}

fn directions_of(page: &PageGlyphs, lines: &[&RecognizedLine]) -> Vec<f32> {
    let mut weights: Vec<(f32, f32, bool)> = Vec::new();
    let mut last_run = None;
    for glyph in &page.glyphs {
        if last_run == Some(glyph.run) {
            continue;
        }
        last_run = Some(glyph.run);
        let run = &page.runs[glyph.run as usize];
        let degrees = run.direction.1.atan2(run.direction.0).to_degrees();
        if !run.mirrored && !weights.iter().any(|known| known.0 == degrees) && weights.len() < 32 {
            weights.push((degrees, f32::INFINITY, true));
        }
    }
    let mut lengths: Vec<(f32, f32)> = lines
        .iter()
        .map(|line| (line.degrees(), line.length().max(line.size)))
        .collect();
    lengths.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (degrees, length) in lengths {
        let known = weights
            .iter_mut()
            .find(|known| turn_between(known.0, degrees).abs() < SAME_DIRECTION_DEGREES);
        match known {
            Some((_, _, true)) => {}
            Some((middle, weight, false)) => {
                *middle += turn_between(*middle, degrees) * length / (*weight + length);
                *weight += length;
            }
            None => weights.push((degrees, length, false)),
        }
    }
    weights
        .into_iter()
        .map(|(degrees, _, is_real)| {
            let straight = (degrees / 90.0).round() * 90.0;
            let is_straight = (degrees - straight).abs() < NEARLY_STRAIGHT_DEGREES;
            if is_straight && !is_real {
                straight
            } else {
                degrees
            }
        })
        .collect()
}

fn unit(degrees: f32) -> (f32, f32) {
    match degrees {
        0.0 => (1.0, 0.0),
        90.0 => (0.0, 1.0),
        -90.0 => (0.0, -1.0),
        180.0 | -180.0 => (-1.0, 0.0),
        _ => (degrees.to_radians().cos(), degrees.to_radians().sin()),
    }
}

pub(crate) fn add_recognized(page: &mut PageGlyphs, lines: &[RecognizedLine], size: PageSize) {
    let lines: Vec<&RecognizedLine> = lines
        .iter()
        .take(MOST_LINES)
        .filter(|line| line.is_usable())
        .collect();
    if lines.is_empty() {
        return;
    }
    let cover = Cover::of(page, size);
    let directions = directions_of(page, &lines);
    let mut recognized = Recognized {
        first_glyph: page.glyphs.len(),
        doubts: Vec::new(),
    };
    for line in lines {
        if recognized.doubts.len() + line.characters.len() > MOST_CHARACTERS {
            break;
        }
        let nearest = directions
            .iter()
            .copied()
            .min_by(|a, b| {
                let turn = |degrees: f32| turn_between(degrees, line.degrees()).abs();
                turn(*a).total_cmp(&turn(*b))
            })
            .unwrap_or(0.0);
        append(page, &mut recognized, line, unit(nearest), &cover);
    }
    page.recognized = Some(recognized);
}

fn append(
    page: &mut PageGlyphs,
    recognized: &mut Recognized,
    line: &RecognizedLine,
    direction: (f32, f32),
    cover: &Cover,
) {
    let kept: Vec<bool> = words_free_of_real_text(line, cover);
    if !kept.contains(&true) {
        return;
    }
    let frame = Frame::new(direction, false);
    let place = |along: f32| {
        let x = line.origin.x + line.direction.0 * along;
        let y = line.origin.y + line.direction.1 * along;
        (frame.along(x, y), frame.across(x, y))
    };
    let first = line.characters.first().map_or(0.0, |first| first.start);
    let (from, to) = (place(first), place(first + line.length().max(line.size)));
    let slope = (to.1 - from.1) / (to.0 - from.0).max(f32::MIN_POSITIVE);
    let tilt = Tilt {
        slope: if slope.is_finite() { slope } else { 0.0 },
        pivot: (from.0 + to.0) / 2.0,
    };
    let baseline = (from.1 + to.1) / 2.0;
    let run = page.runs.len() as u32;
    page.runs.push(Run::recognized(
        direction,
        line.size,
        (ASCENT, DESCENT),
        tilt,
    ));
    for (character, is_kept) in line.characters.iter().zip(kept) {
        if !is_kept {
            continue;
        }
        let (start, end) = (place(character.start).0, place(character.end).0);
        let position = frame.point(start, baseline);
        page.glyphs.push(Glyph {
            x: position.x,
            y: position.y,
            advance: (end - start).max(0.0),
            run,
            text: if character.value.is_whitespace() {
                GlyphText::Character(' ')
            } else {
                GlyphText::Character(character.value)
            },
        });
        recognized.doubts.push(Doubt::of(character));
    }
}

fn words_free_of_real_text(line: &RecognizedLine, cover: &Cover) -> Vec<bool> {
    let side = (-line.direction.1, line.direction.0);
    let is_covered = |character: &RecognizedCharacter| {
        let along = (character.start + character.end) / 2.0;
        let rise = -line.size * 0.3;
        cover.hides(PagePoint {
            x: line.origin.x + line.direction.0 * along + side.0 * rise,
            y: line.origin.y + line.direction.1 * along + side.1 * rise,
        })
    };
    let mut kept = Vec::with_capacity(line.characters.len());
    for word in line
        .characters
        .split_inclusive(|character| character.value.is_whitespace())
    {
        let letters = word.iter().filter(|c| !c.value.is_whitespace());
        let hidden = letters.clone().filter(|c| is_covered(c)).count();
        let is_free = hidden * 2 < letters.count().max(1);
        kept.extend(word.iter().map(|_| is_free));
    }
    kept
}

struct Cover {
    side: f64,
    columns: usize,
    rows: usize,
    cells: Vec<bool>,
}

impl Cover {
    fn of(page: &PageGlyphs, size: PageSize) -> Self {
        let (width, height) = (f64::from(size.width), f64::from(size.height));
        let side = (width.max(height) / COVER_CELLS as f64).max(SMALLEST_COVER_CELL);
        let count = |length: f64| ((length / side).ceil() as usize).clamp(1, COVER_CELLS);
        let mut cover = Self {
            side,
            columns: count(width),
            rows: count(height),
            cells: Vec::new(),
        };
        if page.glyphs.iter().any(|glyph| is_readable(glyph.text)) {
            cover.cells = vec![false; cover.columns * cover.rows];
            for glyph in page.glyphs.iter().filter(|glyph| is_readable(glyph.text)) {
                cover.mark(page.area_of(glyph));
            }
        }
        cover
    }

    fn mark(&mut self, area: Rect) {
        let first = |start: f64| (start / self.side).max(0.0) as usize;
        let end = |end: f64, count: usize| ((end / self.side).ceil().max(0.0) as usize).min(count);
        let columns = first(area.x0)..end(area.x1, self.columns);
        for row in first(area.y0)..end(area.y1, self.rows) {
            let start = row * self.columns;
            if columns.start < columns.end {
                self.cells[start + columns.start..start + columns.end].fill(true);
            }
        }
    }

    fn hides(&self, point: PagePoint) -> bool {
        if point.x < 0.0 || point.y < 0.0 {
            return false;
        }
        let column = (f64::from(point.x) / self.side) as usize;
        let row = (f64::from(point.y) / self.side) as usize;
        column < self.columns
            && row < self.rows
            && self
                .cells
                .get(row * self.columns + column)
                .copied()
                .unwrap_or(false)
    }
}
