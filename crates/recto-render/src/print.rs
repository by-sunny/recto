use crate::director::Message;
use crate::failure::Failure;
use crate::job::{Edition, Sheet};
use crate::pixels::Pixels;
use crate::raster::PixelRect;
use recto_document::Document;
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};

const BAND_HEIGHT: u32 = 512;
const PART_BYTE_LIMIT: usize = 64 * 1024 * 1024;
pub(crate) const PRINT_EDGE_LIMIT: u32 = 65_535;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Band {
    pub top: u32,
    pub pixels: Pixels,
}

pub(crate) type Delivery = Result<Band, Failure>;

pub(crate) struct PrintPart {
    pub document: (Edition, Document),
    pub page: usize,
    pub sheet: Sheet,
    pub bands: VecDeque<PixelRect>,
    pub recipient: Sender<Delivery>,
}

pub struct PrintedPage {
    document: (Edition, Document),
    page: usize,
    sheet: Sheet,
    waiting: VecDeque<PixelRect>,
    requested: usize,
    director: Sender<Message>,
    recipient: Sender<Delivery>,
    deliveries: Receiver<Delivery>,
    failed: bool,
}

impl PrintedPage {
    pub(crate) fn new(
        document: (Edition, Document),
        page: usize,
        sheet: Sheet,
        director: Sender<Message>,
    ) -> Self {
        let (recipient, deliveries) = channel();
        Self {
            document,
            page,
            sheet,
            waiting: sheet.raster.bands(BAND_HEIGHT).collect(),
            requested: 0,
            director,
            recipient,
            deliveries,
            failed: false,
        }
    }

    pub fn width(&self) -> u32 {
        self.sheet.raster.width
    }

    pub fn height(&self) -> u32 {
        self.sheet.raster.height
    }

    fn request_part(&mut self) -> Result<(), Failure> {
        let mut bands = VecDeque::new();
        let mut bytes = 0;
        while let Some(band) = self.waiting.front()
            && (bands.is_empty() || bytes + band.byte_count() <= PART_BYTE_LIMIT)
        {
            bytes += band.byte_count();
            bands.push_back(*band);
            self.waiting.pop_front();
        }
        self.requested = bands.len();
        self.director
            .send(Message::Print(PrintPart {
                document: self.document.clone(),
                page: self.page,
                sheet: self.sheet,
                bands,
                recipient: self.recipient.clone(),
            }))
            .map_err(|_| Failure::Stopped)
    }
}

impl Iterator for PrintedPage {
    type Item = Result<Band, Failure>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.failed {
            return None;
        }
        if self.requested == 0 {
            if self.waiting.is_empty() {
                return None;
            }
            if let Err(failure) = self.request_part() {
                self.failed = true;
                return Some(Err(failure));
            }
        }
        let delivery = self.deliveries.recv().unwrap_or(Err(Failure::Stopped));
        self.requested -= 1;
        self.failed = delivery.is_err();
        Some(delivery)
    }
}
