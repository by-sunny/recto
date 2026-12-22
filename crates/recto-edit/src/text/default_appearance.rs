use crate::drawing::{Color, Ink};
use recto_document::hayro_syntax::object::{FromBytes, Name, Number};

const LARGEST_SIZE: f64 = 1000.0;
const LONGEST_SOURCE: usize = 4096;
const LARGEST_OPERAND_COUNT: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DefaultAppearance {
    pub font: Option<Vec<u8>>,
    pub size: f64,
    pub ink: Ink,
}

impl Default for DefaultAppearance {
    fn default() -> Self {
        Self {
            font: None,
            size: 0.0,
            ink: Color::BLACK.into(),
        }
    }
}

impl DefaultAppearance {
    pub fn parse(source: &[u8]) -> Self {
        let mut appearance = Self::default();
        let mut font = None;
        let mut operands: Vec<f64> = Vec::new();
        for token in tokens(&source[..source.len().min(LONGEST_SOURCE)]) {
            if token.starts_with(b"/") {
                font = Name::from_bytes(token).map(|name| name.as_ref().to_vec());
                operands.clear();
            } else if let Some(number) = whole_number(token) {
                if operands.len() == LARGEST_OPERAND_COUNT {
                    operands.remove(0);
                }
                operands.push(number);
            } else {
                match token {
                    b"Tf" => {
                        appearance.font = font.take();
                        let size = operands.last().copied().unwrap_or_default().abs();
                        appearance.size = if size.is_finite() {
                            size.min(LARGEST_SIZE)
                        } else {
                            0.0
                        };
                    }
                    b"g" | b"rg" | b"k" => {
                        let count = match token {
                            b"g" => 1,
                            b"rg" => 3,
                            _ => 4,
                        };
                        let used = operands.len().checked_sub(count);
                        if let Some(ink) =
                            used.and_then(|start| Ink::from_components(&operands[start..]))
                        {
                            appearance.ink = ink;
                        }
                    }
                    _ => {}
                }
                operands.clear();
            }
        }
        appearance
    }
}

fn tokens(source: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = source;
    std::iter::from_fn(move || {
        let start = rest.iter().position(|byte| !is_separator(*byte))?;
        rest = &rest[start..];
        let end = rest
            .iter()
            .skip(1)
            .position(|byte| is_separator(*byte) || *byte == b'/')
            .map_or(rest.len(), |end| end + 1);
        let (token, after) = rest.split_at(end);
        rest = after;
        Some(token)
    })
}

fn is_separator(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b'\0' | b'[' | b']' | b'(' | b')' | b'<' | b'>')
}

fn whole_number(token: &[u8]) -> Option<f64> {
    let first = *token.first()?;
    if !(first.is_ascii_digit() || matches!(first, b'.' | b'-' | b'+')) {
        return None;
    }
    let number = Number::from_bytes(token)?.as_f64();
    number.is_finite().then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_font_size_and_colour_in_any_order() {
        let appearance = DefaultAppearance::parse(b"0 0 1 rg /Helv 12.5 Tf");
        assert_eq!(appearance.font.as_deref(), Some(&b"Helv"[..]));
        assert_eq!(appearance.size, 12.5);
        assert_eq!(appearance.ink.color, Color::new(0, 0, 255));
        let appearance = DefaultAppearance::parse(b"/He#6Cv 0 Tf 0.5 g");
        assert_eq!(appearance.font.as_deref(), Some(&b"Helv"[..]));
        assert_eq!(appearance.size, 0.0);
        assert_eq!(appearance.ink.color, Color::new(128, 128, 128));
        assert_eq!(
            DefaultAppearance::parse(b"0 1 1 0 k").ink.color,
            Color::new(255, 0, 0)
        );
    }

    #[test]
    fn ignores_everything_else() {
        for source in [
            &b""[..],
            b"Tf",
            b"rg g k",
            b"/ Tf",
            b"ET Q /F1 1e400 Tf",
            b"(a) <b> [1 2] TJ",
            b"\xFF\xFE\0\0",
        ] {
            let appearance = DefaultAppearance::parse(source);
            assert_eq!(appearance.ink.color, Color::BLACK);
            assert_eq!(appearance.size, 0.0);
        }
    }
}
