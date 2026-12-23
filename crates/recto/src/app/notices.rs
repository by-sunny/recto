use super::Recto;
use super::frame::Scene;
use super::kit::paint_dot;
use super::parts::{Pill, Surface, Touchable, drawing, glass, place, snapped};
use crate::chrome::{BUTTON, DOT, DOT_STEP_ACROSS, Rect, SHADES_WIDTH, Shade};
use crate::controls::Control;
use crate::glass::{Backdrop, denser};
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::markup::beads::EditControl;
use crate::motion::unit;
use crate::session::Stage;
use crate::theme::{faded, laid_over};
use gpui::{AnyElement, Context, Role, SharedString, Window, fill, point, prelude::*, px};
use recto_edit::MarkupStyle;
use std::rc::Rc;

const QUICK_HEIGHT: f32 = 42.0;
const QUICK_PADDING: f32 = 5.0;
const QUICK_ABOVE: f32 = 52.0;
const QUICK_BELOW: f32 = 10.0;
const QUICK_LOWEST: f32 = 64.0;
const QUICK_FROST: f32 = 0.41;
const EDGE: f32 = 10.0;
const DOTS_PADDING: f32 = 9.0;
const ICON_SCALE: f32 = 2.4;
const ICON_STROKE_SPACE: f32 = 62.0;
const TITLE_FACE: Face = Face::STRONG.sized(17.0);
const FIELD_WIDTH: f32 = 230.0;
const FIELD_HEIGHT: f32 = 36.0;
const PILL_HEIGHT: f32 = 34.0;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Notice {
    Welcome,
    Locked { rejected: bool },
    Failed,
}

impl Recto {
    fn notice(&self) -> Option<Notice> {
        match self.current_tab().map(|tab| &tab.stage) {
            None => Some(Notice::Welcome),
            Some(Stage::Locked { rejected, .. }) => Some(Notice::Locked {
                rejected: *rejected,
            }),
            Some(Stage::Failed(_)) => Some(Notice::Failed),
            Some(Stage::Opening | Stage::Open(_)) => None,
        }
    }

    pub(super) fn settle_notices(&mut self) {
        let notice = self.notice();
        let kind = |notice: &Option<Notice>| notice.as_ref().map(std::mem::discriminant);
        if kind(&self.notice_shown) != kind(&notice) {
            self.chrome.notice.jump(0.0);
        }
        self.chrome
            .notice
            .aim(if notice.is_some() { 1.0 } else { 0.0 });
        self.notice_shown = notice;
        self.chrome
            .quick
            .aim(if self.quick_open { 1.0 } else { 0.0 });
        self.chrome.card.aim(if self.link_open { 1.0 } else { 0.0 });
    }

    pub(super) fn notices(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut shown = Vec::new();
        shown.extend(self.central_notice(scene, window, cx));
        shown.extend(self.recent_list(scene, window, cx));
        shown.extend(self.selection_bar(scene, backdrop, window, cx));
        shown.extend(self.link_card(scene, backdrop, window, cx));
        shown
    }

