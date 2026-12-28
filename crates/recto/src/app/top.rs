use super::Recto;
use super::edit::{UNSAVED_DOT, UNSAVED_ROOM};
use super::frame::{Room, Scene};
use super::ordering::follow_tab;
use super::parts::{Surface, Touchable, arriving_opacity, drawing, glass, place};
use super::searching::Tally;
use crate::actions::SEARCH;
use crate::chrome::{
    Arrival, BAR_HEIGHT, BAR_PADDING, BUTTON, FIELD_WIDTH, GROUP_PADDING, Mode, NARROWEST_HITS,
    Piece, PlacedSlot, PlacedTab, Rect, SHADES_WIDTH, SLOT_GAP, Slot, TAB_HEIGHT, TAB_PADDING,
    Tool, Zone,
};
use crate::controls::Control;
use crate::glass::Backdrop;
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::motion::{mix, unit};
use crate::theme::{Palette, blend, faded, laid_over};
use gpui::{
    AnyElement, App, Bounds, Context, MouseButton, Pixels, Role, SharedString, Window,
    WindowControlArea, fill, point, prelude::*, px, size,
};
use std::rc::Rc;

const AWAY_UP: f32 = -80.0;
const TAB_RADIUS: f32 = 9.0;
const ROOM_FOR_SHADOW: f32 = 7.0;
const TITLE_FADE: f32 = 14.0;
const CLOSE_AREA: f32 = 20.0;
const CLOSE_SCALE: f32 = 0.62;
const ZOOM_VALUE_WIDTH: f32 = 50.0;
const HITS_PADDING: f32 = 6.0;
const NARROWEST_QUERY: f32 = 60.0;
const SHORT_QUERY: f32 = 110.0;
const ASIDE_FACE: Face = Face::NUMBER.sized(10.5);
const ABOVE_ASIDE: f32 = 6.5;
const BELOW_TALLY: f32 = 8.0;
const ASIDE_WAITS: f32 = 0.4;
const ROOM_FOR_ZOOM: f32 = 640.0;
const ROOM_FOR_PAGE_NUMBER: f32 = 520.0;

pub(super) fn icon_of(tool: Tool) -> Icon {
    match tool {
        Tool::Highlight => Icon::Highlighter,
        Tool::Underline => Icon::Underline,
        Tool::Draw => Icon::Draw,
        Tool::Text => Icon::Text,
        Tool::Note => Icon::Note,
        Tool::Signature => Icon::Signature,
    }
}

#[derive(Debug, Clone)]
pub(super) struct LastShown {
    pub place: (usize, usize),
    pub zoom: f64,
    pub tally: Tally,
}

impl Default for LastShown {
    fn default() -> Self {
        Self {
            place: (0, 0),
            zoom: 1.0,
            tally: Tally::default(),
        }
    }
}

