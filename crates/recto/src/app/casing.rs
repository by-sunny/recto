use super::Recto;
use super::parts::{Touchable, arriving_opacity, drawing, place};
use crate::chrome::{BAR_HEIGHT, GROUP_HEIGHT, GROUP_MARGIN, Piece, PlacedSlot, Rect, Slot};
use crate::controls::Control;
use crate::icons::{Icon, Stamp};
use crate::motion::mix;
use crate::theme::{Palette, faded, laid_over};
use gpui::{
    AccessibleAction, AnyElement, App, Bounds, BoxShadow, Context, Corners, CursorStyle,
    Decorations, Div, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ResizeEdge,
    Stateful, Tiling, Window, WindowButton, WindowButtonLayout, WindowControlArea, fill, point,
    prelude::*, px,
};

const SHADOW_ROOM: f32 = 16.0;
const RADIUS: f32 = 12.0;
const BUTTON: f32 = 30.0;
const DISC: f32 = 24.0;
const CORNER: f32 = 18.0;
const INNER_GRIP: f32 = 3.0;
const MOVES_FROM: f32 = 3.0;
const ROOM_FOR_LIGHTS: f32 = 74.0;
const BELOW_LIGHTS: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowFrame {
    Desktop(Decorations, Option<WindowButtonLayout>),
    Mac,
    Windows,
}

impl From<(Decorations, Option<WindowButtonLayout>)> for WindowFrame {
    fn from((decorations, buttons): (Decorations, Option<WindowButtonLayout>)) -> Self {
        Self::Desktop(decorations, buttons)
    }
}

