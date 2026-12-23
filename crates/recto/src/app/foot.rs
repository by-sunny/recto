use super::Recto;
use super::frame::Scene;
use super::parts::{Surface, Touchable, drawing, glass, place, snapped};
use crate::chrome::{BUTTON, FOOT_HEIGHT, FOOT_MARGIN, Rect, WIDE_GAP, Zone};
use crate::controls::Control;
use crate::glass::Backdrop;
use crate::icons::Icon;
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::unit;
use crate::theme::{Palette, faded, laid_over};
use gpui::{AnyElement, App, Context, SharedString, Window, fill, prelude::*, px};
use std::rc::Rc;

const PADDING_LEFT: f32 = 8.0;
const PADDING_RIGHT: f32 = 4.0;
const NUMBER_PADDING: f32 = 6.0;
const ZOOM_VALUE_WIDTH: f32 = 50.0;
const AWAY_DOWN: f32 = 80.0;
const SINKING: f32 = 10.0;
const FIELD_ROOM: f32 = 14.0;
const NARROWEST_FIELD: f32 = 28.0;
const FIELD_HEIGHT: f32 = 24.0;
const FIELD_RADIUS: f32 = 7.0;
const GROUP_SIGNS: [char; 6] = [',', '.', '\'', ' ', '\u{00A0}', '\u{202F}'];

struct PageNumber {
    before: Lettering,
    number: Lettering,
    after: Lettering,
    field_width: f32,
}

impl PageNumber {
    fn width(&self) -> f32 {
        self.before.width() + self.number.width().max(self.field_width) + self.after.width()
    }
}

pub(super) fn around_number(text: &str, number: usize) -> [String; 3] {
    let digits = number.to_string();
    let end_of_number = |start: usize| {
        let mut found = String::new();
        for (index, character) in text[start..].char_indices() {
            if character.is_ascii_digit() {
                found.push(character);
                if found == digits {
                    let end = start + index + character.len_utf8();
                    let goes_on = text[end..].starts_with(|next: char| next.is_ascii_digit());
                    return (!goes_on).then_some(end);
                }
                if !digits.starts_with(&found) {
                    return None;
                }
            } else if found.is_empty() || !GROUP_SIGNS.contains(&character) {
                return None;
            }
        }
        None
    };
    let mut after_digit = false;
    for (start, character) in text.char_indices() {
        if !after_digit && let Some(end) = end_of_number(start) {
            return [&text[..start], &text[start..end], &text[end..]].map(str::to_owned);
        }
        after_digit = character.is_ascii_digit();
    }
    [String::new(), String::new(), text.to_owned()]
}

impl Recto {
    fn page_number_lettering(&self, window: &Window, cx: &App) -> PageNumber {
        let (page, count) = self
            .current_tab()
            .and_then(super::Tab::reader)
            .map_or((0, 0), |reader| {
                (reader.page() + 1, reader.pages.page_count())
            });
        let text = self.texts.page_position_short(page, count);
        let [before, number, after] = around_number(&text, page);
        let shape = |text: String, face| Lettering::shape(text, face, window);
        let field_width = if self.editing_page {
            let typed = self.page_field.read(cx).text().to_owned();
            (shape(typed, Face::STRONG_NUMBER).width() + FIELD_ROOM).max(NARROWEST_FIELD)
        } else {
            0.0
        };
        PageNumber {
            before: shape(before, Face::NUMBER),
            number: shape(number, Face::STRONG_NUMBER),
            after: shape(after, Face::NUMBER),
            field_width,
        }
    }

    pub(super) fn page_number_width(&self, window: &Window, cx: &App) -> f32 {
        (self.page_number_lettering(window, cx).width() + NUMBER_PADDING * 2.0).ceil()
    }

