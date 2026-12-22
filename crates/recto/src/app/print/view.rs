use super::card::{Card, List, Row, SHEET_ROOM, position_of};
use super::rows::{
    BETWEEN, Easel, INSET, LISTED, Leading, Listed, ROW, Segments, Stepper, segments_width,
};
use super::text_of;
use crate::app::Recto;
use crate::app::frame::Scene;
use crate::app::parts::{Pill, Surface, Touchable, drawing, glass, place, snapped};
use crate::chrome::Rect;
use crate::controls::Control;
use crate::glass::{Backdrop, denser};
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::unit;
use crate::printing::PrintControl;
use crate::printing::sheets::ShownPaper;
use crate::session::Picture;
use crate::theme::{Palette, faded, laid_over};
use gpui::{
    AnyElement, Bounds, BoxShadow, ContentMask, Context, Corners, Pixels, Role, ScrollDelta,
    SharedString, Window, fill, point, prelude::*, px, size,
};
use recto_i18n::Texts;
use recto_print::{Paper, Printer};
use std::rc::Rc;
use std::time::Instant;

const PADDING: f32 = 20.0;
const FORM_PADDING: f32 = 8.0;
const RADIUS: f32 = 20.0;
const FROST: f32 = 0.8;
const DIM: f32 = 0.12;
const EDGE: f32 = 12.0;
const GROUND_WIDTH: f32 = 216.0;
const GROUND_RADIUS: f32 = 12.0;
const LABEL: f32 = 38.0;
const LEAST_SHEETS: f32 = 80.0;
const GROUND_LEAST: f32 = SHEET_ROOM.1 + 16.0 + LABEL;
const COLUMN_GAP: f32 = 10.0;
const NARROWEST_FORM: f32 = 348.0;
const WIDEST_FORM: f32 = 440.0;
const ABOVE_FOOTER: f32 = 16.0;
const BUTTON: f32 = 34.0;
const BETWEEN_BUTTONS: f32 = 8.0;
const LINE: f32 = 18.0;
const SMALL: Face = Face::PLAIN.sized(12.0);
const HEADER: f32 = 38.0;
const BACK: f32 = 28.0;
const LEAF: f32 = 28.0;
const RULE: f32 = 11.0;
const RANGE_WIDTH: f32 = 214.0;
const COPIES_WIDTH: f32 = 46.0;
const PERCENT_WIDTH: f32 = 60.0;
const SHIFT: f32 = 18.0;
const GONE_AT: f32 = 0.5;
const SHOWS_FROM: f32 = 0.34;
const WHEEL_LINE: f32 = 40.0;
const THUMB_WIDTH: f32 = 4.0;
const THUMB_SHORTEST: f32 = 30.0;

struct Plan {
    bounds: Rect,
    ground: Rect,
    form: Rect,
    content: f32,
    hints: Vec<Lettering>,
    hints_at: (f32, f32),
    buttons_at: f32,
    is_wide: bool,
}

