use super::saving::quit_when_all_agree;
use super::writing::Subject;
use crate::app::{Recto, Tab, TabId};
use crate::disk::{Content, Fingerprint, Stamp, Watch};
use crate::edits::{Draft, WorkInProgress};
use crate::recovery::{Rescued, Shelter, abandoned};
use crate::session::Reader;
use gpui::{AnyWindowHandle, Context, Window};
use recto_document::{Document, PagePoint};
use recto_edit::{AnnotationContent, FieldValue, NewAnnotation};
use std::path::PathBuf;
use std::time::Duration;

const KEEP_AFTER: Duration = Duration::from_millis(1500);

pub(crate) struct Leaving {
    pub quits: bool,
    pub window: AnyWindowHandle,
}

#[derive(Default)]
pub(crate) struct Safety {
    pub folder: Option<PathBuf>,
    pub leaves: bool,
    pub leaving: Option<Leaving>,
    pub is_watching: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sheltered {
    version: u64,
    draft: Option<Draft>,
}

struct Storing {
    folder: PathBuf,
    path: PathBuf,
    on_disk: Option<Fingerprint>,
    document: Document,
    work: WorkInProgress,
}

impl Storing {
    fn run(self, shelter: Option<Shelter>) -> (Option<Shelter>, bool) {
        let mut shelter = shelter;
        let is_stored = self.store_in(&mut shelter).is_some();
        (shelter, is_stored)
    }

    fn store_in(&self, shelter: &mut Option<Shelter>) -> Option<()> {
        let base = self.document.pdf().data();
        let base = base.as_ref();
        let whole = self.work.to_bytes().ok()?;
        let on_disk = self.on_disk.unwrap_or_else(|| Fingerprint::of(base));
        let shelter = match shelter {
            Some(shelter) => shelter,
            None => shelter.insert(Shelter::build(&self.folder).ok()?),
        };
        shelter.keep(&self.path, on_disk, base, &whole).ok()
    }
}

impl Reader {
    fn storing_in(&mut self, folder: PathBuf, state: &Sheltered) -> Option<Storing> {
        let on_disk = match &self.watch.content {
            Content::Saved(print) => Some(*print),
            Content::Opened => self.rescued_print,
        };
        let work = self.edits.as_mut()?.work_in_progress(state.draft.clone());
        Some(Storing {
            folder,
            path: self.path.clone(),
            on_disk,
            document: self.document.clone(),
            work,
        })
    }

    pub(super) fn leave_shelter(&mut self) -> Option<Shelter> {
        self.sheltered = None;
        self.shelter.take()
    }
}

impl Recto {
    pub fn keep_recovery_copies_in(&mut self, folder: PathBuf) {
        self.desk.safety.folder = Some(folder);
    }

    pub(super) fn is_writing_files(&self) -> bool {
        self.is_sending_pages()
            || self
                .tabs
                .iter()
                .filter_map(Tab::reader)
                .any(|reader| reader.is_sheltering || reader.saves.is_running())
    }

    pub(in crate::app) fn keep_changes(&mut self, cx: &mut Context<Self>) {
        if self.desk.safety.folder.is_none() || self.desk.keeping.is_some() {
            return;
        }
        self.desk.keeping = Some(cx.spawn(async move |app, cx| {
            cx.background_executor().timer(KEEP_AFTER).await;
            let _ = app.update(cx, |app, cx| {
                app.desk.keeping = None;
                app.store_recovery_copies(cx);
            });
        }));
    }

    pub(in crate::app) fn draft_in_progress(&self, cx: &Context<Self>) -> Option<Draft> {
        let writing = self.desk.writing.as_ref()?;
        let text = writing.writer.read(cx).text().to_owned();
        match &writing.subject {
            Subject::Text(draft) if text.trim().is_empty() && draft.id.is_none() => None,
            Subject::Text(draft) => {
                let content = draft.content(&text);
                Some(match draft.id {
                    Some(id) => Draft::Changed {
                        id,
                        content,
                        color: draft.color,
                    },
                    None => {
                        Draft::New(NewAnnotation::new(draft.page, content).with_color(draft.color))
                    }
                })
            }
            Subject::Note(note) => match note.id {
                Some(id) => Some(Draft::Comment { id, comment: text }),
                None if text.trim().is_empty() => None,
                None => {
                    let position = PagePoint {
                        x: note.anchor.left,
                        y: note.anchor.top,
                    };
                    let new = NewAnnotation::new(note.page, AnnotationContent::Note { position });
                    Some(Draft::New(new.with_color(note.color).with_comment(text)))
                }
            },
            Subject::Field(draft) if text == draft.original => None,
            Subject::Field(draft) => Some(Draft::Field {
                id: draft.id,
                value: FieldValue::Text(text),
            }),
        }
    }

    fn state_to_shelter(&self, id: TabId, cx: &Context<Self>) -> Option<Sheltered> {
        let reader = self.tab_of(id)?.reader()?;
        let edits = reader.edits.as_ref()?;
        let draft = (self.current == Some(id))
            .then(|| self.draft_in_progress(cx))
            .flatten();
        (reader.is_changed() || draft.is_some()).then(|| Sheltered {
            version: edits.version(),
            draft,
        })
    }