    pub(super) fn page_number(
        &mut self,
        area: Rect,
        share: f32,
        live: bool,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lettering = self.page_number_lettering(window, cx);
        if self.editing_page && live {
            let field_x = NUMBER_PADDING + lettering.before.width();
            let field = Rect::new(
                field_x,
                (area.height - FIELD_HEIGHT) / 2.0,
                lettering.field_width,
                FIELD_HEIGHT,
            );
            let after_x = field.right();
            return place(area)
                .child(drawing(move |bounds, window, _| {
                    let middle = bounds.center().y;
                    let ink = Ink::new(palette.second);
                    let left = bounds.left() + px(NUMBER_PADDING);
                    lettering.before.paint(left, middle, ink, window);
                    lettering
                        .after
                        .paint(bounds.left() + px(after_x), middle, ink, window);
                }))
                .child(
                    place(field)
                        .child(drawing(move |bounds, window, _| {
                            window.paint_quad(
                                fill(bounds, faded(palette.press, 1.0))
                                    .corner_radii(px(FIELD_RADIUS)),
                            );
                        }))
                        .child(self.page_field.clone()),
                )
                .on_mouse_down_out(cx.listener(|app, _, window, cx| {
                    app.leave_page_field(window, cx);
                }))
                .into_any_element();
        }
        let spoken = self
            .current_tab()
            .and_then(super::Tab::reader)
            .map(|reader| {
                self.texts
                    .page_position(reader.page() + 1, reader.pages.page_count())
            })
            .unwrap_or_default();
        let what = Touchable {
            rect: Rect::new(
                area.x,
                area.y + (area.height - 28.0) / 2.0,
                area.width,
                28.0,
            ),
            radius: 8.0,
            tip: false,
            ..Touchable::round(Control::PageNumber, SharedString::from(spoken), 0.0, 0.0)
        }
        .arriving(share, live)
        .within(if self.is_wide() {
            Zone::Foot
        } else {
            Zone::Top
        });
        self.touchable(
            what,
            move |bounds, _, window, _| {
                let opacity = super::parts::arriving_opacity(share);
                let middle = bounds.center().y;
                let second = Ink::new(palette.second).at(opacity);
                let mut left = bounds.left() + px(NUMBER_PADDING);
                lettering.before.paint(left, middle, second, window);
                left += px(lettering.before.width());
                let ink = Ink::new(palette.ink).at(opacity);
                lettering.number.paint(left, middle, ink, window);
                left += px(lettering.number.width());
                lettering.after.paint(left, middle, second, window);
            },
            window,
            cx,
        )
        .aria_description(self.texts.page_go_to())
        .into_any_element()
    }

    fn leave_page_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing_page = false;
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn foot(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let awake = self.chrome.foot.value();
        let comes = self.chrome.foot.target() > 0.5;
        let is_asleep = awake < 0.01 && !comes;
        if is_asleep || self.is_away(scene) || !self.has_document() {
            self.foot_hovered = false;
            return None;
        }
        let palette = scene.palette;
        let number_width = self.page_number_width(window, cx);
        let width = PADDING_LEFT
            + number_width
            + WIDE_GAP
            + BUTTON * 2.0
            + ZOOM_VALUE_WIDTH
            + PADDING_RIGHT;
        let side = self.chrome.side.value();
        let sinking = if self.still {
            0.0
        } else {
            (1.0 - awake) * SINKING
        };
        let bounds = snapped(
            Rect::new(
                (scene.room.width + side - width) / 2.0,
                scene.room.height - FOOT_MARGIN - FOOT_HEIGHT + sinking + scene.away * AWAY_DOWN,
                width,
                FOOT_HEIGHT,
            ),
            window,
        );
        let ink = laid_over(palette.ink, palette.tint);
        let y = (FOOT_HEIGHT - BUTTON) / 2.0;
        let area = |x: f32, width: f32| Rect::new(x, y, width, BUTTON);
        let live = awake > 0.5;
        let number = self.page_number(
            area(PADDING_LEFT, number_width),
            1.0,
            live || (comes && self.editing_page),
            palette,
            window,
            cx,
        );
        let minus_x = PADDING_LEFT + number_width + WIDE_GAP;
        let value_x = minus_x + BUTTON;
        let plus_x = value_x + ZOOM_VALUE_WIDTH;
        let minus = Touchable::round(Control::ZoomOut, self.texts.view_zoom_out(), minus_x, y)
            .hinted(self.keys("-"))
            .arriving(1.0, live)
            .within(Zone::Foot);
        let minus = self.icon_button(minus, Icon::Minus, 1.0, ink, window, cx);
        let value = self.zoom_value(area(value_x, ZOOM_VALUE_WIDTH), 1.0, palette, window);
        let plus = Touchable::round(Control::ZoomIn, self.texts.view_zoom_in(), plus_x, y)
            .hinted(self.keys("+"))
            .arriving(1.0, live)
            .within(Zone::Foot);
        let plus = self.icon_button(plus, Icon::Plus, 1.0, ink, window, cx);
        let surface =
            Surface::round(FOOT_HEIGHT / 2.0, self.preferences.frost).appearing(unit(awake));
        Some(
            place(bounds)
                .id("foot")
                .opacity(unit(awake))
                .occlude()
                .on_hover(cx.listener(|app, over: &bool, _, cx| {
                    app.foot_hovered = *over;
                    app.stir(cx);
                    cx.notify();
                }))
                .child(glass(&self.panes.foot, surface, backdrop, palette))
                .child(number)
                .child(minus)
                .child(value)
                .child(plus)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_number_in_any_word_order() {
        let split = |text: &str, number| around_number(text, number).join("|");
        assert_eq!(split("3 of 13", 3), "|3| of 13");
        assert_eq!(split("13 / 3", 3), "13 / |3|");
        assert_eq!(split("1,080 of 1,080", 1080), "|1,080| of 1,080");
        assert_eq!(split("1.080 von 20.000", 20000), "1.080 von |20.000|");
        assert_eq!(split("none", 3), "||none");
    }
}
