use crate::build::build_layer;
use crate::glyphs::{Limits, PageGlyphs, collect_glyphs};
use crate::guard::FontGuard;
use crate::layer::TextLayer;
use crate::letters::{pack_letters, unpack_letters};
use crate::packing::{pack_lines, unpack_lines};
use crate::recognized::{RecognizedLine, add_recognized};
use hayro_interpret::InterpreterCache;
use recto_document::Document;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};

const DEFAULT_MEMORY_LIMIT: usize = 128 * 1024 * 1024;
const PAGES_PER_INTERPRETER_CACHE: usize = 64;
const MOST_RECOGNIZED_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone)]
pub struct TextLayers {
    shared: Arc<Shared>,
}

type LetterSource = dyn Fn(usize) -> Option<Vec<u8>> + Send + Sync;

struct Shared {
    document: Document,
    letters: Option<Box<LetterSource>>,
    limits: Limits,
    memory_limit: usize,
    store: Mutex<Store>,
    finished: Condvar,
    recognized: Mutex<Recognized>,
    unread: Mutex<BTreeSet<usize>>,
    listeners: Mutex<Vec<Weak<Listener>>>,
    search_watch: Mutex<Option<Weak<SearchWatch>>>,
}

#[derive(Default)]
struct Recognized {
    pages: HashMap<usize, Arc<[u8]>>,
    bytes: usize,
}

impl Recognized {
    fn keep(&mut self, page: usize, lines: &[RecognizedLine]) -> bool {
        let former = self.pages.remove(&page).map_or(0, |former| former.len());
        self.bytes -= former;
        let packed = if lines.iter().all(RecognizedLine::is_usable) {
            pack_lines(lines)
        } else {
            let usable: Vec<RecognizedLine> = lines
                .iter()
                .filter(|line| line.is_usable())
                .cloned()
                .collect();
            pack_lines(&usable)
        };
        if self.bytes + packed.len() > MOST_RECOGNIZED_BYTES {
            return false;
        }
        self.bytes += packed.len();
        self.pages.insert(page, packed.into());
        true
    }
}

pub type SearchWatch = dyn Fn() + Send + Sync;

pub(crate) type Listener = dyn Fn(usize) + Send + Sync;

#[derive(Default)]
struct Store {
    layers: HashMap<usize, Stored>,
    by_age: BTreeMap<u64, usize>,
    in_progress: HashSet<usize>,
    clock: u64,
    memory: usize,
}

struct Stored {
    layer: Arc<TextLayer>,
    memory: usize,
    last_used: u64,
}

pub(crate) struct Reader<'d> {
    layers: &'d TextLayers,
    pages: PageReader<'d>,
}

pub struct PageReader<'d> {
    document: &'d Document,
    limits: Limits,
    cache: InterpreterCache<'d>,
    guard: FontGuard,
    pages_read: usize,
}

impl<'d> PageReader<'d> {
    pub fn new(document: &'d Document) -> Self {
        Self::with_limits(document, Limits::default())
    }

    fn with_limits(document: &'d Document, limits: Limits) -> Self {
        Self {
            document,
            limits,
            cache: InterpreterCache::new(),
            guard: FontGuard::default(),
            pages_read: 0,
        }
    }

    pub fn letters(&mut self, page: usize) -> Vec<u8> {
        pack_letters(&self.collect(page).unwrap_or_default())
    }

    pub(crate) fn collect(&mut self, page: usize) -> Option<PageGlyphs> {
        let pdf_page = self.document.pdf().pages().get(page)?;
        let geometry = self.document.geometry(page)?;
        if !self.guard.accepts(pdf_page.resources()) {
            return Some(PageGlyphs::default());
        }
        if self.pages_read >= PAGES_PER_INTERPRETER_CACHE {
            self.forget_fonts();
        }
        self.pages_read += 1;
        let glyphs = collect_glyphs(pdf_page, geometry, &self.cache, &self.limits);
        if !glyphs.complete {
            self.forget_fonts();
        }
        Some(glyphs)
    }

    fn forget_fonts(&mut self) {
        self.cache = InterpreterCache::new();
        self.pages_read = 0;
    }
}

struct Claim<'s> {
    shared: &'s Shared,
    page: usize,
}

impl TextLayers {
    pub fn new(document: Document) -> Self {
        Self::with_memory_limit(document, DEFAULT_MEMORY_LIMIT)
    }

    pub fn with_memory_limit(document: Document, bytes: usize) -> Self {
        Self::with_limits(document, bytes, Limits::default())
    }

    pub fn reading_letters_from(
        document: Document,
        letters: impl Fn(usize) -> Option<Vec<u8>> + Send + Sync + 'static,
    ) -> Self {
        let letters: Box<LetterSource> = Box::new(letters);
        Self::assembled(
            document,
            Some(letters),
            DEFAULT_MEMORY_LIMIT,
            Limits::default(),
        )
    }

    pub(crate) fn with_limits(document: Document, memory_limit: usize, limits: Limits) -> Self {
        Self::assembled(document, None, memory_limit, limits)
    }