    fn central_notice(
        &mut self,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let notice = self.notice_shown.clone()?;
        let share = self.chrome.notice.value();
        let palette = scene.palette;
        let texts = self.texts;
        let name = self
            .current_tab()
            .map(|tab| tab.title.clone())
            .unwrap_or_default();
        let (icon, title, text) = match &notice {
            Notice::Welcome if self.arriving.is_some() => (
                Icon::Leaf,
                SharedString::from(texts.welcome_drop()),
                SharedString::from(texts.welcome_hint()),
            ),
            Notice::Welcome => (
                Icon::Leaf,
                texts.welcome_title().into(),
                texts.welcome_hint().into(),
            ),
            Notice::Locked { rejected } => (
                Icon::Lock,
                texts.password_title(&name).into(),
                if *rejected {
                    texts.password_wrong().into()
                } else {
                    texts.password_text().into()
                },
            ),
            Notice::Failed => {
                let reason = match self.current_tab().map(|tab| &tab.stage) {
                    Some(Stage::Failed(trouble)) => trouble.explain(texts),
                    _ => SharedString::default(),
                };
                (Icon::Broken, texts.open_failed_title(&name).into(), reason)
            }
        };
        let is_wrong = notice == Notice::Locked { rejected: true };
        let side = self.chrome.side.value();
        let width = scene.room.width - side;
        let text_room = (width - 40.0).max(80.0);
        let shaped_title = Lettering::shape(title.clone(), TITLE_FACE, window);
        let shaped_text = Lettering::shape(text.clone(), Face::PLAIN, window);
        let extra = match notice {
            Notice::Welcome => PILL_HEIGHT + 22.0,
            Notice::Locked { .. } => FIELD_HEIGHT + 22.0,
            Notice::Failed => PILL_HEIGHT + 22.0,
        };
        let height = ICON_STROKE_SPACE + 14.0 + 24.0 + 22.0 + extra;
        let below = if notice == Notice::Welcome {
            self.recent_height(scene.room.height - height, cx)
        } else {
            0.0
        };
        let top = (scene.room.height - height - below) * 0.46;
        let bounds = snapped(Rect::new(side, top, width, height), window);
        let center = width / 2.0;
        let pointer = laid_over(palette.second, palette.canvas);
        let opacity = unit(share * 1.6);
        let title_y = ICON_STROKE_SPACE + 14.0 + 12.0;
        let text_y = title_y + 12.0 + 11.0;
        let text_color = if is_wrong {
            palette.alarm
        } else {
            palette.second
        };
        let words = drawing(move |bounds, window, _| {
            let middle = bounds.left() + px(center);
            Stamp {
                flow: share,
                scale: ICON_SCALE,
                width: Some(1.15),
                ..Stamp::new(icon, pointer)
            }
            .paint(
                point(middle, bounds.top() + px(ICON_STROKE_SPACE / 2.0)),
                window,
            );
            for (text, y, color) in [
                (&shaped_title, title_y, palette.ink),
                (&shaped_text, text_y, text_color),
            ] {
                let shown = text.width().min(text_room);
                let mut ink = Ink::new(color);
                if text.width() > text_room {
                    ink = ink.fading(text_room, 24.0);
                }
                let left = middle - px(shown / 2.0);
                text.paint(left, bounds.top() + px(y), ink, window);
            }
        });
        let controls_y = text_y + 11.0 + 22.0;
        let controls = match notice {
            Notice::Welcome | Notice::Failed => {
                let label = texts.welcome_choose();
                let pill_width = Pill::width(label, window) + 10.0;
                let rect = Rect::new(
                    center - pill_width / 2.0,
                    controls_y,
                    pill_width,
                    PILL_HEIGHT,
                );
                let pill = if notice == Notice::Welcome {
                    Pill::main(label, rect)
                } else {
                    Pill::quiet(label, rect)
                };
                vec![self.pill(Control::ChooseFile, pill, true, window, cx)]
            }
            Notice::Locked { .. } => self.password_controls(center, controls_y, scene, window, cx),
        };
        Some(
            place(bounds)
                .id("notice")
                .role(Role::Group)
                .aria_label(title)
                .aria_description(text)
                .opacity(opacity)
                .child(words)
                .children(controls)
                .into_any_element(),
        )
    }

    fn recent_list(
        &mut self,
        scene: &Scene,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.notice_shown != Some(Notice::Welcome) {
            return None;
        }
        let height = ICON_STROKE_SPACE + 14.0 + 24.0 + 22.0 + PILL_HEIGHT + 22.0;
        let room = scene.room.height - height;
        let top = (room - self.recent_height(room, cx)) * 0.46;
        self.recent_documents(top + height, room, scene, window, cx)
    }

    fn password_controls(
        &mut self,
        center: f32,
        y: f32,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let palette = scene.palette;
        let label = self.texts.password_open();
        let pill_width = Pill::width(label, window) + 6.0;
        let whole = FIELD_WIDTH + 8.0 + pill_width;
        let left = center - whole / 2.0;
        let is_trying = self
            .current_tab()
            .is_some_and(|tab| matches!(tab.stage, Stage::Locked { trying: true, .. }));
        let field = place(Rect::new(left, y, FIELD_WIDTH, FIELD_HEIGHT))
            .child(drawing(move |bounds, window, _| {
                window.paint_quad(gpui::quad(
                    bounds,
                    gpui::Corners::all(px(FIELD_HEIGHT / 2.0)),
                    palette.paper,
                    px(0.5),
                    faded(palette.edge, 0.9),
                    gpui::BorderStyle::Solid,
                ));
            }))
            .child(
                place(Rect::new(16.0, 0.0, FIELD_WIDTH - 32.0, FIELD_HEIGHT))
                    .child(self.password_field.clone()),
            )
            .into_any_element();
        let rect = Rect::new(left + FIELD_WIDTH + 8.0, y, pill_width, FIELD_HEIGHT);
        let button = self.pill(
            Control::Unlock,
            Pill::main(label, rect),
            !is_trying,
            window,
            cx,
        );
        vec![field, button]
    }

