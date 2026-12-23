use crate::duties::{Reading, Task, duties};
use crate::helper::take_priority;
use crate::insight::Insights;
use crate::job::Job;
use crate::painter::Painter;
use crate::raster::PixelRect;
use recto_document::{Document, OpenError};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) const STACK_BYTES: usize = 32 * 1024 * 1024;
const SMALLEST_STACK_OF_THE_APPLICATION: usize = if cfg!(debug_assertions) {
    1024 * 1024
} else {
    512 * 1024
};

pub(crate) trait Audience: Send + Sync + 'static {
    fn still_wants(&self, job: &Job) -> bool;
    fn picture(&self, job: &Job, index: usize, region: PixelRect, canvas: &mut Vec<u8>);
    fn answered(&self, job: u64, answer: Vec<u8>);
    fn finished(&self, job: u64, effort: Duration);
    fn failed(&self, job: u64);
}

pub(crate) struct Crew {
    shared: Arc<Shared>,
    bench: Arc<Bench>,
}

pub(crate) enum Work {
    Paint(Job),
    Perform { job: u64, task: Task },
}

impl Work {
    pub fn job(&self) -> u64 {
        match self {
            Self::Paint(job) => job.id,
            Self::Perform { job, .. } => *job,
        }
    }
}

struct Order {
    work: Work,
    seat: Sender<Order>,
}

struct Bench {
    resting: Mutex<Vec<Sender<Order>>>,
    seats: usize,
}

pub(crate) type Opening = Box<dyn FnOnce() -> Result<Document, OpenError> + Send>;

pub(crate) struct Source {
    opening: Mutex<Option<Opening>>,
    document: OnceLock<Result<Document, OpenError>>,
}

impl Source {
    pub fn new(opening: Opening) -> Arc<Self> {
        Arc::new(Self {
            opening: Mutex::new(Some(opening)),
            document: OnceLock::new(),
        })
    }

    pub fn open(&self) -> &Result<Document, OpenError> {
        self.document.get_or_init(|| {
            let opening = self
                .opening
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
                .ok_or(OpenError::Damaged)?;
            catch_unwind(AssertUnwindSafe(opening)).unwrap_or(Err(OpenError::Damaged))
        })
    }

    pub fn document(&self) -> Option<&Document> {
        self.open().as_ref().ok()
    }
}

struct Shared {
    source: Arc<Source>,
    insights: Insights,
    audience: Box<dyn Audience>,
}

impl Crew {
    pub fn new(source: Arc<Source>, painters: usize, audience: impl Audience) -> Self {
        Self {
            shared: Arc::new(Shared {
                source,
                insights: Insights::default(),
                audience: Box::new(audience),
            }),
            bench: Arc::new(Bench {
                resting: Mutex::new(Vec::new()),
                seats: painters,
            }),
        }
    }

    pub fn submit(&self, work: Work) {
        let resting = self.bench.resting().pop();
        let Some(orders) = resting.or_else(|| self.hire()) else {
            self.shared.audience.failed(work.job());
            return;
        };
        let seat = orders.clone();
        if let Err(unsent) = orders.send(Order { work, seat }) {
            self.shared.audience.failed(unsent.0.work.job());
        }
    }

    fn hire(&self) -> Option<Sender<Order>> {
        let (orders, inbox) = channel();
        let shared = self.shared.clone();
        let bench = Arc::downgrade(&self.bench);
        thread::Builder::new()
            .name("recto-painter".into())
            .stack_size(STACK_BYTES)
            .spawn(move || shared.work(&inbox, &bench))
            .ok()
            .map(|_| orders)
    }
}

impl Bench {
    fn resting(&self) -> MutexGuard<'_, Vec<Sender<Order>>> {
        self.resting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn take_seat(&self, orders: Sender<Order>) -> bool {
        let mut resting = self.resting();
        let free = resting.len() < self.seats;
        if free {
            resting.push(orders);
        }
        free
    }
}

impl Shared {
    fn work(&self, inbox: &Receiver<Order>, bench: &Weak<Bench>) {
        take_priority();
        let Some(document) = self.source.document() else {
            for order in inbox {
                self.audience.failed(order.work.job());
            }
            return;
        };
        let mut worker = Worker::new(document, &self.insights);
        while let Ok(Order { work, seat }) = inbox.recv() {
            let done = catch_unwind(AssertUnwindSafe(|| match &work {
                Work::Paint(job) => worker.paint(job, self.audience.as_ref()),
                Work::Perform { job, task } => {
                    let started = Instant::now();
                    let answer = worker.perform(*task)?;
                    self.audience.answered(*job, answer);
                    Some(started.elapsed())
                }
            }));
            let effort = done.ok().flatten();
            if effort.is_none() {
                worker = Worker::new(document, &self.insights);
            }
            let stays = bench.upgrade().is_some_and(|bench| bench.take_seat(seat));
            match effort {
                Some(effort) => self.audience.finished(work.job(), effort),
                None => self.audience.failed(work.job()),
            }
            if !stays {
                return;
            }
        }
    }
}

struct Worker<'a> {
    document: &'a Document,
    insights: &'a Insights,
    painter: Option<Painter<'a>>,
    reading: Option<Reading<'a>>,
}

impl<'a> Worker<'a> {
    fn new(document: &'a Document, insights: &'a Insights) -> Self {
        Self {
            document,
            insights,
            painter: None,
            reading: None,
        }
    }

    fn paint(&mut self, job: &Job, audience: &dyn Audience) -> Option<Duration> {
        let (document, insights) = (self.document, self.insights);
        self.painter
            .get_or_insert_with(|| Painter::new(document, insights))
            .paint(
                job,
                || audience.still_wants(job),
                |index, region, canvas| audience.picture(job, index, region, canvas),
            )
            .ok()
    }

    fn perform(&mut self, task: Task) -> Option<Vec<u8>> {
        let document = self.document;
        match task {
            Task::Examine => {
                let examining = move || -> Option<()> {
                    (duties().examine)(&document.reopened().ok()?);
                    Some(())
                };
                thread::scope(|scope| {
                    let examined = thread::Builder::new()
                        .name("recto-examiner".into())
                        .stack_size(SMALLEST_STACK_OF_THE_APPLICATION)
                        .spawn_scoped(scope, examining);
                    examined.ok()?.join().ok().flatten()
                })?;
                Some(Vec::new())
            }
            Task::Read { page } => {
                let reading = self
                    .reading
                    .get_or_insert_with(|| (duties().read)(document));
                Some(reading(page))
            }
        }
    }
}
