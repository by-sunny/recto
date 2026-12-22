use crate::area::{Frame, Tilt};
use crate::characters::is_right_to_left;
use crate::glyphs::{GlyphText, PageGlyphs, Run};
use std::ops::Range;

const SEGMENT_GAP: f32 = 0.7;
const SINGLE_SPACE_GAP: f32 = 6.0;
const BACKWARD_STEP: f32 = 0.55;
const SAME_BASELINE: f32 = 0.3;
const SMALLER_TEXT: f32 = 0.86;
const DROP_CAP_RATIO: f32 = 1.8;
const NEIGHBOURS_EACH_WAY: usize = 256;
const MOST_NEIGHBOUR_CHECKS: usize = 4_000_000;
const MOST_SIZES_IN_LINE: usize = 8;
const ANGLE_STEPS: usize = 1440;
const ANGLE_REACH: usize = 8;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Fragment {
    pub(crate) first: u32,
    pub(crate) end_member: u32,
    pub(crate) start: f32,
    pub(crate) end: f32,
    pub(crate) baseline: f32,
    pub(crate) size: f32,
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
    pub(crate) letters: u32,
    pub(crate) opens_paragraph: bool,
    pub(crate) recognized: bool,
    pub(crate) tilt: Tilt,
    right_to_left: u32,
    first_order: u32,
    last_order: u32,
    anchor: f32,
    anchor_size: f32,
}

impl Fragment {
    fn top(&self) -> f32 {
        self.baseline - self.ascent * self.size
    }

