use crate::session::Picture;
use crate::turns::Turns;
use gpui::{ImageId, RenderImage};
use image::{Frame, RgbaImage};
use recto_document::PageRect;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const BLOCK: usize = 32;

enum Slot {
    Waiting,
    Ready(Picture),
}

#[derive(Default)]
struct Shelf {
    turns: Turns,
    slots: HashMap<ImageId, Slot>,
    last: HashMap<usize, Placed>,
    outdated: Vec<Picture>,
}

type Placed = Vec<(PageRect, Picture)>;

#[derive(Clone, Default)]
pub struct TurnedPictures {
    shelf: Arc<Mutex<Shelf>>,
}

pub enum Seen {
    Ready(Picture),
    Waiting,
    Missing,
}

impl TurnedPictures {
    fn shelf(&self) -> MutexGuard<'_, Shelf> {
        self.shelf.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn begin(&self, turns: Turns) -> Vec<Picture> {
        let shelf = &mut *self.shelf();
        shelf.turns = turns;
        let turned = shelf.slots.drain().filter_map(|(_, slot)| match slot {
            Slot::Ready(picture) => Some(picture),
            Slot::Waiting => None,
        });
        let last = shelf.last.drain().flat_map(|(_, placed)| placed);
        turned
            .chain(last.map(|(_, picture)| picture))
            .chain(shelf.outdated.drain(..))
            .collect()
    }

    pub fn placed(&self, page: usize, ready: Placed, waits: bool) -> Placed {
        let mut shelf = self.shelf();
        if shelf.turns == Turns::None {
            return ready;
        }
        if waits {
            let mut shown = shelf.last.get(&page).cloned().unwrap_or_default();
            shown.extend(ready);
            return shown;
        }
        let before = shelf.last.insert(page, ready.clone()).unwrap_or_default();
        let is_shown = |picture: &Picture| ready.iter().any(|(_, known)| known.id == picture.id);
        let gone = before.into_iter().map(|(_, picture)| picture);
        shelf.outdated.extend(gone.filter(|old| !is_shown(old)));
        ready
    }

    pub fn take_outdated(&self, is_near: impl Fn(usize) -> bool) -> Vec<Picture> {
        let shelf = &mut *self.shelf();
        let far: Vec<_> = shelf
            .last
            .extract_if(|page, _| !is_near(*page))
            .flat_map(|(_, placed)| placed)
            .map(|(_, picture)| picture)
            .collect();
        shelf.outdated.extend(far);
        let is_kept = |picture: &Picture| {
            shelf
                .slots
                .values()
                .any(|slot| matches!(slot, Slot::Ready(known) if known.id == picture.id))
        };
        let outdated = std::mem::take(&mut shelf.outdated);
        outdated.into_iter().filter(|old| !is_kept(old)).collect()
    }

    pub fn see(&self, picture: &Picture) -> Seen {
        let mut shelf = self.shelf();
        if shelf.turns == Turns::None {
            return Seen::Ready(picture.clone());
        }
        match shelf.slots.get(&picture.id) {
            Some(Slot::Ready(turned)) => Seen::Ready(turned.clone()),
            Some(Slot::Waiting) => Seen::Waiting,
            None => {
                shelf.slots.insert(picture.id, Slot::Waiting);
                Seen::Missing
            }
        }
    }

    pub fn turn(&self, picture: &Picture) {
        let turns = self.shelf().turns;
        if turns == Turns::None {
            return;
        }
        let turned = turned(picture, turns);
        let mut shelf = self.shelf();
        if shelf.turns != turns {
            return;
        }
        match (shelf.slots.get_mut(&picture.id), turned) {
            (Some(slot), Some(turned)) => *slot = Slot::Ready(turned),
            (Some(_), None) => {
                shelf.slots.remove(&picture.id);
            }
            (None, _) => {}
        }
    }

    pub fn drop_of(&self, picture: &Picture) -> Option<Picture> {
        match self.shelf().slots.remove(&picture.id) {
            Some(Slot::Ready(turned)) => Some(turned),
            Some(Slot::Waiting) | None => None,
        }
    }
}