impl Recto {
    pub(super) fn name_of(&self, tool: Tool) -> &'static str {
        match tool {
            Tool::Highlight => self.texts.annotate_highlight(),
            Tool::Underline => self.name_of_line(self.desk.line),
            Tool::Draw => self.texts.annotate_draw(),
            Tool::Text => self.texts.annotate_text(),
            Tool::Note => self.texts.annotate_note(),
            Tool::Signature => self.texts.annotate_signature(),
        }
    }

    pub(super) fn row_pieces(
        &self,
        bar: bool,
        room: Room,
        window: &Window,
        cx: &App,
    ) -> Vec<Piece> {
        let button = |slot| Piece::Slot(slot, BUTTON);
        let mode = if self.has_document() {
            self.mode
        } else {
            Mode::Read
        };
        match mode {
            Mode::Search => vec![
                button(Slot::Search),
                Piece::Slot(Slot::Field, self.query_width(bar, room, window)),
                Piece::Slot(Slot::Hits, self.hits_width(window)),
                button(Slot::Previous),
                button(Slot::Next),
                button(Slot::CloseSearch),
            ],
            Mode::Markup if bar => Tool::ALL
                .into_iter()
                .map(|tool| button(Slot::Tool(tool)))
                .chain([
                    Piece::Slot(Slot::Shades, SHADES_WIDTH),
                    button(Slot::Undo),
                    button(Slot::Pen),
                ])
                .collect(),
            Mode::Read if !self.has_document() => vec![button(Slot::More)],
            Mode::Read | Mode::Markup => {
                let mut pieces = Vec::new();
                if bar && (room.width >= ROOM_FOR_PAGE_NUMBER || self.editing_page) {
                    pieces.push(Piece::Slot(
                        Slot::PageNumber,
                        self.page_number_width(window, cx),
                    ));
                    pieces.push(Piece::Gap);
                }
                if bar && room.width >= ROOM_FOR_ZOOM {
                    pieces.extend([
                        button(Slot::ZoomOut),
                        Piece::Slot(Slot::ZoomValue, ZOOM_VALUE_WIDTH),
                        button(Slot::ZoomIn),
                        Piece::Gap,
                    ]);
                }
                pieces.extend([button(Slot::Search), button(Slot::Pen), button(Slot::More)]);
                pieces
            }
        }
    }

    fn query_width(&self, bar: bool, room: Room, window: &Window) -> f32 {
        if !bar {
            return FIELD_WIDTH;
        }
        let hits = self.hits_width(window);
        let others = BUTTON * 5.0 + hits + SLOT_GAP * 5.0;
        let widest = (FIELD_WIDTH + NARROWEST_HITS - hits).max(SHORT_QUERY);
        (room.width - BAR_PADDING * 3.0 - others).clamp(NARROWEST_QUERY, widest)
    }

    fn hits_width(&self, window: &Window) -> f32 {
        let Tally {
            number,
            rest,
            aside,
        } = self.tally();
        let width = |text: SharedString, face| Lettering::shape(text, face, window).width();
        let first = width(number, Face::STRONG_NUMBER) + width(rest, Face::NUMBER);
        let second = aside.map_or(0.0, |aside| width(aside, ASIDE_FACE));
        (first.max(second) + HITS_PADDING * 2.0)
            .ceil()
            .max(NARROWEST_HITS)
    }

    pub(super) fn settle_tally(&mut self) {
        let aside = self.tally().aside;
        self.chrome
            .aside
            .aim(if aside.is_some() { 1.0 } else { 0.0 });
        if let Some(aside) = aside {
            self.aside = aside;
        }
    }

    pub(super) fn remember_shown_texts(&mut self) {
        let is_open = self.current_tab().and_then(super::Tab::reader).is_some();
        if !is_open {
            return;
        }
        self.last_shown.place = self.shown_place();
        self.last_shown.zoom = self.shown_zoom();
        self.last_shown.tally = self.shown_tally();
    }

    pub(super) fn shown_place(&self) -> (usize, usize) {
        self.current_tab()
            .and_then(super::Tab::reader)
            .map_or(self.last_shown.place, |reader| {
                (reader.page() + 1, reader.pages.page_count())
            })
    }

    fn shown_zoom(&self) -> f64 {
        self.current_tab()
            .and_then(super::Tab::reader)
            .map_or(self.last_shown.zoom, |reader| reader.viewport.zoom())
    }

    fn shown_tally(&self) -> Tally {
        if self.mode == Mode::Search && self.has_document() {
            self.tally()
        } else {
            self.last_shown.tally.clone()
        }
    }

    fn hits(&self, area: Rect, share: f32, palette: Palette, window: &Window) -> AnyElement {
        let tally = self.shown_tally();
        let spoken = SharedString::from(tally.spoken());
        let Tally { number, rest, .. } = tally;
        let number = Lettering::shape(number, Face::STRONG_NUMBER, window);
        let rest = Lettering::shape(rest, Face::NUMBER, window);
        let aside = Lettering::shape(self.aside.clone(), ASIDE_FACE, window);
        let split = self.chrome.aside.value();
        place(area)
            .id("hits")
            .role(Role::Status)
            .aria_label(spoken)
            .child(drawing(move |bounds, window, _| {
                let opacity = arriving_opacity(share);
                let second = Ink::new(palette.second).at(opacity);
                let right = bounds.right() - px(HITS_PADDING);
                let middle = bounds.center().y;
                let first_line = middle - px(ABOVE_ASIDE * split);
                let rest_x = right - px(rest.width());
                rest.paint(rest_x, first_line, second, window);
                let ink = Ink::new(palette.ink).at(opacity);
                number.paint(rest_x - px(number.width()), first_line, ink, window);
                let shown = unit((split - ASIDE_WAITS) / (1.0 - ASIDE_WAITS));
                if shown > 0.0 {
                    let line = middle + px(BELOW_TALLY);
                    let left = right - px(aside.width());
                    aside.paint(left, line, second.at(opacity * shown), window);
                }
            }))
            .into_any_element()
    }

    pub(super) fn is_away(&self, scene: &Scene) -> bool {
        scene.away >= 0.995 && self.chrome.hidden.target() > 0.5
    }

    pub(super) fn top(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if self.is_away(scene) {
            return Vec::new();
        }
        let left = (self.chrome.empty.value() < 0.995)
            .then(|| self.left_group(scene, backdrop, window, cx));
        let right = self.right_group(scene, backdrop, window, cx);
        left.into_iter().chain([right]).collect()
    }

    fn left_group(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bounds = scene.groups.left;
        let whole = if scene.groups.merged {
            Rect::new(0.0, 0.0, scene.room.width, bounds.height)
        } else {
            bounds
        };
        let mut surface = Surface::group(scene.groups.radius, self.preferences.frost, scene.narrow);
        let casing = self.casing.corner_radii();
        surface.corners.top_left = surface.corners.top_left.max(casing.top_left * scene.narrow);
        if scene.groups.merged {
            surface.corners.top_right = casing.top_right;
        }
        let lead = self.casing.lead * scene.narrow;
        let padding = mix(GROUP_PADDING, BAR_PADDING, scene.narrow) + lead;
        let buttons =
            self.window_buttons_before(padding, bounds.height / 2.0, scene.palette, window, cx);
        let padding = padding + self.casing.first_width();
        let middle = bounds.height / 2.0;
        let palette = scene.palette;
        let sidebar = Touchable::round(
            Control::Sidebar,
            if self.side_open {
                self.texts.sidebar_hide()
            } else {
                self.texts.sidebar_show()
            },
            padding,
            middle - BUTTON / 2.0,
        )
        .hinted("F9");
        let open = unit(self.chrome.side.value() / crate::chrome::SIDE_WIDTH);
        let ink = laid_over(palette.ink, palette.tint);
        let (sidebar, ink) = if self.has_document() || self.side_open {
            (sidebar, ink)
        } else {
            let resting = Touchable {
                live: false,
                ..sidebar
            };
            (resting, blend(ink, palette.tint, 0.65))
        };
        let sidebar = self.icon_button(sidebar, Icon::Sidebar, open, ink, window, cx);
        let tabs_left = padding + BUTTON + mix(4.0, 8.0, scene.narrow);
        let tabs = self.tabs(tabs_left, middle, scene, window, cx);
        let lift = scene.away.max(self.chrome.empty.value()) * AWAY_UP;
        place(Rect {
            y: whole.y + lift,
            ..whole
        })
        .occlude()
        .on_mouse_down(MouseButton::Left, cx.listener(Self::take_window))
        .on_mouse_move(cx.listener(|app, event, window, _| app.move_window(event, window)))
        .child(bar_shadow(scene.narrow, palette))
        .child(glass(&self.panes.left, surface, backdrop, palette))
        .children(self.drag_area())
        .children(buttons)
        .child(sidebar)
        .child(tabs)
        .into_any_element()
    }

    fn tabs(
        &mut self,
        left: f32,
        middle: f32,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = scene.palette;
        self.tabs_left = self.casing.left + scene.groups.left.x + left;
        let holding = self.held_tab.is_some().then(|| cx.entity());
        let strip = &self.chrome.tabs;
        let (width, slab, has_slab) = (strip.width(), strip.slab(), strip.has_slab());
        let mut placed = strip.placed();
        placed.sort_by(|one, other| {
            let lift = |tab: &PlacedTab| strip.lift_of(tab.label.id);
            lift(one).total_cmp(&lift(other))
        });
        let tabs: Vec<_> = placed
            .into_iter()
            .map(|tab| self.tab(tab, palette, window, cx))
            .collect();
        place(Rect::new(
            left,
            middle - TAB_HEIGHT / 2.0 - ROOM_FOR_SHADOW,
            width,
            TAB_HEIGHT + ROOM_FOR_SHADOW * 2.0,
        ))
        .id("tabs")
        .role(Role::TabList)
        .aria_label(self.texts.file_tabs())
        .overflow_hidden()
        .child(drawing(move |bounds, window, _| {
            if has_slab {
                let slab = Bounds {
                    origin: bounds.origin + point(px(slab.start), px(ROOM_FOR_SHADOW)),
                    size: size(px(slab.end - slab.start), px(TAB_HEIGHT)),
                };
                window
                    .paint_quad(fill(slab, faded(palette.press, 1.0)).corner_radii(px(TAB_RADIUS)));
            }
            if let Some(app) = &holding {
                follow_tab(app, window);
            }
        }))
        .children(tabs)
        .into_any_element()
    }

    fn tab(
        &mut self,
        tab: PlacedTab,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = tab.label.id;
        let slab = self.chrome.tabs.slab();
        let overlap = (slab.end.min(tab.x + tab.width) - slab.start.max(tab.x)).max(0.0);
        let is_current = self.current == Some(id);
        let chosen = mix(
            unit(overlap / tab.width.max(1.0)),
            if is_current { 1.0 } else { 0.0 },
            self.chrome.tabs.highest_lift(),
        );
        let face = if chosen > 0.5 {
            Face::STRONG
        } else {
            Face::PLAIN
        };
        let title = Lettering::shape(tab.label.title.clone(), face, window);
        let lift = self.chrome.tabs.lift_of(id);
        let is_still = self.chrome.tabs.highest_lift() <= 0.0;
        let over = self
            .controls
            .warmth(Control::Tab(id))
            .max(self.controls.warmth(Control::CloseTab(id)));
        let over = if self.is_moving_tabs() { 0.0 } else { over };
        let color = blend(palette.second, palette.ink, chosen);
        let share = tab.share;
        let unsaved = self.unsaved_share(id);
        let dot_room = UNSAVED_ROOM * unsaved;
        let inner = tab.width - TAB_PADDING * 2.0 - dot_room;
        let is_cut = title.width() > inner + 0.5;
        let title_x = TAB_PADDING.max((tab.width - dot_room - title.width()) / 2.0);
        let dot_x = (title_x + title.width().min(inner) + UNSAVED_ROOM - UNSAVED_DOT)
            .min(tab.width - TAB_PADDING + UNSAVED_DOT);
        let name = if self.is_changed(id) {
            SharedString::from(format!("{}, {}", tab.label.title, self.texts.file_edited()))
        } else {
            tab.label.title.clone()
        };
        let close_edge = tab.width - CLOSE_AREA - 5.0 - TAB_PADDING;
        let what = Touchable {
            role: Role::Tab,
            rect: Rect::new(tab.x, ROOM_FOR_SHADOW, tab.width, TAB_HEIGHT),
            radius: TAB_RADIUS,
            glow: false,
            tip: is_cut,
            contained: true,
            ..Touchable::round(Control::Tab(id), name, 0.0, 0.0)
        }
        .arriving(share, tab.live);
        let element = self.touchable(
            what,
            move |bounds, feel, window, _| {
                if lift > 0.0 {
                    paint_lifted(bounds, lift, palette, window);
                }
                if chosen < 0.5 && lift <= 0.0 && is_still {
                    window.paint_quad(
                        fill(
                            bounds,
                            faded(palette.hover, feel.warmth * share * (1.0 - chosen)),
                        )
                        .corner_radii(px(TAB_RADIUS)),
                    );
                }
                let mut ink = Ink::new(color).at(arriving_opacity(share));
                let end = mix(
                    if is_cut {
                        inner
                    } else {
                        title.width() + TITLE_FADE
                    },
                    close_edge - 4.0,
                    over,
                );
                if is_cut || over > 0.0 {
                    ink = ink.fading(end.min(inner + TAB_PADDING), TITLE_FADE);
                }
                title.paint(bounds.left() + px(title_x), bounds.center().y, ink, window);
                if unsaved > 0.0 && over < 1.0 {
                    let radius = UNSAVED_DOT * unsaved;
                    let dot = Bounds {
                        origin: point(
                            bounds.left() + px(dot_x - radius),
                            bounds.center().y - px(radius),
                        ),
                        size: size(px(radius * 2.0), px(radius * 2.0)),
                    };
                    let opacity = unsaved * share * (1.0 - over);
                    window.paint_quad(
                        fill(dot, faded(palette.second, opacity)).corner_radii(px(radius)),
                    );
                }
            },
            window,
            cx,
        );
        let element = if self.only_tab_moves_the_window() {
            self.leave_to_the_system(element, WindowControlArea::Drag)
        } else {
            element
        };
        let close = Touchable {
            rect: Rect::new(
                tab.width - CLOSE_AREA - 5.0,
                (TAB_HEIGHT - CLOSE_AREA) / 2.0,
                CLOSE_AREA,
                CLOSE_AREA,
            ),
            radius: CLOSE_AREA / 2.0,
            tip: false,
            ..Touchable::round(Control::CloseTab(id), self.texts.file_close_tab(), 0.0, 0.0)
        }
        .arriving(share, tab.live && tab.width > CLOSE_AREA * 2.0);
        let close = self
            .touchable(
                close,
                move |bounds, _, window, _| {
                    Stamp {
                        flow: over,
                        scale: CLOSE_SCALE,
                        opacity: over * share,
                        ..Stamp::new(Icon::Close, palette.ink)
                    }
                    .paint(bounds.center(), window);
                },
                window,
                cx,
            )
            .into_any_element();
        element
            .aria_selected(is_current)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, event: &gpui::MouseDownEvent, _, _| {
                    app.take_tab(id, event.position);
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |app, _, window, cx| app.close(id, window, cx)),
            )
            .child(close)
            .into_any_element()
    }

    fn right_group(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bounds = scene.groups.right;
        let mut surface = Surface::group(scene.groups.radius, self.preferences.frost, scene.narrow);
        let casing = self.casing.corner_radii();
        surface.corners.top_right = surface
            .corners
            .top_right
            .max(casing.top_right * scene.narrow);
        let palette = scene.palette;
        let middle = bounds.height / 2.0;
        let right = bounds.width - scene.groups.right_padding;
        let placed = self.chrome.row.placed();
        let slots: Vec<_> = placed
            .into_iter()
            .map(|slot| self.slot(slot, right - slot.from_right, middle, scene, window, cx))
            .collect();
        let lift = scene.away * AWAY_UP;
        let group = place(Rect {
            y: bounds.y + lift,
            ..bounds
        })
        .occlude()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, cx.listener(Self::take_window))
        .on_mouse_move(cx.listener(|app, event, window, _| app.move_window(event, window)));
        let group = group.children(slots);
        let group = place(Rect {
            y: bounds.y + lift,
            ..bounds
        })
        .child(if scene.groups.merged {
            gpui::Empty.into_any_element()
        } else {
            glass(&self.panes.right, surface, backdrop, palette).into_any_element()
        })
        .child(group.left_0().top_0());
        group.into_any_element()
    }

    fn slot(
        &mut self,
        placed: PlacedSlot,
        x: f32,
        middle: f32,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let texts = self.texts;
        let palette = scene.palette;
        let y = middle - BUTTON / 2.0;
        let PlacedSlot { share, live, .. } = placed;
        let button = |control, label: &'static str| {
            Touchable::round(control, label, x, y).arriving(share, live)
        };
        let ink = laid_over(palette.ink, palette.tint);
        let area = Rect::new(x, y, placed.width, BUTTON);
        match placed.slot {
            Slot::Search => {
                let what = button(Control::Search, texts.search_open()).hinted(self.keys("F"));
                self.icon_button(what, Icon::Search, 1.0, ink, window, cx)
            }
            Slot::Pen => {
                let flow = self.chrome.pen.value();
                let label = if self.mode == Mode::Markup {
                    texts.annotate_done()
                } else {
                    texts.annotate_start()
                };
                let what = button(Control::Pen, label).hinted(self.keys("E"));
                self.icon_button(what, Icon::Markup, flow, ink, window, cx)
            }
            Slot::More => {
                let what = button(Control::More, texts.common_more());
                self.icon_button(what, Icon::More, 1.0, ink, window, cx)
            }
            Slot::Previous => {
                let what = button(Control::PreviousHit, texts.search_previous()).hinted("↑");
                self.icon_button(what, Icon::Up, share, ink, window, cx)
            }
            Slot::Next => {
                let what = button(Control::NextHit, texts.search_next()).hinted("↓");
                self.icon_button(what, Icon::Down, share, ink, window, cx)
            }
            Slot::CloseSearch => {
                let what =
                    button(Control::CloseSearch, texts.search_close()).hinted(texts.key_escape());
                self.icon_button(what, Icon::Close, share, ink, window, cx)
            }
            Slot::Undo => {
                let what = button(Control::Undo, texts.edit_undo()).hinted(self.keys("Z"));
                let (flow, ink) = self.look_of_undo(share, &palette);
                self.icon_button(what, Icon::Undo, flow, ink, window, cx)
            }
            Slot::ZoomOut => {
                let what = button(Control::ZoomOut, texts.view_zoom_out());
                self.icon_button(what, Icon::Minus, 1.0, ink, window, cx)
            }
            Slot::ZoomIn => {
                let what = button(Control::ZoomIn, texts.view_zoom_in());
                self.icon_button(what, Icon::Plus, 1.0, ink, window, cx)
            }
            Slot::ZoomValue => self.zoom_value(area, share, palette, window),
            Slot::PageNumber => self.page_number(area, share, live, palette, window, cx),
            Slot::Window(button) => {
                self.window_slot(button, placed, (x, middle), palette, window, cx)
            }
            Slot::Tool(tool) => self.tool_button(
                tool,
                (x, y),
                Arrival {
                    share,
                    live,
                    zone: Zone::Top,
                },
                palette,
                window,
                cx,
            ),
            Slot::Shades => self.shades(
                area,
                false,
                Arrival {
                    share,
                    live,
                    zone: Zone::Top,
                },
                palette,
                window,
                cx,
            ),
            Slot::Hits => self.hits(area, share, palette, window),
            Slot::Field => {
                let field = place(Rect::new(x + 4.0, y, placed.width - 10.0, BUTTON))
                    .opacity(arriving_opacity(share));
                if live {
                    field
                        .key_context(SEARCH)
                        .child(self.search_field.clone())
                        .into_any_element()
                } else {
                    field
                        .child(self.leaving_query(palette, window, cx))
                        .into_any_element()
                }
            }
        }
    }

    pub(super) fn zoom_value(
        &self,
        area: Rect,
        share: f32,
        palette: Palette,
        window: &Window,
    ) -> AnyElement {
        let zoom = self.shown_zoom() as f32;
        let text = Lettering::shape(self.texts.percent(zoom), Face::NUMBER, window);
        place(area)
            .child(drawing(move |bounds, window, _| {
                let left = bounds.center().x - px(text.width() / 2.0);
                let ink = Ink::new(palette.second).at(arriving_opacity(share));
                text.paint(left, bounds.center().y, ink, window);
            }))
            .into_any_element()
    }

    fn leaving_query(
        &self,
        palette: Palette,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let field = self.search_field.read(cx);
        let (text, scrolled, color) = if field.text().is_empty() {
            let hint = Lettering::shape(self.texts.search_open(), Face::PLAIN, window);
            (hint, 0.0, palette.second)
        } else {
            let query = Lettering::shape(field.text().to_owned(), Face::PLAIN, window);
            (query, field.scrolled(), palette.ink)
        };
        drawing(move |bounds, window, _| {
            window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                let left = bounds.left() - px(scrolled);
                text.paint(left, bounds.center().y, Ink::new(color), window);
            });
        })
    }

    pub(super) fn keys(&self, key: &str) -> SharedString {
        if cfg!(target_os = "macos") {
            format!("⌘{key}").into()
        } else {
            format!("{}+{key}", self.texts.key_control()).into()
        }
    }
}

fn paint_lifted(area: Bounds<Pixels>, lift: f32, palette: Palette, window: &mut Window) {
    let corners = gpui::Corners::all(px(TAB_RADIUS));
    window.paint_drop_shadows(
        area,
        corners,
        &[
            gpui::BoxShadow::new(px(0.0), px(2.0), faded(palette.shade, lift * 0.8))
                .blur_radius(px(4.0))
                .spread_radius(px(-1.0)),
        ],
    );
    let color = laid_over(palette.press, palette.tint);
    window.paint_quad(fill(area, faded(color, unit(lift * 8.0))).corner_radii(corners));
}

fn bar_shadow(narrow: f32, palette: Palette) -> impl IntoElement {
    drawing(move |bounds: Bounds<Pixels>, window, _| {
        if narrow <= 0.0 {
            return;
        }
        window.paint_drop_shadows(
            bounds,
            gpui::Corners::default(),
            &[
                gpui::BoxShadow::new(px(0.0), px(6.0), faded(palette.shade, narrow))
                    .blur_radius(px(9.0))
                    .spread_radius(px(-14.0 + 4.0 * (1.0 - bounds.size.height / px(BAR_HEIGHT)))),
            ],
        );
    })
}
