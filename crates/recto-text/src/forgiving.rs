use crate::folding::{Folded, Folding, fold};
use crate::layer::{Hyphens, Line, LineBreaks, TextLayer};
use crate::pattern::SearchPattern;
use crate::recognized::{Doubt, MOST_ALTERNATIVES};
use std::ops::Range;

const SHORTEST_PATTERN: usize = 3;
const LONGEST_PATTERN: usize = 80;
const INSIDE_WORDS_FROM: usize = 6;
const FORBIDDEN: u16 = 10_000;

const CERTAIN: u8 = 247;
const FAIRLY_CERTAIN: u8 = 224;
const DOUBTFUL: u8 = 190;
const CLEARLY_PRINTED_LINE: u32 = 250;
const MOST_IN_UNCLEAR_LINE: u8 = 240;

const READ_AS_ALTERNATIVE: u16 = 35;
const LOOKS_ALIKE: u16 = 55;
const LOOKS_ALIKE_AND_DOUBTFUL: u16 = 45;
const LETTERS_LOOK_ALIKE: u16 = 50;
const SPACE_TOO_MANY: u16 = 25;
const SPACE_MISSING: u16 = 20;

const ALIKE: [&str; 40] = [
    "il", "i1", "l1", "ij", "it", "lt", "ft", "rv", "rn", "nu", "uv", "mn", "nw", "nh", "hk", "hb",
    "bl", "ao", "ae", "eo", "ec", "co", "ou", "gq", "gp", "gy", "g9", "pq", "jy", "o0", "s5", "z2",
    "b8", "b6", "kt", "ri", "dl", "td", "vw", "uw",
];

const PAIRS_ALIKE: [(&str, char); 12] = [
    ("rn", 'm'),
    ("nn", 'm'),
    ("in", 'm'),
    ("cl", 'd'),
    ("ri", 'n'),
    ("li", 'h'),
    ("ti", 'h'),
    ("ii", 'u'),
    ("vv", 'w'),
    ("te", 'k'),
    ("lc", 'k'),
    ("tt", 'h'),
];

const NARROW: &str = "iltjrf";

#[derive(Clone, Copy)]
struct Letter {
    value: char,
    source: u32,
    after_space: bool,
    doubt: Doubt,
}

#[derive(Clone, Copy)]
struct Wanted {
    value: char,
    after_space: bool,
    alike: u128,
}

#[derive(Clone, Copy)]
struct Path {
    cost: u16,
    start: u32,
    skips_space: bool,
}

impl Path {
    const NONE: Self = Self {
        cost: FORBIDDEN,
        start: 0,
        skips_space: false,
    };

    fn is_open(&self) -> bool {
        self.cost < FORBIDDEN
    }

    fn with(self, cost: u16) -> Self {
        Self {
            cost: self.cost.saturating_add(cost).min(FORBIDDEN),
            ..self
        }
    }

    fn or(self, other: Self) -> Self {
        if other.cost < self.cost { other } else { self }
    }
}

fn budget(length: usize) -> u16 {
    match length {
        0..SHORTEST_PATTERN => 0,
        3 => 35,
        4 => 60,
        5 => 80,
        6..=7 => 110,
        8..=11 => 170,
        _ => 230,
    }
}

fn letters_like(wanted: char) -> u128 {
    ALIKE.iter().fold(0, |letters, pair| {
        let other = match pair.strip_prefix(wanted) {
            Some(rest) => rest,
            None => match pair.strip_suffix(wanted) {
                Some(rest) => rest,
                None => return letters,
            },
        };
        other
            .bytes()
            .fold(letters, |letters, letter| letters | 1 << (letter & 0x7F))
    })
}

fn substitution(goal: Wanted, letter: &Letter) -> u16 {
    let wanted = goal.value;
    if wanted == letter.value {
        return 0;
    }
    if !letter.doubt.recognized {
        return FORBIDDEN;
    }
    let certainty = letter.doubt.certainty;
    if letter.doubt.alternatives.contains(&Some(wanted)) {
        return READ_AS_ALTERNATIVE;
    }
    if !wanted.is_alphabetic() {
        return FORBIDDEN;
    }
    let is_alike = letter.value.is_ascii() && goal.alike >> (letter.value as u32) & 1 == 1;
    match (is_alike, certainty) {
        (true, 0..DOUBTFUL) => LOOKS_ALIKE_AND_DOUBTFUL,
        (true, DOUBTFUL..CERTAIN) => LOOKS_ALIKE,
        (true, _) => 120,
        (false, 0..DOUBTFUL) => 60,
        (false, DOUBTFUL..FAIRLY_CERTAIN) => 85,
        (false, FAIRLY_CERTAIN..CERTAIN) => 110,
        (false, _) => FORBIDDEN,
    }
}

