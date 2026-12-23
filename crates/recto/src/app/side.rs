use super::Recto;
use super::frame::{Scene, side_top};
use super::parts::{Touchable, drawing, place};
use crate::chrome::{Rect, SIDE_WIDTH, TAB_HEIGHT, Zone};
use crate::contents::{Contents, ROW_HEIGHT, item_at};
use crate::controls::Control;
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::markup::beads::EditControl;
use crate::motion::{Beat, Spring, mix, unit};
use crate::scroller::Scroller;
use crate::theme::{Palette, blend, faded, laid_over};
use gpui::{
    AnyElement, BorderStyle, Bounds, BoxShadow, Context, Corners, MouseButton, Pixels, Role,
    ScrollDelta, SharedString, Window, fill, point, prelude::*, px, quad, size, transparent_black,
};
use recto_document::PageSize;
use std::ops::Range;

const THUMB_WIDTH: f32 = 118.0;
const THUMB_HEIGHT: f32 = 167.0;
const THUMB_GAP: f32 = 14.0;
const LABEL_GAP: f32 = 6.0;
const LABEL_HEIGHT: f32 = 16.0;
const TOP_PADDING: f32 = 16.0;
const BOTTOM_PADDING: f32 = 24.0;
const RING_ROOM: f32 = 6.0;
const RING_WIDTH: f32 = 3.0;
const RING_RADIUS: f32 = 9.0;
const RING_RESPONSE: f32 = 0.38;
const HEADER_REST: f32 = TAB_HEIGHT + 10.0;
const SWITCH_TOP_BESIDE_GROUP: f32 = 21.0;
const SWITCH_TOP_BELOW_BAR: f32 = 10.0;
const SWITCH_MARGIN: f32 = 14.0;
const SWITCH_WIDTH: f32 = SIDE_WIDTH - SWITCH_MARGIN * 2.0;
const SECTION_INDENT: f32 = 12.0;
const SECTION_MARGIN: f32 = 8.0;
const SECTION_ARROW: f32 = 20.0;
const DEEPEST_INDENT: usize = 6;
const LINE: f32 = 40.0;
const FARTHEST_RING_GLIDE: f32 = 1200.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SideView {
    #[default]
    Pages,
    Contents,
    Annotations,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Thumb {
    top: f32,
    width: f32,
    height: f32,
}

#[derive(Debug)]
struct Marker {
    top: Spring,
    width: Spring,
    height: Spring,
    row: Option<usize>,
}

impl Default for Marker {
    fn default() -> Self {
        Self {
            top: Spring::with_tolerance(0.0, RING_RESPONSE, 0.2),
            width: Spring::with_tolerance(0.0, RING_RESPONSE, 0.2),
            height: Spring::with_tolerance(0.0, RING_RESPONSE, 0.2),
            row: None,
        }
    }
}

impl Marker {
    fn aim(&mut self, row: usize, top: f32, width: f32, height: f32) {
        let far = (top - self.top.value()).abs() > FARTHEST_RING_GLIDE;
        if self.row.is_none() || far {
            self.top.jump(top);
            self.width.jump(width);
            self.height.jump(height);
        } else {
            self.top.aim(top);
            self.width.aim(width);
            self.height.aim(height);
        }
        self.row = Some(row);
    }

    fn advance(&mut self, beat: Beat) -> bool {
        let mut moving = self.top.advance(beat);
        moving |= self.width.advance(beat);
        moving |= self.height.advance(beat);
        moving
    }
}

pub(super) struct Side {
    pub view: SideView,
    chosen: SideView,
    tabs: Vec<SideView>,
    switch: Spring,
    thumbs: Vec<Thumb>,
    pages: Scroller,
    sections: Scroller,
    pub contents: Contents,
    ring: Marker,
    slab: Marker,
    shown_pages: Range<usize>,
    switch_top: f32,
    below_lights: f32,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            view: SideView::Pages,
            chosen: SideView::Pages,
            tabs: vec![SideView::Pages],
            switch: Spring::share(0.0, 0.36),
            thumbs: Vec::new(),
            pages: Scroller::default(),
            sections: Scroller::default(),
            contents: Contents::default(),
            ring: Marker::default(),
            slab: Marker::default(),
            shown_pages: 0..0,
            switch_top: SWITCH_TOP_BESIDE_GROUP,
            below_lights: 0.0,
        }
    }
}

