use crate::arrangement::{Arrangement, PageLayout};
use crate::drift::{Drifts, Leaf};
pub use crate::momentum::Spot;
use crate::momentum::{COASTING_TIME, Momentum};
use crate::motion::{Beat, Spring};
use std::ops::Range;
use std::time::Instant;

pub const FARTHEST_SHARE: f64 = 1000.0;
const LOWEST_ZOOM: f64 = 0.1;
pub const HIGHEST_ZOOM: f64 = 16.0;
pub const ZOOM_STEP: f64 = 1.2;
const SCROLL_ROOM: f64 = 40.0;
const LARGEST_AUTOMATIC_ZOOM: f64 = 1.0;
const ZOOM_RESPONSE: f32 = 0.36;
const ZOOM_TOLERANCE: f32 = 0.0005;
const GLIDE_RESPONSE: f32 = 0.5;
const WHEEL_RESPONSE: f32 = 0.24;
const TURNING_RESPONSE: f32 = 0.42;
const GLIDE_TOLERANCE: f32 = 0.3;
const LONGEST_GLIDE_IN_VIEWS: f64 = 2.5;
const READING_LINE: f64 = 0.45;
const WHEEL_NOTCH: f64 = 108.0;
const EAGERNESS: f64 = 2.0;
const AT_THE_EDGE: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fit {
    Automatic,
    Width,
    Page,
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub width: f64,
    pub height: f64,
    pub top: f64,
    pub bottom: f64,
    pub sides: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReadingPlace {
    pub page: usize,
    pub down: f64,
    pub across: f64,
    pub fit: Fit,
    pub fitted: usize,
    pub zoom: f64,
}

#[derive(Debug, Clone, Copy)]
struct Anchor {
    page: usize,
    at: Spot,
}

#[derive(Debug, Clone, Copy)]
struct Hold {
    view: Spot,
    anchor: Anchor,
}

#[derive(Debug, Clone)]
struct Glide {
    goal: Spot,
    across: Spring,
    down: Spring,
    response: f32,
}

#[derive(Debug, Clone)]
struct Screens {
    starts: Vec<f64>,
    total: f64,
}

#[derive(Debug, Clone)]
pub struct Viewport {
    frame: Frame,
    fit: Fit,
    fitted: usize,
    zoom: Spring,
    position: Spot,
    hold: Option<Hold>,
    glide: Option<Glide>,
    momentum: Momentum,
    screens: Option<Screens>,
    pushed: f64,
    grabbed: Option<f64>,
    followed: Option<usize>,
    asked: Option<usize>,
    asks: u64,
    flips: bool,
    eases: bool,
    drifts: Drifts,
}

fn level(zoom: f64) -> f32 {
    zoom.clamp(LOWEST_ZOOM, HIGHEST_ZOOM).log2() as f32
}

impl Viewport {
    pub fn new(frame: Frame, pages: &Arrangement) -> Self {
        Self::fitting(frame, Fit::Automatic, pages)
    }

    pub fn fitting(frame: Frame, fit: Fit, pages: &Arrangement) -> Self {
        let mut viewport = Self {
            frame,
            fit,
            fitted: 0,
            zoom: Spring::with_tolerance(0.0, ZOOM_RESPONSE, ZOOM_TOLERANCE),
            position: Spot::new(0.0, 0.0),
            hold: None,
            glide: None,
            momentum: Momentum::default(),
            screens: None,
            pushed: 0.0,
            grabbed: None,
            followed: None,
            asked: None,
            asks: 0,
            flips: false,
            eases: false,
            drifts: Drifts::default(),
        };
        if let Some(zoom) = viewport.fitting_zoom(0, pages) {
            viewport.zoom.jump(level(zoom));
        }
        viewport.stack_screens(pages);
        viewport
    }

    pub fn resuming(frame: Frame, place: ReadingPlace, pages: &Arrangement) -> Self {
        let mut viewport = Self::fitting(frame, place.fit, pages);
        let page = place.page.min(pages.last_page());
        viewport.fitted = place.fitted.min(pages.last_page());
        let zoom =
            viewport
                .fitting_zoom(viewport.fitted, pages)
                .unwrap_or(if place.zoom.is_finite() {
                    place.zoom
                } else {
                    1.0
                });
        viewport.zoom.jump(level(zoom));
        viewport.stack_screens(pages);
        let is_the_same_page = page == place.page;
        let extent = pages.page(page);
        let share = |share: f64, edge: Option<f64>| {
            let share = if share.is_finite() { share } else { 0.0 };
            share.clamp(-FARTHEST_SHARE, FARTHEST_SHARE) * edge.unwrap_or_default()
        };
        let at = if is_the_same_page {
            Spot::new(
                share(place.across, extent.map(|extent| extent.width)),
                share(place.down, extent.map(|extent| extent.height)),
            )
        } else {
            Spot::new(share(0.5, extent.map(|extent| extent.width)), 0.0)
        };
        let view = Spot::new(frame.width / 2.0, frame.top);
        viewport.restore(
            Hold {
                view,
                anchor: Anchor { page, at },
            },
            pages,
        );
        viewport
    }

    pub fn reading_place(&self, pages: &Arrangement) -> ReadingPlace {
        let hold = self.held_top(pages);
        let page = hold.anchor.page;
        let extent = pages.page(page);
        let share = |at: f64, edge: Option<f64>| {
            (at / edge.unwrap_or(1.0).max(1.0)).clamp(-FARTHEST_SHARE, FARTHEST_SHARE)
        };
        let fits_one_page = match self.fit {
            Fit::Page => true,
            Fit::Automatic => pages.layout() == PageLayout::Single,
            Fit::Width | Fit::Free => false,
        };
        ReadingPlace {
            page,
            down: share(hold.anchor.at.y, extent.map(|extent| extent.height)),
            across: share(hold.anchor.at.x, extent.map(|extent| extent.width)),
            fit: self.fit,
            fitted: if fits_one_page { self.fitted } else { page },
            zoom: self.target_zoom(),
        }
    }

    pub fn frame(&self) -> Frame {
        self.frame
    }

    pub fn fit(&self) -> Fit {
        self.fit
    }

    pub fn zoom(&self) -> f64 {
        f64::from(self.zoom.value()).exp2()
    }

    pub fn target_zoom(&self) -> f64 {
        f64::from(self.zoom.target()).exp2()
    }

    pub fn is_zooming(&self) -> bool {
        self.zoom.is_moving()
    }

    pub fn position(&self) -> Spot {
        self.position
    }

    pub fn is_moving(&self) -> bool {
        self.zoom.is_moving()
            || self.glide.is_some()
            || self.momentum.is_active()
            || self.drifts.is_moving()
    }

    pub fn stop_easing(&mut self) {
        self.eases &= self.drifts.is_moving();
    }

    pub fn is_rearranging(&self) -> bool {
        self.drifts.is_moving()
    }

    pub fn speed(&self) -> f64 {
        if let Some(speed) = self.momentum.speed() {
            return speed.y;
        }
        self.glide
            .as_ref()
            .map_or(0.0, |glide| -f64::from(glide.down.velocity()))
    }

    fn room(&self) -> f64 {
        self.frame.height - self.frame.top - self.frame.bottom
    }

    fn fitting_zoom(&self, page: usize, pages: &Arrangement) -> Option<f64> {
        let across = |width: f64| (self.frame.width - self.frame.sides) / width.max(1.0);
        let whole_page = || {
            let row = pages.row_extent(page);
            across(row.width).min(self.room() / row.height.max(1.0))
        };
        let zoom = match self.fit {
            Fit::Automatic if pages.layout() == PageLayout::Single => {
                whole_page().min(LARGEST_AUTOMATIC_ZOOM)
            }
            Fit::Automatic => across(pages.width()).min(LARGEST_AUTOMATIC_ZOOM),
            Fit::Width => across(pages.width()),
            Fit::Page => whole_page(),
            Fit::Free => return None,
        };
        Some(zoom.max(LOWEST_ZOOM))
    }

    fn stack_screens(&mut self, pages: &Arrangement) {
        if pages.layout() != PageLayout::Single {
            self.screens = None;
            return;
        }
        let zoom = self.zoom();
        let mut starts = self
            .screens
            .take()
            .map(|screens| screens.starts)
            .unwrap_or_default();
        starts.clear();
        let mut total = 0.0;
        for page in 0..pages.page_count() {
            starts.push(total);
            let height = pages.page(page).map_or(0.0, |extent| extent.height) * zoom;
            total += (height + self.frame.top + self.frame.bottom).max(self.frame.height);
        }
        self.screens = Some(Screens { starts, total });
    }

    fn depth(&self, page: usize, pages: &Arrangement) -> f64 {
        let zoom = self.zoom();
        let Some(screens) = &self.screens else {
            return self.frame.top + pages.top(page) * zoom;
        };
        let start = screens.starts.get(page).copied().unwrap_or(screens.total);
        let height = pages.page(page).map_or(0.0, |extent| extent.height) * zoom;
        start + self.frame.top + ((self.room() - height) / 2.0).max(0.0)
    }

    fn resting_range(&self, page: usize) -> Option<Range<f64>> {
        let screens = self.screens.as_ref()?;
        let start = *screens.starts.get(page)?;
        let next = screens.starts.get(page + 1).copied();
        Some(start..next.unwrap_or(screens.total) - self.frame.height)
    }

    fn page_near(&self, depth: f64, pages: &Arrangement) -> usize {
        match &self.screens {
            Some(screens) => screens
                .starts
                .partition_point(|start| *start <= depth)
                .saturating_sub(1),
            None => pages.page_at((depth - self.frame.top) / self.zoom()),
        }
        .min(pages.last_page())
    }

    fn content_width(&self, pages: &Arrangement) -> f64 {
        self.frame
            .width
            .max(pages.width() * self.zoom() + SCROLL_ROOM.min(self.frame.sides))
    }

    fn limits(&self, pages: &Arrangement) -> Spot {
        let height = match &self.screens {
            Some(screens) => screens.total,
            None => pages.height() * self.zoom() + self.frame.top + self.frame.bottom,
        };
        Spot::new(
            (self.content_width(pages) - self.frame.width).max(0.0),
            (height - self.frame.height).max(0.0),
        )
    }

    fn within(&self, spot: Spot, pages: &Arrangement) -> Spot {
        let limits = self.limits(pages);
        Spot::new(spot.x.clamp(0.0, limits.x), spot.y.clamp(0.0, limits.y))
    }

    fn middle(&self, pages: &Arrangement) -> f64 {
        self.content_width(pages) / 2.0 - self.position.x
    }

    pub fn page_origin(&self, page: usize, pages: &Arrangement) -> Spot {
        let zoom = self.zoom();
        let width = pages.page(page).map_or(0.0, |extent| extent.width);
        Spot::new(
            self.middle(pages) + (pages.middle(page) - width / 2.0) * zoom,
            self.depth(page, pages) - self.position.y,
        )
    }

    pub fn shown_origin(&self, page: usize, pages: &Arrangement) -> (Spot, f64) {
        if !self.drifts.is_moving() {
            return (self.page_origin(page, pages), self.zoom());
        }
        let Leaf { center, zoom } = self.shown_leaf(page, pages);
        let (width, height) = pages
            .page(page)
            .map_or((0.0, 0.0), |extent| (extent.width, extent.height));
        let origin = Spot::new(
            center.x - width * zoom / 2.0,
            center.y - height * zoom / 2.0,
        );
        (origin, zoom)
    }

    fn resting_leaf(&self, page: usize, pages: &Arrangement) -> Leaf {
        let (origin, zoom) = (self.page_origin(page, pages), self.zoom());
        let (width, height) = pages
            .page(page)
            .map_or((0.0, 0.0), |extent| (extent.width, extent.height));
        Leaf {
            center: Spot::new(
                origin.x + width * zoom / 2.0,
                origin.y + height * zoom / 2.0,
            ),
            zoom,
        }
    }

    fn shown_leaf(&self, page: usize, pages: &Arrangement) -> Leaf {
        self.drifts.shown(page, self.resting_leaf(page, pages))
    }

    fn is_on_screen(&self, page: usize, pages: &Arrangement) -> bool {
        let leaf = self.shown_leaf(page, pages);
        let height = pages.page(page).map_or(0.0, |extent| extent.height) * leaf.zoom;
        leaf.center.y + height / 2.0 > 0.0 && leaf.center.y - height / 2.0 < self.frame.height
    }

    pub fn shown_pages(&self, pages: &Arrangement) -> Vec<usize> {
        let visible = self.visible_pages(pages);
        if !self.drifts.is_moving() {
            return visible.collect();
        }
        let mut shown: Vec<_> = visible
            .chain(self.drifts.pages())
            .filter(|page| self.is_on_screen(*page, pages))
            .collect();
        shown.sort_unstable();
        shown.dedup();
        shown
    }

    fn anchor_at(&self, page: usize, view: Spot, pages: &Arrangement) -> Hold {
        let (origin, zoom) = (self.page_origin(page, pages), self.zoom());
        Hold {
            view,
            anchor: Anchor {
                page,
                at: Spot::new((view.x - origin.x) / zoom, (view.y - origin.y) / zoom),
            },
        }
    }

    fn held(&self, view: Spot, pages: &Arrangement) -> Hold {
        let near = self.page_near(view.y + self.position.y, pages);
        let page = pages
            .row_pages(near)
            .find(|page| {
                let width = pages.page(*page).map_or(0.0, |extent| extent.width);
                view.x < self.page_origin(*page, pages).x + width * self.zoom()
            })
            .unwrap_or(near);
        self.anchor_at(page, view, pages)
    }

    fn held_top(&self, pages: &Arrangement) -> Hold {
        self.held(Spot::new(self.frame.width / 2.0, self.frame.top), pages)
    }

    fn restore(&mut self, hold: Hold, pages: &Arrangement) {
        let Hold { view, anchor } = hold;
        let zoom = self.zoom();
        let width = pages.page(anchor.page).map_or(0.0, |extent| extent.width);
        let left =
            self.content_width(pages) / 2.0 + (pages.middle(anchor.page) - width / 2.0) * zoom;
        let mut wanted = Spot::new(
            left + anchor.at.x * zoom - view.x,
            self.depth(anchor.page, pages) + anchor.at.y * zoom - view.y,
        );
        if let Some(rest) = self.resting_range(anchor.page) {
            wanted.y = wanted.y.clamp(rest.start, rest.end.max(rest.start));
        }
        self.position = self.within(wanted, pages);
    }

    pub fn visible_pages(&self, pages: &Arrangement) -> Range<usize> {
        self.pages_between(0.0, self.frame.height, pages)
    }

    pub fn pages_between(&self, from: f64, to: f64, pages: &Arrangement) -> Range<usize> {
        let (from, to) = (from + self.position.y, to + self.position.y);
        let Some(screens) = &self.screens else {
            let zoom = self.zoom();
            let depth = |y: f64| (y - self.frame.top) / zoom;
            return pages.between(depth(from), depth(to));
        };
        let end = screens.starts.partition_point(|start| *start < to);
        let mut range = self.page_near(from, pages).min(end)..end;
        let is_empty_at = |page: usize, edge: f64, below: bool| {
            let top = self.depth(page, pages);
            let height = pages.page(page).map_or(0.0, |extent| extent.height) * self.zoom();
            if below {
                top >= edge
            } else {
                top + height <= edge
            }
        };
        if !range.is_empty() && is_empty_at(range.start, from, false) {
            range.start += 1;
        }
        if !range.is_empty() && is_empty_at(range.end - 1, to, true) {
            range.end -= 1;
        }
        range
    }

    pub fn page_nearest(&self, view: Spot, pages: &Arrangement) -> usize {
        let extent = |page| {
            pages
                .page(page)
                .map_or((0.0, 0.0), |at| (at.width, at.height))
        };
        let distance = |page: usize| {
            let (origin, zoom) = (self.page_origin(page, pages), self.zoom());
            let (width, height) = extent(page);
            let outside = |at: f64, start: f64, length: f64| {
                (start - at).max(at - start - length * zoom).max(0.0)
            };
            (
                outside(view.y, origin.y, height),
                outside(view.x, origin.x, width),
            )
        };
        let near = pages.row_pages(self.page_near(view.y + self.position.y, pages));
        let after = pages.row_pages(near.end.min(pages.last_page()));
        near.chain(after)
            .min_by(|one, other| {
                let (one, other) = (distance(*one), distance(*other));
                one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1))
            })
            .unwrap_or(0)
    }

    fn current_page(&self, pages: &Arrangement) -> usize {
        self.page_read_at(self.position.y, pages)
    }

    fn page_read_at(&self, position: f64, pages: &Arrangement) -> usize {
        self.page_near(position + self.reading_line(position, pages), pages)
    }

    fn reading_line(&self, position: f64, pages: &Arrangement) -> f64 {
        let Frame {
            height,
            top,
            bottom,
            ..
        } = self.frame;
        let above = (height * READING_LINE - top).max(0.0);
        let below = (height * (1.0 - READING_LINE) - bottom).max(0.0);
        let farthest = self.limits(pages).y;
        if farthest < above + below {
            return top + (above + below) * position / farthest.max(1.0);
        }
        top + position.min(above) + (below - (farthest - position)).max(0.0)
    }

    fn followed_page(&self, pages: &Arrangement) -> usize {
        self.asked
            .filter(|page| self.visible_pages(pages).contains(page))
            .unwrap_or_else(|| self.known_in_row(self.current_page(pages), pages))
    }

    fn known_in_row(&self, page: usize, pages: &Arrangement) -> usize {
        self.followed
            .filter(|known| pages.row_pages(page).contains(known))
            .unwrap_or(page)
    }

    pub fn ask_for(&mut self, page: usize) {
        self.asked = Some(page);
        self.followed = Some(page);
        self.asks += 1;
        self.flips = false;
    }

    pub fn last_ask(&self) -> Option<u64> {
        self.asked.map(|_| self.asks)
    }

    fn forget_asked_if_moved(&mut self, from: Spot) {
        if self.goal().y != from.y {
            self.asked = None;
        }
    }

    pub fn resize(&mut self, frame: Frame, pages: &Arrangement) {
        if self.frame == frame {
            return;
        }
        let before = self.eases.then(|| self.clone());
        let hold = self.held_top(pages);
        let was_at_top = self.position.y <= 0.0;
        let zoom_before = self.zoom();
        if let Some(hold) = &mut self.hold {
            hold.view.x += (frame.width - self.frame.width) / 2.0;
        }
        self.frame = frame;
        if let Some(zoom) = self.fitting_zoom(self.fitted, pages) {
            if self.zoom.is_moving() {
                self.zoom.aim(level(zoom));
            } else {
                self.zoom.jump(level(zoom));
            }
        }
        self.stack_screens(pages);
        let glide = self.glide.take();
        let view = Spot::new(frame.width / 2.0, frame.top);
        self.restore(Hold { view, ..hold }, pages);
        match glide {
            Some(glide) if self.screens.is_none() => {
                self.carry_on(glide, self.zoom() / zoom_before, pages);
            }
            Some(_) => {}
            None if was_at_top => self.position.y = 0.0,
            None => {}
        }
        if let Some(before) = before {
            self.drift_from(&before, pages, pages);
        }
    }

    fn carry_on(&mut self, mut glide: Glide, stretch: f64, pages: &Arrangement) {
        glide.across.stretch(stretch as f32);
        glide.down.stretch(stretch as f32);
        let across = self.position.x + f64::from(glide.across.value());
        glide.goal = self.within(Spot::new(across, glide.goal.y * stretch), pages);
        self.glide = Some(glide);
    }

    pub fn rearrange(&mut self, from: &Arrangement, to: &Arrangement) {
        let before = self.clone();
        let page = self.followed_page(from);
        self.ask_for(page);
        let origin = self.page_origin(page, from);
        let width = from.page(page).map_or(0.0, |extent| extent.width) * self.zoom();
        let top = Spot::new(origin.x + width / 2.0, origin.y.max(self.frame.top));
        let depth = self.anchor_at(page, top, from).anchor.at.y;
        let share = depth / from.page(page).map_or(1.0, |extent| extent.height);
        self.stop();
        self.hold = None;
        self.fitted = page;
        let zoom = self
            .fitting_zoom(page, to)
            .unwrap_or_else(|| self.target_zoom());
        self.zoom.jump(level(zoom));
        self.stack_screens(to);
        let extent = to.page(page);
        let at = Spot::new(
            extent.map_or(0.0, |extent| extent.width) / 2.0 - to.middle(page),
            extent.map_or(0.0, |extent| extent.height) * share,
        );
        let view = Spot::new(self.frame.width / 2.0, top.y);
        self.restore(
            Hold {
                view,
                anchor: Anchor { page, at },
            },
            to,
        );
        self.drift_from(&before, from, to);
    }

    pub fn enter_stage(&mut self, frame: Frame, from: &Arrangement, to: &Arrangement) {
        let before = self.clone();
        let page = self.followed_page(from);
        self.eases = true;
        self.frame = frame;
        self.fit = Fit::Page;
        self.show_page(page, to);
        self.drift_from(&before, from, to);
    }

    pub fn leave_stage(
        &mut self,
        frame: Frame,
        place: ReadingPlace,
        from: &Arrangement,
        to: &Arrangement,
    ) {
        let before = self.clone();
        let drifts = std::mem::take(&mut self.drifts);
        *self = Self {
            drifts,
            eases: true,
            followed: before.followed,
            asked: before.asked,
            ..Self::resuming(frame, place, to)
        };
        self.drift_from(&before, from, to);
    }

    pub fn centered_origin(&self, page: usize, pages: &Arrangement) -> (Spot, f64) {
        let zoom = self
            .fitting_zoom(page, pages)
            .unwrap_or_else(|| self.zoom());
        let extent = pages.page(page);
        let middle = |whole: f64, part: Option<f64>| (whole - part.unwrap_or(0.0) * zoom) / 2.0;
        let origin = Spot::new(
            middle(self.frame.width, extent.map(|extent| extent.width)),
            middle(self.frame.height, extent.map(|extent| extent.height)),
        );
        (origin, zoom)
    }

    fn drift_from(&mut self, before: &Self, from: &Arrangement, to: &Arrangement) {
        let mut concerned = before.shown_pages(from);
        concerned.extend(before.drifts.pages());
        concerned.extend(self.visible_pages(to));
        concerned.sort_unstable();
        concerned.dedup();
        let farthest = self.frame.height * LONGEST_GLIDE_IN_VIEWS;
        for page in concerned {
            let shown = before.shown_leaf(page, from);
            let rest = self.resting_leaf(page, to);
            self.drifts.start(page, shown, rest, farthest);
        }
    }

    pub fn stop(&mut self) {
        self.glide = None;
        self.momentum.stop();
        self.pushed = 0.0;
        self.grabbed = None;
    }

    pub fn zoom_to(&mut self, zoom: f64, around: Option<Spot>, pages: &Arrangement) {
        self.stop();
        self.fit = Fit::Free;
        self.hold_at(around, pages);
        self.zoom.aim(level(zoom));
    }

    pub fn zoom_by(&mut self, factor: f64, around: Option<Spot>, pages: &Arrangement) {
        self.zoom_to(self.target_zoom() * factor, around, pages);
    }

    pub fn zoom_directly(&mut self, factor: f64, around: Spot, pages: &Arrangement) {
        self.stop();
        self.fit = Fit::Free;
        self.hold_at(Some(around), pages);
        self.zoom.jump(level(self.zoom() * factor));
        self.stack_screens(pages);
        if let Some(hold) = self.hold.take() {
            self.restore(hold, pages);
        }
    }

    pub fn fit_to(&mut self, fit: Fit, pages: &Arrangement) {
        self.stop();
        self.fit = fit;
        let page = self.followed_page(pages);
        self.fitted = page;
        if fit == Fit::Page {
            let width = pages.page(page).map_or(0.0, |extent| extent.width);
            self.hold = Some(Hold {
                view: Spot::new(self.frame.width / 2.0, self.frame.top),
                anchor: Anchor {
                    page,
                    at: Spot::new(width / 2.0 - pages.middle(page), 0.0),
                },
            });
        } else {
            self.hold_at(None, pages);
        }
        let Some(zoom) = self.fitting_zoom(page, pages) else {
            return;
        };
        self.zoom.aim(level(zoom));
        if !self.zoom.is_moving() && fit == Fit::Page {
            self.hold = None;
            self.scroll_on_page(page, self.page_position(page, pages), pages);
        }
    }

    fn hold_at(&mut self, around: Option<Spot>, pages: &Arrangement) {
        let view =
            around.unwrap_or_else(|| Spot::new(self.frame.width / 2.0, self.frame.height / 2.0));
        self.hold = Some(self.held(view, pages));
    }

    fn finish_zoom(&mut self, pages: &Arrangement) {
        self.hold = None;
        if self.zoom.is_moving() {
            self.zoom.jump(self.zoom.target());
            self.stack_screens(pages);
        }
    }

    fn zoom_a_step(&mut self, beat: Beat, pages: &Arrangement) -> bool {
        if !self.zoom.is_moving() {
            return self.zoom.advance(beat);
        }
        let hold = self.hold.unwrap_or_else(|| self.held_top(pages));
        let before = self.zoom();
        let landing = self.landing(pages);
        self.zoom.advance(beat);
        self.stack_screens(pages);
        let glide = self.glide.take();
        self.restore(hold, pages);
        match (glide, landing) {
            (Some(glide), Some((page, below))) => self.land_on(page, below, glide),
            (Some(glide), None) => self.carry_on(glide, self.zoom() / before, pages),
            (None, _) => {}
        }
        if !self.zoom.is_moving() {
            self.hold = None;
        }
        true
    }

    fn landing(&self, pages: &Arrangement) -> Option<(usize, f64)> {
        let goal = self.glide.as_ref()?.goal.y;
        let page = self.page_near(goal + AT_THE_EDGE, pages);
        Some((page, goal - self.resting_range(page)?.start))
    }

    fn land_on(&mut self, page: usize, below: f64, mut glide: Glide) {
        if let Some(rest) = self.resting_range(page) {
            glide.goal.y = (rest.start + below).min(rest.end.max(rest.start));
            glide.goal.x = self.position.x + f64::from(glide.across.value());
            self.glide = Some(glide);
        }
    }

    pub fn drag_by(&mut self, distance: Spot, now: Instant, pages: &Arrangement) {
        let from = self.goal();
        self.hold = None;
        self.glide = None;
        self.momentum.touch(distance, now);
        self.grabbed.get_or_insert(self.position.y);
        self.position = self.within(self.position.plus(distance), pages);
        self.forget_asked_if_moved(from);
    }

    pub fn nudge(&mut self, distance: Spot, pages: &Arrangement) {
        let from = self.goal();
        self.stop();
        self.position = self.within(self.position.plus(distance), pages);
        self.forget_asked_if_moved(from);
    }

    pub fn roll_by(&mut self, distance: Spot, pages: &Arrangement) {
        self.hold = None;
        self.momentum.stop();
        let from = self.goal();
        let goal = Spot::new(from.x + distance.x, from.y + distance.y);
        if self.screens.is_some() && distance.y != 0.0 {
            self.roll_on_screens(goal, distance.y, pages);
        } else {
            self.glide_to(goal, WHEEL_RESPONSE, pages);
        }
        self.forget_asked_if_moved(from);
    }

    fn roll_on_screens(&mut self, goal: Spot, distance: f64, pages: &Arrangement) {
        let page = self.goal_page(pages);
        let Some(rest) = self.resting_range(page) else {
            return;
        };
        let from = goal.y - distance;
        let has_room = if distance > 0.0 {
            from < rest.end - AT_THE_EDGE
        } else {
            from > rest.start + AT_THE_EDGE
        };
        if has_room {
            self.pushed = 0.0;
            let within = goal.y.clamp(rest.start, rest.end);
            self.glide_to(Spot::new(goal.x, within), WHEEL_RESPONSE, pages);
            return;
        }
        if self.pushed.signum() != distance.signum() {
            self.pushed = 0.0;
        }
        self.pushed += distance;
        if self.pushed.abs() + AT_THE_EDGE >= WHEEL_NOTCH {
            self.pushed = 0.0;
            self.turn_page(page, distance > 0.0, goal.x, pages);
        }
    }

    pub fn step_by(&mut self, distance: Spot, pages: &Arrangement) {
        if self.screens.is_some() && distance.y != 0.0 {
            self.pushed = (WHEEL_NOTCH - distance.y.abs())
                .max(0.0)
                .copysign(distance.y);
        }
        self.roll_by(distance, pages);
    }

    fn turn_page(&mut self, page: usize, forward: bool, across: f64, pages: &Arrangement) {
        let next = if forward {
            (page + 1).min(pages.last_page())
        } else {
            page.saturating_sub(1)
        };
        if let Some(rest) = self.resting_range(next)
            && next != page
        {
            let down = if forward { rest.start } else { rest.end };
            self.glide_to(Spot::new(across, down), TURNING_RESPONSE, pages);
        }
    }

    fn settle_on_a_page(&mut self, speed: f64, pages: &Arrangement) {
        let half = self.frame.height / 2.0;
        let began = self.grabbed.take().unwrap_or(self.position.y);
        let first = self.page_near(began + half, pages);
        let here = self.page_near(self.position.y + half, pages);
        let Some(rest) = self.resting_range(here) else {
            return;
        };
        let thrown = self.position.y + speed * COASTING_TIME;
        let eager = self.position.y + speed * COASTING_TIME * EAGERNESS;
        let is_first = here == first;
        if is_first && began >= rest.end - AT_THE_EDGE && eager > rest.end + half {
            self.turn_page(here, true, self.position.x, pages);
        } else if is_first && began <= rest.start + AT_THE_EDGE && eager < rest.start - half {
            self.turn_page(here, false, self.position.x, pages);
        } else {
            let goal = Spot::new(self.position.x, thrown.clamp(rest.start, rest.end));
            self.glide_to(goal, TURNING_RESPONSE, pages);
        }
    }

    pub fn flip_to_page(&mut self, page: usize, goal: Spot, pages: &Arrangement) {
        let onward = self.goal_on_page(page, goal, pages).y - self.goal().y;
        if onward.abs() > self.frame.height && !self.zoom.is_moving() {
            let flipped = Spot::new(self.position.x, self.position.y + onward);
            self.position = self.within(flipped, pages);
            if self.position != flipped {
                self.glide = None;
            }
        }
        self.scroll_on_page(page, goal, pages);
        self.flips = true;
    }

    fn goal_on_page(&self, page: usize, goal: Spot, pages: &Arrangement) -> Spot {
        let grown = self.zoom() / self.target_zoom();
        let down = self
            .resting_range(page)
            .map_or(goal.y * grown, |rest| goal.y.clamp(rest.start, rest.end));
        self.within(Spot::new(goal.x, down), pages)
    }

    pub fn scroll_on_page(&mut self, page: usize, goal: Spot, pages: &Arrangement) {
        self.ask_for(page);
        self.hold = None;
        self.momentum.stop();
        self.glide_to(self.goal_on_page(page, goal, pages), GLIDE_RESPONSE, pages);
    }

    fn glide_to(&mut self, goal: Spot, response: f32, pages: &Arrangement) {
        let goal = self.within(goal, pages);
        let longest = self.frame.height * LONGEST_GLIDE_IN_VIEWS;
        let distance = goal.y - self.position.y;
        if distance.abs() > longest {
            self.position.y = goal.y - longest.copysign(distance);
        }
        let speed = self.glide.as_ref().map_or((0.0, 0.0), |glide| {
            (glide.across.velocity(), glide.down.velocity())
        });
        let start = |from: f64, to: f64, speed: f32| {
            let mut spring = Spring::with_tolerance((to - from) as f32, response, GLIDE_TOLERANCE);
            spring.push(speed);
            spring.aim(0.0);
            spring
        };
        self.glide = Some(Glide {
            goal,
            across: start(self.position.x, goal.x, speed.0),
            down: start(self.position.y, goal.y, speed.1),
            response,
        });
    }

    pub fn jump_to(&mut self, goal: Spot, pages: &Arrangement) {
        self.stop();
        self.finish_zoom(pages);
        self.position = self.within(goal, pages);
        self.asked = None;
    }

    pub fn show_page(&mut self, page: usize, pages: &Arrangement) {
        self.stop();
        self.hold = None;
        self.fitted = page;
        if let Some(zoom) = self.fitting_zoom(page, pages) {
            self.zoom.jump(level(zoom));
            self.stack_screens(pages);
        }
        self.jump_to(self.page_position(page, pages), pages);
        self.ask_for(page);
    }

    pub fn page_position(&self, page: usize, pages: &Arrangement) -> Spot {
        let down = match &self.screens {
            Some(screens) => screens.starts.get(page).copied().unwrap_or(screens.total),
            None => pages.top(page) * self.target_zoom(),
        };
        Spot::new(self.position.x, down)
    }

    pub fn goal_page(&self, pages: &Arrangement) -> usize {
        let Some(glide) = &self.glide else {
            return self.followed_page(pages);
        };
        self.asked
            .unwrap_or_else(|| self.known_in_row(self.page_read_at(glide.goal.y, pages), pages))
    }

    pub fn line_read_on(&self, page: usize, pages: &Arrangement) -> f64 {
        let position = self.goal().y;
        let line = position + self.reading_line(position, pages);
        (line - self.depth(page, pages)) / self.zoom()
    }

    pub fn pace(&self) -> Option<f32> {
        self.glide.as_ref().map(|glide| glide.response)
    }

    pub fn is_flipping(&self) -> bool {
        self.flips && self.asked.is_some()
    }

    pub fn goal(&self) -> Spot {
        self.glide
            .as_ref()
            .map_or(self.position, |glide| glide.goal)
    }

    pub fn scrolled(&self, pages: &Arrangement) -> (f64, f64) {
        (self.position.y, self.limits(pages).y)
    }

    pub fn advance(&mut self, beat: Beat, now: Instant, pages: &Arrangement) -> bool {
        let mut moved = self.drifts.advance(beat);
        moved |= self.zoom_a_step(beat, pages);
        if let Some(mut glide) = self.glide.take() {
            moved = true;
            glide.across.advance(beat);
            glide.down.advance(beat);
            self.position = Spot::new(
                glide.goal.x - f64::from(glide.across.value()),
                glide.goal.y - f64::from(glide.down.value()),
            );
            if glide.across.is_moving() || glide.down.is_moving() {
                self.glide = Some(glide);
            }
        }
        if self.screens.is_some() {
            if let Some(speed) = self.momentum.lifted(now) {
                moved = true;
                self.settle_on_a_page(speed.y, pages);
            }
        } else if let Some(distance) = self.momentum.advance(beat, now) {
            moved = true;
            let wanted = self.position.plus(distance);
            self.position = self.within(wanted, pages);
            let is_vertical = distance.x.abs() < distance.y.abs();
            if self.position.y != wanted.y && is_vertical {
                self.momentum.stop();
            }
        }
        moved || self.momentum.is_active()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turns::Turns;
    use recto_document::PageSize;
    use std::time::Duration;

    const FRAME: Beat = Beat {
        seconds: 1.0 / 120.0,
        instant: false,
    };

    fn book(count: usize) -> Arrangement {
        book_in(count, PageLayout::Continuous)
    }

    fn book_in(count: usize, layout: PageLayout) -> Arrangement {
        let page = PageSize {
            width: 595.0,
            height: 842.0,
        };
        Arrangement::new(vec![page; count], layout, Turns::None)
    }

    fn wide() -> Frame {
        Frame {
            width: 1280.0,
            height: 800.0,
            top: 76.0,
            bottom: 76.0,
            sides: 56.0,
        }
    }

    fn settle(viewport: &mut Viewport, pages: &Arrangement) {
        let mut now = Instant::now();
        for _ in 0..600 {
            now += Duration::from_micros(8333);
            viewport.advance(FRAME, now, pages);
        }
        assert!(!viewport.is_moving());
    }

    fn glide_to(viewport: &mut Viewport, goal: Spot, pages: &Arrangement) {
        let page = viewport.page_near(goal.y + AT_THE_EDGE, pages);
        viewport.scroll_on_page(page, goal, pages);
    }

    fn sheet_spot(viewport: &Viewport, view: Spot, pages: &Arrangement) -> Spot {
        let at = viewport.held(view, pages).anchor.at;
        let page = viewport.held(view, pages).anchor.page;
        Spot::new(at.x, at.y + pages.top(page))
    }

    #[test]
    fn starts_at_actual_size_or_narrower() {
        let pages = book(3);
        assert_eq!(Viewport::new(wide(), &pages).zoom(), 1.0);
        let narrow = Frame {
            width: 600.0,
            ..wide()
        };
        let zoom = Viewport::new(narrow, &pages).zoom();
        assert!((zoom * pages.width() - 544.0).abs() < 0.5);
    }

    #[test]
    fn keeps_the_point_under_the_pointer_while_zooming() {
        let pages = book(9);
        let mut viewport = Viewport::new(wide(), &pages);
        viewport.jump_to(Spot::new(0.0, 2500.0), &pages);
        let pointer = Spot::new(700.0, 300.0);
        let before = sheet_spot(&viewport, pointer, &pages);
        viewport.zoom_to(3.0, Some(pointer), &pages);
        let mut now = Instant::now();
        while viewport.is_zooming() {
            now += Duration::from_micros(8333);
            viewport.advance(FRAME, now, &pages);
            let after = sheet_spot(&viewport, pointer, &pages);
            assert!((after.y - before.y).abs() < 0.5);
        }
        assert!((sheet_spot(&viewport, pointer, &pages).x - before.x).abs() < 0.5);
        assert!((viewport.zoom() - 3.0).abs() < 1e-3);
    }

    #[test]
    fn a_zoom_ends_at_its_size_although_the_reader_moves_on() {
        for layout in [PageLayout::Continuous, PageLayout::Single] {
            let pages = book_in(9, layout);
            let moves: [fn(&mut Viewport, &Arrangement); 3] = [
                |viewport, pages| {
                    viewport.scroll_on_page(4, viewport.page_position(4, pages), pages);
                },
                |viewport, pages| viewport.roll_by(Spot::new(0.0, 100.0), pages),
                |viewport, pages| {
                    viewport.drag_by(Spot::new(0.0, 5.0), Instant::now(), pages);
                },
            ];
            for (index, go_on) in moves.iter().enumerate() {
                let mut viewport = Viewport::new(wide(), &pages);
                viewport.zoom_to(1.44, None, &pages);
                play(&mut viewport, &pages, 6);
                assert!(viewport.is_zooming());
                go_on(&mut viewport, &pages);
                settle(&mut viewport, &pages);
                let zoom = viewport.zoom();
                assert!((zoom - 1.44).abs() < 1e-3, "{layout:?} {index}: {zoom}");
                if index == 0 {
                    assert_eq!(viewport.current_page(&pages), 4);
                    let goal = viewport.page_position(4, &pages);
                    assert!((viewport.position().y - goal.y).abs() < 1.0);
                }
            }
        }
    }

    #[test]
    fn stays_inside_the_document() {
        let pages = book(2);
        let mut viewport = Viewport::new(wide(), &pages);
        glide_to(&mut viewport, Spot::new(-50.0, 1e12), &pages);
        settle(&mut viewport, &pages);
        assert_eq!(viewport.position(), viewport.limits(&pages));
        assert_eq!(viewport.current_page(&pages), 1);
    }

    #[test]
    fn a_long_way_is_shortened_but_ends_exactly() {
        let pages = book(5000);
        let mut viewport = Viewport::new(wide(), &pages);
        let goal = viewport.page_position(4321, &pages);
        glide_to(&mut viewport, goal, &pages);
        assert!((goal.y - viewport.position().y).abs() <= 800.0 * LONGEST_GLIDE_IN_VIEWS + 1.0);
        settle(&mut viewport, &pages);
        assert_eq!(viewport.position(), goal);
        assert_eq!(viewport.current_page(&pages), 4321);
        assert!((viewport.page_origin(4321, &pages).y - 76.0).abs() < 1e-6);
    }

    #[test]
    fn the_page_that_was_asked_for_is_known_at_once() {
        for layout in PageLayout::ALL {
            let pages = book_in(40, layout);
            let mut viewport = Viewport::new(wide(), &pages);
            for page in [3, 31, 30, 0, 39] {
                assert_eq!(viewport.pace(), None);
                viewport.scroll_on_page(page, viewport.page_position(page, &pages), &pages);
                assert_eq!(viewport.pace(), Some(GLIDE_RESPONSE));
                while viewport.is_moving() {
                    assert_eq!(viewport.goal_page(&pages), page, "{layout:?}");
                    play(&mut viewport, &pages, 1);
                }
                assert_eq!(viewport.goal_page(&pages), page, "{layout:?}");
            }
        }
    }

    #[test]
    fn flipping_through_far_pages_arrives_on_the_way() {
        for layout in PageLayout::ALL {
            let pages = book_in(400, layout);
            let mut viewport = Viewport::new(wide(), &pages);
            let mut way = f64::MAX;
            for page in (20..400).step_by(20).chain((0..400).rev().step_by(20)) {
                viewport.flip_to_page(page, viewport.page_position(page, &pages), &pages);
                let left = (viewport.goal().y - viewport.position().y).abs();
                assert!(left < way || left < 0.5, "{layout:?} {page}: {left} {way}");
                assert!(viewport.position().y >= 0.0);
                way = left;
                play(&mut viewport, &pages, 4);
            }
            assert!(way < 1.0, "{layout:?} {way}");
            assert!(viewport.visible_pages(&pages).contains(&19));
        }
    }

    #[test]
    fn small_pages_are_counted_from_the_first_to_the_last() {
        let size = PageSize {
            width: 300.0,
            height: 100.0,
        };
        for layout in PageLayout::ALL {
            for count in [1, 2, 5, 8, 30] {
                let pages = Arrangement::new(vec![size; count], layout, Turns::None);
                let mut viewport = Viewport::new(wide(), &pages);
                assert_eq!(viewport.goal_page(&pages), 0, "{layout:?} {count}");
                let farthest = viewport.limits(&pages).y;
                let mut seen = 0;
                for step in 0..=1000 {
                    let place = farthest * f64::from(step) / 1000.0;
                    viewport.jump_to(Spot::new(0.0, place), &pages);
                    let page = viewport.goal_page(&pages);
                    assert!(page >= seen, "{layout:?} {count}: {page} after {seen}");
                    seen = page;
                }
                if farthest > 0.0 {
                    let last = pages.row_pages(pages.last_page()).start;
                    assert_eq!(seen, last, "{layout:?} {count}");
                }
            }
        }
    }

    #[test]
    fn a_hand_takes_over_from_the_page_that_was_asked_for() {
        let size = PageSize {
            width: 300.0,
            height: 150.0,
        };
        let pages = Arrangement::new(vec![size; 20], PageLayout::Continuous, Turns::None);
        let mut viewport = Viewport::new(wide(), &pages);
        let ask = |viewport: &mut Viewport| {
            viewport.scroll_on_page(19, viewport.page_position(19, &pages), &pages);
            settle(viewport, &pages);
            assert_eq!(viewport.goal_page(&pages), 19);
        };
        ask(&mut viewport);
        viewport.roll_by(Spot::new(0.0, 300.0), &pages);
        viewport.drag_by(Spot::new(0.0, 300.0), Instant::now(), &pages);
        assert_eq!(viewport.goal_page(&pages), 19);
        viewport.roll_by(Spot::new(0.0, -300.0), &pages);
        assert!(viewport.goal_page(&pages) < 19);
        ask(&mut viewport);
        viewport.drag_by(Spot::new(0.0, -300.0), Instant::now(), &pages);
        assert!(viewport.goal_page(&pages) < 19);
        ask(&mut viewport);
        viewport.jump_to(Spot::new(0.0, 0.0), &pages);
        assert!(viewport.goal_page(&pages) < 5);
    }

    #[test]
    fn coasts_after_the_fingers_leave_and_not_after_a_rest() {
        let pages = book(100);
        let mut viewport = Viewport::new(wide(), &pages);
        let mut now = Instant::now();
        for _ in 0..8 {
            now += Duration::from_millis(8);
            viewport.drag_by(Spot::new(0.0, 20.0), now, &pages);
            viewport.advance(FRAME, now, &pages);
        }
        assert_eq!(viewport.position().y, 160.0);
        now += Duration::from_millis(25);
        viewport.advance(FRAME, now, &pages);
        settle(&mut viewport, &pages);
        assert!(viewport.position().y > 600.0);

        let rest = viewport.position().y;
        for distance in [20.0, 6.0, 1.0, 0.4, 0.2, 0.1, 0.1] {
            now += Duration::from_millis(8);
            viewport.drag_by(Spot::new(0.0, distance), now, &pages);
        }
        now += Duration::from_millis(25);
        viewport.advance(FRAME, now, &pages);
        assert!((viewport.position().y - rest - 27.8).abs() < 0.001);
    }

    #[test]
    fn a_wheel_adds_up_and_changes_direction_without_a_jump() {
        let pages = book(100);
        let mut viewport = Viewport::new(wide(), &pages);
        viewport.roll_by(Spot::new(0.0, 100.0), &pages);
        viewport.roll_by(Spot::new(0.0, 100.0), &pages);
        let now = Instant::now();
        for _ in 0..6 {
            viewport.advance(FRAME, now, &pages);
        }
        let place = viewport.position().y;
        assert!(place > 0.0 && place < 200.0);
        viewport.roll_by(Spot::new(0.0, -200.0), &pages);
        assert_eq!(viewport.position().y, place);
        settle(&mut viewport, &pages);
        assert_eq!(viewport.position().y, 0.0);
    }

    #[test]
    fn a_glide_goes_on_while_the_window_changes() {
        let pages = book(30);
        let mut viewport = Viewport::new(wide(), &pages);
        viewport.scroll_on_page(1, viewport.page_position(1, &pages), &pages);
        let now = Instant::now();
        for _ in 0..6 {
            viewport.advance(FRAME, now, &pages);
        }
        let mut width = 1280.0;
        for _ in 0..40 {
            let before = viewport.position().y;
            width -= 20.0;
            viewport.resize(Frame { width, ..wide() }, &pages);
            assert!((viewport.position().y - before).abs() < 40.0);
            viewport.advance(FRAME, now, &pages);
        }
        settle(&mut viewport, &pages);
        assert_eq!(viewport.current_page(&pages), 1);
        assert!((viewport.page_origin(1, &pages).y - 76.0).abs() < 0.5);
    }

    #[test]
    fn keeps_the_reading_position_when_the_window_changes() {
        let pages = book(30);
        let mut viewport = Viewport::new(wide(), &pages);
        viewport.jump_to(viewport.page_position(12, &pages), &pages);
        viewport.resize(
            Frame {
                width: 500.0,
                height: 700.0,
                top: 72.0,
                bottom: 28.0,
                sides: 56.0,
            },
            &pages,
        );
        assert!((viewport.page_origin(12, &pages).y - 72.0).abs() < 0.01);
    }

    fn play(viewport: &mut Viewport, pages: &Arrangement, frames: usize) {
        let now = Instant::now();
        for _ in 0..frames {
            viewport.advance(FRAME, now, pages);
        }
    }

    #[test]
    fn a_single_page_fits_and_stands_in_the_middle() {
        let pages = book_in(9, PageLayout::Single);
        let viewport = Viewport::new(wide(), &pages);
        assert_eq!(viewport.visible_pages(&pages), 0..1);
        let height = 842.0 * 4.0 / 3.0 * viewport.zoom();
        assert!((height - 648.0).abs() < 0.5);
        assert!((viewport.page_origin(0, &pages).y - 76.0).abs() < 0.5);
    }

    #[test]
    fn a_notch_of_the_wheel_turns_one_page() {
        let pages = book_in(9, PageLayout::Single);
        let mut viewport = Viewport::new(wide(), &pages);
        for page in 1..=3 {
            viewport.roll_by(Spot::new(0.0, 108.0), &pages);
            settle(&mut viewport, &pages);
            assert_eq!(viewport.visible_pages(&pages), page..page + 1);
        }
        for _ in 0..8 {
            viewport.roll_by(Spot::new(0.0, -13.5), &pages);
        }
        settle(&mut viewport, &pages);
        assert_eq!(viewport.visible_pages(&pages), 2..3);
        viewport.step_by(Spot::new(0.0, 60.0), &pages);
        settle(&mut viewport, &pages);
        assert_eq!(viewport.visible_pages(&pages), 3..4);
        viewport.roll_by(Spot::new(0.0, 1e9), &pages);
        settle(&mut viewport, &pages);
        assert_eq!(viewport.visible_pages(&pages), 4..5);
    }

    #[test]
    fn a_large_single_page_scrolls_before_it_turns() {
        let pages = book_in(4, PageLayout::Single);
        let mut viewport = Viewport::new(wide(), &pages);
        viewport.zoom_to(1.0, None, &pages);
        settle(&mut viewport, &pages);
        viewport.show_page(1, &pages);
        for _ in 0..3 {
            viewport.roll_by(Spot::new(0.0, 200.0), &pages);
            settle(&mut viewport, &pages);
            assert_eq!(viewport.current_page(&pages), 1);
        }
        viewport.roll_by(Spot::new(0.0, 200.0), &pages);
        settle(&mut viewport, &pages);
        assert_eq!(viewport.current_page(&pages), 2);
        assert!((viewport.page_origin(2, &pages).y - 76.0).abs() < 0.5);
        viewport.roll_by(Spot::new(0.0, -200.0), &pages);
        settle(&mut viewport, &pages);
        let bottom = viewport.page_origin(1, &pages).y + 842.0 * 4.0 / 3.0;
        assert!((bottom - 724.0).abs() < 0.5, "{bottom}");
    }

    #[test]
    fn a_pulled_page_turns_or_falls_back() {
        let pages = book_in(9, PageLayout::Single);
        for (pull, page) in [(1.0, 0), (30.0, 1), (70.0, 1)] {
            let mut viewport = Viewport::new(wide(), &pages);
            let mut now = Instant::now();
            for _ in 0..8 {
                now += Duration::from_millis(8);
                viewport.drag_by(Spot::new(0.0, pull), now, &pages);
                viewport.advance(FRAME, now, &pages);
            }
            settle(&mut viewport, &pages);
            assert_eq!(viewport.visible_pages(&pages), page..page + 1);
            let rest = viewport.page_position(page, &pages);
            assert!((viewport.position().y - rest.y).abs() < 0.01);
        }
    }

    #[test]
    fn a_new_layout_starts_where_the_pages_are() {
        let layouts = PageLayout::ALL.map(|layout| book_in(30, layout));
        let mut viewport = Viewport::new(wide(), &layouts[0]);
        viewport.jump_to(viewport.page_position(12, &layouts[0]), &layouts[0]);
        let mut pages = &layouts[0];
        for next in [1, 2, 3, 0, 2, 0, 1, 3] {
            let before = viewport.shown_leaf(12, pages);
            viewport.rearrange(pages, &layouts[next]);
            pages = &layouts[next];
            let after = viewport.shown_leaf(12, pages);
            assert!((before.center.x - after.center.x).abs() < 0.01);
            assert!((before.center.y - after.center.y).abs() < 0.01);
            assert!((before.zoom - after.zoom).abs() < 1e-4);
            play(&mut viewport, pages, 9);
        }
        settle(&mut viewport, pages);
        assert!(viewport.visible_pages(pages).contains(&12));
        assert!(!viewport.is_rearranging());
        assert_eq!(
            viewport.shown_pages(pages).len(),
            viewport.visible_pages(pages).len()
        );
    }

    #[test]
    fn a_new_layout_keeps_the_page_and_its_height_on_screen() {
        let (one, two) = (book(30), book_in(30, PageLayout::Pairs));
        let mut viewport = Viewport::new(wide(), &one);
        viewport.jump_to(viewport.page_position(12, &one), &one);
        viewport.rearrange(&one, &two);
        settle(&mut viewport, &two);
        assert_eq!(viewport.current_page(&two), 12);
        assert!((viewport.page_origin(12, &two).y - 76.0).abs() < 0.5);
        assert!((viewport.page_origin(13, &two).y - 76.0).abs() < 0.5);
        viewport.rearrange(&two, &one);
        settle(&mut viewport, &one);
        assert!((viewport.page_origin(12, &one).y - 76.0).abs() < 0.5);
    }

    #[test]
    fn reading_goes_on_at_the_same_line() {
        for layout in PageLayout::ALL {
            let pages = book_in(30, layout);
            let mut viewport = Viewport::new(wide(), &pages);
            viewport.zoom_to(1.4, None, &pages);
            settle(&mut viewport, &pages);
            viewport.show_page(7, &pages);
            viewport.nudge(Spot::new(0.0, 300.0), &pages);
            let place = viewport.reading_place(&pages);
            let again = Viewport::resuming(wide(), place, &pages);
            assert!((again.position().y - viewport.position().y).abs() < 0.01);
            assert!((again.position().x - viewport.position().x).abs() < 0.01);
            assert_eq!(again.zoom(), viewport.zoom());
            let shorter = book_in(4, layout);
            let clamped = Viewport::resuming(wide(), place, &shorter);
            assert_eq!(shorter.row_pages(clamped.current_page(&shorter)).end, 4);
        }
    }

    #[test]
    fn a_nonsensical_place_is_harmless() {
        let pages = book(3);
        for value in [f64::NAN, f64::INFINITY, -1e300, 1e300] {
            let place = ReadingPlace {
                fitted: 0,
                page: usize::MAX,
                down: value,
                across: value,
                fit: Fit::Free,
                zoom: value,
            };
            let viewport = Viewport::resuming(wide(), place, &pages);
            assert!(viewport.position().y.is_finite() && viewport.zoom().is_finite());
        }
    }

    #[test]
    fn a_whole_page_fits_in_every_layout() {
        for layout in PageLayout::ALL {
            let pages = book_in(9, layout);
            let mut viewport = Viewport::new(wide(), &pages);
            viewport.show_page(5, &pages);
            viewport.fit_to(Fit::Page, &pages);
            settle(&mut viewport, &pages);
            let page = viewport.current_page(&pages);
            let origin = viewport.page_origin(page, &pages);
            assert!((origin.y - 76.0).abs() < 0.5, "{layout:?} {origin:?}");
            let bottom = origin.y + 842.0 * 4.0 / 3.0 * viewport.zoom();
            assert!(bottom <= 724.5, "{layout:?} {bottom}");
        }
    }

    fn mixed_book() -> Arrangement {
        let sizes = (0..12).map(|page| PageSize {
            width: 300.0 + 90.0 * (page % 5) as f32,
            height: 250.0 + 210.0 * (page % 4) as f32,
        });
        Arrangement::new(sizes.collect(), PageLayout::Continuous, Turns::None)
    }

    #[test]
    fn a_fit_is_finished_when_somebody_scrolls_on() {
        for layout in PageLayout::ALL {
            let pages = book_in(9, layout);
            let mut viewport = Viewport::new(wide(), &pages);
            viewport.zoom_to(1.6, None, &pages);
            settle(&mut viewport, &pages);
            viewport.show_page(3, &pages);
            viewport.fit_to(Fit::Page, &pages);
            let goal = viewport.target_zoom();
            play(&mut viewport, &pages, 5);
            let (mut before, zoom) = (viewport.page_origin(3, &pages).y, viewport.zoom());
            viewport.roll_by(Spot::new(0.0, 40.0), &pages);
            assert_eq!(viewport.zoom(), zoom);
            let now = Instant::now();
            for _ in 0..80 {
                viewport.advance(FRAME, now, &pages);
                let place = viewport.page_origin(3, &pages).y;
                assert!((place - before).abs() < 60.0, "{layout:?} {place} {before}");
                before = place;
            }
            settle(&mut viewport, &pages);
            assert_eq!(viewport.fit(), Fit::Page);
            assert!((viewport.zoom() - goal).abs() < 1e-3, "{layout:?}");
        }
    }

    #[test]
    fn a_page_that_is_called_during_a_fit_is_reached() {
        for layout in PageLayout::ALL {
            let pages = book_in(9, layout);
            let mut viewport = Viewport::new(wide(), &pages);
            viewport.zoom_to(1.6, None, &pages);
            settle(&mut viewport, &pages);
            viewport.fit_to(Fit::Width, &pages);
            play(&mut viewport, &pages, 5);
            let goal = viewport.page_position(6, &pages);
            viewport.scroll_on_page(6, goal, &pages);
            settle(&mut viewport, &pages);
            let top = viewport.page_origin(6, &pages).y;
            assert!((top - 76.0).abs() < 1.5, "{layout:?} {top}");
        }
    }

    #[test]
    fn mixed_pages_are_found_again_exactly() {
        let single = mixed_book();
        for layout in PageLayout::ALL {
            let pages = single.rearranged(layout, Turns::None);
            for fit in [Fit::Automatic, Fit::Width, Fit::Page, Fit::Free] {
                let mut viewport = Viewport::new(wide(), &pages);
                viewport.show_page(2, &pages);
                viewport.fit_to(fit, &pages);
                settle(&mut viewport, &pages);
                let goal = Spot::new(0.0, viewport.limits(&pages).y * 0.6);
                glide_to(&mut viewport, goal, &pages);
                settle(&mut viewport, &pages);
                let place = viewport.reading_place(&pages);
                let again = Viewport::resuming(wide(), place, &pages);
                assert!((again.zoom() - viewport.zoom()).abs() < 1e-3);
                let way = again.position().y - viewport.position().y;
                assert!(way.abs() < 1.0, "{layout:?} {fit:?} {way}");
            }
        }
    }
}