impl WindowFrame {
    fn of_this_system(window: &Window, cx: &App) -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Desktop(window.window_decorations(), cx.button_layout())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Host {
    #[default]
    Desktop,
    Mac,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Casing {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub corners: [f32; 4],
    pub lead: f32,
    pub below_lights: f32,
    pub first_buttons: [Option<WindowButton>; 3],
    pub last_buttons: [Option<WindowButton>; 3],
    pub can_be_moved: bool,
    can_be_resized: bool,
    host: Host,
}

impl Casing {
    pub fn find(window: &Window, pretended: Option<WindowFrame>, cx: &App) -> Self {
        if window.is_fullscreen() || crate::launch::own_frame() == Some(false) {
            return Self::default();
        }
        match pretended.unwrap_or_else(|| WindowFrame::of_this_system(window, cx)) {
            WindowFrame::Mac => Self {
                lead: ROOM_FOR_LIGHTS,
                below_lights: BELOW_LIGHTS,
                can_be_moved: true,
                host: Host::Mac,
                ..Self::default()
            },
            WindowFrame::Windows => Self {
                last_buttons: [
                    Some(WindowButton::Minimize),
                    Some(WindowButton::Maximize),
                    Some(WindowButton::Close),
                ],
                can_be_moved: true,
                host: Host::Windows,
                ..Self::default()
            },
            WindowFrame::Desktop(Decorations::Client { tiling }, layout) => {
                Self::around(window, tiling, layout)
            }
            WindowFrame::Desktop(Decorations::Server, _) => Self::default(),
        }
    }

    fn around(window: &Window, tiling: Tiling, layout: Option<WindowButtonLayout>) -> Self {
        let is_maximized = window.is_maximized();
        let room = |is_tiled: bool| {
            if is_tiled || is_maximized {
                0.0
            } else {
                SHADOW_ROOM
            }
        };
        let (left, top) = (room(tiling.left), room(tiling.top));
        let (right, bottom) = (room(tiling.right), room(tiling.bottom));
        let corner = |one: f32, other: f32| {
            if one > 0.0 && other > 0.0 {
                RADIUS
            } else {
                0.0
            }
        };
        let is_arranged_by_the_desktop =
            !is_maximized && tiling.left && tiling.right && tiling.top && tiling.bottom;
        let layout = layout.filter(|_| !is_arranged_by_the_desktop);
        let possible = window.window_controls();
        let usable = |buttons: [Option<WindowButton>; 3]| {
            buttons.map(|button| {
                button.filter(|button| match button {
                    WindowButton::Minimize => possible.minimize && window.is_minimizable(),
                    WindowButton::Maximize => possible.maximize && window.is_resizable(),
                    WindowButton::Close => true,
                })
            })
        };
        Self {
            left,
            top,
            right,
            bottom,
            corners: [
                corner(left, top),
                corner(right, top),
                corner(right, bottom),
                corner(left, bottom),
            ],
            lead: 0.0,
            below_lights: 0.0,
            first_buttons: layout.map_or([None; 3], |layout| usable(layout.left)),
            last_buttons: layout.map_or([None; 3], |layout| usable(layout.right)),
            can_be_moved: true,
            can_be_resized: !is_maximized && window.is_resizable(),
            host: Host::Desktop,
        }
    }

    pub fn leaves_the_mouse_to_the_system(&self) -> bool {
        self.host == Host::Windows
    }

    pub fn is_floating(&self) -> bool {
        self.left + self.top + self.right + self.bottom > 0.0
    }

    pub fn origin(&self) -> Point<Pixels> {
        point(px(self.left), px(self.top))
    }

    fn pieces_of(buttons: [Option<WindowButton>; 3]) -> Vec<Piece> {
        buttons
            .into_iter()
            .flatten()
            .map(|button| Piece::Slot(Slot::Window(button), BUTTON))
            .collect()
    }

    pub fn last_pieces(&self) -> Vec<Piece> {
        let mut pieces = Self::pieces_of(self.last_buttons);
        if !pieces.is_empty() {
            pieces.insert(0, Piece::Gap);
        }
        pieces
    }

    pub fn first_width(&self) -> f32 {
        let count = self.first_buttons.iter().flatten().count();
        if count == 0 {
            0.0
        } else {
            count as f32 * (BUTTON + 2.0) + 6.0
        }
    }

    pub fn buttons_width(&self) -> f32 {
        let last = self.last_buttons.iter().flatten().count();
        let last = if last == 0 {
            0.0
        } else {
            last as f32 * (BUTTON + 2.0) + 12.0
        };
        self.first_width() + last + self.lead
    }

    pub fn corner_radii(&self) -> Corners<Pixels> {
        let [top_left, top_right, bottom_right, bottom_left] = self.corners.map(px);
        Corners {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    }

    pub fn cut(&self, area: Bounds<Pixels>, whole: Bounds<Pixels>) -> Corners<Pixels> {
        let radii = self.corner_radii();
        let at = |x: Pixels, edge: Pixels| (x - edge).as_f32().abs() < 0.6;
        let (left, right) = (
            at(area.left(), whole.left()),
            at(area.right(), whole.right()),
        );
        let (top, bottom) = (
            at(area.top(), whole.top()),
            at(area.bottom(), whole.bottom()),
        );
        let keep = |applies: bool, radius: Pixels| if applies { radius } else { px(0.0) };
        Corners {
            top_left: keep(left && top, radii.top_left),
            top_right: keep(right && top, radii.top_right),
            bottom_right: keep(right && bottom, radii.bottom_right),
            bottom_left: keep(left && bottom, radii.bottom_left),
        }
    }
}

impl Recto {
    pub fn pretend_decorations(
        &mut self,
        pretended: impl Into<WindowFrame>,
        cx: &mut Context<Self>,
    ) {
        self.pretended_frame = Some(pretended.into());
        cx.notify();
    }

    pub(super) fn window_buttons_before(
        &mut self,
        left: f32,
        middle: f32,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let buttons = self.casing.first_buttons;
        buttons
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(index, button)| {
                let x = left + index as f32 * (BUTTON + 2.0);
                let at = (x, middle - BUTTON / 2.0);
                self.window_button(button, at, (1.0, true), palette, window, cx)
            })
            .collect()
    }

    pub(super) fn window_slot(
        &mut self,
        button: WindowButton,
        placed: PlacedSlot,
        (x, middle): (f32, f32),
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let at = (x, middle - BUTTON / 2.0);
        let arrival = (placed.share, placed.live);
        self.window_button(button, at, arrival, palette, window, cx)
    }

    fn window_button(
        &mut self,
        button: WindowButton,
        (x, y): (f32, f32),
        (share, live): (f32, bool),
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let texts = self.texts;
        let is_maximized = window.is_maximized();
        let (label, icon, scale, area) = match button {
            WindowButton::Minimize => (
                texts.window_minimize(),
                Icon::Minus,
                0.62,
                WindowControlArea::Min,
            ),
            WindowButton::Maximize if is_maximized => (
                texts.window_restore(),
                Icon::Restore,
                0.62,
                WindowControlArea::Max,
            ),
            WindowButton::Maximize => (
                texts.window_maximize(),
                Icon::Maximize,
                0.62,
                WindowControlArea::Max,
            ),
            WindowButton::Close => (
                texts.window_close(),
                Icon::Close,
                0.52,
                WindowControlArea::Close,
            ),
        };
        let what = Touchable {
            rect: Rect::new(x, y, BUTTON, BUTTON),
            radius: BUTTON / 2.0,
            glow: false,
            ..Touchable::round(Control::Window(button), label, 0.0, 0.0)
        }
        .arriving(share, live);
        let ink = laid_over(palette.ink, palette.tint);
        let element = self.touchable(
            what,
            move |bounds, feel, window, _| {
                let opacity = arriving_opacity(share);
                let disc = Bounds::centered_at(bounds.center(), gpui::size(px(DISC), px(DISC)));
                let strength = if feel.pressed {
                    1.9
                } else {
                    0.75 + feel.warmth * 0.55
                };
                window.paint_quad(
                    fill(disc, faded(palette.press, strength * opacity))
                        .corner_radii(px(DISC / 2.0)),
                );
                Stamp {
                    scale,
                    opacity,
                    width: Some(2.3),
                    ..Stamp::new(icon, ink)
                }
                .paint(bounds.center(), window);
            },
            window,
            cx,
        );
        let app = cx.entity().downgrade();
        let element = element.on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            let _ = app.update(cx, |app, cx| app.press_window_button(button, window, cx));
        });
        self.leave_to_the_system(element, area).into_any_element()
    }

