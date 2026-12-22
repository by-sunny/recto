use crate::app::Finding;
use crate::arrangement::{Arrangement, PIXELS_PER_POINT, PageLayout};
use crate::chrome::TabId;
use crate::history::Reading;
use crate::preferences::{OpeningZoom, Preferences};
use crate::turned::TurnedPictures;
use crate::turns::Turns;
use crate::viewport::{Fit, Frame, Spot, Viewport};
use crate::whirl::Whirl;
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{RenderImage, SharedString};
use image::RgbaImage;
use recto_document::{Destination, Document, Link, OpenError, OutlineItem, PagePoint, PageRect};
use recto_i18n::Texts;
use recto_render::{Pixels, Renderer, Settings, Update};
use recto_text::{Selection, TextLayers};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

pub type Picture = Arc<RenderImage>;

const SIGNATURE_WITHIN: usize = 1024;
const SIGNATURE: &[u8] = b"%PDF-";
const BACKGROUND_MEMORY: usize = 24 * 1024 * 1024;
const FOREGROUND_MEMORY: usize = 256 * 1024 * 1024;
const REMEMBERED_PAGES: usize = 400;
const ROOM_ABOVE_DESTINATION: f64 = 12.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    Empty,
    NotPdf,
    Damaged,
    Encryption,
    Missing,
    Forbidden,
    Other(String),
}

impl Trouble {
    pub fn explain(&self, texts: Texts) -> SharedString {
        match self {
            Self::Empty => texts.open_failed_empty().into(),
            Self::NotPdf => texts.open_failed_not_pdf().into(),
            Self::Damaged => texts.open_failed_damaged().into(),
            Self::Encryption => texts.open_failed_encryption().into(),
            Self::Missing => texts.open_failed_missing().into(),
            Self::Forbidden => texts.open_failed_permission().into(),
            Self::Other(reason) => texts.open_failed_other(reason).into(),
        }
    }
}

#[derive(Debug)]
pub enum Refusal {
    Locked { rejected: bool },
    Failed(Trouble),
}

pub struct Opened {
    document: Document,
    pages: Arrangement,
    renderer: Renderer<Picture>,
    turned: TurnedPictures,
    updates: UnboundedReceiver<Update>,
    is_protected: bool,
}

impl Opened {
    fn new(document: Document, password: Option<&str>) -> Self {
        let (sender, updates) = unbounded();
        let settings = Settings {
            password: password.map(str::to_owned),
            ..Settings::default()
        };
        let turned = TurnedPictures::default();
        let turning = turned.clone();
        let into_picture = move |pixels| {
            let picture = into_picture(pixels);
            turning.turn(&picture);
            picture
        };
        let renderer = Renderer::start(document.clone(), settings, into_picture, move |update| {
            let _ = sender.unbounded_send(update);
        });
        Self {
            pages: Arrangement::of(&document, PageLayout::default(), Turns::default()),
            document,
            renderer,
            turned,
            updates,
            is_protected: password.is_some(),
        }
    }

    pub fn is_protected(&self) -> bool {
        self.is_protected
    }
}

pub fn open_file(path: &Path, password: Option<&str>) -> Result<Opened, Refusal> {
    let bytes = std::fs::read(path).map_err(|error| Refusal::Failed(describe(&error)))?;
    if bytes.is_empty() {
        return Err(Refusal::Failed(Trouble::Empty));
    }
    let signed = bytes[..bytes.len().min(SIGNATURE_WITHIN)]
        .windows(SIGNATURE.len())
        .any(|window| window == SIGNATURE);
    match Document::from_bytes(bytes, password) {
        Ok(document) => Ok(Opened::new(document, password)),
        Err(OpenError::PasswordRequired) => Err(Refusal::Locked { rejected: false }),
        Err(OpenError::WrongPassword) => Err(Refusal::Locked { rejected: true }),
        Err(OpenError::UnsupportedEncryption) => Err(Refusal::Failed(Trouble::Encryption)),
        Err(OpenError::Damaged) if !signed => Err(Refusal::Failed(Trouble::NotPdf)),
        Err(OpenError::Damaged) => Err(Refusal::Failed(Trouble::Damaged)),
        Err(OpenError::Unreadable(error)) => Err(Refusal::Failed(describe(&error))),
    }
}

