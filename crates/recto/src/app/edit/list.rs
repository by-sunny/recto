use super::bar::icon_of_line;
use crate::app::parts::{Touchable, drawing, place};
use crate::app::{Recto, SideView, Tab};
use crate::chrome::{Rect, SIDE_WIDTH, Zone};
use crate::controls::Control;
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::markup::beads::EditControl;
use crate::markup::inks::{Inkwell, on_page, plain};
use crate::scroller::Scroller;
use crate::theme::{Palette, blend, faded};
use gpui::{AnyElement, Context, Rgba, Role, SharedString, Window, fill, point, prelude::*, px};
use recto_document::PagePoint;
use recto_edit::{Annotation, AnnotationContent, AnnotationId, Quad};
use recto_text::{LineBreaks, TextLayer};
use std::collections::{HashMap, HashSet};

const TALL_ROW: f32 = 52.0;
const SHORT_ROW: f32 = 34.0;
const LETTERS_PER_LINE: usize = 19;
const LETTER_SHARE: f32 = 0.42;
const MARGIN: f32 = 8.0;
const ICON_LEFT: f32 = 17.0;
const TEXT_LEFT: f32 = 36.0;
const NUMBER_RIGHT: f32 = 8.0;
const BESIDE_NUMBER: f32 = 6.0;
const FADING_ROOM: f32 = 6.0;
const NUMBER_ROOM: f32 = 26.0;
const LINE: f32 = 18.0;
const RADIUS: f32 = 9.0;
const LONGEST_EXCERPT: usize = 160;
const LONGEST_COMMENT: usize = 300;

#[derive(Default)]
pub(crate) struct ListView {
    pub scroller: Scroller,
    rows: Vec<Row>,
    revision: Option<(crate::app::TabId, u64)>,
    excerpts: HashMap<AnnotationId, String>,
    asked: HashSet<AnnotationId>,
}

#[derive(Debug, Clone)]
struct Row {
    id: AnnotationId,
    page: usize,
    starts_page: bool,
    top: f32,
    height: f32,
}

fn needs_two_lines(annotation: &Annotation) -> bool {
    let is_long = |text: &str| text.trim().chars().count() > LETTERS_PER_LINE;
    match &annotation.content {
        AnnotationContent::Note { .. } => is_long(&annotation.comment),
        AnnotationContent::Text(text) => is_long(&text.text),
        AnnotationContent::Markup { quads, .. } => {
            let letters: f32 = quads
                .iter()
                .filter_map(Quad::bounds)
                .map(|area| area.width() / (area.height() * LETTER_SHARE).max(0.1))
                .sum();
            !annotation.comment.is_empty() || letters > LETTERS_PER_LINE as f32
        }
        _ => !annotation.comment.is_empty(),
    }
}

fn excerpt_of(layer: &TextLayer, quads: &[Quad]) -> String {
    let mut parts = Vec::new();
    let mut length = 0;
    for quad in quads {
        let between = |a: PagePoint, b: PagePoint, share: f32| PagePoint {
            x: a.x + (b.x - a.x) * share,
            y: a.y + (b.y - a.y) * share,
        };
        let start = between(quad.top_left, quad.bottom_left, 0.5);
        let end = between(quad.top_right, quad.bottom_right, 0.5);
        let from = layer.position_near(between(start, end, 0.002));
        let to = layer.position_near(between(start, end, 0.998));
        let text = layer.text_in(from.min(to)..from.max(to), LineBreaks::JoinParagraphs);
        let text = text.trim();
        if !text.is_empty() {
            length += text.chars().count();
            parts.push(text.to_owned());
        }
        if length > LONGEST_EXCERPT {
            break;
        }
    }
    parts
        .join(" ")
        .replace(['\n', '\t'], " ")
        .chars()
        .take(LONGEST_EXCERPT)
        .collect()
}

fn first_letters(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(LONGEST_COMMENT)
        .collect()
}

