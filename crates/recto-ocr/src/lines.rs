use crate::ink::Ink;
use crate::recognition::{HEIGHT, Reading};
use crate::shape::{Place, Slab};
use recto_document::PagePoint;
use recto_text::{MOST_ALTERNATIVES, RecognizedCharacter, RecognizedLine};

const ASCENT: f32 = 0.72;
const ACCENTED_ASCENT: f32 = 0.9;
const X_HEIGHT: f32 = 0.51;
const DESCENT: f32 = 0.2;
const USUAL_SHARE_OF_STRIP: f32 = 0.72;
const LARGEST_SHARE_OF_STRIP: f32 = 1.1;
const SMALLEST_SHARE_OF_STRIP: f32 = 0.45;
const WIDEST_WORD_GAP: f32 = 1.7;
const DEEPEST_OVERLAP: f32 = 0.5;
const SAME_BASELINE: f32 = 0.45;
const MOST_SIZE_DIFFERENCE: f32 = 1.9;
const SAME_DIRECTION: f32 = 0.99;
const SAME_SIZE: f32 = 0.16;
const LETTERS_OF_A_CLEAR_BODY: usize = 8;
const MOST_SIZES: usize = 24;
const NEIGHBOURS: usize = 4;
const SPACE: f32 = 0.12;
const LONG_ENOUGH_FOR_OWN_TILT: f32 = 4.0;
const STEEPEST_CORRECTION: f32 = 0.12;

const CERTAIN_WORD: f32 = 0.55;
const CERTAIN_MARK: f32 = 0.88;
const CERTAIN_LETTER: f32 = 0.85;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece {
    slab: Slab,
    letters: Vec<RecognizedCharacter>,
    size: Option<f32>,
    baseline: f32,
    pub(crate) certainty: f32,
}

impl Piece {
    pub(crate) fn new(slab: &Slab, reading: &Reading, ink: &Ink) -> Option<Self> {
        let columns = ink_width(slab);
        let scale = slab.length / columns;
        let mut letters = place_letters(reading, ink, columns);
        let is_space = |letter: &RecognizedCharacter| letter.value == ' ';
        while letters.last().is_some_and(is_space) {
            letters.pop();
        }
        let leading = letters.iter().take_while(|letter| is_space(letter)).count();
        letters.drain(..leading);
        for letter in &mut letters {
            letter.start *= scale;
            letter.end *= scale;
        }
        if letters.is_empty() {
            return None;
        }
        let readable = letters.iter().filter(|letter| letter.value != ' ');
        let certainty = readable.clone().map(|letter| letter.certainty).sum::<f32>()
            / readable.count().max(1) as f32;
        let text: String = letters.iter().map(|letter| letter.value).collect();
        let (size, baseline) = measure(&text, ink, slab.height);
        Some(Self {
            slab: *slab,
            letters,
            size,
            baseline,
            certainty,
        })
    }

    fn start(&self) -> f32 {
        self.letters.first().map_or(0.0, |letter| letter.start)
    }

    fn end(&self) -> f32 {
        self.letters.last().map_or(0.0, |letter| letter.end)
    }

    fn any_size(&self) -> f32 {
        self.size.unwrap_or(self.slab.height * USUAL_SHARE_OF_STRIP)
    }

    fn on_baseline(&self, along: f32) -> Place {
        self.slab.point(
            along - self.slab.length / 2.0,
            self.baseline - self.slab.height / 2.0,
        )
    }

    pub(crate) fn weight(&self) -> f32 {
        self.end() - self.start()
    }

    fn letter_count(&self) -> usize {
        self.letters
            .iter()
            .filter(|letter| letter.value != ' ')
            .count()
    }

    fn is_plausible_alone(&self) -> bool {
        let words = self
            .letters
            .iter()
            .filter(|letter| letter.value.is_alphanumeric());
        match (words.count(), self.letter_count()) {
            (0, _) => self.certainty >= CERTAIN_MARK && self.letters.iter().any(is_calculation),
            (1, 1) => self.certainty >= CERTAIN_LETTER,
            _ => self.certainty >= CERTAIN_WORD,
        }
    }
}

