use crate::alphabet::{Alphabet, BLANK};
use crate::engine::Failure;
use crate::ink::{Ink, separate_from_paper};
use crate::picture::{Picture, Strip};
use crate::shape::Slab;
use rten::{Model, RunOptions};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

pub(crate) const HEIGHT: usize = 48;
const NARROWEST: usize = 16;
pub(crate) const WIDEST: usize = 3200;
const NARROWEST_INPUT: usize = 64;
const WIDTH_STEP: usize = 32;
const WORTH_KEEPING: f32 = 0.02;
const MOST_ALTERNATIVES: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Letter {
    pub(crate) value: char,
    pub(crate) certainty: f32,
    pub(crate) at: f32,
    pub(crate) alternatives: Vec<(char, f32)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Reading {
    pub(crate) letters: Vec<Letter>,
}

pub(crate) fn width_of(slab: &Slab) -> usize {
    let width = HEIGHT as f32 * slab.length / slab.height.max(1.0);
    (width.ceil().max(0.0) as usize).max(NARROWEST)
}

pub(crate) fn read(
    model: &Model,
    options: &RunOptions,
    alphabet: &Alphabet,
    picture: &Picture,
    slab: &Slab,
) -> Result<(Reading, Ink), Failure> {
    let width = width_of(slab).min(WIDEST);
    let padded = width.next_multiple_of(WIDTH_STEP).max(NARROWEST_INPUT);
    let (along, down) = (slab.along, slab.down());
    let (step, rise) = (slab.length / width as f32, slab.height / HEIGHT as f32);
    let strip = Strip {
        origin: slab.point(-slab.length / 2.0, -slab.height / 2.0),
        along: (along.0 * step, along.1 * step),
        down: (down.0 * rise, down.1 * rise),
    };
    let mut pixels = picture.sample(&strip, width, HEIGHT);
    let ink = separate_from_paper(&mut pixels, width);
    let mut values = vec![0.0_f32; 3 * HEIGHT * padded];
    for (channel, source) in [2, 1, 0].into_iter().enumerate() {
        for (row, line) in pixels.chunks_exact(width).enumerate() {
            let start = (channel * HEIGHT + row) * padded;
            for (value, pixel) in values[start..start + width].iter_mut().zip(line) {
                *value = pixel[source] / 127.5 - 1.0;
            }
        }
    }
    let input = NdTensor::from_data([1, 3, HEIGHT, padded], values);
    let output: NdTensor<f32, 3> = model
        .run_one(input.view().into(), Some(options.clone()))?
        .try_into()
        .map_err(|_| Failure::UnexpectedModel)?;
    let [batch, steps, classes] = output.shape();
    if batch != 1 || classes != alphabet.len() || steps == 0 {
        return Err(Failure::UnexpectedModel);
    }
    let chances = output.to_vec();
    let used = padded as f32 / width as f32;
    Ok((decode(alphabet, &chances, classes, used), ink))
}

fn most_likely(chances: &[f32]) -> (usize, f32) {
    let mut best = (BLANK, f32::NEG_INFINITY);
    for (class, &chance) in chances.iter().enumerate() {
        if chance > best.1 {
            best = (class, chance);
        }
    }
    best
}

fn decode(alphabet: &Alphabet, chances: &[f32], classes: usize, used: f32) -> Reading {
    let steps = chances.len() / classes;
    let mut letters = Vec::new();
    let mut current: Option<Group> = None;
    for (index, step) in chances.chunks_exact(classes).enumerate() {
        let (class, chance) = most_likely(step);
        if let Some(group) = current.take_if(|group| group.class != class) {
            letters.extend(group.finish(alphabet, chances, classes, steps, used));
        }
        if class == BLANK {
            continue;
        }
        let group = current.get_or_insert(Group {
            class,
            peak: index,
            chance: 0.0,
            weight: 0.0,
            moment: 0.0,
        });
        if chance > group.chance {
            (group.peak, group.chance) = (index, chance);
        }
        group.weight += chance;
        group.moment += chance * (index as f32 + 0.5);
    }
    letters.extend(current.and_then(|group| group.finish(alphabet, chances, classes, steps, used)));
    Reading { letters }
}

struct Group {
    class: usize,
    peak: usize,
    chance: f32,
    weight: f32,
    moment: f32,
}

impl Group {
    fn finish(
        self,
        alphabet: &Alphabet,
        chances: &[f32],
        classes: usize,
        steps: usize,
        used: f32,
    ) -> Option<Letter> {
        let value = alphabet.character(self.class)?;
        let peak = &chances[self.peak * classes..(self.peak + 1) * classes];
        let mut alternatives: Vec<(char, f32)> = peak
            .iter()
            .enumerate()
            .filter(|&(class, &chance)| chance >= WORTH_KEEPING && class != self.class)
            .filter_map(|(class, &chance)| Some((alphabet.character(class)?, chance)))
            .filter(|&(character, _)| character != value)
            .collect();
        alternatives.sort_by(|a, b| b.1.total_cmp(&a.1));
        alternatives.truncate(MOST_ALTERNATIVES);
        let position = self.moment / self.weight.max(f32::MIN_POSITIVE);
        Some(Letter {
            value,
            certainty: self.chance.clamp(0.0, 1.0),
            at: (position / steps as f32 * used).clamp(0.0, 1.0),
            alternatives,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLANK_STEP: [f32; 4] = [0.9, 0.05, 0.03, 0.02];

    fn decoded(steps: &[[f32; 4]]) -> Reading {
        let alphabet = Alphabet::from_lines("a\nu");
        decode(&alphabet, steps.as_flattened(), 4, 1.0)
    }

    fn text(reading: &Reading) -> String {
        reading.letters.iter().map(|letter| letter.value).collect()
    }

    #[test]
    fn repeated_steps_are_one_letter_and_blanks_separate_doubles() {
        let a = [0.05, 0.8, 0.15, 0.0];
        let reading = decoded(&[a, a, BLANK_STEP, a]);
        assert_eq!(text(&reading), "aa");
        assert!((reading.letters[0].at - 0.25).abs() < 0.001);
        assert!((reading.letters[1].at - 0.875).abs() < 0.001);
        assert_eq!(reading.letters[0].alternatives, [('u', 0.15)]);
        assert!((reading.letters[0].certainty - 0.8).abs() < 0.001);
    }

    #[test]
    fn letters_and_spaces_follow_each_other_without_a_blank() {
        let steps = [
            [0.1, 0.9, 0.0, 0.0],
            [0.1, 0.0, 0.9, 0.0],
            [0.1, 0.0, 0.0, 0.9],
            [0.1, 0.9, 0.0, 0.0],
        ];
        assert_eq!(text(&decoded(&steps)), "au a");
        assert_eq!(text(&decoded(&[BLANK_STEP; 3])), "");
        assert_eq!(text(&decoded(&[])), "");
    }
}
