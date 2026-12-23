use crate::motion::{Beat, Spring, advance_all, mix, unit};
use gpui::{SharedString, WindowButton};
use std::ops::Range;

pub const SIDE_WIDTH: f32 = 204.0;
pub const BUTTON: f32 = 34.0;
pub const GROUP_HEIGHT: f32 = 46.0;
pub const BAR_HEIGHT: f32 = 54.0;
pub const GROUP_MARGIN: f32 = 14.0;
pub const GROUP_PADDING: f32 = 6.0;
pub const BAR_PADDING: f32 = 10.0;
pub const TAB_HEIGHT: f32 = 32.0;
pub const TAB_PADDING: f32 = 13.0;
pub const WIDEST_TAB: f32 = 230.0;
const NARROWEST_TAB: f32 = 72.0;
const TAB_GAP: f32 = 2.0;
pub const SLOT_GAP: f32 = 2.0;
pub const WIDE_GAP: f32 = 10.0;
pub const FIELD_WIDTH: f32 = 178.0;
pub const NARROWEST_HITS: f32 = 52.0;
pub const DOT: f32 = 18.0;
pub const HALO: f32 = 26.0;
pub const DOT_STEP_ACROSS: f32 = 27.0;
pub const DOT_STEP_DOWN: f32 = 28.0;
pub const SHADES_WIDTH: f32 = 117.0;
pub const SHADES_HEIGHT: f32 = 118.0;
pub const PALETTE_WIDTH: f32 = 48.0;
pub const PALETTE_PADDING: f32 = 7.0;
pub const PALETTE_GAP: f32 = 3.0;
pub const PALETTE_TOP: f32 = 74.0;
pub const FOOT_HEIGHT: f32 = 40.0;
pub const FOOT_MARGIN: f32 = 16.0;

const ROW_RESPONSE: f32 = 0.38;
const ARRIVING: f32 = 0.42;
const LEAVING: f32 = 0.2;
const TAB_RESPONSE: f32 = 0.36;
const LIFT_RESPONSE: f32 = 0.16;
const GONE: f32 = 0.01;
const ROW_STAGGER: f32 = 0.05;
const KIT_STAGGER: f32 = 0.12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Read,
    Search,
    Markup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    Highlight,
    Underline,
    Draw,
    Text,
    Note,
    Signature,
}

impl Tool {
    pub const ALL: [Self; 6] = [
        Self::Highlight,
        Self::Underline,
        Self::Draw,
        Self::Text,
        Self::Note,
        Self::Signature,
    ];

