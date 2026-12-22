use super::frame::Scene;
use super::parts::{drawing, place};
use super::{Recto, Tab};
use crate::arrangement::PageLayout;
use crate::chrome::{BAR_HEIGHT, Rect};
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::{Beat, Spring, mix, unit};
use crate::theme::faded;
use crate::viewport::Spot;
use gpui::{
    AnyElement, BorderStyle, Bounds, BoxShadow, Context, Corners, Entity, MouseButton,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, Orientation, Pixels, Point, Role, Window, fill,
    point, prelude::*, px, quad, size,
};

const REACH: f32 = 14.0;
const SLIM: f32 = 5.0;
const WIDE: f32 = 9.0;
const FROM_EDGE: f32 = 3.0;
const END: f32 = 6.0;
const SHORTEST: f32 = 40.0;
const LABEL_HEIGHT: f32 = 28.0;
const LABEL_PADDING: f32 = 11.0;
const LABEL_FROM_EDGE: f32 = 22.0;
const NOTICED_FROM: f64 = 0.5;

pub(super) struct Rail {
    show: Spring,
    width: Spring,
    label: Spring,
    is_awake: bool,
    is_near: bool,
    grabbed: Option<f32>,
    pointer_was_inside: bool,
    pointer_has_left: bool,
    seen: Option<(crate::chrome::TabId, f64)>,
}

