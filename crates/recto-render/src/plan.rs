use crate::glass::{Frost, Glass};
use crate::job::{Look, Sheet};
use crate::raster::Raster;
use crate::store::{Key, Shelf};
use recto_document::{PageRect, PageSize};
use std::collections::{HashMap, HashSet};

const WANT_LIMIT: usize = 1024;
const THUMBNAIL_EDGE_LIMIT: u32 = 1024;
const DEFAULT_THUMBNAIL_EDGE: u32 = 256;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageArea {
    pub page: usize,
    pub area: PageRect,
    pub scale: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub visible: Vec<PageArea>,
    pub upcoming: Vec<PageArea>,
    pub thumbnails: Vec<usize>,
    pub thumbnail_edge: u32,
    pub fills_idle_time: bool,
    pub glass: Glass,
}

impl Default for View {
    fn default() -> Self {
        Self {
            visible: Vec::new(),
            upcoming: Vec::new(),
            thumbnails: Vec::new(),
            thumbnail_edge: DEFAULT_THUMBNAIL_EDGE,
            fills_idle_time: true,
            glass: Glass::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Urgency {
    Preview,
    Visible,
    Glass,
    Upcoming,
    Thumbnail,
    Print,
    Spare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Want {
    pub key: Key,
    pub urgency: Urgency,
}

pub(crate) fn plan(
    view: &View,
    page_count: usize,
    size_of: impl Fn(usize) -> Option<PageSize>,
    look_of: impl Fn(usize) -> Look,
    budget: usize,
    previews_are_cheap: bool,
) -> Vec<Want> {
    let mut planner = Planner {
        size_of,
        look_of,
        frost: view.glass.frost(),
        thumbnail_edge: view.thumbnail_edge.clamp(1, THUMBNAIL_EDGE_LIMIT),
        budget,
        wants: Vec::new(),
        listed: HashSet::new(),
        bytes: HashMap::new(),
    };
    let visible_pages = || view.visible.iter().map(|area| area.page);
    let upcoming_pages = || view.upcoming.iter().map(|area| area.page);
    let center = visible_pages()
        .next()
        .or_else(|| view.thumbnails.first().copied());
    let everything = center
        .filter(|_| view.fills_idle_time)
        .into_iter()
        .flat_map(|center| outwards(center, page_count));

    if previews_are_cheap {
        planner.thumbnails(visible_pages(), Urgency::Preview);
    }
    planner.tiles(&view.visible, Urgency::Visible);
    planner.thumbnails(visible_pages(), Urgency::Visible);
    planner.glass(&view.glass.behind, Urgency::Glass);
    planner.thumbnails(upcoming_pages(), Urgency::Upcoming);
    planner.tiles(&view.upcoming, Urgency::Upcoming);
    planner.glass(&view.glass.upcoming, Urgency::Upcoming);
    planner.thumbnails(view.thumbnails.iter().copied(), Urgency::Thumbnail);
    planner.thumbnails(everything, Urgency::Spare);
    planner.wants
}

struct Planner<S, L> {
    size_of: S,
    look_of: L,
    frost: Frost,
    thumbnail_edge: u32,
    budget: usize,
    wants: Vec<Want>,
    listed: HashSet<Key>,
    bytes: HashMap<Shelf, usize>,
}

impl<S: Fn(usize) -> Option<PageSize>, L: Fn(usize) -> Look> Planner<S, L> {
    fn tiles(&mut self, areas: &[PageArea], urgency: Urgency) {
        self.areas(areas, urgency, Shelf::Tiles, None);
    }

    fn glass(&mut self, areas: &[PageArea], urgency: Urgency) {
        self.areas(areas, urgency, Shelf::Glass, Some(self.frost));
    }

    fn areas(&mut self, areas: &[PageArea], urgency: Urgency, shelf: Shelf, frost: Option<Frost>) {
        for wanted in areas {
            let Some(size) = (self.size_of)(wanted.page) else {
                continue;
            };
            let sheet = Sheet {
                raster: Raster::at_scale(size, wanted.scale),
                look: Look {
                    frost,
                    ..(self.look_of)(wanted.page)
                },
            };
            for region in sheet.tiles_touching(wanted.area, size) {
                let key = Key {
                    shelf,
                    page: wanted.page,
                    sheet,
                    region,
                };
                if self.wants.len() >= WANT_LIMIT || !self.add(key, urgency) {
                    return;
                }
            }
        }
    }

    fn thumbnails(&mut self, pages: impl Iterator<Item = usize>, urgency: Urgency) {
        for page in pages {
            let Some(size) = (self.size_of)(page) else {
                continue;
            };
            let raster = Raster::fitting(size, self.thumbnail_edge);
            let key = Key {
                shelf: Shelf::Thumbnails,
                page,
                sheet: Sheet {
                    raster,
                    look: (self.look_of)(page),
                },
                region: raster.whole(),
            };
            if !self.add(key, urgency) {
                return;
            }
        }
    }

    fn add(&mut self, key: Key, urgency: Urgency) -> bool {
        if self.listed.contains(&key) {
            return true;
        }
        let used = self.bytes.entry(key.shelf).or_default();
        let grown = *used + key.region.byte_count();
        let on_screen = urgency <= Urgency::Glass;
        if grown > key.shelf.share_of(self.budget) && !on_screen {
            return false;
        }
        *used = grown;
        self.listed.insert(key);
        self.wants.push(Want { key, urgency });
        true
    }
}

fn outwards(center: usize, count: usize) -> impl Iterator<Item = usize> {
    (0..count)
        .flat_map(move |distance| {
            let behind = (distance > 0)
                .then(|| center.checked_sub(distance))
                .flatten();
            [Some(center + distance), behind]
        })
        .flatten()
        .filter(move |page| *page < count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::Edition;

    const SIZE: PageSize = PageSize {
        width: 600.0,
        height: 800.0,
    };
    const PLENTY: usize = usize::MAX;

    fn whole(page: usize, scale: f32) -> PageArea {
        PageArea {
            page,
            area: PageRect {
                left: 0.0,
                top: 0.0,
                right: 600.0,
                bottom: 800.0,
            },
            scale,
        }
    }

    fn planned(view: &View, budget: usize) -> Vec<(usize, Shelf, Urgency)> {
        planned_with(view, budget, true)
    }

    fn planned_with(
        view: &View,
        budget: usize,
        previews_are_cheap: bool,
    ) -> Vec<(usize, Shelf, Urgency)> {
        let look = Look {
            colors: None,
            annotations: true,
            frost: None,
            edition: Edition(0),
        };
        let mut listed: Vec<_> = plan(
            view,
            6,
            |page| (page < 6).then_some(SIZE),
            |_| look,
            budget,
            previews_are_cheap,
        )
        .iter()
        .map(|want| (want.key.page, want.key.shelf, want.urgency))
        .collect();
        listed.dedup();
        listed
    }

    #[test]
    fn idle_time_stays_idle_when_the_view_says_so() {
        let spares = |fills_idle_time| {
            let view = View {
                visible: vec![whole(3, 1.0)],
                fills_idle_time,
                ..View::default()
            };
            let look = Look {
                colors: None,
                annotations: true,
                frost: None,
                edition: Edition::default(),
            };
            plan(&view, 20, |_| Some(SIZE), |_| look, PLENTY, true)
                .iter()
                .filter(|want| want.key.page != 3)
                .count()
        };
        assert_eq!(spares(true), 19);
        assert_eq!(spares(false), 0);
    }

    #[test]
    fn what_is_visible_comes_first() {
        let view = View {
            visible: vec![whole(3, 1.0)],
            upcoming: vec![whole(4, 1.0), whole(3, 1.0)],
            thumbnails: vec![5, 0],
            glass: Glass {
                behind: vec![whole(3, 1.0)],
                upcoming: vec![whole(4, 1.0)],
                ..Glass::default()
            },
            ..View::default()
        };
        assert_eq!(
            planned(&view, PLENTY),
            vec![
                (3, Shelf::Thumbnails, Urgency::Preview),
                (3, Shelf::Tiles, Urgency::Visible),
                (3, Shelf::Glass, Urgency::Glass),
                (4, Shelf::Thumbnails, Urgency::Upcoming),
                (4, Shelf::Tiles, Urgency::Upcoming),
                (4, Shelf::Glass, Urgency::Upcoming),
                (5, Shelf::Thumbnails, Urgency::Thumbnail),
                (0, Shelf::Thumbnails, Urgency::Thumbnail),
                (2, Shelf::Thumbnails, Urgency::Spare),
                (1, Shelf::Thumbnails, Urgency::Spare),
            ]
        );
    }

    #[test]
    fn costly_previews_wait_for_the_sharp_page() {
        let view = View {
            visible: vec![whole(3, 1.0)],
            ..View::default()
        };
        assert_eq!(
            planned_with(&view, PLENTY, false)[..2],
            [
                (3, Shelf::Tiles, Urgency::Visible),
                (3, Shelf::Thumbnails, Urgency::Visible)
            ]
        );
    }

    #[test]
    fn looking_ahead_stops_at_the_budget() {
        let view = View {
            visible: vec![whole(0, 1.0), whole(1, 1.0)],
            upcoming: vec![whole(2, 1.0), whole(3, 1.0)],
            ..View::default()
        };
        let three_pages = 600 * 800 * 4 * 3;
        let tiles_only: Vec<_> = planned(&view, three_pages * 2)
            .into_iter()
            .filter(|(_, shelf, _)| *shelf == Shelf::Tiles)
            .collect();
        assert_eq!(
            tiles_only,
            vec![
                (0, Shelf::Tiles, Urgency::Visible),
                (1, Shelf::Tiles, Urgency::Visible),
                (2, Shelf::Tiles, Urgency::Upcoming)
            ]
        );
        assert!(
            planned(&view, 0)
                .iter()
                .all(|(page, _, urgency)| *page < 2 && *urgency <= Urgency::Visible)
        );
    }

    #[test]
    fn unknown_pages_and_empty_views_are_harmless() {
        assert!(planned(&View::default(), PLENTY).is_empty());
        let view = View {
            visible: vec![whole(99, 1.0)],
            thumbnails: vec![77, 2],
            ..View::default()
        };
        assert_eq!(
            planned(&view, PLENTY),
            vec![(2, Shelf::Thumbnails, Urgency::Thumbnail)]
        );
    }

    #[test]
    fn all_pages_are_visited_from_the_middle() {
        assert_eq!(outwards(2, 5).collect::<Vec<_>>(), vec![2, 3, 1, 4, 0]);
        assert_eq!(outwards(0, 3).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert_eq!(outwards(9, 3).count(), 0);
    }
}
