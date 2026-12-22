use std::ops::Range;

pub fn broken(text: &str, limit: f32, advance: impl Fn(char) -> f32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    for paragraph in text.split('\n') {
        break_paragraph(paragraph, start, limit, &advance, &mut lines);
        start += paragraph.len() + 1;
    }
    lines
}

fn break_paragraph(
    paragraph: &str,
    offset: usize,
    limit: f32,
    advance: &impl Fn(char) -> f32,
    lines: &mut Vec<Range<usize>>,
) {
    let mut start = 0;
    let mut width = 0.0;
    let mut opportunity: Option<(usize, f32)> = None;
    let mut previous: Option<char> = None;
    for (position, character) in paragraph.char_indices() {
        if position > start && previous.is_some_and(|before| can_break_between(before, character)) {
            opportunity = Some((position, width));
        }
        let own_width = advance(character);
        if character != ' ' && width + own_width > limit && position > start {
            let (end, width_before) = opportunity.take().unwrap_or((position, width));
            lines.push(offset + start..offset + end);
            start = end;
            width -= width_before;
        }
        width += own_width;
        previous = Some(character);
    }
    lines.push(offset + start..offset + paragraph.len());
}

fn can_break_between(before: char, after: char) -> bool {
    let after_space = before == ' ' && after != ' ';
    let after_hyphen = matches!(before, '-' | '\u{2010}' | '\u{2013}') && after.is_alphabetic();
    after_space || after_hyphen || is_ideographic(before) || is_ideographic(after)
}

fn is_ideographic(character: char) -> bool {
    matches!(character, '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str, limit: f32) -> Vec<&str> {
        broken(text, limit, |_| 1.0)
            .into_iter()
            .map(|range| text[range].trim_end_matches(' '))
            .collect()
    }

    #[test]
    fn breaks_where_the_edit_crate_breaks() {
        assert_eq!(lines("one two three", 7.0), ["one two", "three"]);
        assert_eq!(lines("one two  three", 7.0), ["one two", "three"]);
        assert_eq!(lines("well-known fact", 6.0), ["well-", "known", "fact"]);
        assert_eq!(lines("a abcdefgh", 4.0), ["a", "abcd", "efgh"]);
        assert_eq!(lines("a\n\nb\n", 9.0), ["a", "", "b", ""]);
    }

    #[test]
    fn every_byte_belongs_to_exactly_one_line() {
        let text = "Größe und Gewicht\n\nder Mappe-A  ";
        let mut end = 0;
        for range in broken(text, 6.0, |_| 1.0) {
            assert!(range.start == end || text[end..range.start] == *"\n");
            end = range.end;
        }
        assert_eq!(end, text.len());
    }
}
