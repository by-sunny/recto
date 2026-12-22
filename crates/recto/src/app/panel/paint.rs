use super::items::{
    CHECK_ROOM, CHEVRON_ROOM, FACE, FACT_LINE, INSET, Item, Kind, Mark, NAME_WIDTH, SEGMENT_HEIGHT,
    SEGMENT_PADDING, SWITCH_HEIGHT, SWITCH_WIDTH, TRACK_WIDTH,
};
use super::{HEADER, PADDING, Page, Sheet};
use crate::actions::{FocusNext, FocusPrevious, MENU, MenuDown, MenuLeft, MenuRight, MenuUp};
use crate::app::Recto;
use crate::app::frame::Scene;
use crate::app::parts::{Surface, drawing, glass, paint_ring, place, snapped};
use crate::chrome::{BUTTON, Rect};
use crate::controls::Control;
use crate::glass::{Backdrop, denser};
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::{mix, unit};
use crate::theme::{Palette, blend, faded, laid_over};
use gpui::{
    AnyElement, BorderStyle, Bounds, BoxShadow, Context, Corners, Div, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Orientation, Pixels, Role, ScrollDelta, Stateful, Toggled,
    Window, fill, point, prelude::*, px, quad, size,
};
use std::rc::Rc;

const RADIUS: f32 = 16.0;
const ROW_RADIUS: f32 = 10.0;
const EXTRA_FROST: f32 = 0.5;
const FORM_FROST: f32 = 0.66;
const LEAST_FORM_FROST: f32 = 0.12;
const SEEN_THROUGH: usize = usize::MAX;
const SHIFT: f32 = 18.0;
const GONE_AT: f32 = 0.5;
const SHOWS_FROM: f32 = 0.34;
const FITS_FROM: f32 = 0.86;
const LINE: f32 = 40.0;
const KNOB: f32 = 17.0;
const GLASS_KNOB: f32 = 18.0;
const TRACK_HEIGHT: f32 = 4.0;
const NAME_HEIGHT: f32 = 26.0;
const BACK_BUTTON: f32 = 28.0;
const THUMB_WIDTH: f32 = 4.0;
const THUMB_SHORTEST: f32 = 30.0;
const THUMB_END: f32 = 12.0;

#[derive(Clone, Copy)]
struct Easel {
    palette: Palette,
    live: bool,
    is_menu: bool,
    fact_column: f32,
}

fn hairline(window: &Window) -> Pixels {
    px(1.0 / window.scale_factor())
}

fn paint_knob(center: gpui::Point<Pixels>, knob: f32, palette: &Palette, window: &mut Window) {
    let bounds = Bounds {
        origin: center - point(px(knob / 2.0), px(knob / 2.0)),
        size: size(px(knob), px(knob)),
    };
    let corners = Corners::all(px(knob / 2.0));
    let shade = gpui::Rgba {
        a: 0.28,
        ..gpui::rgb(0)
    };
    window.paint_drop_shadows(
        bounds,
        corners,
        &[
            BoxShadow::new(px(0.0), px(1.0), faded(shade, 1.0)).blur_radius(px(1.6)),
            BoxShadow::new(px(0.0), px(0.0), faded(palette.edge, 0.6)).spread_radius(px(0.5)),
        ],
    );
    window.paint_quad(fill(bounds, gpui::rgb(0xffffff)).corner_radii(corners));
}