fn is_calculation(letter: &RecognizedCharacter) -> bool {
    "=<>≤≥≈≠+-−±·%°√∞π∫∑".contains(letter.value)
}

fn ink_width(slab: &Slab) -> f32 {
    crate::recognition::width_of(slab).min(crate::recognition::WIDEST) as f32
}

fn place_letters(reading: &Reading, ink: &Ink, columns: f32) -> Vec<RecognizedCharacter> {
    let centers: Vec<f32> = reading
        .letters
        .iter()
        .map(|letter| letter.at * columns)
        .collect();
    let usual = usual_distance(&centers);
    let mut letters: Vec<RecognizedCharacter> = reading
        .letters
        .iter()
        .zip(&centers)
        .map(|(letter, &center)| {
            let mut alternatives = [None; MOST_ALTERNATIVES];
            for (slot, (value, _)) in alternatives.iter_mut().zip(&letter.alternatives) {
                *slot = Some(*value);
            }
            RecognizedCharacter {
                value: letter.value,
                start: center,
                end: center,
                certainty: letter.certainty,
                alternatives,
            }
        })
        .collect();
    let is_space = |index: usize| reading.letters[index].value == ' ';
    let last = letters.len().saturating_sub(1);
    for index in 0..letters.len() {
        if index == 0 {
            letters[0].start = ink.edge_before(centers[0], usual * 1.6);
        }
        if index == last {
            letters[last].end = ink.edge_after(centers[last], usual * 1.6);
            break;
        }
        let (center, next) = (centers[index], centers[index + 1]);
        if is_space(index) {
            continue;
        }
        if is_space(index + 1) {
            let after = centers.get(index + 2).copied().unwrap_or(columns);
            let gap = ink.widest_gap(center, after).unwrap_or((next, next));
            letters[index].end = gap.0.max(center);
            letters[index + 1].start = gap.0.max(center);
            letters[index + 1].end = gap.1.max(gap.0).max(center);
            if let Some(following) = letters.get_mut(index + 2) {
                following.start = gap.1.min(after);
            }
            continue;
        }
        let boundary = ink.thinnest_near((center + next) / 2.0, (next - center) * 0.35);
        letters[index].end = boundary;
        letters[index + 1].start = boundary;
    }
    letters
}

fn usual_distance(centers: &[f32]) -> f32 {
    let mut distances: Vec<f32> = centers.windows(2).map(|pair| pair[1] - pair[0]).collect();
    if distances.is_empty() {
        return HEIGHT as f32 / 2.0;
    }
    let middle = distances.len() / 2;
    *distances.select_nth_unstable_by(middle, f32::total_cmp).1
}

fn reaches_up(character: char) -> bool {
    match character {
        'a' | 'c' | 'e' | 'g' | 'm' | 'n' | 'o' | 'p' | 'q' | 'r' | 's' | 'u' | 'v' | 'w' | 'x'
        | 'y' | 'z' | 'ç' | 'ą' | 'ę' | 'ş' | 'ı' | 'æ' | 'œ' | 'ø' | 'α' | 'γ' | 'ε' | 'η'
        | 'μ' | 'µ' | 'π' | 'ρ' | 'σ' | 'τ' | 'ω' | 'φ' => false,
        _ => character.is_alphanumeric() || "()[]{}|/\\!?%&$€£§".contains(character),
    }
}

fn is_accented_capital(character: char) -> bool {
    matches!(character, 'À'..='Å' | 'È'..='Ï' | 'Ñ'..='Ö' | 'Ù'..='Ý' | 'Ć' | 'Ğ' | 'İ' | 'Ń' | 'Ś' | 'Ź' | 'Ż')
}

fn reaches_down(character: char) -> bool {
    matches!(
        character,
        'g' | 'j'
            | 'p'
            | 'q'
            | 'y'
            | 'ç'
            | 'ą'
            | 'ę'
            | 'ş'
            | 'ğ'
            | 'μ'
            | 'µ'
            | 'ρ'
            | 'φ'
            | 'β'
            | '('
            | ')'
            | '['
            | ']'
            | '{'
            | '}'
            | '|'
            | ','
            | ';'
    )
}

