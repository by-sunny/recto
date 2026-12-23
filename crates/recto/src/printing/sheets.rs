use crate::motion::{Beat, Spring, unit};
use recto_print::SheetView;
use std::cmp::Reverse;

const RESPONSE: f32 = 0.38;
const FADE: f32 = 0.3;
const SHIFT: f32 = 26.0;
const GAP: f32 = 14.0;
const A4: (f32, f32) = (595.3, 841.9);
const GONE: f32 = 0.004;
const COVERED_FROM: f32 = 0.6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub left: f32,
    pub top: f32,
    pub inner_width: f32,
    pub inner_height: f32,
}

#[derive(Debug, Clone)]
struct Course([Spring; 8]);

impl Course {
    fn at(place: Place) -> Self {
        Self(place.values().map(|value| Spring::pixels(value, RESPONSE)))
    }

    fn aim(&mut self, place: Place) {
        for (spring, value) in self.0.iter_mut().zip(place.values()) {
            spring.aim(value);
        }
    }

    fn now(&self) -> Place {
        Place::of(self.0.each_ref().map(Spring::value))
    }

    fn goal(&self) -> Place {
        Place::of(self.0.each_ref().map(Spring::target))
    }

    fn advance(&mut self, beat: Beat) -> bool {
        crate::motion::advance_all(&mut self.0, beat)
    }
}

impl Place {
    fn values(self) -> [f32; 8] {
        [
            self.x,
            self.y,
            self.width,
            self.height,
            self.left,
            self.top,
            self.inner_width,
            self.inner_height,
        ]
    }

    fn of([x, y, width, height, left, top, inner_width, inner_height]: [f32; 8]) -> Self {
        Self {
            x,
            y,
            width,
            height,
            left,
            top,
            inner_width,
            inner_height,
        }
    }

    fn moved(self, across: f32) -> Self {
        Self {
            x: self.x + across,
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Lies,
    Leaves,
    WaitsToBeCovered,
}

#[derive(Debug, Clone)]
struct Paper {
    position: usize,
    page: Option<usize>,
    course: Course,
    share: Spring,
    state: State,
    is_beneath: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShownPaper {
    pub page: Option<usize>,
    pub place: Place,
    pub opacity: f32,
}

pub struct Plan<'a> {
    pub pages: &'a [usize],
    pub is_double_sided: bool,
    pub room: (f32, f32),
    pub view: &'a dyn Fn(usize) -> SheetView,
}

#[derive(Debug, Default)]
pub struct Sheets {
    papers: Vec<Paper>,
    sheet: usize,
    count: usize,
    turned_by: f32,
    is_double_sided: bool,
    starts_at: Option<usize>,
}

fn scale_in(room: (f32, f32), paper: (f32, f32)) -> f32 {
    let fit = |paper: (f32, f32)| (room.0 / paper.0.max(1.0)).min(room.1 / paper.1.max(1.0));
    fit(paper).min(fit(A4).max(fit((A4.1, A4.0))))
}

impl Plan<'_> {
    fn sides(&self) -> usize {
        if self.is_double_sided { 2 } else { 1 }
    }

    fn goals(&self, sheet: usize) -> Vec<(usize, Option<usize>, Place)> {
        let first = sheet * self.sides();
        let Some(front) = self.pages.get(first).copied() else {
            return Vec::new();
        };
        let front_view = (self.view)(front);
        let whole = |view: &SheetView| (view.width as f32, view.height as f32);
        if !self.is_double_sided {
            let scale = scale_in(self.room, whole(&front_view));
            let middle = (self.room.0 / 2.0, self.room.1 / 2.0);
            return vec![(first, Some(front), place_of(&front_view, scale, middle))];
        }
        let back = self.pages.get(first + 1).copied();
        let back_view = back.map_or(front_view, |page| (self.view)(page));
        let beside = ((self.room.0 - GAP) / 2.0, self.room.1);
        let below = (self.room.0, (self.room.1 - GAP) / 2.0);
        let stands = front_view.height >= front_view.width;
        let slot = if stands { beside } else { below };
        let scales = [&front_view, &back_view].map(|view| scale_in(slot, whole(view)));
        let lengths = [(&front_view, scales[0]), (&back_view, scales[1])].map(|(view, scale)| {
            scale
                * if stands {
                    view.width as f32
                } else {
                    view.height as f32
                }
        });
        let along = if stands { self.room.0 } else { self.room.1 };
        let start = (along - lengths[0] - GAP - lengths[1]) / 2.0;
        let middles = [
            start + lengths[0] / 2.0,
            start + lengths[0] + GAP + lengths[1] / 2.0,
        ]
        .map(|middle| {
            if stands {
                (middle, self.room.1 / 2.0)
            } else {
                (self.room.0 / 2.0, middle)
            }
        });
        vec![
            (
                first,
                Some(front),
                place_of(&front_view, scales[0], middles[0]),
            ),
            (first + 1, back, place_of(&back_view, scales[1], middles[1])),
        ]
    }
}

fn place_of(view: &SheetView, scale: f32, (x, y): (f32, f32)) -> Place {
    Place {
        x,
        y,
        width: view.width as f32 * scale,
        height: view.height as f32 * scale,
        left: view.page.left as f32 * scale,
        top: view.page.top as f32 * scale,
        inner_width: view.page.width as f32 * scale,
        inner_height: view.page.height as f32 * scale,
    }
}

impl Sheets {
    pub fn position(&self) -> (usize, usize) {
        (self.sheet, self.count)
    }