    pub(super) fn leave_to_the_system(
        &self,
        element: Stateful<Div>,
        area: WindowControlArea,
    ) -> Stateful<Div> {
        if self.casing.leaves_the_mouse_to_the_system() {
            element.window_control_area(area)
        } else {
            element
        }
    }

    pub(super) fn press_window_button(
        &mut self,
        button: WindowButton,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match button {
            WindowButton::Minimize => window.minimize_window(),
            WindowButton::Maximize => window.zoom_window(),
            WindowButton::Close => self.leave_window(window, cx),
        }
    }

    pub(super) fn handle(&self, narrow: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.casing.can_be_moved {
            return None;
        }
        let height = handle_height(narrow);
        let width = self.shown.map_or(0.0, |shown| shown.window.width.as_f32());
        let strip = place(Rect::new(0.0, 0.0, width, height))
            .id("handle")
            .block_mouse_except_scroll()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, event: &MouseDownEvent, window, cx| {
                    app.take_window(event, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(|app, event: &MouseMoveEvent, window, _| {
                app.move_window(event, window);
            }))
            .on_mouse_down(MouseButton::Right, |event: &MouseDownEvent, window, _| {
                window.show_window_menu(event.position);
            });
        let strip = self.leave_to_the_system(strip, WindowControlArea::Drag);
        Some(strip.into_any_element())
    }

    pub(super) fn is_on_handle(&self, position: Point<Pixels>) -> bool {
        let below_edge = position.y.as_f32() - self.casing.top;
        below_edge < handle_height(self.chrome.narrow.value())
    }

    pub(super) fn drag_area(&self) -> Option<AnyElement> {
        self.casing.leaves_the_mouse_to_the_system().then(|| {
            gpui::div()
                .id("drag")
                .absolute()
                .size_full()
                .window_control_area(WindowControlArea::Drag)
                .into_any_element()
        })
    }

    pub(super) fn take_window(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.casing.can_be_moved || self.pressed.is_some() || self.held_tab.is_some() {
            return;
        }
        self.close_menu(cx);
        if self.casing.leaves_the_mouse_to_the_system() {
            return;
        }
        if event.click_count == 2 {
            self.moves_window_from = None;
            if self.casing.host == Host::Mac {
                window.titlebar_double_click();
            } else if window.is_resizable() {
                window.zoom_window();
            }
        } else {
            self.moves_window_from = Some(event.position);
        }
    }

    pub(super) fn move_window(&mut self, event: &MouseMoveEvent, window: &Window) {
        let Some(from) = self.moves_window_from else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.moves_window_from = None;
            return;
        }
        let way = event.position - from;
        if way.x.as_f32().hypot(way.y.as_f32()) > MOVES_FROM {
            self.moves_window_from = None;
            window.start_window_move();
        }
    }

