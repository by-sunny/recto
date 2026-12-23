use super::Recto;
use super::frame::Scene;
use super::parts::{drawing, place};
use crate::actions::POINTER_KEY;
use crate::arrangement::PageLayout;
use crate::chrome::{Mode, Rect};
use crate::history::Reading;
use crate::recognition::Recognition;
use crate::theme::faded;
use crate::viewport::{Frame, Spot};
use gpui::{
    ActivityGuard, AnyElement, Context, Keystroke, Pixels, Point, ScrollDelta, ScrollEvent, Task,
    TouchPhase, Window, fill, prelude::*,
};
use recto_document::Target;
use std::time::Duration;

const POINTER_RESTS_AFTER: Duration = Duration::from_millis(1800);
const LONGEST_WAIT: Duration = Duration::from_millis(500);
const NOTCH: f32 = 3.0;
const PUSH: f32 = 60.0;
const BETWEEN_SWIPES: Duration = Duration::from_millis(160);
const LONGEST_WAY_TO_FULL_SCREEN: Duration = Duration::from_secs(3);
const POINTER_JITTER: f32 = 2.0;

pub(super) struct Presentation {
    before: Reading,
    side_was_open: bool,
    began_in_full_screen: bool,
    reached_full_screen: bool,
    pub is_black: bool,
    pub leaving: Option<usize>,
    pub turned_at: std::time::Instant,
    pushed: f32,
    rolled_at: Option<std::time::Instant>,
    swiped: Option<f32>,
    pointer: Option<Point<Pixels>>,
    resting_pointer: Option<Task<()>>,
    _awake: Task<Option<ActivityGuard>>,
}

impl Presentation {
    pub fn waited_long_enough(&self, now: std::time::Instant) -> bool {
        now.saturating_duration_since(self.turned_at) > LONGEST_WAIT
    }
}

impl Recto {
    pub fn is_presenting(&self) -> bool {
        self.presentation.is_some()
    }

    pub fn is_blackened(&self) -> bool {
        self.presentation
            .as_ref()
            .is_some_and(|presentation| presentation.is_black)
    }

    pub(super) fn stage_frame(&self, window: &Window) -> Frame {
        let room = self.room(window);
        Frame {
            width: f64::from(room.width),
            height: f64::from(room.height),
            top: 0.0,
            bottom: 0.0,
            sides: 0.0,
        }
    }

    pub fn present(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_presenting() {
            self.stop_presenting(window, cx);
            return;
        }
        let Some(before) = self.with_reader(|reader| reader.reading()) else {
            return;
        };
        self.note_reading(cx);
        self.release_held(cx);
        self.leave_document(window, cx);
        self.close_menu(cx);
        self.close_link(cx);
        if self.mode != Mode::Read {
            self.set_mode(Mode::Read, window, cx);
        }
        self.clear_selection(cx);
        let began_in_full_screen = window.is_fullscreen();
        let awake = cx.prevent_idle_sleep(self.texts.view_presentation());
        self.presentation = Some(Presentation {
            before,
            side_was_open: std::mem::take(&mut self.side_open),
            began_in_full_screen,
            reached_full_screen: began_in_full_screen,
            is_black: false,
            leaving: None,
            turned_at: cx.background_executor().now(),
            pushed: 0.0,
            rolled_at: None,
            swiped: None,
            pointer: None,
            resting_pointer: None,
            _awake: cx
                .foreground_executor()
                .spawn(async move { awake.await.ok() }),
        });
        let frame = self.stage_frame(window);
        self.with_reader(|reader| {
            let next = reader
                .pages
                .rearranged(PageLayout::Single, reader.pages.turns());
            reader.viewport.enter_stage(frame, &reader.pages, &next);
            reader.pages = next;
        });
        self.chrome.slide.jump(1.0);
        self.left_early_at = None;
        if !began_in_full_screen {
            window.toggle_fullscreen();
        }
        self.focus.focus(window, cx);
        self.let_pointer_rest(window, cx);
        Recognition::note_activity(cx);
        cx.notify();
    }

