use super::display::Obstacle;
use super::messages::{Answer, Asked, MessageAction};
use super::recovering::Leaving;
use crate::app::{Recto, Tab, TabId};
use crate::disk::{Content, Fingerprint, Stamp, Watch};
use crate::session::title_of;
use gpui::{App, Context, SharedString, Window, WindowHandle};
use recto_edit::{ChangeKind, SaveError, Saved, SignatureEffect, Snapshot, StorageError};
use recto_render::Verdict;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum After {
    Stay,
    Close(TabId),
    Leave { quits: bool, copied: Vec<TabId> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum How {
    InPlace,
    Over(PathBuf),
    To(PathBuf),
    Copy(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Errand {
    how: How,
    after: After,
}

#[derive(Debug)]
struct Running {
    version: u64,
    how: How,
    after: After,
}

#[derive(Debug, Default)]
pub(crate) struct Saves {
    running: Option<Running>,
    waiting: VecDeque<Errand>,
}

impl Saves {
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }
}

struct Written {
    result: Result<Saved, SaveError>,
    print: Option<Fingerprint>,
    stamp: Option<Stamp>,
}

struct Home {
    path: PathBuf,
    rescued: Option<Option<Fingerprint>>,
}

fn write(snapshot: &Snapshot, how: &How, home: &Home) -> Written {
    let (target, result) = match how {
        How::InPlace => {
            let result = match home.rescued {
                Some(known) if !is_still(&home.path, known) => Err(SaveError::ChangedOnDisk),
                Some(_) => snapshot.save_as(&home.path),
                None => snapshot.save(),
            };
            (Some(&home.path), result)
        }
        How::Over(path) | How::To(path) => (Some(path), snapshot.save_as(path)),
        How::Copy(path) => (None, snapshot.save_as(path)),
    };
    let target = target.filter(|_| result.is_ok());
    Written {
        result,
        print: target.and_then(|path| Fingerprint::of_file(path).ok()),
        stamp: target.and_then(|path| Stamp::of(path)),
    }
}

fn is_still(path: &Path, known: Option<Fingerprint>) -> bool {
    match Fingerprint::of_file(path) {
        Ok(found) => known == Some(found),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

fn with_extension(path: PathBuf) -> PathBuf {
    let has_one = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"));
    if has_one {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".pdf");
    PathBuf::from(name)
}

fn windows_of(cx: &App) -> Vec<WindowHandle<Recto>> {
    let mut windows: Vec<_> = cx.active_window().into_iter().collect();
    for window in cx.windows() {
        if !windows.contains(&window) {
            windows.push(window);
        }
    }
    windows
        .into_iter()
        .filter_map(|window| window.downcast::<Recto>())
        .collect()
}

pub(crate) fn quit_when_all_agree(cx: &mut App) {
    let windows = windows_of(cx);
    for window in &windows {
        let agrees = window.update(cx, |app, window, cx| {
            let agrees = app.may_leave(true, window, cx);
            if !agrees {
                window.activate_window();
            }
            agrees
        });
        if matches!(agrees, Ok(false)) {
            return;
        }
    }
    let mut waits = false;
    for window in &windows {
        let _ = window.update(cx, |app, window, _| {
            app.desk.safety.leaves = true;
            waits |= app.parts_later(true, window);
        });
    }
    if !waits {
        cx.quit();
    }
}

fn stay_after_all(cx: &mut App) {
    for window in windows_of(cx) {
        let _ = window.update(cx, |app, _, _| {
            app.desk.safety.leaves = false;
            app.desk.safety.leaving = None;
        });
    }
}

impl Recto {
    pub(in crate::app) fn tab_of(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub(super) fn title_of_tab(&self, id: TabId) -> SharedString {
        self.tab_of(id)
            .map(|tab| tab.title.clone())
            .unwrap_or_default()
    }

    pub(in crate::app) fn is_changed(&self, id: TabId) -> bool {
        self.tab_of(id)
            .and_then(Tab::reader)
            .is_some_and(crate::session::Reader::is_changed)
    }

    fn changed_tabs(&self) -> Vec<TabId> {
        self.tabs
            .iter()
            .map(|tab| tab.id)
            .filter(|id| self.is_changed(*id))
            .collect()
    }

    pub fn annotations(&self) -> Vec<recto_edit::Annotation> {
        self.edits()
            .map(|edits| edits.catalogue.all().cloned().collect())
            .unwrap_or_default()
    }

    pub fn is_ready_to_edit(&self) -> bool {
        self.edits().is_some_and(crate::edits::Edits::is_ready)
    }

    pub fn refuses_to_edit(&self) -> bool {
        self.current_tab()
            .and_then(Tab::reader)
            .and_then(|reader| reader.facts.as_ref())
            .is_some_and(|facts| facts.obstacle.is_some())
    }

    pub fn is_saving(&self) -> bool {
        self.tabs
            .iter()
            .filter_map(Tab::reader)
            .any(|reader| reader.saves.is_running())
    }

    pub fn is_settled_on_pages(&self) -> bool {
        self.edits().is_none_or(crate::edits::Edits::is_settled)
    }

    pub fn has_unsaved_changes(&self) -> bool {
        !self.changed_tabs().is_empty()
    }

    pub(in crate::app) fn save_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store_writing(cx);
        let Some(id) = self.current else {
            return;
        };
        let is_missing = self
            .tab_of(id)
            .and_then(Tab::reader)
            .is_some_and(|reader| reader.watch.is_missing());
        if is_missing || self.is_changed(id) {
            self.save(id, After::Stay, window, cx);
        }
    }

    pub(in crate::app) fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store_writing(cx);
        if let Some(id) = self.current {
            self.choose_target(id, false, After::Stay, window, cx);
        }
    }

    pub(in crate::app) fn save_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store_writing(cx);
        if let Some(id) = self.current {
            self.choose_target(id, true, After::Stay, window, cx);
        }
    }

    fn save(&mut self, id: TabId, after: After, window: &mut Window, cx: &mut Context<Self>) {
        self.prepare_edits(id, cx);
        let Some(effect) = self.effect_on_signatures(id) else {
            self.write_file(id, How::InPlace, after, window, cx);
            return;
        };
        let texts = self.texts;
        let text = match effect {
            SignatureEffect::BreaksCertification => texts.signed_text(),
            _ => texts.signed_text_later_change(),
        };
        let asked = Asked {
            tab: Some(id),
            after,
            title: texts.signed_title().into(),
            text: text.into(),
            answers: vec![
                (texts.common_cancel(), Answer::Cancel),
                (texts.signed_save_anyway(), Answer::SaveAnyway),
                (texts.signed_save_copy(), Answer::SaveCopy),
            ],
        };
        self.ask(asked, window, cx);
    }

    fn effect_on_signatures(&self, id: TabId) -> Option<SignatureEffect> {
        let reader = self.tab_of(id)?.reader()?;
        if reader.saves_signed {
            return None;
        }
        let edits = reader.edits.as_ref()?;
        let signatures = match &reader.facts {
            Some(facts) => &facts.signatures,
            None if reader.renderer.verdict() == Verdict::Harmless => edits.session().signatures(),
            None => return None,
        };
        let effects = [
            Some(ChangeKind::Annotations),
            edits.has_filled_fields().then_some(ChangeKind::FormFields),
        ];
        let effects = || {
            effects
                .into_iter()
                .flatten()
                .map(|kind| signatures.effect_of(kind))
                .filter(|effect| *effect != SignatureEffect::None)
        };
        effects()
            .find(|effect| *effect == SignatureEffect::BreaksCertification)
            .or_else(|| effects().next())
    }

    fn write_file(
        &mut self,
        id: TabId,
        how: How,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prepare_edits(id, cx);
        let Some(reader) = self.reader_of(id) else {
            return;
        };
        if reader.saves.is_running() {
            let errand = Errand { how, after };
            if !reader.saves.waiting.contains(&errand) {
                reader.saves.waiting.push_back(errand);
            }
            return;
        }
        let Some(edits) = &reader.edits else {
            return;
        };
        let snapshot = edits.session().snapshot();
        reader.saves.running = Some(Running {
            version: edits.version(),
            how: how.clone(),
            after,
        });
        let home = Home {
            path: reader.path.clone(),
            rescued: reader.is_recovered.then_some(reader.rescued_print),
        };
        let writing = cx
            .background_executor()
            .spawn(async move { write(&snapshot, &how, &home) });
        cx.spawn_in(window, async move |app, cx| {
            let written = writing.await;
            let _ = app.update_in(cx, |app, window, cx| {
                app.receive_written(id, written, window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn receive_written(
        &mut self,
        id: TabId,
        written: Written,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(reader) = self.reader_of(id) else {
            return;
        };
        let Some(running) = reader.saves.running.take() else {
            return;
        };
        let Running {
            version,
            how,
            mut after,
        } = running;
        let saved = match written.result {
            Ok(saved) => saved,
            Err(SaveError::Missing) => {
                let path = reader.path.clone();
                self.write_file(id, How::Over(path), after, window, cx);
                return;
            }
            Err(error) => {
                reader.saves.waiting.clear();
                self.desk.safety.leaving = None;
                self.desk.safety.leaves = false;
                self.explain_failure(id, &how, &error, after, window, cx);
                return;
            }
        };
        let is_same_version = reader
            .edits
            .as_ref()
            .is_none_or(|edits| edits.version() == version);
        let is_copy = matches!(how, How::Copy(_));
        if !is_copy {
            self.adopt_saved(id, saved, written.print, written.stamp, cx);
        }
        self.confirm_saved(id, &how, cx);
        if is_copy {
            let is_whole =
                is_same_version && !(self.current == Some(id) && self.has_unstored_text(cx));
            match &mut after {
                After::Leave { copied, .. } if is_whole => copied.push(id),
                After::Close(_) if !is_whole => after = After::Stay,
                _ => {}
            }
        }
        let next = self
            .reader_of(id)
            .and_then(|reader| reader.saves.waiting.pop_front());
        if let Some(next) = next {
            let after = if next.after == After::Stay {
                after
            } else {
                next.after
            };
            self.write_file(id, next.how, after, window, cx);
            return;
        }
        if after == After::Stay {
            self.leave_once_written(cx);
            return;
        }
        if self.current == Some(id) {
            self.finish_writing(window, cx);
        }
        if !is_copy && self.is_changed(id) {
            self.save(id, after, window, cx);
        } else {
            self.go_on(after, window, cx);
        }
        cx.notify();
    }

    fn adopt_saved(
        &mut self,
        id: TabId,
        saved: Saved,
        print: Option<Fingerprint>,
        stamp: Option<Stamp>,
        cx: &mut Context<Self>,
    ) {
        let Some(reader) = self.reader_of(id) else {
            return;
        };
        if let Some(edits) = &mut reader.edits {
            edits.mark_saved(saved);
        }
        reader.is_recovered = false;
        let content = print.map_or_else(|| reader.watch.content.clone(), Content::Saved);
        reader.watch = Watch::new(content, stamp);
        if !reader.is_changed()
            && let Some(shelter) = reader.leave_shelter()
        {
            cx.background_executor()
                .spawn(async move { shelter.tear_down() })
                .detach();
        }
        cx.notify();
    }

    fn confirm_saved(&mut self, id: TabId, how: &How, cx: &mut Context<Self>) {
        let texts = self.texts;
        match how {
            How::To(path) => {
                self.rename_tab(id, path, cx);
                self.say(texts.file_saved_as(&title_of(path)), cx);
            }
            How::Copy(path) => {
                self.say(texts.file_saved_as(&title_of(path)), cx);
                return;
            }
            How::InPlace | How::Over(_) => self.say(texts.file_saved(), cx),
        }
        if self.current == Some(id) {
            self.mention_missing_fields(cx);
        }
    }

    fn rename_tab(&mut self, id: TabId, path: &Path, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
            path.clone_into(&mut tab.path);
            tab.title = title_of(path);
            if let Some(reader) = tab.reader_mut() {
                path.clone_into(&mut reader.path);
            }
        }
        let is_protected = self.tab_of(id).is_some_and(|tab| tab.is_protected);
        self.remember_opening(id, is_protected, cx);
        self.note_reading(cx);
    }

    fn mention_missing_fields(&mut self, cx: &mut Context<Self>) {
        let missing = self.missing_fields();
        if let Some(first) = missing.first() {
            let action = (
                SharedString::from(self.texts.form_show_missing()),
                MessageAction::ShowField(*first),
            );
            let text = self.texts.form_required_missing(missing.len());
            let text = format!("{}. {text}", self.texts.file_saved());
            self.tell(text, Some(action), cx);
        }
    }

    fn explain_failure(
        &mut self,
        id: TabId,
        how: &How,
        error: &SaveError,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let texts = self.texts;
        let name = match how {
            How::To(path) | How::Copy(path) => title_of(path),
            How::InPlace | How::Over(_) => self.title_of_tab(id),
        };
        let cancel = (texts.common_cancel(), Answer::Cancel);
        let elsewhere = if matches!(how, How::Copy(_)) {
            (texts.file_save_copy(), Answer::SaveCopy)
        } else {
            (texts.file_save_as(), Answer::SaveAs)
        };
        let retry = (texts.common_retry(), Answer::Write(how.clone()));
        let mut title = texts.save_failed_title(&name);
        let (text, answers): (SharedString, _) = match error {
            SaveError::ChangedOnDisk => {
                title = texts.changed_title(&name);
                let path = self.reader_of(id).map(|reader| reader.path.clone());
                let over = Answer::Write(How::Over(path.unwrap_or_default()));
                (
                    texts.changed_save_text().into(),
                    vec![cancel, (texts.changed_overwrite(), over), elsewhere],
                )
            }
            SaveError::Storage(StorageError::WriteProtected) => (
                texts.save_failed_read_only().into(),
                vec![cancel, elsewhere],
            ),
            SaveError::Storage(StorageError::FolderNotWritable) => {
                (texts.save_failed_folder().into(), vec![cancel, elsewhere])
            }
            SaveError::Storage(StorageError::DiskFull) => (
                texts.save_failed_space().into(),
                vec![cancel, elsewhere, retry],
            ),
            SaveError::Damaged | SaveError::Unverified => {
                (texts.save_failed_damaged().into(), vec![cancel])
            }
            SaveError::Encryption(_) => (texts.save_failed_encryption().into(), vec![cancel]),
            SaveError::Storage(StorageError::Failed(reason)) => (
                texts.save_failed_other(&reason.to_string()).into(),
                vec![cancel, elsewhere, retry],
            ),
            other => (
                texts.save_failed_other(&other.to_string()).into(),
                vec![cancel, elsewhere, retry],
            ),
        };
        let asked = Asked {
            tab: Some(id),
            after,
            title: title.into(),
            text,
            answers,
        };
        self.ask(asked, window, cx);
    }

    fn choose_target(
        &mut self,
        id: TabId,
        is_copy: bool,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tab_of(id).filter(|tab| tab.reader().is_some()) else {
            return;
        };
        let folder = tab.path.parent().map(Path::to_owned).unwrap_or_default();
        let stem = tab.path.file_stem().map(|stem| stem.to_string_lossy());
        let stem = stem.unwrap_or_default();
        let name = if is_copy {
            format!("{}.pdf", self.texts.file_copy_suffix(&stem))
        } else {
            format!("{stem}.pdf")
        };
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |app, cx| {
            let Ok(Ok(Some(chosen))) = chosen.await else {
                return;
            };
            let (path, replaces_unasked) = cx
                .background_executor()
                .spawn(async move {
                    let path = with_extension(chosen.clone());
                    let replaces_unasked = path != chosen && path.exists();
                    (path, replaces_unasked)
                })
                .await;
            let _ = app.update_in(cx, |app, window, cx| {
                let title = title_of(&path);
                let how = if is_copy {
                    How::Copy(path)
                } else {
                    How::To(path)
                };
                if replaces_unasked {
                    app.ask_to_replace(id, &title, how, after, window, cx);
                } else {
                    app.write_file(id, how, after, window, cx);
                }
            });
        })
        .detach();
    }

    fn ask_to_replace(
        &mut self,
        id: TabId,
        title: &str,
        how: How,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let texts = self.texts;
        let other_name = if matches!(how, How::Copy(_)) {
            (texts.file_save_copy(), Answer::SaveCopy)
        } else {
            (texts.file_save_as(), Answer::SaveAs)
        };
        let asked = Asked {
            tab: Some(id),
            after,
            title: texts.replace_title(title).into(),
            text: texts.replace_text().into(),
            answers: vec![
                (texts.common_cancel(), Answer::Cancel),
                (texts.replace_confirm(), Answer::Write(how)),
                other_name,
            ],
        };
        self.ask(asked, window, cx);
    }

    pub(super) fn follow_answer(
        &mut self,
        answer: Answer,
        tab: Option<TabId>,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (answer, tab) {
            (Answer::Save, Some(id)) => self.save(id, after, window, cx),
            (Answer::SaveAll, _) => self.go_on(after, window, cx),
            (Answer::Discard, _) => self.discard(after, window, cx),
            (Answer::SaveAs, Some(id)) => self.choose_target(id, false, after, window, cx),
            (Answer::SaveCopy, Some(id)) => self.choose_target(id, true, after, window, cx),
            (Answer::Write(how), Some(id)) => self.write_file(id, how, after, window, cx),
            (Answer::SaveAnyway, Some(id)) => {
                if let Some(reader) = self.reader_of(id) {
                    reader.saves_signed = true;
                }
                self.write_file(id, How::InPlace, after, window, cx);
            }
            (Answer::Reload, Some(id)) => self.reload(id, true, window, cx),
            (Answer::KeepOpen, Some(id)) => {
                if let Some(reader) = self.reader_of(id) {
                    reader.watch.accept();
                }
            }
            (Answer::Cancel, _) if matches!(after, After::Leave { .. }) => {
                cx.defer(stay_after_all);
            }
            _ => {}
        }
    }

    fn go_on(&mut self, after: After, window: &mut Window, cx: &mut Context<Self>) {
        match after {
            After::Stay => {}
            After::Close(id) => {
                self.forget_changes(id);
                self.close(id, window, cx);
            }
            After::Leave { quits, copied } => {
                self.finish_writing(window, cx);
                let next = self
                    .changed_tabs()
                    .into_iter()
                    .find(|id| !copied.contains(id));
                match next {
                    Some(next) => {
                        self.activate(next, window, cx);
                        self.save(next, After::Leave { quits, copied }, window, cx);
                    }
                    None => self.leave_now(quits, window, cx),
                }
            }
        }
    }

    fn discard(&mut self, after: After, window: &mut Window, cx: &mut Context<Self>) {
        match after {
            After::Stay => {}
            After::Close(id) => {
                self.forget_changes(id);
                self.close(id, window, cx);
            }
            After::Leave { quits, .. } => {
                self.leave_now(quits, window, cx);
            }
        }
    }

    fn forget_changes(&mut self, id: TabId) {
        let (own, others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.desk.rescued)
            .into_iter()
            .partition(|(tab, _)| *tab == id);
        self.desk.rescued = others;
        for (_, rescued) in own {
            rescued.clear_away();
        }
        if let Some(reader) = self.reader_of(id) {
            reader.edits = None;
            reader.is_recovered = false;
            if let Some(shelter) = reader.leave_shelter() {
                shelter.tear_down();
            }
        }
    }

    fn leave_now(&mut self, quits: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.desk.safety.leaves = true;
        if quits {
            cx.defer(quit_when_all_agree);
        } else if !self.parts_later(false, window) {
            window.remove_window();
        }
    }

    fn parts_later(&mut self, quits: bool, window: &Window) -> bool {
        for id in self.changed_tabs() {
            self.forget_changes(id);
        }
        let waits = self.is_writing_files();
        if waits {
            self.desk.safety.leaving = Some(Leaving {
                quits,
                window: window.window_handle(),
            });
        }
        waits
    }

    pub(in crate::app) fn leave_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_leave(false, window, cx) {
            window.remove_window();
        }
    }

    pub fn waits_for_an_answer(&self) -> bool {
        self.is_asking() || self.is_signing() || self.is_choosing_print()
    }

    fn joins_running_save(&mut self, id: TabId, after: After) -> bool {
        let Some(reader) = self.reader_of(id) else {
            return false;
        };
        let version = reader.edits.as_ref().map(|edits| edits.version());
        let is_alone = reader.saves.waiting.is_empty();
        match &mut reader.saves.running {
            Some(running)
                if is_alone
                    && running.after == After::Stay
                    && !matches!(running.how, How::Copy(_))
                    && Some(running.version) == version =>
            {
                running.after = after;
                true
            }
            _ => false,
        }
    }

    pub(in crate::app) fn may_close_tab(
        &mut self,
        id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.current == Some(id) {
            self.finish_writing(window, cx);
        }
        if !self.is_changed(id) {
            return true;
        }
        if self.joins_running_save(id, After::Close(id)) {
            return false;
        }
        self.activate(id, window, cx);
        self.ask_about_changes(Some(id), 1, After::Close(id), window, cx);
        false
    }

    pub(in crate::app) fn may_leave(
        &mut self,
        quits: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.desk.safety.leaves {
            return true;
        }
        self.leave_print_dialog(None, cx);
        self.finish_writing(window, cx);
        let changed = self.changed_tabs();
        let after = After::Leave {
            quits,
            copied: Vec::new(),
        };
        match changed.as_slice() {
            [] if self.is_writing_files() => self.leave_now(quits, window, cx),
            [] => return true,
            [only] => {
                let only = *only;
                if self.joins_running_save(only, after.clone()) {
                    return false;
                }
                self.activate(only, window, cx);
                self.ask_about_changes(Some(only), 1, after, window, cx);
            }
            several => self.ask_about_changes(None, several.len(), after, window, cx),
        }
        false
    }

    fn ask_about_changes(
        &mut self,
        tab: Option<TabId>,
        count: usize,
        after: After,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let texts = self.texts;
        let (title, save) = match tab {
            Some(id) => (
                texts.unsaved_title(&self.title_of_tab(id)),
                texts.unsaved_save(),
            ),
            None => (texts.unsaved_title_several(count), texts.unsaved_save_all()),
        };
        let answer = if matches!(after, After::Leave { .. }) {
            Answer::SaveAll
        } else {
            Answer::Save
        };
        let asked = Asked {
            tab,
            after,
            title: title.into(),
            text: texts.unsaved_text().into(),
            answers: vec![
                (texts.unsaved_discard(), Answer::Discard),
                (texts.common_cancel(), Answer::Cancel),
                (save, answer),
            ],
        };
        self.ask(asked, window, cx);
    }

    pub(in crate::app) fn explain_obstacle(&mut self, obstacle: &Obstacle, cx: &mut Context<Self>) {
        let texts = self.texts;
        let text = match obstacle {
            Obstacle::Encryption => SharedString::from(texts.save_failed_encryption()),
            Obstacle::Damaged => texts.save_failed_damaged().into(),
            Obstacle::Other(reason) => texts.save_failed_other(reason).into(),
        };
        self.tell(text, None, cx);
    }
}
