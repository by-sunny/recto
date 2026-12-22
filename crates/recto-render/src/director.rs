use crate::colors::ReadingColors;
use crate::failure::Failure;
use crate::job::{Edition, Job, Look};
use crate::library::Library;
use crate::pixels::Pixels;
use crate::plan::{PageArea, Urgency, View, Want, plan};
use crate::print::{Band, PrintPart};
use crate::raster::PixelRect;
use crate::renderer::Annotations;
use crate::station::{End, Equipment, Station, StationEvent, StationId};
use crate::store::{Key, Shelf, Store};
use crate::wire::Reply;
use recto_document::Document;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const PREVIEW_PAINTERS: usize = 2;
const CHEAP_EFFORT: Duration = Duration::from_millis(5);
const ZOOM_REST: Duration = Duration::from_millis(50);
const IDLE_LIMIT: Duration = Duration::from_secs(30);
const CAUTIOUS_AFTER_CRASHES: usize = 3;
const HOPELESS_AFTER_BARREN_ENDS: usize = 3;
const BLAMED_AFTER_KILLS: usize = 3;
pub(crate) const DOCUMENT_COPIES: u64 = 4;
const JOB_EDGE_LIMIT: u32 = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    Picture { page: usize },
    Thumbnail { page: usize },
    Glass { page: usize },
    Failed { page: usize },
}

pub(crate) enum Message {
    Changed,
    Print(PrintPart),
    Retry(usize),
    Station(StationId, StationEvent),
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    pub painters: usize,
    pub time: Duration,
    pub renewal_growth: u64,
}

pub(crate) struct Board<I> {
    pub view: View,
    pub colors: Option<ReadingColors>,
    pub annotations: Annotations,
    pub budget: usize,
    pub store: Store<I>,
    pub failures: HashMap<usize, Failure>,
    pub library: Arc<Library>,
}

impl<I> Board<I> {
    pub fn look(&self, page: usize) -> Look {
        Look {
            colors: self.colors,
            annotations: self.annotations.drawn_on(page),
            frost: None,
            edition: self.library.edition_of(page),
        }
    }
}

pub(crate) struct Shared<I> {
    pub board: Mutex<Board<I>>,
}

impl<I> Shared<I> {
    pub fn board(&self) -> MutexGuard<'_, Board<I>> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Post {
    id: StationId,
    station: Station,
    opened_at: Instant,
    ready: bool,
    memory_at_start: u64,
    opened: HashSet<Edition>,
}

struct Running {
    station: StationId,
    page: usize,
    purpose: Purpose,
    since: Instant,
    stale: bool,
    dropped: bool,
}

impl Post {
    fn open(&mut self, (edition, document): &(Edition, Document)) {
        if self.opened.insert(*edition) {
            self.station.open_document(*edition, document);
        }
    }

    fn close_all_except(&mut self, still_used: impl Fn(Edition) -> bool) {
        let station = &mut self.station;
        self.opened.retain(|edition| {
            let used = still_used(*edition);
            if !used {
                station.close_document(*edition);
            }
            used
        });
    }
}

enum Purpose {
    Pictures(Vec<Key>),
    Print(PrintPart),
}

pub(crate) struct Director<I> {
    shared: Arc<Shared<I>>,
    equipment: Equipment,
    library: Arc<Library>,
    limits: Limits,
    into_image: Box<dyn Fn(Pixels) -> I + Send>,
    on_update: Box<dyn Fn(Update) + Send>,
    main: Option<Post>,
    successor: Option<Post>,
    quarantine: Option<Post>,
    retiring: Vec<Post>,
    running: HashMap<u64, Running>,
    stored: HashSet<Key>,
    failed: HashSet<usize>,
    visible: Vec<PageArea>,
    zooming_until: Instant,
    wants: Vec<Want>,
    cursor: usize,
    prints: VecDeque<PrintPart>,
    suspects: HashSet<usize>,
    hungry: HashSet<usize>,
    kills: HashMap<usize, usize>,
    proven: HashSet<usize>,
    crashes: usize,
    barren_ends: usize,
    efforts: HashMap<usize, Duration>,
    typical_effort: Duration,
    next_job: u64,
    next_station: u64,
    last_busy: Instant,
}

