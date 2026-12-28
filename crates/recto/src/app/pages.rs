use super::casing::Casing;
use super::edit::overlay::Easel;
use super::frame::Scene;
use super::parts::{drawing, place};
use super::{Finding, Recto};
use crate::arrangement::PIXELS_PER_POINT;
use crate::chrome::{BAR_HEIGHT, FOOT_HEIGHT, FOOT_MARGIN, PALETTE_WIDTH, Rect};
use crate::glass::{Backdrop, Sheet, SoftPicture, blur_of};
use crate::history::Sight;
use crate::markup::inks::dark_page;
use crate::markup::spot::PageSpot;
use crate::patches::Inks;
use crate::session::{Picture, Reader, Tab};
use crate::theme::{DARK, LIGHT, Palette, blend, faded};
use crate::turned::Seen;
use crate::turns::Turns;
use crate::viewport::{Frame, Spot};
use crate::whirl::{Band, Unturned, paint_bands};
use gpui::{
    AnyElement, Bounds, BoxShadow, Context, Corners, MouseMoveEvent, MouseUpEvent, PathBuilder,
    Pixels, Role, ScrollDelta, TouchPhase, Window, fill, point, prelude::*, px, size,
};
use recto_document::{PagePoint, PageRect};
use recto_render::{Failure, Glass, PageArea, PageState, Placement, Rgb, View};
use recto_text::{Likeness, TextQuad};
use std::time::{Duration, Instant};

const DROPPED_PER_FRAME: usize = 4;
const SATURATION: f32 = 1.7;
const WHEEL_LINE: f64 = 36.0;
const WHEEL_ZOOM: f64 = 1.1;
const DRAG_ZOOM: f64 = 0.0022;
const SMALLEST_PINCH: f64 = 0.05;
const LARGEST_PINCH: f64 = 50.0;
const SCREENS_AHEAD: f64 = 1.5;
const SCREENS_BEHIND: f64 = 0.75;
const GLASS_MARGIN: f32 = 24.0;
const GLASS_AHEAD: f32 = 320.0;
const REDRAW_AFTER: Duration = Duration::from_millis(70);
const TOLERATED_STRETCH: f64 = 1.6;
const SMALLEST_THUMBNAIL: u32 = 256;
const SELECTION_STRENGTH: f32 = 0.3;
const CURRENT_HIT: u32 = 0xffab2e;
const TEXT_ON_CURRENT_HIT: u32 = 0x1a1a1a;
const JOINED_WITHIN: f32 = 0.2;
const NEARLY_STRAIGHT: f32 = 0.12;
const SIMILAR_STRENGTH: f32 = 0.35;
const SIMILAR_LINE: f32 = 2.0;
const COVERING_STRENGTH: f32 = 0.45;
const MOST_CUT_OUT_HITS: usize = 1500;

type FourCorners = [gpui::Point<Pixels>; 4];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Outline {
    Straight(Bounds<Pixels>),
    Slanted(FourCorners),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Hit {
    outline: Outline,
    foot: [gpui::Point<Pixels>; 2],
    is_current: bool,
    is_similar: bool,
}

impl Outline {
    fn of(mark: &Mark, spot: &PageSpot) -> Self {
        match mark.area {
            Area::Straight(area) => Self::Straight(spot.window_area(area)),
            Area::Slanted(quad) => Self::Slanted(
                quad.corners()
                    .map(|corner| spot.window_point(corner.x, corner.y)),
            ),
        }
    }

    fn bounds(&self) -> Bounds<Pixels> {
        match self {
            Self::Straight(bounds) => *bounds,
            Self::Slanted([first, rest @ ..]) => rest
                .iter()
                .fold(Bounds::from_corners(*first, *first), |sum, corner| {
                    sum.union(&Bounds::from_corners(*corner, *corner))
                }),
        }
    }
}

#[derive(Clone)]
pub(super) struct PageSheet {
    pub page: usize,
    pub bounds: Bounds<Pixels>,
    pub pictures: Vec<(Bounds<Pixels>, Picture)>,
    soft: Vec<SoftPicture>,
    hits: Vec<Hit>,
    selected: Vec<Bounds<Pixels>>,
    slanted: Vec<FourCorners>,
    pub failure: Option<Failure>,
    pub complete: bool,
    pub spot: PageSpot,
    opacity: f32,
    rounded: Option<(Casing, Bounds<Pixels>)>,
    whirling: Option<Vec<Band>>,
    landing: f32,
}

pub fn thumbnail_edge(scale: f32) -> u32 {
    ((167.0 * scale).ceil() as u32).max(SMALLEST_THUMBNAIL)
}

fn rgb_of(color: gpui::Rgba) -> Rgb {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgb::new(byte(color.r), byte(color.g), byte(color.b))
}

fn color_of(color: Rgb) -> gpui::Rgba {
    let share = |value: u8| f32::from(value) / 255.0;
    gpui::Rgba {
        r: share(color.red),
        g: share(color.green),
        b: share(color.blue),
        a: 1.0,
    }
}

struct Placing {
    left: f32,
    top: f32,
    scale: f32,
    dark: bool,
    rounded: Option<(Casing, Bounds<Pixels>)>,
}

impl Placing {
    fn view(&self, frame: Frame) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(self.left), px(self.top)),
            size: size(px(frame.width as f32), px(frame.height as f32)),
        }
    }

    fn spot(&self, reader: &Reader, page: usize) -> Option<PageSpot> {
        let (origin, zoom) = reader.viewport.shown_origin(page, &reader.pages);
        self.spot_at(reader, page, origin, zoom)
    }

    fn centered(&self, reader: &Reader, page: usize) -> Option<PageSpot> {
        let (origin, zoom) = reader.viewport.centered_origin(page, &reader.pages);
        self.spot_at(reader, page, origin, zoom)
    }

    fn resting(&self, reader: &Reader, page: usize) -> Option<PageSpot> {
        let origin = reader.viewport.page_origin(page, &reader.pages);
        self.spot_at(reader, page, origin, reader.viewport.zoom())
    }

    fn snapped(&self, value: f64) -> f32 {
        ((value * f64::from(self.scale)).round() / f64::from(self.scale)) as f32
    }

    fn spot_at(&self, reader: &Reader, page: usize, origin: Spot, zoom: f64) -> Option<PageSpot> {
        Some(PageSpot {
            origin: point(
                px(self.snapped(origin.x) + self.left),
                px(self.snapped(origin.y) + self.top),
            ),
            per_point: (zoom * PIXELS_PER_POINT) as f32,
            turns: reader.pages.turns(),
            size: reader.document.page_size(page)?,
            dark: self.dark,
        })
    }

    fn whole(&self, spot: &PageSpot) -> Bounds<Pixels> {
        let shown = spot.turns.size(spot.size);
        let edge = |points: f32| px(self.snapped(f64::from(points * spot.per_point).max(1.0)));
        Bounds {
            origin: spot.origin,
            size: size(edge(shown.width), edge(shown.height)),
        }
    }
}

