use std::ops::RangeInclusive;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Pages {
    #[default]
    All,
    Current,
    Ranges(PageRanges),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageRanges(Vec<Span>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    first: usize,
    last: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RangeError {
    #[error("no page is named")]
    Empty,
    #[error("the pages are not written like 1-5, 8")]
    Unreadable,
    #[error("the document ends with page {page_count}")]
    BeyondEnd { page_count: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Number(usize),
    Dash,
    Separator,
}

impl Pages {
    pub(crate) fn resolve(&self, page_count: usize, current: usize) -> Vec<usize> {
        match self {
            Self::All => (0..page_count).collect(),
            Self::Current => (current < page_count)
                .then_some(current)
                .into_iter()
                .collect(),
            Self::Ranges(ranges) => ranges.iter().filter(|page| *page < page_count).collect(),
        }
    }
}

impl PageRanges {
    pub fn parse(text: &str, page_count: usize) -> Result<Self, RangeError> {
        let tokens = tokens_of(text)?;
        let mut spans = Vec::new();
        for item in tokens.split(|token| *token == Token::Separator) {
            read_item(item, page_count, &mut spans)?;
        }
        if spans.is_empty() {
            Err(RangeError::Empty)
        } else {
            Ok(Self(spans))
        }
    }

    pub fn from_indices(ranges: impl IntoIterator<Item = RangeInclusive<usize>>) -> Self {
        Self(
            ranges
                .into_iter()
                .map(|range| Span {
                    first: *range.start(),
                    last: *range.end(),
                })
                .collect(),
        )
    }

    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().flat_map(|span| {
            let (low, high) = (span.first.min(span.last), span.first.max(span.last));
            let backwards = span.first > span.last;
            (low..=high).map(move |page| if backwards { high - (page - low) } else { page })
        })
    }
}

fn read_item(
    mut item: &[Token],
    page_count: usize,
    spans: &mut Vec<Span>,
) -> Result<(), RangeError> {
    let index = |number: usize| match number {
        0 => Err(RangeError::Unreadable),
        number if number > page_count => Err(RangeError::BeyondEnd { page_count }),
        number => Ok(number - 1),
    };
    while !item.is_empty() {
        let (first, last, rest) = match item {
            [
                Token::Number(first),
                Token::Dash,
                Token::Number(last),
                rest @ ..,
            ] => (index(*first)?, index(*last)?, rest),
            [Token::Number(first), Token::Dash] => {
                (index(*first)?, page_count.saturating_sub(1), &[][..])
            }
            [Token::Dash, Token::Number(last), rest @ ..] => (0, index(*last)?, rest),
            [Token::Number(page), rest @ ..] => (index(*page)?, index(*page)?, rest),
            _ => return Err(RangeError::Unreadable),
        };
        if rest.first() == Some(&Token::Dash) {
            return Err(RangeError::Unreadable);
        }
        spans.push(Span { first, last });
        item = rest;
    }
    Ok(())
}

fn tokens_of(text: &str) -> Result<Vec<Token>, RangeError> {
    let mut tokens = Vec::new();
    let mut number: Option<usize> = None;
    for character in text.chars() {
        if let Some(digit) = character.to_digit(10) {
            let grown = number
                .unwrap_or(0)
                .saturating_mul(10)
                .saturating_add(digit as usize);
            number = Some(grown);
            continue;
        }
        tokens.extend(number.take().map(Token::Number));
        match character {
            ',' | ';' | '\u{060C}' | '\u{3001}' | '\u{FF0C}' => tokens.push(Token::Separator),
            '-' | '\u{2010}'..='\u{2015}' | '\u{2212}' => tokens.push(Token::Dash),
            space if space.is_whitespace() => {}
            _ => return Err(RangeError::Unreadable),
        }
    }
    tokens.extend(number.map(Token::Number));
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str, page_count: usize) -> Vec<usize> {
        PageRanges::parse(text, page_count)
            .unwrap()
            .iter()
            .map(|page| page + 1)
            .collect()
    }

    #[test]
    fn reads_what_people_type() {
        assert_eq!(shown("1-5, 8", 10), [1, 2, 3, 4, 5, 8]);
        assert_eq!(shown(" 2 – 4 ;7,", 10), [2, 3, 4, 7]);
        assert_eq!(shown("8-", 10), [8, 9, 10]);
        assert_eq!(shown("-3", 10), [1, 2, 3]);
        assert_eq!(shown("1 3 5-6", 10), [1, 3, 5, 6]);
        assert_eq!(shown("10", 10), [10]);
    }

    #[test]
    fn keeps_the_typed_order() {
        assert_eq!(shown("8, 1-3", 10), [8, 1, 2, 3]);
        assert_eq!(shown("5-2", 10), [5, 4, 3, 2]);
        assert_eq!(shown("4,4", 10), [4, 4]);
    }

    #[test]
    fn explains_what_is_wrong() {
        let parse = |text| PageRanges::parse(text, 10);
        assert_eq!(parse(""), Err(RangeError::Empty));
        assert_eq!(parse(" , "), Err(RangeError::Empty));
        for text in [
            "a", "1-2-3", "-", "0", "1--2", "1.5", "--", "3-0", "- 2 - 4",
        ] {
            assert_eq!(parse(text), Err(RangeError::Unreadable), "{text}");
        }
        for text in ["11", "2-11", "-99999999999999999999999999"] {
            assert_eq!(
                parse(text),
                Err(RangeError::BeyondEnd { page_count: 10 }),
                "{text}"
            );
        }
    }

    #[test]
    fn a_long_list_does_not_end_the_program() {
        let text = "1 ".repeat(200_000);
        assert_eq!(PageRanges::parse(&text, 1).unwrap().iter().count(), 200_000);
    }

    #[test]
    fn chooses_only_existing_pages() {
        assert_eq!(Pages::All.resolve(3, 9), [0, 1, 2]);
        assert_eq!(Pages::Current.resolve(3, 2), [2]);
        assert!(Pages::Current.resolve(3, 3).is_empty());
        let ranges = PageRanges::from_indices([1..=5, 0..=0]);
        assert_eq!(Pages::Ranges(ranges).resolve(3, 0), [1, 2, 0]);
    }
}
