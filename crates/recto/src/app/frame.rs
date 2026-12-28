use super::casing::Casing;
use super::edit::UNSAVED_ROOM;
use super::holding::hear_release;
use super::pages::unfinished_in;
use super::parts::{drawing, place, snapped};
use super::{Recto, Shown};
use crate::chrome::{
    BAR_HEIGHT, BAR_PADDING, BUTTON, GROUP_MARGIN, GROUP_PADDING, Kit, Mode, Rect, Row, SIDE_WIDTH,
    TAB_PADDING, TabLabel, TabStrip, TopGroups, top_groups,
};
use crate::controls::Control;
use crate::foresight::Foresight;
use crate::history::{Sight, WindowShape};
use crate::lettering::{Face, Lettering};
use crate::look::Look;
use crate::memory::Memory;
use crate::motion::{Beat, mix};
use crate::recognition::Recognition;
use crate::theme::Palette;
use crate::viewport::Frame;
use gpui::{
    App, Context, DragMoveEvent, ExternalPaths, FocusHandle, Focusable, SharedString, Window, fill,
    prelude::*, px,
};
use std::path::Path;
use std::rc::Rc;

const WIDE_TOP: f32 = 76.0;
const WIDE_BOTTOM: f32 = 76.0;
const NARROW_TOP: f32 = 74.0;
const NARROW_BOTTOM: f32 = 28.0;
const PAGE_AT_ACTUAL_SIZE: f32 = 794.0;
const PAGE_ROOM: f32 = 56.0;
const TEXT_MARGIN: f32 = 0.127;
const TOLERATED_OVERLAP_LEFT: f32 = 0.25;
const TOLERATED_OVERLAP_RIGHT: f32 = 0.05;
const COMFORTABLE_TAB: f32 = 104.0;
const COMFORTABLE_SHARE: f32 = 0.75;
const SHORTEST_TAB: f32 = 84.0;
const RELUCTANCE: f32 = 16.0;
const LEFT_GROUP_REST: f32 = GROUP_PADDING + BUTTON + 4.0 + 7.0;
const RIGHT_GROUP: f32 = 118.0;
const BAR_REST: f32 = BAR_PADDING + BUTTON + 8.0 + 14.0;

