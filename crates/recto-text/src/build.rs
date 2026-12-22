use crate::area::Tilt;
use crate::characters::{
    HYPHEN, SOFT_HYPHEN, is_bullet, is_combining_mark, is_hyphen, is_right_to_left,
};
use crate::glyphs::{GlyphText, PageGlyphs};
use crate::layer::{Block, Character, Line, LineEnding, TextLayer, needs_no_space};
use crate::layout::{Plan, plan};
use crate::recognized::Doubt;
use crate::segments::{Fragment, FrameText, split_by_direction};
use std::collections::HashSet;
use std::ops::Range;

const WORD_GAP: f32 = 0.14;
const WORD_GAP_BESIDE_SPACES: f32 = 0.24;
const WORD_GAP_BETWEEN_RUNS: f32 = 0.1;
const CANCELLED_SPACE: f32 = 0.04;
const OVERLAP_OF_NEIGHBOURS: f32 = 0.35;
const OVERLAP_OF_UNRELATED_TEXT: f32 = 0.15;
const SHORTEST_SPACED_WORD: usize = 5;
const TRACKING_AS_WIDE_AS_A_SPACE: f32 = 0.15;
const TAB_GAP: f32 = 1.5;
const WIDEST_STRETCH: f32 = 1.6;
const WIDEST_TRACKING: f32 = 0.35;
const WIDEST_INDENT: f32 = 5.0;
const TABLE_ROW_PITCH: f32 = 3.0;
const SHORTEST_FULL_LINE: f32 = 0.6;
const LETTERS_OF_LONG_LINE: usize = 40;
const LETTERS_OF_PROSE_LINE: usize = 20;
const WORDS_KEEPING_THEIR_HYPHEN: [&str; 3] = ["well", "self", "half"];
const WORDS_AFTER_OPEN_HYPHEN: [&str; 16] = [
    "und", "oder", "bzw", "sowie", "bis", "and", "or", "to", "et", "ou", "y", "o", "e", "i", "lub",
    "ve",
];

