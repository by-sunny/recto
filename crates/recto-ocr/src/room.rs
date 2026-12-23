use crate::engine::Failure;
use crate::helper::{Attention, Reader};
use crate::identity::{Digested, Identities};
use crate::models::ModelSource;
use crate::picture::Picture;
use crate::store::{Store, usual_folder};
use crate::survey::may_hold_unread_text;
use recto_document::PageSize;
use recto_render::{Annotations, Renderer, Settings};
use recto_text::{RecognizedLine, SearchWatch, TextLayers, Unread};
use std::collections::HashMap;
use std::io;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};
use thread_priority::{ThreadPriority, set_current_thread_priority};

const POINTS_PER_INCH: f32 = 72.0;
const DOTS_PER_INCH: f32 = 170.0;
const MOST_PIXELS: f32 = 12.0e6;
const FEWEST_PIXELS_PER_SIDE: f32 = 800.0;
const LARGEST_SCALE: f32 = 12.0;
const QUIET: Duration = Duration::from_millis(400);
const STACK: usize = 8 * 1024 * 1024;
const PROCESSORS_PER_THREAD: usize = 6;
const MOST_THREADS: usize = 3;
const PICTURE_MEMORY: usize = 4 * 1024 * 1024;
const DECORATION_SEEN_ON: u32 = 3;
const LONGEST_REST: Duration = Duration::from_secs(3);
const LONGEST_DRAWING: Duration = Duration::from_secs(180);
const BUSY_MACHINE: f32 = 2.5;
const LETTERS_OF_REAL_TEXT: usize = 40;
const LARGE_SHARE: f32 = 0.3;
const PAGES_OF_A_BOOK: usize = 8;
const PREFERENCE_FOR_LATER_PAGES: usize = 3;

#[derive(Debug, Clone)]
pub struct Setup {
    pub models: ModelSource,
    pub store: Option<PathBuf>,
    pub threads: usize,
}

