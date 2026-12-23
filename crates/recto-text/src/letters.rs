use crate::area::Tilt;
use crate::glyphs::{Glyph, GlyphText, PageGlyphs, Run};
use crate::unread::Unread;
use recto_document::PageRect;

const FORM: u8 = 1;
const BYTES_PER_GLYPH: usize = 21;
const MIRRORED: u8 = 1;
const INVISIBLE: u8 = 2;
const RECOGNIZED: u8 = 4;
const VERTICAL: u8 = 8;
const SYNTHETIC_SIZE: u8 = 16;
const SMALLEST_SIZE: f32 = 0.005;

pub(crate) fn pack_letters(page: &PageGlyphs) -> Vec<u8> {
    let mut packed = Packer(Vec::with_capacity(
        64 + page.glyphs.len() * BYTES_PER_GLYPH + page.runs.len() * 48,
    ));
    packed.byte(FORM);
    packed.byte(page.complete.into());
    packed.number(page.runs.len());
    for run in &page.runs {
        packed.floats([
            run.direction.0,
            run.direction.1,
            run.size,
            run.ascent,
            run.descent,
            run.tilt.slope,
            run.tilt.pivot,
        ]);
        packed.word(run.font);
        let marks = [
            (run.mirrored, MIRRORED),
            (run.invisible, INVISIBLE),
            (run.recognized, RECOGNIZED),
            (run.vertical, VERTICAL),
            (run.synthetic_size, SYNTHETIC_SIZE),
        ];
        packed.byte(
            marks
                .iter()
                .filter(|(is_set, _)| *is_set)
                .fold(0, |sum, (_, mark)| sum | mark),
        );
    }
    packed.number(page.strings.len());
    for text in &page.strings {
        packed.number(text.len());
        packed.0.extend_from_slice(text.as_bytes());
    }
    packed.number(page.glyphs.len());
    for glyph in &page.glyphs {
        packed.floats([glyph.x, glyph.y, glyph.advance]);
        packed.word(glyph.run);
        let (kind, value) = match glyph.text {
            GlyphText::Removed => (0, 0),
            GlyphText::Continuation => (1, 0),
            GlyphText::Character(character) => (2, u32::from(character)),
            GlyphText::Several(index) => (3, index),
            GlyphText::UnknownCode(code) => (4, code),
        };
        packed.byte(kind);
        packed.word(value);
    }
    packed.byte(page.unread.is_some().into());
    if let Some(unread) = &page.unread {
        packed.number(unread.areas.len());
        for area in &unread.areas {
            packed.floats([area.left, area.top, area.right, area.bottom]);
        }
        packed.number(unread.pictures.len());
        for picture in &unread.pictures {
            packed.0.extend_from_slice(&picture.to_le_bytes());
        }
        packed.floats([unread.share_of_page]);
        packed.number(unread.letters_beside);
        packed.byte(unread.has_unknown_letters.into());
    }
    packed.0
}

pub(crate) fn unpack_letters(packed: &[u8]) -> Option<PageGlyphs> {
    let mut rest = Unpacker(packed);
    if rest.byte()? != FORM {
        return None;
    }
    let complete = rest.flag()?;
    let runs = rest.list(33, |rest| {
        let [across, down, size, ascent, descent, slope, pivot] = rest.floats()?;
        let font = rest.word()?;
        let marks = rest.byte()?;
        let is_possible = size.is_finite() && size >= SMALLEST_SIZE;
        is_possible.then_some(Run {
            direction: (across, down),
            mirrored: marks & MIRRORED != 0,
            size,
            ascent,
            descent,
            invisible: marks & INVISIBLE != 0,
            recognized: marks & RECOGNIZED != 0,
            tilt: Tilt { slope, pivot },
            font,
            vertical: marks & VERTICAL != 0,
            synthetic_size: marks & SYNTHETIC_SIZE != 0,
        })
    })?;
    let strings = rest.list(4, |rest| {
        let length = rest.number()?;
        std::str::from_utf8(rest.take(length)?).ok().map(Box::from)
    })?;
    let glyphs = rest.list(BYTES_PER_GLYPH, |rest| {
        let [x, y, advance] = rest.floats()?;
        let run = rest.word()?;
        let (kind, value) = (rest.byte()?, rest.word()?);
        let text = match kind {
            0 => GlyphText::Removed,
            1 => GlyphText::Continuation,
            2 => GlyphText::Character(char::from_u32(value)?),
            3 if (value as usize) < strings.len() => GlyphText::Several(value),
            4 => GlyphText::UnknownCode(value),
            _ => return None,
        };
        ((run as usize) < runs.len()).then_some(Glyph {
            x,
            y,
            advance,
            run,
            text,
        })
    })?;
    let unread = if rest.flag()? {
        Some(Unread {
            areas: rest.list(16, |rest| {
                let [left, top, right, bottom] = rest.floats()?;
                Some(PageRect {
                    left,
                    top,
                    right,
                    bottom,
                })
            })?,
            pictures: rest.list(8, |rest| {
                Some(u64::from_le_bytes(*rest.take(8)?.first_chunk()?))
            })?,
            share_of_page: rest.floats::<1>()?[0],
            letters_beside: rest.number()?,
            has_unknown_letters: rest.flag()?,
        })
    } else {
        None
    };
    rest.0.is_empty().then_some(PageGlyphs {
        glyphs,
        runs,
        strings,
        complete,
        unread,
        recognized: None,
    })
}