struct Placed {
    glyph: u32,
    value: char,
    start: f32,
    end: f32,
    size: f32,
    raised: bool,
    beginning: Beginning,
    follows_space: bool,
    follows_written_gap: bool,
    unreliable_width: bool,
    is_drop_cap: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Beginning {
    Glyph,
    Run,
    Fragment,
    UnrelatedFragment,
    AfterDropCap,
}

pub(crate) fn build_layer(page: &PageGlyphs) -> TextLayer {
    let mut layer = TextLayer {
        complete: page.complete,
        unread: page.unread.clone().map(Box::new),
        ..TextLayer::default()
    };
    for text in split_by_direction(page) {
        let plan = plan(&text.segments);
        add_frame(page, &text, &plan, &mut layer);
    }
    settle_hyphens(&mut layer);
    layer.characters.shrink_to_fit();
    layer.lines.shrink_to_fit();
    layer.blocks.shrink_to_fit();
    layer.doubts.shrink_to_fit();
    layer
}

fn add_frame(page: &PageGlyphs, text: &FrameText, plan: &Plan, layer: &mut TextLayer) {
    let frame = layer.frames.len() as u16;
    let first_block = layer.blocks.len() as u32;
    let mut placed = Vec::new();
    let mut last_block = None;
    for planned in &plan.lines {
        placed.clear();
        let mut last_member = None;
        let mut size = 0.0_f32;
        let mut baseline = 0.0;
        let mut tilt = Tilt::default();
        let mut most_letters = 0;
        let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
        for &id in &plan.order[planned.segments.start as usize..planned.segments.end as usize] {
            let segment = &text.segments[id as usize];
            for fragment in
                &text.fragments[segment.fragments.start as usize..segment.fragments.end as usize]
            {
                let raised =
                    fragment.size < segment.size * 0.9 && fragment.baseline < segment.baseline;
                let follows_on = last_member.is_some_and(|last| last + 1 == fragment.first);
                place_fragment(page, text, fragment, (raised, follows_on), &mut placed);
                last_member = Some(fragment.end_member);
            }
            if segment.letters > most_letters {
                most_letters = segment.letters;
                size = segment.size;
                baseline = segment.baseline;
                tilt = segment.tilt;
            }
            top = top.min(segment.top);
            bottom = bottom.max(segment.bottom);
        }
        let start = layer.characters.len() as u32;
        let mixed_directions = add_characters(page, &placed, layer);
        let monospaced = is_monospaced(&placed);
        let end = layer.characters.len() as u32;
        if start == end {
            continue;
        }
        let line = &layer.characters[start as usize..end as usize];
        let line_start = line.iter().map(|c| c.start).fold(f32::INFINITY, f32::min);
        let line_end = line.iter().map(|c| c.end).fold(f32::NEG_INFINITY, f32::max);
        let index = layer.lines.len() as u32;
        if last_block != Some(planned.block) {
            last_block = Some(planned.block);
            layer.blocks.push(Block {
                lines: index..index,
                frame,
                start: f32::INFINITY,
                end: f32::NEG_INFINITY,
                top: f32::INFINITY,
                bottom: f32::NEG_INFINITY,
            });
        }
        let block_index = layer.blocks.len() - 1;
        let block = &mut layer.blocks[block_index];
        block.lines.end = index + 1;
        block.start = block.start.min(line_start);
        block.end = block.end.max(line_end);
        block.top = block.top.min(top);
        block.bottom = block.bottom.max(bottom);
        layer.lines.push(Line {
            characters: start..end,
            frame,
            mixed_directions,
            monospaced,
            in_table: planned.in_table,
            ending: if planned.ends_cell {
                LineEnding::Cell
            } else {
                LineEnding::Paragraph
            },
            size,
            baseline,
            start: line_start,
            end: line_end,
            top,
            bottom,
            joined_top: top,
            joined_bottom: bottom,
            tilt,
        });
    }
    if layer.blocks.len() as u32 > first_block {
        layer.frames.push(text.frame);
    }
    for index in first_block..layer.blocks.len() as u32 {
        let lines = layer.blocks[index as usize].lines.clone();
        let lines = lines.start as usize..lines.end as usize;
        let follows_cell = lines
            .start
            .checked_sub(1)
            .is_some_and(|before| layer.lines[before].ending == LineEnding::Cell);
        let last_ending = layer.lines[lines.end - 1].ending;
        let is_cell = follows_cell || last_ending == LineEnding::Cell;
        join_line_areas(&mut layer.lines[lines.clone()]);
        end_lines(&layer.characters, &mut layer.lines[lines], is_cell);
    }
    for index in first_block + 1..layer.blocks.len() as u32 {
        end_block(layer, index as usize - 1);
    }
}

fn place_fragment(
    page: &PageGlyphs,
    text: &FrameText,
    fragment: &Fragment,
    (raised, follows_on): (bool, bool),
    placed: &mut Vec<Placed>,
) {
    let glyph_of = |member: usize| &page.glyphs[text.members[member] as usize];
    let first = fragment.first as usize;
    let mut follows_space = first > 0 && glyph_of(first - 1).text == GlyphText::Character(' ');
    let mut spaces = u32::from(follows_space && follows_on);
    let mut beginning = if placed.last().is_some_and(|last| last.is_drop_cap) {
        follows_space = false;
        Beginning::AfterDropCap
    } else if follows_on {
        Beginning::Fragment
    } else {
        Beginning::UnrelatedFragment
    };
    let mut run = glyph_of(first).run;
    let mut readable = String::new();
    for member in first..fragment.end_member as usize {
        let glyph = glyph_of(member);
        let origin = text.frame.along(glyph.x, glyph.y);
        let start = origin.min(origin + glyph.advance);
        let end = origin.max(origin + glyph.advance);
        match glyph.text {
            GlyphText::Character(' ') => {
                follows_space = true;
                spaces += 1;
                continue;
            }
            GlyphText::Continuation => {
                if let Some(last) = placed.last_mut() {
                    last.end = last.end.max(end);
                }
                continue;
            }
            _ => {}
        }
        if glyph.run != run {
            run = glyph.run;
            beginning = Beginning::Run;
        }
        readable.clear();
        page.push_text(glyph.text, &mut readable);
        let count = readable
            .chars()
            .filter(|&character| !is_combining_mark(character))
            .count()
            .max(1) as f32;
        let mut position = 0.0;
        for value in readable.chars() {
            let from = start + (end - start) * position / count;
            if !is_combining_mark(value) {
                position += 1.0;
            }
            let to = start + (end - start) * f32::min(position, count) / count;
            if value == ' ' {
                follows_space = true;
                continue;
            }
            placed.push(Placed {
                glyph: text.members[member],
                value,
                start: from,
                end: to,
                size: fragment.size,
                raised,
                beginning,
                follows_space,
                follows_written_gap: spaces == 1,
                unreliable_width: page.runs[run as usize].invisible,
                is_drop_cap: false,
            });
            follows_space = false;
            spaces = 0;
            beginning = Beginning::Glyph;
        }
    }
    if fragment.opens_paragraph
        && let Some(last) = placed.last_mut()
    {
        last.is_drop_cap = true;
    }
}

fn are_separate_words(
    previous: &Placed,
    item: &Placed,
    spacing: &Spacing,
    opens_line: bool,
) -> bool {
    let size = item.size.min(previous.size);
    let gap = item.start - previous.end;
    if item.beginning == Beginning::AfterDropCap || is_combining_mark(item.value) {
        return false;
    }
    if item.follows_space {
        return item.unreliable_width || gap > size * CANCELLED_SPACE;
    }
    let follows_note_mark = opens_line && previous.raised && !item.raised;
    let needed = match item.beginning {
        _ if follows_note_mark => 0.02,
        _ if spacing.has_written_spaces => WORD_GAP_BESIDE_SPACES,
        Beginning::Glyph => WORD_GAP,
        _ => WORD_GAP_BETWEEN_RUNS,
    };
    let lies_over_other_text = match item.beginning {
        Beginning::Fragment => gap < -size * OVERLAP_OF_NEIGHBOURS,
        Beginning::UnrelatedFragment => gap < -size * OVERLAP_OF_UNRELATED_TEXT,
        _ => false,
    };
    gap - spacing.tracking > size * needed || lies_over_other_text
}

fn add_characters(page: &PageGlyphs, placed: &[Placed], layer: &mut TextLayer) -> bool {
    let characters = &mut layer.characters;
    let first = characters.len();
    let records_sources = page.recognized.is_some();
    let mut sources = Vec::new();
    let spacing = Spacing::of(placed);
    let mut previous: Option<&Placed> = None;
    let mut has_right_to_left = false;
    let mut has_word_before = false;
    for (index, item) in placed.iter().enumerate() {
        if is_drawn_twice(placed, index) {
            continue;
        }
        if let Some(previous) = previous
            && are_separate_words(previous, item, &spacing, !has_word_before)
        {
            has_word_before = true;
            let gap = item.start - previous.end;
            let is_stretched_space = item.follows_written_gap && gap < spacing.widest_space;
            let is_tab = gap > item.size.max(previous.size) * TAB_GAP && !is_stretched_space;
            characters.push(Character {
                value: if is_tab { '\t' } else { ' ' },
                start: previous.end,
                end: item.start.max(previous.end),
            });
            if records_sources {
                sources.push(None);
            }
        }
        has_right_to_left |= is_right_to_left(item.value);
        characters.push(Character {
            value: item.value,
            start: item.start,
            end: item.end,
        });
        if records_sources {
            sources.push(Some(item.glyph));
        }
        previous = Some(item);
    }
    if has_right_to_left {
        put_into_reading_order(&mut characters[first..]);
    }
    if let Some(recognized) = &page.recognized {
        layer.doubts.extend((0..sources.len()).map(|index| {
            let of = |source: Option<u32>| match source {
                _ if has_right_to_left => Doubt::NONE,
                Some(glyph) => recognized.doubt_of(glyph as usize),
                None => Doubt::NONE,
            };
            let is_space_in_recognized_text = sources[index].is_none()
                && index > 0
                && of(sources[index - 1]).recognized
                && sources
                    .get(index + 1)
                    .is_some_and(|&next| of(next).recognized);
            if is_space_in_recognized_text {
                Doubt::RECOGNIZED_SPACE
            } else {
                of(sources[index])
            }
        }));
    }
    has_right_to_left
}

fn is_drawn_twice(placed: &[Placed], index: usize) -> bool {
    let item = &placed[index];
    placed[index.saturating_sub(3)..index]
        .iter()
        .any(|earlier| {
            let near = item.size * 0.12;
            earlier.value == item.value
                && (earlier.start - item.start).abs() < near
                && (earlier.end - item.end).abs() < near
                && item.end - item.start > near
        })
}

struct Spacing {
    tracking: f32,
    has_written_spaces: bool,
    widest_space: f32,
}

impl Spacing {
    fn of(placed: &[Placed]) -> Self {
        let written_spaces = placed.iter().filter(|item| item.follows_space).count();
        Self {
            tracking: tracking_of(placed),
            has_written_spaces: written_spaces * 25 > placed.len(),
            widest_space: widest_space_of(placed),
        }
    }
}

fn widest_space_of(placed: &[Placed]) -> f32 {
    let mut gaps: Vec<f32> = placed
        .windows(2)
        .filter(|pair| pair[1].follows_space)
        .map(|pair| pair[1].start - pair[0].end)
        .collect();
    if gaps.is_empty() {
        return 0.0;
    }
    let middle = gaps.len() / 2;
    let (_, median, _) = gaps.select_nth_unstable_by(middle, f32::total_cmp);
    *median * WIDEST_STRETCH
}

fn tracking_of(placed: &[Placed]) -> f32 {
    let mut gaps: Vec<f32> = placed
        .windows(2)
        .filter(|pair| !pair[1].follows_space)
        .map(|pair| (pair[1].start - pair[0].end) / pair[1].size)
        .collect();
    if gaps.len() < 5 {
        return 0.0;
    }
    let middle = gaps.len() / 2;
    let (_, &mut median, _) = gaps.select_nth_unstable_by(middle, f32::total_cmp);
    if !(0.04..WIDEST_TRACKING).contains(&median) {
        return 0.0;
    }
    let alike = gaps
        .iter()
        .filter(|gap| (*gap - median).abs() < 0.05)
        .count();
    let words = gaps.iter().filter(|gap| **gap > median + WORD_GAP).count();
    let written_words = placed.iter().filter(|item| item.follows_space).count();
    let letters = placed.iter().filter(|c| c.value.is_alphabetic()).count();
    let looks_like_words = letters * 5 >= placed.len() * 4
        && placed.len() >= (words + written_words + 1) * SHORTEST_SPACED_WORD;
    let is_uniform = (alike + words) * 10 >= gaps.len() * 9 && alike > words * 2;
    if is_uniform && (looks_like_words || median < TRACKING_AS_WIDE_AS_A_SPACE) {
        median * placed[0].size
    } else {
        0.0
    }
}

fn is_monospaced(placed: &[Placed]) -> bool {
    let Some(first) = placed.first().filter(|_| placed.len() >= 5) else {
        return false;
    };
    let width = first.end - first.start;
    let mut has_narrow_letter = false;
    let mut has_wide_letter = false;
    for item in placed {
        if (item.end - item.start - width).abs() > item.size * 0.02 {
            return false;
        }
        has_narrow_letter |= "iljtfr.,:;'|!()[]".contains(item.value);
        has_wide_letter |= item.value.is_alphabetic() && !"iljtfr".contains(item.value);
    }
    has_narrow_letter && has_wide_letter
}

fn put_into_reading_order(line: &mut [Character]) {
    let is_left_to_right = |c: &Character| c.value.is_alphabetic() && !is_right_to_left(c.value);
    let rightwards = line.iter().filter(|c| is_right_to_left(c.value)).count();
    let leftwards = line.iter().filter(|c| is_left_to_right(c)).count();
    if rightwards >= leftwards {
        line.reverse();
        reverse_runs(
            line,
            |c| is_left_to_right(c) || c.value.is_numeric(),
            |c| is_right_to_left(c.value),
        );
    } else {
        reverse_runs(line, |c| is_right_to_left(c.value), is_left_to_right);
        let mut start = 0;
        while start < line.len() {
            let inside_numbers = |c: &Character| c.value.is_numeric() || ".,:".contains(c.value);
            let end = line[start..]
                .iter()
                .position(|c| !inside_numbers(c))
                .map_or(line.len(), |length| start + length);
            let runs_backwards = line[start..end]
                .first()
                .zip(line[start..end].last())
                .is_some_and(|(first, last)| first.start > last.start);
            if runs_backwards {
                line[start..end].reverse();
            }
            start = end.max(start + 1);
        }
    }
}

fn reverse_runs(
    line: &mut [Character],
    is_inside: impl Fn(&Character) -> bool,
    ends_run: impl Fn(&Character) -> bool,
) {
    let mut index = 0;
    while index < line.len() {
        if !is_inside(&line[index]) {
            index += 1;
            continue;
        }
        let mut last = index;
        let mut next = index + 1;
        while next < line.len() && !ends_run(&line[next]) {
            if is_inside(&line[next]) {
                last = next;
            }
            next += 1;
        }
        line[index..=last].reverse();
        index = next;
    }
}

fn join_line_areas(lines: &mut [Line]) {
    for index in 1..lines.len() {
        let (before, after) = lines.split_at_mut(index);
        let (upper, lower) = (&mut before[index - 1], &mut after[0]);
        let gap = lower.top - upper.bottom;
        let height = (upper.bottom - upper.top).min(lower.bottom - lower.top);
        let shares_width = upper.start < lower.end && lower.start < upper.end;
        if shares_width && gap.abs() < height * 0.6 {
            let middle = (upper.bottom + lower.top) / 2.0;
            upper.joined_bottom = middle;
            lower.joined_top = middle;
        }
    }
}

fn characters_of<'c>(characters: &'c [Character], line: &Line) -> &'c [Character] {
    &characters[line.characters.start as usize..line.characters.end as usize]
}