    fn selection_bar(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let share = self.chrome.quick.value();
        if share < 0.02 {
            return None;
        }
        let anchor = self.quick?;
        let palette = scene.palette;
        let live = self.quick_open;
        let width = QUICK_PADDING * 2.0 + SHADES_WIDTH + BUTTON * 4.0;
        let (scale, drift) = if self.still {
            (1.0, 0.0)
        } else {
            (0.88 + 0.12 * share, (1.0 - share) * 6.0)
        };
        let left = (anchor.x + anchor.width / 2.0 - width / 2.0)
            .clamp(EDGE, (scene.room.width - width - EDGE).max(EDGE));
        let is_above = anchor.y - QUICK_ABOVE > QUICK_LOWEST;
        let top = if is_above {
            anchor.y - QUICK_ABOVE
        } else {
            (anchor.bottom() + QUICK_BELOW).min(scene.room.height - QUICK_HEIGHT - EDGE)
        };
        let bounds = snapped(
            Rect::new(
                left + width * (1.0 - scale) / 2.0,
                top + drift
                    + if is_above {
                        QUICK_HEIGHT * (1.0 - scale)
                    } else {
                        0.0
                    },
                width * scale,
                QUICK_HEIGHT * scale,
            ),
            window,
        );
        let rect = |x: f32, width: f32| {
            Rect::new(
                x * scale,
                (QUICK_HEIGHT - BUTTON) / 2.0 * scale,
                width * scale,
                BUTTON * scale,
            )
        };
        let mut pieces = Vec::new();
        for shade in Shade::ALL {
            let at =
                QUICK_PADDING + DOTS_PADDING + DOT / 2.0 + shade.index() as f32 * DOT_STEP_ACROSS;
            let what = Touchable {
                rect: rect(at - DOT_STEP_ACROSS / 2.0, DOT_STEP_ACROSS),
                glow: false,
                radius: DOT_STEP_ACROSS / 2.0,
                ..Touchable::round(
                    Control::MarkWith(shade),
                    self.name_of_shade(shade),
                    0.0,
                    0.0,
                )
            }
            .arriving(1.0, live);
            pieces.push(
                self.touchable(
                    what,
                    move |bounds, _, window, _| {
                        paint_dot(bounds.center(), scale, 1.0, shade, &palette, window);
                    },
                    window,
                    cx,
                )
                .into_any_element(),
            );
        }
        for (control, icon, label, x) in [
            (
                Control::Edit(EditControl::MarkSelection(MarkupStyle::Underline)),
                Icon::Underline,
                self.texts.annotate_underline(),
                QUICK_PADDING + SHADES_WIDTH,
            ),
            (
                Control::Edit(EditControl::MarkSelection(MarkupStyle::StrikeOut)),
                Icon::StrikeOut,
                self.texts.annotate_strike_out(),
                QUICK_PADDING + SHADES_WIDTH + BUTTON,
            ),
            (
                Control::Edit(EditControl::MarkSelection(MarkupStyle::Squiggly)),
                Icon::Squiggly,
                self.texts.annotate_squiggly(),
                QUICK_PADDING + SHADES_WIDTH + BUTTON * 2.0,
            ),
            (
                Control::CopySelection,
                Icon::Copy,
                self.texts.text_copy(),
                QUICK_PADDING + SHADES_WIDTH + BUTTON * 3.0,
            ),
        ] {
            let what = Touchable {
                rect: rect(x, BUTTON),
                radius: BUTTON / 2.0 * scale,
                ..Touchable::round(control, label, 0.0, 0.0)
            }
            .arriving(1.0, live);
            pieces.push(
                self.touchable(
                    what,
                    move |bounds, _, window, _| {
                        Stamp {
                            scale,
                            ..Stamp::new(icon, laid_over(palette.ink, palette.tint))
                        }
                        .paint(bounds.center(), window);
                    },
                    window,
                    cx,
                )
                .into_any_element(),
            );
        }
        let opacity = unit(share * 1.4);
        let surface = Surface::round(
            QUICK_HEIGHT / 2.0 * scale,
            denser(self.preferences.frost, QUICK_FROST),
        )
        .appearing(opacity);
        Some(
            place(bounds)
                .id("selection-bar")
                .role(Role::Toolbar)
                .aria_label(self.texts.annotate_tools())
                .opacity(opacity)
                .occlude()
                .child(glass(&self.panes.quick, surface, backdrop, palette))
                .children(pieces)
                .into_any_element(),
        )
    }

