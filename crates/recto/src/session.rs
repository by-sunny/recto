use crate::album::Album;
use crate::app::Finding;
use crate::app::{Facts, Hints, Saves, Sheltered};
use crate::arrangement::{Arrangement, PIXELS_PER_POINT, PageLayout};
use crate::chrome::TabId;
use crate::contents::Start;
use crate::disk::{Content, Fingerprint, Stamp, Watch};
use crate::edits::Edits;
use crate::foresight::{Foresight, first_viewport};
use crate::history::Reading;
use crate::preferences::Preferences;
use crate::recovery::{Rescued, Shelter};
use crate::turned::TurnedPictures;
use crate::turns::Turns;
use crate::viewport::{Frame, Spot, Viewport};
use crate::whirl::Whirl;
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{RenderImage, SharedString};
use image::RgbaImage;
use recto_document::{Destination, Document, Link, OpenError, OutlineItem, PagePoint, PageRect};
use recto_i18n::Texts;
use recto_render::{Pixels, Renderer, Settings, Update};
use recto_text::{Selection, TextLayer, TextLayers};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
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
    TooDemanding,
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
            Self::TooDemanding => texts.open_failed_too_demanding().into(),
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
    album: Album,
    updates: UnboundedReceiver<Update>,
    stamp: Option<Stamp>,
}

impl Opened {
    fn from_bytes(
        bytes: Vec<u8>,
        password: Option<&str>,
        stamp: Option<Stamp>,
        foresight: Option<Foresight>,
    ) -> Result<Self, Refusal> {
        if bytes.is_empty() {
            return Err(Refusal::Failed(Trouble::Empty));
        }
        let is_signed = is_signed(&bytes);
        let (sender, updates) = unbounded();
        let turned = TurnedPictures::default();
        let turning = turned.clone();
        let album = Album::default();
        let collected = album.clone();
        let into_picture = move |pixels| {
            let picture = into_picture(pixels);
            collected.add(&picture);
            turning.turn(&picture);
            picture
        };
        let tell = move |update| {
            let _ = sender.unbounded_send(update);
        };
        let settings = Settings::default();
        let renderer = Renderer::open(bytes, password, settings, into_picture, tell)
            .map_err(|error| refusal(&error, is_signed))?;
        let document = renderer.document();
        let pages = match foresight {
            Some(foresight) => {
                let pages = foresight.arrangement(&document);
                foresight.draw_ahead(&renderer, &document, &pages);
                pages
            }
            None => Arrangement::of(&document, PageLayout::default(), Turns::default()),
        };
        Ok(Self {
            pages,
            document,
            renderer,
            turned,
            album,
            updates,
            stamp,
        })
    }

    pub fn is_protected(&self) -> bool {
        self.document.password().is_some()
    }
}

pub fn open_file(
    path: &Path,
    password: Option<&str>,
    foresight: Option<Foresight>,
) -> Result<Opened, Refusal> {
    let stamp = Stamp::of(path);
    Opened::from_bytes(read(path)?, password, stamp, foresight)
}

fn read(path: &Path) -> Result<Vec<u8>, Refusal> {
    std::fs::read(path).map_err(|error| Refusal::Failed(describe(&error)))
}

pub fn read_document(path: &Path, password: Option<&str>) -> Result<Document, Refusal> {
    let bytes = read(path)?;
    let is_signed = is_signed(&bytes);
    recto_render::open_document(bytes, password).map_err(|error| refusal(&error, is_signed))
}

pub fn open_rescued(rescued: &Rescued, password: Option<&str>) -> Result<Opened, Refusal> {
    let bytes = rescued
        .read()
        .map_err(|error| Refusal::Failed(describe(&error)))?;
    Opened::from_bytes(bytes, password, None, None)
}

fn is_signed(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(SIGNATURE_WITHIN)]
        .windows(SIGNATURE.len())
        .any(|window| window == SIGNATURE)
}

fn refusal(error: &OpenError, is_signed: bool) -> Refusal {
    Refusal::Failed(match error {
        OpenError::PasswordRequired => return Refusal::Locked { rejected: false },
        OpenError::WrongPassword => return Refusal::Locked { rejected: true },
        OpenError::UnsupportedEncryption => Trouble::Encryption,
        OpenError::Damaged if !is_signed => Trouble::NotPdf,
        OpenError::Damaged => Trouble::Damaged,
        OpenError::TooDemanding => Trouble::TooDemanding,
        OpenError::Unreadable(error) => describe(error),
    })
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
    album: Album,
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
    pub(crate) selected_layers: Vec<(usize, Arc<TextLayer>)>,
    pub(crate) finding: Option<Finding>,
    pub recognition: Option<recto_ocr::Reading>,
    pub is_recognized_soon: bool,
    pub drawn_zoom: f64,
    pub zoom_changed_at: Option<Instant>,
    pub heads_down: bool,
    pub last_zoom: f64,
    pub last_depth: f64,
    pub path: PathBuf,
    pub is_recovered: bool,
    pub(crate) edits: Option<Box<Edits>>,
    pub(crate) is_prepared: bool,
    pub(crate) facts: Option<Facts>,
    pub(crate) hints: Hints,
    pub watch: Watch,
    pub rescued_print: Option<Fingerprint>,
    pub shelter: Option<Shelter>,
    pub(crate) sheltered: Option<Sheltered>,
    pub is_sheltering: bool,
    pub(crate) saves: Saves,
    pub edition: u64,
    pub saves_signed: bool,
    pub has_text: Option<bool>,
}