impl Recto {
    pub(in crate::app) fn panel(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let show = self.chrome.menu.value();
        if show < 0.02 && !self.panel.is_open() {
            return None;
        }
        let palette = scene.palette;
        let live = self.panel.is_open();
        let bounds = snapped(self.panel.bounds(), window);
        let slide = self.panel.slide();
        let direction = if self.panel.forward { 1.0 } else { -1.0 };
        let shift = if self.still { 0.0 } else { SHIFT * direction };
        let content = unit((show - 0.35) / 0.6);
        let mut sheets = Vec::new();
        if let Some(leaving) = self.panel.leaving.clone() {
            let opacity = content * unit(1.0 - slide / GONE_AT);
            let at = bounds.width - leaving.width - shift * slide;
            sheets.push(self.sheet(&leaving, (at, opacity), false, scene, window, cx));
        }
        if let Some(mut sheet) = self.panel.sheet.clone() {
            let room = unit((bounds.width / sheet.width.max(1.0) - FITS_FROM) / (1.0 - FITS_FROM));
            sheet.stretch_to(bounds.width);
            sheet.scrolled = self.panel.scroller.position() as f32;
            let arrived = unit((slide - SHOWS_FROM) / (1.0 - SHOWS_FROM) * 1.25);
            let is_turning = self.panel.leaving.is_some();
            let opacity = content * arrived * if is_turning { room } else { 1.0 };
            let at = shift * (1.0 - slide);
            sheets.push(self.sheet(&sheet, (at, opacity), live, scene, window, cx));
        }
        let opacity = unit(show * 2.2);
        let radius = RADIUS.min(bounds.width / 2.0).min(bounds.height / 2.0);
        let is_menu = self.panel.page().is_none_or(Page::is_menu);
        let frost = if is_menu {
            EXTRA_FROST
        } else {
            let is_sliding = self.panel.is_sliding_glass;
            let share = self
                .panel
                .knob(SEEN_THROUGH, if is_sliding { 1.0 } else { 0.0 });
            mix(FORM_FROST, LEAST_FORM_FROST, share)
        };
        let surface =
            Surface::round(radius, denser(self.preferences.frost, frost)).appearing(opacity);
        let inner = Rect::new(0.0, 0.0, bounds.width, bounds.height);
        let mut element = place(bounds)
            .id("panel")
            .opacity(opacity)
            .occlude()
            .child(glass(&self.panes.menu, surface, backdrop, palette))
            .child(place(inner).overflow_hidden().children(sheets));
        if live {
            element = self.listening_panel(element, cx);
        }
        Some(element.into_any_element())
    }