fn omission(
    wanted: &[Wanted],
    index: usize,
    before: Option<&Letter>,
    after: Option<&Letter>,
) -> u16 {
    let value = wanted[index].value;
    let neighbours = [before, after];
    let is_beside_real_text = neighbours
        .iter()
        .any(|letter| letter.is_none_or(|letter| !letter.doubt.recognized));
    if is_beside_real_text || !value.is_alphabetic() {
        return FORBIDDEN;
    }
    let is_double = index > 0 && wanted[index - 1].value == value;
    let certainty = neighbours
        .iter()
        .flatten()
        .map(|letter| letter.doubt.certainty)
        .min()
        .unwrap_or(u8::MAX);
    let cost = match certainty {
        0..DOUBTFUL => 65,
        DOUBTFUL..CERTAIN => 90,
        _ => return FORBIDDEN,
    };
    if is_double || NARROW.contains(value) {
        cost - 15
    } else {
        cost
    }
}

fn addition(letter: &Letter) -> u16 {
    if !letter.doubt.recognized || letter.value.is_numeric() {
        return FORBIDDEN;
    }
    match letter.doubt.certainty {
        0..DOUBTFUL => 45,
        DOUBTFUL..CERTAIN => 80,
        _ => FORBIDDEN,
    }
}

fn pair_alike(pair: [char; 2], single: char) -> bool {
    PAIRS_ALIKE.iter().any(|(letters, one)| {
        let mut letters = letters.chars();
        *one == single && letters.next() == Some(pair[0]) && letters.next() == Some(pair[1])
    })
}

fn wanted_letters(pattern: &str) -> Vec<Wanted> {
    let mut after_space = false;
    let mut wanted = Vec::new();
    for value in pattern.chars() {
        if value == ' ' {
            after_space = !wanted.is_empty();
            continue;
        }
        wanted.push(Wanted {
            value,
            after_space,
            alike: letters_like(value),
        });
        after_space = false;
    }
    wanted
}

fn is_word_letter(letter: &Letter) -> bool {
    letter.value.is_alphanumeric()
}

struct Candidate {
    letters: Range<usize>,
    cost: u16,
}

impl TextLayer {
    pub fn find_similar(&self, pattern: &SearchPattern) -> Vec<Range<usize>> {
        self.find_similar_beside(pattern, &self.find(pattern))
    }

    pub(crate) fn find_similar_beside(
        &self,
        pattern: &SearchPattern,
        exact: &[Range<usize>],
    ) -> Vec<Range<usize>> {
        let wanted = wanted_letters(pattern.loose());
        let allows_similar = self.has_recognized_text()
            && !pattern.is_strict()
            && (SHORTEST_PATTERN..=LONGEST_PATTERN).contains(&wanted.len());
        if !allows_similar {
            return Vec::new();
        }
        let letters = self.letters();
        let mut found: Vec<Range<usize>> = Vec::new();
        for candidate in candidates_in(&letters, &wanted, pattern.wants_whole_words()) {
            let first = letters[candidate.letters.start].source as usize;
            let last = letters[candidate.letters.end - 1].source as usize;
            let range = first..last + 1;
            let is_known = exact
                .iter()
                .any(|exact| exact.start < range.end && range.start < exact.end);
            if !is_known && self.is_recognized(range.clone()) {
                found.push(range);
            }
        }
        found
    }

    fn letters(&self) -> Vec<Letter> {
        let mut folded = Folded::with_sources();
        self.visit(
            0..self.len(),
            LineBreaks::JoinParagraphs,
            Hyphens::JoinWords,
            |character, source| folded.push(character, source, Folding::default()),
        );
        let mut letters: Vec<Letter> = Vec::with_capacity(folded.text.len());
        let mut after_space = true;
        let limits = self.certainty_limits();
        let mut line = 0;
        for (at, value) in folded.text.char_indices() {
            if value == ' ' {
                after_space = true;
                continue;
            }
            let source = folded.sources[at];
            while limits.get(line).is_some_and(|limit| limit.0 <= source) {
                line += 1;
            }
            let mut doubt = self.folded_doubt(source as usize);
            if let Some((_, most)) = limits.get(line).filter(|_| doubt.recognized) {
                doubt.certainty = doubt.certainty.min(*most);
            }
            letters.push(Letter {
                value,
                source,
                after_space,
                doubt,
            });
            after_space = false;
        }
        letters
    }

    fn certainty_limits(&self) -> Vec<(u32, u8)> {
        let limit_of = |line: &Line| {
            let characters = line.characters.start as usize..line.characters.end as usize;
            let doubts = self.doubts.get(characters.clone()).unwrap_or_default();
            let letters = characters
                .zip(doubts)
                .filter(|(index, _)| self.characters[*index].value.is_alphabetic());
            let (count, sum) = letters.fold((0, 0), |(count, sum), (_, doubt)| {
                (count + 1, sum + u32::from(doubt.certainty))
            });
            let is_clear = sum >= CLEARLY_PRINTED_LINE * count;
            let most = if is_clear {
                u8::MAX
            } else {
                MOST_IN_UNCLEAR_LINE
            };
            (line.characters.end, most)
        };
        self.lines.iter().map(limit_of).collect()
    }