    pub fn start_at(&mut self, position: usize) {
        self.starts_at = Some(position);
    }

    pub fn turn(&mut self, step: isize) -> bool {
        let last = self.count.saturating_sub(1);
        let next = self.sheet.saturating_add_signed(step).min(last);
        let has_turned = next != self.sheet;
        if has_turned {
            self.turned_by = if next > self.sheet { 1.0 } else { -1.0 };
            self.sheet = next;
        }
        has_turned
    }

    pub fn wanted_pages(&self, plan: &Plan<'_>) -> Vec<usize> {
        let sides = plan.sides();
        [
            Some(self.sheet),
            self.sheet.checked_add(1),
            self.sheet.checked_sub(1),
        ]
        .into_iter()
        .flatten()
        .flat_map(|sheet| sheet * sides..(sheet + 1) * sides)
        .filter_map(|position| plan.pages.get(position).copied())
        .collect()
    }

    pub fn arrange(&mut self, plan: &Plan<'_>) {
        let changes_sides = self.is_double_sided != plan.is_double_sided && !self.papers.is_empty();
        if changes_sides {
            self.sheet = if plan.is_double_sided {
                self.sheet / 2
            } else {
                self.sheet * 2
            };
        }
        if let Some(position) = self.starts_at.take() {
            self.sheet = position / plan.sides();
        }
        self.is_double_sided = plan.is_double_sided;
        self.count = plan.pages.len().div_ceil(plan.sides());
        self.sheet = self.sheet.min(self.count.saturating_sub(1));
        let goals = plan.goals(self.sheet);
        let is_first = self.papers.is_empty();
        let turned_by = std::mem::take(&mut self.turned_by);
        let front = goals.first().map(|(_, _, place)| *place);
        let staying = self
            .papers
            .iter()
            .find(|paper| goals.iter().any(|goal| goal.0 == paper.position))
            .map(|paper| paper.course.now());
        for paper in &mut self.papers {
            let stays = goals
                .iter()
                .find(|(position, page, _)| *position == paper.position && *page == paper.page);
            if let Some((_, _, place)) = stays {
                paper.course.aim(*place);
                paper.share.aim(1.0);
                paper.state = State::Lies;
                continue;
            }
            if paper.state != State::Lies {
                continue;
            }
            paper.is_beneath = changes_sides;
            if turned_by > 0.0 {
                paper.course.aim(paper.course.goal().moved(-SHIFT));
            } else if let Some(front) = front.filter(|_| changes_sides) {
                paper.course.aim(front);
            } else {
                paper.state = State::WaitsToBeCovered;
                continue;
            }
            paper.state = State::Leaves;
            paper.share.aim(0.0);
        }
        for (position, page, place) in goals {
            let is_known = self.papers.iter().any(|paper| {
                (paper.position, paper.page, paper.state) == (position, page, State::Lies)
            });
            if is_known {
                continue;
            }
            let start = match staying {
                _ if turned_by < 0.0 => place.moved(-SHIFT),
                Some(staying) if changes_sides => staying,
                _ => place,
            };
            let mut course = Course::at(start);
            course.aim(place);
            let lay_there_already = is_first || turned_by > 0.0;
            let mut share = Spring::share(if lay_there_already { 1.0 } else { 0.0 }, FADE);
            share.aim(1.0);
            self.papers.push(Paper {
                position,
                page,
                course,
                share,
                state: State::Lies,
                is_beneath: changes_sides,
            });
        }
    }

