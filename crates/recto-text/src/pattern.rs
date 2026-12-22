use crate::characters::is_ideographic;
use crate::folding::{Folded, Folding, fold};
use crate::layer::{Hyphens, LineBreaks, LineEnding, TextLayer};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SearchOptions {
    pub match_case: bool,
    pub match_accents: bool,
    pub whole_words: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPattern {
    loose: String,
    strict: Option<String>,
    folding: Folding,
    whole_words: bool,
}

impl SearchPattern {
    pub fn new(text: &str, options: SearchOptions) -> Self {
        let folding = Folding {
            keep_case: options.match_case,
            keep_accents: options.match_accents,
        };
        let is_strict = folding != Folding::default();
        Self {
            loose: fold(text, Folding::default()).trim_end().to_owned(),
            strict: is_strict.then(|| fold(text, folding).trim_end().to_owned()),
            folding,
            whole_words: options.whole_words,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.loose.is_empty()
    }

    pub(crate) fn loose(&self) -> &str {
        &self.loose
    }

    pub(crate) fn is_strict(&self) -> bool {
        self.strict.is_some()
    }

    pub(crate) fn wants_whole_words(&self) -> bool {
        self.whole_words
    }
}

impl TextLayer {
    pub fn find(&self, pattern: &SearchPattern) -> Vec<Range<usize>> {
        self.find_at_most(pattern, usize::MAX)
    }

    pub(crate) fn find_at_most(&self, pattern: &SearchPattern, limit: usize) -> Vec<Range<usize>> {
        if pattern.is_empty() || limit == 0 {
            return Vec::new();
        }
        let folded = self.folded.get_or_init(|| {
            let mut folded = Folded::default();
            self.fold_into(&mut folded, Hyphens::JoinWords);
            folded.text.into_boxed_str()
        });
        let mut matches = Vec::new();
        if folded.contains(&pattern.loose) {
            self.collect_matches(pattern, Hyphens::JoinWords, limit, &mut matches);
        }
        if pattern.loose.contains('-') && self.has_joined_hyphens() {
            self.collect_matches(pattern, Hyphens::KeepHyphen, limit, &mut matches);
            matches.sort_by_key(|range| (range.start, range.end));
            matches.dedup();
            matches.truncate(limit);
        }
        matches
    }

    fn has_joined_hyphens(&self) -> bool {
        self.lines
            .iter()
            .any(|line| line.ending == LineEnding::Dehyphenated)
    }

    fn fold_into(&self, folded: &mut Folded, hyphens: Hyphens) {
        self.visit(
            0..self.len(),
            LineBreaks::JoinParagraphs,
            hyphens,
            |character, source| folded.push(character, source, Folding::default()),
        );
    }

    fn collect_matches(
        &self,
        pattern: &SearchPattern,
        hyphens: Hyphens,
        limit: usize,
        matches: &mut Vec<Range<usize>>,
    ) {
        let mut folded = Folded::with_sources();
        self.fold_into(&mut folded, hyphens);
        let text = folded.text.as_str();
        let mut from = 0;
        while let Some(found) = text[from..].find(&pattern.loose) {
            let start = from + found;
            let end = start + pattern.loose.len();
            let range = folded.sources[start] as usize..folded.sources[end - 1] as usize + 1;
            let is_wanted = matches.last() != Some(&range)
                && (!pattern.whole_words || is_whole_word(text, start..end))
                && self.is_strict_match(pattern, range.clone(), hyphens);
            if is_wanted {
                matches.push(range);
                if matches.len() >= limit {
                    return;
                }
                from = end;
            } else {
                from = start + text[start..].chars().next().map_or(1, char::len_utf8);
            }
        }
    }

    fn is_strict_match(
        &self,
        pattern: &SearchPattern,
        range: Range<usize>,
        hyphens: Hyphens,
    ) -> bool {
        let Some(strict) = &pattern.strict else {
            return true;
        };
        let mut text = String::new();
        self.visit(
            range,
            LineBreaks::JoinParagraphs,
            hyphens,
            |character, _| {
                text.push(character);
            },
        );
        fold(&text, pattern.folding).trim_end() == strict
    }
}

fn is_whole_word(text: &str, range: Range<usize>) -> bool {
    let continues = |outside: Option<char>, inside: Option<char>| {
        let is_word = |character: char| character.is_alphanumeric() || character == '_';
        outside.zip(inside).is_some_and(|(outside, inside)| {
            is_word(outside)
                && is_word(inside)
                && !(is_ideographic(outside) || is_ideographic(inside))
        })
    };
    let before = text[..range.start].chars().next_back();
    let after = text[range.end..].chars().next();
    let found = &text[range];
    !continues(before, found.chars().next()) && !continues(after, found.chars().next_back())
}
