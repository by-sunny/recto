use super::{Recto, Tab, TabId};
use crate::recognition::Recognition;
use crate::session::Reader;
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use gpui::Context;
use recto_ocr::{Progress, ReadingState};
use recto_render::Verdict;
use recto_text::Selection;
use std::sync::Arc;
use std::time::Duration;

const AFTER_FIRST_PAGE: Duration = Duration::from_millis(250);

impl Reader {
    pub(super) fn select(&mut self, selection: Selection) {
        self.selection = Some(selection);
        self.keep_from_the_search();
        self.selected_layers.clear();
        self.follow_layers();
    }

    pub(super) fn follow_layers(&mut self) {
        let Some(selection) = &mut self.selection else {
            self.selected_layers.clear();
            return;
        };
        let ends = [*selection.pages().start(), *selection.pages().end()];
        self.selected_layers.retain(|(page, _)| ends.contains(page));
        for page in ends {
            let Some(layer) = self.texts.get_if_ready(page) else {
                continue;
            };
            let known = self
                .selected_layers
                .iter_mut()
                .find(|(known, _)| *known == page);
            match known {
                Some((_, known)) if Arc::ptr_eq(known, &layer) => {}
                Some((_, known)) => {
                    selection.follow(page, known, &layer);
                    *known = layer;
                }
                None => self.selected_layers.push((page, layer)),
            }
        }
    }

    fn began_selecting_on_empty(&self, page: usize) -> bool {
        self.selected_layers
            .iter()
            .any(|(known, layer)| *known == page && layer.is_empty())
    }

    fn may_be_recognized(&self) -> bool {
        self.recognition.is_none() && self.renderer.verdict() == Verdict::Harmless
    }

    fn progress(&self) -> Option<Progress> {
        self.recognition.as_ref().map(recto_ocr::Reading::progress)
    }
}

impl Recto {
    pub(super) fn begin_recognizing(&mut self, id: TabId, cx: &mut Context<Self>) {
        let is_due = self.reads_pictures
            && self
                .reader_of(id)
                .filter(|reader| reader.may_be_recognized())
                .is_some_and(|reader| !std::mem::replace(&mut reader.is_recognized_soon, true));
        if !is_due {
            return;
        }
        let page_is_shown = cx.background_executor().timer(AFTER_FIRST_PAGE);
        cx.spawn(async move |app, cx| {
            page_is_shown.await;
            let _ = app.update(cx, |app, cx| app.recognize(id, cx));
        })
        .detach();
    }

    fn recognize(&mut self, id: TabId, cx: &mut Context<Self>) {
        let is_current = self.current == Some(id);
        let room = Recognition::room(cx)
            .filter(|_| self.reads_pictures)
            .cloned();
        let Some(reader) = self.reader_of(id) else {
            return;
        };
        reader.is_recognized_soon = false;
        let Some(room) = room.filter(|_| reader.may_be_recognized()) else {
            return;
        };
        let (sender, mut inbox) = unbounded();
        let edition = reader.edition;
        let password = reader.document.password().map(str::to_owned);
        let layers = reader.texts.clone();
        let reading = room.read(layers, password, move |progress| {
            let _ = sender.unbounded_send(progress);
        });
        reading.look_at(reader.viewport.visible_pages(&reader.pages));
        reading.set_in_front(is_current);
        reader.recognition = Some(reading);
        cx.spawn(async move |app, cx| {
            while let Some(progress) = inbox.next().await {
                let heard = app.update(cx, |app, cx| {
                    app.hear_progress(id, edition, progress, cx);
                });
                if heard.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn hear_progress(
        &mut self,
        id: TabId,
        edition: u64,
        progress: Progress,
        cx: &mut Context<Self>,
    ) {
        let is_current = self.current == Some(id);
        let is_anchor = progress
            .page
            .is_some_and(|page| is_current && self.is_dragging_from(page));
        let Some(reader) = self
            .reader_of(id)
            .filter(|reader| reader.edition == edition)
        else {
            return;
        };
        reader.hear_state(progress.state);
        let visible = reader.viewport.visible_pages(&reader.pages);
        if let Some(page) = progress.page {
            reader.has_text = None;
            let begins_again = is_anchor && reader.began_selecting_on_empty(page);
            reader.follow_layers();
            if is_current {
                self.look_at_read_page(page, begins_again, visible.contains(&page), cx);
            }
        }
        if !is_current {
            return;
        }
        if self.is_searching() {
            self.explain_missing_text(cx);
            cx.notify();
        }
    }

    fn look_at_read_page(
        &mut self,
        page: usize,
        begins_again: bool,
        is_visible: bool,
        cx: &mut Context<Self>,
    ) {
        self.forget_excerpts_on(page);
        if begins_again {
            self.begin_selection_again();
        }
        if !is_visible {
            return;
        }
        if let Some(pointer) = self.pointer.filter(|_| self.drag.is_none()) {
            self.look_under(pointer, cx);
        }
        cx.notify();
    }

    pub(super) fn follow_recognition_setting(&mut self, cx: &mut Context<Self>) {
        self.reads_pictures = self.preferences.recognizes && Recognition::room(cx).is_some();
        if !self.reads_pictures {
            for reader in self.tabs.iter_mut().filter_map(Tab::reader_mut) {
                reader.recognition = None;
            }
        }
        cx.notify();
    }

    pub(super) fn progress_of(&self, reader: &Reader) -> Option<Progress> {
        reader.progress().or_else(|| {
            let is_expected = self.reads_pictures && reader.renderer.verdict() != Verdict::Hostile;
            is_expected.then_some(Progress {
                page: None,
                read: 0,
                expected: 0,
                state: ReadingState::Checking,
            })
        })
    }

    pub(super) fn can_recognize(&self) -> bool {
        self.current_tab()
            .and_then(Tab::reader)
            .and_then(|reader| self.progress_of(reader))
            .is_some_and(|progress| progress.state != ReadingState::Unavailable)
    }

    pub(super) fn forget_recognized_text(&mut self, cx: &mut Context<Self>) {
        let texts = self.texts;
        let forgetting = Recognition::forget_everything(cx);
        cx.spawn(async move |app, cx| {
            let outcome = forgetting.await;
            let _ = app.update(cx, |app, cx| match outcome {
                Ok(()) => app.say(texts.settings_recognition_forgotten(), cx),
                Err(reason) => app.say(texts.settings_recognition_not_forgotten(&reason), cx),
            });
        })
        .detach();
    }

    pub fn recognition_progress(&self) -> Option<Progress> {
        self.current_tab()?.reader()?.progress()
    }
}
