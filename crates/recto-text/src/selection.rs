use crate::area::TextQuad;
use crate::cache::TextLayers;
use crate::layer::{LineBreaks, TextLayer};
use recto_document::PagePoint;
use std::ops::{Range, RangeInclusive};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

const PAGES_WORTH_SPLITTING: usize = 16;
const MOST_THREADS: usize = 4;
const END_OF_PAGE: usize = usize::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TextPosition {
    pub page: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionUnit {
    #[default]
    Character,
    Word,
    Line,
    Paragraph,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    unit: SelectionUnit,
    anchor: Range<TextPosition>,
    focus: Range<TextPosition>,
}

impl Selection {
    pub fn begin(layer: &TextLayer, page: usize, point: PagePoint, unit: SelectionUnit) -> Self {
        let anchor = unit_at(layer, page, point, unit, None);
        Self {
            unit,
            focus: anchor.clone(),
            anchor,
        }
    }

    pub fn extend_to(&mut self, layer: &TextLayer, page: usize, point: PagePoint) {
        let direction = (page == self.anchor.start.page)
            .then(|| layer.frame_at(self.anchor.start.offset))
            .flatten();
        self.focus = unit_at(layer, page, point, self.unit, direction);
    }

    pub fn follow(&mut self, page: usize, before: &TextLayer, after: &TextLayer) {
        let (start, end) = (self.start(), self.end());
        let place_of = |character: usize| {
            let place = before.middle_of(character)?;
            Some(after.nearest(place, None).0)
        };
        let is_everything = end.offset == END_OF_PAGE;
        let moved = |position: TextPosition| {
            let offset = position.offset;
            let is_last = position == end && start != end;
            let offset = match offset {
                _ if position.page != page || offset > before.len() => offset,
                0 if is_last || is_everything || before.is_empty() => 0,
                _ if is_last => place_of(offset - 1).map_or(offset, |found| found + 1),
                _ if offset == before.len() => after.len(),
                _ => place_of(offset).unwrap_or(offset),
            };
            TextPosition { offset, ..position }
        };
        for part in [&mut self.anchor, &mut self.focus] {
            *part = moved(part.start)..moved(part.end);
        }
    }

    pub fn of_range(page: usize, range: Range<usize>) -> Self {
        let start = TextPosition {
            page,
            offset: range.start,
        };
        let end = TextPosition {
            page,
            offset: range.end.max(range.start),
        };
        Self {
            unit: SelectionUnit::Character,
            anchor: start..start,
            focus: end..end,
        }
    }

    pub fn whole_document(page_count: usize) -> Self {
        let start = TextPosition::default();
        let end = TextPosition {
            page: page_count.saturating_sub(1),
            offset: END_OF_PAGE,
        };
        Self {
            unit: SelectionUnit::Character,
            anchor: start..start,
            focus: end..end,
        }
    }

    pub fn start(&self) -> TextPosition {
        self.anchor.start.min(self.focus.start)
    }

    pub fn end(&self) -> TextPosition {
        self.anchor.end.max(self.focus.end)
    }

    pub fn is_empty(&self) -> bool {
        self.start() == self.end()
    }

    pub fn pages(&self) -> RangeInclusive<usize> {
        self.start().page..=self.end().page
    }

    pub fn range_on(&self, page: usize, layer: &TextLayer) -> Range<usize> {
        let (start, end) = (self.start(), self.end());
        if !self.pages().contains(&page) {
            return 0..0;
        }
        let first = if page == start.page { start.offset } else { 0 };
        let last = if page == end.page {
            end.offset
        } else {
            layer.len()
        };
        let last = last.min(layer.len());
        first.min(last)..last
    }

    pub fn areas_on(&self, page: usize, layer: &TextLayer) -> Vec<TextQuad> {
        layer.areas(self.range_on(page, layer))
    }

    pub fn text(&self, layers: &TextLayers, line_breaks: LineBreaks) -> String {
        let last_page = self.end().page.min(layers.page_count().saturating_sub(1));
        let pages = self.start().page..last_page + 1;
        let mut texts = self.page_texts(layers, line_breaks, pages);
        let mut text = String::with_capacity(texts.iter().map(|page| page.len() + 1).sum());
        for page in texts.drain(..) {
            append_page(&mut text, &page);
        }
        text
    }

    fn page_texts(
        &self,
        layers: &TextLayers,
        line_breaks: LineBreaks,
        pages: Range<usize>,
    ) -> Vec<String> {
        let texts = Mutex::new(vec![String::new(); pages.len()]);
        let next = AtomicUsize::new(pages.start);
        let work = || {
            let mut reader = layers.reader();
            loop {
                let page = next.fetch_add(1, Ordering::Relaxed);
                if page >= pages.end {
                    return;
                }
                if let Some(layer) = reader.get(page) {
                    let text = layer.text_in(self.range_on(page, &layer), line_breaks);
                    texts.lock().unwrap_or_else(PoisonError::into_inner)[page - pages.start] = text;
                }
            }
        };
        let helpers = if pages.len() < PAGES_WORTH_SPLITTING {
            0
        } else {
            thread::available_parallelism()
                .map_or(1, |count| count.get())
                .min(MOST_THREADS)
                - 1
        };
        thread::scope(|scope| {
            for _ in 0..helpers {
                let _ = thread::Builder::new().spawn_scoped(scope, work);
            }
            work();
        });
        texts.into_inner().unwrap_or_else(PoisonError::into_inner)
    }
}

fn append_page(text: &mut String, page: &str) {
    if page.is_empty() {
        return;
    }
    let mut ending = text.chars().rev();
    let (last, before) = (ending.next(), ending.next());
    let continues = page.starts_with(char::is_lowercase);
    match last {
        None => {}
        Some('-') if continues && before.is_some_and(char::is_alphabetic) => {
            text.pop();
        }
        Some(_) if continues => text.push(' '),
        Some(_) => text.push('\n'),
    }
    text.push_str(page);
}

fn unit_at(
    layer: &TextLayer,
    page: usize,
    point: PagePoint,
    unit: SelectionUnit,
    direction: Option<u16>,
) -> Range<TextPosition> {
    let (character, position) = layer.nearest(point, direction);
    let range = match unit {
        SelectionUnit::Character => position..position,
        SelectionUnit::Word => layer.word_around(character),
        SelectionUnit::Line => layer.line_around(character),
        SelectionUnit::Paragraph => layer.paragraph_around(character),
    };
    let at = |offset: usize| TextPosition { page, offset };
    at(range.start)..at(range.end)
}
