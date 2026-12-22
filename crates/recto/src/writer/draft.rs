use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

const REMEMBERED_STEPS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Moment {
    content: String,
    selected: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastStep {
    Typing(usize),
    Erasing(usize),
    Other,
}

#[derive(Debug, Clone)]
pub struct Draft {
    content: String,
    selected: Range<usize>,
    reversed: bool,
    marked: Option<Range<usize>>,
    past: Vec<Moment>,
    future: Vec<Moment>,
    last: LastStep,
    pub accepts_lines: bool,
    pub longest: Option<usize>,
}

impl Draft {
    pub fn new(content: &str) -> Self {
        Self {
            content: content.to_owned(),
            selected: content.len()..content.len(),
            reversed: false,
            marked: None,
            past: Vec::new(),
            future: Vec::new(),
            last: LastStep::Other,
            accepts_lines: true,
            longest: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn selected(&self) -> Range<usize> {
        self.selected.clone()
    }

    pub fn is_reversed(&self) -> bool {
        self.reversed
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    pub fn unmark(&mut self) {
        self.marked = None;
    }

    pub fn caret(&self) -> usize {
        if self.reversed {
            self.selected.start
        } else {
            self.selected.end
        }
    }

    pub fn move_to(&mut self, offset: usize) {
        self.selected = offset..offset;
        self.reversed = false;
        self.last = LastStep::Other;
    }

    pub fn select_to(&mut self, offset: usize) {
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        self.last = LastStep::Other;
    }

    pub fn select(&mut self, range: Range<usize>) {
        self.selected = range;
        self.reversed = false;
        self.last = LastStep::Other;
    }

    pub fn select_all(&mut self) {
        self.select(0..self.content.len());
    }

    pub fn letter_before(&self, offset: usize) -> usize {
        self.content[..offset]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    pub fn letter_after(&self, offset: usize) -> usize {
        self.content[offset..]
            .graphemes(true)
            .next()
            .map_or(offset, |letter| offset + letter.len())
    }

    pub fn word_before(&self, offset: usize) -> usize {
        self.content[..offset]
            .unicode_word_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    pub fn word_after(&self, offset: usize) -> usize {
        self.content[offset..]
            .unicode_word_indices()
            .next()
            .map_or(self.content.len(), |(index, word)| {
                offset + index + word.len()
            })
    }

    pub fn word_around(&self, offset: usize) -> Range<usize> {
        let found = self
            .content
            .unicode_word_indices()
            .map(|(start, word)| start..start + word.len())
            .find(|word| word.start <= offset && offset <= word.end);
        found.unwrap_or(offset..self.letter_after(offset))
    }

    fn acceptable(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n");
        text.chars()
            .filter_map(|character| match character {
                '\n' | '\r' | '\u{2028}' | '\u{2029}' if self.accepts_lines => Some('\n'),
                '\n' | '\r' | '\u{2028}' | '\u{2029}' | '\t' => Some(' '),
                other if other.is_control() => None,
                other => Some(other),
            })
            .collect()
    }

    fn remember(&mut self, step: LastStep) {
        let continues = match (self.last, step) {
            (LastStep::Typing(end), LastStep::Typing(_)) => {
                self.selected == (end..end) && !self.content[..end].ends_with([' ', '\n'])
            }
            (LastStep::Erasing(at), LastStep::Erasing(_)) => self.selected.end == at,
            _ => false,
        };
        if !continues {
            self.past.push(self.moment());
            if self.past.len() > REMEMBERED_STEPS {
                self.past.remove(0);
            }
        }
        self.future.clear();
    }

    fn moment(&self) -> Moment {
        Moment {
            content: self.content.clone(),
            selected: self.selected.clone(),
        }
    }

    pub fn write(&mut self, range: Option<Range<usize>>, text: &str) -> Range<usize> {
        let is_plain = range.is_none() && self.marked.is_none();
        let range = range
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selected.clone());
        let mut text = self.acceptable(text);
        if let Some(longest) = self.longest {
            let others = self.content.chars().count() - self.content[range.clone()].chars().count();
            text = text.chars().take(longest.saturating_sub(others)).collect();
        }
        let step = if text.is_empty() {
            LastStep::Erasing(range.start)
        } else if is_plain && range.is_empty() && text.chars().count() == 1 {
            LastStep::Typing(range.start + text.len())
        } else {
            LastStep::Other
        };
        let is_composing = self.marked.is_some();
        if !is_composing && !(range.is_empty() && text.is_empty()) {
            self.remember(step);
        }
        self.content.replace_range(range.clone(), &text);
        let end = range.start + text.len();
        self.selected = end..end;
        self.reversed = false;
        self.marked = None;
        self.last = step;
        range.start..end
    }

    pub fn compose(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
    ) {
        let written = self.write(range, text);
        self.marked = (!written.is_empty()).then(|| written.clone());
        if let Some(selected) = selected {
            let start = self.content[..written.start].encode_utf16().count();
            let chosen = self.bytes_of(&(start + selected.start..start + selected.end));
            self.selected = chosen.start.min(written.end)..chosen.end.min(written.end);
        }
    }

    pub fn erase_to(&mut self, offset: usize) {
        let range = if self.selected.is_empty() {
            let caret = self.caret();
            offset.min(caret)..offset.max(caret)
        } else {
            self.selected.clone()
        };
        if range.is_empty() {
            return;
        }
        self.remember(LastStep::Erasing(range.start));
        self.content.replace_range(range.clone(), "");
        self.selected = range.start..range.start;
        self.reversed = false;
        self.marked = None;
        self.last = LastStep::Erasing(range.start);
    }

    pub fn undo(&mut self) -> bool {
        let Some(moment) = self.past.pop() else {
            return false;
        };
        let now = self.moment();
        self.future.push(now);
        self.restore(moment);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(moment) = self.future.pop() else {
            return false;
        };
        let now = self.moment();
        self.past.push(now);
        self.restore(moment);
        true
    }

    fn restore(&mut self, moment: Moment) {
        self.content = moment.content;
        self.selected = moment.selected;
        self.reversed = false;
        self.marked = None;
        self.last = LastStep::Other;
    }

    pub fn bytes_of(&self, range: &Range<usize>) -> Range<usize> {
        let find = |wanted: usize| {
            let mut units = 0;
            self.content
                .char_indices()
                .find(|(_, character)| {
                    let reached = units >= wanted;
                    units += character.len_utf16();
                    reached
                })
                .map_or(self.content.len(), |(index, _)| index)
        };
        let start = find(range.start);
        start..find(range.end).max(start)
    }

    pub fn units_of(&self, range: &Range<usize>) -> Range<usize> {
        let count = |offset: usize| self.content[..offset].encode_utf16().count();
        count(range.start)..count(range.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(draft: &mut Draft, text: &str) {
        for character in text.chars() {
            draft.write(None, &character.to_string());
        }
    }

    #[test]
    fn words_are_taken_back_one_by_one() {
        let mut draft = Draft::new("");
        typed(&mut draft, "one two");
        assert!(draft.undo());
        assert_eq!(draft.text(), "one ");
        assert!(draft.undo());
        assert_eq!(draft.text(), "");
        assert!(!draft.undo());
        assert!(draft.redo() && draft.redo());
        assert_eq!(draft.text(), "one two");
        typed(&mut draft, "!");
        assert!(!draft.redo());
    }

    #[test]
    fn erasing_is_one_step() {
        let mut draft = Draft::new("Grüße");
        for _ in 0..3 {
            draft.erase_to(draft.letter_before(draft.caret()));
        }
        assert_eq!(draft.text(), "Gr");
        draft.undo();
        assert_eq!(draft.text(), "Grüße");
    }

    #[test]
    fn a_length_limit_counts_letters() {
        let mut draft = Draft::new("");
        draft.longest = Some(4);
        draft.write(None, "Łódź!");
        assert_eq!(draft.text(), "Łódź");
        draft.select_all();
        draft.write(None, "ab");
        assert_eq!(draft.text(), "ab");
    }

    #[test]
    fn a_single_line_takes_no_line_ends() {
        let mut draft = Draft::new("");
        draft.accepts_lines = false;
        draft.write(None, "a\r\nb\tc\u{7}");
        assert_eq!(draft.text(), "a b c");
    }

    #[test]
    fn composed_text_replaces_itself() {
        let mut draft = Draft::new("x");
        draft.compose(None, "ni", None);
        draft.compose(None, "你", Some(1..1));
        assert_eq!((draft.text(), draft.caret()), ("x你", 4));
        draft.write(None, "你好");
        assert_eq!((draft.text(), draft.marked()), ("x你好", None));
    }

    #[test]
    fn selecting_backwards_turns_around() {
        let mut draft = Draft::new("abcdef");
        draft.move_to(3);
        draft.select_to(1);
        assert_eq!((draft.selected(), draft.caret()), (1..3, 1));
        draft.select_to(5);
        assert_eq!((draft.selected(), draft.caret()), (3..5, 5));
    }
}