fn measure(text: &str, ink: &Ink, strip_height: f32) -> (Option<f32>, f32) {
    let row = strip_height / HEIGHT as f32;
    let usual = strip_height * USUAL_SHARE_OF_STRIP;
    let usual_baseline = strip_height * 0.5 + usual * (ASCENT - DESCENT) / 2.0;
    let Some((top, bottom)) = ink.vertical_extent() else {
        return (None, usual_baseline);
    };
    let range = strip_height * SMALLEST_SHARE_OF_STRIP..strip_height * LARGEST_SHARE_OF_STRIP;
    let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
    let small_letters = text.chars().filter(|c| c.is_lowercase()).count();
    if letters >= LETTERS_OF_A_CLEAR_BODY
        && small_letters * 3 >= letters * 2
        && let Some((top, bottom)) = ink.body()
    {
        let size = (bottom - top) * row / X_HEIGHT;
        if range.contains(&size) {
            return (Some(size), bottom * row);
        }
    }
    let above = if text.chars().any(is_accented_capital) {
        ACCENTED_ASCENT
    } else if text.chars().any(reaches_up) {
        ASCENT
    } else {
        X_HEIGHT
    };
    let below = if text.chars().any(reaches_down) {
        DESCENT
    } else {
        0.0
    };
    let size = (bottom - top) * row / (above + below);
    if letters == 0 || !range.contains(&size) {
        return (None, usual_baseline);
    }
    (Some(size), bottom * row - below * size)
}

struct Joint {
    left: usize,
    right: usize,
    distance: f32,
}

fn joint_between(pieces: &[Piece], left: usize, right: usize) -> Option<Joint> {
    let (first, second) = (&pieces[left], &pieces[right]);
    let (along, next) = (first.slab.along, second.slab.along);
    if along.0 * next.0 + along.1 * next.1 < SAME_DIRECTION {
        return None;
    }
    let (size, other) = (first.any_size(), second.any_size());
    let (small, large) = (size.min(other), size.max(other));
    if large > small * MOST_SIZE_DIFFERENCE {
        return None;
    }
    let from = first.on_baseline(first.end());
    let to = second.on_baseline(second.start());
    let step = (to.0 - from.0, to.1 - from.1);
    let distance = step.0 * along.0 + step.1 * along.1;
    let drop = step.1 * along.0 - step.0 * along.1;
    let is_beside = distance > -DEEPEST_OVERLAP * small && distance < WIDEST_WORD_GAP * large;
    (is_beside && drop.abs() < SAME_BASELINE * small).then_some(Joint {
        left,
        right,
        distance,
    })
}

fn chains_of(pieces: &[Piece]) -> Vec<Vec<usize>> {
    let mut joints: Vec<Joint> = Vec::new();
    let by_distance = |a: &Joint, b: &Joint| a.distance.abs().total_cmp(&b.distance.abs());
    for left in 0..pieces.len() {
        let mut nearest: Vec<Joint> = (0..pieces.len())
            .filter(|&right| right != left)
            .filter(|&right| is_further_on(&pieces[left], &pieces[right]))
            .filter_map(|right| joint_between(pieces, left, right))
            .collect();
        nearest.sort_by(by_distance);
        nearest.truncate(NEIGHBOURS);
        joints.append(&mut nearest);
    }
    joints.sort_by(by_distance);
    let mut following = vec![None; pieces.len()];
    let mut has_left = vec![false; pieces.len()];
    for joint in joints {
        if following[joint.left].is_none() && !has_left[joint.right] {
            following[joint.left] = Some(joint.right);
            has_left[joint.right] = true;
        }
    }
    (0..pieces.len())
        .filter(|&index| !has_left[index])
        .map(|first| std::iter::successors(Some(first), |&index| following[index]).collect())
        .collect()
}

fn is_further_on(piece: &Piece, other: &Piece) -> bool {
    let (from, to) = (piece.slab.center, other.slab.center);
    (to.0 - from.0) * piece.slab.along.0 + (to.1 - from.1) * piece.slab.along.1 > 0.0
}

