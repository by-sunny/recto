use crate::arrangement::Arrangement;
use crate::momentum::Momentum;
pub use crate::momentum::Spot;
use crate::motion::{Beat, Spring};
use std::time::Instant;

pub const LOWEST_ZOOM: f64 = 0.1;
pub const HIGHEST_ZOOM: f64 = 16.0;
pub const ZOOM_STEP: f64 = 1.2;
const SIDE_ROOM: f64 = 56.0;
const SCROLL_ROOM: f64 = 40.0;
const LARGEST_AUTOMATIC_ZOOM: f64 = 1.0;
const ZOOM_RESPONSE: f32 = 0.36;
const ZOOM_TOLERANCE: f32 = 0.0005;
const GLIDE_RESPONSE: f32 = 0.5;
const WHEEL_RESPONSE: f32 = 0.24;
const GLIDE_TOLERANCE: f32 = 0.3;
const LONGEST_GLIDE_IN_VIEWS: f64 = 2.5;
const READING_LINE: f64 = 0.45;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Automatic,
    Width,
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub width: f64,
    pub height: f64,
    pub top: f64,
    pub bottom: f64,
}

#[derive(Debug, Clone, Copy)]
struct Hold {
    view: Spot,
    sheet: Spot,
}

#[derive(Debug, Clone)]
struct Glide {
    goal: Spot,
    across: Spring,
    down: Spring,
}

#[derive(Debug)]
pub struct Viewport {
    frame: Frame,
    fit: Fit,
    zoom: Spring,
    position: Spot,
    hold: Option<Hold>,
    glide: Option<Glide>,
    momentum: Momentum,
}

fn level(zoom: f64) -> f32 {
    zoom.clamp(LOWEST_ZOOM, HIGHEST_ZOOM).log2() as f32
}

impl Viewport {
    pub fn new(frame: Frame, pages: &Arrangement) -> Self {
        let mut viewport = Self {
            frame,
            fit: Fit::Automatic,
            zoom: Spring::with_tolerance(0.0, ZOOM_RESPONSE, ZOOM_TOLERANCE),
            position: Spot::new(0.0, 0.0),
            hold: None,
            glide: None,
            momentum: Momentum::default(),
        };
        if let Some(zoom) = viewport.fitting_zoom(pages) {
            viewport.zoom.jump(level(zoom));
        }
        viewport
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
        self.zoom.is_moving() || self.glide.is_some() || self.momentum.is_active()
    }

    pub fn speed(&self) -> f64 {
        if let Some(speed) = self.momentum.speed() {
            return speed.y;
        }
        self.glide
            .as_ref()
            .map_or(0.0, |glide| -f64::from(glide.down.velocity()))
    }

    fn fitting_zoom(&self, pages: &Arrangement) -> Option<f64> {
        let width = ((self.frame.width - SIDE_ROOM) / pages.width().max(1.0)).max(LOWEST_ZOOM);
        match self.fit {
            Fit::Automatic => Some(width.min(LARGEST_AUTOMATIC_ZOOM)),
            Fit::Width => Some(width),
            Fit::Free => None,
        }
    }

    fn content_width(&self, pages: &Arrangement) -> f64 {
        self.frame
            .width
            .max(pages.width() * self.zoom() + SCROLL_ROOM)
    }