pub fn usual_frame(shape: WindowShape) -> Frame {
    Frame {
        width: f64::from(shape.width),
        height: f64::from(shape.height),
        top: f64::from(WIDE_TOP),
        bottom: f64::from(WIDE_BOTTOM),
        sides: f64::from(PAGE_ROOM),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Room {
    pub width: f32,
    pub height: f32,
    pub side: f32,
}

fn room_for_tabs(width: f32) -> f32 {
    let page = (width - PAGE_ROOM).min(PAGE_AT_ACTUAL_SIZE);
    let text = page * (1.0 - 2.0 * TEXT_MARGIN);
    let text_left = (width - text) / 2.0;
    text_left + text * TOLERATED_OVERLAP_LEFT - GROUP_MARGIN - LEFT_GROUP_REST
}

fn right_group_is_clear(width: f32) -> bool {
    let page = (width - PAGE_ROOM).min(PAGE_AT_ACTUAL_SIZE);
    let text = page * (1.0 - 2.0 * TEXT_MARGIN);
    let covered = (width + text) / 2.0 - (width - GROUP_MARGIN - RIGHT_GROUP);
    covered <= text * TOLERATED_OVERLAP_RIGHT
}

pub(super) fn needs_bar(room: Room, tabs: &[f32], is_bar: bool) -> bool {
    let reluctance = if is_bar { RELUCTANCE } else { 0.0 };
    let width = room.width - room.side - reluctance;
    let needed: f32 = tabs
        .iter()
        .map(|natural| (natural * COMFORTABLE_SHARE).min(COMFORTABLE_TAB) + 2.0)
        .sum();
    room.height - reluctance < Kit::lowest_window()
        || !right_group_is_clear(width)
        || room_for_tabs(width) < needed
}

pub(super) struct Scene {
    pub groups: TopGroups,
    pub palette: Palette,
    pub narrow: f32,
    pub away: f32,
    pub room: Room,
}

impl Recto {
    pub(super) fn room(&self, window: &Window) -> Room {
        let size = window.viewport_size();
        let casing = &self.casing;
        Room {
            width: size.width.as_f32() - casing.left - casing.right,
            height: size.height.as_f32() - casing.top - casing.bottom,
            side: if self.side_open { SIDE_WIDTH } else { 0.0 },
        }
    }

    pub(super) fn page_frame(&self, window: &Window) -> Frame {
        if self.is_presenting() {
            return self.stage_frame(window);
        }
        let room = self.room(window);
        let narrow = self.chrome.narrow.target();
        Frame {
            width: f64::from(room.width - self.chrome.side.value()),
            height: f64::from(room.height),
            top: f64::from(mix(WIDE_TOP, NARROW_TOP, narrow)),
            bottom: f64::from(mix(WIDE_BOTTOM, NARROW_BOTTOM, narrow)),
            sides: f64::from(PAGE_ROOM),
        }
    }

    pub(super) fn foresight(&self, path: &Path, window: &Window, cx: &App) -> Option<Foresight> {
        let sight = Sight {
            scale: window.scale_factor(),
            has_dark_pages: self.has_dark_pages(),
        };
        let reading = Memory::history(cx).reading_of(path);
        (!self.is_presenting())
            .then(|| Foresight::of(self.page_frame(window), sight, reading, &self.preferences))
    }

    fn tab_labels(&self, window: &Window) -> Vec<TabLabel> {
        self.tabs
            .iter()
            .map(|tab| {
                let title = Lettering::shape(tab.title.clone(), Face::STRONG, window);
                let dot = if self.is_changed(tab.id) {
                    UNSAVED_ROOM
                } else {
                    0.0
                };
                TabLabel {
                    id: tab.id,
                    title: tab.title.clone(),
                    natural: (title.width() + TAB_PADDING * 2.0 + dot).max(SHORTEST_TAB),
                }
            })
            .collect()
    }

    pub(super) fn is_wide(&self) -> bool {
        self.chrome.narrow.target() < 0.5
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let now = cx.background_executor().now();
        let first = self.shown.is_none();
        let shown = Shown {
            window: window.viewport_size(),
            scale: window.scale_factor(),
        };
        let resized = self.shown.is_some_and(|before| before != shown);
        self.shown = Some(shown);
        self.casing = Casing::find(window, self.pretended_frame, cx);
        self.still = cx.reduce_motion();
        if !cx.has_active_drag() || self.focus_of_dialog(cx).is_some() {
            self.arriving = None;
        }
        let seconds = self.metronome.beat(now, window.refresh_interval(cx));
        let beat = Beat {
            seconds: if first { 0.0 } else { seconds },
            instant: self.still || first,
        };
        let share = |on: bool| if on { 1.0 } else { 0.0 };

        let dark = self.is_dark(window);
        self.chrome.dark.aim(share(dark));
        self.chrome.paper.aim(share(
            dark && self.preferences.dark_pages && !self.is_presenting(),
        ));
        if let Some(reader) = self.current_tab().and_then(super::Tab::reader) {
            self.apply_page_colors(reader);
        }

        let room = self.room(window);
        let labels = self.tab_labels(window);
        let naturals: Vec<f32> = labels.iter().map(|label| label.natural).collect();
        let bar = !self.tabs.is_empty() && {
            let room = Room {
                width: room.width - self.casing.buttons_width(),
                ..room
            };
            needs_bar(room, &naturals, !self.is_wide())
        };
        self.chrome.narrow.aim(share(bar));
        self.chrome.side.aim(room.side);
        let presenting = self.is_presenting();
        self.follow_full_screen(window, cx);
        self.chrome.stage.aim(share(presenting));
        self.chrome.black.aim(share(self.is_blackened()));
        self.chrome
            .hidden
            .aim(share(self.controls_hidden || presenting));
        let needs_left_group = !self.tabs.is_empty() || self.casing.first_width() > 0.0;
        self.chrome.empty.aim(share(!needs_left_group));

        self.settle_tally();
        let mut pieces = self.row_pieces(bar, room, window, cx);
        pieces.extend(self.casing.last_pieces());
        let taken = self.casing.first_width() + self.casing.lead;
        self.chrome.row.show(&pieces);
        let tab_room = if bar {
            room.width - BAR_REST - Row::natural_width(&pieces) - BAR_PADDING - taken
        } else {
            room_for_tabs(room.width - room.side) - taken
        };
        let tab_room = tab_room.min(TabStrip::natural_width(&labels)).max(0.0);
        self.chrome
            .tabs
            .show(&labels, self.current, tab_room, resized);

        let has_document = self.has_document();
        let marking = self.mode == Mode::Markup && has_document;
        self.chrome.pen.aim(share(marking));
        self.chrome.halo.aim(self.shade().index() as f32);
        let foot_in_use = self.foot_hovered
            || self.editing_page
            || matches!(
                self.controls.focused(window),
                Some(Control::PageNumber | Control::ZoomOut | Control::ZoomIn)
            );
        self.chrome.foot.aim(share(
            has_document
                && !bar
                && !presenting
                && !self.rail.is_grabbed()
                && (!self.resting || foot_in_use),
        ));
        self.settle_panel(room, resized, window, cx);
        self.chrome.menu.aim(share(self.panel.is_open()));
        self.settle_kit(marking && !bar, room, resized);
        self.settle_notices();

        let mut moving = self.chrome.advance(beat);
        moving |= self.controls.advance(beat);
        moving |= self.side.advance(beat);
        moving |= self.panel.advance(beat, now);
        moving |= self.advance_side(beat, now);
        moving |= self.scroll_while_selecting(beat.seconds);

        let frame = self.page_frame(window);
        let mut is_in_hand = self.drag.is_some() || self.desk.act.is_some();
        let has_turned = self.with_reader(|reader| {
            reader.viewport.resize(frame, &reader.pages);
            if reader.viewport.advance(beat, now, &reader.pages) {
                moving = true;
                is_in_hand = true;
            }
            if !presenting {
                reader.viewport.stop_easing();
            }
            let is_turning = reader.whirl.as_mut().map(|whirl| whirl.advance(beat));
            moving |= is_turning.is_some();
            if is_turning == Some(false) {
                reader.whirl = None;
            }
            is_turning == Some(false)
        });
        if is_in_hand {
            Recognition::note_activity(cx);
        }
        if has_turned == Some(true) {
            self.landing.begin();
        }
        moving |= self.landing.advance(beat);
        moving |= self.settle_side(first, window);
        self.settle_rail(window, cx);
        moving |= self.rail.advance(beat);
        moving |= self.busy.advance(beat);
        moving |= self.settle_desk(beat, window, cx);
        self.remember_shown_texts();
        moving
    }

    fn settle_kit(&mut self, open: bool, room: Room, resized: bool) {
        let pen = self
            .chrome
            .row
            .center_from_right(crate::chrome::Slot::Pen)
            .unwrap_or(BUTTON * 1.5 + 2.0);
        let center = room.width - GROUP_MARGIN - GROUP_PADDING - pen;
        let origin = Rect::new(
            center - BUTTON / 2.0,
            GROUP_MARGIN + GROUP_PADDING,
            BUTTON,
            BUTTON,
        );
        let goal = Kit::goal(room.width, room.height);
        let origin = if self.still { goal } else { origin };
        self.chrome.kit.aim(open, origin, goal, resized);
    }

    fn scene(&self, window: &Window) -> Scene {
        let room = self.room(window);
        let narrow = self.chrome.narrow.value();
        let mut groups = top_groups(
            room.width,
            self.chrome.side.value().max(self.casing.lead),
            narrow,
            self.chrome.tabs.width() + self.casing.first_width(),
            self.chrome.row.width(),
        );
        groups.left = snapped(groups.left, window);
        groups.right = snapped(groups.right, window);
        Scene {
            groups,
            palette: Palette::between(self.chrome.dark.value())
                .with_pages_of(Palette::between(self.chrome.paper.value()))
                .on_stage(self.chrome.stage.value()),
            narrow,
            away: self.chrome.hidden.value(),
            room,
        }
    }

    fn name_window(&mut self, window: &mut Window) {
        let title = match self.current_tab() {
            Some(tab) if self.is_changed(tab.id) => {
                let edited = self.texts.file_edited();
                SharedString::from(format!("{} ({edited}) · Recto", tab.title))
            }
            Some(tab) => SharedString::from(format!("{} · Recto", tab.title)),
            None => SharedString::from("Recto"),
        };
        if self.window_title != title {
            window.set_window_title(&title);
            self.window_title = title;
        }
    }

    fn keyboard_owner(&self, window: &Window, cx: &Context<Self>) -> FocusHandle {
        if let Some(open) = self.focus_of_dialog(cx).or_else(|| self.focus_of_panel()) {
            return open;
        }
        if self.editing_page {
            return self.page_field.focus_handle(cx);
        }
        let search = self.search_field.focus_handle(cx);
        let searches = self.mode == Mode::Search;
        let writer = self
            .focus_of_writer(cx)
            .filter(|_| !searches || !search.is_focused(window));
        if let Some(writer) = writer {
            writer
        } else if searches {
            search
        } else if self.is_locked() {
            self.password_field.focus_handle(cx)
        } else {
            self.focus.clone()
        }
    }

    fn keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing_page && !self.page_field.focus_handle(cx).is_focused(window) {
            self.editing_page = false;
        }
        let owner = self.keyboard_owner(window, cx);
        let writes_on_page = self
            .focus_of_writer(cx)
            .is_some_and(|writer| writer == owner);
        let focused = match window.focused(cx) {
            Some(focused) if focused == owner || !writes_on_page => focused,
            _ => {
                self.unseen_focus = None;
                owner.focus(window, cx);
                return;
            }
        };
        if focused == self.focus && focused != owner && self.focus_of_dialog(cx).is_some() {
            self.unseen_focus = None;
            owner.focus(window, cx);
            return;
        }
        if focused.is_rendered(window) {
            self.unseen_focus = None;
        } else if self.unseen_focus.as_ref() != Some(&focused) {
            self.unseen_focus = Some(focused);
            window.request_animation_frame();
        } else {
            self.unseen_focus = None;
            if focused != owner {
                owner.focus(window, cx);
            } else {
                self.finish_writing(window, cx);
                self.focus.focus(window, cx);
            }
        }
    }
}

impl Render for Recto {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.keep_focus(window, cx);
        self.name_window(window);
        let moving = self.settle(window, cx);
        if moving {
            window.request_animation_frame();
        } else {
            self.metronome.rest();
        }
        let scene = self.scene(window);
        cx.set_global(Look {
            palette: scene.palette,
        });

        let sheets = self.prepare_pages(&scene, window, cx);
        let backdrop = Rc::new(self.backdrop(&sheets, &scene));
        self.watch_work(unfinished_in(&sheets, &scene, self.casing), &scene, cx);
        let busy = self.busy_sign(&scene, window);
        let rail = self.rail(&scene, window, cx);
        let pages = self.pages(sheets, &scene, window, cx);
        let side = self.side(&scene, window, cx);
        let top = self.top(&scene, &backdrop, window, cx);
        let kit = self.kit(&scene, &backdrop, window, cx);
        let foot = self.foot(&scene, &backdrop, window, cx);
        let panel = self.panel(&scene, &backdrop, window, cx);
        let notices = self.notices(&scene, &backdrop, window, cx);
        let desk = self.desk_elements(&scene, &backdrop, window, cx);
        let dialogs = self.dialogs(&scene, &backdrop, window, cx);
        let canvas = scene.palette.canvas;
        let blackout = self.blackout(&scene);
        let drop_frame = self.drop_frame(&scene);
        let casing = self.casing;
        let whole = Rect::new(casing.left, casing.top, scene.room.width, scene.room.height);
        let handle = self.handle(scene.narrow, cx);
        let palette = scene.palette;
        let root = place(whole)
            .overflow_hidden()
            .key_context(self.window_context());
        let root = self.listen_to_edits(root, cx);
        let app = cx.entity();
        let holder = drawing(move |_, window, _| hear_release(&app, window));
        let content = self
            .listen_to_actions(root, cx)
            .child(holder)
            .capture_key_down(cx.listener(|app, _, window, cx| {
                if !app.search_field.focus_handle(cx).is_focused(window) {
                    Recognition::note_activity(cx);
                }
            }))
            .on_mouse_move(
                cx.listener(|app, event: &gpui::MouseMoveEvent, window, cx| {
                    app.pointer_moved(event.position, window, cx);
                }),
            )
            .on_drag_move(cx.listener(Self::see_files_arriving))
            .child(drawing(move |bounds, window, _| {
                window.paint_quad(fill(bounds, canvas).corner_radii(casing.corner_radii()));
            }))
            .child(pages)
            .children(busy)
            .children(handle)
            .children(side)
            .children(rail)
            .children(kit)
            .children(foot)
            .children(notices)
            .children(desk)
            .children(panel)
            .children(top)
            .children(blackout)
            .children(dialogs)
            .children(drop_frame)
            .into_any_element();
        self.encase(content, palette, window)
    }
}

