use super::writing::script_of;
use crate::app::{Recto, TabId};
use crate::edits::{Catalogue, Changes, Edits, Overview};
use crate::lettering::warm_up;
use crate::motion::Beat;
use crate::session::{Reader, Tab};
use gpui::{Context, Window};
use recto_document::Document;
use recto_edit::{
    EditError, EditSession, FormNotices, Permissions, SaveError, Signatures, Snapshot,
};
use recto_render::Verdict;
use std::collections::BTreeSet;
use std::time::Duration;

const AFTER_FIRST_PAGE: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Obstacle {
    Encryption,
    Damaged,
    Other(String),
}

impl From<&SaveError> for Obstacle {
    fn from(error: &SaveError) -> Self {
        match error {
            SaveError::Encryption(_) => Self::Encryption,
            SaveError::Damaged | SaveError::Unverified => Self::Damaged,
            other => Self::Other(other.to_string()),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Facts {
    pub obstacle: Option<Obstacle>,
    pub permissions: Permissions,
    pub signatures: Signatures,
    pub notices: FormNotices,
}

impl Facts {
    fn of_hostile_document() -> Self {
        Self {
            obstacle: Some(Obstacle::Damaged),
            permissions: Permissions::UNRESTRICTED,
            signatures: Signatures::default(),
            notices: FormNotices::default(),
        }
    }
}

struct Prepared {
    overview: Overview,
    facts: Facts,
    display: Option<(Document, Vec<usize>)>,
}

fn length_of(document: &Document) -> usize {
    document.pdf().data().as_ref().len()
}

pub(crate) fn rehearse(document: &Document) {
    let session = EditSession::new(document.clone());
    prepare(&session.snapshot(), document);
    session.rehearse_filling();
}

fn prepare(snapshot: &Snapshot, document: &Document) -> Prepared {
    let display = snapshot.document();
    let scan = EditSession::new(document.clone());
    let annotations: Vec<_> = (0..document.page_count())
        .map(|page| (page, scan.annotations(page)))
        .filter(|(_, annotations)| !annotations.is_empty())
        .collect();
    let fields = scan.fields();
    let pages_with_fields: BTreeSet<usize> = fields
        .iter()
        .flat_map(|field| field.widgets.iter().map(|widget| widget.page))
        .collect();
    let display = display
        .ok()
        .filter(|display| length_of(display) != length_of(document))
        .map(|display| {
            let mut pages: BTreeSet<usize> = annotations.iter().map(|(page, _)| *page).collect();
            pages.extend(&pages_with_fields);
            (display, pages.into_iter().collect())
        });
    Prepared {
        facts: Facts {
            obstacle: scan.check_writable().err().as_ref().map(Obstacle::from),
            permissions: scan.permissions().unwrap_or(Permissions::UNRESTRICTED),
            signatures: scan.signatures().clone(),
            notices: scan.form_notices().clone(),
        },
        overview: Overview {
            catalogue: Catalogue::of(annotations),
            stops: pages_with_fields
                .into_iter()
                .map(|page| (page, scan.tab_order(page)))
                .collect(),
            fields,
        },
        display,
    }
}

impl Reader {
    pub(in crate::app) fn sign_as(&mut self, author: &str) {
        if let Some(edits) = &mut self.edits {
            edits.sign_as(author, &self.document);
        }
    }

    fn start_editing(&mut self, author: &str) {
        if self.edits.is_some() {
            return;
        }
        let edits = Edits::new(
            self.document.clone(),
            (!self.is_recovered).then_some(self.path.as_path()),
            author,
        );
        self.edits = Some(Box::new(edits));
        self.is_prepared = false;
    }

    fn take_preparation(&mut self) -> Option<Snapshot> {
        let verdict = self.renderer.verdict();
        if verdict == Verdict::Pending || std::mem::replace(&mut self.is_prepared, true) {
            return None;
        }
        if verdict == Verdict::Hostile {
            self.facts = Some(Facts::of_hostile_document());
            return None;
        }
        Some(self.edits.as_ref()?.session().snapshot())
    }
}

impl Recto {
    pub(in crate::app) fn edits(&self) -> Option<&Edits> {
        self.current_tab()?.reader()?.edits.as_deref()
    }

    pub(in crate::app) fn edits_mut(&mut self) -> Option<&mut Edits> {
        self.current_tab_mut()?.reader_mut()?.edits.as_deref_mut()
    }

    pub(in crate::app) fn reader_of(&mut self, id: TabId) -> Option<&mut Reader> {
        self.tabs
            .iter_mut()
            .find(|tab| tab.id == id)
            .and_then(Tab::reader_mut)
    }

    pub(in crate::app) fn prepare_edits(&mut self, id: TabId, cx: &mut Context<Self>) {
        let rest = if self.has_early_steps() {
            Duration::ZERO
        } else {
            AFTER_FIRST_PAGE
        };
        self.prepare_edits_after(id, rest, cx);
    }

    pub(super) fn prepare_edits_after(
        &mut self,
        id: TabId,
        rest: Duration,
        cx: &mut Context<Self>,
    ) {
        let author = self.preferences.author.clone();
        let Some(reader) = self.reader_of(id) else {
            return;
        };
        reader.start_editing(&author);
        let Some(snapshot) = reader.take_preparation() else {
            return;
        };
        let document = reader.document.clone();
        let edition = reader.edition;
        let wait = cx.background_executor().timer(rest);
        let preparing = cx.background_executor().spawn(async move {
            wait.await;
            prepare(&snapshot, &document)
        });
        cx.spawn(async move |app, cx| {
            let prepared = preparing.await;
            let _ = app.update(cx, |app, cx| {
                app.receive_prepared(id, edition, prepared, cx)
            });
        })
        .detach();
    }

    fn receive_prepared(
        &mut self,
        id: TabId,
        edition: u64,
        prepared: Prepared,
        cx: &mut Context<Self>,
    ) {
        let Some(reader) = self
            .reader_of(id)
            .filter(|reader| reader.edition == edition)
        else {
            return;
        };
        reader.facts = Some(prepared.facts);
        let Some(edits) = &mut reader.edits else {
            return;
        };
        let is_untouched = edits.is_untouched();
        edits.become_ready(prepared.overview);
        warm_up(edits.families_to_write_in().into_iter().map(script_of), cx);
        if let Some((document, pages)) = prepared.display {
            if is_untouched {
                reader.renderer.replace_document(document, &pages);
            } else {
                edits.mark_stale(pages);
            }
        }
        let xfa = reader.facts.as_ref().map(|facts| facts.notices.xfa);
        if self.current == Some(id)
            && let Some(xfa) = xfa
        {
            self.notice_form(xfa, cx);
        }
        cx.notify();
    }

    pub(in crate::app) fn change<T>(
        &mut self,
        change: impl FnOnce(&mut Changes<'_>) -> Result<T, EditError>,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        let result = self.edits_mut()?.change(change);
        self.order_display(cx);
        self.keep_changes(cx);
        cx.notify();
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.explain_refusal(&error, cx);
                None
            }
        }
    }

    pub(in crate::app) fn order_display(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<TabId> = self.tabs.iter().map(|tab| tab.id).collect();
        for id in ids {
            let Some(reader) = self.reader_of(id) else {
                continue;
            };
            let edition = reader.edition;
            let Some(order) = reader.edits.as_mut().and_then(|edits| edits.order()) else {
                continue;
            };
            let building = cx.background_executor().spawn(async move { order.build() });
            cx.spawn(async move |app, cx| {
                let (revision, result) = building.await;
                let _ = app.update(cx, |app, cx| {
                    app.receive_display(id, edition, revision, result, cx);
                });
            })
            .detach();
        }
    }

    fn receive_display(
        &mut self,
        id: TabId,
        edition: u64,
        revision: u64,
        result: Result<Document, SaveError>,
        cx: &mut Context<Self>,
    ) {
        let edits = self
            .reader_of(id)
            .filter(|reader| reader.edition == edition)
            .and_then(|reader| reader.edits.as_mut());
        let Some(edits) = edits else {
            return;
        };
        if let Some(error) = edits.receive(revision, result) {
            edits.withdraw_last();
            edits.forget_stale_pages();
            self.explain_obstacle(&Obstacle::from(&error), cx);
        }
        self.order_display(cx);
        cx.notify();
    }

    pub(in crate::app) fn settle_edits(&mut self, beat: Beat) -> bool {
        let mut moving = self
            .desk
            .marking
            .as_mut()
            .is_some_and(|sweep| sweep.advance(beat));
        let current = self.current;
        for tab in &mut self.tabs {
            let is_current = Some(tab.id) == current;
            let Some(reader) = tab.reader_mut() else {
                continue;
            };
            let Some(edits) = &mut reader.edits else {
                continue;
            };
            let advances = edits.advance(beat);
            moving |= advances && is_current;
            if let Some(delivery) = edits.deliver() {
                reader
                    .renderer
                    .replace_document(delivery.document, &delivery.pages);
            }
        }
        moving
    }

    pub(in crate::app) fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.desk.writing.as_ref() {
            Some(writing) => {
                let writer = writing.writer.clone();
                writer.update(cx, |writer, cx| writer.step_back(window, cx));
            }
            None => self.undo(cx),
        }
    }

    pub(in crate::app) fn undo(&mut self, cx: &mut Context<Self>) {
        self.take_step(Edits::undo, cx);
    }

    pub(in crate::app) fn redo(&mut self, cx: &mut Context<Self>) {
        self.take_step(Edits::redo, cx);
    }

    fn take_step(
        &mut self,
        step: impl FnOnce(&mut Edits) -> Option<Vec<usize>>,
        cx: &mut Context<Self>,
    ) {
        self.stir(cx);
        self.desk.ink_run = None;
        self.desk.undo_flow.jump(0.0);
        self.desk.undo_flow.aim(1.0);
        let Some(pages) = self.edits_mut().and_then(step) else {
            return;
        };
        self.refresh_picked(cx);
        self.order_display(cx);
        self.keep_changes(cx);
        self.reveal_pages(&pages, cx);
        cx.notify();
    }

    fn reveal_pages(&mut self, pages: &[usize], cx: &mut Context<Self>) {
        let hidden = self
            .with_reader(|reader| {
                let visible = reader.viewport.visible_pages(&reader.pages);
                let is_shown = pages.iter().any(|page| visible.contains(page));
                (!is_shown).then(|| pages.first().copied()).flatten()
            })
            .flatten();
        if let Some(page) = hidden {
            self.go_to_page(page, cx);
        }
    }
}