pub(crate) fn assemble(pieces: Vec<Piece>, pixels_per_point: f32) -> Vec<RecognizedLine> {
    let mut lines: Vec<RecognizedLine> = chains_of(&pieces)
        .into_iter()
        .filter_map(|chain| {
            let chain: Vec<&Piece> = chain.into_iter().map(|index| &pieces[index]).collect();
            let is_plausible = match chain.as_slice() {
                [only] => only.is_plausible_alone(),
                _ => chain.iter().any(|piece| piece.is_plausible_alone()),
            };
            is_plausible.then(|| join(&chain, pixels_per_point))
        })
        .collect();
    even_out_sizes(&mut lines);
    lines.sort_by(|a, b| {
        let by_height = a.origin.y.total_cmp(&b.origin.y);
        by_height.then(a.origin.x.total_cmp(&b.origin.x))
    });
    lines
}

fn even_out_sizes(lines: &mut [RecognizedLine]) {
    lines.sort_by_key(|line| std::cmp::Reverse(line.characters.len()));
    let mut usual: Vec<f32> = Vec::new();
    for line in lines {
        let alike = usual
            .iter()
            .find(|&&size| (line.size / size - 1.0).abs() < SAME_SIZE);
        match alike {
            Some(&size) => line.size = size,
            None if usual.len() < MOST_SIZES => usual.push(line.size),
            None => {}
        }
    }
}

fn size_of_chain(chain: &[&Piece]) -> f32 {
    let mut sizes: Vec<(f32, usize)> = chain
        .iter()
        .filter_map(|piece| Some((piece.size?, piece.letter_count())))
        .collect();
    sizes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = sizes
        .iter()
        .map(|(_, count)| count)
        .sum::<usize>()
        .div_ceil(2);
    let mut passed = 0;
    for (size, count) in &sizes {
        passed += count;
        if passed >= half {
            return *size;
        }
    }
    chain
        .iter()
        .map(|piece| piece.any_size())
        .fold(0.0, f32::max)
}

struct Baseline {
    origin: Place,
    along: Place,
}

fn baseline_of(chain: &[&Piece], size: f32) -> Baseline {
    let (first, last) = (chain[0], chain[chain.len() - 1]);
    let along = first.slab.along;
    let side = first.slab.down();
    let start = first.on_baseline(first.start());
    let end = last.on_baseline(last.end());
    let length = (end.0 - start.0) * along.0 + (end.1 - start.1) * along.1;
    let level = Baseline {
        origin: start,
        along,
    };
    if chain.len() < 2 {
        return level;
    }
    let mut sums = [0.0_f32; 5];
    for piece in chain.iter().filter(|piece| piece.size.is_some()) {
        for at in [piece.start(), piece.end()] {
            let point = piece.on_baseline(at);
            let offset = (point.0 - start.0, point.1 - start.1);
            let x = offset.0 * along.0 + offset.1 * along.1;
            let y = offset.0 * side.0 + offset.1 * side.1;
            let weight = (piece.end() - piece.start()).max(1.0);
            for (sum, value) in sums.iter_mut().zip([1.0, x, y, x * x, x * y]) {
                *sum += value * weight;
            }
        }
    }
    let [weight, x, y, xx, xy] = sums;
    if weight <= 0.0 {
        return level;
    }
    let spread = xx - x * x / weight;
    let is_long = length > size * LONG_ENOUGH_FOR_OWN_TILT && spread > 0.0;
    let slope = if is_long {
        (xy - x * y / weight) / spread
    } else {
        0.0
    };
    let slope = slope.clamp(-STEEPEST_CORRECTION, STEEPEST_CORRECTION);
    let rise = (y - slope * x) / weight;
    let stretch = 1.0_f32.hypot(slope);
    Baseline {
        origin: (start.0 + side.0 * rise, start.1 + side.1 * rise),
        along: (
            (along.0 + side.0 * slope) / stretch,
            (along.1 + side.1 * slope) / stretch,
        ),
    }
}

