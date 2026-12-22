use super::card::List;
use super::rows::{Easel, INSET, LISTED, Listed, ROW};
use super::view::{RULE, paint_thumb, roll};
use crate::app::Recto;
use crate::app::parts::{Touchable, drawing, place};
use crate::chrome::Rect;
use crate::controls::Control;
use crate::icons::Icon;
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::{Spring, unit};
use crate::printing::PrintControl;
use crate::theme::{faded, laid_over};
use gpui::{
    AnyElement, Bounds, Context, Role, SharedString, Window, fill, point, prelude::*, px, size,
};
use recto_i18n::Texts;
use recto_print::{Paper, Printer};

const HEADER: f32 = 38.0;
const BACK: f32 = 28.0;

pub(super) fn name_of_paper(paper: &Paper, texts: Texts) -> SharedString {
    let size =
        texts.info_page_dimensions(paper.width.round() as usize, paper.height.round() as usize);
    let name = paper.name.clone().unwrap_or(size);
    if paper.borderless {
        format!("{name}, {}", texts.print_borderless()).into()
    } else {
        name.into()
    }
}

fn hint_of_paper(paper: &Paper, texts: Texts) -> SharedString {
    if paper.name.is_none() {
        return SharedString::default();
    }
    let edges = (paper.width.round() as usize, paper.height.round() as usize);
    texts.info_page_dimensions(edges.0, edges.1).into()
}

impl Recto {
    pub(super) fn print_list(
        &mut self,
        height: f32,
        easel: Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let texts = self.texts;
        let view = (height - HEADER).max(ROW);
        let Some(card) = self.printing.card.as_mut() else {
            return gpui::Empty.into_any_element();
        };
        let (title, entries, loaded, ending) = match card.list {
            List::Printers => {
                let chosen = card.choices.chosen();
                let entries: Vec<_> = card
                    .choices
                    .printers()
                    .iter()
                    .enumerate()
                    .map(|(index, printer)| {
                        let share = card.arrivals.get(&printer.id).map_or(1.0, Spring::value);
                        (entry_of_printer(index, printer, chosen), share)
                    })
                    .collect();
                let ending = if entries.is_empty() && !card.is_searching() {
                    Some((texts.print_no_printer(), 1.0))
                } else {
                    Some((texts.print_searching(), card.searching.value()))
                };
                (texts.print_printer(), entries, 0, ending)
            }
            List::Papers => {
                let (order, loaded) = card.choices.papers_by_use();
                let chosen = card.choices.paper().id;
                let papers = card.choices.papers();
                let entries: Vec<_> = order
                    .iter()
                    .enumerate()
                    .map(|(index, paper)| {
                        let paper = &papers[*paper];
                        let entry = Listed {
                            index,
                            label: name_of_paper(paper, texts),
                            hint: hint_of_paper(paper, texts),
                            is_chosen: paper.id == chosen,
                        };
                        (entry, 1.0)
                    })
                    .collect();
                let has_others = loaded < entries.len();
                (
                    texts.print_paper(),
                    entries,
                    if has_others { loaded } else { 0 },
                    None,
                )
            }
        };
        let rule = if loaded > 0 { RULE } else { 0.0 };
        let ending_height = if ending.is_some() { LISTED } else { 0.0 };
        let content = entries.len() as f32 * LISTED + rule + ending_height;
        card.list_scroller
            .measure(f64::from(content), f64::from(view));
        if let Some(index) = card.reveals.take() {
            let below = if loaded > 0 && index >= loaded {
                rule
            } else {
                0.0
            };
            let from = f64::from(index as f32 * LISTED + below);
            let to = from + f64::from(LISTED);
            if !card.list_scroller.shows(from, to) {
                card.list_scroller
                    .jump_to((from + to - f64::from(view)) / 2.0);
            }
        }
        let scrolled = card.list_scroller.position() as f32;
        let focused = self.controls.focused(window);
        let palette = easel.palette;
        let mut rows = Vec::new();
        for (entry, share) in entries {
            let below_rule = loaded > 0 && entry.index >= loaded;
            let y = entry.index as f32 * LISTED + if below_rule { rule } else { 0.0 } - scrolled;
            let is_focused = focused == Some(Control::Print(PrintControl::Listed(entry.index)));
            if (y + LISTED < 0.0 || y > view) && !is_focused {
                continue;
            }
            let row = self.listed_row(entry, easel, window, cx);
            rows.push(
                place(Rect::new(0.0, y, easel.width, LISTED))
                    .opacity(share)
                    .child(row)
                    .into_any_element(),
            );
        }
        if let Some((text, share)) = ending {
            let spoken = if share > 0.0 { text } else { "" };
            let text = Lettering::shape(text, Face::PLAIN, window);
            let y = content - LISTED - scrolled;
            rows.push(
                place(Rect::new(0.0, y, easel.width, LISTED))
                    .id("print-search")
                    .role(Role::Status)
                    .aria_label(spoken)
                    .opacity(share)
                    .child(drawing(move |bounds, window, _| {
                        let left = bounds.left() + px(INSET + 22.0);
                        text.paint(left, bounds.center().y, Ink::new(palette.second), window);
                    }))
                    .into_any_element(),
            );
        }
        let mut area = place(Rect::new(0.0, HEADER, easel.width, view))
            .id("print-list")
            .role(Role::Menu)
            .aria_label(title)
            .overflow_hidden()
            .children(rows)
            .child(drawing(move |bounds, window, _| {
                if loaded > 0 {
                    let hairline = px(1.0 / window.scale_factor());
                    let y = loaded as f32 * LISTED + RULE / 2.0 - scrolled;
                    let line = Bounds {
                        origin: bounds.origin + point(px(INSET), px(y)),
                        size: size(bounds.size.width - px(INSET * 2.0), hairline),
                    };
                    window.paint_quad(fill(line, faded(palette.line, 0.8)));
                }
                paint_thumb(bounds, (content, scrolled), &palette, window);
            }));
        if easel.live {
            area = area.on_scroll(cx.listener(|app, event: &gpui::ScrollEvent, _, cx| {
                let now = cx.background_executor().now();
                if let Some(card) = &mut app.printing.card {
                    roll(&mut card.list_scroller, event.delta, now);
                    cx.notify();
                }
            }));
        }
        let header = self.list_header(title, scrolled, easel, window, cx);
        place(Rect::new(0.0, 0.0, easel.width, height))
            .child(area)
            .child(header)
            .into_any_element()
    }