impl<I: Clone> Director<I> {
    pub fn new(
        shared: Arc<Shared<I>>,
        equipment: Equipment,
        limits: Limits,
        into_image: Box<dyn Fn(Pixels) -> I + Send>,
        on_update: Box<dyn Fn(Update) + Send>,
    ) -> Self {
        let library = shared.board().library.clone();
        Self {
            shared,
            equipment,
            library,
            limits,
            into_image,
            on_update,
            main: None,
            successor: None,
            quarantine: None,
            retiring: Vec::new(),
            running: HashMap::new(),
            stored: HashSet::new(),
            failed: HashSet::new(),
            visible: Vec::new(),
            zooming_until: Instant::now(),
            wants: Vec::new(),
            cursor: 0,
            prints: VecDeque::new(),
            suspects: HashSet::new(),
            hungry: HashSet::new(),
            kills: HashMap::new(),
            proven: HashSet::new(),
            crashes: 0,
            barren_ends: 0,
            efforts: HashMap::new(),
            typical_effort: Duration::ZERO,
            next_job: 0,
            next_station: 0,
            last_busy: Instant::now(),
        }
    }

    pub fn run(mut self, inbox: &Receiver<Message>) {
        self.main = Some(self.open_post());
        loop {
            let first = match self.next_alarm() {
                Some(alarm) => {
                    match inbox.recv_timeout(alarm.saturating_duration_since(Instant::now())) {
                        Ok(message) => Some(message),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                None => match inbox.recv() {
                    Ok(message) => Some(message),
                    Err(_) => return,
                },
            };
            let mut changed = false;
            for message in first.into_iter().chain(inbox.try_iter()) {
                match message {
                    Message::Changed => changed = true,
                    Message::Print(part) => self.prints.push_back(part),
                    Message::Retry(page) => {
                        self.shared.board().failures.remove(&page);
                        self.failed.remove(&page);
                        self.barren_ends = 0;
                        self.cursor = 0;
                    }
                    Message::Station(id, event) => self.hear(id, event),
                    Message::Stop => return,
                }
            }
            if changed {
                self.replan();
            }
            self.enforce_time_limits();
            self.drop_stale_jobs();
            self.dispatch();
            self.rest_when_idle();
        }
    }

    fn replan(&mut self) {
        let (view, budget, colors, annotations) = {
            let board = self.shared.board();
            if board.library.current().0 != self.library.current().0 {
                self.barren_ends = 0;
            }
            self.library = board.library.clone();
            self.failed.retain(|page| board.failures.contains_key(page));
            (
                board.view.clone(),
                board.budget,
                board.colors,
                board.annotations.clone(),
            )
        };
        if scales_differ(&self.visible, &view.visible) {
            self.zooming_until = Instant::now() + ZOOM_REST;
        }
        self.visible.clone_from(&view.visible);
        let library = &self.library;
        self.wants = plan(
            &view,
            library.document().page_count(),
            |page| library.page_size(page),
            |page| Look {
                colors,
                annotations: annotations.drawn_on(page),
                frost: None,
                edition: library.edition_of(page),
            },
            budget,
            self.typical_effort < CHEAP_EFFORT,
        );
        self.cursor = 0;
        let wanted: HashSet<Key> = self.wants.iter().map(|want| want.key).collect();
        for running in self.running.values_mut() {
            if let Purpose::Pictures(keys) = &running.purpose {
                running.stale = !keys.iter().any(|key| wanted.contains(key));
            }
        }
        let removed = {
            let mut board = self.shared.board();
            board.store.set_budget(budget);
            board.store.protect(wanted)
        };
        self.forget(&removed);
        self.tidy_documents();
    }

    fn tidy_documents(&mut self) {
        let library = &self.library;
        if let Some(main) = &mut self.main {
            main.open(library.current());
        }
        let printed: HashSet<Edition> = self
            .prints
            .iter()
            .chain(
                self.running
                    .values()
                    .filter_map(|running| match &running.purpose {
                        Purpose::Print(part) => Some(part),
                        Purpose::Pictures(_) => None,
                    }),
            )
            .map(|part| part.document.0)
            .collect();
        for post in [&mut self.main, &mut self.successor, &mut self.quarantine]
            .into_iter()
            .flatten()
        {
            post.close_all_except(|edition| library.uses(edition) || printed.contains(&edition));
        }
    }

    fn forget(&mut self, removed: &[Key]) {
        for key in removed {
            self.stored.remove(key);
        }
    }

    fn hear(&mut self, id: StationId, event: StationEvent) {
        match event {
            StationEvent::Said(Reply::Ready { memory }) => self.greet(id, memory),
            StationEvent::Said(Reply::Picture { job, index, pixels }) => {
                self.accept(job, index, pixels);
            }
            StationEvent::Said(Reply::Finished {
                job,
                effort,
                memory,
            }) => self.conclude(id, job, effort, memory),
            StationEvent::Said(Reply::Failed { job }) => self.job_failed(id, job),
            StationEvent::Gone(end) => self.station_ended(id, end),
        }
    }

    fn greet(&mut self, id: StationId, memory: u64) {
        let posts = [&mut self.main, &mut self.successor, &mut self.quarantine];
        for post in posts.into_iter().flatten() {
            if post.id == id {
                post.ready = true;
                post.memory_at_start = memory;
            }
        }
        for running in self.running.values_mut() {
            if running.station == id {
                running.since = Instant::now();
            }
        }
        if self.successor.as_ref().is_some_and(|post| post.id == id) {
            let former = std::mem::replace(&mut self.main, self.successor.take());
            self.retiring.extend(former);
            self.dismiss_retired();
        }
    }

    fn accept(&mut self, job: u64, index: usize, pixels: Pixels) {
        let Some(running) = self.running.get_mut(&job) else {
            return;
        };
        match &mut running.purpose {
            Purpose::Pictures(keys) => {
                let Some(key) = keys.get(index).copied() else {
                    return;
                };
                if (pixels.width, pixels.height) != (key.region.width, key.region.height) {
                    return;
                }
                let image = (self.into_image)(pixels);
                let removed = self.shared.board().store.insert(key, image);
                self.stored.insert(key);
                self.forget(&removed);
                (self.on_update)(match key.shelf {
                    Shelf::Tiles => Update::Picture { page: key.page },
                    Shelf::Thumbnails => Update::Thumbnail { page: key.page },
                    Shelf::Glass => Update::Glass { page: key.page },
                });
            }
            Purpose::Print(part) => {
                if let Some(region) = part.bands.pop_front() {
                    let band = Band {
                        top: region.top,
                        pixels,
                    };
                    if part.recipient.send(Ok(band)).is_err() {
                        part.bands.clear();
                    }
                }
            }
        }
    }

    fn conclude(&mut self, id: StationId, job: u64, effort: Duration, memory: u64) {
        let Some(running) = self.running.remove(&job) else {
            return;
        };
        self.proven.insert(running.page);
        if !self.hungry.contains(&running.page) {
            self.suspects.remove(&running.page);
        }
        self.kills.remove(&running.page);
        self.barren_ends = 0;
        self.efforts.insert(running.page, effort);
        self.typical_effort = (self.typical_effort * 3 + effort) / 4;
        if self.quarantine.as_ref().is_some_and(|post| post.id == id) {
            self.crashes = self.crashes.saturating_sub(1);
        }
        self.dismiss_retired();
        let outgrown = self.main.as_ref().is_some_and(|post| {
            post.id == id && memory > post.memory_at_start + self.renewal_growth()
        });
        if outgrown && self.successor.is_none() {
            self.successor = Some(self.open_post());
        }
    }

    fn renewal_growth(&self) -> u64 {
        let document_bytes = self.library.document().pdf().data().as_ref().len() as u64;
        self.limits.renewal_growth + document_bytes * DOCUMENT_COPIES
    }

    fn job_failed(&mut self, id: StationId, job: u64) {
        let Some(running) = self.running.remove(&job) else {
            return;
        };
        if self.quarantine.as_ref().is_some_and(|post| post.id == id) {
            self.quarantine = None;
            self.give_up(running, Failure::Damaged);
            return;
        }
        self.crashes += 1;
        self.suspects.insert(running.page);
        self.reschedule(running);
        if self.main.as_ref().is_some_and(|post| post.id == id) {
            self.retiring.extend(self.main.take());
        }
        self.dismiss_retired();
    }

    fn station_ended(&mut self, id: StationId, end: End) {
        let was_quarantine = take_post(&mut self.quarantine, id);
        let known = was_quarantine
            | take_post(&mut self.main, id)
            | take_post(&mut self.successor, id)
            | (self.retiring.iter().any(|post| post.id == id));
        if !known {
            return;
        }
        self.retiring.retain(|post| post.id != id);
        let lost = self.take_jobs_of(id);
        if lost.is_empty() {
            self.barren_ends += 1;
            return;
        }
        let reason = match end {
            End::OutOfMemory | End::KilledFromOutside => Failure::NeededTooMuchMemory,
            End::Crashed => Failure::Damaged,
        };
        self.crashes += 1;
        if was_quarantine && end == End::KilledFromOutside {
            let pages: HashSet<usize> = lost.iter().map(|running| running.page).collect();
            for page in pages {
                *self.kills.entry(page).or_default() += 1;
            }
        }
        for running in lost {
            let kills = self.kills.get(&running.page).copied().unwrap_or(0);
            let forgiven = end == End::KilledFromOutside && kills < BLAMED_AFTER_KILLS;
            if was_quarantine && !forgiven {
                self.give_up(running, reason);
            } else {
                self.suspects.insert(running.page);
                if end == End::OutOfMemory {
                    self.hungry.insert(running.page);
                }
                self.reschedule(running);
            }
        }
    }

    fn take_jobs_of(&mut self, id: StationId) -> Vec<Running> {
        let jobs: Vec<u64> = self
            .running
            .iter()
            .filter(|(_, running)| running.station == id)
            .map(|(job, _)| *job)
            .collect();
        jobs.iter()
            .filter_map(|job| self.running.remove(job))
            .collect()
    }

    fn reschedule(&mut self, running: Running) {
        self.cursor = 0;
        if let Purpose::Print(part) = running.purpose
            && !part.bands.is_empty()
        {
            self.prints.push_front(part);
        }
    }

    fn give_up(&mut self, running: Running, reason: Failure) {
        self.cursor = 0;
        self.suspects.insert(running.page);
        self.shared.board().failures.insert(running.page, reason);
        self.failed.insert(running.page);
        if let Purpose::Print(part) = running.purpose {
            let _ = part.recipient.send(Err(reason));
        }
        (self.on_update)(Update::Failed { page: running.page });
    }

    fn enforce_time_limits(&mut self) {
        let now = Instant::now();
        let mut overdue: Vec<StationId> = self
            .running
            .values()
            .filter(|running| self.is_ready(running.station))
            .filter(|running| now >= running.since + self.limits.time)
            .map(|running| running.station)
            .collect();
        overdue.dedup();
        for id in overdue {
            self.discard(id);
            for running in self.take_jobs_of(id) {
                if now >= running.since + self.limits.time {
                    self.give_up(running, Failure::TookTooLong);
                } else {
                    self.reschedule(running);
                }
            }
        }
        let unresponsive: Vec<StationId> = self
            .posts()
            .filter(|post| !post.ready && now >= post.opened_at + self.limits.time * 2)
            .map(|post| post.id)
            .collect();
        for id in unresponsive {
            self.discard(id);
            self.barren_ends += 1;
            for running in self.take_jobs_of(id) {
                self.reschedule(running);
            }
        }
    }

    fn discard(&mut self, id: StationId) {
        take_post(&mut self.main, id);
        take_post(&mut self.successor, id);
        take_post(&mut self.quarantine, id);
        self.retiring.retain(|post| post.id != id);
    }

    fn dismiss_retired(&mut self) {
        let running = &self.running;
        self.retiring
            .retain(|post| running.values().any(|running| running.station == post.id));
    }

    fn posts(&self) -> impl Iterator<Item = &Post> {
        [&self.main, &self.successor, &self.quarantine]
            .into_iter()
            .flatten()
            .chain(&self.retiring)
    }

    fn is_ready(&self, id: StationId) -> bool {
        self.posts().any(|post| post.id == id && post.ready)
    }

    fn open_post(&mut self) -> Post {
        self.next_station += 1;
        let id = StationId(self.next_station);
        let mut post = Post {
            id,
            station: Station::open(id, &self.equipment),
            opened_at: Instant::now(),
            ready: false,
            memory_at_start: 0,
            opened: HashSet::new(),
        };
        post.open(self.library.current());
        post
    }

    fn dispatch(&mut self) {
        while let Some(assignment) = self.next_assignment() {
            self.start(assignment);
        }
    }

    fn start(&mut self, assignment: Assignment) {
        if self.barren_ends >= HOPELESS_AFTER_BARREN_ENDS {
            let running = Running {
                station: StationId(0),
                page: assignment.page,
                purpose: assignment.purpose,
                since: Instant::now(),
                stale: false,
                dropped: false,
            };
            self.give_up(running, Failure::Damaged);
            return;
        }
        let library = self.library.clone();
        let (document, sheet, regions) = match &assignment.purpose {
            Purpose::Pictures(keys) => {
                let Some(first) = keys.first() else {
                    return;
                };
                (
                    library.source_of(first.page),
                    first.sheet,
                    keys.iter().map(|key| key.region).collect(),
                )
            }
            Purpose::Print(part) => (
                &part.document,
                part.sheet,
                part.bands.iter().copied().collect(),
            ),
        };
        let known_post = if assignment.isolated {
            self.quarantine.take()
        } else {
            self.main.take()
        };
        let mut post = known_post.unwrap_or_else(|| self.open_post());
        self.next_job += 1;
        post.open(document);
        post.station.submit(Job {
            id: self.next_job,
            document: document.0,
            page: assignment.page,
            sheet,
            regions,
        });
        self.running.insert(
            self.next_job,
            Running {
                station: post.id,
                page: assignment.page,
                purpose: assignment.purpose,
                since: Instant::now(),
                stale: false,
                dropped: false,
            },
        );
        if assignment.isolated {
            self.quarantine = Some(post);
        } else {
            self.main = Some(post);
        }
    }

    fn next_assignment(&mut self) -> Option<Assignment> {
        while let Some(want) = self.wants.get(self.cursor)
            && self.is_settled(want)
        {
            self.cursor += 1;
        }
        let mut prints_considered = false;
        for at in self.cursor..self.wants.len() {
            let want = self.wants[at];
            if want.urgency > Urgency::Visible && Instant::now() < self.zooming_until {
                break;
            }
            if want.urgency > Urgency::Print && !prints_considered {
                prints_considered = true;
                if let Some(assignment) = self.next_print() {
                    return Some(assignment);
                }
            }
            if self.is_settled(&want) {
                continue;
            }
            let isolated = self.is_suspect(want.key.page);
            if isolated && self.quarantine_is_busy() {
                continue;
            }
            if self.waits_for_former_zoom(&want.key) {
                continue;
            }
            let free = self.free_painters(want.urgency);
            if !isolated && free == 0 {
                return None;
            }
            return Some(Assignment {
                page: want.key.page,
                isolated,
                purpose: Purpose::Pictures(self.group(at, free)),
            });
        }
        if prints_considered {
            None
        } else {
            self.next_print()
        }
    }

    fn next_print(&mut self) -> Option<Assignment> {
        for at in 0..self.prints.len() {
            let page = self.prints[at].page;
            let isolated = self.is_suspect(page);
            let blocked = if isolated {
                self.quarantine_is_busy()
            } else {
                self.free_painters(Urgency::Print) == 0
            };
            if self.failed.contains(&page) {
                let failure = self.shared.board().failures.get(&page).copied();
                if let Some(part) = self.prints.remove(at) {
                    let _ = part
                        .recipient
                        .send(Err(failure.unwrap_or(Failure::Damaged)));
                }
                return self.next_print();
            }
            if blocked {
                continue;
            }
            return self.prints.remove(at).map(|part| Assignment {
                page,
                isolated,
                purpose: Purpose::Print(part),
            });
        }
        None
    }

    fn group(&self, at: usize, free: usize) -> Vec<Key> {
        let first = self.wants[at];
        let siblings: Vec<Key> = self.wants[at..]
            .iter()
            .take_while(|want| want.urgency == first.urgency)
            .filter(|want| {
                want.key.page == first.key.page
                    && want.key.sheet == first.key.sheet
                    && want.key.shelf == first.key.shelf
                    && !self.is_settled(want)
            })
            .map(|want| want.key)
            .collect();
        let effort = self
            .efforts
            .get(&first.key.page)
            .copied()
            .unwrap_or(self.typical_effort);
        let limit = if effort < CHEAP_EFFORT {
            siblings.len().div_ceil(free.max(1))
        } else {
            siblings.len()
        };
        let mut extent: Option<PixelRect> = None;
        siblings
            .into_iter()
            .take(limit)
            .take_while(|key| {
                let grown = extent.map_or(key.region, |extent| extent.union(&key.region));
                let fits = grown.width <= JOB_EDGE_LIMIT && grown.height <= JOB_EDGE_LIMIT;
                if fits {
                    extent = Some(grown);
                }
                fits
            })
            .collect()
    }

    fn is_settled(&self, want: &Want) -> bool {
        self.failed.contains(&want.key.page)
            || self.stored.contains(&want.key)
            || self.running.values().any(|running| {
                running.page == want.key.page
                    && !running.dropped
                    && matches!(&running.purpose, Purpose::Pictures(keys) if keys.contains(&want.key))
            })
    }

    fn waits_for_former_zoom(&self, wanted: &Key) -> bool {
        Instant::now() < self.zooming_until
            && self.running.values().any(|running| {
                matches!(&running.purpose, Purpose::Pictures(keys) if keys.iter().any(|key| {
                    key.page == wanted.page
                        && key.shelf == wanted.shelf
                        && key.sheet.raster != wanted.sheet.raster
                }))
            })
    }

    fn drop_stale_jobs(&mut self) {
        if Instant::now() < self.zooming_until {
            return;
        }
        let posts = [&self.main, &self.successor, &self.quarantine]
            .into_iter()
            .flatten()
            .chain(&self.retiring);
        for post in posts {
            for (job, running) in &mut self.running {
                if running.stale && !running.dropped && running.station == post.id {
                    running.dropped = true;
                    post.station.drop_job(*job);
                }
            }
        }
    }

    fn is_suspect(&self, page: usize) -> bool {
        self.suspects.contains(&page)
            || (self.crashes >= CAUTIOUS_AFTER_CRASHES && !self.proven.contains(&page))
    }

    fn quarantine_is_busy(&self) -> bool {
        self.quarantine.as_ref().is_some_and(|post| {
            self.running
                .values()
                .any(|running| running.station == post.id)
        })
    }

    fn free_painters(&self, urgency: Urgency) -> usize {
        let painters = self.limits.painters;
        let allowed = match urgency {
            Urgency::Preview => painters + PREVIEW_PAINTERS,
            Urgency::Visible => painters,
            Urgency::Glass | Urgency::Upcoming | Urgency::Thumbnail => (painters - 1).max(1),
            Urgency::Print | Urgency::Spare => (painters / 2).max(1),
        };
        let quarantine = self.quarantine.as_ref().map(|post| post.id);
        let mut busy = 0;
        let mut abandoned = 0;
        for running in self.running.values() {
            if Some(running.station) == quarantine {
                continue;
            }
            if running.stale {
                abandoned += 1;
            } else {
                busy += 1;
            }
        }
        allowed
            .saturating_sub(busy)
            .min((painters * 2).saturating_sub(busy + abandoned))
    }

    fn next_alarm(&self) -> Option<Instant> {
        let now = Instant::now();
        let deadlines = self
            .running
            .values()
            .filter(|running| self.is_ready(running.station))
            .map(|running| Some(running.since + self.limits.time));
        let openings = self
            .posts()
            .filter(|post| !post.ready)
            .map(|post| Some(post.opened_at + self.limits.time * 2));
        let rest = (self.running.is_empty() && self.posts().next().is_some())
            .then_some(self.last_busy + IDLE_LIMIT);
        let zoom_rest = (self.zooming_until > now).then_some(self.zooming_until);
        deadlines
            .chain(openings)
            .flatten()
            .chain(rest)
            .chain(zoom_rest)
            .min()
    }

    fn rest_when_idle(&mut self) {
        if !self.running.is_empty() {
            self.last_busy = Instant::now();
            return;
        }
        if self.suspects.is_empty() {
            self.quarantine = None;
        }
        if self.last_busy.elapsed() >= IDLE_LIMIT {
            self.main = None;
            self.successor = None;
            self.quarantine = None;
        }
    }
}

struct Assignment {
    page: usize,
    isolated: bool,
    purpose: Purpose,
}

fn scales_differ(former: &[PageArea], current: &[PageArea]) -> bool {
    current.iter().any(|area| {
        former
            .iter()
            .any(|known| known.page == area.page && known.scale != area.scale)
    })
}

fn take_post(slot: &mut Option<Post>, id: StationId) -> bool {
    slot.take_if(|post| post.id == id).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Sample;

    const PAGE: usize = 1;

    fn director() -> Director<()> {
        let mut sample = Sample::new();
        for _ in 0..3 {
            sample.add_page(100, 100, "", "");
        }
        let shared = Arc::new(Shared {
            board: Mutex::new(Board {
                view: View::default(),
                colors: None,
                annotations: Annotations::default(),
                budget: 0,
                store: Store::new(0),
                failures: HashMap::new(),
                library: Arc::new(Library::new(sample.document())),
            }),
        });
        let equipment = Equipment {
            password: None,
            painters: 1,
            memory_limit: 0,
            listener: Arc::new(|_, _| {}),
        };
        let limits = Limits {
            painters: 1,
            time: Duration::from_secs(1),
            renewal_growth: 0,
        };
        Director::new(
            shared,
            equipment,
            limits,
            Box::new(|_| ()),
            Box::new(|_| {}),
        )
    }

    fn give_job(director: &mut Director<()>, station: StationId) {
        director.next_job += 1;
        director.running.insert(
            director.next_job,
            Running {
                station,
                page: PAGE,
                purpose: Purpose::Pictures(Vec::new()),
                since: Instant::now(),
                stale: false,
                dropped: false,
            },
        );
    }

    fn killed_among_others(director: &mut Director<()>) {
        let post = director.open_post();
        let id = post.id;
        director.main = Some(post);
        give_job(director, id);
        give_job(director, id);
        director.station_ended(id, End::KilledFromOutside);
    }

    fn killed_alone(director: &mut Director<()>) {
        let post = director.open_post();
        let id = post.id;
        director.quarantine = Some(post);
        give_job(director, id);
        give_job(director, id);
        director.station_ended(id, End::KilledFromOutside);
    }

    fn failure(director: &Director<()>) -> Option<Failure> {
        director.shared.board().failures.get(&PAGE).copied()
    }

    #[test]
    fn a_page_is_not_blamed_for_kills_that_hit_it_among_others() {
        let mut director = director();
        for _ in 0..BLAMED_AFTER_KILLS {
            killed_among_others(&mut director);
        }
        killed_alone(&mut director);
        assert_eq!(failure(&director), None);
    }

    #[test]
    fn several_jobs_of_a_page_count_as_one_kill() {
        let mut director = director();
        for _ in 1..BLAMED_AFTER_KILLS {
            killed_alone(&mut director);
        }
        assert_eq!(failure(&director), None);
        killed_alone(&mut director);
        assert_eq!(failure(&director), Some(Failure::NeededTooMuchMemory));
    }
}