impl Recto {
    fn pointer_moved(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = position - self.casing.origin();
        let room = self.room(window);
        if self.is_presenting() {
            self.notice_pointer(position, window, cx);
            return;
        }
        self.keep_awake(cx);
        if self.notice_edge(position, room.width) {
            cx.notify();
        }
        let edge = px(8.0);
        if self.controls_hidden && (position.y < edge || position.y > px(room.height) - edge) {
            self.hide_controls(false, cx);
        }
    }

    fn see_files_arriving(
        &mut self,
        event: &DragMoveEvent<ExternalPaths>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.arriving.is_none() {
            self.arriving = Some(event.drag(cx).clone());
            cx.notify();
        }
    }

    pub(super) fn open_arrived(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(files) = self.arriving.take() {
            self.open_all(files.paths().to_vec(), window, cx);
        }
    }
}

pub(super) fn side_top(narrow: f32) -> f32 {
    BAR_HEIGHT * narrow
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(width: f32) -> Room {
        Room {
            width,
            height: 800.0,
            side: 0.0,
        }
    }

    #[test]
    fn a_wide_window_keeps_its_groups() {
        assert!(!needs_bar(room(1280.0), &[183.0, 135.0], false));
        assert!(!needs_bar(room(960.0), &[183.0, 135.0], false));
        assert!(!needs_bar(room(1280.0), &[200.0; 4], false));
    }

    #[test]
    fn a_narrow_or_low_window_gets_the_bar() {
        assert!(needs_bar(room(760.0), &[183.0, 135.0], false));
        assert!(needs_bar(room(1280.0), &[200.0; 9], false));
        let low = Room {
            height: 420.0,
            ..room(1280.0)
        };
        assert!(needs_bar(low, &[183.0], false));
    }

    #[test]
    fn the_switch_does_not_flicker_at_its_edge() {
        let edge = (600..1400)
            .map(|width| width as f32)
            .find(|width| !needs_bar(room(*width), &[183.0, 135.0], false));
        let edge = edge.unwrap_or_default();
        assert!(edge > 840.0 && edge < 940.0, "{edge}");
        assert!(needs_bar(room(edge), &[183.0, 135.0], true));
        assert!(!needs_bar(room(edge + 17.0), &[183.0, 135.0], true));
    }
}