    fn list_header(
        &mut self,
        title: &'static str,
        scrolled: f32,
        easel: Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = easel.palette;
        let text = Lettering::shape(title, Face::STRONG, window);
        let line = unit(scrolled / 12.0);
        let what = Touchable {
            rect: Rect::new(4.0, (HEADER - BACK) / 2.0, BACK, BACK),
            radius: BACK / 2.0,
            tip: false,
            ..Touchable::round(
                Control::Print(PrintControl::Back),
                self.texts.common_back(),
                0.0,
                0.0,
            )
        }
        .arriving(1.0, easel.live);
        let ink = laid_over(palette.ink, palette.tint);
        let back = self.icon_button(what, Icon::Back, 1.0, ink, window, cx);
        place(Rect::new(0.0, 0.0, easel.width, HEADER))
            .child(drawing(move |bounds, window, _| {
                let left = bounds.center().x - px(text.width() / 2.0);
                text.paint(left, bounds.center().y, Ink::new(palette.ink), window);
                let hairline = px(1.0 / window.scale_factor());
                let edge = Bounds {
                    origin: point(bounds.left() + px(INSET), bounds.bottom() - hairline),
                    size: size(bounds.size.width - px(INSET * 2.0), hairline),
                };
                window.paint_quad(fill(edge, faded(palette.line, line)));
            }))
            .child(back)
            .into_any_element()
    }

    pub(super) fn reveal_listed(&mut self, control: PrintControl) {
        let Some(card) = self.printing.card.as_mut() else {
            return;
        };
        let PrintControl::Listed(index) = control else {
            return;
        };
        let loaded = match card.list {
            List::Papers => card.choices.papers_by_use().1,
            List::Printers => 0,
        };
        let below = if loaded > 0 && index >= loaded {
            RULE
        } else {
            0.0
        };
        let from = f64::from(index as f32 * LISTED + below);
        let to = from + f64::from(LISTED);
        if !card.list_scroller.shows(from, to) {
            let goal = if from < card.list_scroller.goal() {
                from
            } else {
                to - card.list_scroller.view()
            };
            card.list_scroller.roll_to(goal);
        }
    }
}

fn entry_of_printer(index: usize, printer: &Printer, chosen: Option<usize>) -> Listed {
    Listed {
        index,
        label: printer.name.clone().into(),
        hint: printer.location.clone().unwrap_or_default().into(),
        is_chosen: chosen == Some(index),
    }
}