struct FlowLine {
    start: f32,
    last_cell: Option<f32>,
    first_word: f32,
    bulleted: bool,
    ends_sentence: bool,
}

impl FlowLine {
    fn of(characters: &[Character], line: &Line) -> Self {
        let text = characters_of(characters, line);
        let word_end = text
            .iter()
            .position(|c| c.value.is_whitespace())
            .unwrap_or(text.len());
        let word = &text[..word_end];
        let first_word = word.iter().map(|c| c.end).fold(f32::NEG_INFINITY, f32::max)
            - word.iter().map(|c| c.start).fold(f32::INFINITY, f32::min);
        let last_cell = text
            .iter()
            .rposition(|c| c.value == '\t')
            .and_then(|tab| text.get(tab + 1))
            .map(|c| c.start);
        Self {
            start: line.start,
            last_cell,
            first_word,
            bulleted: is_list_marker(word) && word.len() < text.len(),
            ends_sentence: text
                .last()
                .is_some_and(|c| matches!(c.value, '.' | ':' | '!' | '?' | ';')),
        }
    }
}

fn is_list_marker(word: &[Character]) -> bool {
    match word {
        [only] => is_bullet(only.value),
        [numbering @ .., last] if matches!(last.value, '.' | ')') && numbering.len() <= 4 => {
            let numbering = match numbering {
                [first, rest @ ..] if first.value == '(' => rest,
                _ => numbering,
            };
            let is_number = numbering.iter().all(|c| c.value.is_ascii_digit());
            !numbering.is_empty() && (is_number || numbering.len() == 1)
        }
        _ => false,
    }
}