fn describe(error: &std::io::Error) -> Trouble {
    match error.kind() {
        ErrorKind::NotFound => Trouble::Missing,
        ErrorKind::PermissionDenied => Trouble::Forbidden,
        _ => Trouble::Other(error.to_string()),
    }
}

pub fn title_of(path: &Path) -> SharedString {
    let name = path.file_stem().or_else(|| path.file_name());
    let title: String = name
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|character| {
            if character.is_control() || turns_direction(character) {
                char::REPLACEMENT_CHARACTER
            } else {
                character
            }
        })
        .collect();
    title.into()
}

pub fn turns_direction(character: char) -> bool {
    matches!(
        character,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

pub struct Reader {
    pub document: Document,
    pub pages: Arrangement,
    pub viewport: Viewport,
    pub renderer: Renderer<Picture>,
    pub turned: TurnedPictures,
    pub unturned: RefCell<Vec<Picture>>,
    pub whirl: Option<Whirl>,
    pub contents: Vec<OutlineItem>,
    pub texts: TextLayers,
    pub links: HashMap<usize, Vec<Link>>,
    pub known: HashSet<usize>,
    pub preparing: HashSet<usize>,
    pub attempted: HashSet<usize>,
    pub prepared: Range<usize>,
    pub selection: Option<Selection>,
    pub(crate) finding: Option<Finding>,
    pub drawn_zoom: f64,
    pub zoom_changed_at: Option<Instant>,
    pub heads_down: bool,
    pub last_zoom: f64,
    pub last_depth: f64,
}

impl Reader {
    pub fn start(
        opened: Opened,
        frame: Frame,
        reading: Option<Reading>,
        preferences: &Preferences,
    ) -> (Self, UnboundedReceiver<Update>) {
        let Opened {
            document,
            mut pages,
            renderer,
            turned,
            updates,
            ..
        } = opened;
        let (layout, turns) = reading
            .map_or((preferences.opening_layout, Turns::None), |reading| {
                (reading.layout, reading.turns)
            });
        if (layout, turns) != (pages.layout(), pages.turns()) {
            pages = pages.rearranged(layout, turns);
            turned.begin(turns);
        }
        let viewport = match reading {
            Some(reading) => Viewport::resuming(frame, reading.place, &pages),
            None => {
                let fit = match preferences.opening_zoom {
                    OpeningZoom::ActualSize => Fit::Automatic,
                    OpeningZoom::Width => Fit::Width,
                    OpeningZoom::Page => Fit::Page,
                };
                Viewport::fitting(frame, fit, &pages)
            }
        };
        let reader = Self {
            drawn_zoom: viewport.zoom(),
            texts: TextLayers::new(document.clone()),
            document,
            pages,
            viewport,
            renderer,
            turned,
            unturned: RefCell::default(),
            whirl: None,
            contents: Vec::new(),
            links: HashMap::new(),
            known: HashSet::new(),
            preparing: HashSet::new(),
            attempted: HashSet::new(),
            prepared: 0..0,
            selection: None,
            finding: None,
            zoom_changed_at: None,
            heads_down: true,
            last_zoom: 0.0,
            last_depth: 0.0,
        };
        (reader, updates)
    }

    pub fn page(&self) -> usize {
        self.viewport.current_page(&self.pages)
    }

    pub fn go_to(&mut self, destination: Destination) {
        let page = destination.page.min(self.pages.last_page());
        let depth = destination.position.map_or(0.0, |position| {
            let shown = self.shown_point(page, position);
            f64::from(shown.y.max(0.0)) * PIXELS_PER_POINT * self.viewport.target_zoom()
        });
        let top = self.viewport.page_position(page, &self.pages);
        let goal = Spot::new(top.x, top.y + (depth - ROOM_ABOVE_DESTINATION).max(0.0));
        self.viewport.scroll_on_page(page, goal, &self.pages);
    }

    pub fn reading(&self) -> Reading {
        Reading {
            place: self.viewport.reading_place(&self.pages),
            layout: self.pages.layout(),
            turns: self.pages.turns(),
        }
    }

    pub fn arrange(&mut self, layout: PageLayout) {
        let next = self.pages.rearranged(layout, self.pages.turns());
        self.viewport.rearrange(&self.pages, &next);
        self.pages = next;
    }

    pub fn turn(&mut self, to_the_right: bool) -> Vec<Picture> {
        let turns = self.pages.turns();
        let turns = if to_the_right {
            turns.to_the_right()
        } else {
            turns.to_the_left()
        };
        let next = self.pages.rearranged(self.pages.layout(), turns);
        self.viewport.rearrange(&self.pages, &next);
        self.pages = next;
        self.turned.begin(turns)
    }

    pub fn shown_point(&self, page: usize, point: PagePoint) -> PagePoint {
        self.document
            .page_size(page)
            .map_or(point, |size| self.pages.turns().shown_point(point, size))
    }

    pub fn page_point(&self, page: usize, shown: PagePoint) -> PagePoint {
        self.document
            .page_size(page)
            .map_or(shown, |size| self.pages.turns().page_point(shown, size))
    }

    pub fn shown_rect(&self, page: usize, area: PageRect) -> PageRect {
        self.document
            .page_size(page)
            .map_or(area, |size| self.pages.turns().shown_rect(area, size))
    }

    pub fn remember(&mut self, page: usize, links: Vec<Link>) {
        if self.known.len() >= REMEMBERED_PAGES {
            self.known.clear();
            self.links.clear();
        }
        self.known.insert(page);
        if !links.is_empty() {
            self.links.insert(page, links);
        }
    }

    pub fn come_forward(&self) {
        self.renderer.set_memory_budget(FOREGROUND_MEMORY);
    }

    pub fn step_back(&self) {
        self.renderer.set_memory_budget(BACKGROUND_MEMORY);
        self.renderer.show(recto_render::View::default());
    }
}

fn into_picture(pixels: Pixels) -> Picture {
    let buffer = RgbaImage::from_raw(pixels.width, pixels.height, pixels.bgra).unwrap_or_default();
    Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]))
}

