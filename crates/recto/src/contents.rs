use crate::motion::{Beat, Spring};
use recto_document::{OutlineItem, Target};
use std::collections::HashSet;
use std::ops::Range;

pub const ROW_HEIGHT: f32 = 28.0;
const UNROLL_RESPONSE: f32 = 0.34;
const MOST_ROWS: usize = 50_000;
const LONGEST_TITLE: usize = 300;

pub type SectionPath = Vec<u32>;

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Start {
    pub page: usize,
    pub down: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub path: SectionPath,
    pub title: String,
    pub depth: usize,
    pub start: Option<Start>,
    pub has_children: bool,
    pub is_open: bool,
}

#[derive(Debug)]
struct Unrolling {
    rows: Range<usize>,
    share: Spring,
}

#[derive(Debug, Default)]
pub struct Contents {
    rows: Vec<Section>,
    open: HashSet<SectionPath>,
    unrolling: Option<Unrolling>,
}

fn start_of(item: &OutlineItem) -> Option<Start> {
    match &item.target {
        Some(Target::Page(destination)) => Some(Start {
            page: destination.page,
            down: destination.position.map_or(0.0, |at| at.y.max(0.0)),
        }),
        Some(Target::FirstPage) => Some(Start { page: 0, down: 0.0 }),
        _ => None,
    }
}

pub fn item_at<'a>(items: &'a [OutlineItem], path: &[u32]) -> Option<&'a OutlineItem> {
    let (first, rest) = path.split_first()?;
    let item = items.get(*first as usize)?;
    if rest.is_empty() {
        Some(item)
    } else {
        item_at(&item.children, rest)
    }
}

impl Contents {
    pub fn of(items: &[OutlineItem]) -> Self {
        let mut contents = Self::default();
        note_open(items, &mut Vec::new(), &mut contents.open);
        if items.len() == 1 {
            contents.open.insert(vec![0]);
        }
        contents.rebuild(items);
        contents
    }

    fn rebuild(&mut self, items: &[OutlineItem]) {
        self.rows.clear();
        list(items, &mut Vec::new(), &self.open, &mut self.rows);
    }

    pub fn rows(&self) -> &[Section] {
        &self.rows
    }

    pub fn toggle(&mut self, row: usize, items: &[OutlineItem]) {
        self.finish(items);
        let Some(section) = self.rows.get(row).filter(|section| section.has_children) else {
            return;
        };
        let (path, depth, opens) = (section.path.clone(), section.depth, !section.is_open);
        let mut share = Spring::share(if opens { 0.0 } else { 1.0 }, UNROLL_RESPONSE);
        share.aim(if opens { 1.0 } else { 0.0 });
        if opens {
            self.open.insert(path);
            self.rebuild(items);
        } else {
            self.open.remove(&path);
            self.rows[row].is_open = false;
        }
        let count = self.rows[row + 1..]
            .iter()
            .take_while(|section| section.depth > depth)
            .count();
        self.unrolling = Some(Unrolling {
            rows: row + 1..row + 1 + count,
            share,
        });
    }

    pub fn finish(&mut self, items: &[OutlineItem]) {
        if self.unrolling.take().is_some() {
            self.rebuild(items);
        }
    }

    pub fn advance(&mut self, beat: Beat, items: &[OutlineItem]) -> bool {
        let Some(unrolling) = &mut self.unrolling else {
            return false;
        };
        unrolling.share.advance(beat);
        if !unrolling.share.is_moving() {
            self.finish(items);
        }
        true
    }

    fn folded_height(&self) -> (Range<usize>, f32) {
        self.unrolling.as_ref().map_or((0..0, 0.0), |unrolling| {
            let height = unrolling.rows.len() as f32 * ROW_HEIGHT;
            let hidden = height * (1.0 - unrolling.share.value());
            (unrolling.rows.clone(), hidden)
        })
    }

    pub fn height(&self) -> f32 {
        self.rows.len() as f32 * ROW_HEIGHT - self.folded_height().1
    }

    pub fn place(&self, row: usize) -> (f32, f32) {
        let (moving, hidden) = self.folded_height();
        let natural = row as f32 * ROW_HEIGHT;
        if row >= moving.end {
            return (natural - hidden, 1.0);
        }
        if row < moving.start {
            return (natural, 1.0);
        }
        let share = self
            .unrolling
            .as_ref()
            .map_or(1.0, |unrolling| unrolling.share.value());
        let start = moving.start as f32 * ROW_HEIGHT;
        (start + (natural - start) * share, share)
    }

    pub fn openness(&self, row: usize) -> f32 {
        match &self.unrolling {
            Some(unrolling) if unrolling.rows.start == row + 1 => unrolling.share.value(),
            _ => self
                .rows
                .get(row)
                .map_or(0.0, |section| f32::from(u8::from(section.is_open))),
        }
    }

    pub fn between(&self, from: f32, to: f32) -> Range<usize> {
        let first = (from / ROW_HEIGHT).floor().max(0.0) as usize;
        let hidden = self.folded_height().1;
        let last = ((to + hidden) / ROW_HEIGHT).ceil().max(0.0) as usize;
        let last = last.min(self.rows.len());
        first.min(last)..last
    }

