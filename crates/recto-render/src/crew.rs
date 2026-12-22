use crate::insight::Insights;
use crate::job::Job;
use crate::painter::Painter;
use crate::raster::PixelRect;
use recto_document::Document;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread;
use std::time::Duration;

pub(crate) const STACK_BYTES: usize = 32 * 1024 * 1024;

pub(crate) trait Audience: Send + Sync + 'static {
    fn still_wants(&self, job: &Job) -> bool;
    fn picture(&self, job: &Job, index: usize, region: PixelRect, canvas: &mut Vec<u8>);
    fn finished(&self, job: &Job, effort: Duration);
    fn failed(&self, job: &Job);
}

pub(crate) struct Crew {
    shared: Arc<Shared>,
    bench: Arc<Bench>,
}

struct Order {
    job: Job,
    seat: Sender<Order>,
}

struct Bench {
    resting: Mutex<Vec<Sender<Order>>>,
    seats: usize,
}

pub(crate) type Opening = Box<dyn FnOnce() -> Option<Document> + Send>;

pub(crate) struct Source {
    opening: Mutex<Option<Opening>>,
    document: OnceLock<Option<Document>>,
}

impl Source {
    pub fn new(opening: Opening) -> Arc<Self> {
        Arc::new(Self {
            opening: Mutex::new(Some(opening)),
            document: OnceLock::new(),
        })
    }

    pub fn document(&self) -> Option<&Document> {
        self.document
            .get_or_init(|| {
                let opening = self
                    .opening
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()?;
                catch_unwind(AssertUnwindSafe(opening)).ok().flatten()
            })
            .as_ref()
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

    pub fn submit(&self, job: Job) {
        let resting = self.bench.resting().pop();
        let Some(orders) = resting.or_else(|| self.hire()) else {
            self.shared.audience.failed(&job);
            return;
        };
        let seat = orders.clone();
        if let Err(unsent) = orders.send(Order { job, seat }) {
            self.shared.audience.failed(&unsent.0.job);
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
        let Some(document) = self.source.document() else {
            for order in inbox {
                self.audience.failed(&order.job);
            }
            return;
        };
        let mut painter = Painter::new(document, &self.insights);
        while let Ok(Order { job, seat }) = inbox.recv() {
            let painted = catch_unwind(AssertUnwindSafe(|| {
                painter.paint(
                    &job,
                    || self.audience.still_wants(&job),
                    |index, region, canvas| {
                        self.audience.picture(&job, index, region, canvas);
                    },
                )
            }));
            let effort = painted.ok().and_then(Result::ok);
            if effort.is_none() {
                painter = Painter::new(document, &self.insights);
            }
            let stays = bench.upgrade().is_some_and(|bench| bench.take_seat(seat));
            match effort {
                Some(effort) => self.audience.finished(&job, effort),
                None => self.audience.failed(&job),
            }
            if !stays {
                return;
            }
        }
    }
}