impl Recto {
    pub fn names_of_annotations(&self) -> Vec<&'static str> {
        let edits = self.edits();
        edits
            .into_iter()
            .flat_map(|edits| edits.catalogue.all())
            .map(|annotation| self.name_of_annotation(annotation))
            .collect()
    }

    pub fn listed_annotations(&self) -> usize {
        self.desk.list.rows.len()
    }

    pub(in crate::app) fn has_annotations(&self) -> bool {
        self.edits()
            .is_some_and(|edits| !edits.catalogue.is_empty())
    }

    pub(super) fn icon_of_annotation(&self, annotation: &Annotation) -> Icon {
        match &annotation.content {
            _ if annotation.is_signature => Icon::Signature,
            AnnotationContent::Markup { style, .. } => icon_of_line(*style),
            AnnotationContent::Note { .. } => Icon::Note,
            AnnotationContent::Ink { .. } => Icon::Draw,
            AnnotationContent::Text(_) => Icon::Text,
            AnnotationContent::Picture { .. } => Icon::Signature,
            AnnotationContent::Unsupported { .. } => Icon::Markup,
        }
    }

    pub(super) fn name_of_annotation(&self, annotation: &Annotation) -> &'static str {
        use recto_edit::MarkupStyle;
        let texts = self.texts;
        match &annotation.content {
            _ if annotation.is_signature => texts.list_signature(),
            AnnotationContent::Markup { style, .. } => match style {
                MarkupStyle::Highlight => texts.list_highlight(),
                MarkupStyle::Underline => texts.list_underline(),
                MarkupStyle::StrikeOut => texts.list_strike_out(),
                MarkupStyle::Squiggly => texts.list_squiggly(),
            },
            AnnotationContent::Note { .. } => texts.list_note(),
            AnnotationContent::Ink { .. } => texts.list_drawing(),
            AnnotationContent::Text(_) => texts.list_text(),
            AnnotationContent::Picture { .. } => texts.list_picture(),
            AnnotationContent::Unsupported { .. } => texts.list_other(),
        }
    }

    pub(in crate::app) fn settle_list(&mut self, padding: f32, height: f32) {
        let now = self
            .current
            .zip(self.edits())
            .map(|(tab, edits)| (tab, edits.revision() + u64::from(edits.is_ready())));
        if self.desk.list.revision != now {
            let is_other_tab =
                self.desk.list.revision.map(|(tab, _)| tab) != now.map(|(tab, _)| tab);
            let mut last_page = None;
            let mut bottom = 0.0;
            let rows = self
                .edits()
                .map(|edits| {
                    edits
                        .catalogue
                        .all()
                        .map(|annotation| {
                            let page = annotation.page;
                            let height = if needs_two_lines(annotation) {
                                TALL_ROW
                            } else {
                                SHORT_ROW
                            };
                            let top = bottom;
                            bottom += height;
                            Row {
                                id: annotation.id,
                                page,
                                starts_page: last_page.replace(page) != Some(page),
                                top,
                                height,
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            let list = &mut self.desk.list;
            list.rows = rows;
            list.revision = now;
            list.asked.clear();
            if is_other_tab {
                list.excerpts.clear();
                list.scroller.jump_to(0.0);
            }
        }
        let bottom = self.desk.list.rows.last();
        let whole = padding + bottom.map_or(0.0, |row| row.top + row.height) + 20.0;
        self.desk
            .list
            .scroller
            .measure(f64::from(whole), f64::from(height));
    }

    pub(in crate::app) fn forget_excerpts_on(&mut self, page: usize) {
        let list = &mut self.desk.list;
        let outdated = list.rows.iter().filter(|row| row.page == page);
        for row in outdated {
            list.asked.remove(&row.id);
        }
    }

    fn read_excerpts(&mut self, ids: &[AnnotationId], cx: &mut Context<Self>) {
        let Some(tab) = self.current else {
            return;
        };
        let wanted: Vec<_> = ids
            .iter()
            .filter(|id| !self.desk.list.asked.contains(id))
            .filter_map(|id| {
                let annotation = self
                    .edits()?
                    .catalogue
                    .all()
                    .find(|annotation| annotation.id == *id)?;
                let AnnotationContent::Markup { quads, .. } = &annotation.content else {
                    return None;
                };
                Some((*id, annotation.page, quads.clone()))
            })
            .collect();
        let Some(layers) = self
            .current_tab()
            .and_then(Tab::reader)
            .map(|reader| reader.texts.clone())
            .filter(|_| !wanted.is_empty())
        else {
            return;
        };
        self.desk
            .list
            .asked
            .extend(wanted.iter().map(|(id, _, _)| *id));
        let reading = cx.background_executor().spawn(async move {
            wanted
                .into_iter()
                .filter_map(|(id, page, quads)| Some((id, excerpt_of(&*layers.get(page)?, &quads))))
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |app, cx| {
            let excerpts = reading.await;
            let _ = app.update(cx, |app, cx| {
                if app.current == Some(tab) {
                    app.desk.list.excerpts.extend(excerpts);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn show_listed(
        &mut self,
        id: AnnotationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = self
            .edits()
            .and_then(|edits| edits.session().annotation(id));
        let Some(annotation) = found else {
            return;
        };
        self.finish_writing(window, cx);
        self.focus.focus(window, cx);
        self.pick(id, cx);
        if let Some(area) = annotation.content.area() {
            self.reveal(annotation.page, area, cx);
        }
        if matches!(annotation.content, AnnotationContent::Note { .. }) {
            self.open_picked(window, cx);
        }
    }

    pub(in crate::app) fn annotation_list(
        &mut self,
        side: Rect,
        shift: f32,
        padding: f32,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let position = self.desk.list.scroller.position() as f32;
        let count = self.desk.list.rows.len();
        let rows = &self.desk.list.rows;
        let first = rows.partition_point(|row| row.top + row.height < position - padding);
        let last = rows.partition_point(|row| row.top < position + side.height - padding);
        let visible: Vec<Row> = self
            .desk
            .list
            .rows
            .get(first.min(last)..last)
            .unwrap_or_default()
            .to_vec();
        let ids: Vec<AnnotationId> = visible.iter().map(|row| row.id).collect();
        self.read_excerpts(&ids, cx);
        let mut elements = Vec::new();
        for row in visible {
            let annotation = self.edits().and_then(|edits| {
                edits
                    .catalogue
                    .on_page(row.page)
                    .iter()
                    .find(|annotation| annotation.id == row.id)
                    .cloned()
            });
            if let Some(annotation) = annotation {
                let top = padding + row.top - position;
                elements.push(self.list_row(&row, &annotation, top, palette, window, cx));
            }
        }
        let empty = (count == 0).then(|| self.empty_list(side.height, palette, window));
        place(Rect::new(shift, 0.0, SIDE_WIDTH, side.height))
            .id("annotations")
            .role(Role::List)
            .aria_label(self.texts.sidebar_annotations())
            .children(elements)
            .children(empty)
            .into_any_element()
    }

    fn empty_list(&self, height: f32, palette: Palette, window: &Window) -> AnyElement {
        let room = SIDE_WIDTH - 40.0;
        let title = Self::paragraph_in(self.texts.list_empty(), room, Face::STRONG, window);
        let text = Self::paragraph(self.texts.list_empty_hint(), room, window);
        place(Rect::new(0.0, height * 0.3, SIDE_WIDTH, 120.0))
            .child(drawing(move |bounds, window, _| {
                let mut middle = bounds.top() + px(LINE / 2.0);
                for (lines, color) in [(&title, palette.ink), (&text, palette.second)] {
                    for line in lines {
                        let left = bounds.center().x - px(line.width() / 2.0);
                        line.paint(left, middle, Ink::new(color), window);
                        middle += px(LINE);
                    }
                    middle += px(4.0);
                }
            }))
            .into_any_element()
    }

    fn list_row(
        &mut self,
        row: &Row,
        annotation: &Annotation,
        top: f32,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_picked = self
            .desk
            .picked
            .as_ref()
            .is_some_and(|picked| picked.id == row.id);
        let name = self.name_of_annotation(annotation);
        let comment = first_letters(&annotation.comment);
        let main = match &annotation.content {
            AnnotationContent::Markup { .. } => self
                .desk
                .list
                .excerpts
                .get(&row.id)
                .cloned()
                .unwrap_or_default(),
            AnnotationContent::Text(text) => first_letters(&text.text),
            AnnotationContent::Note { .. } => comment.clone(),
            _ => String::new(),
        };
        let is_note = matches!(annotation.content, AnnotationContent::Note { .. });
        let main = if main.is_empty() {
            name.to_owned()
        } else {
            main
        };
        let has_comment = !comment.is_empty() && !is_note;
        let number = row.starts_page.then(|| {
            Lettering::shape((row.page + 1).to_string(), Face::NUMBER.sized(12.0), window)
        });
        let room = room_beside(number.as_ref().map_or(0.0, Lettering::width));
        let most = if has_comment || row.height < TALL_ROW {
            1
        } else {
            2
        };
        let mut texts = Self::lines_in(&main, room, Face::PLAIN, window);
        let goes_on = texts.len() > most;
        texts.truncate(most);
        if goes_on && let Some(last) = texts.last_mut() {
            last.push('…');
        }
        let mut lines: Vec<(Lettering, Rgba)> = texts
            .into_iter()
            .map(|line| (Lettering::shape(line, Face::PLAIN, window), palette.ink))
            .collect();
        if has_comment {
            let text = Lettering::shape(comment.clone(), Face::PLAIN, window);
            lines.push((text, palette.second));
        }
        let ground = palette.side;
        let color = match Inkwell::of_content(&annotation.content) {
            Inkwell::Marker => blend(plain(annotation.color), palette.ink, 0.35),
            Inkwell::Pen => {
                let own = on_page(annotation.color, ground.g < 0.5);
                readable(own, ground, palette.ink)
            }
        };
        let color = Rgba { a: 1.0, ..color };
        let icon = self.icon_of_annotation(annotation);
        let spoken = [main.as_str(), comment.as_str()]
            .into_iter()
            .filter(|text| !text.is_empty() && *text != name)
            .collect::<Vec<_>>()
            .join(". ");
        let label = format!("{name}, {}: {spoken}", self.texts.page_label(row.page + 1));
        let what = Touchable {
            role: Role::ListItem,
            rect: Rect::new(MARGIN, top, SIDE_WIDTH - MARGIN * 2.0, row.height - 2.0),
            radius: RADIUS,
            glow: !is_picked,
            tip: false,
            contained: true,
            zone: Zone::Side,
            ..Touchable::round(
                Control::Edit(EditControl::Annotation(row.id)),
                SharedString::from(label),
                0.0,
                0.0,
            )
        };
        self.touchable(
            what,
            move |bounds, _, window, _| {
                if is_picked {
                    window.paint_quad(
                        fill(bounds, faded(palette.press, 0.8)).corner_radii(px(RADIUS)),
                    );
                }
                let block = lines.len() as f32 * LINE;
                let mut middle = bounds.center().y - px(block / 2.0) + px(LINE / 2.0);
                Stamp {
                    scale: 0.86,
                    ink: color,
                    ..Stamp::new(icon, color)
                }
                .paint(point(bounds.left() + px(ICON_LEFT), middle), window);
                for (index, (line, color)) in lines.iter().enumerate() {
                    let mut ink = Ink::new(*color);
                    if line.width() > room + FADING_ROOM {
                        ink = ink.fading(room + FADING_ROOM, 20.0);
                    }
                    line.paint(bounds.left() + px(TEXT_LEFT), middle, ink, window);
                    if index == 0
                        && let Some(number) = &number
                    {
                        let left = bounds.right() - px(NUMBER_RIGHT + number.width());
                        number.paint(left, middle, Ink::new(palette.second), window);
                    }
                    middle += px(LINE);
                }
            },
            window,
            cx,
        )
        .aria_selected(is_picked)
        .into_any_element()
    }

    pub(in crate::app) fn show_annotations(&mut self, cx: &mut Context<Self>) {
        self.show_side(SideView::Annotations, cx);
    }
}

fn room_beside(number: f32) -> f32 {
    let whole = SIDE_WIDTH - MARGIN * 2.0 - TEXT_LEFT - NUMBER_RIGHT;
    let usual = SIDE_WIDTH - MARGIN - TEXT_LEFT - NUMBER_ROOM;
    usual.min(whole - number - BESIDE_NUMBER - FADING_ROOM)
}

fn readable(color: Rgba, ground: Rgba, ink: Rgba) -> Rgba {
    let light = |color: Rgba| color.r * 0.3 + color.g * 0.59 + color.b * 0.11;
    if (light(color) - light(ground)).abs() < 0.25 {
        blend(color, Rgba { a: 1.0, ..ink }, 0.6)
    } else {
        color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_ends_before_the_number_of_the_page() {
        for number in [0.0, 7.0, 14.0, 21.0, 28.0, 35.0] {
            let text_ends = TEXT_LEFT + room_beside(number) + FADING_ROOM;
            let number_begins = SIDE_WIDTH - MARGIN * 2.0 - NUMBER_RIGHT - number;
            assert!(
                text_ends + BESIDE_NUMBER <= number_begins + 0.01,
                "{number}"
            );
            assert!(room_beside(number) > 90.0, "{number}");
        }
    }
}