fn usual_pitch(lines: &[Line]) -> f32 {
    let mut pitches: Vec<f32> = lines
        .windows(2)
        .filter(|pair| (pair[0].size - pair[1].size).abs() < pair[0].size * 0.1)
        .map(|pair| (pair[1].baseline - pair[0].baseline) / pair[0].size)
        .filter(|pitch| (0.8..2.2).contains(pitch))
        .collect();
    if pitches.len() < 3 {
        return 1.3;
    }
    let lower = pitches.len() / 3;
    *pitches.select_nth_unstable_by(lower, f32::total_cmp).1
}

fn right_edge_of(lines: &[Line]) -> f32 {
    let mut ends: Vec<f32> = lines.iter().map(|line| line.end).collect();
    ends.sort_by(|a, b| b.total_cmp(a));
    let shared_by = (lines.len() / 4).max(3);
    ends.windows(shared_by)
        .find(|span| span[0] - span[shared_by - 1] < lines[0].size * 0.1)
        .or(ends.chunks(1).next())
        .map_or(f32::NEG_INFINITY, |span| span[0])
}

fn end_lines(characters: &[Character], lines: &mut [Line], is_cell: bool) {
    if lines.len() < 2 {
        return;
    }
    let pitch = usual_pitch(lines);
    let flow: Vec<FlowLine> = lines
        .iter()
        .map(|line| FlowLine::of(characters, line))
        .collect();
    let belong_together = |index: usize| {
        let (upper, lower): (&Line, &Line) = (&lines[index], &lines[index + 1]);
        let distance = (lower.baseline - upper.baseline) / upper.size;
        (upper.size - lower.size).abs() < upper.size * 0.1 && distance < pitch * 1.28
    };
    let together: Vec<bool> = (0..lines.len() - 1).map(belong_together).collect();

    let block_start = lines.iter().map(|l| l.start).fold(f32::INFINITY, f32::min);
    let block_end = lines
        .iter()
        .map(|l| l.end)
        .fold(f32::NEG_INFINITY, f32::max);
    let shortest_full_line = block_start + (block_end - block_start) * SHORTEST_FULL_LINE;

    let mut group_start = 0;
    while group_start < lines.len() {
        let group_end = together[group_start..]
            .iter()
            .position(|&joined| !joined)
            .map_or(lines.len(), |length| group_start + length + 1);
        let right_edge = right_edge_of(&lines[group_start..group_end]);
        let is_full = |index: usize| {
            let end = lines[index].end + lines[index].size * 0.2 + flow[index + 1].first_word;
            end > right_edge - 0.01 && right_edge > shortest_full_line
        };
        let full: Vec<bool> = (group_start..group_end - 1).map(is_full).collect();
        let letters: usize = lines[group_start..group_end]
            .iter()
            .map(|line| line.characters.len())
            .sum();
        let is_prose = letters >= (group_end - group_start) * LETTERS_OF_PROSE_LINE;
        let wraps = is_cell || is_prose && full.iter().filter(|&&is_full| is_full).nth(1).is_some();
        let mut paragraph_start = group_start;
        for index in group_start..group_end - 1 {
            let is_long = lines[index].characters.len() >= LETTERS_OF_LONG_LINE;
            let ending = end_line(
                characters,
                &lines[index..=index + 1],
                &flow[index..(index + 3).min(group_end)],
                full[index - group_start] && (wraps || is_long),
                (index > paragraph_start).then(|| {
                    flow[paragraph_start + 1..=index]
                        .iter()
                        .map(|line| line.start)
                        .fold(f32::INFINITY, f32::min)
                }),
            );
            if ending == LineEnding::Line {
                paragraph_start = index + 1;
            }
            lines[index].ending = ending;
        }
        if group_end < lines.len() {
            let distance = lines[group_end].baseline - lines[group_end - 1].baseline;
            let is_spaced = distance > lines[group_end - 1].size * pitch * 1.28;
            let is_table = are_table_rows(&lines[group_end - 1], &lines[group_end]);
            lines[group_end - 1].ending = if is_spaced && !is_table {
                LineEnding::Paragraph
            } else {
                LineEnding::Line
            };
        }
        group_start = group_end;
    }
}

