use super::foot::around_number;
use super::{Recto, Tab, TabId};
use crate::chrome::Mode;
use crate::field::{Field, FieldEvent};
use crate::session::Reader;
use crate::viewport::Spot;
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use gpui::{Context, Entity, SharedString, Task, Window};
use recto_ocr::{Progress, ReadingState};
use recto_text::{
    Likeness, Search, SearchMatch, SearchOptions, SearchPattern, SearchResults, SearchState,
    SearchUpdate, Selection, TextQuad,
};
use std::time::{Duration, Instant};

const HIT_TOP: f64 = 90.0;
const HIT_BOTTOM: f64 = 130.0;
const HIT_PLACE: f64 = 0.38;
const QUICK_STEP: Duration = Duration::from_millis(150);
const LONG_SEARCH: Duration = Duration::from_millis(500);
const SAME_VIEW: f64 = 1.0;

pub(crate) struct Finding {
    results: SearchResults,
    first_page: usize,
    page_count: usize,
    began_at: Spot,
    keeps_place: bool,
    takes_long: bool,
    replaces_selection: bool,
    heard: Option<ReadingState>,
    stepped_at: Option<Instant>,
    _search: Search,
    _listening: Task<()>,
    _waiting: Task<()>,
}

impl Finding {
    pub fn on_page(&self, page: usize) -> impl Iterator<Item = (&SearchMatch, bool)> {
        let current = self.results.position();
        self.results
            .on_page(page)
            .map(move |(position, found)| (found, current == Some(position)))
    }

    pub fn hides_selection(&self) -> bool {
        self.replaces_selection && self.results.position().is_some()
    }

    fn is_over(&self) -> bool {
        self.results.state() != SearchState::Running
    }

