use super::Recto;
use crate::arrangement::PageLayout;
use crate::viewport::Fit;
use crate::whirl::Whirl;
use gpui::{Context, Task, Window};
use std::time::Duration;

const MOST_WAITS: usize = 40;
const BETWEEN_LOOKS: Duration = Duration::from_millis(8);

pub(super) struct WaitingTurns {
    turns: Vec<bool>,
    _task: Task<()>,
}

impl Recto {
    pub(super) fn is_dark(&self, window: &Window) -> bool {
        self.preferences.appearance.is_dark(window.appearance())
    }

    pub(super) fn fit(&mut self, fit: Fit, cx: &mut Context<Self>) {
        if self.is_presenting() {
            return;
        }
        self.stir(cx);
        self.with_reader(|reader| reader.viewport.fit_to(fit, &reader.pages));
        cx.notify();
    }

    pub fn page_layout(&self) -> Option<PageLayout> {
        Some(self.current_tab()?.reader()?.pages.layout())
    }

    pub fn quarter_turns(&self) -> Option<i64> {
        Some(self.current_tab()?.reader()?.pages.turns().quarters())
    }

    pub fn arrange_pages(&mut self, layout: PageLayout, cx: &mut Context<Self>) {
        if self.is_presenting() || self.page_layout().is_none_or(|known| known == layout) {
            return;
        }
        self.stir(cx);
        self.hide_selection_bar(cx);
        self.close_link(cx);
        self.with_reader(|reader| reader.arrange(layout));
        self.soften_if_still();
        cx.notify();
    }

    pub fn turn_view(&mut self, to_the_right: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_presenting() {
            return;
        }
        self.stir(cx);
        self.hide_selection_bar(cx);
        self.close_link(cx);
        if let Some(waiting) = &mut self.turning {
            waiting.turns.push(to_the_right);
            return;
        }
        let is_whirling = self
            .current_tab()
            .and_then(super::Tab::reader)
            .is_some_and(|reader| reader.whirl.is_some());
        self.leave_document(window, cx);
        if self.still || is_whirling {
            self.turn_now(to_the_right, None, cx);
            return;
        }
        let tab = self.current;
        let task = cx.spawn_in(window, async move |app, cx| {
            for _ in 0..MOST_WAITS {
                let is_settled = app.read_with(cx, |app, _| app.is_settled_on_pages());
                if is_settled.unwrap_or(true) {
                    break;
                }
                cx.background_executor().timer(BETWEEN_LOOKS).await;
            }
            let unturned = app
                .update_in(cx, |app, window, _| app.pages_to_turn(window))
                .ok()
                .flatten();
            let mut whirl = match unturned {
                Some(unturned) => {
                    let flattening = cx
                        .background_executor()
                        .spawn(async move { unturned.flattened() });
                    Some(flattening.await)
                }
                None => None,
            };
            let _ = app.update(cx, |app, cx| {
                let turns = app.turning.take().map(|waiting| waiting.turns);
                if app.current != tab {
                    return;
                }
                for to_the_right in turns.unwrap_or_default() {
                    app.turn_now(to_the_right, whirl.take(), cx);
                }
            });
        });
        self.turning = Some(WaitingTurns {
            turns: vec![to_the_right],
            _task: task,
        });
    }

    fn turn_now(&mut self, to_the_right: bool, whirl: Option<Whirl>, cx: &mut Context<Self>) {
        let forgotten = self.with_reader(|reader| {
            if whirl.is_some() {
                reader.whirl = whirl;
            }
            if let Some(whirl) = &mut reader.whirl {
                whirl.go_on(to_the_right);
            }
            reader.turn(to_the_right)
        });
        self.unneeded.extend(forgotten.unwrap_or_default());
        self.landing.stop();
        self.refresh_thumbnails();
        self.soften_if_still();
        cx.notify();
    }

    fn soften_if_still(&mut self) {
        if self.still {
            self.chrome.arrival.jump(0.0);
            self.chrome.arrival.aim(1.0);
        }
    }
}