fn are_table_rows(line: &Line, next: &Line) -> bool {
    line.in_table
        && next.in_table
        && (line.size - next.size).abs() < line.size * 0.1
        && next.baseline - line.baseline < line.size * TABLE_ROW_PITCH
}

fn end_line(
    characters: &[Character],
    lines: &[Line],
    flow: &[FlowLine],
    is_full: bool,
    paragraph_left: Option<f32>,
) -> LineEnding {
    let (line, next) = (&lines[0], &flow[1]);
    let ending = hyphen_ending(
        characters_of(characters, line),
        characters_of(characters, &lines[1]),
    );
    let ends_softly = characters[line.characters.end as usize - 1].value == SOFT_HYPHEN;
    if line.monospaced && lines[1].monospaced && !ends_softly {
        return LineEnding::Line;
    }
    if let Some(ending) = ending {
        return ending;
    }
    let indent = line.size * 0.7;
    let starts_paragraph = match paragraph_left {
        Some(left) => next.start > left + indent,
        None => {
            next.start > flow[0].start + indent
                && flow[0].ends_sentence
                && !flow[0].bulleted
                && flow
                    .get(2)
                    .is_some_and(|after| after.start < next.start - indent)
        }
    };
    let returns_far = flow[0].start - next.start > line.size * WIDEST_INDENT;
    let leaves_cell = next.last_cell.is_some()
        || flow[0]
            .last_cell
            .is_some_and(|start| (start - next.start).abs() > indent);
    if next.bulleted || starts_paragraph || !is_full || returns_far || leaves_cell {
        return LineEnding::Line;
    }
    soft_ending(
        characters_of(characters, line),
        characters_of(characters, &lines[1]),
    )
}

