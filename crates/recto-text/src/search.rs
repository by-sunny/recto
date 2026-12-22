use crate::area::TextQuad;
use crate::cache::TextLayers;
use crate::layer::{LineBreaks, TextLayer};
use crate::pattern::SearchPattern;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

const MOST_MATCHES: usize = 20_000;
const MOST_THREADS: usize = 4;
const PAGES_BETWEEN_UPDATES: usize = 32;
const CONTEXT_BEFORE: usize = 40;
const CONTEXT_AFTER: usize = 80;
const THREAD_STACK: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct SearchMatch {
    pub page: usize,
    pub range: Range<usize>,
    pub areas: Vec<TextQuad>,
    pub context: MatchContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MatchContext {
    pub before: String,
    pub found: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchUpdate {
    pub matches: Vec<SearchMatch>,
    pub pages_searched: usize,
    pub page_count: usize,
    pub state: SearchState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchState {
    Running,
    Finished,
    TooManyMatches,
}

#[must_use = "dropping the search cancels it"]
pub struct Search {
    cancelled: Arc<AtomicBool>,
}

impl Search {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel();
    }
}

struct Job<F> {
    layers: TextLayers,
    pattern: SearchPattern,
    first_page: usize,
    next_turn: AtomicUsize,
    cancelled: Arc<AtomicBool>,
    delivery: Mutex<Delivery>,
    report: F,
}

#[derive(Default)]
struct Delivery {
    waiting: BTreeMap<usize, Vec<SearchMatch>>,
    turns_delivered: usize,
    turns_reported: usize,
    matches: usize,
    ended: bool,
}

impl TextLayers {
    pub fn search(
        &self,
        pattern: SearchPattern,
        first_page: usize,
        report: impl Fn(SearchUpdate) + Send + Sync + 'static,
    ) -> Search {
        let cancelled = Arc::new(AtomicBool::new(false));
        let job = Arc::new(Job {
            layers: self.clone(),
            pattern,
            first_page,
            next_turn: AtomicUsize::new(0),
            cancelled: Arc::clone(&cancelled),
            delivery: Mutex::default(),
            report,
        });
        let threads = thread::available_parallelism()
            .map_or(1, |count| count.get())
            .min(MOST_THREADS)
            .min(self.page_count().max(1));
        let started = (0..threads)
            .filter(|_| {
                let job = Arc::clone(&job);
                thread::Builder::new()
                    .name("recto-search".to_owned())
                    .stack_size(THREAD_STACK)
                    .spawn(move || job.work())
                    .is_ok()
            })
            .count();
        if started == 0 {
            job.work();
        }
        Search { cancelled }
    }
}

impl<F: Fn(SearchUpdate)> Job<F> {
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    fn work(&self) {
        let page_count = self.layers.page_count();
        if self.pattern.is_empty() {
            self.next_turn.store(page_count, Ordering::Relaxed);
            self.end(SearchState::Finished);
            return;
        }
        let mut reader = self.layers.reader();
        while !self.is_cancelled() {
            let turn = self.next_turn.fetch_add(1, Ordering::Relaxed);
            if turn >= page_count {
                return;
            }
            let page = (self.first_page % page_count + turn) % page_count;
            let matches = reader
                .get(page)
                .map(|layer| matches_on(&layer, page, &self.pattern, &self.cancelled))
                .unwrap_or_default();
            self.deliver(turn, matches);
        }
    }

    fn end(&self, state: SearchState) {
        let mut delivery = self.delivery.lock().unwrap_or_else(PoisonError::into_inner);
        if !delivery.ended && !self.is_cancelled() {
            delivery.ended = true;
            (self.report)(SearchUpdate {
                matches: Vec::new(),
                pages_searched: self.layers.page_count(),
                page_count: self.layers.page_count(),
                state,
            });
        }
    }

    fn deliver(&self, turn: usize, matches: Vec<SearchMatch>) {
        let page_count = self.layers.page_count();
        let mut delivery = self.delivery.lock().unwrap_or_else(PoisonError::into_inner);
        delivery.waiting.insert(turn, matches);
        loop {
            if delivery.ended || self.is_cancelled() {
                return;
            }
            let turn = delivery.turns_delivered;
            let Some(mut matches) = delivery.waiting.remove(&turn) else {
                return;
            };
            delivery.turns_delivered += 1;
            matches.truncate(MOST_MATCHES - delivery.matches);
            delivery.matches += matches.len();
            let state = if delivery.matches >= MOST_MATCHES {
                SearchState::TooManyMatches
            } else if delivery.turns_delivered == page_count {
                SearchState::Finished
            } else {
                SearchState::Running
            };
            let is_due =
                delivery.turns_delivered - delivery.turns_reported >= PAGES_BETWEEN_UPDATES;
            if matches.is_empty() && state == SearchState::Running && !is_due {
                continue;
            }
            delivery.turns_reported = delivery.turns_delivered;
            delivery.ended = state != SearchState::Running;
            if delivery.ended {
                self.next_turn.store(page_count, Ordering::Relaxed);
            }
            (self.report)(SearchUpdate {
                matches,
                pages_searched: delivery.turns_delivered,
                page_count,
                state,
            });
        }
    }
}

fn matches_on(
    layer: &TextLayer,
    page: usize,
    pattern: &SearchPattern,
    cancelled: &AtomicBool,
) -> Vec<SearchMatch> {
    layer
        .find_at_most(pattern, MOST_MATCHES)
        .into_iter()
        .take_while(|_| !cancelled.load(Ordering::Acquire))
        .map(|range| SearchMatch {
            page,
            areas: layer.tight_areas(range.clone()),
            context: context_of(layer, &range),
            range,
        })
        .collect()
}

fn context_of(layer: &TextLayer, range: &Range<usize>) -> MatchContext {
    let start = range.start.saturating_sub(CONTEXT_BEFORE);
    let end = (range.end + CONTEXT_AFTER).min(layer.len());
    let text = |range: Range<usize>| one_line(&layer.text_in(range, LineBreaks::JoinParagraphs));
    let mut before = text(start..range.end);
    let found = text(range.clone());
    if before.ends_with(found.as_str()) {
        before.truncate(before.len() - found.len());
    }
    let mut after = text(range.start..end);
    if after.starts_with(found.as_str()) {
        after.drain(..found.len());
    }
    if start > 0
        && let Some(space) = before.trim_end().find(' ')
    {
        before.drain(..=space);
    }
    if end < layer.len()
        && let Some(space) = after.rfind(' ').filter(|&space| space > 0)
    {
        after.truncate(space);
    }
    MatchContext {
        before,
        found,
        after,
    }
}

fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    for character in text.chars() {
        let character = if character.is_whitespace() {
            ' '
        } else {
            character
        };
        if character != ' ' || !line.ends_with(' ') {
            line.push(character);
        }
    }
    line
}