    pub(super) fn stop_presenting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(presentation) = self.presentation.take() else {
            return;
        };
        self.side_open = presentation.side_was_open;
        let frame = self.page_frame(window);
        let before = presentation.before;
        self.with_reader(|reader| {
            let page = reader.page();
            let next = reader.pages.rearranged(before.layout, reader.pages.turns());
            let stayed = next.row_pages(page).contains(&before.place.page);
            let mut place = before.place;
            if !stayed {
                place.page = page;
                place.down = 0.0;
            }
            reader
                .viewport
                .leave_stage(frame, place, &reader.pages, &next);
            reader.pages = next;
        });
        if !presentation.began_in_full_screen {
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            } else if !presentation.reached_full_screen {
                self.left_early_at = Some(cx.background_executor().now());
            }
        }
        self.focus.focus(window, cx);
        self.stir(cx);
        cx.notify();
    }

    pub(super) fn follow_full_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_full = window.is_fullscreen();
        if let Some(left_at) = self.left_early_at
            && is_full
        {
            self.left_early_at = None;
            let now = cx.background_executor().now();
            let waited = now.saturating_duration_since(left_at);
            if !self.is_presenting() && waited < LONGEST_WAY_TO_FULL_SCREEN {
                cx.defer_in(window, |_, window, _| window.toggle_fullscreen());
            }
        }
        let has_left = self.presentation.as_mut().is_some_and(|presentation| {
            presentation.reached_full_screen |= is_full;
            presentation.reached_full_screen && !is_full
        });
        if has_left {
            cx.defer_in(window, |app, window, cx| app.stop_presenting(window, cx));
        }
    }

    pub(super) fn show_slide(&mut self, page: usize, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(presentation) = &mut self.presentation else {
            return;
        };
        Recognition::note_activity(cx);
        if std::mem::take(&mut presentation.is_black) {
            cx.notify();
            return;
        }
        presentation.turned_at = now;
        let Some((shown, page)) = self.with_reader(|reader| {
            let shown = reader.page();
            let page = page.min(reader.pages.last_page());
            if page != shown {
                reader.viewport.show_page(page, &reader.pages);
            }
            (shown, page)
        }) else {
            return;
        };
        if page != shown {
            if let Some(presentation) = &mut self.presentation {
                presentation.leaving = Some(shown);
            }
            self.chrome.slide.jump(0.0);
        }
        cx.notify();
    }

    pub(super) fn step_slide(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(page) = self.with_reader(|reader| reader.page()) {
            self.show_slide(page.saturating_add_signed(step), cx);
        }
    }

    pub(super) fn toggle_black(&mut self, cx: &mut Context<Self>) {
        if let Some(presentation) = &mut self.presentation {
            presentation.is_black = !presentation.is_black;
            cx.notify();
        }
    }

    pub(super) fn click_slide(&mut self, view: Spot, cx: &mut Context<Self>) {
        let target = self
            .current_tab()
            .and_then(super::Tab::reader)
            .and_then(|reader| {
                let (page, point) = reader.place_at(view);
                Some(reader.link_at(page, point)?.target.clone())
            });
        match target {
            Some(Target::Page(destination)) => self.show_slide(destination.page, cx),
            Some(Target::PreviousPage) => self.step_slide(-1, cx),
            Some(Target::FirstPage) => self.show_slide(0, cx),
            Some(Target::LastPage) => self.show_slide(usize::MAX, cx),
            Some(Target::NextPage | Target::Uri(_)) | None => self.step_slide(1, cx),
        }
    }

    pub(super) fn roll_slides(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(presentation) = &mut self.presentation else {
            return;
        };
        let (distance, is_swiping) = match event.delta {
            ScrollDelta::Lines(lines) => (-lines.y / NOTCH, false),
            ScrollDelta::Pixels(pixels) => (-pixels.y.as_f32() / PUSH, true),
        };
        let has_paused = presentation
            .rolled_at
            .replace(now)
            .is_none_or(|before| now.saturating_duration_since(before) > BETWEEN_SWIPES);
        let turns_back = presentation
            .swiped
            .is_some_and(|before| before * distance < 0.0);
        if has_paused || turns_back || !is_swiping || event.touch_phase == TouchPhase::Started {
            presentation.swiped = None;
        }
        if presentation.swiped.is_some() {
            return;
        }
        if (has_paused && is_swiping) || presentation.pushed * distance < 0.0 {
            presentation.pushed = 0.0;
        }
        presentation.pushed += distance;
        if presentation.pushed.abs() >= 0.99 {
            let step = if presentation.pushed > 0.0 { 1 } else { -1 };
            presentation.pushed = 0.0;
            presentation.swiped = is_swiping.then_some(distance);
            self.step_slide(step, cx);
        }
    }

    pub(super) fn notice_pointer(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(presentation) = &mut self.presentation else {
            return;
        };
        let has_moved = presentation.pointer.is_none_or(|known| {
            let way = position - known;
            way.x.as_f32().hypot(way.y.as_f32()) > POINTER_JITTER
        });
        if has_moved {
            presentation.pointer = Some(position);
            self.let_pointer_rest(window, cx);
        }
    }

    fn let_pointer_rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let resting = cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(POINTER_RESTS_AFTER).await;
            let _ = cx.update(|window, cx| {
                if let Ok(key) = Keystroke::parse_with_os(POINTER_KEY, cx.platform_info().os) {
                    window.dispatch_keystroke(key, cx);
                }
            });
        });
        if let Some(presentation) = &mut self.presentation {
            presentation.resting_pointer = Some(resting);
        }
    }

    pub(super) fn blackout(&self, scene: &Scene) -> Option<AnyElement> {
        let share = self.chrome.black.value();
        if share <= 0.0 {
            return None;
        }
        let whole = Rect::new(0.0, 0.0, scene.room.width, scene.room.height);
        let cover = drawing(move |bounds, window, _| {
            window.paint_quad(fill(bounds, faded(gpui::rgb(0), share)));
        });
        Some(place(whole).child(cover).into_any_element())
    }

    pub(super) fn settle_slide(&mut self, is_drawn: bool, now: std::time::Instant) {
        let Some(presentation) = &mut self.presentation else {
            self.chrome.slide.jump(1.0);
            return;
        };
        if presentation.leaving.is_none() {
            return;
        }
        if is_drawn || presentation.waited_long_enough(now) {
            self.chrome.slide.aim(1.0);
        }
        if !self.chrome.slide.is_moving() && self.chrome.slide.value() >= 1.0 {
            presentation.leaving = None;
        }
    }
}