    pub fn row_for(&self, place: Start) -> Option<usize> {
        let starts = || {
            let rows = self.rows.iter().enumerate();
            rows.filter_map(|(row, section)| Some((row, section.start?)))
        };
        let mut best: Option<(usize, Start)> = None;
        for (row, start) in starts().filter(|(_, start)| *start <= place) {
            if best.is_none_or(|(_, found)| start >= found) {
                best = Some((row, start));
            }
        }
        best.or_else(|| starts().find(|(_, start)| start.page == place.page))
            .map(|(row, _)| row)
    }
}

fn note_open(items: &[OutlineItem], path: &mut SectionPath, open: &mut HashSet<SectionPath>) {
    for (index, item) in items.iter().enumerate() {
        if open.len() >= MOST_ROWS {
            return;
        }
        path.push(index as u32);
        if item.initially_open && !item.children.is_empty() {
            open.insert(path.clone());
        }
        note_open(&item.children, path, open);
        path.pop();
    }
}

fn list(
    items: &[OutlineItem],
    path: &mut SectionPath,
    open: &HashSet<SectionPath>,
    rows: &mut Vec<Section>,
) {
    for (index, item) in items.iter().enumerate() {
        if rows.len() >= MOST_ROWS {
            return;
        }
        path.push(index as u32);
        let is_open = open.contains(path);
        rows.push(Section {
            path: path.clone(),
            title: item.title.chars().take(LONGEST_TITLE).collect(),
            depth: path.len() - 1,
            start: start_of(item),
            has_children: !item.children.is_empty(),
            is_open,
        });
        if is_open {
            list(&item.children, path, open, rows);
        }
        path.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_document::{Destination, PagePoint};

    fn item(title: &str, page: usize, children: Vec<OutlineItem>) -> OutlineItem {
        OutlineItem {
            title: title.to_owned(),
            target: Some(Target::Page(Destination {
                page,
                position: None,
                zoom: None,
            })),
            initially_open: false,
            children,
        }
    }

    fn book() -> Vec<OutlineItem> {
        vec![
            item(
                "One",
                0,
                vec![item("1.1", 2, Vec::new()), item("1.2", 4, Vec::new())],
            ),
            item("Two", 9, Vec::new()),
        ]
    }

    fn titles(contents: &Contents) -> Vec<&str> {
        contents
            .rows()
            .iter()
            .map(|row| row.title.as_str())
            .collect()
    }

    #[test]
    fn unrolls_and_rolls_up() {
        let items = book();
        let mut contents = Contents::of(&items);
        assert_eq!(titles(&contents), ["One", "Two"]);
        contents.toggle(0, &items);
        assert_eq!(titles(&contents), ["One", "1.1", "1.2", "Two"]);
        assert_eq!(contents.place(3), (ROW_HEIGHT, 1.0));
        assert_eq!(contents.height(), ROW_HEIGHT * 2.0);
        let beat = Beat {
            seconds: 1.0 / 60.0,
            instant: false,
        };
        while contents.advance(beat, &items) {}
        assert_eq!(contents.place(3), (ROW_HEIGHT * 3.0, 1.0));
        contents.toggle(0, &items);
        assert_eq!(titles(&contents), ["One", "1.1", "1.2", "Two"]);
        while contents.advance(beat, &items) {}
        assert_eq!(titles(&contents), ["One", "Two"]);
    }

    #[test]
    fn knows_the_section_of_a_page() {
        let items = book();
        let mut contents = Contents::of(&items);
        let top_of = |page| Start { page, down: 0.0 };
        assert_eq!(contents.row_for(top_of(4)), Some(0));
        contents.toggle(0, &items);
        assert_eq!(contents.row_for(top_of(4)), Some(2));
        assert_eq!(contents.row_for(top_of(3)), Some(1));
        assert_eq!(contents.row_for(top_of(100)), Some(3));
    }

    #[test]
    fn knows_the_section_of_a_line() {
        let mut items = Vec::new();
        for (title, page, y) in [("A", 1, 300.0), ("B", 1, 500.0), ("C", 2, 80.0)] {
            let mut section = item(title, page, Vec::new());
            if let Some(Target::Page(destination)) = &mut section.target {
                destination.position = Some(PagePoint { x: 0.0, y });
            }
            items.push(section);
        }
        let contents = Contents::of(&items);
        let row = |page, down| contents.row_for(Start { page, down });
        assert_eq!(row(0, 900.0), None);
        assert_eq!(row(1, 100.0), Some(0));
        assert_eq!(row(1, 499.0), Some(0));
        assert_eq!(row(1, 501.0), Some(1));
        assert_eq!(row(1, f32::INFINITY), Some(1));
        assert_eq!(row(2, 10.0), Some(1));
        assert_eq!(row(2, 80.0), Some(2));
        assert_eq!(row(7, 0.0), Some(2));
    }
}
