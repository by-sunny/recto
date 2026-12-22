use super::card::SHEET_ROOM;
use super::view::{ABOVE_FOOTER, BUTTON, EDGE, LABEL, PADDING};
use crate::app::Recto;
use crate::app::parts::{Touchable, drawing, place};
use crate::chrome::Rect;
use crate::controls::Control;
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::Spring;
use crate::printing::PrintControl;
use crate::printing::sheets::ShownPaper;
use crate::session::Picture;
use crate::theme::{Palette, faded, laid_over};
use gpui::{
    AnyElement, Bounds, BoxShadow, ContentMask, Context, Corners, Pixels, Role, ScrollDelta,
    Window, fill, point, prelude::*, px, size,
};

const GROUND_RADIUS: f32 = 12.0;
const LEAF: f32 = 28.0;
const LEAST_SHEETS: f32 = 80.0;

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
    pub(super) fn height_of_sheets(&self, window: &Window) -> f32 {
        let room = self.room(window).height - EDGE * 2.0;
        let rest = PADDING * 2.0 + ABOVE_FOOTER + BUTTON + LABEL + 16.0;
        (room - rest).clamp(LEAST_SHEETS, SHEET_ROOM.1)
    }

    pub(super) fn print_preview(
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
                    let share = card.shown_pages.get(&page).map_or(1.0, Spring::value);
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
}