    fn folded_doubt(&self, character: usize) -> Doubt {
        let mut doubt = self.doubts.get(character).copied().unwrap_or(Doubt::NONE);
        if doubt.alternatives != [None; MOST_ALTERNATIVES] {
            doubt.alternatives = doubt.alternatives.map(|alternative| {
                let mut buffer = [0; 4];
                let text = alternative?.encode_utf8(&mut buffer);
                fold(text, Folding::default()).chars().next()
            });
        }
        doubt
    }
}

fn candidates_in(letters: &[Letter], wanted: &[Wanted], whole_words: bool) -> Vec<Candidate> {
    let length = wanted.len();
    let most = budget(length);
    let mut columns = [
        vec![Path::NONE; length + 1],
        vec![Path::NONE; length + 1],
        vec![Path::NONE; length + 1],
    ];
    let mut candidates: Vec<Candidate> = Vec::new();
    columns[1][0] = Path {
        cost: 0,
        start: 0,
        skips_space: false,
    };
    for (at, letter) in letters.iter().enumerate() {
        let [before_last, last, current] = &mut columns;
        current[0] = Path {
            cost: 0,
            start: at as u32 + 1,
            skips_space: false,
        };
        let next = letters.get(at + 1);
        for index in 0..length {
            let goal = wanted[index];
            let mut best = Path::NONE;
            if last[index].is_open() {
                let cost = substitution(goal, letter);
                best = step(last[index], index, goal, letter, cost);
            }
            if index > 0 && current[index].is_open() {
                let missing = omission(wanted, index, Some(letter), next);
                best = best.or(current[index].with(missing));
            }
            if index > 0 && last[index - 1].is_open() && letter.doubt.recognized {
                let first = wanted[index - 1];
                if pair_alike([first.value, goal.value], letter.value) {
                    let from = last[index - 1];
                    best = best.or(step(from, index - 1, first, letter, LETTERS_LOOK_ALIKE));
                }
            }
            if index + 1 < length && last[index + 1].is_open() {
                best = best.or(step_over(last[index + 1], letter));
            }
            if before_last[index].is_open() && letter.doubt.recognized {
                let first = &letters[at - 1];
                if first.doubt.recognized && pair_alike([first.value, letter.value], goal.value) {
                    let from = before_last[index];
                    best = best.or(step(from, index, goal, first, LETTERS_LOOK_ALIKE));
                }
            }
            current[index + 1] = if best.cost > most { Path::NONE } else { best };
        }
        let end = current[length];
        if end.cost <= most && is_acceptable(letters, end, at + 1, length, whole_words) {
            keep_best(
                &mut candidates,
                Candidate {
                    letters: end.start as usize..at + 1,
                    cost: end.cost,
                },
            );
        }
        columns.rotate_left(1);
    }
    candidates
}

fn step(from: Path, index: usize, goal: Wanted, letter: &Letter, cost: u16) -> Path {
    if cost >= FORBIDDEN {
        return Path::NONE;
    }
    let (space_cost, skips_space) = match (index, goal.after_space, letter.after_space) {
        (0, ..) | (_, true, true) | (_, false, false) => (0, false),
        (_, true, false) => (SPACE_MISSING, false),
        (_, false, true) => (SPACE_TOO_MANY, true),
    };
    Path {
        skips_space: from.skips_space || skips_space,
        ..from.with(cost + space_cost)
    }
}

fn step_over(from: Path, letter: &Letter) -> Path {
    let space_cost = if letter.after_space {
        SPACE_TOO_MANY
    } else {
        0
    };
    Path {
        skips_space: from.skips_space || letter.after_space,
        ..from.with(addition(letter).saturating_add(space_cost))
    }
}

fn is_acceptable(
    letters: &[Letter],
    path: Path,
    end: usize,
    length: usize,
    whole_words: bool,
) -> bool {
    let start = path.start as usize;
    let Some(first) = letters.get(start).filter(|_| start < end) else {
        return false;
    };
    let starts_word = first.after_space || start == 0 || !is_word_letter(&letters[start - 1]);
    let ends_word = letters
        .get(end)
        .is_none_or(|next| next.after_space || !is_word_letter(next));
    if whole_words || path.skips_space || length < INSIDE_WORDS_FROM {
        starts_word && ends_word
    } else {
        starts_word || ends_word || path.cost <= LOOKS_ALIKE
    }
}

fn keep_best(candidates: &mut Vec<Candidate>, candidate: Candidate) {
    if let Some(last) = candidates.last_mut()
        && candidate.letters.start < last.letters.end
    {
        if candidate.cost < last.cost {
            *last = candidate;
        }
        return;
    }
    candidates.push(candidate);
}
