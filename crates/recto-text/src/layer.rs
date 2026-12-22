use crate::area::{Frame, TextQuad, Tilt};
use crate::characters::{is_ideographic, is_right_to_left};
use crate::recognized::Doubt;
use crate::unread::Unread;
use recto_document::{PagePoint, PageRect};
use std::ops::Range;
use std::sync::OnceLock;
use unicode_segmentation::UnicodeSegmentation;

const LONGEST_WORD_LINES: usize = 4;
const LONGEST_SEGMENTED_TEXT: usize = 2_000;
const WIDEST_PAINTED_GAP: f32 = 3.0;
const FAR_FROM_BLOCK: f32 = 0.75;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Character {
    pub(crate) value: char,
    pub(crate) start: f32,
    pub(crate) end: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineEnding {
    Space,
    Joined,
    Dehyphenated,
    Line,
    Paragraph,
    Cell,
}

#[derive(Debug, Clone)]
pub(crate) struct Line {
    pub(crate) characters: Range<u32>,
    pub(crate) frame: u16,
    pub(crate) mixed_directions: bool,
    pub(crate) ending: LineEnding,
    pub(crate) monospaced: bool,
    pub(crate) in_table: bool,
    pub(crate) size: f32,
    pub(crate) baseline: f32,
    pub(crate) start: f32,
    pub(crate) end: f32,
    pub(crate) top: f32,
    pub(crate) bottom: f32,
    pub(crate) joined_top: f32,
    pub(crate) joined_bottom: f32,
    pub(crate) tilt: Tilt,
}

#[derive(Debug, Clone)]
pub(crate) struct Block {
    pub(crate) lines: Range<u32>,
    pub(crate) frame: u16,
    pub(crate) start: f32,
    pub(crate) end: f32,
    pub(crate) top: f32,
    pub(crate) bottom: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineBreaks {
    #[default]
    JoinParagraphs,
    KeepLines,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hyphens {
    JoinWords,
    KeepHyphen,
}

#[derive(Debug, Default)]
pub struct TextLayer {
    pub(crate) characters: Vec<Character>,
    pub(crate) lines: Vec<Line>,
    pub(crate) blocks: Vec<Block>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) complete: bool,
    pub(crate) folded: OnceLock<Box<str>>,
    pub(crate) doubts: Vec<Doubt>,
    pub(crate) unread: Option<Box<Unread>>,
}

impl TextLayer {
    pub fn len(&self) -> usize {
        self.characters.len()
    }

    pub fn is_empty(&self) -> bool {
        self.characters.is_empty()
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    pub fn unread(&self) -> Option<&Unread> {
        self.unread.as_deref()
    }

    pub fn has_recognized_text(&self) -> bool {
        !self.doubts.is_empty()
    }

    pub fn is_recognized(&self, range: Range<usize>) -> bool {
        self.doubts
            .get(self.within(range))
            .is_some_and(|doubts| doubts.iter().any(|doubt| doubt.recognized))
    }

    pub fn text(&self) -> String {
        self.text_in(0..self.len(), LineBreaks::default())
    }

    fn within(&self, range: Range<usize>) -> Range<usize> {
        let end = range.end.min(self.len());
        range.start.min(end)..end
    }

    pub fn text_in(&self, range: Range<usize>, line_breaks: LineBreaks) -> String {
        let range = self.within(range);
        let mut text = String::with_capacity(range.len() + range.len() / 16);
        self.visit(range, line_breaks, Hyphens::JoinWords, |character, _| {
            text.push(character);
        });
        text
    }

    pub fn areas(&self, range: Range<usize>) -> Vec<TextQuad> {
        self.areas_with(range, |line| (line.joined_top, line.joined_bottom))
    }

    pub fn tight_areas(&self, range: Range<usize>) -> Vec<TextQuad> {
        self.areas_with(range, |line| (line.top, line.bottom))
    }

    pub fn character_at(&self, point: PagePoint) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for line in &self.lines {
            let height = line.bottom - line.top;
            if best.is_some_and(|(smallest, _)| height >= smallest) {
                continue;
            }
            let frame = &self.frames[usize::from(line.frame)];
            let along = frame.along(point.x, point.y);
            let across = frame.across(point.x, point.y);
            let across = across - line.tilt.at(along);
            let is_inside = (line.start..=line.end).contains(&along)
                && (line.joined_top..=line.joined_bottom).contains(&across);
            if is_inside {
                best = Some((height, self.nearest_character(line, along)));
            }
        }
        best.map(|(_, character)| character)
    }

    pub fn word_at(&self, point: PagePoint) -> Option<Range<usize>> {
        let character = self.character_at(point)?;
        let is_space = self.characters[character].value.is_whitespace();
        (!is_space).then(|| self.word_around(character))
    }

    pub fn position_near(&self, point: PagePoint) -> usize {
        self.nearest(point, None).1
    }

    pub(crate) fn nearest(&self, point: PagePoint, frame: Option<u16>) -> (usize, usize) {
        if let Some(character) = self.character_at(point) {
            let line = &self.lines[self.line_of(character)];
            if frame.is_none_or(|frame| frame == line.frame) {
                return (character, self.side_of(line, character, point));
            }
        }
        let Some(block) = self.nearest_block(point, frame) else {
            return (0, 0);
        };
        let along = self.frames[usize::from(block.frame)].along(point.x, point.y);
        let across = self.frames[usize::from(block.frame)].across(point.x, point.y);
        let lines = &self.lines[block.lines.start as usize..block.lines.end as usize];
        let (first, last) = (&lines[0].characters, &lines[lines.len() - 1].characters);
        let margin = lines[0].size * FAR_FROM_BLOCK;
        if across < block.top - margin {
            return (first.start as usize, first.start as usize);
        }
        if across > block.bottom + margin {
            return (last.end as usize - 1, last.end as usize);
        }
        let distance = |line: &Line| {
            let across = across - line.tilt.at(along.clamp(line.start, line.end));
            (
                outside(across, line.joined_top, line.joined_bottom),
                outside(along, line.start, line.end),
            )
        };
        let nearest = lines.iter().min_by(|a, b| {
            let (first, second) = (distance(a), distance(b));
            first
                .0
                .total_cmp(&second.0)
                .then(first.1.total_cmp(&second.1))
        });
        nearest.map_or((0, 0), |line| {
            let character = self.nearest_character(line, along);
            (character, self.side_of(line, character, point))
        })
    }

    pub fn word_around(&self, character: usize) -> Range<usize> {
        if character >= self.len() {
            return self.len()..self.len();
        }
        let line = self.line_of(character);
        let (first, last) = self.lines_joined_with(line);
        let mut span =
            self.lines[first].characters.start as usize..self.lines[last].characters.end as usize;
        if span.len() > LONGEST_SEGMENTED_TEXT {
            span.start = span
                .start
                .max(character.saturating_sub(LONGEST_SEGMENTED_TEXT / 2));
            span.end = span.end.min(character + LONGEST_SEGMENTED_TEXT / 2);
        }
        let mut text = String::new();
        let mut sources = Vec::new();
        self.visit(
            span,
            LineBreaks::JoinParagraphs,
            Hyphens::JoinWords,
            |value, source| {
                text.push(value);
                sources.extend(std::iter::repeat_n(source, value.len_utf8()));
            },
        );
        let Some(target) = sources.iter().rposition(|&source| source <= character) else {
            return character..character + 1;
        };
        text.split_word_bound_indices()
            .find(|(start, word)| (*start..start + word.len()).contains(&target))
            .map_or(character..character + 1, |(start, word)| {
                sources[start]..sources[start + word.len() - 1] + 1
            })
    }

    pub fn line_around(&self, character: usize) -> Range<usize> {
        if character >= self.len() {
            return self.len()..self.len();
        }
        let line = &self.lines[self.line_of(character)];
        line.characters.start as usize..line.characters.end as usize
    }

    pub fn paragraph_around(&self, character: usize) -> Range<usize> {
        if character >= self.len() {
            return self.len()..self.len();
        }
        let mut first = self.line_of(character);
        let mut last = first;
        while first > 0 && self.lines[first - 1].continues_paragraph() {
            first -= 1;
        }
        while last + 1 < self.lines.len() && self.lines[last].continues_paragraph() {
            last += 1;
        }
        self.lines[first].characters.start as usize..self.lines[last].characters.end as usize
    }

    pub(crate) fn middle_of(&self, character: usize) -> Option<PagePoint> {
        let area = self.tight_areas(character..character.checked_add(1)?);
        let area = area.first()?;
        Some(PagePoint {
            x: (area.top_start.x + area.bottom_end.x) / 2.0,
            y: (area.top_start.y + area.bottom_end.y) / 2.0,
        })
    }

    pub(crate) fn frame_at(&self, position: usize) -> Option<u16> {
        let last = self.len().checked_sub(1)?;
        Some(self.lines[self.line_of(position.min(last))].frame)
    }

    pub(crate) fn line_of(&self, character: usize) -> usize {
        self.lines
            .partition_point(|line| line.characters.end as usize <= character)
            .min(self.lines.len().saturating_sub(1))
    }

    pub(crate) fn memory(&self) -> usize {
        let folded_bytes = self.characters.len() * 5 / 4;
        size_of::<Self>()
            + self.characters.capacity() * size_of::<Character>()
            + self.lines.capacity() * size_of::<Line>()
            + self.blocks.capacity() * size_of::<Block>()
            + self.frames.capacity() * size_of::<Frame>()
            + self.doubts.capacity() * size_of::<Doubt>()
            + self.unread.as_deref().map_or(0, Unread::memory)
            + folded_bytes
    }

    pub(crate) fn visit(
        &self,
        range: Range<usize>,
        line_breaks: LineBreaks,
        hyphens: Hyphens,
        mut emit: impl FnMut(char, usize),
    ) {
        let range = self.within(range);
        if range.is_empty() {
            return;
        }
        let mut moved_break = false;
        for line in &self.lines[self.line_of(range.start)..] {
            let (start, end) = (line.characters.start as usize, line.characters.end as usize);
            if start >= range.end {
                break;
            }
            let goes_on = range.end > end;
            let drops_hyphen =
                goes_on && line.ending == LineEnding::Dehyphenated && hyphens == Hyphens::JoinWords;
            let shown = range.start.max(start)..range.end.min(end - usize::from(drops_hyphen));
            for index in shown {
                let value = self.characters[index].value;
                if moved_break && value.is_whitespace() {
                    emit('\n', index);
                    moved_break = false;
                } else {
                    emit(value, index);
                }
            }
            moved_break = false;
            if !goes_on {
                break;
            }
            match (line.ending, line_breaks) {
                (LineEnding::Joined | LineEnding::Dehyphenated, _) => {
                    moved_break = line_breaks == LineBreaks::KeepLines;
                }
                (LineEnding::Cell, _) => emit('\t', end - 1),
                (LineEnding::Paragraph, _) => {
                    emit('\n', end - 1);
                    emit('\n', end - 1);
                }
                (LineEnding::Space, LineBreaks::JoinParagraphs) => emit(' ', end - 1),
                (LineEnding::Line | LineEnding::Space, _) => emit('\n', end - 1),
            }
        }
    }

    fn areas_with(
        &self,
        range: Range<usize>,
        extent: impl Fn(&Line) -> (f32, f32),
    ) -> Vec<TextQuad> {
        let range = self.within(range);
        let mut areas = Vec::new();
        if range.is_empty() {
            return areas;
        }
        for line in &self.lines[self.line_of(range.start)..] {
            let shared = range.start.max(line.characters.start as usize)
                ..range.end.min(line.characters.end as usize);
            if shared.is_empty() {
                break;
            }
            let frame = &self.frames[usize::from(line.frame)];
            let (top, bottom) = extent(line);
            let is_wide_gap =
                |c: &Character| c.value == '\t' && c.end - c.start > line.size * WIDEST_PAINTED_GAP;
            for selected in self.characters[shared].split(is_wide_gap) {
                if line.mixed_directions {
                    for (start, end) in joined_spans(selected) {
                        areas.push(frame.tilted_quad((start, end), (top, bottom), line.tilt));
                    }
                } else if !selected.is_empty() {
                    let start = selected.iter().map(|c| c.start);
                    let end = selected.iter().map(|c| c.end);
                    let start = start.fold(f32::INFINITY, f32::min);
                    let end = end.fold(f32::NEG_INFINITY, f32::max);
                    areas.push(frame.tilted_quad((start, end), (top, bottom), line.tilt));
                }
            }
        }
        areas
    }

    fn nearest_character(&self, line: &Line, along: f32) -> usize {
        let characters =
            &self.characters[line.characters.start as usize..line.characters.end as usize];
        let nearest = characters
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                let first = outside(along, a.start, a.end);
                let second = outside(along, b.start, b.end);
                first.total_cmp(&second)
            })
            .map_or(0, |(index, _)| index);
        line.characters.start as usize + nearest
    }

    fn side_of(&self, line: &Line, character: usize, point: PagePoint) -> usize {
        let frame = &self.frames[usize::from(line.frame)];
        let along = frame.along(point.x, point.y);
        let shape = &self.characters[character];
        let is_past_middle = along > (shape.start + shape.end) / 2.0;
        let reads_leftwards = line.mixed_directions && is_right_to_left(shape.value);
        character + usize::from(is_past_middle != reads_leftwards)
    }

    fn nearest_block(&self, point: PagePoint, frame: Option<u16>) -> Option<&Block> {
        let distance = |block: &Block| {
            let frame = &self.frames[usize::from(block.frame)];
            let along = frame.along(point.x, point.y);
            let across = frame.across(point.x, point.y);
            outside(along, block.start, block.end).hypot(outside(across, block.top, block.bottom))
        };
        self.blocks
            .iter()
            .filter(|block| frame.is_none_or(|frame| frame == block.frame))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }

    fn lines_joined_with(&self, line: usize) -> (usize, usize) {
        let joins =
            |line: &Line| matches!(line.ending, LineEnding::Dehyphenated | LineEnding::Joined);
        let mut first = line;
        while first > 0 && line - first < LONGEST_WORD_LINES && joins(&self.lines[first - 1]) {
            first -= 1;
        }
        let mut last = line;
        while last + 1 < self.lines.len()
            && last - line < LONGEST_WORD_LINES
            && joins(&self.lines[last])
        {
            last += 1;
        }
        (first, last)
    }

    pub fn bounds(&self, range: Range<usize>) -> Option<PageRect> {
        self.tight_areas(range)
            .iter()
            .map(TextQuad::bounds)
            .reduce(|all, area| all.union(&area))
    }
}

impl Line {
    fn continues_paragraph(&self) -> bool {
        matches!(
            self.ending,
            LineEnding::Space | LineEnding::Joined | LineEnding::Dehyphenated
        )
    }
}

fn outside(value: f32, start: f32, end: f32) -> f32 {
    (start - value).max(value - end).max(0.0)
}

fn joined_spans(characters: &[Character]) -> Vec<(f32, f32)> {
    let mut spans: Vec<(f32, f32)> = characters.iter().map(|c| (c.start, c.end)).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut joined: Vec<(f32, f32)> = Vec::new();
    for (start, end) in spans {
        match joined.last_mut() {
            Some(last) if start <= last.1 + 0.5 => last.1 = last.1.max(end),
            _ => joined.push((start, end)),
        }
    }
    joined
}

pub(crate) fn needs_no_space(before: char, after: char) -> bool {
    is_ideographic(before) && is_ideographic(after)
}