struct Packer(Vec<u8>);

impl Packer {
    fn byte(&mut self, value: u8) {
        self.0.push(value);
    }

    fn word(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn number(&mut self, value: usize) {
        self.word(u32::try_from(value).unwrap_or(u32::MAX));
    }

    fn floats<const N: usize>(&mut self, values: [f32; N]) {
        for value in values {
            self.0.extend_from_slice(&value.to_le_bytes());
        }
    }
}

struct Unpacker<'a>(&'a [u8]);

impl<'a> Unpacker<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn flag(&mut self) -> Option<bool> {
        self.byte().map(|value| value != 0)
    }

    fn word(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(*self.take(4)?.first_chunk()?))
    }

    fn number(&mut self) -> Option<usize> {
        usize::try_from(self.word()?).ok()
    }

    fn floats<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut values = [0.0; N];
        for value in &mut values {
            *value = f32::from_le_bytes(*self.take(4)?.first_chunk()?);
        }
        Some(values)
    }

    fn list<T>(
        &mut self,
        least_bytes: usize,
        mut read: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Vec<T>> {
        let count = self.number()?;
        if count.checked_mul(least_bytes)? > self.0.len() {
            return None;
        }
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            items.push(read(self)?);
        }
        Some(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::PageReader;
    use crate::cache::support::{EMBEDDED, SERIF, document, put, raw};

    fn sample() -> PageGlyphs {
        let text = put(SERIF, 10.0, 50.0, 100.0, "Fluid office, 12 \u{FB01}");
        let coded = raw(EMBEDDED, 12.0, 50.0, 140.0, "<00010002000300040005> Tj");
        let document = document(vec![(text + &coded).into()]);
        let mut page = PageReader::new(&document).collect(0).unwrap();
        page.strings.push("ffi".into());
        page.unread = Some(Unread {
            areas: vec![PageRect {
                left: 1.0,
                top: 2.0,
                right: 3.0,
                bottom: 4.0,
            }],
            pictures: vec![7, u64::MAX],
            share_of_page: 0.25,
            letters_beside: 9,
            has_unknown_letters: true,
        });
        page
    }

    #[test]
    fn letters_survive_the_trip() {
        let page = sample();
        assert!(page.glyphs.len() > 15 && page.complete);
        let packed = pack_letters(&page);
        let restored = unpack_letters(&packed).unwrap();
        assert_eq!(format!("{page:?}"), format!("{restored:?}"));
        let empty = pack_letters(&PageGlyphs::default());
        assert!(!unpack_letters(&empty).unwrap().complete);
    }

    #[test]
    fn damaged_letters_are_refused_or_harmless() {
        let packed = pack_letters(&sample());
        for length in 0..packed.len() {
            assert!(unpack_letters(&packed[..length]).is_none(), "{length}");
        }
        for at in 0..packed.len() {
            let mut damaged = packed.clone();
            damaged[at] ^= 0xFF;
            if let Some(page) = unpack_letters(&damaged) {
                crate::build::build_layer(&page);
            }
        }
    }
}
