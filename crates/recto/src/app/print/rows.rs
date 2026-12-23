use crate::app::Recto;
use crate::app::panel::paint_switch;
use crate::app::parts::{Touchable, drawing, paint_ring, place};
use crate::chrome::Rect;
use crate::controls::Control;
use crate::field::Field;
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::{mix, unit};
use crate::printing::PrintControl;
use crate::theme::{Palette, blend, faded, laid_over};
use gpui::{
    AnyElement, BorderStyle, Bounds, Context, Corners, Entity, Role, SharedString, Toggled, Window,
    fill, point, prelude::*, px, quad, size,
};

pub(super) const INSET: f32 = 12.0;
pub(super) const ROW: f32 = 38.0;
pub(super) const LISTED: f32 = 34.0;
pub(super) const SEGMENT_PADDING: f32 = 11.0;
pub(super) const BETWEEN: f32 = 22.0;
const LEAST_SEGMENT_PADDING: f32 = 5.0;
const SEGMENT_HEIGHT: f32 = 26.0;
const RADIUS: f32 = 10.0;
const CHECK_ROOM: f32 = 22.0;
const CHEVRON_ROOM: f32 = 16.0;
const STEP_BUTTON: f32 = 28.0;
pub(super) const FIELD_HEIGHT: f32 = 26.0;
const FIELD_RADIUS: f32 = 8.0;
pub(super) const FIELD_PADDING: f32 = 9.0;
const FADING: f32 = 18.0;

#[derive(Clone, Copy)]
pub(super) struct Easel {
    pub palette: Palette,
    pub live: bool,
    pub width: f32,
}

pub(super) struct Leading {
    pub control: PrintControl,
    pub label: SharedString,
    pub value: SharedString,
    pub strength: f32,
}

pub(super) struct Listed {
    pub index: usize,
    pub label: SharedString,
    pub hint: SharedString,
    pub is_chosen: bool,
}

pub(super) struct Segments {
    pub label: &'static str,
    pub options: [(&'static str, &'static str, PrintControl); 3],
    pub chosen: usize,
    pub at: f32,
}