    fn assembled(
        document: Document,
        letters: Option<Box<LetterSource>>,
        memory_limit: usize,
        limits: Limits,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                document,
                letters,
                limits,
                memory_limit,
                store: Mutex::default(),
                finished: Condvar::new(),
                recognized: Mutex::default(),
                unread: Mutex::default(),
                listeners: Mutex::default(),
                search_watch: Mutex::default(),
            }),
        }
    }

    pub fn document(&self) -> &Document {
        &self.shared.document
    }

    pub fn page_count(&self) -> usize {
        self.shared.document.page_count()
    }

    pub fn get(&self, page: usize) -> Option<Arc<TextLayer>> {
        self.reader().get(page)
    }

    pub fn get_if_ready(&self, page: usize) -> Option<Arc<TextLayer>> {
        self.shared.lock().touch(page)
    }

    pub fn memory_used(&self) -> usize {
        self.shared.lock().memory
    }

    pub fn add_recognized(&self, page: usize, lines: &[RecognizedLine]) -> bool {
        if page >= self.page_count() {
            return false;
        }
        let claim = self.shared.claim(page);
        if !guarded(&self.shared.recognized).keep(page, lines) {
            return false;
        }
        let layer = self.reader().read(page).map(Arc::new);
        if let Some(layer) = layer {
            self.shared
                .lock()
                .insert(page, &layer, self.shared.memory_limit);
        }
        drop(claim);
        let listeners: Vec<Arc<Listener>> = {
            let mut listeners = guarded(&self.shared.listeners);
            listeners.retain(|listener| listener.strong_count() > 0);
            listeners.iter().filter_map(Weak::upgrade).collect()
        };
        for listener in listeners {
            listener(page);
        }
        true
    }

    pub fn is_recognized(&self, page: usize) -> bool {
        guarded(&self.shared.recognized).pages.contains_key(&page)
    }

    pub fn pages_found_unread(&self) -> Vec<usize> {
        guarded(&self.shared.unread).iter().copied().collect()
    }

    pub fn watch_searches(&self, watch: &Arc<SearchWatch>) {
        *guarded(&self.shared.search_watch) = Some(Arc::downgrade(watch));
        let is_searching = guarded(&self.shared.listeners)
            .iter()
            .any(|listener| listener.strong_count() > 0);
        if is_searching {
            watch();
        }
    }

    pub(crate) fn announce_search(&self) {
        let watch = guarded(&self.shared.search_watch)
            .as_ref()
            .and_then(Weak::upgrade);
        if let Some(watch) = watch {
            watch();
        }
    }

    pub(crate) fn listen(&self, listener: &Arc<Listener>) {
        guarded(&self.shared.listeners).push(Arc::downgrade(listener));
    }

    pub(crate) fn reader(&self) -> Reader<'_> {
        Reader {
            layers: self,
            pages: PageReader::with_limits(&self.shared.document, self.shared.limits),
        }
    }
}

impl<'d> Reader<'d> {
    pub(crate) fn get(&mut self, page: usize) -> Option<Arc<TextLayer>> {
        let shared: &'d Shared = &self.layers.shared;
        if page >= shared.document.page_count() {
            return None;
        }
        let mut store = shared.lock();
        loop {
            if let Some(layer) = store.touch(page) {
                return Some(layer);
            }
            if store.in_progress.insert(page) {
                break;
            }
            store = shared
                .finished
                .wait(store)
                .unwrap_or_else(PoisonError::into_inner);
        }
        drop(store);
        let claim = Claim { shared, page };
        let layer = Arc::new(self.read(page)?);
        shared.lock().insert(page, &layer, shared.memory_limit);
        drop(claim);
        Some(layer)
    }

    fn read(&mut self, page: usize) -> Option<TextLayer> {
        let shared: &'d Shared = &self.layers.shared;
        let geometry = shared.document.geometry(page)?;
        let mut glyphs = match &shared.letters {
            Some(letters) => letters(page)
                .and_then(|packed| unpack_letters(&packed))
                .unwrap_or_default(),
            None => self.pages.collect(page)?,
        };
        if glyphs.unread.is_some() {
            guarded(&shared.unread).insert(page);
        }
        let recognized = guarded(&shared.recognized).pages.get(&page).cloned();
        if let Some(lines) = recognized.and_then(|packed| unpack_lines(&packed)) {
            add_recognized(&mut glyphs, &lines, geometry.size());
        }
        Some(build_layer(&glyphs))
    }
}

fn guarded<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Store> {
        guarded(&self.store)
    }

    fn claim(&self, page: usize) -> Claim<'_> {
        let mut store = self.lock();
        while !store.in_progress.insert(page) {
            store = self
                .finished
                .wait(store)
                .unwrap_or_else(PoisonError::into_inner);
        }
        Claim { shared: self, page }
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.shared.lock().in_progress.remove(&self.page);
        self.shared.finished.notify_all();
    }
}

impl Store {
    fn touch(&mut self, page: usize) -> Option<Arc<TextLayer>> {
        let stored = self.layers.get_mut(&page)?;
        self.by_age.remove(&stored.last_used);
        self.clock += 1;
        stored.last_used = self.clock;
        self.by_age.insert(self.clock, page);
        Some(Arc::clone(&stored.layer))
    }