    pub(super) fn page_failure(
        &mut self,
        page: usize,
        failure: recto_render::Failure,
        area: Rect,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        const HEIGHT: f32 = 170.0;
        let texts = self.texts;
        let reason = match failure {
            recto_render::Failure::TookTooLong => texts.draw_failed_slow(),
            recto_render::Failure::NeededTooMuchMemory => texts.draw_failed_memory(),
            recto_render::Failure::Damaged | recto_render::Failure::Stopped => {
                texts.draw_failed_damaged()
            }
        };
        if area.width < 160.0 || area.height < HEIGHT {
            return None;
        }
        let palette = scene.palette;
        let title = Lettering::shape(texts.draw_failed_title(), Face::STRONG, window);
        let text = Lettering::shape(reason, Face::PLAIN, window);
        let bounds = snapped(
            Rect::new(
                area.x,
                message_top(area, scene.room.height, HEIGHT),
                area.width,
                HEIGHT,
            ),
            window,
        );
        let label = texts.common_retry();
        let width = Pill::width(label, window);
        let pill = Pill::quiet(
            label,
            Rect::new((bounds.width - width) / 2.0, HEIGHT - 32.0, width, 32.0),
        );
        let retry = self.pill(Control::Retry(page), pill, true, window, cx);
        Some(
            place(bounds)
                .id(("page-failure", page))
                .role(Role::Group)
                .aria_label(texts.draw_failed_title())
                .aria_description(reason)
                .child(drawing(move |bounds, window, _| {
                    let middle = bounds.center().x;
                    Stamp {
                        scale: 1.7,
                        width: Some(1.3),
                        ..Stamp::new(Icon::Broken, laid_over(palette.second, palette.paper))
                    }
                    .paint(point(middle, bounds.top() + px(24.0)), window);
                    for (line, y, color) in
                        [(&title, 68.0, palette.ink), (&text, 90.0, palette.second)]
                    {
                        let left = middle - px(line.width() / 2.0);
                        line.paint(left, bounds.top() + px(y), Ink::new(color), window);
                    }
                }))
                .child(retry)
                .into_any_element(),
        )
    }

    pub(super) fn drop_frame(&self, scene: &Scene) -> Option<AnyElement> {
        if self.arriving.is_none() {
            return None;
        }
        let palette = scene.palette;
        let corners = self.casing.corner_radii();
        let whole = Rect::new(0.0, 0.0, scene.room.width, scene.room.height);
        Some(
            place(whole)
                .child(drawing(move |bounds, window, _| {
                    window.paint_quad(
                        fill(bounds, faded(palette.accent, 0.08)).corner_radii(corners),
                    );
                    window.paint_quad(gpui::quad(
                        bounds,
                        corners,
                        gpui::transparent_black(),
                        px(3.0),
                        palette.accent,
                        gpui::BorderStyle::Solid,
                    ));
                }))
                .into_any_element(),
        )
    }
}

fn message_top(page: Rect, window_height: f32, height: f32) -> f32 {
    let (from, to) = (page.y.max(0.0), page.bottom().min(window_height));
    let lowest = (page.bottom() - height - EDGE).max(page.y);
    ((from + to - height) / 2.0).clamp(page.y, lowest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_stays_in_the_visible_part_of_its_page() {
        let page = Rect::new(0.0, 400.0, 600.0, 1000.0);
        assert_eq!(message_top(page, 800.0, 170.0), 515.0);
        let page = Rect::new(0.0, -900.0, 600.0, 1000.0);
        assert_eq!(message_top(page, 800.0, 170.0), -80.0);
    }
}