    fn bottom(&self) -> f32 {
        self.baseline + self.descent * self.size
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Segment {
    pub(crate) fragments: Range<u32>,
    pub(crate) start: f32,
    pub(crate) end: f32,
    pub(crate) top: f32,
    pub(crate) bottom: f32,
    pub(crate) baseline: f32,
    pub(crate) size: f32,
    pub(crate) letters: u32,
    pub(crate) right_to_left: u32,
    pub(crate) first_order: u32,
    pub(crate) last_order: u32,
    pub(crate) recognized: bool,
    pub(crate) tilt: Tilt,
}

pub(crate) struct FrameText {
    pub(crate) frame: Frame,
    pub(crate) members: Vec<u32>,
    pub(crate) fragments: Vec<Fragment>,
    pub(crate) segments: Vec<Segment>,
}

pub(crate) fn split_by_direction(page: &PageGlyphs) -> Vec<FrameText> {
    let angles: Vec<usize> = page.runs.iter().map(angle_of).collect();
    let mut weights = vec![0_u32; ANGLE_STEPS * 2];
    for glyph in &page.glyphs {
        if is_text(glyph.text) {
            weights[angles[glyph.run as usize]] += 1;
        }
    }
    let mut frame_of_angle = vec![usize::MAX; ANGLE_STEPS * 2];
    let mut peaks: Vec<usize> = (0..weights.len()).filter(|&bin| weights[bin] > 0).collect();
    peaks.sort_by_key(|&bin| std::cmp::Reverse(weights[bin]));
    let mut frames = 0;
    for peak in peaks {
        if frame_of_angle[peak] != usize::MAX {
            continue;
        }
        let half = peak / ANGLE_STEPS * ANGLE_STEPS;
        for step in 0..=ANGLE_REACH * 2 {
            let angle = (peak - half + ANGLE_STEPS + step - ANGLE_REACH) % ANGLE_STEPS;
            let bin = &mut frame_of_angle[half + angle];
            if *bin == usize::MAX {
                *bin = frames;
            }
        }
        frames += 1;
    }

    let mut members = vec![Vec::new(); frames];
    for (index, glyph) in page.glyphs.iter().enumerate() {
        if glyph.text != GlyphText::Removed {
            let frame = frame_of_angle[angles[glyph.run as usize]];
            if let Some(list) = members.get_mut(frame) {
                list.push(index as u32);
            }
        }
    }
    members
        .into_iter()
        .filter(|members| !members.is_empty())
        .map(|members| assemble(page, members))
        .collect()
}

fn is_text(text: GlyphText) -> bool {
    !matches!(
        text,
        GlyphText::Removed | GlyphText::Continuation | GlyphText::Character(' ')
    )
}

fn angle_of(run: &Run) -> usize {
    let degrees = run.direction.1.atan2(run.direction.0).to_degrees() + 360.0;
    let step = (degrees * ANGLE_STEPS as f32 / 360.0).round() as usize % ANGLE_STEPS;
    step + if run.mirrored { ANGLE_STEPS } else { 0 }
}

fn common_frame(page: &PageGlyphs, members: &[u32]) -> Frame {
    let mut sum = (0.0_f64, 0.0_f64);
    for &member in members {
        let direction = page.runs[page.glyphs[member as usize].run as usize].direction;
        sum.0 += f64::from(direction.0);
        sum.1 += f64::from(direction.1);
    }
    let length = sum.0.hypot(sum.1).max(f64::MIN_POSITIVE);
    let mut direction = (sum.0 / length, sum.1 / length);
    let nearly_straight = 0.25_f64.to_radians().sin();
    if direction.0.abs() < nearly_straight {
        direction = (0.0, direction.1.signum());
    } else if direction.1.abs() < nearly_straight {
        direction = (direction.0.signum(), 0.0);
    }
    let mirrored = page.runs[page.glyphs[members[0] as usize].run as usize].mirrored;
    Frame::new((direction.0 as f32, direction.1 as f32), mirrored)
}

fn assemble(page: &PageGlyphs, members: Vec<u32>) -> FrameText {
    let frame = common_frame(page, &members);
    let mut fragments = fragments_of(page, &frame, &members);
    let mut segments = group_into_segments(page, &members, &mut fragments);
    if attach_small_and_large_text(&mut fragments, &segments) {
        segments = group_into_segments(page, &members, &mut fragments);
    }
    FrameText {
        frame,
        members,
        fragments,
        segments,
    }
}

fn fragments_of(page: &PageGlyphs, frame: &Frame, members: &[u32]) -> Vec<Fragment> {
    let mut fragments: Vec<Fragment> = Vec::new();
    let mut spaces = 0_u32;
    let mut last_baseline = 0.0;
    for (position, &member) in members.iter().enumerate() {
        let glyph = &page.glyphs[member as usize];
        if glyph.text == GlyphText::Character(' ') {
            spaces += 1;
            continue;
        }
        let run = &page.runs[glyph.run as usize];
        let origin = frame.along(glyph.x, glyph.y);
        let baseline = frame.across(glyph.x, glyph.y);
        let start = origin.min(origin + glyph.advance);
        let end = origin.max(origin + glyph.advance);
        let position = position as u32;
        let right_to_left =
            matches!(glyph.text, GlyphText::Character(character) if is_right_to_left(character));

        if let Some(current) = fragments.last_mut() {
            let gap = start - current.end;
            let allowed_gap = if spaces == 1 {
                SINGLE_SPACE_GAP
            } else {
                SEGMENT_GAP
            };
            let same_size = (current.size - run.size).abs() < current.size * 0.07;
            let same_baseline = (baseline - last_baseline).abs() < current.size * 0.1;
            let continues = same_size
                && same_baseline
                && gap > -BACKWARD_STEP * run.size
                && start >= current.start
                && gap < allowed_gap * run.size;
            if continues {
                current.end_member = position + 1;
                current.end = current.end.max(end);
                current.ascent = current.ascent.max(run.ascent);
                current.descent = current.descent.max(run.descent);
                current.letters += 1;
                current.right_to_left += u32::from(right_to_left);
                current.last_order = member;
                last_baseline = baseline;
                spaces = 0;
                continue;
            }
        }
        spaces = 0;
        last_baseline = baseline;
        fragments.push(Fragment {
            first: position,
            end_member: position + 1,
            start,
            end,
            baseline,
            size: run.size,
            ascent: run.ascent,
            descent: run.descent,
            letters: 1,
            opens_paragraph: false,
            recognized: run.recognized,
            tilt: run.tilt,
            right_to_left: u32::from(right_to_left),
            first_order: member,
            last_order: member,
            anchor: baseline,
            anchor_size: run.size,
        });
    }
    fragments
}

fn group_into_segments(
    page: &PageGlyphs,
    members: &[u32],
    fragments: &mut Vec<Fragment>,
) -> Vec<Segment> {
    fragments.sort_by(|a, b| a.anchor.total_cmp(&b.anchor));
    let mut row_start = 0;
    while row_start < fragments.len() {
        let first = fragments[row_start];
        let row_end = fragments[row_start..]
            .iter()
            .position(|fragment| {
                let reach = fragment.anchor_size.min(first.anchor_size) * SAME_BASELINE;
                fragment.anchor - first.anchor > reach
            })
            .map_or(fragments.len(), |length| row_start + length);
        fragments[row_start..row_end].sort_by(|a, b| a.start.total_cmp(&b.start));
        row_start = row_end;
    }

    let mut kept: Vec<Fragment> = Vec::with_capacity(fragments.len());
    let mut segments: Vec<Segment> = Vec::new();
    for fragment in fragments.drain(..) {
        if let Some(segment) = segments.last_mut() {
            let last = kept[kept.len() - 1];
            let reach = fragment.anchor_size.min(last.anchor_size) * SAME_BASELINE;
            let same_row = (fragment.anchor - last.anchor).abs() <= reach * 2.0
                && fragment.start >= last.start;
            if same_row && repeats(page, members, &last, &fragment) {
                continue;
            }
            let gap = fragment.start - segment.end;
            let same_row = same_row && !is_much_larger(&last, &fragment);
            if same_row && gap < SEGMENT_GAP * fragment.anchor_size.max(last.anchor_size) {
                segment.fragments.end += 1;
                kept.push(fragment);
                continue;
            }
        }
        let index = kept.len() as u32;
        kept.push(fragment);
        segments.push(Segment {
            fragments: index..index + 1,
            start: fragment.start,
            end: fragment.end,
            top: 0.0,
            bottom: 0.0,
            baseline: 0.0,
            size: 0.0,
            letters: 0,
            right_to_left: 0,
            first_order: u32::MAX,
            last_order: 0,
            recognized: fragment.recognized,
            tilt: Tilt::default(),
        });
        let last = segments.len() - 1;
        if let Some(previous) = last.checked_sub(1) {
            summarize(&mut segments[previous], &kept);
        }
    }
    if let Some(segment) = segments.last_mut() {
        summarize(segment, &kept);
    }
    *fragments = kept;
    segments
}

fn is_much_larger(first: &Fragment, second: &Fragment) -> bool {
    first.letters <= 2 && first.anchor_size > second.anchor_size * DROP_CAP_RATIO
}

fn summarize(segment: &mut Segment, fragments: &[Fragment]) {
    let parts = &fragments[segment.fragments.start as usize..segment.fragments.end as usize];
    let Some(main) = main_part_of(parts) else {
        return;
    };
    segment.baseline = main.anchor;
    segment.size = main.size;
    segment.tilt = main.tilt;
    segment.top = main.top();
    segment.bottom = main.bottom();
    for part in parts {
        segment.start = segment.start.min(part.start);
        segment.end = segment.end.max(part.end);
        segment.recognized |= part.recognized;
        segment.letters += part.letters;
        segment.right_to_left += part.right_to_left;
        segment.first_order = segment.first_order.min(part.first_order);
        segment.last_order = segment.last_order.max(part.last_order);
        let belongs_to_text = part.letters > 3 || part.size <= main.size * 1.07;
        if belongs_to_text && !part.opens_paragraph {
            segment.top = segment.top.min(part.top());
            segment.bottom = segment.bottom.max(part.bottom());
        }
    }
}

fn main_part_of(parts: &[Fragment]) -> Option<&Fragment> {
    let mut sizes: Vec<(&Fragment, u32)> = Vec::new();
    for part in parts {
        let known = sizes
            .iter()
            .position(|(first, _)| (first.size - part.size).abs() < part.size * 0.07);
        match known {
            Some(index) => sizes[index].1 += part.letters,
            None if sizes.len() < MOST_SIZES_IN_LINE => sizes.push((part, part.letters)),
            None => {}
        }
    }
    sizes
        .into_iter()
        .max_by_key(|&(_, letters)| letters)
        .map(|(part, _)| part)
}

fn repeats(page: &PageGlyphs, members: &[u32], first: &Fragment, second: &Fragment) -> bool {
    let near = first.size * 0.12;
    if first.letters != second.letters
        || (first.start - second.start).abs() > near
        || (first.end - second.end).abs() > near
        || (first.baseline - second.baseline).abs() > near
    {
        return false;
    }
    let text = |fragment: &Fragment| {
        let mut text = String::new();
        for &member in &members[fragment.first as usize..fragment.end_member as usize] {
            page.push_text(page.glyphs[member as usize].text, &mut text);
        }
        text
    };
    text(first) == text(second)
}

fn attach_small_and_large_text(fragments: &mut [Fragment], segments: &[Segment]) -> bool {
    let mut checks = 0;
    let mut attached = false;
    for (index, segment) in segments.iter().enumerate() {
        if segment.letters > 12 {
            continue;
        }
        let before = segments[..index].iter().rev().take(NEIGHBOURS_EACH_WAY);
        let after = segments[index + 1..].iter().take(NEIGHBOURS_EACH_WAY);
        let mut target: Option<(&Segment, f32)> = None;
        let mut opens_paragraph = false;
        for other in before.chain(after) {
            checks += 1;
            let is_drop_cap = is_drop_cap_of(segment, other);
            let distance = if is_drop_cap {
                (segment.top - other.top).abs()
            } else if is_small_text_beside(segment, other) {
                (segment.baseline - other.baseline).abs()
            } else {
                continue;
            };
            if target.is_none_or(|(_, best)| distance < best) {
                target = Some((other, distance));
                opens_paragraph = is_drop_cap;
            }
        }
        if let Some((target, _)) = target {
            attached = true;
            for fragment in
                &mut fragments[segment.fragments.start as usize..segment.fragments.end as usize]
            {
                fragment.anchor = target.baseline;
                fragment.anchor_size = target.size;
                fragment.opens_paragraph = opens_paragraph;
            }
        }
        if checks > MOST_NEIGHBOUR_CHECKS {
            break;
        }
    }
    attached
}

fn is_small_text_beside(small: &Segment, text: &Segment) -> bool {
    if small.size > text.size * SMALLER_TEXT || small.baseline == text.baseline {
        return false;
    }
    let shared = small.bottom.min(text.bottom) - small.top.max(text.top);
    if shared < (small.bottom - small.top) * 0.35
        || (small.baseline - text.baseline).abs() > text.size * 0.7
    {
        return false;
    }
    let reach = text.size * 0.35;
    small.end > text.start - reach && small.start < text.end + reach
}

fn is_drop_cap_of(cap: &Segment, text: &Segment) -> bool {
    cap.letters <= 2
        && text.letters > 1
        && cap.size > text.size * DROP_CAP_RATIO
        && text.baseline < cap.baseline
        && (cap.top - text.top).abs() < text.size * 0.7
        && text.start > cap.end - text.size * 0.3
        && text.start < cap.end + text.size
}