    fn listening_panel(&self, element: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(page) = self.panel.page() else {
            return element;
        };
        let role = if page.is_menu() {
            Role::Menu
        } else {
            Role::Dialog
        };
        let label = match page {
            Page::About => self.texts.about_title().into(),
            page => self
                .title_of_page(page)
                .unwrap_or_else(|| self.texts.common_more().into()),
        };
        let element = element
            .role(role)
            .aria_label(label)
            .key_context(MENU)
            .on_action(
                cx.listener(|app, _: &MenuDown, window, cx| app.step_choice(true, window, cx)),
            )
            .on_action(
                cx.listener(|app, _: &MenuUp, window, cx| app.step_choice(false, window, cx)),
            )
            .on_action(
                cx.listener(|app, _: &FocusNext, window, cx| app.step_choice(true, window, cx)),
            )
            .on_action(cx.listener(|app, _: &FocusPrevious, window, cx| {
                app.step_choice(false, window, cx);
            }))
            .on_action(cx.listener(|app, _: &MenuRight, window, cx| {
                app.move_sideways(true, window, cx);
            }))
            .on_action(cx.listener(|app, _: &MenuLeft, window, cx| {
                app.move_sideways(false, window, cx);
            }))
            .on_key_down(cx.listener(|app, event: &KeyDownEvent, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space")
                    && !event.keystroke.modifiers.modified()
                    && !app.author_field.read(cx).is_focused(window)
                    && let Some(index) = app.panel.chosen
                {
                    app.press(Control::Entry(index), window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_scroll(cx.listener(|app, event: &gpui::ScrollEvent, _, cx| {
                let now = cx.background_executor().now();
                match event.delta {
                    ScrollDelta::Pixels(distance) => {
                        let distance = -f64::from(distance.y.as_f32());
                        app.panel.scroller.drag_by(distance, now);
                    }
                    ScrollDelta::Lines(lines) => {
                        app.panel.scroller.roll_by(-f64::from(lines.y * LINE));
                    }
                }
                cx.notify();
            }))
            .on_hover(cx.listener(|app, over: &bool, _, cx| {
                if !over && !app.panel.by_keyboard {
                    app.panel.chosen = None;
                    cx.notify();
                }
            }))
            .on_mouse_down_out(cx.listener(|app, event: &MouseDownEvent, window, cx| {
                if event.button == MouseButton::Left && app.controls.is_hovered(Control::More) {
                    return;
                }
                app.close_menu(cx);
                app.focus.focus(window, cx);
            }));
        match &self.panel.focus {
            Some(focus) => element.track_focus(focus),
            None => element,
        }
    }

    fn sheet(
        &mut self,
        sheet: &Sheet,
        (x, opacity): (f32, f32),
        live: bool,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = scene.palette;
        let height = self.panel.bounds().height.max(1.0);
        let header = if sheet.title.is_some() { HEADER } else { 0.0 };
        let view = (height - header).max(0.0);
        let (whole, scrolled) = (sheet.height, sheet.scrolled);
        let overflows = whole - self.panel.goal().height.max(height) >= 1.0;
        let easel = Easel {
            palette,
            live,
            is_menu: sheet.page.is_menu(),
            fact_column: sheet.fact_column,
        };
        let mut rows = Vec::new();
        for (index, (item, rect)) in sheet.items.iter().zip(&sheet.places).enumerate() {
            let y = rect.y - header - sheet.scrolled;
            if y + rect.height < 0.0 || y > view {
                continue;
            }
            let rect = Rect { y, ..*rect };
            rows.push(self.item(index, item, rect, &easel, window, cx));
        }
        let title = sheet
            .title
            .clone()
            .map(|title| self.sheet_header(title, sheet, live, palette, window, cx));
        place(Rect::new(x, 0.0, sheet.width, height))
            .opacity(opacity)
            .child(
                place(Rect::new(0.0, header, sheet.width, view))
                    .overflow_hidden()
                    .children(rows),
            )
            .children(title)
            .child(drawing(move |bounds, window, _| {
                let hidden = whole - height;
                if !overflows {
                    return;
                }
                let track = height - header - THUMB_END;
                let thumb = (track * height / whole).max(THUMB_SHORTEST);
                let at = header + (track - thumb) * unit(scrolled / hidden);
                let mark = Bounds {
                    origin: bounds.origin
                        + point(bounds.size.width - px(THUMB_WIDTH + 3.0), px(at)),
                    size: size(px(THUMB_WIDTH), px(thumb)),
                };
                window.paint_quad(
                    fill(mark, faded(palette.ink, 0.26)).corner_radii(px(THUMB_WIDTH / 2.0)),
                );
            }))
            .into_any_element()
    }

    fn sheet_header(
        &mut self,
        title: gpui::SharedString,
        sheet: &Sheet,
        live: bool,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = Lettering::shape(title, Face::STRONG, window);
        let line = unit(sheet.scrolled / 12.0);
        let back = sheet.returns.then(|| {
            let what = crate::app::parts::Touchable {
                rect: Rect::new(
                    PADDING + 2.0,
                    (HEADER - BACK_BUTTON) / 2.0,
                    BACK_BUTTON,
                    BACK_BUTTON,
                ),
                radius: BACK_BUTTON / 2.0,
                tip: false,
                ..crate::app::parts::Touchable::round(
                    Control::Back,
                    self.texts.common_back(),
                    0.0,
                    0.0,
                )
            }
            .arriving(1.0, live);
            let ink = laid_over(palette.ink, palette.tint);
            self.icon_button(what, Icon::Back, 1.0, ink, window, cx)
        });
        let room = sheet.width - (BUTTON + PADDING) * 2.0;
        place(Rect::new(0.0, 0.0, sheet.width, HEADER))
            .child(drawing(move |bounds, window, _| {
                let shown = text.width().min(room);
                let mut ink = Ink::new(palette.ink);
                if text.width() > room {
                    ink = ink.fading(room, 18.0);
                }
                let left = bounds.center().x - px(shown / 2.0);
                text.paint(left, bounds.center().y, ink, window);
                let width = hairline(window);
                let edge = Bounds {
                    origin: point(bounds.left(), bounds.bottom() - width),
                    size: size(bounds.size.width, width),
                };
                window.paint_quad(fill(edge, faded(palette.line, line)));
            }))
            .children(back)
            .into_any_element()
    }

    fn item(
        &mut self,
        index: usize,
        item: &Item,
        rect: Rect,
        easel: &Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Easel {
            palette,
            live,
            is_menu,
            fact_column,
        } = *easel;
        let is_chosen = live && item.is_choosable() && self.panel.chosen == Some(index);
        let by_keyboard = self.panel.by_keyboard;
        let element = place(rect)
            .id(("entry", index))
            .debug_selector(|| format!("{:?}", Control::Entry(index)))
            .child(drawing(move |bounds, window, _| {
                if !is_chosen {
                    return;
                }
                let color = if is_menu {
                    faded(palette.accent_fill, 1.0)
                } else if by_keyboard {
                    faded(palette.hover, 0.0)
                } else {
                    faded(palette.hover, 1.0)
                };
                window.paint_quad(fill(bounds, color).corner_radii(px(ROW_RADIUS)));
                if by_keyboard && !is_menu {
                    paint_ring(bounds, -1.0, ROW_RADIUS, &palette, window);
                }
            }));
        let (ink, second) = if is_chosen && is_menu {
            (
                palette.on_accent,
                blend(palette.accent_fill, palette.on_accent, 0.75),
            )
        } else {
            (palette.ink, palette.second)
        };
        let element = match &item.kind {
            Kind::Space(_) => element,
            Kind::Rule => element.child(drawing(move |bounds, window, _| {
                let line = Bounds {
                    origin: point(bounds.left() + px(INSET), bounds.center().y),
                    size: size(bounds.size.width - px(INSET * 2.0), hairline(window)),
                };
                window.paint_quad(fill(line, faded(palette.line, 0.8)));
            })),
            Kind::Row {
                label,
                hint,
                mark,
                goes_on,
            } => {
                let label = Lettering::shape(label.clone(), FACE, window);
                let hint = Lettering::shape(hint.clone(), FACE, window);
                let (mark, goes_on) = (*mark, *goes_on);
                element.child(drawing(move |bounds, window, _| {
                    let middle = bounds.center().y;
                    let mut left = bounds.left() + px(INSET);
                    let mut right = bounds.right() - px(INSET);
                    if mark.is_set() {
                        let center = point(left + px(6.0), middle);
                        Stamp {
                            scale: 0.72,
                            width: Some(2.0),
                            ..Stamp::new(Icon::Check, laid_over(ink, palette.tint))
                        }
                        .paint(center, window);
                    }
                    if mark.takes_room() {
                        left += px(CHECK_ROOM);
                    }
                    if goes_on {
                        Stamp {
                            scale: 0.72,
                            width: Some(1.9),
                            ..Stamp::new(Icon::Chevron, laid_over(second, palette.tint))
                        }
                        .paint(point(right - px(3.0), middle), window);
                        right -= px(CHEVRON_ROOM);
                    }
                    let whole = (right - left).as_f32();
                    let longest_hint = (whole * 0.45).max(whole - label.width() - 24.0);
                    let hint_width = hint.width().min(longest_hint);
                    let room = whole - hint_width - if hint_width > 0.0 { 14.0 } else { 0.0 };
                    let mut pen = Ink::new(ink);
                    if label.width() > room {
                        pen = pen.fading(room, 18.0);
                    }
                    label.paint(left, middle, pen, window);
                    let mut pen = Ink::new(second);
                    if hint.width() > longest_hint {
                        pen = pen.fading(longest_hint, 18.0);
                    }
                    hint.paint(right - px(hint_width), middle, pen, window);
                }))
            }
            Kind::Switch { label, on } => {
                let label = Lettering::shape(label.clone(), FACE, window);
                let share = self.panel.knob(index, if *on { 1.0 } else { 0.0 });
                element.child(drawing(move |bounds, window, _| {
                    let middle = bounds.center().y;
                    label.paint(bounds.left() + px(INSET), middle, Ink::new(ink), window);
                    let track = Bounds {
                        origin: point(
                            bounds.right() - px(INSET + SWITCH_WIDTH),
                            middle - px(SWITCH_HEIGHT / 2.0),
                        ),
                        size: size(px(SWITCH_WIDTH), px(SWITCH_HEIGHT)),
                    };
                    let off = laid_over(palette.press, palette.tint);
                    let off = laid_over(palette.press, off);
                    let color = blend(off, palette.accent_fill, share);
                    window.paint_quad(fill(track, color).corner_radii(px(SWITCH_HEIGHT / 2.0)));
                    let inset = SWITCH_HEIGHT / 2.0;
                    let x = mix(inset, SWITCH_WIDTH - inset, share);
                    paint_knob(point(track.left() + px(x), middle), KNOB, &palette, window);
                }))
            }
            Kind::Segments { .. } => self.segments((index, item), element, rect, easel, window, cx),
            Kind::Slider {
                label,
                from,
                to,
                share,
            } => {
                let label = Lettering::shape(label.clone(), FACE, window);
                let from = Lettering::shape(from.clone(), FACE, window);
                let to = Lettering::shape(to.clone(), FACE, window);
                let share = *share;
                let track_place = self.panel.track.clone();
                element.child(drawing(move |bounds, window, _| {
                    let middle = bounds.center().y;
                    label.paint(bounds.left() + px(INSET), middle, Ink::new(ink), window);
                    let mut right = bounds.right() - px(INSET + to.width());
                    to.paint(right, middle, Ink::new(second), window);
                    right -= px(10.0 + GLASS_KNOB / 2.0);
                    let track = Bounds {
                        origin: point(
                            right - px(TRACK_WIDTH - GLASS_KNOB),
                            middle - px(TRACK_HEIGHT / 2.0),
                        ),
                        size: size(px(TRACK_WIDTH - GLASS_KNOB), px(TRACK_HEIGHT)),
                    };
                    track_place.set(track);
                    let groove = track.dilate(px(0.0));
                    window.paint_quad(
                        fill(
                            groove,
                            laid_over(palette.press, laid_over(palette.press, palette.tint)),
                        )
                        .corner_radii(px(TRACK_HEIGHT / 2.0)),
                    );
                    let left = track.left() - px(GLASS_KNOB / 2.0 + 10.0 + from.width());
                    from.paint(left, middle, Ink::new(second), window);
                    let x = track.left() + track.size.width * share;
                    paint_knob(point(x, middle), GLASS_KNOB, &palette, window);
                }))
            }
            Kind::Name { label } => {
                let label = Lettering::shape(label.clone(), FACE, window);
                let field = Rect::new(
                    rect.width - INSET - NAME_WIDTH,
                    (rect.height - NAME_HEIGHT) / 2.0,
                    NAME_WIDTH,
                    NAME_HEIGHT,
                );
                let element = element.child(drawing(move |bounds, window, _| {
                    let left = bounds.left() + px(INSET);
                    label.paint(left, bounds.center().y, Ink::new(ink), window);
                }));
                let frame = place(field).child(drawing(move |bounds, window, _| {
                    window.paint_quad(quad(
                        bounds,
                        Corners::all(px(8.0)),
                        faded(laid_over(palette.paper, palette.tint), 0.9),
                        px(0.5),
                        faded(palette.edge, 0.9),
                        BorderStyle::Solid,
                    ));
                }));
                let inner = Rect::new(9.0, 0.0, NAME_WIDTH - 18.0, NAME_HEIGHT);
                element.child(if live {
                    frame.child(place(inner).child(self.author_field.clone()))
                } else {
                    frame
                })
            }
            Kind::Fact { label, lines } => {
                let label = Lettering::shape(label.clone(), FACE, window);
                let lines: Vec<_> = lines
                    .iter()
                    .map(|line| Lettering::shape(line.clone(), FACE, window))
                    .collect();
                let column = fact_column;
                element.child(drawing(move |bounds, window, _| {
                    let left = bounds.left() + px(INSET);
                    let mut middle = bounds.top() + px(FACT_LINE / 2.0);
                    label.paint(left, middle, Ink::new(palette.second), window);
                    for line in &lines {
                        line.paint(left + px(column), middle, Ink::new(palette.ink), window);
                        middle += px(FACT_LINE);
                    }
                }))
            }
            Kind::Keys { label, keys } => {
                let label = Lettering::shape(label.clone(), FACE, window);
                let keys = Lettering::shape(keys.clone(), FACE, window);
                element.child(drawing(move |bounds, window, _| {
                    let middle = bounds.center().y;
                    let right = bounds.right() - px(INSET + keys.width());
                    label.paint(bounds.left() + px(INSET), middle, Ink::new(ink), window);
                    keys.paint(right, middle, Ink::new(second), window);
                }))
            }
            Kind::Heading(text) => {
                let text = Lettering::shape(text.clone(), Face::STRONG, window);
                element.child(drawing(move |bounds, window, _| {
                    let left = bounds.left() + px(INSET);
                    let middle = bounds.bottom() - px(12.0);
                    text.paint(left, middle, Ink::new(palette.ink), window);
                }))
            }
            Kind::Text {
                text,
                face,
                centered,
                is_second,
            } => {
                let text = Lettering::shape(text.clone(), *face, window);
                let color = if *is_second {
                    palette.second
                } else {
                    palette.ink
                };
                let centered = *centered;
                element.child(drawing(move |bounds, window, _| {
                    let left = if centered {
                        bounds.center().x - px(text.width() / 2.0)
                    } else {
                        bounds.left() + px(INSET)
                    };
                    text.paint(left, bounds.center().y, Ink::new(color), window);
                }))
            }
        };
        if live {
            self.listening_item(index, item, element, is_chosen, cx)
        } else {
            element.into_any_element()
        }
    }

    fn listening_item(
        &self,
        index: usize,
        item: &Item,
        element: Stateful<Div>,
        is_chosen: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(label) = item.spoken_label() else {
            return element.into_any_element();
        };
        let toggled = |on: bool| if on { Toggled::True } else { Toggled::False };
        let element = element.aria_label(label);
        let element = match &item.kind {
            Kind::Row {
                mark: mark @ (Mark::Switched(_) | Mark::Chosen(_)),
                hint,
                ..
            } => element
                .role(if matches!(mark, Mark::Chosen(_)) {
                    Role::MenuItemRadio
                } else {
                    Role::MenuItemCheckBox
                })
                .aria_description(hint.clone())
                .aria_toggled(toggled(mark.is_set())),
            Kind::Row { hint, .. } if item.is_choosable() => element
                .role(if item.is_form {
                    Role::Button
                } else {
                    Role::MenuItem
                })
                .aria_description(hint.clone()),
            Kind::Switch { on, .. } => element.role(Role::Switch).aria_toggled(toggled(*on)),
            Kind::Segments { .. } => element.role(Role::RadioGroup),
            Kind::Slider { share, .. } => element
                .role(Role::Slider)
                .aria_orientation(Orientation::Horizontal)
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(100.0)
                .aria_numeric_value(f64::from((share * 100.0).round())),
            Kind::Name { .. } => element.role(Role::Group),
            Kind::Fact { lines, .. } => element.role(Role::Label).aria_value(lines.join(" ")),
            Kind::Keys { keys, .. } => element.role(Role::Label).aria_value(keys.clone()),
            Kind::Heading(_) => element.role(Role::Heading),
            Kind::Row { .. } | Kind::Text { .. } | Kind::Rule | Kind::Space(_) => {
                element.role(Role::Label)
            }
        };
        if !item.is_choosable() {
            return element.into_any_element();
        }
        let element = element.on_mouse_move(cx.listener(move |app, _, _, cx| {
            if app.panel.chosen != Some(index) || app.panel.by_keyboard {
                app.panel.chosen = Some(index);
                app.panel.by_keyboard = false;
                cx.notify();
            }
        }));
        let element = if is_chosen {
            element.aria_active_descendant()
        } else {
            element
        };
        match &item.kind {
            Kind::Segments { .. } | Kind::Name { .. } => element.into_any_element(),
            Kind::Slider { .. } => element
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|app, event: &MouseDownEvent, window, cx| {
                        app.panel.is_sliding_glass = true;
                        window.prevent_default();
                        app.slide_glass(event.position.x, cx);
                    }),
                )
                .when(self.panel.is_sliding_glass, |element| {
                    let app = cx.entity();
                    element.child(drawing(move |_, window, _| follow_slider(&app, window)))
                })
                .into_any_element(),
            _ => element
                .on_click(cx.listener(move |app, _, window, cx| {
                    app.press(Control::Entry(index), window, cx);
                }))
                .into_any_element(),
        }
    }

    fn segments(
        &mut self,
        (index, item): (usize, &Item),
        element: Stateful<Div>,
        rect: Rect,
        easel: &Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Easel { palette, live, .. } = *easel;
        let Kind::Segments {
            label,
            options,
            chosen,
        } = &item.kind
        else {
            return element;
        };
        let chosen = *chosen;
        let label = Lettering::shape(label.clone(), FACE, window);
        let widths: Vec<f32> = options
            .iter()
            .map(|(option, _)| {
                Lettering::shape(option.clone(), Face::STRONG, window).width()
                    + SEGMENT_PADDING * 2.0
            })
            .collect();
        let whole: f32 = widths.iter().sum();
        let left = rect.width - INSET - whole;
        let start = |option: usize| widths[..option.min(widths.len())].iter().sum::<f32>();
        let last = options.len().saturating_sub(1).max(1) as f32;
        let at = self.panel.knob(index, chosen as f32 / last) * last;
        let (from, to) = (at.floor() as usize, at.ceil() as usize);
        let between = at.fract();
        let slab = (
            mix(start(from), start(to), between),
            mix(
                widths.get(from).copied().unwrap_or(0.0),
                widths.get(to).copied().unwrap_or(0.0),
                between,
            ),
        );
        let top = (rect.height - SEGMENT_HEIGHT) / 2.0;
        let element = element.child(drawing(move |bounds, window, _| {
            label.paint(
                bounds.left() + px(INSET),
                bounds.center().y,
                Ink::new(palette.ink),
                window,
            );
            let area = |x: f32, width: f32| Bounds {
                origin: bounds.origin + point(px(left + x), px(top)),
                size: size(px(width), px(SEGMENT_HEIGHT)),
            };
            let radius = px(SEGMENT_HEIGHT / 2.0);
            window
                .paint_quad(fill(area(0.0, whole), faded(palette.hover, 1.0)).corner_radii(radius));
            window.paint_quad(
                fill(area(slab.0, slab.1), faded(palette.press, 1.2)).corner_radii(radius),
            );
        }));
        let mut parts = Vec::new();
        for (option, (name, _)) in options.iter().enumerate() {
            let is_chosen = option == chosen;
            let closeness = unit(1.0 - (at - option as f32).abs());
            let face = if closeness > 0.5 {
                Face::STRONG
            } else {
                Face::PLAIN
            };
            let text = Lettering::shape(name.clone(), face, window);
            let color = blend(palette.second, palette.ink, closeness);
            let control = Control::Segment(index, option);
            let part = place(Rect::new(
                left + start(option),
                top,
                widths[option],
                SEGMENT_HEIGHT,
            ))
            .id(("segment", option))
            .debug_selector(|| format!("{control:?}"))
            .role(Role::RadioButton)
            .aria_label(name.clone())
            .aria_toggled(if is_chosen {
                Toggled::True
            } else {
                Toggled::False
            })
            .child(drawing(move |bounds, window, _| {
                let left = bounds.center().x - px(text.width() / 2.0);
                text.paint(left, bounds.center().y, Ink::new(color), window);
            }));
            parts.push(if live {
                part.on_click(cx.listener(move |app, _, window, cx| {
                    app.press(control, window, cx);
                }))
            } else {
                part
            });
        }
        element.children(parts)
    }
}

fn follow_slider(app: &gpui::Entity<Recto>, window: &mut Window) {
    let moving = app.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase.bubble() {
            moving.update(cx, |app, cx| app.slide_glass(event.position.x, cx));
        }
    });
}
