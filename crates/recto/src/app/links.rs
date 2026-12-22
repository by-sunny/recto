use super::Recto;
use super::frame::Scene;
use super::parts::{Pill, Surface, drawing, glass, place, snapped};
use crate::address::{Address, Kind};
use crate::chrome::Rect;
use crate::controls::Control;
use crate::glass::{Backdrop, denser};
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::unit;
use gpui::{AnyElement, ClipboardItem, Context, Role, SharedString, Window, prelude::*, px};
use std::ops::Range;
use std::rc::Rc;

const NARROWEST: f32 = 340.0;
const PADDING: f32 = 16.0;
const RADIUS: f32 = 18.0;
const LINE_HEIGHT: f32 = 19.0;
const TITLE_HEIGHT: f32 = 22.0;
const SPACE: f32 = 8.0;
const BUTTON_HEIGHT: f32 = 32.0;
const EDGE: f32 = 12.0;
const AWAY_FROM_LINK: f32 = 8.0;
const LOWEST_TOP: f32 = 68.0;
const EXTRA_FROST: f32 = 0.6;

#[derive(Debug, Clone)]
pub(super) struct LinkCard {
    address: Address,
    anchor: Rect,
}

struct Line {
    pieces: Vec<(Lettering, bool)>,
}

impl Line {
    fn width(&self) -> f32 {
        self.pieces.iter().map(|(piece, _)| piece.width()).sum()
    }
}

impl Recto {
    pub fn show_address(&mut self, address: &str, cx: &mut Context<Self>) {
        self.link_anchor = Rect::new(560.0, 300.0, 120.0, 18.0);
        self.show_link(address, cx);
    }

    pub(super) fn show_link(&mut self, address: &str, cx: &mut Context<Self>) {
        self.link = Some(LinkCard {
            address: Address::read(address),
            anchor: self.link_anchor,
        });
        self.link_open = true;
        cx.notify();
    }

    pub fn shown_address(&self) -> Option<&str> {
        let link = self.link.as_ref().filter(|_| self.link_open)?;
        Some(&link.address.shown)
    }

    pub(super) fn close_link(&mut self, cx: &mut Context<Self>) -> bool {
        let was_open = std::mem::take(&mut self.link_open);
        if was_open {
            cx.notify();
        }
        was_open
    }

    pub(super) fn open_shown_link(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.link.as_ref().and_then(|link| link.address.url()) {
            cx.open_url(url);
        }
        self.close_link(cx);
    }

    pub(super) fn copy_shown_link(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = &self.link {
            let text = link.address.url().unwrap_or(&link.address.shown).to_owned();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        self.close_link(cx);
    }

    fn wrapped(text: &str, strong: &Range<usize>, room: f32, window: &Window) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut start = 0;
        while start < text.len() {
            let shape = |end: usize| {
                let part = |from: usize, to: usize, is_strong: bool| {
                    let (from, to) = (from.clamp(start, end), to.clamp(start, end));
                    let face = if is_strong { Face::STRONG } else { Face::PLAIN };
                    (from < to).then(|| {
                        let letters = Lettering::shape(text[from..to].to_owned(), face, window);
                        (letters, is_strong)
                    })
                };
                Line {
                    pieces: [
                        part(start, strong.start, false),
                        part(strong.start, strong.end, true),
                        part(strong.end, end, false),
                    ]
                    .into_iter()
                    .flatten()
                    .collect(),
                }
            };
            let ends: Vec<usize> = text[start..]
                .char_indices()
                .skip(1)
                .map(|(index, _)| start + index)
                .chain([text.len()])
                .collect();
            let fitting = ends.partition_point(|end| shape(*end).width() <= room);
            let end = ends[fitting.max(1) - 1];
            lines.push(shape(end));
            start = end;
        }
        lines
    }

    pub(super) fn paragraph(text: &str, room: f32, window: &Window) -> Vec<Lettering> {
        Self::paragraph_in(text, room, Face::PLAIN, window)
    }

    pub(super) fn paragraph_in(
        text: &str,
        room: f32,
        face: Face,
        window: &Window,
    ) -> Vec<Lettering> {
        Self::lines_in(text, room, face, window)
            .into_iter()
            .map(|line| Lettering::shape(line, face, window))
            .collect()
    }