fn thumbs_of(sizes: impl Iterator<Item = PageSize>) -> Vec<Thumb> {
    let mut top = 0.0;
    sizes
        .map(|page| {
            let (width, height) = (page.width.max(1.0), page.height.max(1.0));
            let scale = (THUMB_WIDTH / width).min(THUMB_HEIGHT / height);
            let thumb = Thumb {
                top,
                width: (width * scale).max(4.0),
                height: (height * scale).max(4.0),
            };
            top += thumb.height + LABEL_GAP + LABEL_HEIGHT + THUMB_GAP;
            thumb
        })
        .collect()
}

fn thumbs_in(reader: &crate::session::Reader) -> Vec<Thumb> {
    let turns = reader.pages.turns();
    let sizes =
        (0..reader.document.page_count()).filter_map(|page| reader.document.page_size(page));
    thumbs_of(sizes.map(|size| turns.size(size)))
}

impl Side {
    pub fn shows(&self, page: usize) -> bool {
        self.view == SideView::Pages && self.shown_pages.contains(&page)
    }

    pub fn shown_pages(&self) -> Range<usize> {
        self.shown_pages.clone()
    }

    fn thumbs_height(&self) -> f32 {
        self.thumbs.last().map_or(0.0, |thumb| {
            thumb.top + thumb.height + LABEL_GAP + LABEL_HEIGHT
        })
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let mut moving = self.switch.advance(beat);
        moving |= self.ring.advance(beat);
        moving |= self.slab.advance(beat);
        moving
    }

    fn has_contents(&self) -> bool {
        !self.contents.rows().is_empty()
    }

    fn has_header(&self) -> bool {
        self.tabs.len() > 1
    }

    fn header(&self) -> f32 {
        if self.has_header() {
            self.switch_top + HEADER_REST
        } else {
            0.0
        }
    }

    fn pages_padding(&self) -> f32 {
        if self.has_header() {
            self.header() + 14.0
        } else {
            TOP_PADDING + self.below_lights
        }
    }

    fn sections_padding(&self) -> f32 {
        self.header() + 4.0
    }

    fn follow(&mut self, page: usize, open: bool) {
        let header = self.header();
        if let Some(thumb) = self.thumbs.get(page).copied()
            && self.ring.row != Some(page)
        {
            self.ring.aim(page, thumb.top, thumb.width, thumb.height);
            let top = self.pages_padding() + thumb.top;
            let from = f64::from(top - header - RING_ROOM);
            let to = f64::from(top + thumb.height + LABEL_GAP + LABEL_HEIGHT);
            if !self.pages.shows(from, to) {
                let goal = f64::from(top + thumb.height / 2.0) - self.pages.view() / 2.0;
                if open && self.view == SideView::Pages {
                    self.pages.scroll_to(goal);
                } else {
                    self.pages.jump_to(goal);
                }
            }
        }
        let row = self.contents.row_for(page);
        if let Some(row) = row {
            let padding = self.sections_padding();
            let (top, _) = self.contents.place(row);
            let first = self.slab.row.is_none();
            let changed = self.slab.row != Some(row);
            self.slab.aim(row, top, 0.0, ROW_HEIGHT);
            let from = f64::from(padding + top - header);
            let to = f64::from(padding + top + ROW_HEIGHT);
            if changed && !self.sections.shows(from, to) {
                let goal = f64::from(padding + top) - self.sections.view() / 2.0;
                if first || !open || self.view == SideView::Pages {
                    self.sections.jump_to(goal);
                } else {
                    self.sections.scroll_to(goal);
                }
            }
        } else {
            self.slab.row = None;
        }
    }
}

