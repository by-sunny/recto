use crate::recognized::{MOST_ALTERNATIVES, RecognizedCharacter, RecognizedLine};
use recto_document::PagePoint;

const STEPS_PER_POINT: f32 = 50.0;
const NO_DOUBT: u8 = 255;

pub fn pack_lines(lines: &[RecognizedLine]) -> Vec<u8> {
    let mut bytes = Vec::new();
    put_number(&mut bytes, lines.len() as u32);
    for line in lines {
        let placed = [
            line.origin.x,
            line.origin.y,
            line.direction.0,
            line.direction.1,
            line.size,
        ];
        for value in placed {
            bytes.extend(value.to_le_bytes());
        }
        put_number(&mut bytes, line.characters.len() as u32);
        let mut before = 0;
        for character in &line.characters {
            let start = (character.start * STEPS_PER_POINT).round() as i32;
            let end = (character.end * STEPS_PER_POINT).round() as i32;
            put_number(&mut bytes, character.value as u32);
            put_signed(&mut bytes, start.wrapping_sub(before));
            put_signed(&mut bytes, end.wrapping_sub(start));
            before = end;
            let certainty = (character.certainty.clamp(0.0, 1.0) * 254.0).round() as u8;
            let has_alternatives = character.alternatives != [None; MOST_ALTERNATIVES];
            if certainty == NO_DOUBT - 1 && !has_alternatives {
                bytes.push(NO_DOUBT);
                continue;
            }
            bytes.push(certainty);
            for alternative in character.alternatives {
                put_number(&mut bytes, alternative.map_or(0, |value| value as u32));
            }
        }
    }
    bytes.shrink_to_fit();
    bytes
}

pub fn unpack_lines(bytes: &[u8]) -> Option<Vec<RecognizedLine>> {
    let mut cursor = Cursor { rest: bytes };
    let count = cursor.number()?;
    let mut lines = Vec::new();
    for _ in 0..count {
        let [x, y, across, down, size] = [
            cursor.float()?,
            cursor.float()?,
            cursor.float()?,
            cursor.float()?,
            cursor.float()?,
        ];
        let letters = cursor.number()?;
        let mut characters = Vec::new();
        let mut before = 0_i32;
        for _ in 0..letters {
            let value = char::from_u32(cursor.number()?)?;
            let start = before.wrapping_add(cursor.signed()?);
            let end = start.wrapping_add(cursor.signed()?);
            before = end;
            let mut character = RecognizedCharacter {
                value,
                start: start as f32 / STEPS_PER_POINT,
                end: end as f32 / STEPS_PER_POINT,
                certainty: 1.0,
                alternatives: [None; MOST_ALTERNATIVES],
            };
            let certainty = cursor.byte()?;
            if certainty != NO_DOUBT {
                character.certainty = f32::from(certainty) / 254.0;
                for alternative in &mut character.alternatives {
                    *alternative = match cursor.number()? {
                        0 => None,
                        code => Some(char::from_u32(code)?),
                    };
                }
            }
            characters.push(character);
        }
        lines.push(RecognizedLine {
            origin: PagePoint { x, y },
            direction: (across, down),
            size,
            characters,
        });
    }
    cursor.rest.is_empty().then_some(lines)
}

fn put_number(bytes: &mut Vec<u8>, mut number: u32) {
    while number >= 0x80 {
        bytes.push(number as u8 | 0x80);
        number >>= 7;
    }
    bytes.push(number as u8);
}

fn put_signed(bytes: &mut Vec<u8>, number: i32) {
    put_number(bytes, ((number << 1) ^ (number >> 31)) as u32);
}

struct Cursor<'c> {
    rest: &'c [u8],
}

impl Cursor<'_> {
    fn byte(&mut self) -> Option<u8> {
        let (&first, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(first)
    }

    fn number(&mut self) -> Option<u32> {
        let mut number = 0_u32;
        for shift in (0..35).step_by(7) {
            let byte = self.byte()?;
            number |= u32::from(byte & 0x7F).checked_shl(shift)?;
            if byte < 0x80 {
                return Some(number);
            }
        }
        None
    }

    fn signed(&mut self) -> Option<i32> {
        let number = self.number()?;
        Some((number >> 1) as i32 ^ -((number & 1) as i32))
    }

    fn float(&mut self) -> Option<f32> {
        let (bytes, rest) = self.rest.split_first_chunk::<4>()?;
        self.rest = rest;
        Some(f32::from_le_bytes(*bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> RecognizedLine {
        let characters = text.chars().enumerate().map(|(index, value)| {
            let is_sure = index % 2 == 0;
            RecognizedCharacter {
                value,
                start: index as f32 * 6.0,
                end: index as f32 * 6.0 + 5.5,
                certainty: if is_sure { 1.0 } else { 0.5 },
                alternatives: [(!is_sure).then_some('ß'), None],
            }
        });
        RecognizedLine {
            origin: PagePoint { x: 50.5, y: -7.25 },
            direction: (0.6, -0.8),
            size: 12.0,
            characters: characters.collect(),
        }
    }

    #[test]
    fn lines_come_back_and_take_little_room() {
        let lines = vec![line("Größe 中 ≈ 5"), line(""), line("x")];
        let bytes = pack_lines(&lines);
        assert_eq!(unpack_lines(&bytes), Some(lines));
        assert!(bytes.len() < 160, "{}", bytes.len());
        assert_eq!(unpack_lines(&pack_lines(&[])), Some(Vec::new()));
        for length in 0..bytes.len() {
            assert_eq!(unpack_lines(&bytes[..length]), None, "{length}");
        }
    }

    #[test]
    fn nonsense_is_refused() {
        assert_eq!(unpack_lines(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]), None);
        assert_eq!(unpack_lines(&[0xFF; 40]), None);
        assert_eq!(unpack_lines(&[0, 0]), None);
    }
}