pub fn turned(picture: &RenderImage, turns: Turns) -> Option<Picture> {
    let size = picture.size(0);
    let width = usize::try_from(size.width.0).ok()?;
    let height = usize::try_from(size.height.0).ok()?;
    let (from, _) = picture.as_bytes(0)?.as_chunks::<4>();
    let whole = width.checked_mul(height).filter(|count| *count > 0)?;
    if from.len() < whole {
        return None;
    }
    let (columns, rows) = if turns.lies_down() {
        (height, width)
    } else {
        (width, height)
    };
    let mut bytes = vec![0_u8; whole * 4];
    let (to, _) = bytes.as_chunks_mut::<4>();
    for top in (0..rows).step_by(BLOCK) {
        for left in (0..columns).step_by(BLOCK) {
            for row in top..(top + BLOCK).min(rows) {
                for column in left..(left + BLOCK).min(columns) {
                    let (x, y) = match turns {
                        Turns::None => (column, row),
                        Turns::Right => (row, height - 1 - column),
                        Turns::Over => (width - 1 - column, height - 1 - row),
                        Turns::Left => (width - 1 - row, column),
                    };
                    to[row * columns + column] = from[y * width + x];
                }
            }
        }
    }
    let (columns, rows) = (u32::try_from(columns).ok()?, u32::try_from(rows).ok()?);
    let buffer = RgbaImage::from_raw(columns, rows, bytes)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(width: u32, height: u32) -> Picture {
        let buffer = RgbaImage::from_fn(width, height, |x, y| {
            image::Rgba([x as u8, y as u8, 7, 255])
        });
        Arc::new(RenderImage::new(vec![Frame::new(buffer)]))
    }

    fn pixel(picture: &RenderImage, x: usize, y: usize) -> [u8; 2] {
        let width = picture.size(0).width.0 as usize;
        let bytes = picture.as_bytes(0).unwrap_or_default();
        let at = (y * width + x) * 4;
        [bytes[at], bytes[at + 1]]
    }

    #[test]
    fn corners_go_where_they_belong() {
        let picture = numbered(70, 40);
        let right = turned(&picture, Turns::Right).expect("a picture");
        assert_eq!(right.size(0).width.0, 40);
        assert_eq!(pixel(&right, 39, 0), [0, 0]);
        assert_eq!(pixel(&right, 0, 0), [0, 39]);
        let left = turned(&picture, Turns::Left).expect("a picture");
        assert_eq!(pixel(&left, 0, 69), [0, 0]);
        let over = turned(&picture, Turns::Over).expect("a picture");
        assert_eq!(pixel(&over, 69, 39), [0, 0]);
        let back = turned(&left, Turns::Right).expect("a picture");
        assert_eq!(back.as_bytes(0), picture.as_bytes(0));
    }

    #[test]
    fn a_picture_is_turned_once_and_forgotten_with_its_original() {
        let pictures = TurnedPictures::default();
        let picture = numbered(4, 3);
        assert!(matches!(pictures.see(&picture), Seen::Ready(same) if same.id == picture.id));
        assert!(pictures.begin(Turns::Right).is_empty());
        assert!(matches!(pictures.see(&picture), Seen::Missing));
        assert!(matches!(pictures.see(&picture), Seen::Waiting));
        pictures.turn(&picture);
        assert!(matches!(pictures.see(&picture), Seen::Ready(turned) if turned.id != picture.id));
        assert!(pictures.drop_of(&picture).is_some());
        pictures.turn(&picture);
        assert!(pictures.begin(Turns::Right).is_empty());
        assert!(matches!(pictures.see(&picture), Seen::Missing));
        pictures.turn(&picture);
        assert_eq!(pictures.begin(Turns::None).len(), 1);
    }

    #[test]
    fn the_last_picture_stays_until_the_next_one_is_turned() {
        let pictures = TurnedPictures::default();
        let area = PageRect {
            left: 0.0,
            top: 0.0,
            right: 4.0,
            bottom: 3.0,
        };
        pictures.begin(Turns::Right);
        let (old, new) = (numbered(4, 3), numbered(4, 3));
        assert!(pictures.placed(0, Vec::new(), true).is_empty());
        assert_eq!(
            pictures.placed(0, vec![(area, old.clone())], false).len(),
            1
        );
        let shown = pictures.placed(0, Vec::new(), true);
        assert_eq!(shown[0].1.id, old.id);
        assert!(pictures.take_outdated(|_| true).is_empty());
        pictures.placed(0, vec![(area, new)], false);
        assert_eq!(pictures.take_outdated(|_| true)[0].id, old.id);
        assert_eq!(pictures.take_outdated(|_| false).len(), 1);
        assert!(pictures.begin(Turns::None).is_empty());
    }
}
