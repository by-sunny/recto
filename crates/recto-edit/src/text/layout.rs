#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub text: String,
    pub width: f64,
}

pub(crate) fn normalize_line_ends(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter_map(|character| match character {
            '\r' | '\n' | '\u{2028}' | '\u{2029}' => Some('\n'),
            '\t' => Some(' '),
            other if other.is_control() => None,
            other => Some(other),
        })
        .collect()
}

pub(crate) fn break_lines(
    text: &str,
    limit: Option<f64>,
    advance: impl Fn(char) -> f64,
) -> Vec<Line> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        break_paragraph(
            paragraph,
            limit.unwrap_or(f64::INFINITY),
            &advance,
            &mut lines,
        );
    }
    lines
}

fn break_paragraph(
    paragraph: &str,
    limit: f64,
    advance: &impl Fn(char) -> f64,
    lines: &mut Vec<Line>,
) {
    let mut start = 0;
    let mut width = 0.0;
    let mut opportunity: Option<(usize, f64)> = None;
    let mut previous: Option<char> = None;
    for (position, character) in paragraph.char_indices() {
        if position > start && previous.is_some_and(|before| can_break_between(before, character)) {
            opportunity = Some((position, width));
        }
        let own_width = advance(character);
        if character != ' ' && width + own_width > limit && position > start {
            let (end, width_before) = opportunity.take().unwrap_or((position, width));
            lines.push(line(&paragraph[start..end], advance));
            start = end;
            width -= width_before;
        }
        width += own_width;
        previous = Some(character);
    }
    lines.push(line(&paragraph[start..], advance));
}

fn can_break_between(before: char, after: char) -> bool {
    let after_space = before == ' ' && after != ' ';
    let after_hyphen = matches!(before, '-' | '\u{2010}' | '\u{2013}') && after.is_alphabetic();
    after_space || after_hyphen || is_ideographic(before) || is_ideographic(after)
}

fn is_ideographic(character: char) -> bool {
    matches!(character, '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}')
}

fn line(text: &str, advance: &impl Fn(char) -> f64) -> Line {
    let text = text.trim_end_matches(' ');
    Line {
        text: text.to_owned(),
        width: text.chars().map(advance).sum(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn broken(text: &str, limit: f64) -> Vec<String> {
        break_lines(text, Some(limit), |_| 1.0)
            .into_iter()
            .map(|line| line.text)
            .collect()
    }

    #[test]
    fn breaks_at_spaces_and_hyphens() {
        assert_eq!(broken("one two three", 7.0), ["one two", "three"]);
        assert_eq!(broken("one two  three", 7.0), ["one two", "three"]);
        assert_eq!(broken("well-known fact", 6.0), ["well-", "known", "fact"]);
    }

    #[test]
    fn splits_words_that_are_too_long() {
        assert_eq!(broken("a abcdefgh", 4.0), ["a", "abcd", "efgh"]);
        assert_eq!(broken("abc", 0.5), ["a", "b", "c"]);
    }

    #[test]
    fn keeps_empty_lines() {
        assert_eq!(broken("a\n\nb\n", 9.0), ["a", "", "b", ""]);
    }

    #[test]
    fn unifies_line_ends_and_removes_control_characters() {
        assert_eq!(normalize_line_ends("a\r\nb\rc\td\u{7}"), "a\nb\nc d");
    }
}