    fn limits(&self, pages: &Arrangement) -> Spot {
        let height = pages.height() * self.zoom() + self.frame.top + self.frame.bottom;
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
            self.middle(pages) - width * zoom / 2.0,
            self.frame.top + pages.top(page) * zoom - self.position.y,
        )
    }

    fn sheet_spot(&self, view: Spot, pages: &Arrangement) -> Spot {
        let zoom = self.zoom();
        Spot::new(
            (view.x - self.middle(pages)) / zoom,
            (view.y + self.position.y - self.frame.top) / zoom,
        )
    }

    fn restore(&mut self, hold: Hold, pages: &Arrangement) {
        let zoom = self.zoom();
        let wanted = Spot::new(
            self.content_width(pages) / 2.0 + hold.sheet.x * zoom - hold.view.x,
            self.frame.top + hold.sheet.y * zoom - hold.view.y,
        );
        self.position = self.within(wanted, pages);
    }

    pub fn visible_pages(&self, pages: &Arrangement) -> std::ops::Range<usize> {
        self.pages_between(0.0, self.frame.height, pages)
    }

    pub fn pages_between(&self, from: f64, to: f64, pages: &Arrangement) -> std::ops::Range<usize> {
        let zoom = self.zoom();
        let depth = |y: f64| (y + self.position.y - self.frame.top) / zoom;
        pages.between(depth(from), depth(to))
    }

    pub fn current_page(&self, pages: &Arrangement) -> usize {
        let line = Spot::new(0.0, self.frame.height * READING_LINE);
        let page = pages.page_at(self.sheet_spot(line, pages).y);
        page.min(pages.page_count().saturating_sub(1))
    }

    pub fn resize(&mut self, frame: Frame, pages: &Arrangement) {
        if self.frame == frame {
            return;
        }
        let view = Spot::new(self.frame.width / 2.0, self.frame.top);
        let sheet = self.sheet_spot(view, pages);
        let was_at_top = self.position.y <= 0.0;
        let zoom_before = self.zoom();
        if let Some(hold) = &mut self.hold {
            hold.view.x += (frame.width - self.frame.width) / 2.0;
        }
        self.frame = frame;
        if let Some(zoom) = self.fitting_zoom(pages) {
            if self.zoom.is_moving() {
                self.zoom.aim(level(zoom));
            } else {
                self.zoom.jump(level(zoom));
            }
        }
        let glide = self.glide.take();
        let view = Spot::new(frame.width / 2.0, frame.top);
        self.restore(Hold { view, sheet }, pages);
        match glide {
            Some(glide) => self.carry_on(glide, self.zoom() / zoom_before, pages),
            None if was_at_top => self.position.y = 0.0,
            None => {}
        }
    }

    fn carry_on(&mut self, mut glide: Glide, stretch: f64, pages: &Arrangement) {
        glide.across.stretch(stretch as f32);
        glide.down.stretch(stretch as f32);
        let across = self.position.x + f64::from(glide.across.value());
        glide.goal = self.within(Spot::new(across, glide.goal.y * stretch), pages);
        self.glide = Some(glide);
    }

    pub fn stop(&mut self) {
        self.glide = None;
        self.momentum.stop();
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
        if let Some(hold) = self.hold.take() {
            self.restore(hold, pages);
        }
    }

    pub fn fit_to(&mut self, fit: Fit, pages: &Arrangement) {
        self.stop();
        self.fit = fit;
        self.hold_at(None, pages);
        if let Some(zoom) = self.fitting_zoom(pages) {
            self.zoom.aim(level(zoom));
        }
    }

    fn hold_at(&mut self, around: Option<Spot>, pages: &Arrangement) {
        let view =
            around.unwrap_or_else(|| Spot::new(self.frame.width / 2.0, self.frame.height / 2.0));
        self.hold = Some(Hold {
            view,
            sheet: self.sheet_spot(view, pages),
        });
    }

    fn release_zoom(&mut self) {
        self.hold = None;
        if self.zoom.is_moving() {
            self.zoom.jump(self.zoom.value());
        }
    }

    pub fn drag_by(&mut self, distance: Spot, now: Instant, pages: &Arrangement) {
        self.release_zoom();
        self.glide = None;
        self.momentum.touch(distance, now);
        self.position = self.within(self.position.plus(distance), pages);
    }

    pub fn nudge(&mut self, distance: Spot, pages: &Arrangement) {
        self.stop();
        self.position = self.within(self.position.plus(distance), pages);
    }

    pub fn roll_by(&mut self, distance: Spot, pages: &Arrangement) {
        self.release_zoom();
        self.momentum.stop();
        let from = self
            .glide
            .as_ref()
            .map_or(self.position, |glide| glide.goal);
        let goal = Spot::new(from.x + distance.x, from.y + distance.y);
        self.glide_to(goal, WHEEL_RESPONSE, pages);
    }

    pub fn scroll_to(&mut self, goal: Spot, pages: &Arrangement) {
        self.release_zoom();
        self.momentum.stop();
        self.glide_to(goal, GLIDE_RESPONSE, pages);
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
        });
    }

    pub fn jump_to(&mut self, goal: Spot, pages: &Arrangement) {
        self.stop();
        self.release_zoom();
        self.position = self.within(goal, pages);
    }

    pub fn page_position(&self, page: usize, pages: &Arrangement) -> Spot {
        Spot::new(self.position.x, pages.top(page) * self.target_zoom())
    }

    pub fn goal_page(&self, pages: &Arrangement) -> usize {
        let Some(glide) = &self.glide else {
            return self.current_page(pages);
        };
        let line = glide.goal.y + self.frame.height * READING_LINE - self.frame.top;
        pages
            .page_at(line / self.zoom())
            .min(pages.page_count().saturating_sub(1))
    }

    pub fn goal(&self) -> Spot {
        self.glide
            .as_ref()
            .map_or(self.position, |glide| glide.goal)
    }

    pub fn advance(&mut self, beat: Beat, now: Instant, pages: &Arrangement) -> bool {
        let mut moved = false;
        if self.zoom.advance(beat) {
            moved = true;
            if let Some(hold) = self.hold {
                self.restore(hold, pages);
            }
            if !self.zoom.is_moving() {
                self.hold = None;
            }
        }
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
        if let Some(distance) = self.momentum.advance(beat, now) {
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
    use recto_document::PageSize;
    use std::time::Duration;

    const FRAME: Beat = Beat {
        seconds: 1.0 / 120.0,
        instant: false,
    };

    fn book(count: usize) -> Arrangement {
        Arrangement::from_sizes(vec![
            PageSize {
                width: 595.0,
                height: 842.0,
            };
            count
        ])
    }

    fn wide() -> Frame {
        Frame {
            width: 1280.0,
            height: 800.0,
            top: 76.0,
            bottom: 76.0,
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
        let before = viewport.sheet_spot(pointer, &pages);
        viewport.zoom_to(3.0, Some(pointer), &pages);
        let mut now = Instant::now();
        while viewport.is_zooming() {
            now += Duration::from_micros(8333);
            viewport.advance(FRAME, now, &pages);
            let after = viewport.sheet_spot(pointer, &pages);
            assert!((after.y - before.y).abs() < 0.5);
        }
        assert!((viewport.sheet_spot(pointer, &pages).x - before.x).abs() < 0.5);
        assert!((viewport.zoom() - 3.0).abs() < 1e-3);
    }

    #[test]
    fn stays_inside_the_document() {
        let pages = book(2);
        let mut viewport = Viewport::new(wide(), &pages);
        viewport.scroll_to(Spot::new(-50.0, 1e12), &pages);
        settle(&mut viewport, &pages);
        assert_eq!(viewport.position(), viewport.limits(&pages));
        assert_eq!(viewport.current_page(&pages), 1);
    }

    #[test]
    fn a_long_way_is_shortened_but_ends_exactly() {
        let pages = book(5000);
        let mut viewport = Viewport::new(wide(), &pages);
        let goal = viewport.page_position(4321, &pages);
        viewport.scroll_to(goal, &pages);
        assert!((goal.y - viewport.position().y).abs() <= 800.0 * LONGEST_GLIDE_IN_VIEWS + 1.0);
        settle(&mut viewport, &pages);
        assert_eq!(viewport.position(), goal);
        assert_eq!(viewport.current_page(&pages), 4321);
        assert!((viewport.page_origin(4321, &pages).y - 76.0).abs() < 1e-6);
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
        viewport.scroll_to(viewport.page_position(1, &pages), &pages);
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
            },
            &pages,
        );
        assert!((viewport.page_origin(12, &pages).y - 72.0).abs() < 0.01);
    }
}
