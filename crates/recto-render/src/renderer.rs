use crate::colors::ReadingColors;
use crate::director::{Board, DOCUMENT_COPIES, Director, Limits, Message, Shared, Update};
use crate::failure::Failure;
use crate::job::{Look, Sheet};
use crate::library::Library;
use crate::pixels::Pixels;
use crate::plan::{PageArea, View};
use crate::print::{PRINT_EDGE_LIMIT, PrintedPage};
use crate::raster::Raster;
use crate::station::Equipment;
use crate::store::{Placement, Store};
use recto_document::Document;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const MEGABYTE: usize = 1024 * 1024;
const POINTS_PER_INCH: f32 = 72.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub password: Option<String>,
    pub memory_budget: usize,
    pub drawing_memory_limit: usize,
    pub drawing_time_limit: Duration,
    pub painters: usize,
}

impl Default for Settings {
    fn default() -> Self {
        let processors = thread::available_parallelism().map_or(2, usize::from);
        Self {
            password: None,
            memory_budget: 256 * MEGABYTE,
            drawing_memory_limit: 1024 * MEGABYTE,
            drawing_time_limit: Duration::from_secs(15),
            painters: (processors / 2).clamp(2, 6),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Annotations {
    #[default]
    Drawn,
    Hidden,
    HiddenOn(HashSet<usize>),
}

impl Annotations {
    pub(crate) fn drawn_on(&self, page: usize) -> bool {
        match self {
            Self::Drawn => true,
            Self::Hidden => false,
            Self::HiddenOn(pages) => !pages.contains(&page),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PagePictures<I> {
    pub placements: Vec<Placement<I>>,
    pub state: PageState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageState {
    Complete,
    Drawing,
    Failed(Failure),
}

pub struct Renderer<I> {
    shared: Arc<Shared<I>>,
    director: Sender<Message>,
}

impl<I: Clone + Send + 'static> Renderer<I> {
    pub fn start(
        document: Document,
        settings: Settings,
        into_image: impl Fn(Pixels) -> I + Send + 'static,
        on_update: impl Fn(Update) + Send + 'static,
    ) -> Self {
        let document_bytes = document.pdf().data().as_ref().len() as u64;
        let shared = Arc::new(Shared {
            board: Mutex::new(Board {
                view: View::default(),
                colors: None,
                annotations: Annotations::default(),
                budget: settings.memory_budget,
                store: Store::new(settings.memory_budget),
                failures: HashMap::new(),
                library: Arc::new(Library::new(document)),
            }),
        });
        let (director, inbox) = channel();
        let listener = director.clone();
        let equipment = Equipment {
            password: settings.password,
            painters: settings.painters.max(1),
            memory_limit: settings.drawing_memory_limit as u64
                + document_bytes * (DOCUMENT_COPIES + 1),
            listener: Arc::new(move |id, event| {
                let _ = listener.send(Message::Station(id, event));
            }),
        };
        let limits = Limits {
            painters: settings.painters.max(1),
            time: settings.drawing_time_limit,
            renewal_growth: (settings.drawing_memory_limit / 3) as u64,
        };
        let board = shared.clone();
        let _ = thread::Builder::new()
            .name("recto-director".into())
            .spawn(move || {
                Director::new(
                    board,
                    equipment,
                    limits,
                    Box::new(into_image),
                    Box::new(on_update),
                )
                .run(&inbox);
            });
        Self { shared, director }
    }

    pub fn document(&self) -> Document {
        self.shared.board().library.document().clone()
    }

    pub fn replace_document(&self, document: Document, changed_pages: &[usize]) {
        let mut board = self.shared.board();
        let changed = Arc::make_mut(&mut board.library).replace(document, changed_pages);
        for page in changed {
            board.failures.remove(&page);
        }
        drop(board);
        self.announce_change();
    }

    pub fn substitute_page(&self, page: usize, document: Option<Document>) {
        let mut board = self.shared.board();
        Arc::make_mut(&mut board.library).substitute(page, document);
        board.failures.remove(&page);
        drop(board);
        self.announce_change();
    }

    pub fn show(&self, view: View) {
        let mut board = self.shared.board();
        if board.view != view {
            board.view = view;
            drop(board);
            self.announce_change();
        }
    }

    pub fn set_colors(&self, colors: Option<ReadingColors>) {
        let mut board = self.shared.board();
        if board.colors != colors {
            board.colors = colors;
            drop(board);
            self.announce_change();
        }
    }

    pub fn set_annotations(&self, annotations: Annotations) {
        let mut board = self.shared.board();
        if board.annotations != annotations {
            board.annotations = annotations;
            drop(board);
            self.announce_change();
        }
    }

    pub fn set_memory_budget(&self, bytes: usize) {
        self.shared.board().budget = bytes;
        self.announce_change();
    }

    pub fn memory_used(&self) -> usize {
        self.shared.board().store.used()
    }

    pub fn pictures(&self, wanted: PageArea) -> PagePictures<I> {
        self.find(wanted, false)
    }

    pub fn blurred(&self, wanted: PageArea) -> PagePictures<I> {
        self.find(wanted, true)
    }

    fn find(&self, wanted: PageArea, behind_glass: bool) -> PagePictures<I> {
        let mut board = self.shared.board();
        let Some(size) = board.library.page_size(wanted.page) else {
            return PagePictures {
                placements: Vec::new(),
                state: PageState::Failed(Failure::Damaged),
            };
        };
        let raster = Raster::at_scale(size, wanted.scale);
        let sheet = Sheet {
            raster,
            look: Look {
                frost: behind_glass.then(|| board.view.glass.frost()),
                ..board.look(wanted.page)
            },
        };
        let failure = board.failures.get(&wanted.page).copied();
        let (placements, complete) = board.store.best_for(wanted.page, size, wanted.area, sheet);
        let state = match failure {
            _ if complete => PageState::Complete,
            Some(failure) => PageState::Failed(failure),
            None => PageState::Drawing,
        };
        PagePictures { placements, state }
    }

    pub fn thumbnail(&self, page: usize) -> Option<I> {
        let mut board = self.shared.board();
        let look = board.look(page);
        board.store.thumbnail(page, look)
    }

    pub fn failure(&self, page: usize) -> Option<Failure> {
        self.shared.board().failures.get(&page).copied()
    }

    pub fn retry(&self, page: usize) {
        let _ = self.director.send(Message::Retry(page));
    }

    pub fn take_evicted(&self) -> Vec<I> {
        self.shared.board().store.take_evicted()
    }

    pub fn print(&self, page: usize, dots_per_inch: f32) -> Option<PrintedPage> {
        let board = self.shared.board();
        let document = board.library.current().clone();
        let size = document.1.page_size(page)?;
        let raster = Raster::at_scale(size, dots_per_inch / POINTS_PER_INCH);
        let raster = if raster.width.max(raster.height) > PRINT_EDGE_LIMIT {
            Raster::fitting(size, PRINT_EDGE_LIMIT)
        } else {
            raster
        };
        let look = Look {
            colors: None,
            annotations: board.annotations.drawn_on(page),
            frost: None,
            edition: document.0,
        };
        let sheet = Sheet { raster, look };
        Some(PrintedPage::new(
            document,
            page,
            sheet,
            self.director.clone(),
        ))
    }

    fn announce_change(&self) {
        let _ = self.director.send(Message::Changed);
    }
}

impl<I> Drop for Renderer<I> {
    fn drop(&mut self) {
        let _ = self.director.send(Message::Stop);
    }
}