fn bounds_of(rect: Rect) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(rect.x), px(rect.y)),
        size: size(px(rect.width), px(rect.height)),
    }
}

impl Reader {
    pub(super) fn turned_picture(&self, picture: &Picture) -> Option<Picture> {
        match self.turned.see(picture) {
            Seen::Ready(turned) => Some(turned),
            Seen::Waiting => None,
            Seen::Missing => {
                self.unturned.borrow_mut().push(picture.clone());
                None
            }
        }
    }

    fn turn_ahead(&self, upcoming: &[PageArea]) {
        if self.pages.turns() == Turns::None {
            return;
        }
        for area in upcoming {
            for placement in self.renderer.pictures(*area).placements {
                self.turned_picture(&placement.image);
            }
        }
    }

    fn turned_placements(
        &self,
        page: usize,
        placements: Vec<Placement<Picture>>,
    ) -> (Vec<(PageRect, Picture)>, bool) {
        let count = placements.len();
        let ready: Vec<_> = placements
            .into_iter()
            .filter_map(|placement| Some((placement.area, self.turned_picture(&placement.image)?)))
            .collect();
        let waits = ready.len() < count;
        (self.turned.placed(page, ready, waits), waits)
    }

    fn settle_drawn_zoom(&mut self, now: Instant) -> bool {
        let zoom = self.viewport.zoom();
        if self.viewport.is_zooming() {
            self.drawn_zoom = self.viewport.target_zoom();
            self.last_zoom = zoom;
            return false;
        }
        if self.last_zoom != zoom {
            self.last_zoom = zoom;
            self.zoom_changed_at = Some(now);
        }
        if self.drawn_zoom == zoom {
            self.zoom_changed_at = None;
            return false;
        }
        let rested = self
            .zoom_changed_at
            .is_none_or(|changed| now.saturating_duration_since(changed) >= REDRAW_AFTER);
        let stretch = (zoom / self.drawn_zoom).max(self.drawn_zoom / zoom);
        if rested || stretch > TOLERATED_STRETCH {
            self.drawn_zoom = zoom;
            return false;
        }
        true
    }

    fn note_direction(&mut self) {
        let depth = self.viewport.position().y;
        if (depth - self.last_depth).abs() > 0.01 {
            self.heads_down = depth > self.last_depth;
            self.last_depth = depth;
        }
    }
}

impl Recto {
    pub(super) fn apply_page_colors(&self, reader: &Reader) {
        let dark = self.chrome.paper.target() > 0.5;
        reader.renderer.set_colors(dark.then(dark_page));
    }

    fn glass_places(&self, scene: &Scene, window: &Window) -> Vec<Rect> {
        let room = scene.room;
        let mut places = self.desk_glass(scene, window);
        if scene.away < 1.0 {
            places.push(Rect::new(0.0, 0.0, room.width, BAR_HEIGHT + 8.0));
        }
        if self.chrome.foot.value() > 0.0 || self.chrome.foot.target() > 0.0 {
            let height = FOOT_HEIGHT + FOOT_MARGIN;
            places.push(Rect::new(0.0, room.height - height, room.width, height));
        }
        if self.chrome.kit.is_visible() || self.chrome.kit.is_open() {
            let width = PALETTE_WIDTH + 14.0;
            places.push(Rect::new(room.width - width, 0.0, width, room.height));
        }
        if self.panel.is_open() || self.chrome.menu.value() > 0.0 {
            places.push(self.panel.goal());
        }
        if self.quick_open
            && let Some(anchor) = self.quick
        {
            places.push(Rect::new(
                anchor.x + anchor.width / 2.0 - 145.0,
                anchor.y - 60.0,
                290.0,
                anchor.height + 130.0,
            ));
        }
        if self.link_open {
            let anchor = self.link_anchor;
            places.push(Rect::new(
                anchor.x + anchor.width / 2.0 - 200.0,
                anchor.y - 260.0,
                400.0,
                anchor.height + 520.0,
            ));
        }
        places
    }