    pub(super) fn encase(
        &self,
        content: AnyElement,
        palette: Palette,
        window: &mut Window,
    ) -> AnyElement {
        let casing = self.casing;
        if !casing.is_floating() {
            return content;
        }
        window.set_client_inset(px(SHADOW_ROOM));
        let size = window.viewport_size();
        let (width, height) = (size.width.as_f32(), size.height.as_f32());
        let inner = Rect::new(
            casing.left,
            casing.top,
            width - casing.left - casing.right,
            height - casing.top - casing.bottom,
        );
        let is_active = window.is_window_active();
        let mut element = place(Rect::new(0.0, 0.0, width, height))
            .id("casing")
            .child(place(inner).child(drawing(move |bounds, window, _| {
                paint_shadow(bounds, casing.corner_radii(), palette, is_active, window);
            })))
            .child(content);
        if casing.can_be_resized {
            for (edge, cursor, area) in grips(inner, &casing) {
                element = element.child(
                    place(area)
                        .cursor(cursor)
                        .block_mouse_except_scroll()
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            window.start_window_resize(edge);
                            cx.stop_propagation();
                        }),
                );
            }
        }
        element.into_any_element()
    }
}

fn handle_height(narrow: f32) -> f32 {
    mix(GROUP_MARGIN + GROUP_HEIGHT, BAR_HEIGHT, narrow)
}

fn paint_shadow(
    bounds: Bounds<Pixels>,
    corners: Corners<Pixels>,
    palette: Palette,
    is_active: bool,
    window: &mut Window,
) {
    let shade = |alpha: f32| {
        let strength = if is_active { 1.0 } else { 0.55 };
        faded(gpui::rgb(0), alpha * strength)
    };
    let hairline = px(1.0 / window.scale_factor());
    window.paint_drop_shadows(
        bounds,
        corners,
        &[
            BoxShadow::new(px(0.0), px(3.0), shade(0.24)).blur_radius(px(6.0)),
            BoxShadow::new(px(0.0), px(1.0), shade(0.14)).blur_radius(px(2.0)),
            BoxShadow::new(px(0.0), px(0.0), faded(palette.edge, 1.6)).spread_radius(hairline),
        ],
    );
}

