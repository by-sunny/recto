use crate::history::{Change, History, Reading, Session, Sight, WindowShape};
use crate::storage::{Entries, Shelf};
use gpui::{App, BorrowAppContext, EntityId, Global, Task};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const WRITES_AFTER: Duration = Duration::from_millis(1200);
const MOST_DOUBLINGS: u32 = 6;

#[derive(Default)]
pub struct Memory {
    shelf: Option<Shelf>,
    entries: Entries,
    history: History,
    unwritten: Vec<Change>,
    on_the_way: Vec<Change>,
    windows: Vec<(EntityId, Session)>,
    silent: HashSet<PathBuf>,
    failures: u32,
    writing: Option<Task<()>>,
}

impl Global for Memory {}

impl Memory {
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
        cx.on_app_quit(|cx| {
            cx.update_global(|memory: &mut Self, _| memory.write_now());
            async {}
        })
        .detach();
    }

    pub fn use_shelf(shelf: Shelf, entries: Entries, cx: &mut App) {
        cx.update_global(|memory: &mut Self, _| {
            memory.history = History::read(&entries);
            memory.entries = entries;
            memory.shelf = Some(shelf);
        });
    }

    pub fn history(cx: &App) -> &History {
        &cx.global::<Self>().history
    }

    pub fn opened(path: &Path, cx: &mut App) {
        cx.global_mut::<Self>().silent.remove(path);
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        let newest = Self::history(cx)
            .documents
            .first()
            .map_or(0, |document| document.opened);
        Self::note(
            Change::Opened {
                path: path.to_owned(),
                at: at.max(newest.saturating_add(1).min(at.saturating_add(3600))),
            },
            cx,
        );
    }

    pub fn read(path: &Path, reading: Reading, cx: &mut App) {
        let reading = reading.rounded();
        let history = Self::history(cx);
        if history.documents.iter().any(|known| known.path == path)
            && history.reading_of(path) != Some(reading)
        {
            let path = path.to_owned();
            Self::note(Change::Read { path, reading }, cx);
        }
    }

    pub fn forget(path: &Path, cx: &mut App) {
        cx.global_mut::<Self>().silent.insert(path.to_owned());
        Self::note(Change::Forget(path.to_owned()), cx);
        Self::note_session(cx);
    }

    pub fn clear(cx: &mut App) {
        let memory = cx.global_mut::<Self>();
        for (_, shown) in &memory.windows {
            memory.silent.extend(shown.paths.iter().cloned());
        }
        Self::note(Change::Clear, cx);
    }

    pub fn window_shows(window: EntityId, session: Session, cx: &mut App) {
        let windows = &mut cx.global_mut::<Self>().windows;
        match windows.iter_mut().find(|(known, _)| *known == window) {
            Some((_, known)) => *known = session,
            None => windows.push((window, session)),
        }
        Self::note_session(cx);
    }

    pub fn window_closed(window: EntityId, cx: &mut App) {
        let windows = &mut cx.global_mut::<Self>().windows;
        if windows.len() > 1 {
            windows.retain(|(known, _)| *known != window);
            Self::note_session(cx);
        }
    }

    pub fn window_is(shape: WindowShape, cx: &mut App) {
        if Self::history(cx).window != Some(shape) {
            Self::note(Change::Window(shape), cx);
        }
    }

    pub fn sight_is(sight: Sight, cx: &mut App) {
        if Self::history(cx).sight != Some(sight) {
            Self::note(Change::Sight(sight), cx);
        }
    }

    fn note_session(cx: &mut App) {
        let memory = cx.global::<Self>();
        let mut session = Session::default();
        for (_, shown) in &memory.windows {
            let current = shown.paths.get(shown.current);
            for path in &shown.paths {
                if memory.silent.contains(path) {
                    continue;
                }
                if Some(path) == current {
                    session.current = session.paths.len();
                }
                session.paths.push(path.clone());
            }
        }
        if Self::history(cx).session != session {
            Self::note(Change::Session(session), cx);
        }
    }

    fn note(change: Change, cx: &mut App) {
        cx.update_global(|memory: &mut Self, _| {
            change.apply(&mut memory.entries);
            memory.history = History::read(&memory.entries);
            add(&mut memory.unwritten, change);
        });
        Self::write_soon(cx);
    }

    fn write_soon(cx: &mut App) {
        let memory = cx.global::<Self>();
        if memory.shelf.is_none() || memory.writing.is_some() {
            return;
        }
        let wait = WRITES_AFTER * (1 << memory.failures.min(MOST_DOUBLINGS));
        let writing = cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            let job = cx.update_global(|memory: &mut Self, _| memory.job());
            let written = match job {
                Some((shelf, changes)) => {
                    cx.background_executor()
                        .spawn(async move { write(&shelf, &changes) })
                        .await
                }
                None => None,
            };
            cx.update_global(|memory: &mut Self, _| {
                memory.writing = None;
                memory.finish(written);
            });
            cx.update(|cx| {
                if !cx.global::<Self>().unwritten.is_empty() {
                    Self::write_soon(cx);
                }
            });
        });
        cx.global_mut::<Self>().writing = Some(writing);
    }

    fn finish(&mut self, written: Option<Entries>) {
        let tried = std::mem::take(&mut self.on_the_way);
        let Some(entries) = written else {
            self.failures += 1;
            let later = std::mem::replace(&mut self.unwritten, tried);
            for change in later {
                add(&mut self.unwritten, change);
            }
            return;
        };
        self.failures = 0;
        if self.unwritten.is_empty() {
            self.history = History::read(&entries);
            self.entries = entries;
        }
    }

    fn job(&mut self) -> Option<(Shelf, Vec<Change>)> {
        let shelf = self.shelf.clone()?;
        self.on_the_way.append(&mut self.unwritten);
        (!self.on_the_way.is_empty()).then(|| (shelf, self.on_the_way.clone()))
    }

    pub fn write_now(&mut self) {
        self.writing = None;
        if let Some((shelf, changes)) = self.job() {
            write(&shelf, &changes);
        }
    }
}

fn add(changes: &mut Vec<Change>, change: Change) {
    changes.retain(|known| !change.replaces(known));
    changes.push(change);
}

fn write(shelf: &Shelf, changes: &[Change]) -> Option<Entries> {
    let written = shelf.change(|entries| {
        for change in changes {
            change.apply(entries);
        }
    });
    match written {
        Ok(entries) => Some(entries),
        Err(error) => {
            eprintln!("recto: {error}");
            None
        }
    }
}