    pub(super) fn prepare_pages(
        &mut self,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<PageSheet> {
        let evicted: Vec<_> = self
            .tabs
            .iter()
            .filter_map(Tab::reader)
            .flat_map(|reader| {
                let evicted = reader.renderer.take_evicted();
                let turned: Vec<_> = evicted
                    .iter()
                    .filter_map(|picture| reader.turned.drop_of(picture))
                    .collect();
                let shown = reader.viewport.shown_pages(&reader.pages);
                let outdated = reader.turned.take_outdated(|page| shown.contains(&page));
                evicted.into_iter().chain(turned).chain(outdated)
            })
            .collect();
        let kept = self.unneeded.len().saturating_sub(DROPPED_PER_FRAME);
        let unneeded = self.unneeded.split_off(kept);
        if kept > 0 {
            window.request_animation_frame();
        }
        let turned = self.landing.take_unused();
        for image in evicted.into_iter().chain(unneeded).chain(turned) {
            cx.drop_image(image, Some(window));
        }
        let now = cx.background_executor().now();
        let placing = self.placing(window);
        self.sight = Some(Sight {
            scale: placing.scale,
            has_dark_pages: placing.dark,
        });
        let glass_places = self.glass_places(scene, window);
        let casing = self.casing;
        let leaving = self
            .presentation
            .as_ref()
            .and_then(|presentation| presentation.leaving);
        let thumbnails: Vec<_> = self.side.shown_pages().collect();
        let blur = blur_of(self.preferences.frost) * placing.scale;
        let canvas = if self.chrome.dark.target() > 0.5 {
            DARK.canvas
        } else {
            LIGHT.canvas
        };
        let hides_selection = self.desk.marking.is_some();
        let Some(reader) = self.current_tab_mut().and_then(Tab::reader_mut) else {
            return Vec::new();
        };
        let waits = reader.settle_drawn_zoom(now);
        reader.note_direction();
        let (reader, placing) = (&*reader, &placing);
        let visible = reader.viewport.visible_pages(&reader.pages);
        let draw_scale = (reader.drawn_zoom * PIXELS_PER_POINT) as f32 * placing.scale;
        let areas_between = |from: f64, to: f64| -> Vec<PageArea> {
            let frame = reader.viewport.frame();
            let window_part = Bounds::from_corners(
                point(px(placing.left), px(placing.top + from as f32)),
                point(
                    px(placing.left + frame.width as f32),
                    px(placing.top + to as f32),
                ),
            );
            reader
                .viewport
                .pages_between(from, to, &reader.pages)
                .filter_map(|page| {
                    let spot = placing.resting(reader, page)?;
                    Some(PageArea {
                        page,
                        area: spot.page_area(placing.whole(&spot).intersect(&window_part)),
                        scale: draw_scale,
                    })
                })
                .collect()
        };
        let height = reader.viewport.frame().height;
        let ahead = areas_between(height, height * (1.0 + SCREENS_AHEAD));
        let behind = areas_between(-height * SCREENS_BEHIND, 0.0);
        let far_behind = areas_between(-height * SCREENS_AHEAD, 0.0);
        let near_ahead = areas_between(height, height * (1.0 + SCREENS_BEHIND));
        let upcoming = if reader.heads_down {
            [ahead, behind].concat()
        } else {
            let mut above = far_behind;
            above.reverse();
            [above, near_ahead].concat()
        };
        reader.turn_ahead(&upcoming);
        if let Some(recognition) = &reader.recognition {
            recognition.look_at(visible.clone());
        }
        let glass_areas = |grow: f32, down: f32| -> Vec<PageArea> {
            visible
                .clone()
                .flat_map(|page| {
                    glass_places.iter().filter_map(move |place| {
                        let spot = placing.resting(reader, page)?;
                        let mut wanted = bounds_of(*place).dilate(px(GLASS_MARGIN));
                        wanted.origin += casing.origin();
                        wanted.size.height += px(grow);
                        wanted.origin.y += px(down);
                        let whole = placing.whole(&spot).dilate(px(blur));
                        let shared = whole.intersect(&wanted);
                        (!shared.is_empty()).then(|| PageArea {
                            page,
                            area: spot.page_area(shared),
                            scale: draw_scale,
                        })
                    })
                })
                .collect()
        };
        let behind_glass = glass_areas(0.0, 0.0);
        let soon_behind_glass = if reader.heads_down {
            glass_areas(GLASS_AHEAD, 0.0)
        } else {
            glass_areas(GLASS_AHEAD, -GLASS_AHEAD)
        };
        reader.renderer.show(View {
            visible: areas_between(0.0, height),
            upcoming,
            thumbnails,
            thumbnail_edge: thumbnail_edge(placing.scale),
            fills_idle_time: true,
            glass: Glass {
                behind: behind_glass.clone(),
                upcoming: soon_behind_glass,
                canvas: rgb_of(canvas),
                blur_pixels: blur,
                saturation: SATURATION,
            },
        });
        let mut sheets = Vec::new();
        let gathering = Gathering {
            placing,
            scale: draw_scale,
            behind_glass: &behind_glass,
            hides_selection,
        };
        if let Some(leaving) = leaving
            && let Some(spot) = placing.centered(reader, leaving)
        {
            sheets.extend(gathering.sheet(reader, leaving, spot));
        }
        for page in reader.viewport.shown_pages(&reader.pages) {
            if let Some(spot) = placing.spot(reader, page) {
                sheets.extend(gathering.sheet(reader, page, spot));
            }
        }
        if waits {
            window.request_animation_frame();
        }
        for sheet in &mut sheets {
            match &sheet.whirling {
                Some(bands) => self.landing.keep(sheet.page, sheet.bounds.center(), bands),
                None => sheet.landing = self.landing.share_of(sheet.page),
            }
        }
        self.turn_missing_pictures(cx);
        self.prepare_text(visible, cx);
        self.fully_drawn = !sheets.is_empty() && sheets.iter().all(|sheet| sheet.complete);
        self.follow_drawn_pages(&sheets, cx);
        let arrived = sheets.last().is_some_and(|sheet| sheet.complete);
        self.settle_slide(arrived, now);
        self.fade_slides(&mut sheets);
        sheets
    }

    fn placing(&self, window: &Window) -> Placing {
        Placing {
            left: self.casing.left + self.chrome.side.value(),
            top: self.casing.top,
            scale: window.scale_factor(),
            dark: self.has_dark_pages(),
            rounded: self.casing.is_floating().then(|| {
                let room = self.room(window);
                let mut root = bounds_of(Rect::new(0.0, 0.0, room.width, room.height));
                root.origin = self.casing.origin();
                (self.casing, root)
            }),
        }
    }

    pub(super) fn pages_to_turn(&self, window: &Window) -> Option<Unturned> {
        let reader = self.current_tab().and_then(Tab::reader)?;
        let placing = self.placing(window);
        let view = placing.view(reader.viewport.frame());
        let shown = reader.viewport.shown_pages(&reader.pages);
        let around =
            shown.first()?.saturating_sub(1)..=(shown.last()? + 1).min(reader.pages.last_page());
        let mut unturned = Unturned::new(view, Palette::between(self.chrome.paper.value()).paper);
        for page in around {
            let spot = placing.spot(reader, page)?;
            let whole = placing.whole(&spot);
            let seen = reader.renderer.pictures(PageArea {
                page,
                area: spot.page_area(whole),
                scale: (reader.drawn_zoom * PIXELS_PER_POINT) as f32 * placing.scale,
            });
            let pictures = seen
                .placements
                .into_iter()
                .filter_map(|placement| {
                    let picture = reader.turned_picture(&placement.image)?;
                    Some((spot.window_area(placement.area), picture))
                })
                .collect();
            unturned.add(page, whole, pictures);
        }
        Some(unturned)
    }

    fn fade_slides(&self, sheets: &mut [PageSheet]) {
        let share = self.chrome.slide.value();
        let has_two = self
            .presentation
            .as_ref()
            .is_some_and(|presentation| presentation.leaving.is_some());
        if let ([leaving, .., arriving], true) = (sheets, has_two) {
            arriving.opacity = share;
            if leaving.bounds != arriving.bounds {
                leaving.opacity = 1.0 - share;
            }
        }
    }

    pub(super) fn turn_missing_pictures(&self, cx: &mut Context<Self>) {
        let Some(reader) = self.current_tab().and_then(Tab::reader) else {
            return;
        };
        let missing = reader.unturned.take();
        if missing.is_empty() {
            return;
        }
        let turned = reader.turned.clone();
        let turning = cx.background_executor().spawn(async move {
            for picture in missing {
                turned.turn(&picture);
            }
        });
        cx.spawn(async move |app, cx| {
            turning.await;
            let _ = app.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    pub(super) fn backdrop(&self, sheets: &[PageSheet], scene: &Scene) -> Backdrop {
        Backdrop {
            canvas: scene.palette.canvas,
            paper: scene.palette.paper,
            blur: blur_of(self.preferences.frost),
            sheets: sheets
                .iter()
                .map(|sheet| Sheet {
                    area: sheet.bounds,
                    pictures: sheet.soft.clone(),
                })
                .collect(),
        }
    }

    pub(super) fn pages(
        &mut self,
        sheets: Vec<PageSheet>,
        scene: &Scene,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = scene.palette;
        let side = self.chrome.side.value();
        let bounds = Rect::new(side, 0.0, scene.room.width - side, scene.room.height);
        let mut failures = Vec::new();
        for sheet in &sheets {
            if let Some(failure) = sheet.failure {
                let area = Rect::new(
                    sheet.bounds.left().as_f32() - side - self.casing.left,
                    sheet.bounds.top().as_f32() - self.casing.top,
                    sheet.bounds.size.width.as_f32(),
                    sheet.bounds.size.height.as_f32(),
                );
                failures.extend(self.page_failure(sheet.page, failure, area, scene, window, cx));
            }
        }
        let mut spoken = self.spoken_pages(&sheets, side, window);
        if window.is_a11y_active() {
            for sheet in &sheets {
                spoken.extend(self.spoken_fields(sheet.page, side, cx));
            }
        }
        let written = self.written_on_pages(side, window, cx);
        let label = self
            .current_tab()
            .and_then(Tab::reader)
            .map(|reader| {
                self.texts
                    .page_position(reader.page() + 1, reader.pages.page_count())
            })
            .unwrap_or_default();
        let app = cx.entity();
        let patches = self.patches.clone();
        let whole = Rect::new(0.0, 0.0, bounds.width, bounds.height);
        let is_changing_slides = sheets.iter().any(|sheet| sheet.opacity < 1.0);
        let (sheets, slides) = if is_changing_slides {
            (Vec::new(), sheets)
        } else {
            (sheets, Vec::new())
        };
        let landing = self.landing.share();
        let landed: Vec<_> = sheets
            .iter()
            .filter(|sheet| sheet.landing > 0.0)
            .flat_map(|sheet| self.landing.bands_at(sheet.page, sheet.bounds.center()))
            .collect();
        let easel = Easel {
            overlays: self.overlays(&sheets),
            palette,
            stamps: self.desk.stamps.clone(),
            app: app.clone(),
        };
        let hit_paper = if self.chrome.paper.value() > 0.5 {
            (DARK.paper, faded_ink())
        } else {
            (LIGHT.paper, gpui::rgb(0x000000))
        };
        let shown = self.chrome.arrival.value();
        let focused = self.focus.is_focused(window)
            && window.last_input_was_keyboard()
            && self.shows_page_focus;
        place(bounds)
            .id("pages")
            .role(Role::Document)
            .aria_label(label)
            .key_context(self.pages_context())
            .track_focus(&self.focus)
            .cursor(self.cursor_on_page())
            .on_scroll(cx.listener(|app, event: &gpui::ScrollEvent, _, cx| {
                app.scroll_pages(event, cx);
            }))
            .on_pinch(cx.listener(|app, event: &gpui::PinchEvent, _, cx| {
                app.pinch_pages(event, cx);
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|app, event, window, cx| app.press_page(event, window, cx)),
            )
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(|app, _, _, cx| {
                    if app.is_presenting() {
                        app.step_slide(-1, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|app, event: &MouseMoveEvent, _, cx| {
                if app.drag.is_none() && !app.is_presenting() {
                    app.look_under(event.position, cx);
                }
            }))
            .child(place(whole).opacity(shown.clamp(0.0, 1.0)).child(drawing(
                move |area, window, cx| {
                    let mut patches = patches.borrow_mut();
                    let hits: usize = sheets.iter().map(|sheet| sheet.hits.len()).sum();
                    let keeps_text = hits <= MOST_CUT_OUT_HITS;
                    for sheet in &sheets {
                        paint_page(
                            sheet,
                            area,
                            &palette,
                            hit_paper,
                            keeps_text,
                            &mut patches,
                            window,
                        );
                    }
                    easel.paint(area, &mut patches, window, cx);
                    patches.sweep(window, cx);
                    if focused {
                        super::parts::paint_ring(area, -3.0, 9.0, &palette, window);
                    }
                    follow_drag(app, window);
                },
            )))
            .children(written)
            .children((!landed.is_empty()).then(|| {
                let cover = drawing(move |_, window, _| paint_bands(&landed, window));
                place(whole).opacity(landing).child(cover)
            }))
            .children(slides.into_iter().map(|slide| {
                let patches = self.patches.clone();
                let opacity = slide.opacity;
                place(whole)
                    .opacity(opacity)
                    .child(drawing(move |area, window, _| {
                        let patches = &mut patches.borrow_mut();
                        paint_page(&slide, area, &palette, hit_paper, true, patches, window);
                    }))
            }))
            .children(failures)
            .children(spoken)
            .into_any_element()
    }

    fn spoken_pages(&self, sheets: &[PageSheet], side: f32, window: &Window) -> Vec<AnyElement> {
        if !window.is_a11y_active() {
            return Vec::new();
        }
        let Some(reader) = self.current_tab().and_then(Tab::reader) else {
            return Vec::new();
        };
        sheets
            .iter()
            .map(|sheet| {
                let text = reader
                    .texts
                    .get_if_ready(sheet.page)
                    .map(|layer| layer.text())
                    .unwrap_or_default();
                let area = Rect::new(
                    sheet.bounds.left().as_f32() - side - self.casing.left,
                    sheet.bounds.top().as_f32() - self.casing.top,
                    sheet.bounds.size.width.as_f32(),
                    sheet.bounds.size.height.as_f32(),
                );
                place(area)
                    .id(("page", sheet.page))
                    .role(Role::Article)
                    .aria_label(self.texts.page_label(sheet.page + 1))
                    .aria_value(text)
                    .into_any_element()
            })
            .collect()
    }

    fn scroll_pages(&mut self, event: &gpui::ScrollEvent, cx: &mut Context<Self>) {
        if self.is_presenting() {
            self.roll_slides(event, cx);
            return;
        }
        self.stir(cx);
        let now = cx.background_executor().now();
        let around = self.view_spot(event.position);
        let zooms = event.modifiers.control || event.modifiers.platform;
        let delta = event.delta;
        self.with_reader(|reader| match (delta, zooms) {
            (ScrollDelta::Pixels(distance), true) => {
                let factor = (f64::from(distance.y.as_f32()) * DRAG_ZOOM).exp();
                reader.viewport.zoom_directly(factor, around, &reader.pages);
            }
            (ScrollDelta::Lines(lines), true) => {
                let factor = WHEEL_ZOOM.powf(f64::from(lines.y) / 3.0 * 2.0);
                reader.viewport.zoom_by(factor, Some(around), &reader.pages);
            }
            (ScrollDelta::Pixels(distance), false) => {
                let distance = Spot::new(
                    -f64::from(distance.x.as_f32()),
                    -f64::from(distance.y.as_f32()),
                );
                reader.viewport.drag_by(distance, now, &reader.pages);
            }
            (ScrollDelta::Lines(lines), false) => {
                let distance = Spot::new(
                    -f64::from(lines.x) * WHEEL_LINE,
                    -f64::from(lines.y) * WHEEL_LINE,
                );
                reader.viewport.roll_by(distance, &reader.pages);
            }
        });
        self.hide_selection_bar(cx);
        self.close_link(cx);
        cx.notify();
    }

    fn pinch_pages(&mut self, event: &gpui::PinchEvent, cx: &mut Context<Self>) {
        if self.is_presenting() {
            return;
        }
        self.stir(cx);
        let around = self.view_spot(event.position);
        if event.phase == TouchPhase::Started {
            self.pinched = 1.0;
        }
        let pinched = (self.pinched + f64::from(event.delta)).clamp(SMALLEST_PINCH, LARGEST_PINCH);
        let factor = pinched / self.pinched;
        self.pinched = pinched;
        if factor != 1.0 {
            self.with_reader(|reader| {
                reader.viewport.zoom_directly(factor, around, &reader.pages);
            });
            self.hide_selection_bar(cx);
            cx.notify();
        }
    }
}

pub(super) fn unfinished_in(
    sheets: &[PageSheet],
    scene: &Scene,
    casing: Casing,
) -> Option<(usize, (f32, f32))> {
    let sheet = sheets
        .iter()
        .find(|sheet| !sheet.complete && sheet.failure.is_none() && sheet.whirling.is_none())?;
    let mut window = bounds_of(Rect::new(0.0, 0.0, scene.room.width, scene.room.height));
    window.origin += casing.origin();
    let middle = sheet.bounds.intersect(&window).center() - casing.origin();
    Some((sheet.page, (middle.x.as_f32(), middle.y.as_f32())))
}

fn faded_ink() -> gpui::Rgba {
    gpui::rgb(0xdedee0)
}

fn follow_drag(app: gpui::Entity<Recto>, window: &mut Window) {
    let moving = app.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase.bubble() {
            moving.update(cx, |app, cx| {
                if app.holds_page() {
                    app.drag_page(event.position, cx);
                }
            });
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase.bubble() && event.button == gpui::MouseButton::Left {
            app.update(cx, |app, cx| {
                if app.holds_page() {
                    app.release_page(event.position, window, cx);
                }
            });
        }
    });
}

struct Gathering<'a> {
    placing: &'a Placing,
    scale: f32,
    behind_glass: &'a [PageArea],
    hides_selection: bool,
}

impl Gathering<'_> {
    fn sheet(&self, reader: &Reader, page: usize, spot: PageSpot) -> Option<PageSheet> {
        let Self {
            placing,
            scale,
            behind_glass,
            hides_selection,
        } = *self;
        let bounds = placing.whole(&spot);
        let frame = reader.viewport.frame();
        let view = placing.view(frame);
        let seen = bounds.intersect(&view);
        let shown = reader.renderer.pictures(PageArea {
            page,
            area: spot.page_area(seen),
            scale,
        });
        let (placed, waits) = reader.turned_placements(page, shown.placements);
        let pictures = placed
            .into_iter()
            .map(|(area, picture)| (spot.window_area(area), picture))
            .collect();
        let mut soft: Vec<SoftPicture> = Vec::new();
        for area in behind_glass.iter().filter(|area| area.page == page) {
            for placement in reader.renderer.blurred(*area).placements {
                let Some(image) = reader.turned_picture(&placement.image) else {
                    continue;
                };
                if soft.iter().any(|known| known.image.id == image.id) {
                    continue;
                }
                soft.push(SoftPicture {
                    area: spot.window_area(placement.area),
                    image,
                    canvas: placement.canvas.map(color_of),
                });
            }
        }
        let hits = reader
            .finding
            .as_ref()
            .map(|finding| {
                finding
                    .on_page(page)
                    .flat_map(|(found, is_current)| {
                        let is_similar = found.likeness() == Likeness::Similar;
                        joined(&found.areas).into_iter().map(move |mark| Hit {
                            outline: Outline::of(&mark, &spot),
                            foot: mark.foot().map(|end| spot.window_point(end.x, end.y)),
                            is_current,
                            is_similar,
                        })
                    })
                    .filter(|hit| hit.outline.bounds().intersects(&seen))
                    .collect()
            })
            .unwrap_or_default();
        let is_replaced = reader
            .finding
            .as_ref()
            .is_some_and(Finding::hides_selection);
        let quads = reader
            .selection
            .as_ref()
            .filter(|_| !(hides_selection || is_replaced))
            .filter(|selection| selection.pages().contains(&page))
            .and_then(|selection| {
                let layer = reader.texts.get_if_ready(page)?;
                Some(selection.areas_on(page, &layer))
            })
            .unwrap_or_default();
        let (mut selected, mut slanted) = (Vec::new(), Vec::new());
        for mark in joined(&quads) {
            match Outline::of(&mark, &spot) {
                Outline::Straight(area) if area.intersects(&seen) => selected.push(area),
                Outline::Straight(_) => {}
                Outline::Slanted(corners) => slanted.push(corners),
            }
        }
        let failure = match shown.state {
            PageState::Failed(failure) => Some(failure),
            PageState::Complete | PageState::Drawing => None,
        };
        Some(PageSheet {
            page,
            bounds,
            pictures,
            soft,
            hits,
            selected,
            slanted,
            failure,
            complete: shown.state == PageState::Complete && !waits,
            spot,
            opacity: 1.0,
            rounded: placing.rounded,
            whirling: reader
                .whirl
                .as_ref()
                .filter(|whirl| whirl.concerns(page))
                .map(|whirl| whirl.pictures_of(page, bounds, view)),
            landing: 0.0,
        })
    }
}

fn paint_page(
    sheet: &PageSheet,
    area: Bounds<Pixels>,
    palette: &Palette,
    paper_and_ink: (gpui::Rgba, gpui::Rgba),
    keeps_text: bool,
    patches: &mut crate::patches::Patches,
    window: &mut Window,
) {
    let bounds = sheet.bounds;
    if let Some(whirling) = &sheet.whirling {
        paint_bands(whirling, window);
        return;
    }
    let hairline = px(1.0 / window.scale_factor());
    let square = Corners::default();
    let edge = (0.5 * window.scale_factor()).min(1.0);
    let rest = 1.0 - sheet.landing;
    window.paint_drop_shadows(
        bounds,
        square,
        &[
            BoxShadow::new(px(0.0), px(8.0), faded(palette.sheet_shade, rest))
                .blur_radius(px(11.0))
                .spread_radius(px(-12.0)),
            BoxShadow::new(px(0.0), px(1.0), faded(palette.sheet_shade, 0.35 * rest))
                .blur_radius(px(1.5)),
            BoxShadow::new(px(0.0), px(0.0), faded(palette.sheet_edge, edge * rest))
                .spread_radius(hairline),
        ],
    );
    let fitted = |area: Bounds<Pixels>| match &sheet.rounded {
        Some((casing, root)) => {
            let seen = area.intersect(root);
            (seen, casing.cut(seen, *root))
        }
        None => (area, square),
    };
    let (seen, corners) = fitted(bounds);
    window.paint_quad(fill(seen, palette.paper).corner_radii(corners));
    let mask = gpui::ContentMask {
        bounds: bounds.intersect(&area),
    };
    window.with_content_mask(Some(mask), |window| {
        for (place, picture) in &sheet.pictures {
            let (seen, corners) = fitted(*place);
            let _ = window.paint_image(seen, *place, corners, picture.clone(), 0, false);
        }
        for hit in &sheet.hits {
            paint_hit(
                hit,
                &sheet.pictures,
                palette,
                paper_and_ink,
                keeps_text,
                patches,
                window,
            );
        }
        let selection = Inks {
            paper: paper_and_ink.0,
            ink: paper_and_ink.1,
            surface: blend(paper_and_ink.0, palette.accent, SELECTION_STRENGTH),
            text: paper_and_ink.1,
        };
        for place in &sheet.selected {
            if !patches.paint(*place, &sheet.pictures, selection, window) {
                window.paint_quad(fill(*place, faded(palette.accent, SELECTION_STRENGTH)));
            }
        }
        for corners in &sheet.slanted {
            paint_slanted(corners, faded(palette.accent, SELECTION_STRENGTH), window);
        }
    });
}

fn paint_hit(
    hit: &Hit,
    pictures: &[(Bounds<Pixels>, Picture)],
    palette: &Palette,
    (paper, ink): (gpui::Rgba, gpui::Rgba),
    keeps_text: bool,
    patches: &mut crate::patches::Patches,
    window: &mut Window,
) {
    let (full, text) = if hit.is_current {
        (gpui::rgb(CURRENT_HIT), gpui::rgb(TEXT_ON_CURRENT_HIT))
    } else {
        (palette.marks[0], ink)
    };
    let (surface, text) = if hit.is_similar {
        (blend(paper, full, SIMILAR_STRENGTH), ink)
    } else {
        (full, text)
    };
    let strength = if hit.is_similar {
        COVERING_STRENGTH * SIMILAR_STRENGTH
    } else {
        COVERING_STRENGTH
    };
    match hit.outline {
        Outline::Straight(place) => {
            let inks = Inks {
                paper,
                ink,
                surface,
                text,
            };
            let is_cut_out = (hit.is_current || keeps_text)
                && patches.paint_round(place, pictures, inks, window);
            if !is_cut_out {
                window.paint_quad(fill(place, faded(full, strength)).corner_radii(px(2.0)));
            }
        }
        Outline::Slanted(corners) => paint_slanted(&corners, faded(full, strength), window),
    }
    if hit.is_similar {
        paint_foot(hit.foot, faded(gpui::rgb(CURRENT_HIT), 1.0), window);
    }
}

fn paint_foot([from, to]: [gpui::Point<Pixels>; 2], color: gpui::Hsla, window: &mut Window) {
    let mut line = PathBuilder::stroke(px(SIMILAR_LINE));
    line.move_to(from);
    line.line_to(to);
    if let Ok(path) = line.build() {
        window.paint_path(path, color);
    }
}

fn paint_slanted(corners: &FourCorners, color: gpui::Hsla, window: &mut Window) {
    let [first, rest @ ..] = *corners;
    let mut outline = PathBuilder::fill();
    outline.move_to(first);
    for corner in rest {
        outline.line_to(corner);
    }
    outline.close();
    if let Ok(path) = outline.build() {
        window.paint_path(path, color);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Area {
    Straight(PageRect),
    Slanted(TextQuad),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Mark {
    area: Area,
    down: (f32, f32),
}

impl Mark {
    fn foot(&self) -> [PagePoint; 2] {
        let area = match self.area {
            Area::Straight(area) => area,
            Area::Slanted(quad) => return [quad.bottom_start, quad.bottom_end],
        };
        let at = |x: f32, y: f32| PagePoint { x, y };
        if self.down.1.abs() > self.down.0.abs() {
            let y = if self.down.1 > 0.0 {
                area.bottom
            } else {
                area.top
            };
            [at(area.left, y), at(area.right, y)]
        } else {
            let x = if self.down.0 > 0.0 {
                area.right
            } else {
                area.left
            };
            [at(x, area.top), at(x, area.bottom)]
        }
    }
}

fn straightened(quad: &TextQuad) -> Option<PageRect> {
    let mut area = quad.bounds();
    if quad.is_axis_aligned() {
        return Some(area);
    }
    let across = (
        (quad.top_end.x - quad.top_start.x).abs(),
        (quad.top_end.y - quad.top_start.y).abs(),
    );
    let drift = across.0.min(across.1);
    let is_level = across.0 > across.1;
    let height = if is_level {
        area.height()
    } else {
        area.width()
    } - drift;
    if drift > height * NEARLY_STRAIGHT {
        return None;
    }
    if is_level {
        area.top += drift / 2.0;
        area.bottom -= drift / 2.0;
    } else {
        area.left += drift / 2.0;
        area.right -= drift / 2.0;
    }
    Some(area)
}

fn joined(quads: &[TextQuad]) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    for quad in quads {
        let down = (
            quad.bottom_start.x - quad.top_start.x,
            quad.bottom_start.y - quad.top_start.y,
        );
        let Some(area) = straightened(quad) else {
            let area = Area::Slanted(*quad);
            marks.push(Mark { area, down });
            continue;
        };
        let line = area.height().min(area.width());
        let last = marks.last_mut().and_then(|last| match &mut last.area {
            Area::Straight(area) => Some(area),
            Area::Slanted(_) => None,
        });
        let neighbour = last.filter(|last| {
            let level = (last.top - area.top).abs() < line * JOINED_WITHIN
                && (last.bottom - area.bottom).abs() < line * JOINED_WITHIN;
            let near = area.left < last.right + line * JOINED_WITHIN
                && area.right > last.left - line * JOINED_WITHIN;
            level && near
        });
        match neighbour {
            Some(last) => *last = last.union(&area),
            None => marks.push(Mark {
                area: Area::Straight(area),
                down,
            }),
        }
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(left: f32, top: f32, right: f32, bottom: f32) -> TextQuad {
        let at = |x, y| PagePoint { x, y };
        TextQuad {
            top_start: at(left, top),
            top_end: at(right, top),
            bottom_end: at(right, bottom),
            bottom_start: at(left, bottom),
        }
    }

    #[test]
    fn pieces_of_a_word_become_one_area() {
        let pieces = [
            quad(10.0, 5.0, 40.0, 20.0),
            quad(40.5, 5.0, 80.0, 20.0),
            quad(10.0, 25.0, 60.0, 40.0),
        ];
        let areas = joined(&pieces);
        assert_eq!(areas.len(), 2);
        assert!(
            matches!(areas[0].area, Area::Straight(area) if (area.left, area.right) == (10.0, 80.0))
        );
    }

    fn leaning(slope: f32) -> TextQuad {
        let at = |x: f32, y: f32| PagePoint {
            x,
            y: y + x * slope,
        };
        TextQuad {
            top_start: at(0.0, 100.0),
            top_end: at(60.0, 100.0),
            bottom_end: at(60.0, 112.0),
            bottom_start: at(0.0, 112.0),
        }
    }

    #[test]
    fn a_word_that_leans_a_little_is_marked_straight() {
        let marks = joined(&[leaning(0.01)]);
        let Area::Straight(area) = marks[0].area else {
            panic!("{marks:?}");
        };
        assert!((area.top - 100.3).abs() < 0.01 && (area.bottom - 112.3).abs() < 0.01);
        assert_eq!(marks[0].foot().map(|end| end.x), [0.0, 60.0]);
        assert_eq!(marks[0].foot()[0].y, area.bottom);
    }

    #[test]
    fn a_word_that_leans_clearly_keeps_its_slant() {
        let quad = leaning(0.08);
        let marks = joined(&[quad, leaning(0.0)]);
        assert_eq!(marks[0].area, Area::Slanted(quad));
        assert_eq!(marks[0].foot(), [quad.bottom_start, quad.bottom_end]);
        assert!(matches!(marks[1].area, Area::Straight(_)));
    }

    #[test]
    fn distant_pieces_stay_apart() {
        let pieces = [quad(10.0, 5.0, 40.0, 20.0), quad(200.0, 5.0, 240.0, 20.0)];
        assert_eq!(joined(&pieces).len(), 2);
    }
}