impl Default for Rail {
    fn default() -> Self {
        Self {
            show: Spring::share(0.0, 0.3),
            width: Spring::share(0.0, 0.24),
            label: Spring::share(0.0, 0.24),
            is_awake: false,
            is_near: false,
            grabbed: None,
            pointer_was_inside: false,
            pointer_has_left: false,
            seen: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Track {
    top: f32,
    length: f32,
    thumb: f32,
    at: f32,
}

impl Track {
    fn of(top: f32, bottom: f32, view: f32, scrolled: (f64, f64)) -> Option<Self> {
        let (offset, farthest) = scrolled;
        let length = bottom - top;
        if farthest < 1.0 || length < SHORTEST * 1.5 {
            return None;
        }
        let whole = f64::from(view) + farthest;
        let thumb = (f64::from(length) * f64::from(view) / whole) as f32;
        let thumb = thumb.max(SHORTEST);
        let share = (offset / farthest).clamp(0.0, 1.0) as f32;
        Some(Self {
            top,
            length,
            thumb,
            at: top + (length - thumb) * share,
        })
    }

    fn share_at(&self, y: f32) -> f64 {
        f64::from(unit((y - self.top) / (self.length - self.thumb).max(1.0)))
    }
}

impl Rail {
    pub fn advance(&mut self, beat: Beat) -> bool {
        self.show.aim(if self.is_awake { 1.0 } else { 0.0 });
        let is_wide = self.is_awake && (self.is_near || self.grabbed.is_some());
        self.width.aim(if is_wide { 1.0 } else { 0.0 });
        self.label
            .aim(if self.grabbed.is_some() { 1.0 } else { 0.0 });
        let mut moving = self.show.advance(beat.for_fading());
        moving |= self.width.advance(beat);
        moving |= self.label.advance(beat.for_fading());
        moving
    }

    pub fn rest(&mut self) {
        self.is_awake = self.is_near || self.grabbed.is_some();
    }

    pub fn is_grabbed(&self) -> bool {
        self.grabbed.is_some()
    }
}

impl Recto {
    pub fn scroll_mark_opacity(&self) -> f32 {
        self.rail.show.value()
    }

    pub(super) fn settle_rail(&mut self, window: &Window, cx: &mut Context<Self>) {
        let is_inside = window.is_window_hovered();
        if self.rail.pointer_was_inside && !is_inside {
            self.pointer_leaves(cx);
        }
        self.rail.pointer_has_left &= !is_inside;
        self.rail.pointer_was_inside = is_inside;
        let seen = self.current_tab().and_then(|tab| {
            let reader = tab.reader()?;
            (!reader.viewport.is_rearranging())
                .then(|| (tab.id, reader.viewport.scrolled(&reader.pages).0))
        });
        let has_scrolled = matches!(
            (self.rail.seen, seen),
            (Some((tab, before)), Some((now_tab, now)))
                if tab == now_tab && (before - now).abs() > NOTICED_FROM
        );
        if has_scrolled && !self.resting {
            self.rail.is_awake = true;
        }
        if self.is_presenting() {
            self.rail.is_awake = false;
        }
        self.rail.seen = seen;
    }

    fn pointer_leaves(&mut self, cx: &mut Context<Self>) {
        self.rail.pointer_has_left = true;
        if std::mem::take(&mut self.rail.is_near) {
            self.stir(cx);
        }
    }

    pub(super) fn notice_edge(&mut self, position: Point<Pixels>, scene_width: f32) -> bool {
        let is_near = position.x.as_f32() > scene_width - REACH && self.has_document();
        let has_changed = is_near != self.rail.is_near;
        self.rail.pointer_has_left = false;
        self.rail.is_near = is_near;
        self.rail.is_awake |= is_near;
        has_changed
    }

    fn track(&self, height: f32, narrow: f32) -> Option<Track> {
        let reader = self.current_tab().and_then(Tab::reader)?;
        let top = mix(END, BAR_HEIGHT + END, narrow);
        let scrolled = reader.viewport.scrolled(&reader.pages);
        Track::of(top, height - END, height, scrolled)
    }

    pub(super) fn rail(
        &mut self,
        scene: &Scene,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let show = self.rail.show.value();
        if show < 0.01 {
            return None;
        }
        let Some(track) = self.track(scene.room.height, scene.narrow) else {
            self.rail.grabbed = None;
            return None;
        };
        let palette = scene.palette;
        let wide = self.rail.width.value();
        let width = mix(SLIM, WIDE, wide);
        let color = gpui::Rgba {
            a: mix(0.34, 0.5, wide),
            ..palette.ink
        };
        let is_live = self.rail.is_awake;
        let area = Rect::new(scene.room.width - REACH, track.top, REACH, track.length);
        let (thumb, at) = (track.thumb, track.at - track.top);
        let share = track.share_at(track.at);
        let mut element = place(area)
            .id("rail")
            .debug_selector(|| "Rail".to_owned())
            .opacity(show)
            .child(drawing(move |bounds, window, _| {
                let mark = Bounds {
                    origin: point(
                        bounds.right() - px(FROM_EDGE + width),
                        bounds.top() + px(at),
                    ),
                    size: size(px(width), px(thumb)),
                };
                window.paint_quad(fill(mark, color).corner_radii(px(width / 2.0)));
            }));
        if is_live {
            element = element
                .occlude()
                .role(Role::ScrollBar)
                .aria_label(self.texts.page_in_document())
                .aria_orientation(Orientation::Vertical)
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(100.0)
                .aria_numeric_value((share * 100.0).round())
                .on_hover(cx.listener(|app, over: &bool, _, cx| {
                    app.rail.is_near = *over && !app.rail.pointer_has_left;
                    app.stir(cx);
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |app, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        app.grab_rail(event.position, track, cx);
                    }),
                );
        }
        if is_live {
            let (app, is_grabbed) = (cx.entity(), self.rail.grabbed.is_some());
            element = element.child(drawing(move |_, window, _| {
                notice_leaving(&app, window);
                if is_grabbed {
                    follow_rail(&app, window);
                }
            }));
        }
        let label = self.rail_label(track, scene, window);
        let whole = Rect::new(0.0, 0.0, 0.0, 0.0);
        Some(
            place(whole)
                .child(element)
                .children(label)
                .into_any_element(),
        )
    }

    fn rail_label(&self, track: Track, scene: &Scene, window: &Window) -> Option<AnyElement> {
        let share = self.rail.label.value();
        if share < 0.01 {
            return None;
        }
        let reader = self.current_tab().and_then(Tab::reader)?;
        let palette = scene.palette;
        let text = self
            .texts
            .page_position_short(reader.page() + 1, reader.pages.page_count());
        let text = Lettering::shape(text, Face::NUMBER, window);
        let width = (text.width() + LABEL_PADDING * 2.0).ceil();
        let middle = track.at + track.thumb / 2.0;
        let area = Rect::new(
            scene.room.width - LABEL_FROM_EDGE - width,
            middle - LABEL_HEIGHT / 2.0,
            width,
            LABEL_HEIGHT,
        );
        let surface = drawing(move |bounds, window, _| {
            let radius = Corners::all(px(LABEL_HEIGHT / 2.0));
            window.paint_drop_shadows(
                bounds,
                radius,
                &[BoxShadow::new(px(0.0), px(4.0), faded(palette.shade, 0.7))
                    .blur_radius(px(7.0))
                    .spread_radius(px(-2.0))],
            );
            window.paint_quad(quad(
                bounds,
                radius,
                faded(palette.tint, 1.0),
                px(0.5),
                faded(palette.edge, 0.8),
                BorderStyle::Solid,
            ));
            let left = bounds.left() + px(LABEL_PADDING);
            text.paint(left, bounds.center().y, Ink::new(palette.ink), window);
        });
        Some(place(area).opacity(share).child(surface).into_any_element())
    }

    fn grab_rail(&mut self, position: Point<Pixels>, track: Track, cx: &mut Context<Self>) {
        let y = position.y.as_f32() - self.casing.top;
        let is_on_thumb = y >= track.at && y <= track.at + track.thumb;
        self.rail.grabbed = Some(if is_on_thumb {
            y - track.at
        } else {
            track.thumb / 2.0
        });
        self.hide_selection_bar(cx);
        self.close_link(cx);
        self.close_menu(cx);
        if !is_on_thumb {
            self.drag_rail(position, cx);
        }
        cx.notify();
    }

    fn drag_rail(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let (Some(grabbed), Some(shown)) = (self.rail.grabbed, self.shown) else {
            return;
        };
        let height = shown.window.height.as_f32() - self.casing.top - self.casing.bottom;
        let Some(track) = self.track(height, self.chrome.narrow.value()) else {
            return;
        };
        let share = track.share_at(position.y.as_f32() - self.casing.top - grabbed);
        self.with_reader(|reader| {
            let viewport = &mut reader.viewport;
            if reader.pages.layout() == PageLayout::Single {
                let page = (share * reader.pages.last_page() as f64).round() as usize;
                viewport.stop();
                viewport.jump_to(viewport.page_position(page, &reader.pages), &reader.pages);
            } else {
                let goal = Spot::new(
                    viewport.position().x,
                    share * viewport.scrolled(&reader.pages).1,
                );
                viewport.jump_to(goal, &reader.pages);
            }
        });
        self.stir(cx);
        cx.notify();
    }

    pub(super) fn release_rail(&mut self, cx: &mut Context<Self>) {
        self.rail.grabbed = None;
        self.stir(cx);
        cx.notify();
    }
}

fn notice_leaving(app: &Entity<Recto>, window: &mut Window) {
    let app = app.clone();
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
        if phase.capture() {
            app.update(cx, |app, cx| app.pointer_leaves(cx));
        }
    });
}

fn follow_rail(app: &Entity<Recto>, window: &mut Window) {
    let moving = app.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase.capture() {
            moving.update(cx, |app, cx| app.drag_rail(event.position, cx));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_shows_place_and_length() {
        let track = Track::of(0.0, 800.0, 800.0, (400.0, 800.0)).expect("a long document");
        assert_eq!((track.thumb, track.at), (400.0, 200.0));
        assert_eq!(track.share_at(200.0), 0.5);
        let long = Track::of(0.0, 800.0, 800.0, (5e6, 5e6)).expect("a long document");
        assert_eq!((long.thumb, long.at), (SHORTEST, 760.0));
        assert_eq!(long.share_at(9000.0), 1.0);
        assert_eq!(Track::of(0.0, 800.0, 800.0, (0.0, 0.0)), None);
        assert_eq!(Track::of(0.0, 20.0, 20.0, (0.0, 900.0)), None);
    }
}
