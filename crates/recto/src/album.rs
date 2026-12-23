use crate::session::Picture;
use gpui::RenderImage;
use std::sync::{Arc, Mutex, PoisonError, Weak};

const TIDIED_AFTER: usize = 256;

#[derive(Clone, Default)]
pub struct Album {
    pictures: Arc<Mutex<Vec<Weak<RenderImage>>>>,
}

impl Album {
    pub fn add(&self, picture: &Picture) {
        let mut pictures = self.pictures.lock().unwrap_or_else(PoisonError::into_inner);
        if pictures.len().is_multiple_of(TIDIED_AFTER) {
            pictures.retain(|known| known.strong_count() > 0);
        }
        pictures.push(Arc::downgrade(picture));
    }

    pub fn pictures(&self) -> Vec<Picture> {
        let pictures = self.pictures.lock().unwrap_or_else(PoisonError::into_inner);
        pictures.iter().filter_map(Weak::upgrade).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Frame, RgbaImage};

    fn picture() -> Picture {
        Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(1, 1))]))
    }

    #[test]
    fn only_pictures_that_still_exist_are_given_back() {
        let album = Album::default();
        let kept = picture();
        album.add(&kept);
        album.add(&picture());
        let ids: Vec<_> = album.pictures().iter().map(|known| known.id).collect();
        assert_eq!(ids, [kept.id]);
    }

    #[test]
    fn the_album_does_not_grow_with_pages_that_went_by() {
        let album = Album::default();
        let kept = picture();
        album.add(&kept);
        for _ in 0..TIDIED_AFTER * 5 {
            album.add(&picture());
        }
        let count = album.pictures.lock().map_or(0, |known| known.len());
        assert!(count <= TIDIED_AFTER + 1, "{count}");
        assert_eq!(album.pictures().len(), 1);
    }
}
