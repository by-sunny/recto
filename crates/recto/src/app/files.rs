use super::Recto;
use crate::chrome::{Mode, TabId};
use crate::controls::Control;
use crate::field::{Field, FieldEvent};
use crate::memory::Memory;
use crate::recovery::Rescued;
use crate::session::{
    Opened, Reader, Refusal, Stage, Tab, Trouble, open_file, open_rescued, title_of,
};
use futures_channel::mpsc::UnboundedReceiver;
use futures_util::StreamExt;
use gpui::{Context, Entity, Focusable, PathPromptOptions, Window};
use recto_render::{Update, Verdict};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

const REMEMBERED_CLOSED_TABS: usize = 20;

impl Recto {
    pub fn open(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.tabs.iter_mut().find(|tab| tab.path == path) {
            let id = open.id;
            let is_retried = matches!(open.stage, Stage::Failed(_));
            if is_retried {
                open.stage = Stage::Opening;
            }
            self.activate(id, window, cx);
            if is_retried {
                self.load(id, path, None, window, cx);
            }
            return;
        }
        let id = self.add_tab(&path, window, cx);
        self.load(id, path, None, window, cx);
    }

    pub fn open_ready(
        &mut self,
        path: &Path,
        result: Result<Opened, Refusal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.tab_for(path, window, cx);
        self.receive(id, 0, result, window, cx);
    }

    pub fn open_awaited(
        &mut self,
        path: &Path,
        arriving: Receiver<Result<Opened, Refusal>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.tab_for(path, window, cx);
        let waiting = cx
            .background_executor()
            .spawn(async move { arriving.recv() });
        cx.spawn_in(window, async move |app, cx| {
            if let Ok(result) = waiting.await {
                let _ = app.update_in(cx, |app, window, cx| {
                    app.receive(id, 0, result, window, cx);
                });
            }
        })
        .detach();
    }

    fn tab_for(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> TabId {
        let known = self
            .tabs
            .iter_mut()
            .find(|tab| tab.path == path)
            .map(|tab| {
                tab.is_asleep = false;
                tab.id
            });
        match known {
            Some(id) => {
                self.activate(id, window, cx);
                id
            }
            None => self.add_tab(path, window, cx),
        }
    }

    pub(super) fn add_tab(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> TabId {
        let id = self.insert_tab(path, None);
        self.activate(id, window, cx);
        id
    }

    pub(super) fn insert_tab(&mut self, path: &Path, rescued: Option<Rescued>) -> TabId {
        self.next_tab += 1;
        let id = TabId(self.next_tab);
        let after = self
            .current
            .and_then(|current| self.position_of(current))
            .map_or(self.tabs.len(), |position| position + 1);
        self.tabs.insert(
            after,
            Tab {
                id,
                path: path.to_owned(),
                title: title_of(path),
                stage: Stage::Opening,
                is_protected: false,
                leaves_trace: false,
                is_asleep: false,
                rescued,
                loads: 0,
            },
        );
        id
    }

    fn put_rescued_beside_work(&mut self, id: TabId) -> Option<TabId> {
        let is_at_work = self.is_busy_in(id);
        let tab = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id && tab.reader().is_some())?;
        let path = tab.path.clone();
        let rescued = tab.rescued.take_if(|_| is_at_work)?;
        Some(self.insert_tab(&path, Some(rescued)))
    }

    fn make_room_for_reader(&mut self, id: TabId, cx: &mut Context<Self>) {
        let is_current = self.current == Some(id);
        let is_open = self
            .tabs
            .iter()
            .any(|tab| tab.id == id && tab.reader().is_some());
        if !is_open {
            return;
        }
        if is_current {
            self.note_reading(cx);
            self.drop_everything_but_early_steps();
        }
        let former = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id)
            .map(|tab| std::mem::replace(&mut tab.stage, Stage::Opening));
        if let Some(Stage::Open(former)) = former {
            self.unneeded.extend(former.all_pictures());
        }
    }