    pub fn marks_text(self) -> bool {
        matches!(self, Self::Highlight | Self::Underline)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shade {
    Yellow,
    Green,
    Pink,
    Blue,
}

impl Shade {
    pub const ALL: [Self; 4] = [Self::Yellow, Self::Green, Self::Pink, Self::Blue];

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    PageNumber,
    ZoomOut,
    ZoomValue,
    ZoomIn,
    Search,
    Field,
    Hits,
    Previous,
    Next,
    CloseSearch,
    Pen,
    More,
    Tool(Tool),
    Shades,
    Undo,
    Window(WindowButton),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrival {
    pub share: f32,
    pub live: bool,
    pub zone: Zone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Zone {
    #[default]
    Top,
    Palette,
    Side,
    Foot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Piece {
    Slot(Slot, f32),
    Gap,
}

pub fn stagger(share: f32, index: usize, step: f32) -> f32 {
    let delay = index as f32 * step;
    unit(share * (1.0 + delay) - delay)
}

#[derive(Debug)]
struct SlotMotion {
    slot: Slot,
    order: usize,
    width: f32,
    live: bool,
    presence: Spring,
    from_right: Spring,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedSlot {
    pub slot: Slot,
    pub from_right: f32,
    pub width: f32,
    pub share: f32,
    pub live: bool,
}

#[derive(Debug)]
pub struct Row {
    slots: Vec<SlotMotion>,
    width: Spring,
    started: bool,
}

impl Default for Row {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            width: Spring::pixels(0.0, ROW_RESPONSE),
            started: false,
        }
    }
}

impl Row {
    pub fn natural_width(pieces: &[Piece]) -> f32 {
        let widths: f32 = pieces
            .iter()
            .map(|piece| match piece {
                Piece::Slot(_, width) => *width,
                Piece::Gap => WIDE_GAP,
            })
            .sum();
        widths + SLOT_GAP * pieces.len().saturating_sub(1) as f32
    }

    pub fn show(&mut self, pieces: &[Piece]) {
        for motion in &mut self.slots {
            motion.live = false;
        }
        let mut right = 0.0;
        let mut order = pieces.len();
        for piece in pieces.iter().rev() {
            order -= 1;
            match *piece {
                Piece::Gap => right += WIDE_GAP,
                Piece::Slot(slot, width) => {
                    right += width;
                    self.place(slot, order, width, right);
                }
            }
            right += SLOT_GAP;
        }
        let natural = Self::natural_width(pieces);
        if self.started {
            self.width.aim(natural);
        } else {
            self.width.jump(natural);
            self.started = true;
        }
        for motion in &mut self.slots {
            if !motion.live {
                motion.presence.aim_with(0.0, LEAVING);
            }
        }
    }

    fn place(&mut self, slot: Slot, order: usize, width: f32, from_right: f32) {
        if let Some(motion) = self.slots.iter_mut().find(|motion| motion.slot == slot) {
            if motion.presence.value() < GONE {
                motion.from_right.jump(from_right);
            }
            motion.live = true;
            motion.order = order;
            motion.width = width;
            motion.from_right.aim(from_right);
            motion.presence.aim_with(1.0, ARRIVING);
            return;
        }
        let mut presence = Spring::share(if self.started { 0.0 } else { 1.0 }, ARRIVING);
        presence.aim(1.0);
        self.slots.push(SlotMotion {
            slot,
            order,
            width,
            live: true,
            presence,
            from_right: Spring::pixels(from_right, ROW_RESPONSE),
        });
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let mut moving = self.width.advance(beat);
        for motion in &mut self.slots {
            moving |= motion.presence.advance(beat);
            moving |= motion.from_right.advance(beat);
        }
        self.slots
            .retain(|motion| motion.live || motion.presence.is_moving());
        moving
    }

    pub fn width(&self) -> f32 {
        self.width.value()
    }

    pub fn placed(&self) -> Vec<PlacedSlot> {
        let search = self
            .slots
            .iter()
            .find(|motion| motion.slot == Slot::Search)
            .map(|motion| motion.from_right.value());
        let mut placed: Vec<_> = self
            .slots
            .iter()
            .map(|motion| {
                let from_right = match (motion.slot, search) {
                    (Slot::Field, Some(search)) => search - BUTTON - SLOT_GAP,
                    _ => motion.from_right.value(),
                };
                PlacedSlot {
                    slot: motion.slot,
                    from_right,
                    width: motion.width,
                    share: stagger(motion.presence.value(), motion.order, ROW_STAGGER),
                    live: motion.live,
                }
            })
            .collect();
        placed.sort_by(|a, b| b.from_right.total_cmp(&a.from_right));
        placed
    }

    pub fn center_from_right(&self, slot: Slot) -> Option<f32> {
        self.slots
            .iter()
            .find(|motion| motion.slot == slot && motion.live)
            .map(|motion| motion.from_right.value() - motion.width / 2.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(pub u64);

#[derive(Debug, Clone)]
pub struct TabLabel {
    pub id: TabId,
    pub title: SharedString,
    pub natural: f32,
}

#[derive(Debug)]
struct TabMotion {
    label: TabLabel,
    live: bool,
    presence: Spring,
    width: Spring,
    shift: Spring,
}

#[derive(Debug, Clone)]
pub struct PlacedTab {
    pub label: TabLabel,
    pub x: f32,
    pub width: f32,
    pub share: f32,
    pub live: bool,
}

#[derive(Debug)]
pub struct TabStrip {
    tabs: Vec<TabMotion>,
    slab_left: Spring,
    slab_width: Spring,
    scrolled: Spring,
    current: Option<TabId>,
    held: Option<(TabId, f32)>,
    lift: Spring,
    lifted: Option<TabId>,
    room: Spring,
}

impl Default for TabStrip {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            slab_left: Spring::pixels(0.0, TAB_RESPONSE),
            slab_width: Spring::pixels(0.0, TAB_RESPONSE),
            scrolled: Spring::pixels(0.0, TAB_RESPONSE),
            current: None,
            held: None,
            lift: Spring::share(0.0, LIFT_RESPONSE),
            lifted: None,
            room: Spring::pixels(0.0, TAB_RESPONSE),
        }
    }
}

pub fn equal_share(naturals: &[f32], room: f32) -> f32 {
    let mut sorted = naturals.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut left = room;
    for (index, natural) in sorted.iter().enumerate() {
        let share = left / (sorted.len() - index) as f32;
        if *natural > share {
            return share;
        }
        left -= natural;
    }
    f32::INFINITY
}

impl TabStrip {
    pub fn show(&mut self, labels: &[TabLabel], current: Option<TabId>, room: f32, resized: bool) {
        let was_empty = self.tabs.iter().all(|tab| !tab.live);
        for tab in &mut self.tabs {
            tab.live = false;
        }
        self.follow_order(labels);
        let gaps = TAB_GAP * labels.len().saturating_sub(1) as f32;
        let naturals: Vec<f32> = labels
            .iter()
            .map(|label| label.natural.min(WIDEST_TAB))
            .collect();
        let widest = equal_share(&naturals, room - gaps).max(NARROWEST_TAB);
        if was_empty || (resized && !self.room.is_moving()) {
            self.room.jump(room);
        } else {
            self.room.aim(room);
        }
        for (index, (label, natural)) in labels.iter().zip(naturals).enumerate() {
            let width = natural.min(widest);
            let found = self.tabs.iter().position(|tab| tab.label.id == label.id);
            if let Some(found) = found {
                let tab = &mut self.tabs[found];
                tab.live = true;
                tab.label = label.clone();
                tab.presence.aim(1.0);
                if resized && !tab.width.is_moving() {
                    tab.width.jump(width);
                } else {
                    tab.width.aim(width);
                }
                continue;
            }
            let mut presence = Spring::share(if was_empty { 1.0 } else { 0.0 }, TAB_RESPONSE);
            presence.aim(1.0);
            let after = labels[..index]
                .iter()
                .rev()
                .find_map(|before| self.tabs.iter().position(|tab| tab.label.id == before.id))
                .map_or(0, |found| found + 1);
            self.tabs.insert(
                after,
                TabMotion {
                    label: label.clone(),
                    live: true,
                    presence,
                    width: Spring::pixels(width, TAB_RESPONSE),
                    shift: Spring::pixels(0.0, TAB_RESPONSE),
                },
            );
        }
        for tab in &mut self.tabs {
            if !tab.live {
                tab.presence.aim(0.0);
            }
        }
        self.aim_slab(current, was_empty || resized);
    }

    fn follow_order(&mut self, labels: &[TabLabel]) {
        let wanted: Vec<TabId> = labels
            .iter()
            .map(|label| label.id)
            .filter(|id| self.tabs.iter().any(|tab| tab.label.id == *id))
            .collect();
        let is_wanted = |tab: &TabMotion| wanted.contains(&tab.label.id);
        let known = self.tabs.iter().filter(|tab| is_wanted(tab));
        if known.map(|tab| tab.label.id).eq(wanted.iter().copied()) {
            return;
        }
        let before: Vec<_> = self
            .placed()
            .into_iter()
            .map(|tab| (tab.label.id, tab.x))
            .collect();
        let mut waiting: Vec<_> = std::mem::take(&mut self.tabs)
            .into_iter()
            .map(Some)
            .collect();
        let mut next = wanted.iter();
        for index in 0..waiting.len() {
            let stays = waiting[index]
                .as_ref()
                .is_some_and(|tab| !wanted.contains(&tab.label.id));
            let from = if stays {
                Some(index)
            } else {
                next.next().and_then(|id| {
                    waiting
                        .iter()
                        .position(|tab| tab.as_ref().is_some_and(|tab| tab.label.id == *id))
                })
            };
            if let Some(tab) = from.and_then(|from| waiting[from].take()) {
                self.tabs.push(tab);
            }
        }
        self.tabs.extend(waiting.into_iter().flatten());
        for tab in &mut self.tabs {
            tab.shift.jump_keeping_speed(0.0);
        }
        let after = self.placed();
        for (tab, now) in self.tabs.iter_mut().zip(after) {
            let old = before.iter().find(|(id, _)| *id == tab.label.id);
            if let Some((_, old)) = old {
                tab.shift.jump_keeping_speed(old - now.x);
                tab.shift.aim(0.0);
            }
        }
    }

    pub fn hold(&mut self, id: TabId, x: f32) {
        if self.held.is_none() {
            self.lift.aim(1.0);
            self.lifted = Some(id);
        }
        self.held = Some((id, x));
    }

    pub fn lift_of(&self, id: TabId) -> f32 {
        if self.lifted == Some(id) {
            self.lift.value()
        } else {
            0.0
        }
    }

    pub fn highest_lift(&self) -> f32 {
        if self.lifted.is_some() {
            self.lift.value().clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    pub fn let_go(&mut self) {
        let Some((id, x)) = self.held.take() else {
            return;
        };
        self.lift.aim(0.0);
        let rest = self.placed().into_iter().find(|tab| tab.label.id == id);
        let tab = self.tabs.iter_mut().find(|tab| tab.label.id == id);
        if let (Some(rest), Some(tab)) = (rest, tab) {
            let shift = tab.shift.value() + x - rest.x;
            tab.shift.jump(shift);
            tab.shift.aim(0.0);
        }
    }

    pub fn order_at(&self, id: TabId, x: f32) -> Option<usize> {
        let scrolled = self.scrolled.target();
        let width = self
            .tabs
            .iter()
            .find(|tab| tab.label.id == id)?
            .width
            .target();
        let middle = x + scrolled + width / 2.0;
        let mut left = 0.0;
        let mut order = 0;
        for tab in self
            .tabs
            .iter()
            .filter(|tab| tab.live && tab.label.id != id)
        {
            let own = tab.width.target();
            if left + own / 2.0 + width / 2.0 < middle {
                order += 1;
            }
            left += own + TAB_GAP;
        }
        Some(order)
    }

    fn aim_slab(&mut self, current: Option<TabId>, at_once: bool) {
        self.current = current;
        let mut left = 0.0;
        let mut found = None;
        for tab in self.tabs.iter().filter(|tab| tab.live) {
            if Some(tab.label.id) == current {
                found = Some((left, tab.width.target()));
            }
            left += tab.width.target() + TAB_GAP;
        }
        let whole = (left - TAB_GAP).max(0.0);
        let room = self.room.target();
        let farthest = (whole - room).max(0.0);
        let Some((slab_left, slab_width)) = found else {
            self.scrolled.aim(self.scrolled.target().min(farthest));
            return;
        };
        if let Some((_, x)) = self.held.filter(|(id, _)| Some(*id) == current) {
            self.slab_left.jump(x + self.scrolled.value());
            self.slab_width.jump(slab_width);
        } else if at_once && !self.slab_left.is_moving() {
            self.slab_left.jump(slab_left);
            self.slab_width.jump(slab_width);
        } else {
            self.slab_left.aim(slab_left);
            self.slab_width.aim(slab_width);
        }
        let shown = self.scrolled.target();
        let lowest = (slab_left + slab_width - room).max(0.0);
        self.scrolled
            .aim(shown.clamp(lowest.min(slab_left), slab_left).min(farthest));
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let mut moving = self.slab_left.advance(beat);
        moving |= self.slab_width.advance(beat);
        moving |= self.scrolled.advance(beat);
        moving |= self.room.advance(beat);
        moving |= self.lift.advance(beat);
        for tab in &mut self.tabs {
            moving |= tab.presence.advance(beat);
            moving |= tab.width.advance(beat);
            moving |= tab.shift.advance(beat);
        }
        self.tabs.retain(|tab| tab.live || tab.presence.is_moving());
        moving
    }

    pub fn natural_width(labels: &[TabLabel]) -> f32 {
        let widths: f32 = labels
            .iter()
            .map(|label| label.natural.min(WIDEST_TAB))
            .sum();
        widths + TAB_GAP * labels.len().saturating_sub(1) as f32
    }

    fn whole_width(&self) -> f32 {
        let (widths, gaps) = self.tabs.iter().fold((0.0, 0.0), |(widths, gaps), tab| {
            let share = tab.presence.value();
            (widths + tab.width.value() * share, gaps + TAB_GAP * share)
        });
        (widths + (gaps - TAB_GAP).max(0.0)).max(0.0)
    }

    pub fn width(&self) -> f32 {
        self.whole_width().min(self.room.value().max(0.0))
    }

    pub fn overflow(&self) -> (f32, f32) {
        let scrolled = self.scrolled.value();
        (
            unit(scrolled / 12.0),
            unit((self.whole_width() - self.room.value() - scrolled) / 12.0),
        )
    }

    pub fn slab(&self) -> Range<f32> {
        let left = self.slab_left.value() - self.scrolled.value();
        left..left + self.slab_width.value()
    }

    pub fn has_slab(&self) -> bool {
        self.current.is_some() && !self.tabs.is_empty()
    }

    pub fn placed(&self) -> Vec<PlacedTab> {
        let mut x = -self.scrolled.value();
        self.tabs
            .iter()
            .map(|tab| {
                let share = tab.presence.value();
                let width = tab.width.value() * share;
                let held = self.held.filter(|(id, _)| *id == tab.label.id);
                let placed = PlacedTab {
                    label: tab.label.clone(),
                    x: held.map_or(x + tab.shift.value(), |(_, held)| held),
                    width,
                    share,
                    live: tab.live,
                };
                x += width + TAB_GAP * share;
                placed
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }
}

#[derive(Debug)]
pub struct Kit {
    x: Spring,
    y: Spring,
    width: Spring,
    height: Spring,
    show: Spring,
    content: Spring,
}

impl Default for Kit {
    fn default() -> Self {
        Self {
            x: Spring::pixels(0.0, 0.34),
            y: Spring::pixels(0.0, 0.42),
            width: Spring::pixels(0.0, 0.34),
            height: Spring::pixels(0.0, 0.46),
            show: Spring::share(0.0, 0.3),
            content: Spring::share(0.0, 0.5),
        }
    }
}

impl Kit {
    pub fn natural_height() -> f32 {
        let pieces = Tool::ALL.len() + 2;
        PALETTE_PADDING * 2.0
            + BUTTON * (Tool::ALL.len() + 1) as f32
            + SHADES_HEIGHT
            + PALETTE_GAP * (pieces - 1) as f32
    }

    pub fn lowest_window() -> f32 {
        PALETTE_TOP + Self::natural_height() + GROUP_MARGIN
    }

    pub fn goal(window_width: f32, window_height: f32) -> Rect {
        let height = Self::natural_height();
        Rect::new(
            window_width - GROUP_MARGIN - PALETTE_WIDTH,
            ((window_height - height) / 2.0).max(PALETTE_TOP),
            PALETTE_WIDTH,
            height,
        )
    }

    pub fn aim(&mut self, open: bool, origin: Rect, goal: Rect, resized: bool) {
        if open && !self.is_open() && self.show.value() < 0.02 {
            self.jump(origin);
        }
        let to = if open { goal } else { origin };
        if resized && open && !self.is_moving() {
            self.jump(to);
        }
        self.x.aim(to.x);
        self.y.aim(to.y);
        self.width.aim(to.width);
        self.height.aim(to.height);
        let share = if open { 1.0 } else { 0.0 };
        self.show.aim(share);
        self.content.aim(share);
    }

    fn jump(&mut self, to: Rect) {
        self.x.jump(to.x);
        self.y.jump(to.y);
        self.width.jump(to.width);
        self.height.jump(to.height);
    }

    fn is_moving(&self) -> bool {
        self.x.is_moving() || self.y.is_moving() || self.height.is_moving()
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let travelling = [
            &mut self.x,
            &mut self.y,
            &mut self.width,
            &mut self.height,
            &mut self.content,
        ];
        let mut moving = advance_all(travelling, beat);
        moving |= self.show.advance(beat.for_fading());
        moving
    }

    pub fn is_visible(&self) -> bool {
        self.show.value() >= GONE
    }

    pub fn is_open(&self) -> bool {
        self.show.target() > 0.5
    }

    pub fn opacity(&self) -> f32 {
        unit(self.show.value() * 2.2)
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(
            self.x.value(),
            self.y.value(),
            self.width.value().max(0.0),
            self.height.value().max(0.0),
        )
    }

    pub fn share_of(&self, index: usize) -> f32 {
        stagger(self.content.value(), index, KIT_STAGGER)
    }
}

#[derive(Debug)]
pub struct Chrome {
    pub side: Spring,
    pub narrow: Spring,
    pub hidden: Spring,
    pub empty: Spring,
    pub dark: Spring,
    pub paper: Spring,
    pub tabs: TabStrip,
    pub row: Row,
    pub foot: Spring,
    pub kit: Kit,
    pub pen: Spring,
    pub halo: Spring,
    pub menu: Spring,
    pub stage: Spring,
    pub black: Spring,
    pub slide: Spring,
    pub quick: Spring,
    pub card: Spring,
    pub notice: Spring,
    pub arrival: Spring,
    pub aside: Spring,
}

impl Default for Chrome {
    fn default() -> Self {
        Self {
            side: Spring::with_tolerance(0.0, 0.4, 0.2),
            narrow: Spring::share(0.0, 0.42),
            hidden: Spring::share(0.0, 0.42),
            empty: Spring::share(1.0, 0.42),
            dark: Spring::share(0.0, 0.3),
            paper: Spring::share(0.0, 0.3),
            tabs: TabStrip::default(),
            row: Row::default(),
            foot: Spring::share(0.0, 0.4),
            kit: Kit::default(),
            pen: Spring::share(0.0, 0.42),
            halo: Spring::share(0.0, 0.32),
            menu: Spring::share(0.0, 0.27),
            stage: Spring::share(0.0, 0.4),
            black: Spring::share(0.0, 0.3),
            slide: Spring::share(1.0, 0.26),
            quick: Spring::share(0.0, 0.26),
            card: Spring::share(0.0, 0.26),
            notice: Spring::share(0.0, 0.7),
            arrival: Spring::share(1.0, 0.3),
            aside: Spring::share(0.0, 0.3),
        }
    }
}

impl Chrome {
    pub fn advance(&mut self, beat: Beat) -> bool {
        let travelling = [
            &mut self.side,
            &mut self.narrow,
            &mut self.hidden,
            &mut self.empty,
            &mut self.pen,
            &mut self.halo,
            &mut self.aside,
        ];
        let fading = [
            &mut self.dark,
            &mut self.paper,
            &mut self.foot,
            &mut self.menu,
            &mut self.stage,
            &mut self.black,
            &mut self.slide,
            &mut self.quick,
            &mut self.card,
            &mut self.notice,
            &mut self.arrival,
        ];
        let mut moving = advance_all(travelling, beat);
        moving |= advance_all(fading, beat.for_fading());
        moving |= self.tabs.advance(beat);
        moving |= self.row.advance(beat);
        moving |= self.kit.advance(beat);
        moving
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopGroups {
    pub left: Rect,
    pub right: Rect,
    pub radius: f32,
    pub middle: f32,
    pub right_padding: f32,
    pub merged: bool,
}

pub fn top_groups(
    window_width: f32,
    side: f32,
    narrow: f32,
    tabs_width: f32,
    row_width: f32,
) -> TopGroups {
    let free_left = GROUP_PADDING + BUTTON + 4.0 + tabs_width + 7.0;
    let free_right = row_width + GROUP_PADDING * 2.0;
    let right_padding = mix(GROUP_PADDING, BAR_PADDING, narrow);
    let seam = window_width - row_width - BAR_PADDING * 2.0;
    let height = mix(GROUP_HEIGHT, BAR_HEIGHT, narrow);
    let top = mix(GROUP_MARGIN, 0.0, narrow);
    let radius = mix(GROUP_HEIGHT / 2.0, 0.0, narrow);
    let left = Rect::new(
        mix(side + GROUP_MARGIN, 0.0, narrow),
        top,
        mix(free_left, seam, narrow),
        height,
    );
    let right_edge = window_width - mix(GROUP_MARGIN, 0.0, narrow);
    let right_width = mix(free_right, window_width - seam, narrow);
    let right = Rect::new(right_edge - right_width, top, right_width, height);
    TopGroups {
        left,
        right,
        radius,
        middle: top + height / 2.0,
        right_padding,
        merged: narrow >= 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Beat = Beat {
        seconds: 1.0 / 120.0,
        instant: false,
    };

    fn read() -> Vec<Piece> {
        [Slot::Search, Slot::Pen, Slot::More]
            .map(|slot| Piece::Slot(slot, BUTTON))
            .to_vec()
    }

    fn search() -> Vec<Piece> {
        vec![
            Piece::Slot(Slot::Search, BUTTON),
            Piece::Slot(Slot::Field, FIELD_WIDTH),
            Piece::Slot(Slot::Hits, NARROWEST_HITS),
            Piece::Slot(Slot::Previous, BUTTON),
            Piece::Slot(Slot::Next, BUTTON),
            Piece::Slot(Slot::CloseSearch, BUTTON),
        ]
    }

    fn left_of(row: &Row, slot: Slot) -> Option<f32> {
        row.placed()
            .into_iter()
            .find(|placed| placed.slot == slot)
            .map(|placed| row.width() - placed.from_right)
    }

    #[test]
    fn rows_have_the_widths_of_the_design() {
        assert_eq!(Row::natural_width(&read()) + 12.0, 118.0);
        assert_eq!(Row::natural_width(&search()) + 12.0, 388.0);
        assert_eq!(Kit::natural_height(), 391.0);
    }

    #[test]
    fn the_magnifier_travels_with_the_edge_of_the_group() {
        let mut row = Row::default();
        row.show(&read());
        row.show(&search());
        for _ in 0..200 {
            row.advance(FRAME);
            let left = left_of(&row, Slot::Search).unwrap_or(f32::NAN);
            assert!(left.abs() < 0.2, "{left}");
        }
        assert_eq!(row.placed().len(), 6);
    }

    #[test]
    fn an_interrupted_row_turns_around_without_a_jump() {
        let mut row = Row::default();
        row.show(&read());
        row.show(&search());
        for _ in 0..12 {
            row.advance(FRAME);
        }
        let before = (row.width(), row.placed());
        row.show(&read());
        assert_eq!(row.width(), before.0);
        for (old, new) in before.1.iter().zip(row.placed()) {
            assert!((old.from_right - new.from_right).abs() < 1e-3);
            assert!((old.share - new.share).abs() < 0.2);
        }
        for _ in 0..200 {
            row.advance(FRAME);
        }
        let left: Vec<_> = row.placed().iter().map(|placed| placed.slot).collect();
        assert_eq!(left, [Slot::Search, Slot::Pen, Slot::More]);
    }

    fn labels(widths: &[f32]) -> Vec<TabLabel> {
        widths
            .iter()
            .enumerate()
            .map(|(index, natural)| TabLabel {
                id: TabId(index as u64),
                title: SharedString::from("Title"),
                natural: *natural,
            })
            .collect()
    }

    #[test]
    fn long_tabs_give_way_first() {
        assert_eq!(equal_share(&[60.0, 200.0, 220.0], 300.0), 120.0);
        assert!(equal_share(&[60.0, 70.0], 300.0).is_infinite());
    }

    #[test]
    fn the_highlight_glides_to_the_chosen_tab() {
        let mut strip = TabStrip::default();
        let labels = labels(&[100.0, 150.0]);
        strip.show(&labels, Some(TabId(0)), 600.0, false);
        assert_eq!(strip.slab(), 0.0..100.0);
        strip.show(&labels, Some(TabId(1)), 600.0, false);
        strip.advance(FRAME);
        assert!(strip.slab().start > 0.0 && strip.slab().start < 102.0);
        for _ in 0..200 {
            strip.advance(FRAME);
        }
        assert_eq!(strip.slab(), 102.0..252.0);
        assert_eq!(strip.width(), 252.0);
    }

    #[test]
    fn a_closed_tab_shrinks_away() {
        let mut strip = TabStrip::default();
        let labels = labels(&[100.0, 150.0]);
        strip.show(&labels, Some(TabId(1)), 600.0, false);
        strip.show(&labels[1..], Some(TabId(1)), 600.0, false);
        assert_eq!(strip.placed().len(), 2);
        assert_eq!(strip.width(), 252.0);
        for _ in 0..200 {
            strip.advance(FRAME);
        }
        assert_eq!(strip.placed().len(), 1);
        assert_eq!((strip.width(), strip.slab()), (150.0, 0.0..150.0));
    }

    fn x_of(strip: &TabStrip, id: u64) -> f32 {
        let placed = strip.placed();
        let tab = placed.iter().find(|tab| tab.label.id == TabId(id));
        tab.map_or(f32::NAN, |tab| tab.x)
    }

    #[test]
    fn tabs_glide_into_a_new_order() {
        let mut strip = TabStrip::default();
        let labels = labels(&[100.0, 150.0, 80.0]);
        strip.show(&labels, Some(TabId(0)), 600.0, false);
        let order = [1, 2, 0].map(|index: usize| labels[index].clone());
        strip.show(&order, Some(TabId(0)), 600.0, false);
        assert_eq!((x_of(&strip, 0), x_of(&strip, 1)), (0.0, 102.0));
        let mut last = x_of(&strip, 1);
        for _ in 0..200 {
            strip.advance(FRAME);
            let now = x_of(&strip, 1);
            assert!((now - last).abs() < 12.0);
            last = now;
        }
        assert_eq!((x_of(&strip, 1), x_of(&strip, 2)), (0.0, 152.0));
        assert_eq!((x_of(&strip, 0), strip.slab()), (234.0, 234.0..334.0));
    }

    #[test]
    fn a_held_tab_follows_the_hand_and_falls_into_place() {
        let mut strip = TabStrip::default();
        let labels = labels(&[100.0, 100.0, 100.0]);
        strip.show(&labels, Some(TabId(0)), 600.0, false);
        strip.hold(TabId(0), 0.0);
        strip.hold(TabId(0), 60.0);
        assert_eq!(strip.order_at(TabId(0), 40.0), Some(0));
        assert_eq!(strip.order_at(TabId(0), 60.0), Some(1));
        assert_eq!(strip.order_at(TabId(0), 160.0), Some(2));
        let order = [1, 0, 2].map(|index: usize| labels[index].clone());
        strip.show(&order, Some(TabId(0)), 600.0, false);
        assert_eq!((x_of(&strip, 0), strip.slab().start), (60.0, 60.0));
        strip.let_go();
        strip.show(&order, Some(TabId(0)), 600.0, false);
        for _ in 0..200 {
            assert!((x_of(&strip, 0) - strip.slab().start).abs() < 0.2);
            strip.advance(FRAME);
        }
        assert_eq!((x_of(&strip, 0), x_of(&strip, 1)), (102.0, 0.0));
    }

    #[test]
    fn many_tabs_scroll_to_the_current_one() {
        let mut strip = TabStrip::default();
        let labels = labels(&[200.0; 10]);
        strip.show(&labels, Some(TabId(9)), 300.0, false);
        for _ in 0..300 {
            strip.advance(FRAME);
        }
        assert_eq!(strip.width(), 300.0);
        assert!((strip.slab().end - 300.0).abs() < 0.5);
        assert_eq!(strip.overflow(), (1.0, 0.0));
    }

    #[test]
    fn groups_meet_without_a_gap_when_they_become_a_bar() {
        let groups = top_groups(760.0, 0.0, 1.0, 300.0, 380.0);
        assert_eq!(groups.left.right(), groups.right.x);
        assert_eq!(groups.right.right(), 760.0);
        assert_eq!(groups.left, Rect::new(0.0, 0.0, 360.0, 54.0));
        let apart = top_groups(1280.0, 0.0, 0.0, 325.0, 106.0);
        assert_eq!(apart.left, Rect::new(14.0, 14.0, 376.0, 46.0));
        assert_eq!(apart.right, Rect::new(1148.0, 14.0, 118.0, 46.0));
    }

    #[test]
    fn the_palette_starts_at_the_pen_and_returns_there() {
        let mut kit = Kit::default();
        let origin = Rect::new(1190.0, 20.0, 34.0, 34.0);
        let goal = Kit::goal(1280.0, 800.0);
        kit.aim(true, origin, goal, false);
        assert_eq!(kit.bounds(), origin);
        for _ in 0..300 {
            kit.advance(FRAME);
        }
        assert_eq!(kit.bounds(), Rect::new(1218.0, 204.5, 48.0, 391.0));
        kit.aim(false, origin, goal, false);
        for _ in 0..300 {
            kit.advance(FRAME);
        }
        assert!(!kit.is_visible());
        assert_eq!(kit.bounds(), origin);
    }
}