impl Recto {
    pub(super) fn toggle_side(&mut self, cx: &mut Context<Self>) {
        if !self.is_presenting() && (self.has_document() || self.side_open) {
            self.side_open = !self.side_open;
            cx.notify();
        }
    }

    pub(in crate::app) fn show_side(&mut self, view: SideView, cx: &mut Context<Self>) {
        self.side.view = view;
        self.side.chosen = view;
        cx.notify();
    }

    pub(super) fn refresh_contents(&mut self) {
        let Some(reader) = self
            .tabs
            .iter()
            .find(|tab| Some(tab.id) == self.current)
            .and_then(super::Tab::reader)
        else {
            self.side.thumbs.clear();
            self.side.contents = Contents::default();
            return;
        };
        self.side.thumbs = thumbs_in(reader);
        self.side.contents = Contents::of(&reader.contents);
        self.side.ring = Marker::default();
        self.side.slab = Marker::default();
        self.side.view = match self.side.chosen {
            SideView::Contents if !self.side.has_contents() => SideView::Pages,
            chosen => chosen,
        };
    }

    pub(super) fn refresh_thumbnails(&mut self) {
        if let Some(thumbs) = self
            .current_tab()
            .and_then(super::Tab::reader)
            .map(thumbs_in)
        {
            self.side.thumbs = thumbs;
            self.side.ring = Marker::default();
        }
    }

    pub(super) fn settle_side(&mut self, first: bool, window: &Window) -> bool {
        let has_annotations = self.has_annotations();
        let (view, has_contents) = (self.side.view, self.side.has_contents());
        self.side.tabs = [SideView::Pages, SideView::Contents, SideView::Annotations]
            .into_iter()
            .filter(|tab| match tab {
                SideView::Pages => true,
                SideView::Contents => has_contents,
                SideView::Annotations => has_annotations || view == SideView::Annotations,
            })
            .collect();
        let share = self
            .side
            .tabs
            .iter()
            .position(|tab| *tab == view)
            .unwrap_or_default() as f32;
        if first {
            self.side.switch.jump(share);
        } else {
            self.side.switch.aim(share);
        }
        let narrow = self.chrome.narrow.value();
        self.side.below_lights = self.casing.below_lights * (1.0 - narrow);
        self.side.switch_top =
            mix(SWITCH_TOP_BESIDE_GROUP, SWITCH_TOP_BELOW_BAR, narrow) + self.side.below_lights;
        let height = self.room(window).height - side_top(narrow);
        let pages_height = self.side.thumbs_height() + self.side.pages_padding() + BOTTOM_PADDING;
        let sections_height =
            self.side.contents.height() + self.side.sections_padding() + BOTTOM_PADDING;
        self.side
            .pages
            .measure(f64::from(pages_height), f64::from(height));
        self.side
            .sections
            .measure(f64::from(sections_height), f64::from(height));
        self.settle_list(self.side.sections_padding(), height);
        let page = self
            .current_tab()
            .and_then(super::Tab::reader)
            .map(super::super::session::Reader::page);
        if let Some(page) = page {
            self.side.follow(page, self.side_open);
        }
        let from = self.side.pages.position() as f32 - self.side.pages_padding();
        let to = from + height;
        let bottom = |thumb: &Thumb| thumb.top + thumb.height + LABEL_GAP + LABEL_HEIGHT;
        let start = self
            .side
            .thumbs
            .partition_point(|thumb| bottom(thumb) < from);
        let end = self.side.thumbs.partition_point(|thumb| thumb.top < to);
        self.side.shown_pages = if self.chrome.side.value() > 0.5 {
            start.min(end)..end
        } else {
            0..0
        };
        self.side.switch.is_moving()
            || self.side.ring.top.is_moving()
            || self.side.slab.top.is_moving()
    }