    fn knows_the_first(&self) -> bool {
        let Some(first) = self.results.matches().first() else {
            return false;
        };
        let count = self.page_count.max(1);
        let distance = (first.page + count - self.first_page % count) % count;
        let is_settled =
            first.likeness() == Likeness::Exact && distance < self.results.pages_searched();
        self.is_over() || is_settled
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outlook {
    Unknown,
    Searching,
    Reading { read: usize, count: usize },
    Complete,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Tally {
    pub number: SharedString,
    pub rest: SharedString,
    pub aside: Option<SharedString>,
}

impl Tally {
    pub fn spoken(&self) -> String {
        let Self {
            number,
            rest,
            aside,
        } = self;
        match aside {
            Some(aside) => format!("{number}{rest}, {aside}"),
            None => format!("{number}{rest}"),
        }
    }
}

fn pages_read(progress: Progress, count: usize) -> usize {
    let missing = progress.expected.saturating_sub(progress.read);
    count.saturating_sub(missing)
}

impl Reader {
    pub(super) fn keep_from_the_search(&mut self) {
        if let Some(finding) = &mut self.finding {
            finding.replaces_selection = false;
        }
    }

    pub(super) fn hear_state(&mut self, state: ReadingState) {
        if let Some(finding) = &mut self.finding {
            finding.heard = Some(state);
        }
    }

    fn is_where_the_search_began(&self) -> bool {
        self.finding.as_ref().is_some_and(|finding| {
            let goal = self.viewport.goal();
            (goal.x - finding.began_at.x).abs() < SAME_VIEW
                && (goal.y - finding.began_at.y).abs() < SAME_VIEW
        })
    }

    fn outlook(&self, progress: Option<Progress>) -> Outlook {
        let Some(finding) = &self.finding else {
            return Outlook::Unknown;
        };
        let in_between = if finding.takes_long {
            Outlook::Searching
        } else {
            Outlook::Unknown
        };
        if !finding.is_over() {
            return in_between;
        }
        let Some(progress) = progress else {
            return Outlook::Complete;
        };
        match progress.state {
            ReadingState::Checking => in_between,
            ReadingState::Reading if finding.page_count > 1 => Outlook::Reading {
                read: pages_read(progress, finding.page_count),
                count: finding.page_count,
            },
            ReadingState::Reading => in_between,
            state if finding.heard == Some(state) => Outlook::Complete,
            ReadingState::Finished | ReadingState::Unavailable => in_between,
        }
    }
}

impl Recto {
    pub(super) fn is_searching(&self) -> bool {
        self.mode == Mode::Search && self.finding().is_some()
    }

    pub(super) fn search_changed(
        &mut self,
        field: &Entity<Field>,
        event: &FieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FieldEvent::Changed => {
                let query = field.read(cx).text().to_owned();
                self.find(&query, cx);
            }
            FieldEvent::Submitted { backwards } => {
                self.step_hit(if *backwards { -1 } else { 1 }, window, cx);
            }
            FieldEvent::Left => self.set_mode(Mode::Read, window, cx),
        }
    }

    pub(super) fn find(&mut self, query: &str, cx: &mut Context<Self>) {
        self.look_for(query, false, cx);
    }

    fn look_for(&mut self, query: &str, keeps_place: bool, cx: &mut Context<Self>) {
        cx.notify();
        let Some(id) = self.current else {
            return;
        };
        let pattern = SearchPattern::new(query, SearchOptions::default());
        self.with_reader(|reader| reader.finding = None);
        if pattern.is_empty() {
            return;
        }
        let Some(reader) = self.current_tab().and_then(Tab::reader) else {
            return;
        };
        let (first_page, page_count) = (reader.page(), reader.texts.page_count());
        let mut found = SearchResults::starting_at(first_page, page_count);
        found.add_beside_text(self.matches_in_edits(query));
        let (results, mut inbox) = unbounded();
        let search = reader.texts.search(pattern, first_page, move |update| {
            let _ = results.unbounded_send(update);
        });
        let began_at = reader.viewport.goal();
        let listening = cx.spawn(async move |app, cx| {
            while let Some(update) = inbox.next().await {
                let heard = app.update(cx, |app: &mut Self, cx| {
                    app.hear_matches(id, update, cx);
                });
                if heard.is_err() {
                    break;
                }
            }
        });
        let long_enough = cx.background_executor().timer(LONG_SEARCH);
        let waiting = cx.spawn(async move |app, cx| {
            long_enough.await;
            let _ = app.update(cx, |app, cx| {
                let finding = app.reader_of(id).and_then(|reader| reader.finding.as_mut());
                if let Some(finding) = finding {
                    finding.takes_long = true;
                    cx.notify();
                }
            });
        });
        self.with_reader(|reader| {
            reader.finding = Some(Finding {
                results: found,
                first_page,
                page_count,
                began_at,
                keeps_place,
                takes_long: false,
                replaces_selection: true,
                heard: None,
                stepped_at: None,
                _search: search,
                _listening: listening,
                _waiting: waiting,
            });
        });
    }

    fn hear_matches(&mut self, id: TabId, update: SearchUpdate, cx: &mut Context<Self>) {
        if self.current != Some(id) {
            return;
        }
        let is_late = update.refreshed.is_some();
        let is_dragging = self.drag.is_some();
        let shows_first = self.with_reader(|reader| {
            let is_waiting = !is_dragging && reader.is_where_the_search_began();
            let Some(finding) = &mut reader.finding else {
                return false;
            };
            finding.keeps_place |= is_late && !is_waiting;
            let may_move = !finding.keeps_place;
            finding.results.receive(update);
            let shows_first =
                finding.results.position().is_none() && finding.knows_the_first() && may_move;
            if shows_first {
                finding.results.select(0);
            }
            shows_first
        });
        if shows_first == Some(true) {
            self.show_hit(false);
        }
        self.explain_missing_text(cx);
        cx.notify();
    }

    pub(super) fn found_nothing(&self) -> bool {
        self.finding()
            .is_some_and(|finding| finding.is_over() && finding.results.matches().is_empty())
    }

    fn show_hit(&mut self, is_quick: bool) {
        self.with_reader(|reader| {
            let found = reader
                .finding
                .as_ref()
                .and_then(|finding| finding.results.current());
            let Some(found) = found else {
                return;
            };
            let Some(area) = found
                .areas
                .iter()
                .map(TextQuad::bounds)
                .reduce(|sum, area| sum.union(&area))
            else {
                return;
            };
            let page = found.page;
            let room = (HIT_TOP, HIT_BOTTOM);
            let goal = reader.goal_revealing(page, area, room, HIT_PLACE);
            reader.viewport.ask_for(page);
            match goal {
                Some(goal) if is_quick => {
                    reader.viewport.flip_to_page(page, goal, &reader.pages);
                }
                Some(goal) => reader.viewport.scroll_on_page(page, goal, &reader.pages),
                None => {}
            }
        });
    }

    pub(super) fn step_hit(&mut self, step: isize, _: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let before = self.with_reader(|reader| {
            let finding = reader.finding.as_mut()?;
            finding.results.step(step);
            finding.stepped_at.replace(now)
        });
        let is_quick = before
            .flatten()
            .is_some_and(|before| now.saturating_duration_since(before) < QUICK_STEP);
        self.show_hit(is_quick);
        cx.notify();
    }

    pub(super) fn finish_search(&mut self, cx: &mut Context<Self>) {
        self.with_reader(|reader| {
            let finding = reader.finding.take();
            let is_kept = reader.selection.is_some();
            let found = finding
                .as_ref()
                .filter(|finding| finding.replaces_selection || !is_kept)
                .and_then(|finding| finding.results.current());
            if let Some(found) = found.filter(|found| !found.range.is_empty()) {
                reader.select(Selection::of_range(found.page, found.range.clone()));
            }
        });
        cx.notify();
    }

    pub(super) fn search_again(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Search {
            let query = self.search_field.read(cx).text().to_owned();
            self.look_for(&query, true, cx);
        }
    }

    fn finding(&self) -> Option<&Finding> {
        self.current_tab()?.reader()?.finding.as_ref()
    }

    pub fn hit_position(&self) -> Option<(usize, usize)> {
        let results = &self.finding()?.results;
        Some((results.position()?, results.matches().len()))
    }

    pub fn hit_is_similar(&self) -> bool {
        self.finding()
            .and_then(|finding| finding.results.current())
            .is_some_and(|found| found.likeness() == Likeness::Similar)
    }

    pub fn hit_count(&self) -> usize {
        self.finding()
            .map_or(0, |finding| finding.results.matches().len())
    }

    fn describe(&self, outlook: Outlook) -> Option<String> {
        match outlook {
            Outlook::Unknown => None,
            Outlook::Searching => Some(self.texts.search_running().to_owned()),
            Outlook::Reading { read, count } => Some(self.texts.search_reading(read, count)),
            Outlook::Complete => Some(self.texts.search_none().to_owned()),
        }
    }

    pub(super) fn tally(&self) -> Tally {
        let Some(reader) = self.current_tab().and_then(Tab::reader) else {
            return Tally::default();
        };
        let Some(finding) = &reader.finding else {
            return Tally::default();
        };
        let outlook = reader.outlook(self.progress_of(reader));
        let count = finding.results.matches().len();
        if count == 0 {
            return Tally {
                rest: self.describe(outlook).unwrap_or_default().into(),
                ..Tally::default()
            };
        }
        let aside = match outlook {
            Outlook::Reading { .. } => self.describe(outlook).map(SharedString::from),
            _ if self.hit_is_similar() => Some(self.texts.search_similar().into()),
            _ => None,
        };
        let Some(current) = finding.results.position() else {
            let is_known = finding.is_over();
            return Tally {
                rest: if is_known {
                    self.texts.search_count(count).into()
                } else {
                    SharedString::default()
                },
                aside: aside.filter(|_| is_known),
                ..Tally::default()
            };
        };
        let text = self.texts.search_position(current + 1, count);
        let [before, number, after] = around_number(&text, current + 1);
        Tally {
            number: format!("{before}{number}").into(),
            rest: after.into(),
            aside,
        }
    }

    pub fn search_status(&self) -> String {
        self.tally().spoken()
    }
}
