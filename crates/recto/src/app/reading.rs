use super::Recto;
use crate::arrangement::PIXELS_PER_POINT;
use crate::chrome::Rect;
use crate::markup::spot::PageSpot;
use crate::session::Reader;
use crate::viewport::Spot;
use gpui::{
    ClipboardItem, Context, CursorStyle, MouseDownEvent, Pixels, Point, Task, Window, point, px,
};
use recto_document::{Link, PagePoint, PageRect, PageSize};
use recto_render::Verdict;
use recto_text::{LineBreaks, Selection, SelectionUnit};
use std::ops::Range;

const EDGE: f64 = 36.0;
const EDGE_SPEED: f64 = 22.0;
const WIDEST_ANCHOR: f32 = 300.0;
const FASTEST_CLICK_TRAVEL: f32 = 4.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Drag {
    pub from: Point<Pixels>,
    pub at: Point<Pixels>,
    unit: SelectionUnit,
    anchor: Option<(usize, PagePoint)>,
    started: bool,
    travelled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Under {
    #[default]
    Nothing,
    Text,
    Link,
}

impl Under {
    pub fn cursor(self) -> CursorStyle {
        match self {
            Self::Nothing => CursorStyle::Arrow,
            Self::Text => CursorStyle::IBeam,
            Self::Link => CursorStyle::PointingHand,
        }
    }
}

fn is_far(distance: Point<Pixels>) -> bool {
    distance.x.as_f32().hypot(distance.y.as_f32()) > FASTEST_CLICK_TRAVEL
}

impl Reader {
    pub fn pixels_per_point(&self) -> f64 {
        self.viewport.zoom() * PIXELS_PER_POINT
    }

    pub(super) fn spot(&self, page: usize) -> PageSpot {
        let origin = self.viewport.page_origin(page, &self.pages);
        PageSpot {
            turns: self.pages.turns(),
            size: self.document.page_size(page).unwrap_or(PageSize {
                width: 0.0,
                height: 0.0,
            }),
            ..PageSpot::upright(
                point(px(origin.x as f32), px(origin.y as f32)),
                self.pixels_per_point() as f32,
                false,
            )
        }
    }

    pub fn place_at(&self, view: Spot) -> (usize, PagePoint) {
        let page = self.viewport.page_nearest(view, &self.pages);
        (page, self.place_on_page(page, view))
    }

    pub fn place_on_page(&self, page: usize, view: Spot) -> PagePoint {
        let position = point(px(view.x as f32), px(view.y as f32));
        self.spot(page).page_point(position)
    }

    pub fn view_rect(&self, page: usize, area: PageRect) -> Rect {
        let area = self.spot(page).window_area(area);
        Rect::new(
            area.left().as_f32(),
            area.top().as_f32(),
            area.size.width.as_f32(),
            area.size.height.as_f32(),
        )
    }

    pub(super) fn reveal(&mut self, page: usize, area: PageRect, room: (f64, f64), place: f64) {
        self.viewport.ask_for(page);
        if let Some(goal) = self.goal_revealing(page, area, room, place) {
            self.viewport.scroll_on_page(page, goal, &self.pages);
        }
    }

    pub(super) fn goal_revealing(
        &self,
        page: usize,
        area: PageRect,
        room: (f64, f64),
        place: f64,
    ) -> Option<Spot> {
        let zoom = self.viewport.target_zoom();
        let on_page = self.shown_rect(page, area);
        let pixels = PIXELS_PER_POINT * zoom;
        let depth =
            self.viewport.page_position(page, &self.pages).y + f64::from(on_page.top) * pixels;
        let frame = self.viewport.frame();
        let goal = self.viewport.goal();
        let top = depth + frame.top - goal.y;
        let bottom = top + f64::from(on_page.height()) * pixels;
        let shown = self.view_rect(page, area);
        let is_beside = shown.x < 0.0 || f64::from(shown.right()) > frame.width;
        let is_hidden = top < room.0 || bottom > frame.height - room.1;
        if !is_beside && !is_hidden {
            return None;
        }
        let across = if is_beside {
            goal.x + f64::from(shown.x) - frame.width * place
        } else {
            goal.x
        };
        let down = if is_hidden {
            depth + frame.top - frame.height * place
        } else {
            goal.y
        };
        Some(Spot::new(across, down))
    }

    pub(super) fn link_at(&self, page: usize, point: PagePoint) -> Option<&Link> {
        self.links
            .get(&page)?
            .iter()
            .rev()
            .find(|link| link.area.contains(point))
    }
}

impl Recto {
    pub(super) fn view_spot(&self, position: Point<Pixels>) -> Spot {
        let position = position - self.casing.origin();
        Spot::new(
            f64::from(position.x.as_f32() - self.chrome.side.value()),
            f64::from(position.y.as_f32()),
        )
    }

    pub(super) fn prepare_text(&mut self, visible: Range<usize>, cx: &mut Context<Self>) {
        let Some(id) = self.current else {
            return;
        };
        let is_dragging = self.drag.is_some();
        let Some(reader) = self.current_tab_mut().and_then(super::Tab::reader_mut) else {
            return;
        };
        if reader.viewport.is_moving() && !is_dragging {
            return;
        }
        let verdict = reader.renderer.verdict();
        if reader.prepared != visible {
            reader.prepared = visible.clone();
            reader.attempted.clear();
        }
        let missing: Vec<_> = visible
            .filter(|page| !reader.preparing.contains(page) && !reader.attempted.contains(page))
            .filter(|page| {
                !reader.known.contains(page) || reader.texts.get_if_ready(*page).is_none()
            })
            .collect();
        for page in missing {
            reader.preparing.insert(page);
            reader.attempted.insert(page);
            let (layers, document) = (reader.texts.clone(), reader.document.clone());
            let edition = reader.edition;
            let reading = cx.background_executor().spawn(async move {
                let links = if verdict == Verdict::Harmless {
                    document.links(page)
                } else {
                    Vec::new()
                };
                let _ = layers.get(page);
                links
            });
            cx.spawn(async move |app, cx| {
                let links = reading.await;
                let _ = app.update(cx, |app, cx| {
                    let reader = app
                        .tabs
                        .iter_mut()
                        .find(|tab| tab.id == id)
                        .and_then(super::Tab::reader_mut)
                        .filter(|reader| reader.edition == edition);
                    if let Some(reader) = reader {
                        reader.preparing.remove(&page);
                        if verdict == Verdict::Pending {
                            reader.attempted.remove(&page);
                        } else {
                            reader.remember(page, links);
                        }
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    pub(super) fn look_under(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.pointer = Some(position);
        self.look_under_tool(position, cx);
        let view = self.view_spot(position);
        let Some(reader) = self.current_tab().and_then(super::Tab::reader) else {
            return;
        };
        let (page, point) = reader.place_at(view);
        let under = if reader.link_at(page, point).is_some() {
            Under::Link
        } else if reader
            .texts
            .get_if_ready(page)
            .is_some_and(|layer| layer.character_at(point).is_some())
        {
            Under::Text
        } else {
            Under::Nothing
        };
        if self.under != under {
            self.under = under;
            cx.notify();
        }
    }

    pub(super) fn press_page(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shows_page_focus = false;
        self.focus.focus(window, cx);
        window.prevent_default();
        if self.is_presenting() {
            self.click_slide(self.view_spot(event.position), cx);
            return;
        }
        self.close_menu(cx);
        self.close_link(cx);
        self.hide_selection_bar(cx);
        self.with_reader(|reader| reader.viewport.stop());
        self.hasten_editing(cx);
        self.remember_early_press(event, window, cx);
        if self.press_tool(event, window, cx) {
            self.end_early_press(true);
            return;
        }
        let unit = match event.click_count {
            0 | 1 => SelectionUnit::Character,
            2 => SelectionUnit::Word,
            3 => SelectionUnit::Line,
            _ => SelectionUnit::Paragraph,
        };
        let extends = event.modifiers.shift
            && self
                .current_tab()
                .and_then(super::Tab::reader)
                .is_some_and(|reader| reader.selection.is_some());
        let pressed = self.view_spot(event.position);
        let anchor = self
            .with_reader(|reader| {
                reader.keep_from_the_search();
                reader.place_at(pressed)
            })
            .filter(|_| !extends);
        self.drag = Some(Drag {
            from: event.position,
            at: event.position,
            unit,
            anchor,
            started: extends,
            travelled: extends || event.click_count > 1,
        });
        if !extends {
            self.with_reader(|reader| reader.selection = None);
        }
        if extends || event.click_count > 1 {
            self.extend_selection();
        }
        cx.notify();
    }

    pub(super) fn drag_page(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.drag_tool(position, cx) {
            return;
        }
        let Some(drag) = &mut self.drag else {
            return;
        };
        drag.at = position;
        let is_drawn_out = is_far(position - drag.from);
        drag.travelled |= is_drawn_out;
        if drag.travelled {
            self.extend_selection();
        }
        if is_drawn_out && self.has_selected_text() {
            self.end_early_press(true);
        }
        cx.notify();
    }

    fn extend_selection(&mut self) {
        let Some(drag) = self.drag else {
            return;
        };
        let at = self.view_spot(drag.at);
        let started = self.with_reader(|reader| {
            let mut started = drag.started;
            if let Some((page, point)) = drag.anchor.filter(|_| !started)
                && let Some(layer) = reader.texts.get_if_ready(page)
            {
                reader.select(Selection::begin(&layer, page, point, drag.unit));
                started = true;
            }
            reader.follow_layers();
            let (page, point) = reader.place_at(at);
            if let (Some(selection), Some(layer)) =
                (&mut reader.selection, reader.texts.get_if_ready(page))
            {
                selection.extend_to(&layer, page, point);
            }
            reader.follow_layers();
            started
        });
        if let (Some(started), Some(drag)) = (started, &mut self.drag) {
            drag.started = started;
        }
        self.follow_marking();
    }

    pub(super) fn is_dragging_from(&self, page: usize) -> bool {
        self.drag
            .and_then(|drag| drag.anchor)
            .is_some_and(|(anchor, _)| anchor == page)
    }

    pub(super) fn begin_selection_again(&mut self) {
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.travelled) {
            drag.started = false;
            self.extend_selection();
        }
    }

    pub(super) fn scroll_while_selecting(&mut self, seconds: f32) -> bool {
        let Some(drag) = self.drag.filter(|drag| drag.travelled) else {
            return false;
        };
        let at = self.view_spot(drag.at);
        let moved = self.with_reader(|reader| {
            let height = reader.viewport.frame().height;
            let push = if at.y < EDGE {
                at.y - EDGE
            } else if at.y > height - EDGE {
                at.y - height + EDGE
            } else {
                return false;
            };
            let before = reader.viewport.position();
            let distance = push * EDGE_SPEED * f64::from(seconds);
            reader
                .viewport
                .nudge(Spot::new(0.0, distance), &reader.pages);
            reader.viewport.position() != before
        });
        if moved == Some(true) {
            self.extend_selection();
            return true;
        }
        false
    }

    pub(super) fn release_page(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.release_tool(position, window, cx) {
            return;
        }
        let marks = self.marks_while_dragging();
        let Some(drag) = self.drag.take() else {
            self.desk.marking = None;
            return;
        };
        let view = self.view_spot(position);
        let mut is_answered = false;
        if !drag.travelled && self.pick_at(position, window, cx) {
            is_answered = true;
        } else if !drag.travelled {
            let target = self
                .current_tab()
                .and_then(super::Tab::reader)
                .and_then(|reader| {
                    let (page, point) = reader.place_at(view);
                    let link = reader.link_at(page, point)?;
                    let side = self.chrome.side.value();
                    let mut area = reader.view_rect(page, link.area);
                    area.x += side;
                    Some((link.target.clone(), area))
                });
            if let Some((target, area)) = target {
                is_answered = true;
                self.link_anchor = area;
                self.follow(&target, cx);
            }
        }
        let is_empty = self
            .with_reader(|reader| {
                if reader.selection.as_ref().is_some_and(Selection::is_empty) {
                    reader.selection = None;
                }
                reader.selection.is_none()
            })
            .unwrap_or(true);
        self.end_early_press(is_answered || !is_empty);
        if marks {
            self.finish_marking(cx);
        } else if !is_empty {
            self.desk.marking = None;
            self.offer_primary_selection(cx);
            self.show_selection_bar(cx);
        }
        cx.notify();
    }

    fn show_selection_bar(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = self.current_tab().and_then(super::Tab::reader) else {
            return;
        };
        let Some(selection) = &reader.selection else {
            return;
        };
        let height = reader.viewport.frame().height as f32;
        let visible = reader.viewport.visible_pages(&reader.pages);
        let anchor = visible
            .filter(|page| selection.pages().contains(page))
            .find_map(|page| {
                let layer = reader.texts.get_if_ready(page)?;
                selection
                    .areas_on(page, &layer)
                    .iter()
                    .map(|area| reader.view_rect(page, area.bounds()))
                    .find(|area| area.bottom() > 0.0 && area.y < height)
            });
        if let Some(mut anchor) = anchor {
            anchor.x += self.chrome.side.value();
            anchor.width = anchor.width.min(WIDEST_ANCHOR);
            self.quick = Some(anchor);
            self.quick_open = true;
            cx.notify();
        }
    }

    pub(super) fn hide_selection_bar(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.quick_open) {
            cx.notify();
        }
    }

    fn has_selected_text(&self) -> bool {
        self.current_tab()
            .and_then(super::Tab::reader)
            .and_then(|reader| reader.selection.as_ref())
            .is_some_and(|selection| !selection.is_empty())
    }

    pub(super) fn clear_selection(&mut self, cx: &mut Context<Self>) -> bool {
        self.hide_selection_bar(cx);
        let had = self
            .with_reader(|reader| reader.selection.take().is_some())
            .unwrap_or(false);
        if had {
            cx.notify();
        }
        had
    }

    pub(super) fn select_all_text(&mut self, cx: &mut Context<Self>) {
        self.hide_selection_bar(cx);
        self.with_reader(|reader| {
            reader.select(Selection::whole_document(reader.pages.page_count()));
        });
        cx.notify();
    }

    fn selected_text(&self, cx: &Context<Self>) -> Option<Task<String>> {
        let reader = self.current_tab()?.reader()?;
        let selection = reader.selection.clone()?;
        let layers = reader.texts.clone();
        Some(
            cx.background_executor()
                .spawn(async move { selection.text(&layers, LineBreaks::default()) }),
        )
    }

    pub(super) fn copy_selection(&mut self, cx: &mut Context<Self>) {
        self.hide_selection_bar(cx);
        if let Some(text) = self.selected_text(cx) {
            cx.spawn(async move |_, cx| {
                let text = text.await;
                if !text.is_empty() {
                    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(text)));
                }
            })
            .detach();
        }
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn offer_primary_selection(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text(cx) {
            cx.spawn(async move |_, cx| {
                let text = text.await;
                if !text.is_empty() {
                    cx.update(|cx| cx.write_to_primary(ClipboardItem::new_string(text)));
                }
            })
            .detach();
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    fn offer_primary_selection(&self, _: &mut Context<Self>) {}
}