    fn insert(&mut self, page: usize, layer: &Arc<TextLayer>, memory_limit: usize) {
        let memory = layer.memory();
        if let Some(former) = self.layers.remove(&page) {
            self.memory -= former.memory;
            self.by_age.remove(&former.last_used);
        }
        if memory > memory_limit {
            return;
        }
        while self.memory + memory > memory_limit {
            let Some((_, oldest)) = self.by_age.pop_first() else {
                break;
            };
            if let Some(removed) = self.layers.remove(&oldest) {
                self.memory -= removed.memory;
            }
        }
        self.clock += 1;
        self.memory += memory;
        self.by_age.insert(self.clock, page);
        self.layers.insert(
            page,
            Stored {
                layer: Arc::clone(layer),
                memory,
                last_used: self.clock,
            },
        );
    }
}

#[cfg(test)]
#[path = "../tests/support/mod.rs"]
pub(crate) mod support;

#[cfg(test)]
mod tests {
    use super::support::{SERIF, document, nested_forms, put};
    use super::*;
    use std::thread;
    use std::time::{Duration, Instant};

    fn pages(count: usize) -> Document {
        document(
            (0..count)
                .map(|page| put(SERIF, 10.0, 50.0, 100.0, &format!("Text of page {page}")).into())
                .collect(),
        )
    }

    #[test]
    fn layers_are_built_once_and_shared() {
        let layers = TextLayers::new(pages(3));
        assert!(layers.get_if_ready(1).is_none());
        let first = layers.get(1).unwrap();
        assert!(Arc::ptr_eq(&first, &layers.get(1).unwrap()));
        assert!(Arc::ptr_eq(
            &first,
            &layers.clone().get_if_ready(1).unwrap()
        ));
        assert!(layers.get(3).is_none());
    }

    #[test]
    fn the_memory_limit_removes_the_oldest_layers() {
        let document = pages(10);
        let one = TextLayers::new(document.clone()).get(0).unwrap().memory();
        let layers = TextLayers::with_memory_limit(document, one * 7 / 2);
        for page in [0, 1, 2] {
            layers.get(page);
        }
        layers.get(0);
        layers.get(3);
        let ready: Vec<usize> = (0..10)
            .filter(|&page| layers.get_if_ready(page).is_some())
            .collect();
        assert_eq!(ready, [0, 2, 3]);
        for page in 0..10 {
            layers.get(page);
            assert!(layers.memory_used() <= one * 7 / 2);
        }
    }

    #[test]
    fn a_layer_larger_than_the_limit_is_still_delivered() {
        let layers = TextLayers::with_memory_limit(pages(2), 10);
        assert_eq!(layers.get(1).unwrap().text(), "Text of page 1");
        assert_eq!(layers.memory_used(), 0);
    }

    #[test]
    fn threads_asking_for_the_same_page_share_the_work() {
        let layers = TextLayers::new(pages(20));
        let results: Vec<Vec<Arc<TextLayer>>> = thread::scope(|scope| {
            let workers: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        (0..20)
                            .filter_map(|page| layers.get(page))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .collect()
        });
        for page in 0..20 {
            assert!(
                results
                    .iter()
                    .all(|r| Arc::ptr_eq(&r[page], &results[0][page]))
            );
        }
    }

    #[test]
    fn forms_that_multiply_are_cut_off() {
        let open = |calls| {
            let document = Document::from_bytes(nested_forms(calls), None).unwrap();
            let limits = Limits {
                duration: Duration::from_millis(200),
                ..Limits::default()
            };
            TextLayers::with_limits(document, DEFAULT_MEMORY_LIMIT, limits)
        };
        let small = open(1).get(0).unwrap();
        assert!(small.is_complete());
        assert_eq!(small.text(), "deep");

        let started = Instant::now();
        let bomb = open(12);
        assert!(!bomb.get(0).unwrap().is_complete());
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(bomb.get_if_ready(0).is_some());
    }

    #[test]
    fn limits_cut_a_page_short_instead_of_failing() {
        let text = "many letters ".repeat(20);
        let content: String = (0..50)
            .map(|row| put(SERIF, 6.0, 10.0, 20.0 + 8.0 * row as f32, &text))
            .collect();
        let document = document(vec![content.into()]);
        let tight = [
            Limits {
                glyphs: 1_000,
                ..Limits::default()
            },
            Limits {
                drawing_operations: 10,
                ..Limits::default()
            },
        ];
        for limits in tight {
            let layers = TextLayers::with_limits(document.clone(), DEFAULT_MEMORY_LIMIT, limits);
            let layer = layers.get(0).unwrap();
            assert!(!layer.is_complete());
            assert!(layer.len() > 500 && layer.len() < 5_000, "{}", layer.len());
        }
        let hurried = Limits {
            duration: Duration::ZERO,
            ..Limits::default()
        };
        let layers = TextLayers::with_limits(document, DEFAULT_MEMORY_LIMIT, hurried);
        assert!(layers.get(0).is_some());
    }
}