fn grips(inner: Rect, casing: &Casing) -> Vec<(ResizeEdge, CursorStyle, Rect)> {
    let (left, top) = (casing.left, casing.top);
    let (right, bottom) = (casing.right, casing.bottom);
    let (across, down) = (CursorStyle::ResizeLeftRight, CursorStyle::ResizeUpDown);
    let (falling, rising) = (
        CursorStyle::ResizeUpLeftDownRight,
        CursorStyle::ResizeUpRightDownLeft,
    );
    let sides = [
        (
            ResizeEdge::Left,
            across,
            Rect::new(0.0, inner.y, left + INNER_GRIP, inner.height),
            left,
        ),
        (
            ResizeEdge::Right,
            across,
            Rect::new(
                inner.right() - INNER_GRIP,
                inner.y,
                right + INNER_GRIP,
                inner.height,
            ),
            right,
        ),
        (
            ResizeEdge::Top,
            down,
            Rect::new(inner.x, 0.0, inner.width, top + INNER_GRIP),
            top,
        ),
        (
            ResizeEdge::Bottom,
            down,
            Rect::new(
                inner.x,
                inner.bottom() - INNER_GRIP,
                inner.width,
                bottom + INNER_GRIP,
            ),
            bottom,
        ),
    ];
    let corner = |x: f32, y: f32| Rect::new(x, y, CORNER + SHADOW_ROOM, CORNER + SHADOW_ROOM);
    let (far, low) = (inner.right() - CORNER, inner.bottom() - CORNER);
    let reach = Rect::new(0.0, 0.0, 0.0, 0.0);
    let corners = [
        (
            ResizeEdge::TopLeft,
            falling,
            corner(0.0, 0.0),
            left.min(top),
        ),
        (
            ResizeEdge::TopRight,
            rising,
            corner(far, 0.0),
            right.min(top),
        ),
        (
            ResizeEdge::BottomLeft,
            rising,
            corner(0.0, low),
            left.min(bottom),
        ),
        (
            ResizeEdge::BottomRight,
            falling,
            corner(far, low),
            right.min(bottom),
        ),
    ];
    let mut grips: Vec<_> = sides
        .into_iter()
        .filter(|(.., room)| *room > 0.0)
        .map(|(edge, cursor, area, _)| (edge, cursor, area))
        .collect();
    for (edge, cursor, area, room) in corners {
        if room > 0.0 {
            for part in corner_parts(edge, area, inner) {
                grips.push((edge, cursor, part));
            }
        }
    }
    grips.retain(|(.., area)| *area != reach);
    grips
}

fn corner_parts(edge: ResizeEdge, area: Rect, inner: Rect) -> [Rect; 2] {
    let thick = SHADOW_ROOM + INNER_GRIP;
    let is_top = matches!(edge, ResizeEdge::TopLeft | ResizeEdge::TopRight);
    let is_left = matches!(edge, ResizeEdge::TopLeft | ResizeEdge::BottomLeft);
    let y = if is_top {
        0.0
    } else {
        inner.bottom() - INNER_GRIP
    };
    let x = if is_left {
        0.0
    } else {
        inner.right() - INNER_GRIP
    };
    [
        Rect::new(area.x, y, area.width, thick),
        Rect::new(x, area.y, thick, area.height),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floating() -> Casing {
        Casing {
            left: SHADOW_ROOM,
            top: SHADOW_ROOM,
            right: SHADOW_ROOM,
            bottom: SHADOW_ROOM,
            corners: [RADIUS; 4],
            ..Casing::default()
        }
    }

    #[test]
    fn grips_lie_around_the_window_and_leave_its_content_free() {
        let inner = Rect::new(16.0, 16.0, 800.0, 600.0);
        let grips = grips(inner, &floating());
        assert_eq!(grips.len(), 12);
        let content = Rect::new(20.0, 20.0, 792.0, 592.0);
        for (edge, _, area) in grips {
            let apart = area.right() <= content.x
                || area.x >= content.right()
                || area.bottom() <= content.y
                || area.y >= content.bottom();
            assert!(apart, "{edge:?} {area:?}");
        }
    }

    #[test]
    fn a_side_at_the_edge_of_the_screen_has_no_grip() {
        let half = Casing {
            left: 0.0,
            top: 0.0,
            bottom: 0.0,
            corners: [0.0; 4],
            ..floating()
        };
        let grips = grips(Rect::new(0.0, 0.0, 800.0, 600.0), &half);
        assert_eq!(grips.len(), 1);
        assert_eq!(grips[0].0, ResizeEdge::Right);
    }

    #[test]
    fn only_what_touches_a_corner_becomes_round() {
        let area = |x: f32, y: f32, width: f32, height: f32| Bounds {
            origin: point(px(x), px(y)),
            size: gpui::size(px(width), px(height)),
        };
        let whole = area(16.0, 16.0, 800.0, 600.0);
        let casing = floating();
        let cut = casing.cut(area(16.0, 16.0, 300.0, 600.0), whole);
        assert_eq!((cut.top_left, cut.bottom_left), (px(RADIUS), px(RADIUS)));
        assert_eq!((cut.top_right, cut.bottom_right), (px(0.0), px(0.0)));
        assert_eq!(
            casing.cut(area(100.0, 100.0, 50.0, 50.0), whole),
            Corners::default()
        );
    }
}