    fn store_recovery_copies(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.desk.safety.folder.clone() else {
            return;
        };
        let ids: Vec<TabId> = self.tabs.iter().map(|tab| tab.id).collect();
        for id in ids {
            let state = self.state_to_shelter(id, cx);
            let Some(reader) = self.reader_of(id).filter(|reader| !reader.is_sheltering) else {
                continue;
            };
            let Some(state) = state else {
                if !reader.is_changed()
                    && let Some(shelter) = reader.leave_shelter()
                {
                    shelter.tear_down();
                }
                continue;
            };
            if reader.sheltered.as_ref() == Some(&state) {
                continue;
            }
            let storing = reader.storing_in(folder.clone(), &state);
            let Some(storing) = storing else {
                continue;
            };
            let shelter = reader.shelter.take();
            reader.is_sheltering = true;
            let storing = cx
                .background_executor()
                .spawn(async move { storing.run(shelter) });
            cx.spawn(async move |app, cx| {
                let (shelter, is_stored) = storing.await;
                let _ = app.update(cx, |app, cx| {
                    app.receive_shelter(id, shelter, is_stored, state, cx);
                });
            })
            .detach();
        }
    }

    pub(in crate::app) fn keep_unsaved_now(&mut self, cx: &Context<Self>) {
        let Some(folder) = self.desk.safety.folder.clone() else {
            return;
        };
        if self.desk.safety.leaves {
            return;
        }
        let ids: Vec<TabId> = self.tabs.iter().map(|tab| tab.id).collect();
        for id in ids {
            let Some(state) = self.state_to_shelter(id, cx) else {
                continue;
            };
            let Some(reader) = self.reader_of(id) else {
                continue;
            };
            if reader.is_sheltering || reader.sheltered.as_ref() == Some(&state) {
                continue;
            }
            if let Some(storing) = reader.storing_in(folder.clone(), &state) {
                let (shelter, _) = storing.run(reader.shelter.take());
                reader.shelter = shelter;
            }
        }
    }

    fn receive_shelter(
        &mut self,
        id: TabId,
        shelter: Option<Shelter>,
        is_stored: bool,
        state: Sheltered,
        cx: &mut Context<Self>,
    ) {
        let now = self.state_to_shelter(id, cx);
        let is_needed = now.is_some();
        let is_current = now.as_ref() == Some(&state);
        match (self.reader_of(id), shelter) {
            (Some(reader), shelter) => {
                reader.is_sheltering = false;
                if is_needed {
                    reader.shelter = shelter;
                    reader.sheltered = is_stored.then_some(state);
                } else if let Some(shelter) = shelter {
                    reader.sheltered = None;
                    shelter.tear_down();
                }
            }
            (None, Some(shelter)) => shelter.tear_down(),
            (None, None) => {}
        }
        if is_stored && is_needed && !is_current {
            self.keep_changes(cx);
        }
        self.leave_once_written(cx);
    }

    pub(in crate::app) fn leave_once_written(&mut self, cx: &mut Context<Self>) {
        if self.is_writing_files() {
            return;
        }
        match self.desk.safety.leaving.take() {
            Some(leaving) if leaving.quits => cx.defer(quit_when_all_agree),
            Some(leaving) => cx.defer(move |cx| {
                let _ = leaving
                    .window
                    .update(cx, |_, window, _| window.remove_window());
            }),
            None => {}
        }
    }

    pub fn restore_unsaved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.desk.safety.folder.clone() else {
            return;
        };
        let looking = cx
            .background_executor()
            .spawn(async move { abandoned(&folder) });
        cx.spawn_in(window, async move |app, cx| {
            let found = looking.await;
            let _ = app.update_in(cx, |app, window, cx| {
                for rescued in found {
                    app.open_rescued(rescued, window, cx);
                }
            });
        })
        .detach();
    }

    fn open_rescued(&mut self, rescued: Rescued, window: &mut Window, cx: &mut Context<Self>) {
        let path = rescued.path.clone();
        let untouched = self
            .tabs
            .iter()
            .find(|tab| tab.path == path && tab.rescued.is_none() && !self.is_changed(tab.id))
            .map(|tab| tab.id);
        let id = match untouched {
            Some(id) => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.is_asleep = false;
                }
                id
            }
            None => self.insert_tab(&path, None),
        };
        let is_at_work = self
            .current
            .is_some_and(|current| self.is_busy_in(current) || self.has_early_steps());
        if !is_at_work {
            self.activate(id, window, cx);
        }
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            tab.rescued = Some(rescued);
        }
        self.load(id, path, None, window, cx);
    }

    pub(in crate::app) fn welcome_reader(
        &mut self,
        id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.watch_files(window, cx);
        let rescued = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.rescued.take());
        if let Some(rescued) = rescued {
            self.receive_rescued(id, rescued, cx);
        }
    }

    fn receive_rescued(&mut self, id: TabId, rescued: Rescued, cx: &mut Context<Self>) {
        if let Some(reader) = self.reader_of(id) {
            reader.is_recovered = true;
            reader.rescued_print = rescued.on_disk;
            reader.watch = Watch::new(
                rescued.on_disk.map_or(Content::Opened, Content::Saved),
                Stamp::of(&rescued.path),
            );
        }
        self.desk.rescued.push((id, rescued));
        self.tell(self.texts.recovered_hint(), None, cx);
        self.keep_changes(cx);
    }

    pub(in crate::app) fn forget_rescued_folders(&mut self, cx: &mut Context<Self>) {
        let is_covered = |id: TabId| {
            self.tab_of(id)
                .and_then(Tab::reader)
                .is_some_and(|reader| reader.sheltered.is_some() || !reader.is_recovered)
        };
        let (ready, others): (Vec<_>, Vec<_>) = self
            .desk
            .rescued
            .iter()
            .cloned()
            .partition(|(id, _)| is_covered(*id));
        if ready.is_empty() {
            return;
        }
        self.desk.rescued = others;
        cx.background_executor()
            .spawn(async move {
                for (_, rescued) in ready {
                    rescued.clear_away();
                }
            })
            .detach();
    }
}