impl Default for Setup {
    fn default() -> Self {
        let processors = thread::available_parallelism().map_or(1, usize::from);
        Self {
            models: ModelSource::default(),
            store: usual_folder(),
            threads: (processors / PROCESSORS_PER_THREAD).clamp(1, MOST_THREADS),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadingState {
    Checking,
    Reading,
    Finished,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub page: Option<usize>,
    pub read: usize,
    pub expected: usize,
    pub state: ReadingState,
}

#[derive(Clone)]
pub struct ReadingRoom {
    owner: Arc<Owner>,
}

#[must_use = "dropping it cancels the reading"]
pub struct Reading {
    owner: Arc<Owner>,
    case: Arc<Case>,
    _watch: Arc<SearchWatch>,
}

struct Owner {
    shared: Arc<Shared>,
    arrivals: Sender<Arc<Case>>,
    waiting: Mutex<Option<Receiver<Arc<Case>>>>,
}

struct Shared {
    models: ModelSource,
    threads: usize,
    store: Option<Store>,
    worker: OnceLock<Thread>,
    has_arrivals: AtomicBool,
    is_over: AtomicBool,
    opened: Instant,
    last_activity: AtomicU64,
}

struct Case {
    layers: TextLayers,
    password: Option<String>,
    report: Box<dyn Fn(Progress) + Send + Sync>,
    is_closed: AtomicBool,
    is_in_front: AtomicBool,
    searches_heard: AtomicU64,
    searches_followed: AtomicU64,
    times_forgotten: u64,
    visible: AtomicU64,
    counts: AtomicU64,
    state: AtomicU64,
}

impl ReadingRoom {
    pub fn open(setup: Setup) -> Self {
        let (arrivals, waiting) = channel();
        Self {
            owner: Arc::new(Owner {
                shared: Arc::new(Shared {
                    models: setup.models,
                    threads: setup.threads.max(1),
                    store: setup.store.map(Store::at),
                    worker: OnceLock::new(),
                    has_arrivals: AtomicBool::new(false),
                    is_over: AtomicBool::new(false),
                    opened: Instant::now(),
                    last_activity: AtomicU64::new(0),
                }),
                arrivals,
                waiting: Mutex::new(Some(waiting)),
            }),
        }
    }

    pub fn read(
        &self,
        layers: TextLayers,
        password: Option<String>,
        report: impl Fn(Progress) + Send + Sync + 'static,
    ) -> Reading {
        let shared = &self.owner.shared;
        let case = Arc::new(Case {
            layers,
            password,
            report: Box::new(report),
            is_closed: AtomicBool::new(false),
            is_in_front: AtomicBool::new(true),
            searches_heard: AtomicU64::new(0),
            searches_followed: AtomicU64::new(0),
            times_forgotten: shared.store.as_ref().map_or(0, Store::times_forgotten),
            visible: AtomicU64::new(pack(0, 1)),
            counts: AtomicU64::new(0),
            state: AtomicU64::new(ReadingState::Checking as u64),
        });
        let watch: Arc<SearchWatch> = {
            let (shared, case) = (Arc::downgrade(shared), Arc::downgrade(&case));
            Arc::new(move || {
                if let (Some(shared), Some(case)) = (shared.upgrade(), case.upgrade()) {
                    case.searches_heard.fetch_add(1, Ordering::AcqRel);
                    shared.wake_worker();
                }
            })
        };
        case.layers.watch_searches(&watch);
        let _ = self.owner.arrivals.send(Arc::clone(&case));
        shared.has_arrivals.store(true, Ordering::Release);
        self.owner.call_worker();
        Reading {
            owner: Arc::clone(&self.owner),
            case,
            _watch: watch,
        }
    }

    pub fn user_is_active(&self) {
        self.owner.shared.note_activity();
    }

    pub fn forget_everything(&self, when_done: impl FnOnce(io::Result<()>) + Send + 'static) {
        let shared = Arc::clone(&self.owner.shared);
        if let Some(store) = &shared.store {
            store.forget_open_documents();
        }
        let clear = move || {
            let store = shared.store.as_ref();
            when_done(store.map_or(Ok(()), Store::clear));
        };
        let _ = thread::Builder::new().spawn(clear);
    }
}

impl Reading {
    pub fn look_at(&self, visible: Range<usize>) {
        let limit = |page: usize| u32::try_from(page).unwrap_or(u32::MAX);
        let visible = pack(limit(visible.start), limit(visible.end));
        if self.case.visible.swap(visible, Ordering::AcqRel) != visible {
            self.owner.shared.wake_worker();
        }
    }

    pub fn user_is_active(&self) {
        self.owner.shared.note_activity();
    }

    pub fn set_in_front(&self, is_in_front: bool) {
        self.case.is_in_front.store(is_in_front, Ordering::Release);
        self.owner.shared.wake_worker();
    }

    pub fn progress(&self) -> Progress {
        self.case.progress(None)
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.case.is_closed.store(true, Ordering::Release);
        self.owner.shared.wake_worker();
    }
}

impl Owner {
    fn call_worker(&self) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(waiting) = waiting.take() {
            let shared = Arc::clone(&self.shared);
            let worker = thread::Builder::new()
                .name("recto-reader".to_owned())
                .stack_size(STACK)
                .spawn(move || Worker::new(shared, waiting).work());
            if let Ok(worker) = worker {
                self.shared.worker.get_or_init(|| worker.thread().clone());
            }
        }
        self.shared.wake_worker();
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.shared.is_over.store(true, Ordering::Release);
        self.shared.wake_worker();
    }
}

fn pack(first: u32, second: u32) -> u64 {
    u64::from(first) << 32 | u64::from(second)
}

fn unpack(both: u64) -> (usize, usize) {
    ((both >> 32) as usize, (both & 0xFFFF_FFFF) as usize)
}

impl Shared {
    fn wake_worker(&self) {
        if let Some(worker) = self.worker.get() {
            worker.unpark();
        }
    }

    fn note_activity(&self) {
        let now = self.opened.elapsed().as_millis() as u64;
        self.last_activity.store(now + 1, Ordering::Relaxed);
    }

    fn rest_needed(&self) -> Option<Duration> {
        let last = self.last_activity.load(Ordering::Relaxed);
        if last == 0 {
            return None;
        }
        let quiet_at = Duration::from_millis(last) + QUIET;
        quiet_at.checked_sub(self.opened.elapsed())
    }
}

impl Case {
    fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
    }

    fn is_in_front(&self) -> bool {
        self.is_in_front.load(Ordering::Acquire)
    }

    fn is_searched(&self) -> bool {
        self.searches_heard.load(Ordering::Acquire) > 0
    }

    fn is_behind(&self) -> bool {
        let followed = self.searches_followed.load(Ordering::Acquire);
        self.searches_heard.load(Ordering::Acquire) != followed
    }

    fn visible(&self) -> Range<usize> {
        let (start, end) = unpack(self.visible.load(Ordering::Acquire));
        start..end
    }

    fn wants_now(&self, page: usize) -> bool {
        self.is_searched() || self.visible().contains(&page)
    }

    fn progress(&self, page: Option<usize>) -> Progress {
        let is_behind = self.is_behind();
        let (read, expected) = unpack(self.counts.load(Ordering::Acquire));
        let states = [
            ReadingState::Checking,
            ReadingState::Reading,
            ReadingState::Finished,
            ReadingState::Unavailable,
        ];
        let state = self.state.load(Ordering::Acquire) as usize;
        let state = states.get(state).copied().unwrap_or(ReadingState::Checking);
        Progress {
            page,
            read,
            expected,
            state: if is_behind && state == ReadingState::Finished {
                ReadingState::Checking
            } else {
                state
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Unchecked,
    Unlikely,
    Unexplored,
    Later { is_large: bool },
    Waiting,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Task {
    Check(usize),
    Read(usize),
}

struct Pages {
    status: Vec<Status>,
    read: usize,
    expected: usize,
    is_unavailable: bool,
}

impl Pages {
    fn new(count: usize) -> Self {
        Self {
            status: vec![Status::Unchecked; count],
            read: 0,
            expected: 0,
            is_unavailable: false,
        }
    }

    fn open_waiting(&mut self, pages: Range<usize>, wants_small: bool) {
        let end = pages.end.min(self.status.len());
        let start = pages.start.min(end);
        for status in &mut self.status[start..end] {
            match *status {
                Status::Unexplored => *status = Status::Unchecked,
                Status::Unlikely if !wants_small => *status = Status::Unchecked,
                Status::Later { is_large } if is_large || wants_small => {
                    *status = Status::Waiting;
                    self.expected += 1;
                }
                _ => {}
            }
        }
    }

    fn reopen(&mut self, pages: impl IntoIterator<Item = usize>) {
        for page in pages {
            if let Some(status) = self.status.get_mut(page)
                && *status == Status::Unlikely
            {
                *status = Status::Unchecked;
            }
        }
    }

    fn state(&self) -> ReadingState {
        if self.is_unavailable {
            ReadingState::Unavailable
        } else if self.status.contains(&Status::Unchecked) {
            ReadingState::Checking
        } else if self.status.contains(&Status::Waiting) {
            ReadingState::Reading
        } else {
            ReadingState::Finished
        }
    }

    fn nearest(&self, wanted: Status, visible: &Range<usize>) -> Option<usize> {
        let distance = |page: usize| {
            if page >= visible.end {
                page - visible.end + 1
            } else {
                PREFERENCE_FOR_LATER_PAGES * visible.start.saturating_sub(page)
            }
        };
        self.status
            .iter()
            .enumerate()
            .filter(|&(_, status)| *status == wanted)
            .map(|(page, _)| page)
            .min_by_key(|&page| distance(page))
    }

    fn next_task(&self, visible: &Range<usize>) -> Option<Task> {
        let unchecked = self.nearest(Status::Unchecked, visible);
        if self.is_unavailable {
            return unchecked.map(Task::Check);
        }
        let waiting = self.nearest(Status::Waiting, visible);
        let is_visible = |page: &usize| visible.contains(page);
        waiting
            .filter(is_visible)
            .map(Task::Read)
            .or_else(|| unchecked.map(Task::Check))
            .or_else(|| waiting.map(Task::Read))
    }

    fn has_work_in(&self, visible: &Range<usize>) -> bool {
        let end = visible.end.min(self.status.len());
        let start = visible.start.min(end);
        !self.is_unavailable
            && self.status[start..end].iter().any(|status| {
                matches!(
                    status,
                    Status::Waiting
                        | Status::Unchecked
                        | Status::Unlikely
                        | Status::Unexplored
                        | Status::Later { is_large: true }
                )
            })
    }
}

struct File {
    case: Arc<Case>,
    pages: Pages,
    identities: Identities,
    known: HashMap<usize, Digested>,
    renderer: Option<Renderer<()>>,
    pictures: HashMap<u64, u32>,
    distrusts_fonts: bool,
    pages_of_text: usize,
    pages_of_pictures: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Unneeded,
    Unlikely,
    Unexplored,
    Later { is_large: bool },
    Waiting,
    Read,
    Impossible,
}

impl File {
    fn new(case: Arc<Case>) -> Self {
        let pages = Pages::new(case.layers.page_count());
        Self {
            case,
            pages,
            identities: Identities::default(),
            known: HashMap::new(),
            renderer: None,
            pictures: HashMap::new(),
            distrusts_fonts: false,
            pages_of_text: 0,
            pages_of_pictures: 0,
        }
    }

    fn is_book_of_real_text(&self) -> bool {
        self.pages_of_text >= PAGES_OF_A_BOOK && self.pages_of_pictures == 0
    }

    fn open_for_the_user(&mut self) {
        self.pages.open_waiting(self.case.visible(), false);
        if self.case.is_searched() {
            let all = 0..self.pages.status.len();
            self.pages.open_waiting(all, true);
            self.pages.reopen(self.case.layers.pages_found_unread());
        }
    }

    fn follow_the_user(&mut self) {
        let was_finished = self.pages.state() == ReadingState::Finished;
        let searches = self.case.searches_heard.load(Ordering::Acquire);
        let is_searched_again = self.case.is_behind();
        self.open_for_the_user();
        self.publish();
        let followed = &self.case.searches_followed;
        followed.store(searches, Ordering::Release);
        if is_searched_again || was_finished && self.pages.state() != ReadingState::Finished {
            self.report(self.case.progress(None));
        }
    }

    fn publish(&self) {
        let limit = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        let counts = pack(limit(self.pages.read), limit(self.pages.expected));
        self.case.counts.store(counts, Ordering::Release);
        let state = self.pages.state() as u64;
        self.case.state.store(state, Ordering::Release);
    }

    fn finish(&mut self, page: usize, outcome: Outcome) {
        let was_waiting = self.pages.status[page] == Status::Waiting;
        let is_counted = matches!(
            outcome,
            Outcome::Read | Outcome::Impossible | Outcome::Waiting
        );
        self.pages.expected += usize::from(is_counted && !was_waiting);
        self.pages.read += usize::from(is_counted && outcome != Outcome::Waiting);
        self.pages.status[page] = match outcome {
            Outcome::Unneeded | Outcome::Read | Outcome::Impossible => Status::Done,
            Outcome::Unlikely => Status::Unlikely,
            Outcome::Unexplored => Status::Unexplored,
            Outcome::Later { is_large } => Status::Later { is_large },
            Outcome::Waiting => Status::Waiting,
        };
        self.open_for_the_user();
        self.publish();
        let progress = self
            .case
            .progress((outcome == Outcome::Read).then_some(page));
        let is_news = match progress.state {
            ReadingState::Finished => true,
            ReadingState::Unavailable => outcome == Outcome::Read,
            _ => is_counted,
        };
        if is_news {
            self.report(progress);
        }
    }

    fn report(&self, progress: Progress) {
        if !self.case.is_closed() {
            (self.case.report)(progress);
        }
    }

    fn give_up(&mut self) {
        self.pages.is_unavailable = true;
        self.publish();
        self.report(self.case.progress(None));
    }

    fn remembered(&mut self, page: usize, store: Option<&Store>) -> Option<Vec<RecognizedLine>> {
        let store = store.filter(|_| self.case.password.is_none())?;
        let identity = self.identities.of_page(self.case.layers.document(), page)?;
        self.known.insert(page, identity);
        store.load(&identity)
    }

    fn check(&mut self, page: usize, store: Option<&Store>) -> Outcome {
        let layers = self.case.layers.clone();
        let is_ready = layers.get_if_ready(page);
        let wants_now = self.case.wants_now(page);
        if !(self.distrusts_fonts || is_ready.is_some() || wants_now) {
            if !may_hold_unread_text(layers.document(), page) {
                return Outcome::Unlikely;
            }
            if self.is_book_of_real_text() {
                return Outcome::Unexplored;
            }
        }
        let Some(layer) = is_ready.or_else(|| layers.get(page)) else {
            return Outcome::Unneeded;
        };
        let Some(unread) = layer.unread() else {
            self.pages_of_text += usize::from(layer.len() >= LETTERS_OF_REAL_TEXT);
            return Outcome::Unneeded;
        };
        if unread.has_unknown_letters && !self.distrusts_fonts {
            self.distrusts_fonts = true;
            self.pages.reopen(0..self.pages.status.len());
        }
        if unread.letters_beside >= LETTERS_OF_REAL_TEXT {
            self.pages_of_text += 1;
            return Outcome::Later {
                is_large: unread.share_of_page >= LARGE_SHARE,
            };
        }
        self.pages_of_pictures += 1;
        match self.remembered(page, store) {
            Some(lines) => {
                layers.add_recognized(page, &lines);
                Outcome::Read
            }
            None => Outcome::Waiting,
        }
    }
}

struct Worker {
    shared: Arc<Shared>,
    arrivals: Receiver<Arc<Case>>,
    files: Vec<File>,
    reader: Option<Reader>,
}

impl Worker {
    fn new(shared: Arc<Shared>, arrivals: Receiver<Arc<Case>>) -> Self {
        Self {
            shared,
            arrivals,
            files: Vec::new(),
            reader: None,
        }
    }

    fn work(mut self) {
        loop {
            self.follow_the_user();
            if self.shared.is_over.load(Ordering::Acquire) && self.files.is_empty() {
                return;
            }
            if let Some(rest) = self.shared.rest_needed() {
                thread::park_timeout(rest);
                continue;
            }
            let Some((file, task)) = self.next_task() else {
                self.put_everything_away();
                thread::park();
                continue;
            };
            let (Task::Check(page) | Task::Read(page)) = task;
            let attempt = catch_unwind(AssertUnwindSafe(|| match task {
                Task::Check(page) => {
                    let outcome = self.files[file].check(page, self.shared.store.as_ref());
                    self.files[file].finish(page, outcome);
                }
                Task::Read(page) => self.read(file, page),
            }));
            if attempt.is_err() {
                self.reader = None;
                self.files[file].renderer = None;
                self.files[file].finish(page, Outcome::Impossible);
            }
        }
    }

    fn follow_the_user(&mut self) {
        self.shared.has_arrivals.store(false, Ordering::Release);
        self.files.extend(self.arrivals.try_iter().map(File::new));
        self.files.retain(|file| !file.case.is_closed());
        for file in &mut self.files {
            file.follow_the_user();
        }
    }

    fn put_everything_away(&mut self) {
        self.reader = None;
        for file in &mut self.files {
            file.renderer = None;
        }
    }

    fn next_task(&self) -> Option<(usize, Task)> {
        let first = |is_wanted: &dyn Fn(&File, usize) -> bool| {
            let files = self.files.iter().enumerate().rev();
            files.into_iter().find_map(|(index, file)| {
                let task = file.pages.next_task(&file.case.visible())?;
                let (Task::Check(page) | Task::Read(page)) = task;
                is_wanted(file, page).then_some((index, task))
            })
        };
        first(&|file, page| file.case.is_in_front() && file.case.visible().contains(&page))
            .or_else(|| first(&|file, _| file.case.is_in_front()))
            .or_else(|| first(&|_, _| true))
    }

    fn read(&mut self, index: usize, page: usize) {
        let store = self.shared.store.as_ref();
        let file = &mut self.files[index];
        let layers = file.case.layers.clone();
        let layer = layers.get(page);
        let Some(unread) = layer.and_then(|layer| layer.unread().cloned()) else {
            file.finish(page, Outcome::Impossible);
            return;
        };
        if !file.known.contains_key(&page)
            && let Some(lines) = file.remembered(page, store)
        {
            layers.add_recognized(page, &lines);
            file.finish(page, Outcome::Read);
            return;
        }
        if is_decoration(&unread, &file.pictures) {
            file.finish(page, Outcome::Impossible);
            return;
        }
        if self.reader.is_none() {
            self.reader = Reader::open(&self.shared.models, self.shared.threads);
        }
        let Some(mut reader) = self.reader.take() else {
            file.give_up();
            return;
        };
        if file.renderer.is_none() {
            file.renderer = quiet_renderer(&file.case);
        }
        let result = {
            let (shared, files) = (&*self.shared, &self.files);
            let attention = || attention_for(shared, files, index, page);
            draw(&files[index], page, &attention).and_then(|(picture, pixels_per_point)| {
                reader.read(&picture, pixels_per_point, &unread.areas, &attention)
            })
        };
        let slowness = reader.slowness();
        let file = &mut self.files[index];
        match result {
            Ok(lines) => {
                for picture in &unread.pictures {
                    *file.pictures.entry(*picture).or_default() += 1;
                }
                if !file.case.is_closed() {
                    if let (Some(store), Some(identity)) = (store, file.known.get(&page)) {
                        let since = file.case.times_forgotten;
                        let _ = store.save_unless_forgotten_since(since, identity, &lines);
                    }
                    layers.add_recognized(page, &lines);
                }
                file.finish(page, Outcome::Read);
            }
            Err(Failure::Cancelled) => {
                self.reader = Some(reader).filter(|reader| !reader.is_lost());
                return;
            }
            Err(_) => file.finish(page, Outcome::Impossible),
        }
        self.reader = Some(reader).filter(|reader| !reader.is_lost());
        if slowness > BUSY_MACHINE && self.next_task().is_some() {
            thread::park_timeout(LONGEST_REST.mul_f32((slowness / 20.0).min(1.0)));
        }
    }
}

fn attention_for(shared: &Shared, files: &[File], index: usize, page: usize) -> Attention {
    let current = &files[index].case;
    let is_in_sight = current.is_in_front() && current.visible().contains(&page);
    let has_more_urgent_page = || {
        shared.has_arrivals.load(Ordering::Acquire)
            || files.iter().any(|file| {
                file.case.is_in_front()
                    && !file.case.is_closed()
                    && file.pages.has_work_in(&file.case.visible())
            })
    };
    let is_searched_elsewhere = files.iter().enumerate().any(|(other, file)| {
        other != index && file.case.is_in_front() && !file.case.is_closed() && file.case.is_behind()
    });
    if current.is_closed() || is_searched_elsewhere || !is_in_sight && has_more_urgent_page() {
        return Attention::Stop;
    }
    let rest = shared.rest_needed();
    rest.map_or(Attention::GoOn, Attention::Rest)
}

fn quiet_renderer(case: &Case) -> Option<Renderer<()>> {
    let document = case.layers.document().clone();
    let settings = Settings {
        memory_budget: PICTURE_MEMORY,
        painters: 1,
        is_quiet: true,
        drawing_time_limit: LONGEST_DRAWING,
        ..Settings::default()
    };
    let start = move || {
        let _ = set_current_thread_priority(ThreadPriority::Min);
        let renderer = Renderer::start(document, settings, |_| (), |_| ());
        renderer.set_annotations(Annotations::Hidden);
        renderer
    };
    let starting = thread::Builder::new().spawn(start).ok()?;
    starting.join().ok()
}

fn is_decoration(unread: &Unread, seen: &HashMap<u64, u32>) -> bool {
    !unread.pictures.is_empty()
        && !unread.has_unknown_letters
        && unread.pictures.iter().all(|picture| {
            seen.get(picture)
                .is_some_and(|&count| count >= DECORATION_SEEN_ON)
        })
}

fn scale_for(size: PageSize) -> f32 {
    let (width, height) = (size.width.max(1.0), size.height.max(1.0));
    let usual = DOTS_PER_INCH / POINTS_PER_INCH;
    let enlarged = (FEWEST_PIXELS_PER_SIDE / width.max(height)).min(LARGEST_SCALE);
    usual
        .max(enlarged)
        .min((MOST_PIXELS / (width * height)).sqrt())
}

fn draw(
    file: &File,
    page: usize,
    attention: &dyn Fn() -> Attention,
) -> Result<(Picture, f32), Failure> {
    let size = file.case.layers.document().page_size(page);
    let size = size.ok_or(Failure::Undrawable)?;
    let renderer = file.renderer.as_ref().ok_or(Failure::Undrawable)?;
    let drawn = renderer
        .print(page, scale_for(size) * POINTS_PER_INCH)
        .ok_or(Failure::Undrawable)?;
    let (width, height) = (drawn.width(), drawn.height());
    let pixels = u64::from(width) * u64::from(height);
    if pixels > (MOST_PIXELS * 1.5) as u64 {
        return Err(Failure::Undrawable);
    }
    let mut rgb = Vec::with_capacity(pixels as usize * 3);
    for band in drawn {
        if matches!(attention(), Attention::Stop) {
            return Err(Failure::Cancelled);
        }
        let band = band.map_err(|_| Failure::Undrawable)?;
        for pixel in band.pixels.bgra.as_chunks::<4>().0 {
            rgb.extend([pixel[2], pixel[1], pixel[0]]);
        }
    }
    let picture = Picture::from_rgb(width, height, rgb).ok_or(Failure::Undrawable)?;
    Ok((picture, width as f32 / size.width.max(f32::MIN_POSITIVE)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(status: &str) -> Pages {
        Pages {
            status: status
                .chars()
                .map(|letter| match letter {
                    'u' => Status::Unchecked,
                    'w' => Status::Waiting,
                    'l' => Status::Later { is_large: false },
                    'L' => Status::Later { is_large: true },
                    'x' => Status::Unexplored,
                    'n' => Status::Unlikely,
                    _ => Status::Done,
                })
                .collect(),
            ..Pages::new(0)
        }
    }

    #[test]
    fn visible_pages_come_first_then_checks_then_the_nearest_pages() {
        let next = |status: &str, visible: Range<usize>| pages(status).next_task(&visible);
        assert_eq!(next("uuuwu", 3..4), Some(Task::Read(3)));
        assert_eq!(next("uuwuu", 3..4), Some(Task::Check(3)));
        assert_eq!(next("uwwdu", 3..4), Some(Task::Check(4)));
        assert_eq!(next("wwwdww", 3..4), Some(Task::Read(4)));
        assert_eq!(next("wwwddd", 3..4), Some(Task::Read(2)));
        assert_eq!(next("dddd", 1..2), None);
        assert_eq!(next("", 0..1), None);
        assert_eq!(next("wd", 5..9), Some(Task::Read(0)));
    }

    #[test]
    fn pictures_beside_real_text_wait_for_a_search_or_a_look() {
        let mut waiting = pages("lLdLl");
        assert_eq!(waiting.next_task(&(0..2)), None);
        assert_eq!(waiting.state(), ReadingState::Finished);
        assert!(waiting.has_work_in(&(0..2)) && !waiting.has_work_in(&(4..9)));
        waiting.open_waiting(0..2, false);
        assert_eq!(waiting.next_task(&(0..2)), Some(Task::Read(1)));
        assert_eq!(waiting.expected, 1);
        waiting.open_waiting(0..5, true);
        assert_eq!(waiting.expected, 4);
        assert_eq!(waiting.state(), ReadingState::Reading);

        let mut unexplored = pages("xxx");
        assert_eq!(unexplored.next_task(&(1..2)), None);
        unexplored.open_waiting(1..2, false);
        assert_eq!(unexplored.next_task(&(1..2)), Some(Task::Check(1)));
        unexplored.open_waiting(0..99, true);
        assert_eq!(unexplored.status, [Status::Unchecked; 3]);
    }

    #[test]
    fn unlikely_pages_are_looked_at_when_somebody_sees_or_finds_them() {
        let mut unlikely = pages("nnnn");
        assert_eq!(unlikely.state(), ReadingState::Finished);
        unlikely.open_waiting(0..4, true);
        assert_eq!(unlikely.next_task(&(0..1)), None);
        unlikely.open_waiting(1..2, false);
        assert_eq!(unlikely.next_task(&(1..2)), Some(Task::Check(1)));
        unlikely.reopen([3, 9]);
        assert_eq!(unlikely.status[2..], [Status::Unlikely, Status::Unchecked]);
    }

    #[test]
    fn counts_and_ranges_survive_being_packed() {
        for (first, second) in [(0, 0), (1, 2), (u32::MAX, 7), (5, u32::MAX)] {
            assert_eq!(
                unpack(pack(first, second)),
                (first as usize, second as usize)
            );
        }
    }

    #[test]
    fn pictures_stay_within_their_limits() {
        let size = |width, height| PageSize { width, height };
        assert!((scale_for(size(595.0, 842.0)) - 170.0 / 72.0).abs() < 0.001);
        for (width, height) in [
            (1.0, 1.0),
            (14_400.0, 14_400.0),
            (3.0, 14_400.0),
            (0.0, 5.0),
        ] {
            let scale = scale_for(size(width, height));
            let pixels = width.max(1.0) * height.max(1.0) * scale * scale;
            assert!(
                scale > 0.0 && pixels <= MOST_PIXELS * 1.01,
                "{width} {height}"
            );
        }
    }
}
