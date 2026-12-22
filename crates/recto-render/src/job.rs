use crate::colors::ReadingColors;
use crate::glass::{Frost, FrostLayout};
use crate::raster::{PixelRect, Raster};
use recto_document::{PageRect, PageSize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub(crate) struct Edition(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    pub colors: Option<ReadingColors>,
    pub annotations: bool,
    pub frost: Option<Frost>,
    pub edition: Edition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Sheet {
    pub raster: Raster,
    pub look: Look,
}

impl Sheet {
    pub fn tiles_touching(&self, area: PageRect, size: PageSize) -> Vec<PixelRect> {
        match self.look.frost {
            None => self
                .raster
                .tiles_touching(area, size)
                .take(TILE_LIMIT)
                .collect(),
            Some(frost) => FrostLayout::of(self.raster, frost)
                .tiles_touching(area, size)
                .take(TILE_LIMIT)
                .collect(),
        }
    }

    pub fn page_area(&self, region: PixelRect, size: PageSize) -> PageRect {
        match self.look.frost {
            None => self.raster.page_area(region, size),
            Some(frost) => FrostLayout::of(self.raster, frost).page_area(region, size),
        }
    }
}

pub(crate) const TILE_LIMIT: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Job {
    pub id: u64,
    pub document: Edition,
    pub page: usize,
    pub sheet: Sheet,
    pub regions: Vec<PixelRect>,
}

impl Job {
    pub fn extent(&self) -> Option<PixelRect> {
        self.regions.iter().copied().reduce(|a, b| a.union(&b))
    }
}
