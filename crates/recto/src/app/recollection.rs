use super::Recto;
use crate::chrome::TabId;
use crate::history::{Reading, Session};
use crate::memory::Memory;
use crate::session::{Stage, Tab, title_of};
use gpui::{App, Context, Window};

impl Recto {
    pub fn lay_asleep(&mut self, session: Session, cx: &mut Context<Self>) {
        for path in session.paths {
            self.next_tab += 1;
            self.tabs.push(Tab {
                id: TabId(self.next_tab),
                title: title_of(&path),
                path,
                stage: Stage::Opening,
                is_protected: false,
                leaves_trace: true,
                is_asleep: true,
            });
        }
        cx.notify();
    }

    pub(super) fn wake(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let woken = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id && tab.is_asleep)
            .map(|tab| {
                tab.is_asleep = false;
                tab.path.clone()
            });
        if let Some(path) = woken {
            self.load(id, path, None, window, cx);
        }
    }

    pub(super) fn remember_opening(
        &mut self,
        id: TabId,
        is_protected: bool,
        cx: &mut App,
    ) -> Option<Reading> {
        let tab = self.tabs.iter_mut().find(|tab| tab.id == id)?;
        tab.is_protected = is_protected;
        tab.leaves_trace = !is_protected;
        let path = tab.path.clone();
        let reading = Memory::history(cx).reading_of(&path);
        if is_protected {
            Memory::forget(&path, cx);
        } else {
            Memory::opened(&path, cx);
        }
        self.note_session(cx);
        reading
    }

    pub(super) fn note_reading(&self, cx: &mut App) {
        if self.is_presenting() {
            return;
        }
        let noted = self
            .current_tab()
            .filter(|tab| tab.leaves_trace)
            .and_then(|tab| Some((tab.path.clone(), tab.reader()?.reading())));
        if let Some((path, reading)) = noted {
            Memory::read(&path, reading, cx);
        }
    }

    pub(super) fn note_session(&self, cx: &mut App) {
        let shown: Vec<_> = self
            .tabs
            .iter()
            .filter(|tab| tab.leaves_trace && !matches!(tab.stage, Stage::Failed(_)))
            .collect();
        let session = Session {
            current: shown
                .iter()
                .position(|tab| Some(tab.id) == self.current)
                .unwrap_or(0),
            paths: shown.iter().map(|tab| tab.path.clone()).collect(),
        };
        Memory::window_shows(self.id, session, cx);
    }

    pub(super) fn quitting(&mut self, cx: &mut Context<Self>) -> std::future::Ready<()> {
        self.note_reading(cx);
        cx.global_mut::<Memory>().write_now();
        std::future::ready(())
    }

    pub(super) fn released(&mut self, cx: &mut App) {
        self.note_reading(cx);
        Memory::window_closed(self.id, cx);
    }
}