    pub(super) fn load(
        &mut self,
        id: TabId,
        path: PathBuf,
        password: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let foresight = (self.current == Some(id))
            .then(|| self.foresight(&path, window, cx))
            .flatten();
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return;
        };
        tab.loads += 1;
        let (load, rescued) = (tab.loads, tab.rescued.clone());
        let opening = cx.background_executor().spawn(async move {
            match rescued {
                Some(rescued) => open_rescued(&rescued, password.as_deref()),
                None => open_file(&path, password.as_deref(), foresight),
            }
        });
        cx.spawn_in(window, async move |app, cx| {
            let result = opening.await;
            let _ = app.update_in(cx, |app, window, cx| {
                app.receive(id, load, result, window, cx);
            });
        })
        .detach();
    }

    fn receive(
        &mut self,
        id: TabId,
        load: u64,
        result: Result<Opened, Refusal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_awaited = |tab: &Tab| tab.id == id && tab.loads == load;
        if !self.tabs.iter().any(is_awaited) {
            return;
        }
        let id = self.put_rescued_beside_work(id).unwrap_or(id);
        let frame = self.page_frame(window);
        let is_current = self.current == Some(id);
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return;
        };
        match result {
            Ok(opened) => {
                self.make_room_for_reader(id, cx);
                let reading = self.remember_opening(id, opened.is_protected(), cx);
                let path = self
                    .tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .map(|tab| tab.path.clone())
                    .unwrap_or_default();
                let (reader, updates) =
                    Reader::start(opened, &path, frame, reading, &self.preferences);
                self.listen(id, updates, cx);
                self.apply_page_colors(&reader);
                if !is_current {
                    reader.step_back();
                }
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.stage = Stage::Open(Box::new(reader));
                }
                self.read_contents(id, cx);
                self.welcome_reader(id, window, cx);
                if is_current {
                    self.password_field
                        .update(cx, |field, cx| field.set_text("", cx));
                    self.focus.focus(window, cx);
                    self.stir(cx);
                }
            }
            Err(Refusal::Locked { rejected }) => {
                tab.stage = Stage::Locked {
                    rejected,
                    trying: false,
                };
                tab.leaves_trace = false;
                let path = tab.path.clone();
                self.note_session(cx);
                Memory::forget(&path, cx);
                if is_current {
                    self.password_field.update(cx, Field::select_all);
                    self.password_field.focus_handle(cx).focus(window, cx);
                }
            }
            Err(Refusal::Failed(trouble)) => {
                let missing = (trouble == Trouble::Missing).then(|| tab.path.clone());
                tab.stage = Stage::Failed(trouble);
                self.note_session(cx);
                if let Some(path) = missing {
                    forget_if_deleted(path, cx);
                }
            }
        }
        cx.notify();
    }

    fn listen(&self, id: TabId, mut updates: UnboundedReceiver<Update>, cx: &mut Context<Self>) {
        cx.spawn(async move |app, cx| {
            while let Some(update) = updates.next().await {
                let heard = app.update(cx, |app, cx| app.hear(id, update, cx));
                if heard.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn read_contents(&mut self, id: TabId, cx: &mut Context<Self>) {
        let reader = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id)
            .and_then(Tab::reader_mut);
        let Some(reader) = reader else {
            return;
        };
        match reader.renderer.verdict() {
            Verdict::Harmless => {}
            Verdict::Pending => return,
            Verdict::Hostile => {
                reader.contents.clear();
                if self.current == Some(id) {
                    self.refresh_contents();
                }
                return;
            }
        }
        let (document, edition) = (reader.document.clone(), reader.edition);
        let reading = cx
            .background_executor()
            .spawn(async move { document.outline() });
        cx.spawn(async move |app, cx| {
            let contents = reading.await;
            let _ = app.update(cx, |app, cx| {
                if let Some(reader) = app
                    .tabs
                    .iter_mut()
                    .find(|tab| tab.id == id)
                    .and_then(Tab::reader_mut)
                    .filter(|reader| reader.edition == edition)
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

    pub fn activate(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if self.current == Some(id) {
            return;
        }
        self.stop_presenting(window, cx);
        self.note_reading(cx);
        if self.mode == Mode::Search {
            self.set_mode(Mode::Read, window, cx);
        }
        self.drag = None;
        if !self.is_moving_tabs() {
            self.release_held(cx);
        }
        self.leave_document(window, cx);
        self.close_menu(cx);
        self.close_link(cx);
        self.clear_selection(cx);
        if let Some(reader) = self.current_tab().and_then(Tab::reader) {
            reader.step_back();
        }
        self.current = Some(id);
        self.landing.stop();
        self.editing_page = false;
        if let Some(reader) = self.current_tab().and_then(Tab::reader) {
            reader.come_forward();
        }
        self.chrome.arrival.jump(0.0);
        self.chrome.arrival.aim(1.0);
        self.refresh_contents();
        self.password_field
            .update(cx, |field, cx| field.set_text("", cx));
        if self.is_locked() {
            self.password_field.focus_handle(cx).focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        self.stir(cx);
        self.wake(id, window, cx);
        self.note_session(cx);
        cx.notify();
    }

    pub(super) fn close_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.current {
            Some(id) => self.close(id, window, cx),
            None => self.leave_window(window, cx),
        }
    }

    pub(super) fn close(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_close_tab(id, window, cx) {
            return;
        }
        self.leave_print_dialog(Some(id), cx);
        let Some(position) = self.position_of(id) else {
            return;
        };
        if self.current == Some(id) {
            self.stop_presenting(window, cx);
            self.note_reading(cx);
            if self.mode != Mode::Read {
                self.set_mode(Mode::Read, window, cx);
            }
            let neighbour = self
                .tabs
                .get(position + 1)
                .or_else(|| {
                    position
                        .checked_sub(1)
                        .and_then(|before| self.tabs.get(before))
                })
                .map(|tab| tab.id);
            match neighbour {
                Some(neighbour) => self.activate(neighbour, window, cx),
                None => {
                    self.current = None;
                    self.side_open = false;
                    self.close_menu(cx);
                    self.close_link(cx);
                    self.clear_selection(cx);
                    self.focus.focus(window, cx);
                }
            }
        }
        let tab = self.tabs.remove(position);
        if let Some(reader) = tab.reader() {
            self.unneeded.extend(reader.all_pictures());
        }
        self.note_session(cx);
        self.controls
            .forget(|control| control == Control::Tab(id) || control == Control::CloseTab(id));
        self.closed.push(tab.path);
        if self.closed.len() > REMEMBERED_CLOSED_TABS {
            self.closed.remove(0);
        }
        cx.notify();
    }

    pub(super) fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.closed.pop() {
            self.open(path, window, cx);
        }
    }

    pub(super) fn step_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.tabs.len() as isize;
        let position = self.current.and_then(|current| self.position_of(current));
        if let Some(position) = position
            && count > 1
        {
            let next = (position as isize + step).rem_euclid(count) as usize;
            self.activate(self.tabs[next].id, window, cx);
        }
    }

    pub(super) fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(self.texts.welcome_title().into()),
        });
        cx.spawn_in(window, async move |app, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await {
                let _ = app.update_in(cx, |app, window, cx| app.open_all(paths, window, cx));
            }
        })
        .detach();
    }

    pub(super) fn open_all(
        &mut self,
        paths: impl IntoIterator<Item = PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in paths {
            if !path.is_dir() {
                self.open(path, window, cx);
            }
        }
    }

    pub(super) fn password_changed(
        &mut self,
        _: &Entity<Field>,
        event: &FieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FieldEvent::Submitted { .. } => self.unlock(window, cx),
            FieldEvent::Changed => cx.notify(),
            FieldEvent::Left => self.focus.focus(window, cx),
        }
    }

    pub(super) fn unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = self.password_field.read(cx).text().to_owned();
        if password.is_empty() {
            self.password_field.focus_handle(cx).focus(window, cx);
            return;
        }
        let Some(tab) = self.current_tab_mut() else {
            return;
        };
        let Stage::Locked { trying, .. } = &mut tab.stage else {
            return;
        };
        if std::mem::replace(trying, true) {
            return;
        }
        let (id, path) = (tab.id, tab.path.clone());
        self.load(id, path, Some(password), window, cx);
        cx.notify();
    }
}

fn forget_if_deleted(path: PathBuf, cx: &mut Context<Recto>) {
    let looking = cx.background_executor().spawn(async move {
        let folder = path.parent().and_then(|folder| folder.read_dir().ok());
        let is_reachable = folder.is_some_and(|mut files| files.next().is_some());
        is_reachable.then_some(path)
    });
    cx.spawn(async move |_, cx| {
        if let Some(path) = looking.await {
            cx.update(|cx| Memory::forget(&path, cx));
        }
    })
    .detach();
}
