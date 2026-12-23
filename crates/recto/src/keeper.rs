use crate::preferences::{Appearance, Preferences};
use crate::storage::{Entries, Shelf};
use gpui::{App, BorrowAppContext, Global, SharedString, Task, WindowAppearance};
use std::time::Duration;

const WRITES_AFTER: Duration = Duration::from_millis(400);

#[derive(Default)]
pub struct Keeper {
    shelf: Option<Shelf>,
    now: Preferences,
    stored: Preferences,
    system_reduces_motion: bool,
    failure: Option<SharedString>,
    is_writing: bool,
    revision: u64,
    writing: Option<Task<()>>,
    checking: Option<Task<()>>,
}

impl Global for Keeper {}

impl Keeper {
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
        cx.on_app_quit(|cx| {
            cx.update_global(|keeper: &mut Self, _| keeper.write_now());
            async {}
        })
        .detach();
    }

    pub fn use_shelf(shelf: Shelf, entries: &Entries, cx: &mut App) {
        cx.update_global(|keeper: &mut Self, _| {
            keeper.stored = Preferences::read(entries);
            keeper.now = keeper.stored.clone();
            keeper.shelf = Some(shelf);
        });
        Self::apply(cx);
    }

    pub fn preferences(cx: &App) -> &Preferences {
        &cx.global::<Self>().now
    }

    pub fn failure(cx: &App) -> Option<SharedString> {
        cx.global::<Self>().failure.clone()
    }

    pub fn change(cx: &mut App, change: impl FnOnce(&mut Preferences)) {
        let changed = cx.update_global(|keeper: &mut Self, _| {
            let before = keeper.now.clone();
            change(&mut keeper.now);
            keeper.now != before
        });
        if changed {
            Self::apply(cx);
            Self::write_soon(cx);
        }
    }

    pub fn reduces_motion(cx: &App) -> bool {
        let keeper = cx.global::<Self>();
        keeper
            .now
            .reduce_motion
            .unwrap_or(keeper.system_reduces_motion)
    }

    pub fn toggle_motion(cx: &mut App) {
        let (wanted, system) = (
            !Self::reduces_motion(cx),
            cx.global::<Self>().system_reduces_motion,
        );
        Self::change(cx, |preferences| {
            preferences.reduce_motion = (wanted != system).then_some(wanted);
        });
    }

    pub fn hear_system_motion(reduced: bool, cx: &mut App) {
        if cx.global::<Self>().system_reduces_motion == reduced {
            return;
        }
        cx.update_global(|keeper: &mut Self, _| keeper.system_reduces_motion = reduced);
        Self::apply(cx);
    }

    fn apply(cx: &mut App) {
        let reduced = Self::reduces_motion(cx);
        cx.set_reduce_motion(reduced);
        cx.set_window_appearance(match Self::preferences(cx).appearance {
            Appearance::System => None,
            Appearance::Light => Some(WindowAppearance::Light),
            Appearance::Dark => Some(WindowAppearance::Dark),
        });
    }

    fn write_soon(cx: &mut App) {
        let keeper = cx.global::<Self>();
        if keeper.shelf.is_none() || keeper.is_writing {
            return;
        }
        let writing = cx.spawn(async move |cx| {
            cx.background_executor().timer(WRITES_AFTER).await;
            let Some((shelf, stored, now)) = cx.update_global(|keeper: &mut Self, _| {
                let shelf = keeper.shelf.clone()?;
                keeper.is_writing = keeper.now != keeper.stored;
                keeper
                    .is_writing
                    .then(|| (shelf, keeper.stored.clone(), keeper.now.clone()))
            }) else {
                return;
            };
            let written = now.clone();
            let result = cx
                .background_executor()
                .spawn(async move { shelf.change(|entries| now.write_changes(&stored, entries)) })
                .await;
            cx.update(|cx| {
                let is_behind = cx.update_global(|keeper: &mut Self, _| {
                    keeper.is_writing = false;
                    match result {
                        Ok(entries) => {
                            keeper.failure = None;
                            keeper.adopt(&entries, &written);
                        }
                        Err(error) => keeper.failure = Some(error.to_string().into()),
                    }
                    keeper.now != written && keeper.now != keeper.stored
                });
                Self::apply(cx);
                if is_behind {
                    Self::write_soon(cx);
                }
            });
        });
        cx.global_mut::<Self>().writing = Some(writing);
    }

    fn adopt(&mut self, entries: &Entries, before: &Preferences) {
        self.now = self.now.merged_with(before, entries);
        self.stored = Preferences::read(entries);
        self.revision += 1;
    }

    fn write_now(&mut self) {
        self.writing = None;
        if let Some(shelf) = &self.shelf
            && self.now != self.stored
        {
            let (now, stored) = (&self.now, &self.stored);
            match shelf.change(|entries| now.write_changes(stored, entries)) {
                Ok(_) => self.stored = self.now.clone(),
                Err(error) => eprintln!("recto: {error}"),
            }
        }
    }

    pub fn look_for_changes(cx: &mut App) {
        let keeper = cx.global::<Self>();
        let revision = keeper.revision;
        let Some(shelf) = keeper.shelf.clone() else {
            return;
        };
        let checking = cx.spawn(async move |cx| {
            let entries = cx
                .background_executor()
                .spawn(async move { shelf.read() })
                .await;
            cx.update(|cx| {
                let keeper = cx.global::<Self>();
                let is_outdated = keeper.is_writing || keeper.revision != revision;
                if is_outdated || Preferences::read(&entries) == keeper.stored {
                    return;
                }
                cx.update_global(|keeper: &mut Self, _| {
                    let before = keeper.stored.clone();
                    keeper.adopt(&entries, &before);
                });
                Self::apply(cx);
            });
        });
        cx.global_mut::<Self>().checking = Some(checking);
    }
}