fn name_of_paper(paper: &Paper, texts: Texts) -> SharedString {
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

fn page_texts(texts: Texts) -> [(&'static str, &'static str, PrintControl); 3] {
    [
        (
            texts.print_pages_all(),
            texts.print_all_pages(),
            PrintControl::Pages(0),
        ),
        (
            texts.print_pages_current(),
            texts.print_current_page(),
            PrintControl::Pages(1),
        ),
        (
            texts.print_pages_range(),
            texts.print_range(),
            PrintControl::Pages(2),
        ),
    ]
}

fn orientation_texts(texts: Texts) -> [(&'static str, &'static str, PrintControl); 3] {
    [
        texts.print_automatic(),
        texts.print_portrait(),
        texts.print_landscape(),
    ]
    .map(|name| (name, name))
    .into_iter()
    .enumerate()
    .map(|(index, (name, spoken))| (name, spoken, PrintControl::Orientation(index)))
    .collect::<Vec<_>>()
    .try_into()
    .unwrap_or_else(|_| page_texts(texts))
}

impl Card {
    fn note_lines(&self, room: f32, texts: Texts, now: Instant, window: &Window) -> Vec<Lettering> {
        self.note(texts, now)
            .map(|note| Recto::paragraph_in(&note, room, SMALL, window))
            .unwrap_or_default()
    }

    fn height_of(&self, row: Row, note_lines: usize) -> f32 {
        match row {
            Row::Note => note_lines as f32 * LINE + 6.0,
            Row::RangeNote => LINE + 6.0,
            Row::FirstRule | Row::SecondRule => RULE,
            _ => ROW,
        }
    }

    fn form_width(&self, texts: Texts, window: &Window) -> f32 {
        let label = |text: &'static str| Lettering::shape(text, Face::PLAIN, window).width();
        let names = |options: [(&'static str, &'static str, PrintControl); 3]| {
            segments_width(&options.map(|(name, _, _)| name), window)
        };
        [
            label(texts.print_pages()) + names(page_texts(texts)),
            label(texts.print_orientation()) + names(orientation_texts(texts)),
            label(texts.print_fit_paper()) + 40.0,
            label(texts.print_double_sided()) + 40.0,
            label(texts.print_copies()) + COPIES_WIDTH + 64.0,
        ]
        .into_iter()
        .map(|width| width + BETWEEN + INSET * 2.0)
        .fold(NARROWEST_FORM, f32::max)
        .min(WIDEST_FORM)
        .ceil()
    }

    fn plan(&self, scene: &Scene, texts: Texts, now: Instant, window: &Window) -> Plan {
        let room = &scene.room;
        let wanted = self.form_width(texts, window);
        let beside = PADDING + GROUND_WIDTH + COLUMN_GAP;
        let whole = beside + wanted + FORM_PADDING;
        let is_wide = whole + EDGE * 2.0 <= room.width;
        let width = if is_wide {
            whole
        } else {
            (wanted + FORM_PADDING * 2.0).min(room.width - EDGE * 2.0)
        };
        let form_width = if is_wide {
            wanted
        } else {
            width - FORM_PADDING * 2.0
        };
        let note = self
            .note_lines(form_width - INSET * 2.0, texts, now, window)
            .len();
        let rows: f32 = Row::ALL
            .into_iter()
            .map(|row| self.height_of(row, note) * unit(self.presence_of(row)))
            .sum();
        let content = if is_wide {
            rows
        } else {
            GROUND_LEAST + COLUMN_GAP + rows
        };
        let buttons: f32 = [texts.common_cancel(), texts.print_start()]
            .map(|label| Pill::width(label, window))
            .iter()
            .sum();
        let left = if is_wide {
            PADDING
        } else {
            FORM_PADDING + INSET
        };
        let right = if is_wide {
            PADDING
        } else {
            FORM_PADDING + INSET
        };
        let beside_buttons = width - left - right - buttons - BETWEEN_BUTTONS - BETWEEN;
        let hint = self
            .hints
            .iter()
            .map(|hint| text_of(*hint, texts))
            .collect::<Vec<_>>()
            .join(" ");
        let (hint_room, is_beside) = if is_wide {
            (beside_buttons, true)
        } else {
            (width - left - right, false)
        };
        let hints = Recto::paragraph_in(&hint, hint_room, SMALL, window);
        let hint_height = hints.len() as f32 * LINE;
        let footer = if is_beside || hints.is_empty() {
            hint_height.max(BUTTON)
        } else {
            hint_height + EDGE + BUTTON
        };
        let top = if is_wide { PADDING } else { FORM_PADDING * 1.5 };
        let bottom = if is_wide {
            PADDING
        } else {
            FORM_PADDING + INSET
        };
        let around = top + ABOVE_FOOTER + footer + bottom;
        let natural = if is_wide {
            content.max(GROUND_LEAST)
        } else {
            content
        };
        let view = natural
            .min(room.height - EDGE * 2.0 - around)
            .max(ROW * 2.0);
        let height = view + around;
        let hints_top = if is_beside {
            height - bottom - footer + (footer - hint_height) / 2.0
        } else {
            height - bottom - footer
        };
        Plan {
            bounds: Rect::new((room.width - width) / 2.0, 0.0, width, height),
            ground: if is_wide {
                Rect::new(PADDING, top, GROUND_WIDTH, view)
            } else {
                let width = form_width - INSET * 2.0;
                Rect::new(INSET, 0.0, width, GROUND_LEAST)
            },
            form: if is_wide {
                Rect::new(beside, top - 4.0, form_width, view + 4.0)
            } else {
                Rect::new(FORM_PADDING, top, form_width, view)
            },
            content,
            hints,
            hints_at: (left, hints_top),
            buttons_at: height - bottom - BUTTON,
            is_wide,
        }
    }
}

fn paint_paper(
    paper: ShownPaper,
    picture: Option<(Picture, f32)>,
    inked: f32,
    palette: &Palette,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let place = paper.place;
    let sheet = Bounds {
        origin: bounds.origin
            + point(
                px(place.x - place.width / 2.0),
                px(place.y - place.height / 2.0),
            ),
        size: size(px(place.width), px(place.height)),
    };
    let sheet = window.pixel_snap_bounds(sheet);
    let hairline = px(1.0 / window.scale_factor());
    let shade = gpui::rgb(0);
    window.paint_drop_shadows(
        sheet,
        Corners::default(),
        &[
            BoxShadow::new(px(0.0), px(6.0), faded(shade, 0.16))
                .blur_radius(px(10.0))
                .spread_radius(px(-6.0)),
            BoxShadow::new(px(0.0), px(1.0), faded(shade, 0.1)).blur_radius(px(1.5)),
            BoxShadow::new(px(0.0), px(0.0), faded(palette.edge, 0.7)).spread_radius(hairline),
        ],
    );
    window.paint_quad(fill(sheet, gpui::rgb(0xffffff)));
    let Some((picture, share)) = picture else {
        return;
    };
    let page = Bounds {
        origin: sheet.origin + point(px(place.left), px(place.top)),
        size: size(px(place.inner_width), px(place.inner_height)),
    };
    let mask = ContentMask { bounds: sheet };
    window.with_content_mask(Some(mask), |window| {
        let square = Corners::default();
        let _ = window.paint_image(page, page, square, picture.clone(), 0, inked < 0.5);
        if share < 1.0 {
            let veil = gpui::Rgba {
                a: 1.0 - share,
                ..gpui::rgb(0xffffff)
            };
            window.paint_quad(fill(page, veil));
        }
    });
}

impl Recto {
    pub(in crate::app) fn glass_of_printing(&self, scene: &Scene) -> Vec<Rect> {
        let mut places: Vec<_> = self.glass_of_strip(scene).into_iter().collect();
        if self.printing.card.is_some() {
            let width = (PADDING + GROUND_WIDTH + COLUMN_GAP + WIDEST_FORM + FORM_PADDING)
                .min(scene.room.width);
            places.push(Rect::new(
                (scene.room.width - width) / 2.0,
                0.0,
                width,
                scene.room.height,
            ));
        }
        places
    }

    pub(in crate::app) fn print_card(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let texts = self.texts;
        let now = cx.background_executor().now();
        let card = self.printing.card.as_ref()?;
        if !card.is_open && !card.is_leaving {
            return None;
        }
        let share = card.share.value();
        let live = card.is_open;
        let focus = card.focus.clone();
        let pane = card.pane.clone();
        let plan = card.plan(scene, texts, now, window);
        let palette = scene.palette;
        let scale = if self.still { 1.0 } else { 0.96 + 0.04 * share };
        let height = plan.bounds.height;
        let top = ((scene.room.height - height) * 0.45).max(EDGE) + (1.0 - scale) * 160.0;
        let bounds = snapped(
            Rect {
                y: top,
                ..plan.bounds
            },
            window,
        );
        let opacity = unit(share * 1.3);
        let surface =
            Surface::round(RADIUS, denser(self.preferences.frost, FROST)).appearing(opacity);
        let content = self.card_content(&plan, scene, live, now, window, cx);
        let element = place(bounds)
            .opacity(opacity)
            .occlude()
            .child(glass(&pane, surface, backdrop, palette))
            .child(
                place(Rect::new(0.0, 0.0, bounds.width, bounds.height))
                    .opacity(if live { 1.0 } else { unit(share * 2.0 - 1.0) })
                    .children(content),
            );
        let whole = Rect::new(0.0, 0.0, scene.room.width, scene.room.height);
        let shade = gpui::Rgba {
            a: DIM,
            ..gpui::rgb(0)
        };
        let mut ground = place(whole)
            .id("printing")
            .child(drawing(move |bounds, window, _| {
                window.paint_quad(fill(bounds, faded(shade, share)));
            }));
        if live {
            ground = ground
                .occlude()
                .role(Role::Dialog)
                .aria_label(texts.print_start());
            ground = self.listening_card(ground, &focus, cx);
        }
        Some(ground.child(element).into_any_element())
    }

    fn card_content(
        &mut self,
        plan: &Plan,
        scene: &Scene,
        live: bool,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let palette = scene.palette;
        let mut parts = Vec::new();
        let turn = self
            .printing
            .card
            .as_ref()
            .map_or(0.0, |card| card.turn.value());
        let is_listing = self
            .printing
            .card
            .as_ref()
            .is_some_and(|card| card.is_listing);
        let shift = if self.still { 0.0 } else { SHIFT };
        if plan.is_wide {
            parts.push(self.print_preview(plan.ground, live, palette, window, cx));
        }
        if turn < 1.0 || !is_listing {
            let easel = Easel {
                palette,
                live: live && !is_listing,
                width: plan.form.width,
            };
            let form = self.print_form(plan, easel, now, window, cx);
            parts.push(
                place(Rect {
                    x: plan.form.x - shift * turn,
                    ..plan.form
                })
                .overflow_hidden()
                .opacity(unit(1.0 - turn / GONE_AT))
                .child(form)
                .into_any_element(),
            );
        }
        if turn > 0.0 || is_listing {
            let easel = Easel {
                palette,
                live: live && is_listing,
                width: plan.form.width,
            };
            let list = self.print_list(plan, easel, window, cx);
            let area = place(Rect {
                x: plan.form.x + shift * (1.0 - turn),
                ..plan.form
            })
            .overflow_hidden()
            .opacity(unit((turn - SHOWS_FROM) / (1.0 - SHOWS_FROM) * 1.25))
            .when(is_listing, |area| area.occlude())
            .child(list);
            parts.push(area.into_any_element());
        }
        parts.extend(self.card_footer(plan, live, palette, window, cx));
        parts
    }

    fn card_footer(
        &mut self,
        plan: &Plan,
        live: bool,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let texts = self.texts;
        let can_print = self
            .printing
            .card
            .as_ref()
            .is_some_and(|card| card.choices.order().is_some());
        let width = plan.bounds.width;
        let margin = if plan.is_wide {
            PADDING
        } else {
            FORM_PADDING + INSET
        };
        let start = texts.print_start();
        let start_width = Pill::width(start, window);
        let start_at = width - margin - start_width;
        let start = self.pill(
            Control::Print(PrintControl::Start),
            Pill::main(
                start,
                Rect::new(start_at, plan.buttons_at, start_width, BUTTON),
            ),
            live && can_print,
            window,
            cx,
        );
        let cancel = texts.common_cancel();
        let cancel_width = Pill::width(cancel, window);
        let cancel_at = start_at - BETWEEN_BUTTONS - cancel_width;
        let cancel = self.pill(
            Control::Print(PrintControl::Cancel),
            Pill::quiet(
                cancel,
                Rect::new(cancel_at, plan.buttons_at, cancel_width, BUTTON),
            ),
            live,
            window,
            cx,
        );
        let whole = Rect::new(0.0, 0.0, width, plan.bounds.height);
        let mut parts = vec![
            cancel,
            place(whole)
                .opacity(if can_print { 1.0 } else { 0.4 })
                .child(start)
                .into_any_element(),
        ];
        if !plan.hints.is_empty() {
            let (lines, (left, top)) = (plan.hints.clone(), plan.hints_at);
            let spoken: Vec<_> = self
                .printing
                .card
                .iter()
                .flat_map(|card| &card.hints)
                .map(|hint| text_of(*hint, texts))
                .collect();
            let height = lines.len() as f32 * LINE;
            parts.push(
                place(Rect::new(left, top, width - left * 2.0, height))
                    .id("print-hints")
                    .role(Role::Note)
                    .aria_label(spoken.join(" "))
                    .child(drawing(move |bounds, window, _| {
                        let mut middle = bounds.top() + px(LINE / 2.0);
                        for line in &lines {
                            line.paint(bounds.left(), middle, Ink::new(palette.second), window);
                            middle += px(LINE);
                        }
                    }))
                    .into_any_element(),
            );
        }
        parts
    }

    pub(super) fn height_of_sheets(&self, window: &Window) -> f32 {
        let room = self.room(window).height - EDGE * 2.0;
        let rest = PADDING * 2.0 + ABOVE_FOOTER + BUTTON + LABEL + 16.0;
        (room - rest).clamp(LEAST_SHEETS, SHEET_ROOM.1)
    }

    fn print_preview(
        &mut self,
        ground: Rect,
        live: bool,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let texts = self.texts;
        let Some(card) = self.printing.card.as_ref() else {
            return gpui::Empty.into_any_element();
        };
        let (sheet, count) = card.sheets.position();
        let is_known = card.choices.range_error().is_none();
        let count = if is_known { count } else { 0 };
        let inked = card.inked.value();
        let papers: Vec<_> = card
            .sheets
            .shown()
            .into_iter()
            .map(|paper| {
                let picture = paper.page.and_then(|page| {
                    let preview = card.pictures.as_ref()?.of_page(page)?;
                    let height = paper.place.inner_height * window.scale_factor();
                    let picture = preview.for_height(height).clone();
                    let share = card
                        .shown_pages
                        .get(&page)
                        .map_or(1.0, crate::motion::Spring::value);
                    Some((picture, share))
                });
                (paper, picture)
            })
            .collect();
        let (across, down) = (SHEET_ROOM.0, self.height_of_sheets(window));
        let area = Rect::new(
            (ground.width - across) / 2.0,
            (ground.height - LABEL - down) / 2.0 + 4.0,
            across,
            down,
        );
        let label = if count > 0 {
            texts.print_sheet(sheet + 1, count)
        } else {
            String::new()
        };
        let text = Lettering::shape(label.clone(), Face::NUMBER.sized(12.0), window);
        let label_at = Rect::new(0.0, ground.height - LABEL, ground.width, LABEL);
        let mut element = place(ground)
            .id("print-preview")
            .role(Role::Image)
            .aria_label(label)
            .overflow_hidden()
            .child(drawing(move |bounds, window, _| {
                let quiet = faded(palette.press, 0.55);
                window.paint_quad(fill(bounds, quiet).corner_radii(px(GROUND_RADIUS)));
            }))
            .children(papers.into_iter().map(|(paper, picture)| {
                place(area)
                    .opacity(paper.opacity)
                    .child(drawing(move |bounds, window, _| {
                        paint_paper(paper, picture, inked, &palette, bounds, window);
                    }))
            }))
            .child(place(label_at).child(drawing(move |bounds, window, _| {
                let left = bounds.center().x - px(text.width() / 2.0);
                text.paint(left, bounds.center().y, Ink::new(palette.second), window);
            })));
        if live {
            element = element.on_scroll(cx.listener(|app, event: &gpui::ScrollEvent, _, cx| {
                match event.delta {
                    ScrollDelta::Lines(lines) => app.leaf_by_wheel(-lines.y, true, cx),
                    ScrollDelta::Pixels(way) => {
                        app.leaf_by_wheel(-way.y.as_f32(), false, cx);
                    }
                }
                cx.stop_propagation();
            }));
        }
        if count > 1 {
            let y = (LABEL - LEAF) / 2.0;
            let buttons = [
                (PrintControl::PreviousSheet, 0.0, 8.0, sheet > 0),
                (
                    PrintControl::NextSheet,
                    180.0,
                    ground.width - 8.0 - LEAF,
                    sheet + 1 < count,
                ),
            ];
            let mut arrows = Vec::new();
            for (control, turn, x, is_possible) in buttons {
                arrows.push(self.leaf_button(
                    control,
                    turn,
                    (x, y),
                    (live, is_possible),
                    palette,
                    window,
                    cx,
                ));
            }
            element = element.child(place(label_at).children(arrows));
        }
        element.into_any_element()
    }

    #[expect(clippy::too_many_arguments, reason = "one small button")]
    fn leaf_button(
        &mut self,
        control: PrintControl,
        turn: f32,
        (x, y): (f32, f32),
        (live, is_possible): (bool, bool),
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let spoken = if control == PrintControl::NextSheet {
            self.texts.print_next_sheet()
        } else {
            self.texts.print_previous_sheet()
        };
        let what = Touchable {
            rect: Rect::new(x, y, LEAF, LEAF),
            radius: LEAF / 2.0,
            tip: false,
            contained: true,
            ..Touchable::round(Control::Print(control), spoken, 0.0, 0.0)
        }
        .arriving(1.0, live && is_possible);
        let color = laid_over(palette.second, palette.tint);
        let strength = if is_possible { 1.0 } else { 0.3 };
        self.touchable(
            what,
            move |bounds, _, window, _| {
                Stamp {
                    scale: 0.8,
                    width: Some(1.8),
                    opacity: strength,
                    turn,
                    ..Stamp::new(Icon::Back, color)
                }
                .paint(bounds.center(), window);
            },
            window,
            cx,
        )
        .into_any_element()
    }

    fn print_form(
        &mut self,
        plan: &Plan,
        easel: Easel,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let texts = self.texts;
        let view = plan.form.height;
        let Some(card) = self.printing.card.as_mut() else {
            return gpui::Empty.into_any_element();
        };
        card.scroller
            .measure(f64::from(plan.content), f64::from(view));
        let scrolled = card.scroller.position() as f32;
        let note = card.note_lines(easel.width - INSET * 2.0, texts, now, window);
        let mut top = -scrolled;
        let mut rows = Vec::new();
        for row in Row::ALL {
            let presence = unit(card.presence_of(row));
            let height = card.height_of(row, note.len());
            if presence > 0.0 || card.presence[row as usize].target() > 0.0 {
                let opacity = unit(presence * 1.6 - 0.6) * card.strength_of(row);
                rows.push((row, top, height, (presence, opacity), card.offers(row)));
            }
            top += height * presence;
        }
        let mut parts = Vec::new();
        if !plan.is_wide {
            let ground = Rect {
                y: plan.ground.y - scrolled,
                ..plan.ground
            };
            parts.push(self.print_preview(ground, easel.live, easel.palette, window, cx));
        }
        let above = if plan.is_wide {
            0.0
        } else {
            plan.ground.height + COLUMN_GAP
        };
        for (row, y, height, (presence, opacity), is_offered) in rows {
            let own = Easel {
                live: easel.live && is_offered,
                ..easel
            };
            let children = if row == Row::Note {
                vec![Self::note_row(note.clone(), own)]
            } else {
                self.print_row(row, own, window, cx)
            };
            parts.push(
                place(Rect::new(0.0, y + above, easel.width, height * presence))
                    .when(presence < 1.0, |row| row.overflow_hidden())
                    .opacity(opacity)
                    .children(children)
                    .into_any_element(),
            );
        }
        let palette = easel.palette;
        let content = plan.content;
        let mut element = place(Rect::new(0.0, 0.0, easel.width, view))
            .id("print-form")
            .children(parts)
            .child(drawing(move |bounds, window, _| {
                paint_thumb(bounds, (content, scrolled), &palette, window);
            }));
        if easel.live && content > view + 0.5 {
            element = element.on_scroll(cx.listener(|app, event: &gpui::ScrollEvent, _, cx| {
                let now = cx.background_executor().now();
                if let Some(card) = &mut app.printing.card {
                    roll(&mut card.scroller, event.delta, now);
                    cx.notify();
                }
            }));
        }
        element.into_any_element()
    }

    fn note_row(lines: Vec<Lettering>, easel: Easel) -> AnyElement {
        let palette = easel.palette;
        drawing(move |bounds, window, _| {
            let mut middle = bounds.top() + px(LINE / 2.0);
            for line in &lines {
                let left = bounds.left() + px(INSET);
                line.paint(left, middle, Ink::new(palette.second), window);
                middle += px(LINE);
            }
        })
        .into_any_element()
    }

    fn print_row(
        &mut self,
        row: Row,
        easel: Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let texts = self.texts;
        let Some(card) = self.printing.card.as_ref() else {
            return Vec::new();
        };
        let choices = &card.choices;
        let palette = easel.palette;
        match row {
            Row::Printer => {
                let value = match choices.printer() {
                    Some(printer) => printer.name.clone(),
                    None if card.is_searching() => texts.print_searching().to_owned(),
                    None => texts.print_no_printer().to_owned(),
                };
                let leading = Leading {
                    control: PrintControl::Printers,
                    label: texts.print_printer().into(),
                    value: value.into(),
                    strength: if card.is_connecting() { 0.55 } else { 1.0 },
                };
                vec![self.leading_row(leading, easel, window, cx)]
            }
            Row::Note => Vec::new(),
            Row::Copies => {
                let copies = choices.copies();
                let stepper = Stepper {
                    label: texts.print_copies(),
                    less: (
                        PrintControl::FewerCopies,
                        texts.print_fewer_copies(),
                        copies > 1,
                    ),
                    more: (
                        PrintControl::MoreCopies,
                        texts.print_more_copies(),
                        copies < choices.most_copies(),
                    ),
                    field: card.copies.clone(),
                    field_width: COPIES_WIDTH,
                    around: Default::default(),
                };
                self.stepper_row(stepper, easel, window, cx)
            }
            Row::Pages => {
                let segments = Segments {
                    label: texts.print_pages(),
                    options: page_texts(texts),
                    chosen: choices.wishes().page_choice as usize,
                    at: card.knobs.pages.value(),
                };
                self.segments_row(&segments, easel, window, cx)
            }
            Row::Range => {
                let field = card.range.clone();
                let area = Rect::new(
                    easel.width - INSET - RANGE_WIDTH,
                    (ROW - 26.0) / 2.0,
                    RANGE_WIDTH,
                    26.0,
                );
                let look = (easel.live, palette);
                vec![self.framed_field(field, area, (" ".into(), "".into()), look, window, cx)]
            }
            Row::RangeNote => {
                let note = card.range_note(texts).unwrap_or_default();
                let text = Lettering::shape(note, SMALL, window);
                let line = drawing(move |bounds, window, _| {
                    let right = bounds.right() - px(INSET);
                    let left = right - px(text.width().max(RANGE_WIDTH));
                    let middle = bounds.top() + px(LINE / 2.0);
                    text.paint(left, middle, Ink::new(palette.alarm), window);
                });
                vec![line.into_any_element()]
            }
            Row::FirstRule | Row::SecondRule => {
                let line = drawing(move |bounds, window, _| {
                    let hairline = px(1.0 / window.scale_factor());
                    let line = Bounds {
                        origin: point(bounds.left() + px(INSET), bounds.center().y),
                        size: size(bounds.size.width - px(INSET * 2.0), hairline),
                    };
                    window.paint_quad(fill(line, faded(palette.line, 0.8)));
                });
                vec![line.into_any_element()]
            }
            Row::Paper => {
                let leading = Leading {
                    control: PrintControl::Papers,
                    label: texts.print_paper().into(),
                    value: name_of_paper(&choices.paper(), texts),
                    strength: 1.0,
                };
                vec![self.leading_row(leading, easel, window, cx)]
            }
            Row::Orientation => {
                let segments = Segments {
                    label: texts.print_orientation(),
                    options: orientation_texts(texts),
                    chosen: position_of(choices.wishes().orientation),
                    at: card.knobs.orientation.value(),
                };
                self.segments_row(&segments, easel, window, cx)
            }
            Row::Fit => {
                let state = (choices.wishes().fits, card.knobs.fit.value());
                let what = (PrintControl::FitToPaper, texts.print_fit_paper());
                vec![self.switch_row(what, state, easel, window, cx)]
            }
            Row::Scale => {
                let percent = choices.wishes().percent;
                let whole = texts.percent(1.0);
                let (before, after) = whole.split_once("100").unwrap_or(("", "%"));
                let stepper = Stepper {
                    label: texts.print_scale(),
                    less: (
                        PrintControl::Smaller,
                        texts.print_smaller(),
                        choices.next_percent(false) < percent,
                    ),
                    more: (
                        PrintControl::Larger,
                        texts.print_larger(),
                        choices.next_percent(true) > percent,
                    ),
                    field: card.percent.clone(),
                    field_width: PERCENT_WIDTH,
                    around: (before.to_owned().into(), after.to_owned().into()),
                };
                self.stepper_row(stepper, easel, window, cx)
            }
            Row::DoubleSided => {
                let state = (choices.is_double_sided(), card.knobs.double_sided.value());
                let what = (PrintControl::DoubleSided, texts.print_double_sided());
                vec![self.switch_row(what, state, easel, window, cx)]
            }
            Row::Grayscale => {
                let state = (choices.is_grayscale(), card.knobs.grayscale.value());
                let what = (PrintControl::Grayscale, texts.print_grayscale());
                vec![self.switch_row(what, state, easel, window, cx)]
            }
        }
    }

    fn print_list(
        &mut self,
        plan: &Plan,
        easel: Easel,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let texts = self.texts;
        let view = (plan.form.height - HEADER).max(ROW);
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
                        let share = card
                            .arrivals
                            .get(&printer.id)
                            .map_or(1.0, crate::motion::Spring::value);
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
            let text = Lettering::shape(text, Face::PLAIN, window);
            let y = content - LISTED - scrolled;
            rows.push(
                place(Rect::new(0.0, y, easel.width, LISTED))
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
        place(Rect::new(0.0, 0.0, easel.width, plan.form.height))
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

    pub(super) fn reveal_row(&mut self, row: Row, window: &Window, cx: &Context<Self>) {
        let texts = self.texts;
        let now = cx.background_executor().now();
        let Some(card) = self.printing.card.as_mut() else {
            return;
        };
        let hidden = card.scroller.length() - card.scroller.view();
        if hidden < 1.0 {
            return;
        }
        let note = card.note_lines(NARROWEST_FORM, texts, now, window).len();
        let length_of =
            |row: Row| card.height_of(row, note) * unit(card.presence[row as usize].target());
        let rows: f32 = Row::ALL.into_iter().map(length_of).sum();
        let before: f32 = Row::ALL
            .into_iter()
            .take_while(|known| *known != row)
            .map(length_of)
            .sum();
        let above = (card.scroller.length() - f64::from(rows)).max(0.0);
        let from = above + f64::from(before);
        let to = from + f64::from(length_of(row));
        if !card.scroller.shows(from, to) {
            let goal = if from < card.scroller.goal() {
                from
            } else {
                to - card.scroller.view()
            };
            card.scroller.roll_to(goal);
        }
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

fn roll(scroller: &mut crate::scroller::Scroller, delta: ScrollDelta, now: Instant) {
    match delta {
        ScrollDelta::Pixels(way) => scroller.drag_by(-f64::from(way.y.as_f32()), now),
        ScrollDelta::Lines(lines) => scroller.roll_by(-f64::from(lines.y * WHEEL_LINE)),
    }
}

fn paint_thumb(
    bounds: Bounds<Pixels>,
    (content, scrolled): (f32, f32),
    palette: &Palette,
    window: &mut Window,
) {
    let view = bounds.size.height.as_f32();
    let hidden = content - view;
    if hidden < 1.0 {
        return;
    }
    let thumb = (view * view / content).max(THUMB_SHORTEST);
    let at = (view - thumb) * unit(scrolled / hidden);
    let mark = Bounds {
        origin: bounds.origin + point(bounds.size.width - px(THUMB_WIDTH), px(at)),
        size: size(px(THUMB_WIDTH), px(thumb)),
    };
    window.paint_quad(fill(mark, faded(palette.ink, 0.26)).corner_radii(px(THUMB_WIDTH / 2.0)));
}
