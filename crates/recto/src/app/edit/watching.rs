use super::messages::{Answer, Asked};
use super::saving::After;
use crate::app::{Recto, Tab, TabId};
use crate::arrangement::Arrangement;
use crate::disk::{Content, News, Stamp, Watch};
use crate::session::{read_document, title_of};
use gpui::{Context, Window};
use recto_document::Document;
use recto_text::TextLayers;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOOK_EVERY: Duration = Duration::from_millis(1000);

impl Recto {
    pub(in crate::app) fn watch_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.desk.safety.is_watching, true) {
            return;
        }
        cx.spawn_in(window, async move |app, cx| {
            loop {
                cx.background_executor().timer(LOOK_EVERY).await;
                let Ok(paths) = app.read_with(cx, |app, _| app.watched_files()) else {
                    return;
                };
                let stamps = cx
                    .background_executor()
                    .spawn(async move {
                        paths
                            .into_iter()
                            .map(|(id, path)| {
                                let stamp = Stamp::of(&path);
                                (id, path, stamp)
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;
                let goes_on = app.update_in(cx, |app, window, cx| {
                    for (id, path, stamp) in stamps {
                        app.hear_of_file(id, &path, stamp, window, cx);
                    }
                });
                if goes_on.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn watched_files(&self) -> Vec<(TabId, PathBuf)> {
        self.tabs
            .iter()
            .filter(|tab| {
                tab.reader()
                    .is_some_and(|reader| !reader.saves.is_running())
            })
            .map(|tab| (tab.id, tab.path.clone()))
            .collect()
    }

    fn hear_of_file(
        &mut self,
        id: TabId,
        path: &Path,
        stamp: Option<Stamp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let texts = self.texts;
        let Some(reader) = self
            .reader_of(id)
            .filter(|reader| reader.path == path && !reader.saves.is_running())
        else {
            return;
        };
        match reader.watch.look(stamp) {
            News::Nothing => {}
            News::Missing => {
                let title = texts.changed_missing_title(&title_of(path));
                let text = format!("{title}. {}", texts.changed_missing_text());
                self.tell(text, None, cx);
            }
            News::Changed => {
                let (content, document) = (reader.watch.content.clone(), reader.document.clone());
                let is_recovered = reader.is_recovered;
                let path = path.to_owned();
                let comparing = cx
                    .background_executor()
                    .spawn(async move { content.is_in(&path, &document) });
                cx.spawn_in(window, async move |app, cx| {
                    let is_same = comparing.await;
                    let _ = app.update_in(cx, |app, window, cx| {
                        if let Some(reader) = app.reader_of(id) {
                            reader.watch.accept();
                        }
                        if !is_same && !is_recovered {
                            app.hear_of_change(id, window, cx);
                        }
                    });
                })
                .detach();
            }
        }
    }

    fn is_busy_in(&self, id: TabId) -> bool {
        self.is_changed(id)
            || self.current == Some(id) && (self.is_writing() || self.desk.act.is_some())
    }

    fn hear_of_change(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_busy_in(id) {
            self.reload(id, false, window, cx);
            return;
        }
        if self.is_asking() {
            return;
        }
        let texts = self.texts;
        self.activate(id, window, cx);
        self.finish_writing(window, cx);
        let asked = Asked {
            tab: Some(id),
            after: After::Stay,
            title: texts.changed_title(&self.title_of_tab(id)).into(),
            text: texts.changed_text().into(),
            answers: vec![
                (texts.changed_reload(), Answer::Reload),
                (texts.changed_keep(), Answer::KeepOpen),
            ],
        };
        self.ask(asked, window, cx);
    }

    pub(super) fn reload(
        &mut self,
        id: TabId,
        discards_changes: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(reader) = self.reader_of(id) else {
            return;
        };
        let (path, password) = (reader.path.clone(), reader.password.clone());
        let reading = cx.background_executor().spawn(async move {
            let stamp = Stamp::of(&path);
            let document = read_document(&path, password.as_deref()).ok()?;
            Some((document, stamp))
        });
        cx.spawn_in(window, async move |app, cx| {
            let Some((document, stamp)) = reading.await else {
                return;
            };
            let _ = app.update_in(cx, |app, window, cx| {
                if !discards_changes && app.is_busy_in(id) {
                    app.hear_of_change(id, window, cx);
                } else {
                    app.receive_reloaded(id, document, stamp, window, cx);
                }
            });
        })
        .detach();
    }

    fn receive_reloaded(
        &mut self,
        id: TabId,
        document: Document,
        stamp: Option<Stamp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_current = self.current == Some(id);
        let is_saving = self
            .tab_of(id)
            .and_then(Tab::reader)
            .is_none_or(|reader| reader.saves.is_running());
        if is_saving {
            return;
        }
        if is_current {
            self.desk.writing = None;
            self.drop_everything_picked();
            self.leave_field(window, cx);
        }
        let Some(reader) = self.reader_of(id) else {
            return;
        };
        let pages: Vec<usize> = (0..document.page_count()).collect();
        reader.renderer.replace_document(document.clone(), &pages);
        let (layout, turns) = (reader.pages.layout(), reader.pages.turns());
        reader.pages = Arrangement::of(&document, layout, turns);
        reader.whirl = None;
        reader.texts = TextLayers::new(document.clone());
        reader.document = document;
        reader.links.clear();
        reader.known.clear();
        reader.preparing.clear();
        reader.attempted.clear();
        reader.prepared = 0..0;
        reader.selection = None;
        reader.finding = None;
        reader.recognition = None;
        reader.is_recognized_soon = false;
        reader.edits = None;
        reader.facts = None;
        reader.has_text = None;
        reader.is_recovered = false;
        reader.edition += 1;
        if let Some(shelter) = reader.leave_shelter() {
            shelter.tear_down();
        }
        reader.watch = Watch::new(Content::Opened, stamp);
        reader
            .viewport
            .nudge(crate::viewport::Spot::new(0.0, 0.0), &reader.pages);
        self.read_contents_again(id, cx);
        if is_current {
            self.refresh_contents();
            self.search_again(cx);
            self.say(self.texts.changed_reloaded(), cx);
        }
        cx.notify();
    }

    fn read_contents_again(&self, id: TabId, cx: &mut Context<Self>) {
        let Some(reader) = self.tab_of(id).and_then(Tab::reader) else {
            return;
        };
        let (document, edition) = (reader.document.clone(), reader.edition);
        let reading = cx
            .background_executor()
            .spawn(async move { document.outline() });
        cx.spawn(async move |app, cx| {
            let contents = reading.await;
            let _ = app.update(cx, |app, cx| {
                if let Some(reader) = app.reader_of(id)
                    && reader.edition == edition
                {
                    reader.contents = contents;
                }
                if app.current == Some(id) {
                    app.refresh_contents();
                }
                cx.notify();
            });
        })
        .detach();
    }
}