pub fn next_edition() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Reader {
    pub fn start(
        opened: Opened,
        path: &Path,
        frame: Frame,
        reading: Option<Reading>,
        preferences: &Preferences,
    ) -> (Self, UnboundedReceiver<Update>) {
        let Opened {
            document,
            mut pages,
            renderer,
            turned,
            album,
            updates,
            stamp,
        } = opened;
        let (layout, turns) = reading
            .map_or((preferences.opening_layout, Turns::None), |reading| {
                (reading.layout, reading.turns)
            });
        if (layout, turns) != (pages.layout(), pages.turns()) {
            pages = pages.rearranged(layout, turns);
            turned.begin(turns);
        }
        let viewport = first_viewport(frame, reading, preferences.opening_zoom, &pages);
        let reader = Self {
            drawn_zoom: viewport.zoom(),
            texts: text_layers(&document, &renderer),
            document,
            pages,
            viewport,
            renderer,
            turned,
            album,
            unturned: RefCell::default(),
            whirl: None,
            contents: Vec::new(),
            links: HashMap::new(),
            known: HashSet::new(),
            preparing: HashSet::new(),
            attempted: HashSet::new(),
            prepared: 0..0,
            selection: None,
            selected_layers: Vec::new(),
            finding: None,
            recognition: None,
            is_recognized_soon: false,
            zoom_changed_at: None,
            heads_down: true,
            last_zoom: 0.0,
            last_depth: 0.0,
            path: path.to_owned(),
            is_recovered: false,
            edits: None,
            is_prepared: false,
            facts: None,
            hints: Hints::default(),
            watch: Watch::new(Content::Opened, stamp),
            rescued_print: None,
            shelter: None,
            sheltered: None,
            is_sheltering: false,
            saves: Saves::default(),
            edition: next_edition(),
            saves_signed: false,
            has_text: None,
        };
        (reader, updates)
    }

    pub fn is_changed(&self) -> bool {
        self.is_recovered || self.edits.as_ref().is_some_and(|edits| edits.is_changed())
    }

    pub fn file_size(&self) -> u64 {
        let opened = || self.document.pdf().data().as_ref().len() as u64;
        self.watch.length().unwrap_or_else(opened)
    }

    pub fn page(&self) -> usize {
        self.viewport.goal_page(&self.pages)
    }

    pub fn place_read(&self) -> Start {
        let page = self.page();
        let line = self.viewport.line_read_on(page, &self.pages) / PIXELS_PER_POINT;
        let is_upright = self.pages.turns() == Turns::None;
        Start {
            page,
            down: if is_upright {
                line as f32
            } else {
                f32::INFINITY
            },
        }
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

    pub fn all_pictures(&self) -> Vec<Picture> {
        let mut pictures = self.album.pictures();
        pictures.extend(self.turned.begin(self.pages.turns()));
        pictures
    }

    pub fn come_forward(&self) {
        self.renderer.set_memory_budget(FOREGROUND_MEMORY);
        self.recognize_in_front(true);
    }

    pub fn step_back(&self) {
        self.renderer.set_memory_budget(BACKGROUND_MEMORY);
        self.renderer.show(recto_render::View::default());
        self.recognize_in_front(false);
    }

    fn recognize_in_front(&self, is_in_front: bool) {
        if let Some(recognition) = &self.recognition {
            recognition.set_in_front(is_in_front);
        }
    }
}

pub fn text_layers(document: &Document, renderer: &Renderer<Picture>) -> TextLayers {
    match renderer.letters() {
        Some(letters) => {
            TextLayers::reading_letters_from(document.clone(), move |page| letters.on(page))
        }
        None => TextLayers::new(document.clone()),
    }
}

pub fn into_picture(pixels: Pixels) -> Picture {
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
    pub rescued: Option<Rescued>,
    pub loads: u64,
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
        let result = open_file(Path::new("/nowhere/at/all.pdf"), None, None);
        assert!(matches!(result, Err(Refusal::Failed(Trouble::Missing))));
    }
}