pub enum Stage {
    Opening,
    Locked { rejected: bool, trying: bool },
    Failed(Trouble),
    Open(Box<Reader>),
}

pub struct Tab {
    pub id: TabId,
    pub path: PathBuf,
    pub title: SharedString,
    pub stage: Stage,
    pub is_protected: bool,
    pub leaves_trace: bool,
    pub is_asleep: bool,
}

impl Tab {
    pub fn reader(&self) -> Option<&Reader> {
        match &self.stage {
            Stage::Open(reader) => Some(reader),
            _ => None,
        }
    }

    pub fn reader_mut(&mut self) -> Option<&mut Reader> {
        match &mut self.stage {
            Stage::Open(reader) => Some(reader),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_harmless() {
        assert_eq!(
            title_of(Path::new("/tmp/Annual report.pdf")),
            "Annual report"
        );
        assert_eq!(
            title_of(Path::new("/tmp/\u{202E}fdp.exe\n.pdf")),
            "\u{FFFD}fdp.exe\u{FFFD}"
        );
        assert_eq!(title_of(Path::new("/")), "");
    }

    #[test]
    fn a_missing_file_is_reported_as_missing() {
        let result = open_file(Path::new("/nowhere/at/all.pdf"), None);
        assert!(matches!(result, Err(Refusal::Failed(Trouble::Missing))));
    }
}