    pub(super) fn advance_side(&mut self, beat: Beat, now: std::time::Instant) -> bool {
        let mut moving = self.side.pages.advance(beat, now);
        moving |= self.side.sections.advance(beat, now);
        moving |= self.desk.list.scroller.advance(beat, now);
        let items = self
            .tabs
            .iter()
            .find(|tab| Some(tab.id) == self.current)
            .and_then(super::Tab::reader)
            .map(|reader| reader.contents.as_slice())
            .unwrap_or_default();
        moving |= self.side.contents.advance(beat, items);
        moving
    }

    pub(super) fn follow_section(&mut self, row: usize, cx: &mut Context<Self>) {
        let target = self.side.contents.rows().get(row).and_then(|section| {
            let reader = self.current_tab()?.reader()?;
            item_at(&reader.contents, &section.path)?.target.clone()
        });
        match target {
            Some(target) => self.follow(&target, cx),
            None => self.unfold_section(row, cx),
        }
    }

    pub(super) fn unfold_section(&mut self, row: usize, cx: &mut Context<Self>) {
        let items = self
            .tabs
            .iter()
            .find(|tab| Some(tab.id) == self.current)
            .and_then(super::Tab::reader)
            .map(|reader| reader.contents.as_slice())
            .unwrap_or_default();
        self.side.contents.toggle(row, items);
        cx.notify();
    }

    fn scroll_side(&mut self, delta: ScrollDelta, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let scroller = match self.side.view {
            SideView::Pages => &mut self.side.pages,
            SideView::Contents => &mut self.side.sections,
            SideView::Annotations => &mut self.desk.list.scroller,
        };
        match delta {
            ScrollDelta::Pixels(distance) => scroller.drag_by(-f64::from(distance.y.as_f32()), now),
            ScrollDelta::Lines(lines) => scroller.roll_by(-f64::from(lines.y * LINE)),
        }
        cx.notify();
    }