pub(super) struct Stepper {
    pub label: &'static str,
    pub less: (PrintControl, &'static str, bool),
    pub more: (PrintControl, &'static str, bool),
    pub field: Entity<Field>,
    pub field_width: f32,
    pub around: (SharedString, SharedString),
}

pub(super) struct Framed {
    pub field: Entity<Field>,
    pub area: Rect,
    pub around: (SharedString, SharedString),
    pub padding: f32,
}

pub(super) fn segments_width(options: &[&'static str], window: &Window) -> f32 {
    options
        .iter()
        .map(|option| Lettering::shape(*option, Face::STRONG, window).width())
        .map(|width| width + SEGMENT_PADDING * 2.0)
        .sum()
}

fn toggled(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

fn whole_row(control: PrintControl, label: impl Into<SharedString>, easel: &Easel) -> Touchable {
    Touchable {
        rect: Rect::new(0.0, 0.0, easel.width, ROW),
        radius: RADIUS,
        tip: false,
        contained: true,
        ..Touchable::round(Control::Print(control), label, 0.0, 0.0)
    }
    .arriving(1.0, easel.live)
}

pub(super) fn paint_field(bounds: Bounds<gpui::Pixels>, palette: &Palette, window: &mut Window) {
    window.paint_quad(quad(
        bounds,
        Corners::all(px(FIELD_RADIUS)),
        faded(laid_over(palette.paper, palette.tint), 0.9),
        px(0.5),
        faded(palette.edge, 0.9),
        BorderStyle::Solid,
    ));
}

impl Recto {
    pub(super) fn leading_row(
        &mut self,
        row: Leading,
        easel: Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = easel.palette;
        let label = Lettering::shape(row.label.clone(), Face::PLAIN, window);
        let value = Lettering::shape(row.value.clone(), Face::PLAIN, window);
        let strength = row.strength;
        let what = whole_row(row.control, row.label, &easel);
        self.touchable(
            what,
            move |bounds, _, window, _| {
                let middle = bounds.center().y;
                let left = bounds.left() + px(INSET);
                let right = bounds.right() - px(INSET);
                Stamp {
                    scale: 0.72,
                    width: Some(1.9),
                    ..Stamp::new(Icon::Chevron, laid_over(palette.second, palette.tint))
                }
                .paint(point(right - px(3.0), middle), window);
                let right = right - px(CHEVRON_ROOM);
                label.paint(left, middle, Ink::new(palette.ink), window);
                let room = (right - left).as_f32() - label.width() - BETWEEN;
                let shown = value.width().min(room);
                let mut pen = Ink::new(palette.second).at(strength);
                if value.width() > room {
                    pen = pen.fading(room, FADING);
                }
                value.paint(right - px(shown), middle, pen, window);
            },
            window,
            cx,
        )
        .aria_value(row.value)
        .into_any_element()
    }

    pub(super) fn switch_row(
        &mut self,
        (control, label): (PrintControl, &'static str),
        (on, share): (bool, f32),
        easel: Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = easel.palette;
        let text = Lettering::shape(label, Face::PLAIN, window);
        let what = Touchable {
            role: Role::Switch,
            ..whole_row(control, label, &easel)
        };
        self.touchable(
            what,
            move |bounds, _, window, _| {
                let middle = bounds.center().y;
                let left = bounds.left() + px(INSET);
                text.paint(left, middle, Ink::new(palette.ink), window);
                let end = point(bounds.right() - px(INSET), middle);
                paint_switch(end, share, &palette, window);
            },
            window,
            cx,
        )
        .aria_toggled(toggled(on))
        .into_any_element()
    }

    pub(super) fn segments_row(
        &mut self,
        segments: &Segments,
        easel: Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Easel {
            palette,
            live,
            width,
        } = easel;
        let label = Lettering::shape(segments.label, Face::PLAIN, window);
        let texts = segments
            .options
            .map(|(name, _, _)| Lettering::shape(name, Face::STRONG, window).width());
        let room = width - INSET * 2.0 - label.width() - BETWEEN / 2.0;
        let bare: f32 = texts.iter().sum();
        let padding = ((room - bare) / 6.0).clamp(LEAST_SEGMENT_PADDING, SEGMENT_PADDING);
        let widths = texts.map(|text| text + padding * 2.0);
        let whole: f32 = widths.iter().sum();
        let left = width - INSET - whole;
        let start = |option: usize| widths[..option.min(3)].iter().sum::<f32>();
        let at = segments.at.clamp(0.0, 2.0);
        let (from, to) = (at.floor() as usize, at.ceil() as usize);
        let slab = (
            mix(start(from), start(to), at.fract()),
            mix(widths[from], widths[to], at.fract()),
        );
        let top = (ROW - SEGMENT_HEIGHT) / 2.0;
        let ground = place(Rect::new(0.0, 0.0, width, ROW))
            .child(drawing(move |bounds, window, _| {
                let middle = bounds.center().y;
                label.paint(
                    bounds.left() + px(INSET),
                    middle,
                    Ink::new(palette.ink),
                    window,
                );
                let area = |x: f32, width: f32| Bounds {
                    origin: bounds.origin + point(px(left + x), px(top)),
                    size: size(px(width), px(SEGMENT_HEIGHT)),
                };
                let radius = px(SEGMENT_HEIGHT / 2.0);
                let quiet = fill(area(0.0, whole), faded(palette.hover, 1.0));
                window.paint_quad(quiet.corner_radii(radius));
                let strong = fill(area(slab.0, slab.1), faded(palette.press, 1.2));
                window.paint_quad(strong.corner_radii(radius));
            }))
            .into_any_element();
        let mut parts = vec![ground];
        for (option, (name, spoken, control)) in segments.options.into_iter().enumerate() {
            let near = unit(1.0 - (at - option as f32).abs());
            let face = if near > 0.5 {
                Face::STRONG
            } else {
                Face::PLAIN
            };
            let text = Lettering::shape(name, face, window);
            let color = blend(palette.second, palette.ink, near);
            let what = Touchable {
                role: Role::RadioButton,
                rect: Rect::new(left + start(option), top, widths[option], SEGMENT_HEIGHT),
                radius: SEGMENT_HEIGHT / 2.0,
                glow: false,
                tip: false,
                contained: true,
                ..Touchable::round(Control::Print(control), spoken, 0.0, 0.0)
            }
            .arriving(1.0, live);
            let part = self.touchable(
                what,
                move |bounds, _, window, _| {
                    let left = bounds.center().x - px(text.width() / 2.0);
                    text.paint(left, bounds.center().y, Ink::new(color), window);
                },
                window,
                cx,
            );
            parts.push(
                part.aria_toggled(toggled(option == segments.chosen))
                    .into_any_element(),
            );
        }
        parts
    }

    pub(super) fn stepper_row(
        &mut self,
        stepper: Stepper,
        easel: Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Easel {
            palette,
            live,
            width,
        } = easel;
        let label = Lettering::shape(stepper.label, Face::PLAIN, window);
        let top = (ROW - STEP_BUTTON) / 2.0;
        let more_at = width - INSET - STEP_BUTTON + 4.0;
        let field_at = more_at - stepper.field_width - 4.0;
        let less_at = field_at - STEP_BUTTON - 4.0;
        let ground = place(Rect::new(0.0, 0.0, width, ROW))
            .child(drawing(move |bounds, window, _| {
                let left = bounds.left() + px(INSET);
                label.paint(left, bounds.center().y, Ink::new(palette.ink), window);
            }))
            .into_any_element();
        let mut parts = vec![ground];
        let ink = laid_over(palette.ink, palette.tint);
        let buttons = [
            (stepper.less, less_at, Icon::Minus),
            (stepper.more, more_at, Icon::Plus),
        ];
        for ((control, spoken, is_possible), x, icon) in buttons {
            let what = Touchable {
                rect: Rect::new(x, top, STEP_BUTTON, STEP_BUTTON),
                radius: STEP_BUTTON / 2.0,
                tip: false,
                ..Touchable::round(Control::Print(control), spoken, 0.0, 0.0)
            }
            .arriving(1.0, live && is_possible);
            let color = if is_possible {
                ink
            } else {
                blend(ink, palette.tint, 0.68)
            };
            parts.push(self.icon_button(what, icon, 1.0, color, window, cx));
        }
        let area = Rect::new(
            field_at,
            (ROW - FIELD_HEIGHT) / 2.0,
            stepper.field_width,
            FIELD_HEIGHT,
        );
        let has_sign = stepper.around.0.len() + stepper.around.1.len() > 0;
        let framed = Framed {
            field: stepper.field,
            area,
            around: stepper.around,
            padding: if has_sign {
                FIELD_PADDING
            } else {
                FIELD_PADDING / 2.0
            },
        };
        parts.push(self.framed_field(framed, &easel, window, cx));
        parts
    }

    pub(super) fn framed_field(
        &self,
        framed: Framed,
        easel: &Easel,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Framed {
            field,
            area,
            around: (before, after),
            padding,
        } = framed;
        let palette = easel.palette;
        let before = Lettering::shape(before, Face::NUMBER, window);
        let after = Lettering::shape(after, Face::NUMBER, window);
        let is_focused = easel.live && field.read(cx).is_focused(window);
        let inner = Rect::new(
            padding + before.width(),
            0.0,
            area.width - padding * 2.0 - before.width() - after.width(),
            area.height,
        );
        let frame = place(area).child(drawing(move |bounds, window, _| {
            paint_field(bounds, &palette, window);
            let middle = bounds.center().y;
            let ink = Ink::new(palette.second);
            before.paint(bounds.left() + px(padding), middle, ink, window);
            let end = bounds.right() - px(padding + after.width());
            after.paint(end, middle, ink, window);
            if is_focused {
                paint_ring(bounds, 0.5, FIELD_RADIUS, &palette, window);
            }
        }));
        frame.child(place(inner).child(field)).into_any_element()
    }

    pub(super) fn listed_row(
        &mut self,
        row: Listed,
        easel: Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = easel.palette;
        let label = Lettering::shape(row.label.clone(), Face::PLAIN, window);
        let hint = Lettering::shape(row.hint.clone(), Face::PLAIN, window);
        let is_chosen = row.is_chosen;
        let what = Touchable {
            role: Role::MenuItemRadio,
            rect: Rect::new(0.0, 0.0, easel.width, LISTED),
            ..whole_row(PrintControl::Listed(row.index), row.label, &easel)
        };
        self.touchable(
            what,
            move |bounds, _, window, _| {
                let middle = bounds.center().y;
                let left = bounds.left() + px(INSET);
                if is_chosen {
                    Stamp {
                        scale: 0.72,
                        width: Some(2.0),
                        ..Stamp::new(Icon::Check, laid_over(palette.ink, palette.tint))
                    }
                    .paint(point(left + px(6.0), middle), window);
                }
                let left = left + px(CHECK_ROOM);
                let right = bounds.right() - px(INSET);
                let whole = (right - left).as_f32();
                let most = (whole * 0.45).max(whole - label.width() - BETWEEN);
                let shown = hint.width().min(most);
                let room = whole - shown - if shown > 0.0 { BETWEEN / 2.0 } else { 0.0 };
                let mut pen = Ink::new(palette.ink);
                if label.width() > room {
                    pen = pen.fading(room, FADING);
                }
                label.paint(left, middle, pen, window);
                let mut pen = Ink::new(palette.second);
                if hint.width() > most {
                    pen = pen.fading(most, FADING);
                }
                hint.paint(right - px(shown), middle, pen, window);
            },
            window,
            cx,
        )
        .aria_description(row.hint)
        .aria_toggled(toggled(is_chosen))
        .into_any_element()
    }
}
