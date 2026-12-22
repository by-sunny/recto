use crate::crew::{Audience, Crew, STACK_BYTES, Source};
use crate::job::{Edition, Job};
use crate::raster::PixelRect;
use crate::unwanted::Unwanted;
use crate::wire::{
    Assignment, NewDocument, Order, encode_failed, encode_finished, encode_picture, encode_ready,
    read_assignment, read_order,
};
use recto_document::Document;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::exit;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, Thread};
use std::time::Duration;

pub(crate) const ARGUMENT: &str = "--recto-draw-pages";
pub(crate) const OUT_OF_MEMORY: i32 = 86;
const REFUSED: i32 = 87;
const MEMORY_CHECK_INTERVAL: Duration = Duration::from_millis(5);

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

pub fn initialize() {
    if std::env::args_os().nth(1).as_deref() == Some(OsStr::new(ARGUMENT)) {
        exit(serve());
    }
    let own_program = if cfg!(target_os = "linux") {
        Ok(PathBuf::from("/proc/self/exe"))
    } else {
        std::env::current_exe()
    };
    if let Ok(path) = own_program {
        PROGRAM.get_or_init(|| path);
    }
}

#[doc(hidden)]
pub fn initialize_with(program: &Path) {
    PROGRAM.get_or_init(|| program.to_owned());
}

pub(crate) fn program() -> Option<&'static Path> {
    PROGRAM.get().map(PathBuf::as_path)
}

fn serve() -> i32 {
    std::panic::set_hook(Box::new(|_| {}));
    volunteer_for_low_memory_kill();
    let mut input = BufReader::new(io::stdin().lock());
    let Ok(output) = plain_output() else {
        return REFUSED;
    };
    let Ok(assignment) = read_assignment(&mut input) else {
        return REFUSED;
    };
    let watch = MemoryWatch::start(assignment.memory_limit);
    let printer = Arc::new(Printer {
        output: Mutex::new(output),
        unwanted: Unwanted::default(),
        watch,
    });
    printer.send(&encode_ready(memory_in_use()));
    let mut desk = Desk {
        assignment,
        printer,
        sources: HashMap::new(),
        crews: HashMap::new(),
    };
    while let Ok(order) = read_order(&mut input) {
        desk.handle(order);
    }
    0
}

struct Desk {
    assignment: Assignment,
    printer: Arc<Printer>,
    sources: HashMap<Edition, Arc<Source>>,
    crews: HashMap<Edition, Crew>,
}

impl Desk {
    fn handle(&mut self, order: Order) {
        match order {
            Order::Draw(job) => {
                self.printer.watch.expect_work();
                match self.crews.get(&job.document) {
                    Some(crew) => crew.submit(job),
                    None => self.printer.failed(&job),
                }
            }
            Order::Drop(job) => self.printer.unwanted.add(job),
            Order::Open(document) => self.open(document),
            Order::Close(edition) => {
                self.sources.remove(&edition);
                self.crews.remove(&edition);
            }
        }
    }

    fn open(&mut self, document: NewDocument) {
        let edition = document.edition;
        let password = self.assignment.password.clone();
        let former = document
            .shared_with
            .map(|(former, length)| (self.sources.get(&former).cloned(), length));
        let source = Source::new(Box::new(move || {
            let bytes = match former {
                None => document.rest,
                Some((former, length)) => {
                    let former = former?;
                    let former = former.document()?.pdf().data();
                    [former.as_ref().get(..length)?, &document.rest].concat()
                }
            };
            Document::from_bytes(bytes, password.as_deref()).ok()
        }));
        let crew = Crew::new(
            source.clone(),
            self.assignment.painters,
            self.printer.clone(),
        );
        self.sources.insert(edition, source.clone());
        self.crews.insert(edition, crew);
        let printer = self.printer.clone();
        printer.watch.expect_work();
        let opening = thread::Builder::new()
            .name("recto-opening".into())
            .stack_size(STACK_BYTES)
            .spawn(move || {
                source.document();
                printer.watch.work_is_done();
            });
        if opening.is_err() {
            self.printer.watch.work_is_done();
        }
    }
}

#[cfg(unix)]
fn plain_output() -> io::Result<File> {
    use std::os::fd::AsFd;
    Ok(File::from(io::stdout().as_fd().try_clone_to_owned()?))
}

#[cfg(windows)]
fn plain_output() -> io::Result<File> {
    use std::os::windows::io::AsHandle;
    Ok(File::from(io::stdout().as_handle().try_clone_to_owned()?))
}

fn volunteer_for_low_memory_kill() {
    if cfg!(target_os = "linux") {
        let _ = std::fs::write("/proc/self/oom_score_adj", "500");
    }
}

fn memory_in_use() -> u64 {
    memory_stats::memory_stats().map_or(0, |stats| stats.physical_mem as u64)
}

struct Printer {
    output: Mutex<File>,
    unwanted: Unwanted,
    watch: MemoryWatch,
}

impl Printer {
    fn send(&self, message: &[u8]) {
        let mut output = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        if output.write_all(message).is_err() {
            exit(0);
        }
    }
}

impl Audience for Arc<Printer> {
    fn still_wants(&self, job: &Job) -> bool {
        !self.unwanted.contains(job.id)
    }

    fn picture(&self, job: &Job, index: usize, region: PixelRect, canvas: &mut Vec<u8>) {
        thread_local! {
            static ENCODED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        }
        let look = job.sheet.look;
        let paper = look
            .frost
            .map(|frost| frost.canvas)
            .or(look.colors.map(|colors| colors.paper))
            .map_or([255; 4], |paper| [paper.blue, paper.green, paper.red, 255]);
        ENCODED.with_borrow_mut(|encoded| {
            encode_picture(encoded, job.id, index, region, paper, canvas);
            self.send(encoded);
        });
    }

    fn finished(&self, job: &Job, effort: Duration) {
        self.unwanted.forget(job.id);
        self.watch.work_is_done();
        self.send(&encode_finished(job.id, effort, memory_in_use()));
    }

    fn failed(&self, job: &Job) {
        self.unwanted.forget(job.id);
        self.watch.work_is_done();
        self.send(&encode_failed(job.id));
    }
}

struct MemoryWatch {
    running: Arc<AtomicUsize>,
    watcher: Option<Thread>,
}

impl MemoryWatch {
    fn start(limit: u64) -> Self {
        let running = Arc::new(AtomicUsize::new(0));
        let seen = running.clone();
        let watcher = thread::Builder::new()
            .name("recto-memory".into())
            .spawn(move || {
                loop {
                    if seen.load(Ordering::Acquire) == 0 {
                        thread::park();
                        continue;
                    }
                    if memory_in_use() > limit {
                        exit(OUT_OF_MEMORY);
                    }
                    thread::sleep(MEMORY_CHECK_INTERVAL);
                }
            })
            .ok()
            .map(|handle| handle.thread().clone());
        Self { running, watcher }
    }

    fn expect_work(&self) {
        if self.running.fetch_add(1, Ordering::AcqRel) == 0
            && let Some(watcher) = &self.watcher
        {
            watcher.unpark();
        }
    }

    fn work_is_done(&self) {
        self.running.fetch_sub(1, Ordering::AcqRel);
    }
}