    pub(super) fn side(
        &mut self,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.chrome.side.value();
        if shown < 0.5 {
            return None;
        }
        let palette = scene.palette;
        let top = side_top(scene.narrow);
        let bounds = Rect::new(
            window.pixel_snap(px(shown - SIDE_WIDTH)).as_f32(),
            top,
            SIDE_WIDTH,
            scene.room.height - top,
        );
        let casing = self.casing;
        let switch = self.side.switch.value();
        let mut views = Vec::new();
        for (index, tab) in self.side.tabs.clone().into_iter().enumerate() {
            let away = index as f32 - switch;
            if away.abs() > 0.99 {
                continue;
            }
            views.push(match tab {
                SideView::Pages => self.thumbnails(bounds, -away, palette, window, cx),
                SideView::Contents => self.sections(bounds, away, palette, window, cx),
                SideView::Annotations => self.annotation_list(
                    bounds,
                    away * SIDE_WIDTH,
                    self.side.sections_padding(),
                    palette,
                    window,
                    cx,
                ),
            });
        }
        let header = self
            .side
            .has_header()
            .then(|| self.side_switch(palette, window, cx));
        Some(
            place(bounds)
                .id("side")
                .occlude()
                .overflow_hidden()
                .on_scroll(cx.listener(|app, event: &gpui::ScrollEvent, _, cx| {
                    app.scroll_side(event.delta, cx);
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|app, event: &gpui::MouseDownEvent, window, cx| {
                        if app.is_on_handle(event.position) {
                            app.take_window(event, window, cx);
                        }
                    }),
                )
                .on_mouse_move(cx.listener(|app, event, window, _| {
                    app.move_window(event, window);
                }))
                .child(drawing(move |bounds, window, _| {
                    let mut corners = casing.corner_radii();
                    corners.top_right = px(0.0);
                    corners.bottom_right = px(0.0);
                    if top > 0.0 {
                        corners.top_left = px(0.0);
                    }
                    window.paint_quad(fill(bounds, palette.side).corner_radii(corners));
                }))
                .children(views)
                .children(header)
                .child(drawing(move |bounds, window, _| {
                    let width = px(1.0 / window.scale_factor());
                    let line = Bounds {
                        origin: point(bounds.right() - width, bounds.top()),
                        size: size(width, bounds.size.height),
                    };
                    window.paint_quad(fill(line, palette.line));
                }))
                .into_any_element(),
        )
    }

    fn side_switch(
        &mut self,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let share = self.side.switch.value();
        let scrolled = match self.side.view {
            SideView::Pages => self.side.pages.position(),
            SideView::Contents => self.side.sections.position(),
            SideView::Annotations => self.desk.list.scroller.position(),
        };
        let line = unit(scrolled as f32 / 12.0);
        let tabs = self.side.tabs.clone();
        let half = SWITCH_WIDTH / tabs.len().max(1) as f32;
        let (switch_top, header) = (self.side.switch_top, self.side.header());
        let texts = self.texts;
        let mut buttons = Vec::new();
        for (index, tab) in tabs.into_iter().enumerate() {
            let chosen = unit(1.0 - (share - index as f32).abs());
            let (control, label, icon) = match tab {
                SideView::Pages => (Control::ShowPages, texts.sidebar_pages(), Icon::Pages),
                SideView::Contents => (
                    Control::ShowContents,
                    texts.sidebar_contents(),
                    Icon::Contents,
                ),
                SideView::Annotations => (
                    Control::Edit(EditControl::ShowAnnotations),
                    texts.sidebar_annotations(),
                    Icon::Highlighter,
                ),
            };
            let color = blend(
                laid_over(palette.second, palette.side),
                laid_over(palette.ink, palette.side),
                chosen,
            );
            let what = Touchable {
                role: Role::Tab,
                rect: Rect::new(
                    SWITCH_MARGIN + half * index as f32,
                    switch_top,
                    half,
                    TAB_HEIGHT,
                ),
                radius: 9.0,
                glow: false,
                contained: true,
                zone: Zone::Side,
                ..Touchable::round(control, label, 0.0, 0.0)
            };
            let element = self
                .touchable(
                    what,
                    move |bounds, _, window, _| {
                        Stamp {
                            scale: 0.9,
                            ..Stamp::new(icon, color)
                        }
                        .paint(bounds.center(), window);
                    },
                    window,
                    cx,
                )
                .aria_selected(chosen > 0.5);
            buttons.push(element);
        }
        place(Rect::new(0.0, 0.0, SIDE_WIDTH, header))
            .occlude()
            .child(drawing(move |bounds, window, _| {
                window.paint_quad(fill(bounds, palette.side));
                let hairline = px(1.0 / window.scale_factor());
                let edge = Bounds {
                    origin: point(bounds.left(), bounds.bottom() - hairline),
                    size: size(bounds.size.width, hairline),
                };
                window.paint_quad(fill(edge, faded(palette.line, line)));
                let slab = Bounds {
                    origin: bounds.origin + point(px(SWITCH_MARGIN + half * share), px(switch_top)),
                    size: size(px(half), px(TAB_HEIGHT)),
                };
                window.paint_quad(fill(slab, faded(palette.press, 0.8)).corner_radii(px(9.0)));
            }))
            .children(buttons)
            .into_any_element()
    }

    fn thumbnails(
        &mut self,
        side: Rect,
        gone: f32,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shift = -gone * SIDE_WIDTH;
        let top = self.side.pages_padding() - self.side.pages.position() as f32;
        let current = self.side.ring.row;
        let ring = (
            self.side.ring.top.value(),
            self.side.ring.width.value(),
            self.side.ring.height.value(),
        );
        let mut thumbs = Vec::new();
        for page in self.side.shown_pages() {
            let Some(thumb) = self.side.thumbs.get(page).copied() else {
                continue;
            };
            let picture = self
                .current_tab()
                .and_then(super::Tab::reader)
                .and_then(|reader| reader.turned_picture(&reader.renderer.thumbnail(page)?));
            let is_current = current == Some(page);
            let face = if is_current {
                Face::STRONG_NUMBER
            } else {
                Face::NUMBER
            };
            let number = Lettering::shape((page + 1).to_string(), face.sized(12.0), window);
            let color = if is_current {
                palette.ink
            } else {
                palette.second
            };
            let what = Touchable {
                role: Role::ListItem,
                rect: Rect::new(
                    (SIDE_WIDTH - THUMB_WIDTH) / 2.0,
                    top + thumb.top,
                    THUMB_WIDTH,
                    thumb.height + LABEL_GAP + LABEL_HEIGHT,
                ),
                radius: 8.0,
                glow: false,
                tip: false,
                zone: Zone::Side,
                ..Touchable::round(
                    Control::Thumbnail(page),
                    SharedString::from(self.texts.page_label(page + 1)),
                    0.0,
                    0.0,
                )
            };
            let element = self
                .touchable(
                    what,
                    move |bounds, _, window, _| {
                        let sheet = window.pixel_snap_bounds(Bounds {
                            origin: point(bounds.center().x - px(thumb.width / 2.0), bounds.top()),
                            size: size(px(thumb.width), px(thumb.height)),
                        });
                        paint_sheet(sheet, &palette, window);
                        if let Some(picture) = picture {
                            let _ = window.paint_image(
                                sheet,
                                sheet,
                                Corners::all(px(3.0)),
                                picture,
                                0,
                                false,
                            );
                        }
                        let left = bounds.center().x - px(number.width() / 2.0);
                        let middle = sheet.bottom() + px(LABEL_GAP + LABEL_HEIGHT / 2.0);
                        number.paint(left, middle, Ink::new(color), window);
                    },
                    window,
                    cx,
                )
                .aria_selected(is_current);
            thumbs.push(element);
        }
        place(Rect::new(shift, 0.0, SIDE_WIDTH, side.height))
            .id("thumbnails")
            .role(Role::List)
            .aria_label(self.texts.sidebar_pages())
            .children(thumbs)
            .child(drawing(move |bounds, window, _| {
                let (ring_top, width, height) = ring;
                if current.is_none() {
                    return;
                }
                let area = Bounds {
                    origin: point(
                        bounds.left() + px((SIDE_WIDTH - width) / 2.0 - RING_ROOM),
                        bounds.top() + px(top + ring_top - RING_ROOM),
                    ),
                    size: size(px(width + RING_ROOM * 2.0), px(height + RING_ROOM * 2.0)),
                };
                window.paint_quad(quad(
                    area,
                    Corners::all(px(RING_RADIUS)),
                    transparent_black(),
                    px(RING_WIDTH),
                    faded(palette.accent, 1.0),
                    BorderStyle::Solid,
                ));
            }))
            .into_any_element()
    }

    fn sections(
        &mut self,
        side: Rect,
        gone: f32,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shift = gone * SIDE_WIDTH;
        let top = self.side.sections_padding() - self.side.sections.position() as f32;
        let visible = self.side.contents.between(-top, side.height - top);
        let slab = self.side.slab.row.map(|_| self.side.slab.top.value());
        let current = self.side.slab.row;
        let mut rows = Vec::new();
        for row in visible {
            let Some(section) = self.side.contents.rows().get(row).cloned() else {
                continue;
            };
            let (y, share) = self.side.contents.place(row);
            let indent = section.depth.min(DEEPEST_INDENT) as f32 * SECTION_INDENT;
            let left = SECTION_MARGIN + indent;
            let is_current = current == Some(row);
            let face = if is_current {
                Face::STRONG
            } else {
                Face::PLAIN
            };
            let title = Lettering::shape(section.title.clone(), face, window);
            let is_cut =
                title.width() > SIDE_WIDTH - SECTION_MARGIN * 2.0 - indent - SECTION_ARROW - 6.0;
            let what = Touchable {
                role: Role::TreeItem,
                rect: Rect::new(
                    SECTION_MARGIN,
                    top + y,
                    SIDE_WIDTH - SECTION_MARGIN * 2.0,
                    ROW_HEIGHT,
                ),
                radius: 7.0,
                tip: is_cut,
                contained: true,
                glow: !is_current,
                zone: Zone::Side,
                ..Touchable::round(Control::Section(row), section.title.clone(), 0.0, 0.0)
            }
            .arriving(share, share > 0.6);
            let element = self
                .touchable(
                    what,
                    move |bounds, _, window, _| {
                        let ink = Ink::new(palette.ink).at(share);
                        let start = indent + SECTION_ARROW;
                        let room = bounds.size.width.as_f32() - start - 6.0;
                        let ink = if is_cut { ink.fading(room, 18.0) } else { ink };
                        title.paint(bounds.left() + px(start), bounds.center().y, ink, window);
                    },
                    window,
                    cx,
                )
                .aria_level(section.depth + 1)
                .aria_expanded(section.is_open)
                .aria_selected(is_current);
            rows.push(element.into_any_element());
            if section.has_children {
                let openness = self.side.contents.openness(row);
                let label = if section.is_open {
                    self.texts.sidebar_collapse()
                } else {
                    self.texts.sidebar_expand()
                };
                let what = Touchable {
                    rect: Rect::new(
                        left,
                        top + y + (ROW_HEIGHT - SECTION_ARROW) / 2.0,
                        SECTION_ARROW,
                        SECTION_ARROW,
                    ),
                    radius: SECTION_ARROW / 2.0,
                    tip: false,
                    zone: Zone::Side,
                    ..Touchable::round(Control::Unfold(row), label, 0.0, 0.0)
                }
                .arriving(share, share > 0.6);
                let arrow = self.touchable(
                    what,
                    move |bounds, _, window, _| {
                        Stamp {
                            scale: 0.72,
                            opacity: share,
                            turn: openness * 90.0,
                            ..Stamp::new(Icon::Chevron, palette.second)
                        }
                        .paint(bounds.center(), window);
                    },
                    window,
                    cx,
                );
                rows.push(arrow.into_any_element());
            }
        }
        place(Rect::new(shift, 0.0, SIDE_WIDTH, side.height))
            .id("sections")
            .role(Role::Tree)
            .aria_label(self.texts.sidebar_contents())
            .child(drawing(move |bounds, window, _| {
                if let Some(slab) = slab {
                    let area = Bounds {
                        origin: bounds.origin + point(px(SECTION_MARGIN), px(top + slab)),
                        size: size(px(SIDE_WIDTH - SECTION_MARGIN * 2.0), px(ROW_HEIGHT)),
                    };
                    window.paint_quad(fill(area, faded(palette.press, 0.8)).corner_radii(px(7.0)));
                }
            }))
            .children(rows)
            .into_any_element()
    }
}

fn paint_sheet(sheet: Bounds<Pixels>, palette: &Palette, window: &mut Window) {
    let corners = Corners::all(px(3.0));
    window.paint_drop_shadows(
        sheet,
        corners,
        &[
            BoxShadow::new(px(0.0), px(2.0), faded(palette.shade, 1.0))
                .blur_radius(px(3.0))
                .spread_radius(px(-2.0)),
            BoxShadow::new(px(0.0), px(0.0), faded(palette.edge, 1.0)).spread_radius(px(0.5)),
        ],
    );
    window.paint_quad(fill(sheet, palette.paper).corner_radii(corners));
}
