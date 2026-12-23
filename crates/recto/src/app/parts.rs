use super::Recto;
use crate::chrome::{BUTTON, Rect, Zone};
use crate::controls::Control;
use crate::glass::{Backdrop, Cut, Pane};
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::look::Look;
use crate::motion::unit;
use crate::theme::{Palette, faded};
use gpui::{
    AnyElement, AnyView, App, BorderStyle, Bounds, ClickEvent, Context, Corners, Div, FocusHandle,
    Pixels, Point, Rgba, Role, SharedString, Stateful, Window, canvas, div, fill, point,
    prelude::*, px, quad, size, transparent_black,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

const TIP_DELAY: Duration = Duration::from_millis(650);
const TOUCHABLE_FROM: f32 = 0.5;
const JOINING_FROM: f32 = 0.8;
const RING: f32 = 2.0;

pub(super) fn place(rect: Rect) -> Div {
    div()
        .absolute()
        .left(px(rect.x))
        .top(px(rect.y))
        .w(px(rect.width.max(0.0)))
        .h(px(rect.height.max(0.0)))
}

pub(super) fn hairline(from: Point<Pixels>, width: Pixels, window: &Window) -> Bounds<Pixels> {
    Bounds {
        origin: window.pixel_snap_point(from),
        size: size(width, px(1.0 / window.scale_factor())),
    }
}

pub(super) fn hairline_at_foot(
    bounds: Bounds<Pixels>,
    inset: f32,
    window: &Window,
) -> Bounds<Pixels> {
    let height = px(1.0 / window.scale_factor());
    let from = point(bounds.left() + px(inset), bounds.bottom() - height);
    hairline(from, bounds.size.width - px(inset * 2.0), window)
}

pub(super) fn snapped(rect: Rect, window: &Window) -> Rect {
    let snap = |value: f32| window.pixel_snap(px(value)).as_f32();
    let (x, y) = (snap(rect.x), snap(rect.y));
    Rect::new(x, y, snap(rect.right()) - x, snap(rect.bottom()) - y)
}

fn is_on_drag_area(control: Control) -> bool {
    matches!(
        control,
        Control::Window(_) | Control::Sidebar | Control::Tab(_) | Control::CloseTab(_)
    )
}

fn is_window_button_under_the_mouse(control: Control, event: &ClickEvent) -> bool {
    matches!((control, event), (Control::Window(_), ClickEvent::Mouse(_)))
}

pub(super) fn drawing(
    paint: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| paint(bounds, window, cx),
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full()
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Surface {
    pub corners: Corners<Pixels>,
    pub frost: f32,
    pub lift: f32,
    pub rim: f32,
    pub edge: f32,
    pub base: f32,
}

impl Surface {
    pub fn round(radius: f32, frost: f32) -> Self {
        Self {
            corners: Corners::all(px(radius)),
            frost,
            lift: 1.0,
            rim: 1.0,
            edge: 1.0,
            base: 0.0,
        }
    }

    pub fn appearing(self, opacity: f32) -> Self {
        Self {
            lift: self.lift * opacity * opacity * opacity,
            ..self
        }
    }

    pub fn group(radius: f32, frost: f32, narrow: f32) -> Self {
        let joined = unit((narrow - JOINING_FROM) / (1.0 - JOINING_FROM));
        Self {
            lift: 1.0 - narrow,
            rim: 1.0 - narrow,
            edge: 1.0 - joined,
            base: joined,
            ..Self::round(radius, frost)
        }
    }
}

pub(super) fn glass(
    pane: &Rc<RefCell<Pane>>,
    surface: Surface,
    backdrop: &Rc<Backdrop>,
    palette: Palette,
) -> impl IntoElement {
    let (pane, backdrop) = (pane.clone(), backdrop.clone());
    drawing(move |bounds, window, cx| {
        let cut = Cut {
            bounds,
            corners: surface.corners,
            frost: surface.frost,
            lift: surface.lift,
            rim: surface.rim,
            edge: surface.edge,
            base: surface.base,
        };
        pane.borrow_mut()
            .paint(cut, &backdrop, &palette, window, cx);
    })
}

pub(super) fn paint_ring(
    bounds: Bounds<Pixels>,
    outside: f32,
    radius: f32,
    palette: &Palette,
    window: &mut Window,
) {
    let ring = bounds.dilate(px(outside));
    window.paint_quad(quad(
        ring,
        Corners::all(px(radius + outside)),
        transparent_black(),
        px(RING),
        faded(palette.accent, 1.0),
        BorderStyle::Solid,
    ));
}

#[derive(Debug, Clone)]
pub(super) struct Touchable {
    pub control: Control,
    pub label: SharedString,
    pub hint: Option<SharedString>,
    pub role: Role,
    pub rect: Rect,
    pub radius: f32,
    pub share: f32,
    pub live: bool,
    pub glow: bool,
    pub tip: bool,
    pub contained: bool,
    pub zone: Zone,
}

impl Touchable {
    pub fn round(control: Control, label: impl Into<SharedString>, x: f32, y: f32) -> Self {
        Self {
            control,
            label: label.into(),
            hint: None,
            role: Role::Button,
            rect: Rect::new(x, y, BUTTON, BUTTON),
            radius: BUTTON / 2.0,
            share: 1.0,
            live: true,
            glow: true,
            tip: true,
            contained: false,
            zone: Zone::Top,
        }
    }

    pub fn hinted(self, hint: impl Into<SharedString>) -> Self {
        Self {
            hint: Some(hint.into()),
            ..self
        }
    }

    pub fn within(self, zone: Zone) -> Self {
        Self { zone, ..self }
    }

    pub fn arriving(self, share: f32, live: bool) -> Self {
        Self {
            share,
            live,
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Feel {
    pub warmth: f32,
    pub pressed: bool,
    pub focused: bool,
}

impl Recto {
    pub(super) fn focus_of(&mut self, control: Control, cx: &App) -> FocusHandle {
        self.controls.focus(control, cx)
    }

    pub(super) fn touchable(
        &mut self,
        what: Touchable,
        paint: impl FnOnce(Bounds<Pixels>, Feel, &mut Window, &mut App) + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let control = what.control;
        let palette = Look::of(cx).palette;
        let usable = what.live && what.share >= TOUCHABLE_FROM && self.is_within_reach(control);
        let warmth = self.controls.warmth(control);
        let (radius, share, glow) = (what.radius, what.share, what.glow);
        let contained = what.contained;
        let id = SharedString::from(format!("{control:?}"));
        let element = place(what.rect)
            .id(id)
            .debug_selector(|| format!("{control:?}"));
        if !usable {
            if self.controls.is_hovered(control) {
                self.controls.hover(control, false);
            }
            let feel = Feel {
                warmth,
                pressed: false,
                focused: false,
            };
            return element.child(drawing(move |bounds, window, cx| {
                paint(bounds, feel, window, cx);
            }));
        }
        let focus = self.focus_of(control, cx).tab_index(what.zone as isize);
        let focused = focus.is_focused(window) && window.last_input_was_keyboard();
        let pressed = self.pressed == Some(control) && self.controls.is_hovered(control);
        let feel = Feel {
            warmth,
            pressed,
            focused,
        };
        let muted = self.muted == Some(control);
        let is_left_to_the_system = self.casing.leaves_the_mouse_to_the_system();
        let (label, hint) = (what.label.clone(), what.hint.clone());
        element
            .role(what.role)
            .aria_label(what.label)
            .track_focus(&focus)
            .on_hover(cx.listener(move |app, over: &bool, _, cx| {
                app.controls.hover(control, *over);
                if !over && app.muted == Some(control) {
                    app.muted = None;
                }
                cx.notify();
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |app, _, window, cx| {
                    app.pressed = Some(control);
                    window.prevent_default();
                    cx.notify();
                }),
            )
            .when(
                is_left_to_the_system && is_on_drag_area(control),
                |element| element.occlude(),
            )
            .on_click(cx.listener(move |app, event: &ClickEvent, window, cx| {
                app.pressed = None;
                app.muted = Some(control);
                if is_left_to_the_system && is_window_button_under_the_mouse(control, event) {
                    return;
                }
                app.press(control, window, cx);
                cx.stop_propagation();
            }))
            .when(what.tip && !muted, |element| {
                element
                    .tooltip(move |_, cx| Tip::view(label.clone(), hint.clone(), cx))
                    .tooltip_show_delay(TIP_DELAY)
            })
            .child(drawing(move |bounds, window, cx| {
                if glow {
                    let strength = if feel.pressed {
                        faded(palette.press, share)
                    } else {
                        faded(palette.hover, feel.warmth * share)
                    };
                    window.paint_quad(fill(bounds, strength).corner_radii(px(radius)));
                }
                paint(bounds, feel, window, cx);
                if feel.focused {
                    let outside = if contained { 0.0 } else { RING };
                    paint_ring(bounds, outside, radius, &palette, window);
                }
            }))
    }

    pub(super) fn icon_button(
        &mut self,
        what: Touchable,
        icon: Icon,
        flow: f32,
        color: Rgba,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let share = what.share;
        let ink = self.ink_of_marks(color);
        self.touchable(
            what,
            move |bounds, _, window, _| {
                Stamp {
                    icon,
                    flow,
                    scale: arriving_scale(share),
                    opacity: arriving_opacity(share),
                    turn: 0.0,
                    width: None,
                    color,
                    ink,
                }
                .paint(bounds.center(), window);
            },
            window,
            cx,
        )
        .into_any_element()
    }

    pub(super) fn ink_of_marks(&self, color: Rgba) -> Rgba {
        let palette = Palette::between(self.chrome.dark.value());
        let shade = self.desk.shade_of(crate::chrome::Tool::Highlight);
        Rgba {
            a: 1.0,
            ..crate::theme::blend(palette.marks[shade.index()], color, 0.25)
        }
    }
}

pub(super) fn arriving_scale(share: f32) -> f32 {
    0.8 + 0.2 * share
}

pub(super) fn arriving_opacity(share: f32) -> f32 {
    unit(share * 1.5 - 0.5)
}

pub(super) struct Tip {
    label: SharedString,
    hint: Option<SharedString>,
}

impl Tip {
    fn view(label: SharedString, hint: Option<SharedString>, cx: &mut App) -> AnyView {
        cx.new(|_| Self { label, hint }).into()
    }
}

impl Render for Tip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        const FACE: Face = Face::PLAIN.sized(12.0);
        const PADDING: f32 = 9.0;
        const SPACE: f32 = 10.0;
        const HEIGHT: f32 = 26.0;
        const BELOW_POINTER: f32 = 24.0;
        let palette = Look::of(cx).palette;
        let label = Lettering::shape(self.label.clone(), FACE, window);
        let hint = self
            .hint
            .clone()
            .map(|hint| Lettering::shape(hint, FACE, window));
        let hint_width = hint.as_ref().map_or(0.0, |hint| hint.width() + SPACE);
        let width = label.width() + hint_width + PADDING * 2.0;
        div()
            .pt(px(BELOW_POINTER))
            .child(div().relative().w(px(width)).h(px(HEIGHT)).child(drawing(
                move |bounds, window, _| {
                    let radius = Corners::all(px(8.0));
                    window.paint_drop_shadows(
                        bounds,
                        radius,
                        &[
                            gpui::BoxShadow::new(px(0.0), px(4.0), faded(palette.shade, 0.7))
                                .blur_radius(px(7.0))
                                .spread_radius(px(-2.0)),
                        ],
                    );
                    window.paint_quad(quad(
                        bounds,
                        radius,
                        faded(palette.tint, 1.0),
                        px(0.5),
                        faded(palette.edge, 0.8),
                        BorderStyle::Solid,
                    ));
                    let middle = bounds.center().y;
                    let left = bounds.left() + px(PADDING);
                    if let Some(hint) = hint {
                        let at = bounds.right() - px(PADDING + hint.width());
                        hint.paint(at, middle, Ink::new(palette.second), window);
                    }
                    label.paint(left, middle, Ink::new(palette.ink), window);
                },
            )))
    }
}

#[derive(Debug, Clone)]
pub(super) struct Pill {
    label: SharedString,
    rect: Rect,
    is_main: bool,
}

impl Pill {
    const PADDING: f32 = 15.0;

    pub fn width(label: &'static str, window: &Window) -> f32 {
        (Lettering::shape(label, Face::STRONG, window).width() + Self::PADDING * 2.0).ceil()
    }

    pub fn main(label: &'static str, rect: Rect) -> Self {
        Self {
            label: label.into(),
            rect,
            is_main: true,
        }
    }

    pub fn main_named(label: SharedString, rect: Rect) -> Self {
        Self {
            label,
            rect,
            is_main: true,
        }
    }

    pub fn quiet_named(label: SharedString, rect: Rect) -> Self {
        Self {
            is_main: false,
            ..Self::main_named(label, rect)
        }
    }

    pub fn quiet(label: &'static str, rect: Rect) -> Self {
        Self {
            is_main: false,
            ..Self::main(label, rect)
        }
    }
}

impl Recto {
    pub(super) fn pill(
        &mut self,
        control: Control,
        pill: Pill,
        live: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = Look::of(cx).palette;
        let text = Lettering::shape(pill.label.clone(), Face::STRONG, window);
        let radius = pill.rect.height / 2.0;
        let what = Touchable {
            rect: pill.rect,
            radius,
            glow: false,
            tip: false,
            ..Touchable::round(control, pill.label, 0.0, 0.0)
        }
        .arriving(1.0, live);
        self.touchable(
            what,
            move |bounds, feel, window, _| {
                let (surface, ink) = if pill.is_main {
                    let toward = if feel.pressed {
                        0.16
                    } else {
                        feel.warmth * 0.08
                    };
                    let dark = Rgba {
                        a: 1.0,
                        ..gpui::rgb(0)
                    };
                    (
                        crate::theme::blend(palette.accent_fill, dark, toward),
                        palette.on_accent,
                    )
                } else {
                    let strength = if feel.pressed {
                        1.7
                    } else {
                        0.9 + feel.warmth * 0.5
                    };
                    (
                        Rgba {
                            a: palette.press.a * strength,
                            ..palette.press
                        },
                        palette.ink,
                    )
                };
                window.paint_quad(fill(bounds, surface).corner_radii(px(radius)));
                let left = bounds.center().x - px(text.width() / 2.0);
                text.paint(left, bounds.center().y, Ink::new(ink), window);
            },
            window,
            cx,
        )
        .into_any_element()
    }
}