fn soft_ending(line: &[Character], next: &[Character]) -> LineEnding {
    match (line.last(), next.first()) {
        (Some(last), Some(first)) if needs_no_space(last.value, first.value) => LineEnding::Joined,
        _ => LineEnding::Space,
    }
}

fn hyphen_ending(line: &[Character], next: &[Character]) -> Option<LineEnding> {
    let [.., before, last] = line else {
        return None;
    };
    if !is_hyphen(last.value) || !before.value.is_alphanumeric() {
        return None;
    }
    let first = next.first()?;
    if last.value == SOFT_HYPHEN && first.value.is_alphabetic() {
        return Some(LineEnding::Dehyphenated);
    }
    let word: String = next
        .iter()
        .map(|c| c.value)
        .take_while(|value| !value.is_whitespace())
        .take(6)
        .collect();
    if WORDS_AFTER_OPEN_HYPHEN.contains(&word.as_str()) {
        return Some(LineEnding::Space);
    }
    if keeps_its_hyphen(&line[..line.len() - 1]) && first.value.is_alphanumeric() {
        Some(LineEnding::Joined)
    } else if first.value.is_lowercase() && before.value.is_alphabetic() {
        Some(LineEnding::Dehyphenated)
    } else if first.value.is_alphanumeric() {
        Some(LineEnding::Joined)
    } else {
        None
    }
}