    fn arrival(&self) -> f32 {
        self.papers
            .iter()
            .filter(|paper| paper.state == State::Lies)
            .map(|paper| paper.share.value())
            .fold(1.0, f32::min)
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let mut moving = false;
        for paper in &mut self.papers {
            moving |= paper.course.advance(beat);
            moving |= paper.share.advance(beat.for_fading());
        }
        let arrival = self.arrival();
        self.papers.retain(|paper| match paper.state {
            State::Lies => true,
            State::Leaves => paper.share.value() > GONE,
            State::WaitsToBeCovered => arrival < 1.0,
        });
        moving
    }

    pub fn shown(&self) -> Vec<ShownPaper> {
        let covered = unit((self.arrival() - COVERED_FROM) / (1.0 - COVERED_FROM));
        let mut papers: Vec<_> = self.papers.iter().collect();
        papers.sort_by_key(|paper| (!paper.is_beneath, Reverse(paper.position)));
        papers
            .into_iter()
            .map(|paper| ShownPaper {
                page: paper.page,
                place: paper.course.now(),
                opacity: if paper.state == State::WaitsToBeCovered {
                    1.0 - covered
                } else {
                    paper.share.value()
                },
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_print::PageOnSheet;

    const FRAME: Beat = Beat {
        seconds: 1.0 / 120.0,
        instant: false,
    };

    fn upright(_: usize) -> SheetView {
        SheetView {
            width: 595.0,
            height: 842.0,
            page: PageOnSheet {
                left: 20.0,
                top: 28.0,
                width: 555.0,
                height: 786.0,
            },
        }
    }

    fn lying(_: usize) -> SheetView {
        let view = upright(0);
        SheetView {
            width: view.height,
            height: view.width,
            ..view
        }
    }

    fn plan<'a>(
        pages: &'a [usize],
        is_double_sided: bool,
        view: &'a dyn Fn(usize) -> SheetView,
    ) -> Plan<'a> {
        Plan {
            pages,
            is_double_sided,
            room: (200.0, 280.0),
            view,
        }
    }

    fn settle(sheets: &mut Sheets) {
        for _ in 0..400 {
            sheets.advance(FRAME);
        }
        assert!(!sheets.advance(FRAME));
    }

    #[test]
    fn a_sheet_fits_into_its_room_and_lies_down_smoothly() {
        let mut sheets = Sheets::default();
        sheets.arrange(&plan(&[0, 1, 2], false, &upright));
        let before = sheets.shown()[0].place;
        assert!(before.width <= 200.0 && before.height <= 280.0);
        assert!(before.width < before.height);
        sheets.arrange(&plan(&[0, 1, 2], false, &lying));
        let mut widths = vec![before.width];
        for _ in 0..200 {
            sheets.advance(FRAME);
            let shown = sheets.shown();
            assert_eq!(shown.len(), 1);
            widths.push(shown[0].place.width);
        }
        assert!(widths.is_sorted());
        let steps = widths.windows(2).map(|pair| pair[1] - pair[0]);
        assert!(steps.fold(0.0, f32::max) < 8.0);
        let after = sheets.shown()[0].place;
        assert!(after.width > after.height && after.width <= 200.1);
    }

    #[test]
    fn leafing_stops_at_both_ends() {
        let pages = [0, 1, 2];
        let mut sheets = Sheets::default();
        sheets.arrange(&plan(&pages, false, &upright));
        assert_eq!(sheets.position(), (0, 3));
        assert!(!sheets.turn(-1));
        assert!(sheets.turn(1) && sheets.turn(1) && !sheets.turn(1));
        sheets.arrange(&plan(&pages, false, &upright));
        assert_eq!(sheets.shown().len(), 2);
        settle(&mut sheets);
        assert_eq!(sheets.shown().len(), 1);
        assert_eq!(sheets.shown()[0].page, Some(2));
        assert_eq!(sheets.wanted_pages(&plan(&pages, false, &upright)), [2, 1]);
    }

    #[test]
    fn the_paper_never_turns_pale_while_it_is_leafed() {
        let pages: Vec<usize> = (0..9).collect();
        for is_double_sided in [false, true] {
            let mut sheets = Sheets::default();
            let plan = plan(&pages, is_double_sided, &upright);
            sheets.arrange(&plan);
            for (step, frames) in [(1, 200), (1, 9), (1, 9), (-1, 12), (-1, 200), (1, 200)] {
                assert!(sheets.turn(step));
                sheets.arrange(&plan);
                for _ in 0..frames {
                    sheets.advance(FRAME);
                    let seen_through = sheets
                        .shown()
                        .iter()
                        .filter(|paper| paper.place.x < 100.0 || !is_double_sided)
                        .map(|paper| 1.0 - paper.opacity)
                        .product::<f32>();
                    assert!(seen_through < 0.12, "{seen_through}");
                }
            }
            settle(&mut sheets);
            assert_eq!(sheets.shown().len(), if is_double_sided { 2 } else { 1 });
        }
    }

    #[test]
    fn a_sheet_that_is_leafed_away_turns_around_where_it_is() {
        let pages = [0, 1, 2];
        let mut sheets = Sheets::default();
        sheets.arrange(&plan(&pages, false, &upright));
        let rest = sheets.shown()[0].place.x;
        sheets.turn(1);
        sheets.arrange(&plan(&pages, false, &upright));
        for _ in 0..8 {
            sheets.advance(FRAME);
        }
        let away = sheets
            .shown()
            .last()
            .map(|paper| (paper.page, paper.place.x));
        let (page, x) = away.expect("the first sheet");
        assert_eq!(page, Some(0));
        assert!(x < rest);
        sheets.turn(-1);
        sheets.arrange(&plan(&pages, false, &upright));
        assert_eq!(sheets.shown().last().map(|paper| paper.place.x), Some(x));
        settle(&mut sheets);
        assert_eq!(sheets.shown().len(), 1);
        assert_eq!(sheets.shown()[0].page, Some(0));
    }

    #[test]
    fn both_sides_of_a_sheet_lie_beside_each_other() {
        let pages = [4, 5, 6];
        let mut sheets = Sheets::default();
        sheets.arrange(&plan(&pages, false, &upright));
        sheets.turn(1);
        sheets.turn(1);
        sheets.arrange(&plan(&pages, false, &upright));
        settle(&mut sheets);
        sheets.arrange(&plan(&pages, true, &upright));
        assert_eq!(sheets.position(), (1, 2));
        settle(&mut sheets);
        let shown = sheets.shown();
        assert_eq!(shown.len(), 2);
        assert_eq!((shown[1].page, shown[0].page), (Some(6), None));
        let (front, back) = (shown[1].place, shown[0].place);
        assert!(front.x + front.width / 2.0 < back.x - back.width / 2.0);
        assert!(back.x + back.width / 2.0 <= 200.1);
        sheets.arrange(&plan(&pages, true, &lying));
        settle(&mut sheets);
        let shown = sheets.shown();
        assert!(shown[1].place.y < shown[0].place.y);
        sheets.arrange(&plan(&pages, false, &upright));
        settle(&mut sheets);
        assert_eq!(sheets.position(), (2, 3));
        assert_eq!(sheets.shown().len(), 1);
    }

    #[test]
    fn the_first_sheet_shown_is_the_one_with_the_wanted_page() {
        let pages: Vec<usize> = (0..10).collect();
        for (is_double_sided, sheet) in [(false, 4), (true, 2)] {
            let mut sheets = Sheets::default();
            sheets.start_at(4);
            sheets.arrange(&plan(&pages, is_double_sided, &upright));
            assert_eq!(sheets.position().0, sheet);
            sheets.arrange(&plan(&pages, is_double_sided, &upright));
            assert_eq!(sheets.position().0, sheet);
        }
    }

    #[test]
    fn fewer_pages_move_the_view_to_the_last_sheet() {
        let mut sheets = Sheets::default();
        sheets.arrange(&plan(&[0, 1, 2, 3], false, &upright));
        sheets.turn(3);
        sheets.arrange(&plan(&[7], false, &upright));
        assert_eq!(sheets.position(), (0, 1));
        settle(&mut sheets);
        assert_eq!(sheets.shown()[0].page, Some(7));
        sheets.arrange(&plan(&[], false, &upright));
        settle(&mut sheets);
        assert!(sheets.shown().is_empty());
        assert_eq!(sheets.position(), (0, 0));
    }
}
