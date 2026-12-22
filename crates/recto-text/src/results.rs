use crate::search::{Likeness, SearchMatch, SearchState, SearchUpdate};
use recto_document::PagePoint;

const SAME_PLACE: f32 = 6.0;

#[derive(Debug, Clone)]
pub struct SearchResults {
    matches: Vec<SearchMatch>,
    first_page: usize,
    page_count: usize,
    pages_searched: usize,
    current: Option<usize>,
    state: SearchState,
}

type Place = (Likeness, usize, usize);

impl SearchResults {
    pub fn starting_at(first_page: usize, page_count: usize) -> Self {
        Self {
            matches: Vec::new(),
            first_page,
            page_count,
            pages_searched: 0,
            current: None,
            state: SearchState::Running,
        }
    }

    pub fn receive(&mut self, update: SearchUpdate) {
        self.pages_searched = update.pages_searched;
        self.state = update.state;
        let current = self.current().cloned();
        if let Some(page) = update.refreshed {
            self.matches
                .retain(|found| found.page != page || found.range.is_empty());
        }
        self.insert(update.matches);
        let is_moved = current
            .as_ref()
            .is_some_and(|current| Some(current.page) == update.refreshed);
        self.current = current.and_then(|current| {
            let same_place = is_moved.then(|| self.nearest_to(&current)).flatten();
            same_place.or_else(|| self.position_after(self.place_of(&current)))
        });
    }

    pub fn add_beside_text(&mut self, matches: Vec<SearchMatch>) {
        let current = self.current().map(|found| self.place_of(found));
        self.insert(matches);
        self.current = current.and_then(|current| self.position_after(current));
    }

    fn insert(&mut self, matches: Vec<SearchMatch>) {
        let known = self.matches.len();
        self.matches.extend(matches);
        let (first_page, page_count) = (self.first_page, self.page_count);
        let place = |found: &SearchMatch| place_after(first_page, page_count, found);
        if !self.matches[known.saturating_sub(1)..].is_sorted_by_key(place) {
            self.matches.sort_by_key(place);
        }
    }

    fn position_after(&self, place: Place) -> Option<usize> {
        let at = self
            .matches
            .partition_point(|found| self.place_of(found) < place);
        let last = self.matches.len().checked_sub(1)?;
        Some(at.min(last))
    }

    fn nearest_to(&self, former: &SearchMatch) -> Option<usize> {
        let middle = middle_of(former)?;
        let distance = |found: &SearchMatch| {
            let other = middle_of(found)?;
            let distance = (other.x - middle.x).hypot(other.y - middle.y);
            (distance < SAME_PLACE).then_some(distance)
        };
        self.on_page(former.page)
            .filter_map(|(index, found)| Some((index, distance(found)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    fn place_of(&self, found: &SearchMatch) -> Place {
        place_after(self.first_page, self.page_count, found)
    }

    pub fn matches(&self) -> &[SearchMatch] {
        &self.matches
    }

    pub fn on_page(&self, page: usize) -> impl Iterator<Item = (usize, &SearchMatch)> {
        let distance = distance_after(self.first_page, self.page_count, page);
        [Likeness::Exact, Likeness::Similar]
            .into_iter()
            .flat_map(move |likeness| {
                let edge = |distance: usize| {
                    let place = (likeness, distance, 0);
                    self.matches
                        .partition_point(|found| self.place_of(found) < place)
                };
                let range = edge(distance)..edge(distance + 1);
                range.clone().zip(&self.matches[range])
            })
    }

    pub fn state(&self) -> SearchState {
        self.state
    }

    pub fn pages_searched(&self) -> usize {
        self.pages_searched
    }

    pub fn current(&self) -> Option<&SearchMatch> {
        self.matches.get(self.current?)
    }

    pub fn position(&self) -> Option<usize> {
        self.current
    }

    pub fn select(&mut self, position: usize) {
        self.current = (position < self.matches.len()).then_some(position);
    }

    pub fn step(&mut self, by: isize) {
        let count = self.matches.len() as isize;
        if count > 0 {
            let next = match self.current {
                Some(current) => (current as isize).saturating_add(by).rem_euclid(count),
                None if by < 0 => count - 1,
                None => 0,
            };
            self.current = Some(next as usize);
        }
    }
}

fn middle_of(found: &SearchMatch) -> Option<PagePoint> {
    let area = found.areas.first()?.bounds();
    Some(PagePoint {
        x: (area.left + area.right) / 2.0,
        y: (area.top + area.bottom) / 2.0,
    })
}

fn distance_after(first_page: usize, page_count: usize, page: usize) -> usize {
    let count = page_count.max(1);
    (page + count - first_page % count) % count
}

fn place_after(first_page: usize, page_count: usize, found: &SearchMatch) -> Place {
    let distance = distance_after(first_page, page_count, found.page);
    (found.likeness(), distance, found.range.start)
}
