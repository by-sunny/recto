use super::Recto;
use super::edit::bar::{icon_of_line, paint_ink_dot, sample_width};
use super::frame::Scene;
use super::parts::{Surface, Touchable, drawing, glass, place, snapped};
use super::top::icon_of;
use crate::chrome::{
    Arrival, BUTTON, DOT, DOT_STEP_ACROSS, DOT_STEP_DOWN, HALO, PALETTE_GAP, PALETTE_PADDING,
    PALETTE_WIDTH, Rect, SHADES_HEIGHT, Shade, Tool, Zone,
};
use crate::controls::Control;
use crate::glass::Backdrop;
use crate::icons::Icon;
use crate::markup::inks::Inkwell;
use crate::theme::{Palette, faded, laid_over};
use gpui::{
    AnyElement, BorderStyle, Bounds, Context, Corners, Role, Toggled, Window, fill, point,
    prelude::*, px, quad, size, transparent_black,
};
use std::rc::Rc;

const PALETTE_RADIUS: f32 = 24.0;
const AWAY_RIGHT: f32 = 90.0;
const SHADES_PADDING_ACROSS: f32 = 9.0;
const SHADES_PADDING_DOWN: f32 = 8.0;
const HALO_WIDTH: f32 = 2.0;

impl Recto {
    pub(super) fn name_of_shade(&self, shade: Shade) -> &'static str {
        match shade {
            Shade::Yellow => self.texts.color_yellow(),
            Shade::Green => self.texts.color_green(),
            Shade::Pink => self.texts.color_pink(),
            Shade::Blue => self.texts.color_blue(),
        }
    }

    pub(super) fn tool_button(
        &mut self,
        tool: Tool,
        (x, y): (f32, f32),
        arrival: Arrival,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Arrival { share, live, zone } = arrival;
        let picked = self.tool == tool;
        let color = if picked {
            palette.accent
        } else {
            laid_over(palette.ink, palette.tint)
        };
        let what = Touchable {
            role: Role::RadioButton,
            ..Touchable::round(Control::Tool(tool), self.name_of(tool), x, y)
        }
        .arriving(share, live)
        .within(zone);
        let ink = self.ink_of_marks(color);
        let icon = match tool {
            Tool::Underline => icon_of_line(self.desk.line),
            _ => icon_of(tool),
        };
        let width = (tool == Tool::Draw).then(|| {
            let width = sample_width(self.desk.thickness);
            1.55 + (width - 1.55) * 0.55
        });
        self.touchable(
            what,
            move |bounds, _, window, _| {
                crate::icons::Stamp {
                    icon,
                    flow: share,
                    scale: 0.7 + 0.3 * share,
                    opacity: share,
                    turn: 0.0,
                    width,
                    color,
                    ink,
                }
                .paint(bounds.center(), window);
            },
            window,
            cx,
        )
        .aria_toggled(if picked {
            Toggled::True
        } else {
            Toggled::False
        })
        .into_any_element()
    }

    pub(super) fn shades(
        &mut self,
        area: Rect,
        down: bool,
        arrival: Arrival,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Arrival { share, live, zone } = arrival;
        let step = if down { DOT_STEP_DOWN } else { DOT_STEP_ACROSS };
        let halo = self.chrome.halo.value() * step;
        let scale = 0.7 + 0.3 * share;
        let center = |along: f32| {
            if down {
                point(
                    px(area.width / 2.0),
                    px(SHADES_PADDING_DOWN + DOT / 2.0 + along),
                )
            } else {
                point(
                    px(SHADES_PADDING_ACROSS + DOT / 2.0 + along),
                    px(area.height / 2.0),
                )
            }
        };
        let halo_center = center(halo);
        let inkwell = Inkwell::of_tool(self.tool);
        let in_use = self.shade();
        let dots: Vec<_> = Shade::ALL
            .into_iter()
            .map(|shade| {
                let at = center(shade.index() as f32 * step);
                let (dx, dy) = if down {
                    (area.width / 2.0, step / 2.0)
                } else {
                    (step / 2.0, area.height / 2.0)
                };
                let what = Touchable {
                    role: Role::RadioButton,
                    rect: Rect::new(at.x.as_f32() - dx, at.y.as_f32() - dy, dx * 2.0, dy * 2.0),
                    radius: step / 2.0,
                    glow: false,
                    ..Touchable::round(
                        Control::Shade(shade),
                        self.name_of_ink(inkwell, shade),
                        0.0,
                        0.0,
                    )
                }
                .arriving(share, live)
                .within(zone);
                let picked = in_use == shade;
                let color = self.color_of_palette_dot(shade, &palette);
                self.touchable(
                    what,
                    move |bounds, _, window, _| {
                        paint_ink_dot(bounds.center(), scale, share, color, &palette, window);
                    },
                    window,
                    cx,
                )
                .aria_toggled(if picked {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .into_any_element()
            })
            .collect();
        place(area)
            .id("shades")
            .role(Role::RadioGroup)
            .aria_label(self.texts.annotate_color())
            .child(drawing(move |bounds, window, _| {
                let radius = HALO / 2.0 * scale;
                let ring = Bounds {
                    origin: bounds.origin + halo_center - point(px(radius), px(radius)),
                    size: size(px(radius * 2.0), px(radius * 2.0)),
                };
                window.paint_quad(quad(
                    ring,
                    Corners::all(px(radius)),
                    transparent_black(),
                    px(HALO_WIDTH),
                    faded(palette.accent, share),
                    BorderStyle::Solid,
                ));
            }))
            .children(dots)
            .into_any_element()
    }

    pub(super) fn kit(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.chrome.kit.is_visible() || scene.away >= 0.995 {
            return None;
        }
        let palette = scene.palette;
        let live = self.chrome.kit.is_open();
        let mut bounds = self.chrome.kit.bounds();
        bounds.x += scene.away * AWAY_RIGHT;
        let bounds = snapped(bounds, window);
        let x = (PALETTE_WIDTH - BUTTON) / 2.0;
        let mut y = PALETTE_PADDING;
        let mut pieces = Vec::new();
        for (index, tool) in Tool::ALL.into_iter().enumerate() {
            let share = self.chrome.kit.share_of(index);
            pieces.push(self.tool_button(
                tool,
                (x, y),
                Arrival {
                    share,
                    live,
                    zone: Zone::Palette,
                },
                palette,
                window,
                cx,
            ));
            y += BUTTON + PALETTE_GAP;
        }
        let share = self.chrome.kit.share_of(Tool::ALL.len());
        let area = Rect::new(0.0, y, PALETTE_WIDTH, SHADES_HEIGHT);
        pieces.push(self.shades(
            area,
            true,
            Arrival {
                share,
                live,
                zone: Zone::Palette,
            },
            palette,
            window,
            cx,
        ));
        y += SHADES_HEIGHT + PALETTE_GAP;
        let share = self.chrome.kit.share_of(Tool::ALL.len() + 1);
        let undo = Touchable::round(Control::Undo, self.texts.edit_undo(), x, y)
            .hinted(self.keys("Z"))
            .arriving(share, live)
            .within(Zone::Palette);
        let (flow, ink) = self.look_of_undo(share, &palette);
        pieces.push(self.icon_button(undo, Icon::Undo, flow, ink, window, cx));

        let radius = PALETTE_RADIUS
            .min(bounds.width / 2.0)
            .min(bounds.height / 2.0);
        let opacity = self.chrome.kit.opacity();
        let surface = Surface::round(radius, self.preferences.frost).appearing(opacity);
        let inner = Rect::new(0.0, 0.0, bounds.width, bounds.height);
        Some(
            place(bounds)
                .id("kit")
                .role(Role::Toolbar)
                .aria_label(self.texts.annotate_tools())
                .opacity(opacity)
                .occlude()
                .child(glass(&self.panes.kit, surface, backdrop, palette))
                .child(place(inner).overflow_hidden().children(pieces))
                .into_any_element(),
        )
    }
}

pub(super) fn paint_dot(
    center: gpui::Point<gpui::Pixels>,
    scale: f32,
    opacity: f32,
    shade: Shade,
    palette: &Palette,
    window: &mut Window,
) {
    let radius = px(DOT / 2.0 * scale);
    let bounds = Bounds {
        origin: center - point(radius, radius),
        size: size(radius * 2.0, radius * 2.0),
    };
    window
        .paint_quad(fill(bounds, faded(palette.dots[shade.index()], opacity)).corner_radii(radius));
    window.paint_quad(quad(
        bounds,
        Corners::all(radius),
        transparent_black(),
        px(0.5),
        faded(palette.dot_edge, opacity * 0.625),
        BorderStyle::Solid,
    ));
}