    pub(super) fn lines_in(text: &str, room: f32, face: Face, window: &Window) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            let longer = lines
                .last()
                .map(|line| format!("{line} {word}"))
                .filter(|line| Lettering::shape(line.clone(), face, window).width() <= room);
            match (longer, lines.last_mut()) {
                (Some(longer), Some(last)) => *last = longer,
                _ => lines.push(word.to_owned()),
            }
        }
        lines
    }

    pub(super) fn link_card(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let share = self.chrome.card.value();
        if share < 0.02 {
            return None;
        }
        let link = self.link.clone()?;
        let palette = scene.palette;
        let texts = self.texts;
        let live = self.link_open;
        let (title, hint, open) = match link.address.kind {
            Kind::Web => (
                texts.link_title(),
                texts.link_hint(),
                Some(texts.link_open()),
            ),
            Kind::Mail => (
                texts.link_mail_title(),
                texts.link_hint(),
                Some(texts.link_mail_open()),
            ),
            Kind::Blocked => (texts.link_blocked(), "", None),
        };
        let copy = texts.link_copy();
        let copy_width = Pill::width(copy, window);
        let open_width = open.map_or(0.0, |open| Pill::width(open, window) + SPACE);
        let width = (copy_width + open_width + PADDING * 2.0).max(NARROWEST);
        let room = width - PADDING * 2.0;
        let heading = if open.is_some() {
            vec![Lettering::shape(title, Face::STRONG, window)]
        } else {
            Self::paragraph(title, room, window)
        };
        let lines = Self::wrapped(&link.address.shown, &link.address.strong, room, window);
        let hint = Self::paragraph(hint, room, window);
        let text_height = heading.len() as f32 * TITLE_HEIGHT
            + SPACE
            + lines.len() as f32 * LINE_HEIGHT
            + if hint.is_empty() {
                0.0
            } else {
                SPACE + hint.len() as f32 * LINE_HEIGHT
            };
        let height = PADDING * 2.0 + text_height + SPACE * 1.5 + BUTTON_HEIGHT;
        let anchor = link.anchor;
        let left = (anchor.x + anchor.width / 2.0 - width / 2.0)
            .clamp(EDGE, (scene.room.width - width - EDGE).max(EDGE));
        let fits_below = anchor.bottom() + AWAY_FROM_LINK + height + EDGE < scene.room.height;
        let top = if fits_below {
            anchor.bottom() + AWAY_FROM_LINK
        } else {
            (anchor.y - AWAY_FROM_LINK - height).max(LOWEST_TOP)
        };
        let direction = if fits_below { -6.0 } else { 6.0 };
        let drift = if self.still {
            0.0
        } else {
            (1.0 - share) * direction
        };
        let bounds = snapped(Rect::new(left, top + drift, width, height), window);

        let y = height - PADDING - BUTTON_HEIGHT;
        let mut buttons = Vec::new();
        let mut right = width - PADDING;
        if let Some(open) = open {
            let width = Pill::width(open, window);
            right -= width;
            let pill = Pill::main(open, Rect::new(right, y, width, BUTTON_HEIGHT));
            buttons.push(self.pill(Control::OpenLink, pill, live, window, cx));
            right -= SPACE;
        }
        let pill = Pill::quiet(
            copy,
            Rect::new(right - copy_width, y, copy_width, BUTTON_HEIGHT),
        );
        buttons.push(self.pill(Control::CopyLink, pill, live, window, cx));

        let opacity = unit(share * 1.4);
        let surface =
            Surface::round(RADIUS, denser(self.preferences.frost, EXTRA_FROST)).appearing(opacity);
        let spoken = SharedString::from(link.address.shown.clone());
        let mut card = place(bounds)
            .id("link-card")
            .opacity(opacity)
            .occlude()
            .child(glass(&self.panes.card, surface, backdrop, palette))
            .child(drawing(move |bounds, window, _| {
                let left = bounds.left() + px(PADDING);
                let mut top = bounds.top() + px(PADDING);
                for line in &heading {
                    line.paint(
                        left,
                        top + px(TITLE_HEIGHT / 2.0),
                        Ink::new(palette.ink),
                        window,
                    );
                    top += px(TITLE_HEIGHT);
                }
                top += px(SPACE);
                for line in &lines {
                    let mut x = left;
                    for (piece, is_strong) in &line.pieces {
                        let color = if *is_strong {
                            palette.ink
                        } else {
                            palette.second
                        };
                        piece.paint(x, top + px(LINE_HEIGHT / 2.0), Ink::new(color), window);
                        x += px(piece.width());
                    }
                    top += px(LINE_HEIGHT);
                }
                top += px(SPACE);
                for line in &hint {
                    line.paint(
                        left,
                        top + px(LINE_HEIGHT / 2.0),
                        Ink::new(palette.second),
                        window,
                    );
                    top += px(LINE_HEIGHT);
                }
            }))
            .children(buttons);
        if live {
            card = card
                .role(Role::AlertDialog)
                .aria_label(title)
                .aria_description(spoken)
                .on_mouse_down_out(cx.listener(|app, _, _, cx| {
                    app.close_link(cx);
                }));
        }
        Some(card.into_any_element())
    }
}
