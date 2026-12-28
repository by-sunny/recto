use crate::colors::Rgb;
use crate::job::{Look, Sheet};
use crate::raster::PixelRect;
use recto_document::{PageRect, PageSize};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

const GAP_LIMIT: usize = 64;
const SHARES: usize = 8;
const THUMBNAIL_SHARES: usize = 3;
const GLASS_SHARES: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Shelf {
    Tiles,
    Thumbnails,
    Glass,
}

impl Shelf {
    pub fn share_of(self, budget: usize) -> usize {
        let share = budget / SHARES;
        match self {
            Self::Tiles => budget - share * (THUMBNAIL_SHARES + GLASS_SHARES),
            Self::Thumbnails => share * THUMBNAIL_SHARES,
            Self::Glass => share * GLASS_SHARES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub shelf: Shelf,
    pub page: usize,
    pub sheet: Sheet,
    pub region: PixelRect,
}

impl Key {
    fn canvas(&self) -> Option<Rgb> {
        self.sheet.look.frost.map(|frost| frost.canvas)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placement<I> {
    pub image: I,
    pub area: PageRect,
    pub current: bool,
    pub canvas: Option<Rgb>,
}

struct Entry<I> {
    key: Key,
    image: I,
    last_used: u64,
}

pub(crate) struct Store<I> {
    pages: HashMap<usize, Vec<Entry<I>>>,
    used: HashMap<Shelf, usize>,
    budget: usize,
    protected: HashSet<Key>,
    evicted: Vec<I>,
    clock: u64,
}

impl<I: Clone> Store<I> {
    pub fn new(budget: usize) -> Self {
        Self {
            pages: HashMap::new(),
            used: HashMap::new(),
            budget,
            protected: HashSet::new(),
            evicted: Vec::new(),
            clock: 0,
        }
    }

    pub fn used(&self) -> usize {
        self.used.values().sum()
    }

    pub fn set_budget(&mut self, budget: usize) {
        self.budget = budget;
    }

    pub fn protect(&mut self, keys: HashSet<Key>) -> Vec<Key> {
        self.protected = keys;
        [Shelf::Tiles, Shelf::Thumbnails, Shelf::Glass]
            .into_iter()
            .flat_map(|shelf| self.shrink(shelf))
            .collect()
    }

    pub fn insert(&mut self, key: Key, image: I) -> Vec<Key> {
        self.remove(&key);
        self.clock += 1;
        *self.used.entry(key.shelf).or_default() += key.region.byte_count();
        self.pages.entry(key.page).or_default().push(Entry {
            key,
            image,
            last_used: self.clock,
        });
        self.shrink(key.shelf)
    }

    pub fn take_evicted(&mut self) -> Vec<I> {
        std::mem::take(&mut self.evicted)
    }

    pub fn thumbnail(&mut self, page: usize, look: Look) -> Option<I> {
        self.clock += 1;
        let clock = self.clock;
        let entry = self
            .pages
            .get_mut(&page)?
            .iter_mut()
            .filter(|entry| entry.key.shelf == Shelf::Thumbnails)
            .max_by_key(|entry| (entry.key.sheet.look == look, entry.last_used))?;
        entry.last_used = clock;
        Some(entry.image.clone())
    }

    pub fn best_for(
        &mut self,
        page: usize,
        size: PageSize,
        area: PageRect,
        sheet: Sheet,
    ) -> (Vec<Placement<I>>, bool) {
        self.clock += 1;
        let clock = self.clock;
        let Some(entries) = self.pages.get_mut(&page) else {
            let nothing_wanted = sheet.tiles_touching(area, size).is_empty();
            return (Vec::new(), nothing_wanted);
        };
        let mut sharp = Vec::new();
        let mut gaps = Vec::new();
        let regions = sheet.tiles_touching(area, size);
        for region in regions.iter().copied() {
            let wanted = entries
                .iter_mut()
                .find(|entry| entry.key.region == region && entry.key.sheet == sheet);
            let covered = sheet.page_area(region, size);
            if let Some(entry) = wanted {
                entry.last_used = clock;
                sharp.push(Placement {
                    image: entry.image.clone(),
                    area: covered,
                    current: true,
                    canvas: entry.key.canvas(),
                });
            } else if gaps.len() < GAP_LIMIT {
                gaps.push(covered);
            }
        }
        if gaps.is_empty() {
            return (sharp, true);
        }
        if let Some(former) = former_set(entries, &regions, size, sheet, clock) {
            return (former, false);
        }
        let mut candidates: Vec<&mut Entry<I>> = entries
            .iter_mut()
            .filter(|entry| entry.key.sheet != sheet)
            .filter(|entry| match entry.key.shelf {
                Shelf::Tiles => sheet.look.frost.is_none(),
                Shelf::Glass => sheet.look.frost.is_some(),
                Shelf::Thumbnails => true,
            })
            .collect();
        candidates.sort_by(|a, b| {
            let rank = |entry: &Entry<I>| {
                let ratio = f64::from(entry.key.sheet.raster.width) / f64::from(sheet.raster.width);
                let look = entry.key.sheet.look;
                (
                    (look.colors, look.annotations) != (sheet.look.colors, sheet.look.annotations),
                    look.frost != sheet.look.frost,
                    ratio.ln().abs(),
                    Reverse(look.edition),
                )
            };
            let (a, b) = (rank(a), rank(b));
            (a.0, a.1)
                .cmp(&(b.0, b.1))
                .then(a.2.total_cmp(&b.2))
                .then(a.3.cmp(&b.3))
        });
        let sliver = (0.5 / sheet.raster.horizontal_scale(size).max(f64::MIN_POSITIVE)) as f32;
        let mut behind = Vec::new();
        for entry in candidates {
            if gaps.is_empty() {
                break;
            }
            let covered = entry.key.sheet.page_area(entry.key.region, size);
            if !gaps.iter().any(|gap| overlaps(gap, &covered, sliver)) {
                continue;
            }
            gaps = gaps
                .iter()
                .flat_map(|gap| without(gap, &covered, sliver))
                .take(GAP_LIMIT)
                .collect();
            entry.last_used = clock;
            behind.push(Placement {
                image: entry.image.clone(),
                area: covered,
                current: false,
                canvas: entry.key.canvas(),
            });
        }
        behind.reverse();
        behind.append(&mut sharp);
        (behind, false)
    }

    fn remove(&mut self, key: &Key) {
        let Some(entries) = self.pages.get_mut(&key.page) else {
            return;
        };
        if let Some(position) = entries.iter().position(|entry| entry.key == *key) {
            let entry = entries.swap_remove(position);
            if entries.is_empty() {
                self.pages.remove(&key.page);
            }
            if let Some(used) = self.used.get_mut(&key.shelf) {
                *used = used.saturating_sub(key.region.byte_count());
            }
            self.evicted.push(entry.image);
        }
    }

    fn shrink(&mut self, shelf: Shelf) -> Vec<Key> {
        let budget = shelf.share_of(self.budget);
        let mut excess = self
            .used
            .get(&shelf)
            .copied()
            .unwrap_or_default()
            .saturating_sub(budget);
        if excess == 0 {
            return Vec::new();
        }
        let mut removable: Vec<(u64, Key)> = self
            .pages
            .values()
            .flatten()
            .filter(|entry| entry.key.shelf == shelf && !self.protected.contains(&entry.key))
            .map(|entry| (entry.last_used, entry.key))
            .collect();
        removable.sort_unstable_by_key(|(last_used, _)| *last_used);
        let mut removed = Vec::new();
        for (_, key) in removable {
            if excess == 0 {
                break;
            }
            excess = excess.saturating_sub(key.region.byte_count());
            self.remove(&key);
            removed.push(key);
        }
        removed
    }
}

fn former_set<I: Clone>(
    entries: &mut [Entry<I>],
    regions: &[PixelRect],
    size: PageSize,
    sheet: Sheet,
    clock: u64,
) -> Option<Vec<Placement<I>>> {
    let first = regions.first()?;
    let mut candidates: Vec<(u64, Sheet)> = entries
        .iter()
        .filter(|entry| {
            let known = entry.key.sheet;
            entry.key.region == *first
                && known != sheet
                && known.raster == sheet.raster
                && known.look.frost.is_some() == sheet.look.frost.is_some()
        })
        .map(|entry| (entry.last_used, entry.key.sheet))
        .collect();
    candidates.sort_unstable_by_key(|(last_used, _)| Reverse(*last_used));
    for (_, former) in candidates {
        let positions: Option<Vec<usize>> = regions
            .iter()
            .map(|region| {
                entries
                    .iter()
                    .position(|entry| entry.key.sheet == former && entry.key.region == *region)
            })
            .collect();
        if let Some(positions) = positions {
            return Some(
                positions
                    .into_iter()
                    .map(|position| {
                        entries[position].last_used = clock;
                        Placement {
                            image: entries[position].image.clone(),
                            area: former.page_area(entries[position].key.region, size),
                            current: false,
                            canvas: entries[position].key.canvas(),
                        }
                    })
                    .collect(),
            );
        }
    }
    None
}

fn overlaps(a: &PageRect, b: &PageRect, sliver: f32) -> bool {
    a.right.min(b.right) - a.left.max(b.left) > sliver
        && a.bottom.min(b.bottom) - a.top.max(b.top) > sliver
}

fn without(gap: &PageRect, covered: &PageRect, sliver: f32) -> Vec<PageRect> {
    if !overlaps(gap, covered, sliver) {
        return vec![*gap];
    }
    let top = gap.top.max(covered.top);
    let bottom = gap.bottom.min(covered.bottom);
    [
        PageRect {
            bottom: top,
            ..*gap
        },
        PageRect {
            top: bottom,
            ..*gap
        },
        PageRect {
            top,
            bottom,
            right: gap.right.min(covered.left),
            ..*gap
        },
        PageRect {
            top,
            bottom,
            left: gap.left.max(covered.right),
            ..*gap
        },
    ]
    .into_iter()
    .filter(|rest| rest.width() > sliver && rest.height() > sliver)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::Edition;
    use crate::raster::Raster;

    const SIZE: PageSize = PageSize {
        width: 400.0,
        height: 500.0,
    };
    const PAGE: PageRect = PageRect {
        left: 0.0,
        top: 0.0,
        right: 400.0,
        bottom: 500.0,
    };
    const LOOK: Look = Look {
        colors: None,
        annotations: true,
        frost: None,
        edition: Edition(0),
    };

    fn tiles(page: usize, scale: f32) -> Vec<Key> {
        let raster = Raster::at_scale(SIZE, scale);
        raster
            .tiles_touching(PAGE, SIZE)
            .map(|region| Key {
                shelf: Shelf::Tiles,
                page,
                sheet: Sheet { raster, look: LOOK },
                region,
            })
            .collect()
    }

    fn thumbnail(page: usize) -> Key {
        let raster = Raster::fitting(SIZE, 200);
        Key {
            shelf: Shelf::Thumbnails,
            page,
            sheet: Sheet { raster, look: LOOK },
            region: raster.whole(),
        }
    }

    fn fill(store: &mut Store<String>, name: &str, keys: &[Key]) {
        for (index, key) in keys.iter().enumerate() {
            store.insert(*key, format!("{name}{index}"));
        }
    }

    fn shown(store: &mut Store<String>, scale: f32) -> (Vec<(String, bool)>, bool) {
        let raster = Raster::at_scale(SIZE, scale);
        let (placements, complete) = store.best_for(0, SIZE, PAGE, Sheet { raster, look: LOOK });
        (
            placements
                .into_iter()
                .map(|placement| (placement.image, placement.current))
                .collect(),
            complete,
        )
    }

    #[test]
    fn the_closest_scale_stands_in_until_the_sharp_one_arrives() {
        let mut store = Store::new(usize::MAX);
        fill(&mut store, "small", &[thumbnail(0)]);
        fill(&mut store, "single", &tiles(0, 1.0));
        fill(&mut store, "huge", &tiles(0, 8.0));
        assert_eq!(
            shown(&mut store, 0.9),
            (vec![("single0".to_owned(), false)], false)
        );
        fill(&mut store, "exact", &tiles(0, 0.9));
        assert_eq!(
            shown(&mut store, 0.9),
            (vec![("exact0".to_owned(), true)], true)
        );
    }

    #[test]
    fn coarse_pictures_lie_behind_sharper_ones() {
        let mut store = Store::new(usize::MAX);
        fill(&mut store, "small", &[thumbnail(0)]);
        fill(&mut store, "tile", &tiles(0, 2.0)[..1]);
        let (placements, complete) = shown(&mut store, 2.0);
        assert!(!complete);
        assert_eq!(
            placements,
            vec![("small0".to_owned(), false), ("tile0".to_owned(), true)]
        );
        fill(&mut store, "old", &tiles(0, 3.0)[4..]);
        let (placements, _) = shown(&mut store, 2.0);
        assert_eq!(placements.first().unwrap().0, "small0");
        assert_eq!(placements.last().unwrap().0, "tile0");
        assert!(placements[1].0.starts_with("old"));
    }

    #[test]
    fn a_complete_page_in_other_colors_beats_a_blurry_one_in_the_right_ones() {
        let mut store = Store::new(usize::MAX);
        let in_dark = |key: &Key| {
            let mut key = *key;
            key.sheet.look.colors = Some(crate::colors::ReadingColors::DARK);
            key
        };
        let dark: Vec<Key> = tiles(0, 3.0).iter().map(in_dark).collect();
        fill(&mut store, "dark", &dark[1..]);
        fill(&mut store, "small", &[thumbnail(0)]);
        assert_eq!(
            shown(&mut store, 3.0),
            (vec![("small0".to_owned(), false)], false)
        );
        fill(&mut store, "dark", &dark);
        let (placements, complete) = shown(&mut store, 3.0);
        assert!(!complete);
        assert_eq!(placements.len(), dark.len());
        assert!(placements.iter().all(|(name, _)| name.starts_with("dark")));
    }

    #[test]
    fn a_blurred_copy_tells_the_canvas_around_its_page() {
        let mut store = Store::new(usize::MAX);
        let frost = crate::Glass {
            canvas: Rgb::new(22, 22, 23),
            ..crate::Glass::default()
        }
        .frost();
        let mut key = tiles(0, 1.0)[0];
        key.shelf = Shelf::Glass;
        key.sheet.look.frost = Some(frost);
        store.insert(key, "blurred".to_owned());
        let canvas = |store: &mut Store<String>, frost| {
            let look = Look { frost, ..LOOK };
            let raster = key.sheet.raster;
            let (placements, _) = store.best_for(0, SIZE, PAGE, Sheet { raster, look });
            placements.first().and_then(|placement| placement.canvas)
        };
        let elsewhere = crate::Glass::default().frost();
        assert_eq!(canvas(&mut store, Some(elsewhere)), Some(frost.canvas));
        fill(&mut store, "plain", &tiles(0, 1.0));
        assert_eq!(canvas(&mut store, None), None);
    }

    #[test]
    fn a_changed_page_switches_all_its_tiles_at_once() {
        let mut store = Store::new(usize::MAX);
        let former = tiles(0, 3.0);
        assert!(former.len() > 2);
        let changed: Vec<Key> = former
            .iter()
            .map(|key| {
                let mut key = *key;
                key.sheet.look.edition = Edition(1);
                key
            })
            .collect();
        let shown = |store: &mut Store<String>| {
            let (placements, complete) = store.best_for(0, SIZE, PAGE, changed[0].sheet);
            let names: Vec<_> = placements
                .iter()
                .map(|placement| placement.image.chars().next())
                .collect();
            (names, complete)
        };
        fill(&mut store, "former", &former);
        fill(&mut store, "new", &changed[1..]);
        assert_eq!(shown(&mut store), (vec![Some('f'); former.len()], false));
        store.insert(changed[0], "new".to_owned());
        assert_eq!(shown(&mut store), (vec![Some('n'); former.len()], true));
    }

    #[test]
    fn the_least_recently_shown_goes_first_and_is_reported() {
        let one_page: usize = tiles(0, 1.0)
            .iter()
            .map(|key| key.region.byte_count())
            .sum();
        let mut store = Store::new(one_page * 6);
        for page in 0..3 {
            fill(&mut store, &format!("page{page}-"), &tiles(page, 1.0));
        }
        assert!(store.take_evicted().is_empty());
        shown(&mut store, 1.0);
        fill(&mut store, "page3-", &tiles(3, 1.0));
        assert_eq!(store.take_evicted(), vec!["page1-0".to_owned()]);
        assert!(store.take_evicted().is_empty());
        assert!(store.used() <= one_page * 3);
    }

    #[test]
    fn protected_pictures_outlive_the_budget() {
        let mut store = Store::new(1);
        let wanted = tiles(0, 1.0);
        store.protect(wanted.iter().copied().collect());
        fill(&mut store, "wanted", &wanted);
        fill(&mut store, "other", &tiles(1, 1.0));
        assert_eq!(store.take_evicted(), vec!["other0".to_owned()]);
        store.protect(HashSet::new());
        assert_eq!(store.take_evicted(), vec!["wanted0".to_owned()]);
        assert_eq!(store.used(), 0);
    }

    #[test]
    fn replacing_a_picture_reports_the_old_one() {
        let mut store = Store::new(usize::MAX);
        fill(&mut store, "first", &[thumbnail(0)]);
        fill(&mut store, "second", &[thumbnail(0)]);
        assert_eq!(store.take_evicted(), vec!["first0".to_owned()]);
        assert_eq!(store.thumbnail(0, LOOK).as_deref(), Some("second0"));
    }
}