fn lowest_line_of_row(layer: &TextLayer, block: usize) -> &Line {
    let last_line = |block: usize| &layer.lines[layer.blocks[block].lines.end as usize - 1];
    let cells = (0..block)
        .rev()
        .map(last_line)
        .take_while(|line| line.ending == LineEnding::Cell);
    cells.fold(last_line(block), |lowest, line| {
        if line.baseline > lowest.baseline {
            line
        } else {
            lowest
        }
    })
}

fn keeps_its_hyphen(line: &[Character]) -> bool {
    let start = line
        .iter()
        .rposition(|c| !c.value.is_alphabetic())
        .map_or(0, |position| position + 1);
    let follows_hyphen = start > 1 && is_hyphen(line[start - 1].value);
    let is_compound = follows_hyphen && line[start - 2].value.is_alphabetic();
    let word: String = line[start..].iter().map(|c| c.value).take(8).collect();
    is_compound || WORDS_KEEPING_THEIR_HYPHEN.contains(&word.to_lowercase().as_str())
}

fn end_block(layer: &mut TextLayer, block: usize) {
    let lines: Range<u32> = layer.blocks[block].lines.clone();
    let last = lines.end as usize - 1;
    let (line, next) = (&layer.lines[last], &layer.lines[last + 1]);
    if line.ending == LineEnding::Cell {
        return;
    }
    let same_size = (line.size - next.size).abs() < line.size * 0.1;
    let text = characters_of(&layer.characters, line);
    let next_text = characters_of(&layer.characters, next);
    let distance = next.baseline - line.baseline;
    let is_directly_below = distance > 0.0 && distance < line.size * 1.6;
    let block_end = layer.blocks[block].end;
    let first_word = FlowLine::of(&layer.characters, next).first_word;
    let is_full = line.end > block_end - line.size
        || line.end + line.size * 0.2 + first_word > block_end - 0.01;
    let goes_on_in_lowercase = next_text.first().is_some_and(|c| c.value.is_lowercase());
    let starts_row = next.in_table && next_text.iter().any(|c| c.value == '\t');
    let is_open = text
        .last()
        .is_some_and(|c| c.value.is_alphanumeric() || ",-".contains(c.value));
    let goes_on = if lines.len() >= 3 {
        goes_on_in_lowercase || is_open
    } else {
        goes_on_in_lowercase && is_directly_below
    };
    layer.lines[last].ending = if same_size && !starts_row && is_full && goes_on {
        hyphen_ending(text, next_text).unwrap_or_else(|| soft_ending(text, next_text))
    } else if is_directly_below || are_table_rows(lowest_line_of_row(layer, block), next) {
        LineEnding::Line
    } else {
        LineEnding::Paragraph
    };
}