fn join(chain: &[&Piece], pixels_per_point: f32) -> RecognizedLine {
    let size = size_of_chain(chain);
    let baseline = baseline_of(chain, size);
    let mut characters: Vec<RecognizedCharacter> = Vec::new();
    for piece in chain {
        let position = |along: f32| {
            let point = piece.on_baseline(along);
            (point.0 - baseline.origin.0) * baseline.along.0
                + (point.1 - baseline.origin.1) * baseline.along.1
        };
        let start = position(piece.start());
        if let Some(former) = characters.last() {
            let end = former.end;
            if start - end > size * SPACE {
                characters.push(RecognizedCharacter {
                    value: ' ',
                    start: end,
                    end: start,
                    certainty: 1.0,
                    alternatives: [None; MOST_ALTERNATIVES],
                });
            }
        }
        characters.extend(piece.letters.iter().map(|letter| RecognizedCharacter {
            start: position(letter.start),
            end: position(letter.end),
            ..*letter
        }));
    }
    for character in &mut characters {
        character.start /= pixels_per_point;
        character.end /= pixels_per_point;
    }
    RecognizedLine {
        origin: PagePoint {
            x: baseline.origin.0 / pixels_per_point,
            y: baseline.origin.1 / pixels_per_point,
        },
        direction: baseline.along,
        size: size / pixels_per_point,
        characters,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x: f32, y: f32, size: f32, certainty: f32) -> Piece {
        let width = size * 0.5;
        let letters: Vec<RecognizedCharacter> = text
            .chars()
            .enumerate()
            .map(|(index, value)| RecognizedCharacter {
                value,
                start: 2.0 + width * index as f32,
                end: 2.0 + width * (index + 1) as f32,
                certainty,
                alternatives: [None; MOST_ALTERNATIVES],
            })
            .collect();
        let length = 4.0 + width * letters.len() as f32;
        Piece {
            slab: Slab {
                center: (x + length / 2.0, y),
                along: (1.0, 0.0),
                length,
                height: size * 1.3,
            },
            letters,
            size: Some(size),
            baseline: size * 0.9,
            certainty,
        }
    }

    fn texts(pieces: Vec<Piece>) -> Vec<String> {
        assemble(pieces, 1.0)
            .iter()
            .map(RecognizedLine::text)
            .collect()
    }

    #[test]
    fn words_side_by_side_become_a_line() {
        let pieces = vec![
            word("Stelle", 130.0, 50.0, 20.0, 0.9),
            word("an", 60.0, 51.0, 20.0, 0.9),
            word("der", 90.0, 49.0, 20.0, 0.9),
            word("darunter", 60.0, 80.0, 20.0, 0.9),
        ];
        assert_eq!(texts(pieces), ["an der Stelle", "darunter"]);
    }

    #[test]
    fn table_cells_and_exponents_stay_apart() {
        let cells = vec![
            word("2001", 50.0, 50.0, 20.0, 1.0),
            word("2002", 150.0, 50.0, 20.0, 1.0),
        ];
        assert_eq!(texts(cells), ["2001", "2002"]);
        let power = vec![
            word("10", 50.0, 50.0, 20.0, 1.0),
            word("6", 75.0, 36.0, 12.0, 1.0),
        ];
        assert_eq!(texts(power), ["6", "10"]);
    }

    #[test]
    fn a_line_follows_the_tilt_of_its_words() {
        let pieces = (0..6)
            .map(|index| {
                let x = index as f32;
                word("abcd", 50.0 + 60.0 * x, 50.0 + 3.0 * x, 20.0, 0.9)
            })
            .collect();
        let lines = assemble(pieces, 2.0);
        assert_eq!(lines.len(), 1);
        let slope = lines[0].direction.1 / lines[0].direction.0;
        assert!((slope - 0.05).abs() < 0.003, "{slope}");
        assert!((lines[0].size - 10.0).abs() < 0.01);
    }

    #[test]
    fn uncertain_marks_are_dropped_and_calculations_stay() {
        let marks = vec![
            word("X", 50.0, 50.0, 20.0, 0.6),
            word("→", 50.0, 100.0, 20.0, 0.99),
            word("=", 50.0, 150.0, 20.0, 0.95),
            word("a", 50.0, 200.0, 20.0, 0.95),
            word("wert", 50.0, 250.0, 20.0, 0.3),
        ];
        assert_eq!(texts(marks), ["=", "a"]);
    }

    #[test]
    fn overlapping_pieces_do_not_form_a_circle() {
        let pieces = vec![word("aa", 50.0, 50.0, 20.0, 0.9); 4];
        assert_eq!(assemble(pieces, 1.0).len(), 4);
    }
}