fn settle_hyphens(layer: &mut TextLayer) {
    let broken_words = words_broken_at_hyphens(layer);
    if !broken_words.is_empty() {
        let seen = words_inside_lines(layer);
        for word in broken_words {
            let with_hyphen = seen.contains(&word.with_hyphen);
            let without_hyphen = seen.contains(&word.without_hyphen);
            if with_hyphen && !without_hyphen {
                layer.lines[word.line].ending = LineEnding::Joined;
            } else if without_hyphen && !with_hyphen {
                layer.lines[word.line].ending = LineEnding::Dehyphenated;
            }
        }
    }
    let last_of_line: HashSet<usize> = layer
        .lines
        .iter()
        .filter(|line| line.ending == LineEnding::Dehyphenated)
        .map(|line| line.characters.end as usize - 1)
        .collect();
    for (index, character) in layer.characters.iter_mut().enumerate() {
        if character.value == SOFT_HYPHEN && !last_of_line.contains(&index) {
            character.value = HYPHEN;
        }
    }
}

struct BrokenWord {
    line: usize,
    with_hyphen: String,
    without_hyphen: String,
}

fn words_broken_at_hyphens(layer: &TextLayer) -> Vec<BrokenWord> {
    let is_letter = |c: &&Character| c.value.is_alphabetic();
    let mut words = Vec::new();
    for (line, pair) in layer.lines.windows(2).enumerate() {
        if !matches!(
            pair[0].ending,
            LineEnding::Dehyphenated | LineEnding::Joined
        ) {
            continue;
        }
        let [head @ .., hyphen] = characters_of(&layer.characters, &pair[0]) else {
            continue;
        };
        if hyphen.value == SOFT_HYPHEN || !is_hyphen(hyphen.value) {
            continue;
        }
        let letters_before = head.iter().rev().take_while(is_letter).count();
        let tail = characters_of(&layer.characters, &pair[1]);
        let letters_after = tail.iter().take_while(is_letter).count();
        if letters_before == 0 || letters_after == 0 {
            continue;
        }
        let first = lowercase(&head[head.len() - letters_before..]);
        let second = lowercase(&tail[..letters_after]);
        words.push(BrokenWord {
            line,
            with_hyphen: format!("{first}{HYPHEN}{second}"),
            without_hyphen: first + &second,
        });
    }
    words
}

fn words_inside_lines(layer: &TextLayer) -> HashSet<String> {
    let mut words = HashSet::new();
    for line in &layer.lines {
        let text = characters_of(&layer.characters, line);
        for token in text.split(|c| !c.value.is_alphabetic() && !is_hyphen(c.value)) {
            let mut before: Option<String> = None;
            for part in token.split(|c| is_hyphen(c.value)) {
                let word = lowercase(part);
                if let Some(before) = before {
                    words.insert(format!("{before}{HYPHEN}{word}"));
                }
                before = Some(word);
            }
            words.extend(before.filter(|_| token.iter().all(|c| !is_hyphen(c.value))));
        }
    }
    words
}

fn lowercase(characters: &[Character]) -> String {
    characters
        .iter()
        .flat_map(|c| c.value.to_lowercase())
        .collect()
}
