use super::{Attempt, News, Stage, finish, reason_of};
use crate::actions::{Escape, FocusNext, FocusPrevious};
use crate::app::{Recto, TabId};
use crate::controls::Control;
use crate::field::{Field, FieldEvent, Kind};
use crate::glass::Pane;
use crate::lettering::Face;
use crate::motion::{Beat, Spring, advance_all, mix};
use crate::printing::PrintControl;
use crate::printing::choices::{Choices, MOST_PERCENT, ORIENTATIONS, Obstacle, PageChoice, Search};
use crate::printing::habits::Habits;
use crate::printing::pictures::{Pictures, Preview};
use crate::printing::sheets::{Plan, Sheets};
use crate::scroller::Scroller;
use futures_channel::mpsc::UnboundedSender;
use gpui::{
    Context, Div, Entity, FocusHandle, Focusable, KeyDownEvent, SharedString, Stateful,
    Subscription, Task, Window, prelude::*,
};
use recto_i18n::Texts;
use recto_print::{Control as Reins, Failure, Hint, Job, Orientation, Printer, RangeError};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub(super) const SHEET_ROOM: (f32, f32) = (188.0, 262.0);
const ERRORS_AFTER: Duration = Duration::from_millis(800);
const CONNECTS_WITHIN: Duration = Duration::from_millis(600);
const APPEARS_IN: f32 = 0.28;
const LIST_RESPONSE: f32 = 0.34;
const UNFOLDS_IN: f32 = 0.3;
const KNOB_RESPONSE: f32 = 0.22;
const SEGMENT_RESPONSE: f32 = 0.26;
const UNKNOWN: f32 = 0.4;
const NOTCH: f32 = 1.0;
const PUSH: f32 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum List {
    Printers,
    Papers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Row {
    Printer,
    Note,
    Copies,
    Pages,
    Range,
    RangeNote,
    FirstRule,
    Paper,
    Orientation,
    Fit,
    Scale,
    SecondRule,
    DoubleSided,
    Grayscale,
}

impl Row {
    pub const ALL: [Self; 14] = [
        Self::Printer,
        Self::Note,
        Self::Copies,
        Self::Pages,
        Self::Range,
        Self::RangeNote,
        Self::FirstRule,
        Self::Paper,
        Self::Orientation,
        Self::Fit,
        Self::Scale,
        Self::SecondRule,
        Self::DoubleSided,
        Self::Grayscale,
    ];

    fn of(control: PrintControl) -> Option<Self> {
        Some(match control {
            PrintControl::Printers => Self::Printer,
            PrintControl::Papers => Self::Paper,
            PrintControl::Pages(_) => Self::Pages,
            PrintControl::Orientation(_) => Self::Orientation,
            PrintControl::FitToPaper => Self::Fit,
            PrintControl::DoubleSided => Self::DoubleSided,
            PrintControl::Grayscale => Self::Grayscale,
            _ => return None,
        })
    }
}

pub(super) struct Knobs {
    pub pages: Spring,
    pub orientation: Spring,
    pub fit: Spring,
    pub double_sided: Spring,
    pub grayscale: Spring,
}

pub(super) struct Card {
    pub number: u64,
    pub tab: TabId,
    pub is_open: bool,
    pub is_leaving: bool,
    pub share: Spring,
    pub focus: FocusHandle,
    pub choices: Choices,
    pub hints: Vec<Hint>,
    pub copies: Entity<Field>,
    pub percent: Entity<Field>,
    pub range: Entity<Field>,
    pub list: List,
    pub is_listing: bool,
    pub reveals: Option<usize>,
    pub turn: Spring,
    pub scroller: Scroller,
    pub list_scroller: Scroller,
    pub presence: [Spring; Row::ALL.len()],
    pub knobs: Knobs,
    pub arrivals: HashMap<String, Spring>,
    pub searching: Spring,
    pub known: Spring,
    pub sheets: Sheets,
    pub pictures: Option<Pictures>,
    pub inked: Spring,
    pub pane: Rc<RefCell<Pane>>,
    pub sheet_height: f32,
    pub begins_with_preview: bool,
    pub shown_pages: HashMap<usize, Spring>,
    control: Reins,
    news: UnboundedSender<News>,
    before: Option<FocusHandle>,
    trouble: Option<SharedString>,
    connecting: Option<(String, Instant)>,
    shows_range_error: bool,
    checking: Option<Task<()>>,
    waiting: Option<Task<()>>,
    pushed: f32,
    _listening: [Subscription; 3],
}

impl Drop for Card {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

#[derive(Clone)]
enum Stop {
    Control(PrintControl),
    Field(Entity<Field>),
}

impl Card {
    pub fn presence_of(&self, row: Row) -> f32 {
        self.presence[row as usize].value()
    }

    pub fn offers(&self, row: Row) -> bool {
        let depends = matches!(row, Row::Paper | Row::DoubleSided | Row::Grayscale);
        self.presence[row as usize].target() > 0.5
            && !(depends && self.choices.is_printer_unknown())
    }

    pub fn strength_of(&self, row: Row) -> f32 {
        let depends = matches!(row, Row::Paper | Row::DoubleSided | Row::Grayscale);
        if depends {
            mix(UNKNOWN, 1.0, self.known.value())
        } else {
            1.0
        }
    }

    pub fn range_note(&self, texts: Texts) -> Option<SharedString> {
        match self.choices.range_error()? {
            RangeError::BeyondEnd { page_count } => {
                Some(texts.print_range_beyond(page_count).into())
            }
            RangeError::Empty | RangeError::Unreadable => Some(texts.print_range_invalid().into()),
        }
    }

    pub fn note(&self, texts: Texts, now: Instant) -> Option<SharedString> {
        let connects_long = self
            .connecting
            .as_ref()
            .is_some_and(|(_, since)| now.saturating_duration_since(*since) >= CONNECTS_WITHIN);
        match (&self.trouble, self.choices.obstacle()) {
            (Some(trouble), _) => Some(trouble.clone()),
            (None, Some(Obstacle::Paused)) => Some(texts.print_printer_paused().into()),
            (None, Some(Obstacle::RefusesJobs)) => Some(texts.print_problem_refuses().into()),
            (None, None) => connects_long.then(|| texts.print_connecting().into()),
        }
    }

    pub fn is_connecting(&self) -> bool {
        self.connecting.is_some()
    }

    pub fn is_searching(&self) -> bool {
        self.choices.search != Search::Finished
    }

    fn wants(&self, row: Row, texts: Texts, now: Instant) -> bool {
        let choices = &self.choices;
        let has_range = choices.wishes().page_choice == PageChoice::Range;
        let (double_sided, grayscale) = (
            choices.can_print_double_sided(),
            choices.can_choose_grayscale(),
        );
        match row {
            Row::Printer
            | Row::Copies
            | Row::Pages
            | Row::FirstRule
            | Row::Orientation
            | Row::Fit => true,
            Row::Note => self.note(texts, now).is_some(),
            Row::Range => has_range,
            Row::RangeNote => {
                has_range && self.shows_range_error && choices.range_error().is_some()
            }
            Row::Paper => !choices.papers().is_empty(),
            Row::Scale => !choices.wishes().fits,
            Row::SecondRule => double_sided || grayscale,
            Row::DoubleSided => double_sided,
            Row::Grayscale => grayscale,
        }
    }

    fn aim(&mut self, texts: Texts, now: Instant) {
        for row in Row::ALL {
            let share = if self.wants(row, texts, now) {
                1.0
            } else {
                0.0
            };
            self.presence[row as usize].aim(share);
        }
        let share = |on: bool| if on { 1.0 } else { 0.0 };
        let wishes = self.choices.wishes();
        self.knobs.pages.aim(wishes.page_choice as usize as f32);
        self.knobs
            .orientation
            .aim(position_of(wishes.orientation) as f32);
        self.knobs.fit.aim(share(wishes.fits));
        self.knobs
            .double_sided
            .aim(share(self.choices.is_double_sided()));
        self.knobs.grayscale.aim(share(self.choices.is_grayscale()));
        self.inked.aim(share(!self.choices.prints_without_color()));
        self.turn.aim(share(self.is_listing));
        self.searching.aim(share(self.is_searching()));
        self.known.aim(share(!self.choices.is_printer_unknown()));
        let is_shown = self.is_open;
        for printer in self.choices.printers() {
            self.arrivals
                .entry(printer.id.clone())
                .or_insert_with(|| Spring::share(share(!is_shown), UNFOLDS_IN))
                .aim(1.0);
        }
        for page in self.pictures.iter().flat_map(Pictures::pages) {
            self.shown_pages
                .entry(page)
                .or_insert_with(|| Spring::share(share(!is_shown), UNFOLDS_IN))
                .aim(1.0);
        }
    }

    fn arrange_sheets(&mut self) {
        let pages = self.choices.shown_pages();
        let settings = self.choices.layout();
        let job = &self.choices.job;
        let view = |page: usize| settings.view_of(job, page);
        let plan = Plan {
            pages: &pages,
            is_double_sided: settings.double_sided,
            room: (SHEET_ROOM.0, self.sheet_height),
            view: &view,
        };
        self.sheets.arrange(&plan);
        let wanted = self.sheets.wanted_pages(&plan);
        if let Some(pictures) = &mut self.pictures {
            pictures.ask_for(&wanted);
        }
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        let Knobs {
            pages,
            orientation,
            fit,
            double_sided,
            grayscale,
        } = &mut self.knobs;
        self.presence
            .iter_mut()
            .chain([pages, orientation, fit, double_sided, grayscale])
            .chain([&mut self.turn])
    }

    fn fades(&mut self) -> impl Iterator<Item = &mut Spring> {
        let Self {
            share,
            inked,
            searching,
            known,
            arrivals,
            shown_pages,
            ..
        } = self;
        [share, inked, searching, known]
            .into_iter()
            .chain(arrivals.values_mut())
            .chain(shown_pages.values_mut())
    }

    fn arrive(&mut self) {
        for spring in self.springs() {
            spring.jump(spring.target());
        }
        self.inked.jump(self.inked.target());
        self.searching.jump(self.searching.target());
        self.known.jump(self.known.target());
    }

    fn advance(&mut self, beat: Beat, now: Instant) -> bool {
        let mut moving = advance_all(self.springs(), beat);
        moving |= advance_all(self.fades(), beat.for_fading());
        moving |= self.sheets.advance(beat);
        moving |= self.scroller.advance(beat, now);
        moving | self.list_scroller.advance(beat, now)
    }

    fn stops(&self) -> Vec<Stop> {
        use PrintControl as At;
        let button = |control| Some(Stop::Control(control));
        if self.is_listing {
            let count = match self.list {
                List::Printers => self.choices.printers().len(),
                List::Papers => self.choices.papers().len(),
            };
            let rows = (0..count).map(|index| Stop::Control(At::Listed(index)));
            return button(At::Back).into_iter().chain(rows).collect();
        }
        let wishes = self.choices.wishes();
        let (sheet, count) = self.sheets.position();
        [
            button(At::Printers),
            Some(Stop::Field(self.copies.clone())),
            button(At::Pages(wishes.page_choice as usize)),
            self.offers(Row::Range)
                .then(|| Stop::Field(self.range.clone())),
            button(At::Papers).filter(|_| self.offers(Row::Paper)),
            button(At::Orientation(position_of(wishes.orientation))),
            button(At::FitToPaper),
            self.offers(Row::Scale)
                .then(|| Stop::Field(self.percent.clone())),
            button(At::DoubleSided).filter(|_| self.offers(Row::DoubleSided)),
            button(At::Grayscale).filter(|_| self.offers(Row::Grayscale)),
            button(At::PreviousSheet).filter(|_| sheet > 0),
            button(At::NextSheet).filter(|_| sheet + 1 < count),
            button(At::Cancel),
            button(At::Start).filter(|_| self.choices.order().is_some()),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

pub(super) fn position_of(orientation: Orientation) -> usize {
    ORIENTATIONS
        .iter()
        .position(|known| *known == orientation)
        .unwrap_or(0)
}

fn number_in(field: &Entity<Field>, cx: &Context<Recto>) -> Option<u32> {
    let text = field.read(cx).text();
    (!text.is_empty()).then(|| text.parse().unwrap_or(u32::MAX))
}

impl Recto {
    pub fn is_choosing_print(&self) -> bool {
        self.printing.card.as_ref().is_some_and(|card| card.is_open)
    }

    pub fn print_choices(&self) -> Option<&Choices> {
        let card = self.printing.card.as_ref()?;
        card.is_open.then_some(&card.choices)
    }

    pub fn previewed_sheet(&self) -> Option<(usize, usize)> {
        let card = self.printing.card.as_ref()?;
        card.is_open.then(|| card.sheets.position())
    }

    pub fn has_print_preview(&self) -> bool {
        self.printing
            .card
            .as_ref()
            .and_then(|card| card.pictures.as_ref())
            .is_some_and(|pictures| pictures.pages().next().is_some())
    }

    pub(in crate::app) fn focus_own_print_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(card) = self.printing.card.as_ref().filter(|card| card.is_open) {
            card.focus.focus(window, cx);
        }
    }

    pub(super) fn prepare_card(
        &mut self,
        number: u64,
        job: Job,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut run) = self.printing.run.take() else {
            return;
        };
        run.stage = Stage::Over;
        let last = self.printing.last.as_ref();
        let wishes = last
            .and_then(|last| last.wishes.clone())
            .unwrap_or_default();
        let copies = cx.new(|cx| {
            Field::new(Kind::Number, cx)
                .with_face(Face::NUMBER)
                .centered()
        });
        let percent = cx.new(|cx| {
            Field::new(Kind::Number, cx)
                .with_face(Face::NUMBER)
                .centered()
        });
        let range = cx.new(|cx| Field::new(Kind::Plain, cx));
        let texts = self.texts;
        copies.update(cx, |field, cx| {
            field.describe(texts.print_copies(), "");
            field.set_text(&wishes.copies.to_string(), cx);
        });
        percent.update(cx, |field, cx| {
            field.describe(texts.print_scale(), "");
            field.set_text(&wishes.percent.to_string(), cx);
        });
        range.update(cx, |field, cx| {
            field.describe(texts.print_range(), texts.print_range_example());
            field.set_text(&wishes.range, cx);
        });
        let listening = [
            cx.subscribe_in(&copies, window, Self::copies_changed),
            cx.subscribe_in(&percent, window, Self::percent_changed),
            cx.subscribe_in(&range, window, Self::range_changed),
        ];
        let hints = job.hints();
        let mut sheets = Sheets::default();
        if wishes.page_choice == PageChoice::All {
            sheets.start_at(job.current_page);
        }
        let share = |value: f32, response: f32| Spring::share(value, response);
        let mut card = Card {
            number,
            tab: run.tab,
            is_open: false,
            is_leaving: false,
            share: share(0.0, APPEARS_IN),
            focus: cx.focus_handle(),
            choices: Choices::new(job, wishes),
            hints,
            copies,
            percent,
            range,
            list: List::Printers,
            is_listing: false,
            reveals: None,
            turn: share(0.0, LIST_RESPONSE),
            scroller: Scroller::default(),
            list_scroller: Scroller::default(),
            presence: Row::ALL.map(|_| share(0.0, UNFOLDS_IN)),
            knobs: Knobs {
                pages: share(0.0, SEGMENT_RESPONSE),
                orientation: share(0.0, SEGMENT_RESPONSE),
                fit: share(0.0, KNOB_RESPONSE),
                double_sided: share(0.0, KNOB_RESPONSE),
                grayscale: share(0.0, KNOB_RESPONSE),
            },
            arrivals: HashMap::new(),
            searching: share(1.0, UNFOLDS_IN),
            known: share(1.0, UNFOLDS_IN),
            sheets,
            pictures: None,
            inked: share(1.0, UNFOLDS_IN),
            pane: Rc::default(),
            sheet_height: SHEET_ROOM.1,
            begins_with_preview: true,
            shown_pages: HashMap::new(),
            control: run.control.clone(),
            news: run.news.clone(),
            before: None,
            trouble: None,
            connecting: None,
            shows_range_error: false,
            checking: None,
            waiting: None,
            pushed: 0.0,
            _listening: listening,
        };
        card.aim(texts, cx.background_executor().now());
        card.arrive();
        self.printing.card = Some(Box::new(card));
        self.printing.waiting = Some(cx.spawn_in(window, async move |app, cx| {
            cx.background_executor()
                .timer(super::PRINTERS_ARE_LISTED_WITHIN)
                .await;
            let _ = app.update_in(cx, |app, window, cx| {
                app.open_print_card(number, window, cx)
            });
        }));
    }

    fn open_print_card(&mut self, number: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_presenting() || self.is_asking() || self.is_signing() {
            self.dismiss_card(cx);
            return;
        }
        let before = window.focused(cx);
        let now = cx.background_executor().now();
        let texts = self.texts;
        let Some(card) = self
            .card_of(number)
            .filter(|card| !card.is_open && !card.is_leaving)
        else {
            return;
        };
        card.before = before;
        card.aim(texts, now);
        card.arrive();
        card.is_open = true;
        card.share.aim(1.0);
        let news = card.news.clone();
        let longest_edge = SHEET_ROOM.1 * window.scale_factor();
        let deliver = move |page, picture| {
            let _ = news.unbounded_send(News::Picture(page, picture));
        };
        let job = card.choices.job.clone();
        card.pictures = Some(Pictures::start(job, longest_edge, deliver));
        let focus = card.focus.clone();
        focus.focus(window, cx);
        self.close_menu(cx);
        self.close_link(cx);
        self.close_message(cx);
        self.connect_chosen_printer(cx);
        cx.notify();
    }

    pub(super) fn dismiss_card(&mut self, cx: &mut Context<Self>) {
        if let Some(card) = &mut self.printing.card {
            card.is_open = false;
            card.is_leaving = true;
            card.share.aim(0.0);
            card.control.cancel();
            cx.notify();
        }
    }

    fn close_print_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self
            .printing
            .card
            .as_mut()
            .and_then(|card| card.before.take());
        self.dismiss_card(cx);
        match before {
            Some(before) => before.focus(window, cx),
            None => self.focus.focus(window, cx),
        }
    }

    pub(super) fn receive_installed(
        &mut self,
        number: u64,
        result: Result<Vec<Printer>, Failure>,
        habits: Habits,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let texts = self.texts;
        let Some(card) = self.card_of(number) else {
            return;
        };
        let printers = result.unwrap_or_else(|failure| {
            card.trouble = Some(reason_of(&failure, texts));
            Vec::new()
        });
        card.choices.receive_installed(printers, habits);
        self.lower_copies(cx);
        self.open_print_card(number, window, cx);
    }

    pub(super) fn receive_nearby(
        &mut self,
        number: u64,
        printers: Vec<Printer>,
        cx: &mut Context<Self>,
    ) {
        if let Some(card) = self.card_of(number) {
            card.choices.receive_nearby(printers);
            self.lower_copies(cx);
            self.connect_chosen_printer(cx);
        }
    }

    fn connect_chosen_printer(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let (Some(card), Some(office)) = (&mut self.printing.card, self.printing.office.clone())
        else {
            return;
        };
        let Some(printer) = card.choices.printer().cloned() else {
            return;
        };
        let is_known = card
            .connecting
            .as_ref()
            .is_some_and(|(id, _)| *id == printer.id);
        if printer.is_connected() {
            card.connecting = None;
            return;
        }
        if is_known || !card.is_open {
            return;
        }
        card.connecting = Some((printer.id.clone(), now));
        card.waiting = Some(cx.spawn(async move |app, cx| {
            cx.background_executor().timer(CONNECTS_WITHIN).await;
            let _ = app.update(cx, |_, cx| cx.notify());
        }));
        let (news, control) = (card.news.clone(), card.control.clone());
        self.work_apart(cx, move || {
            let result = office.connect(&printer, &control);
            let _ = news.unbounded_send(News::Connected(printer.id, result));
        });
    }

    pub(super) fn receive_connected(
        &mut self,
        number: u64,
        id: &str,
        result: Result<Option<Printer>, Failure>,
        cx: &mut Context<Self>,
    ) {
        let texts = self.texts;
        let Some(card) = self.card_of(number) else {
            return;
        };
        card.connecting.take_if(|(known, _)| known == id);
        let is_chosen = card
            .choices
            .printer()
            .is_some_and(|printer| printer.id == id);
        match result {
            Ok(Some(printer)) => card.choices.receive_connected(id, printer),
            Err(failure) if is_chosen => card.trouble = Some(reason_of(&failure, texts)),
            Ok(None) | Err(_) => {}
        }
        self.lower_copies(cx);
        cx.notify();
    }

    pub(super) fn receive_preview(&mut self, number: u64, page: usize, preview: Option<Preview>) {
        let unneeded = match self.card_of(number).and_then(|card| card.pictures.as_mut()) {
            Some(pictures) => pictures.receive(page, preview),
            None => return,
        };
        self.unneeded.extend(unneeded);
    }

    pub(in crate::app) fn settle_printing(
        &mut self,
        beat: Beat,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let now = cx.background_executor().now();
        let mut moving = self.settle_strip(beat, window, now);
        let texts = self.texts;
        let Some(card) = &mut self.printing.card else {
            return moving;
        };
        if card.is_open {
            card.aim(texts, now);
            card.arrange_sheets();
        }
        moving |= card.advance(beat, now);
        if card.is_leaving && !card.share.is_moving() {
            self.remove_card();
            moving = true;
        }
        moving
    }

    pub(super) fn remove_card(&mut self) {
        if let Some(mut card) = self.printing.card.take()
            && let Some(pictures) = &mut card.pictures
        {
            self.unneeded.extend(pictures.take_all());
        }
    }

    fn copies_changed(
        &mut self,
        field: &Entity<Field>,
        event: &FieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.leaves_field(*event, window, cx) {
            return;
        }
        let Some(copies) = number_in(field, cx) else {
            return;
        };
        let Some(card) = &mut self.printing.card else {
            return;
        };
        card.choices.set_copies(copies);
        if copies > card.choices.copies() {
            self.write_numbers(cx);
        }
        cx.notify();
    }

    fn percent_changed(
        &mut self,
        field: &Entity<Field>,
        event: &FieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.leaves_field(*event, window, cx) {
            return;
        }
        let Some(percent) = number_in(field, cx) else {
            return;
        };
        let Some(card) = &mut self.printing.card else {
            return;
        };
        card.choices.set_percent(percent);
        if percent > MOST_PERCENT {
            self.write_numbers(cx);
        }
        cx.notify();
    }

    fn range_changed(
        &mut self,
        field: &Entity<Field>,
        event: &FieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.leaves_field(*event, window, cx) {
            return;
        }
        let range = field.read(cx).text().to_owned();
        let Some(card) = &mut self.printing.card else {
            return;
        };
        card.choices.set_range(&range);
        let is_wrong = card.choices.range_error().is_some() && !range.trim().is_empty();
        card.shows_range_error &= is_wrong;
        card.checking = (is_wrong && !card.shows_range_error).then(|| {
            cx.spawn(async move |app, cx| {
                cx.background_executor().timer(ERRORS_AFTER).await;
                let _ = app.update(cx, |app, cx| {
                    if let Some(card) = &mut app.printing.card {
                        card.shows_range_error = true;
                        cx.notify();
                    }
                });
            })
        });
        cx.notify();
    }

    fn leaves_field(
        &mut self,
        event: FieldEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match event {
            FieldEvent::Changed => return false,
            FieldEvent::Submitted { .. } => self.start_printing(window, cx),
            FieldEvent::Left => self.close_print_card(window, cx),
        }
        true
    }

    fn lower_copies(&self, cx: &mut Context<Self>) {
        let Some(card) = &self.printing.card else {
            return;
        };
        let copies = card.choices.copies();
        if number_in(&card.copies, cx).is_some_and(|written| written > copies) {
            let text = copies.to_string();
            card.copies
                .update(cx, |field, cx| field.correct_text(&text, cx));
        }
    }

    fn write_numbers(&self, cx: &mut Context<Self>) -> bool {
        let Some(card) = &self.printing.card else {
            return false;
        };
        let wishes = card.choices.wishes();
        let numbers = [
            (&card.copies, card.choices.copies(), true),
            (&card.percent, wishes.percent, !wishes.fits),
        ];
        let mut has_corrected = false;
        for (field, number, counts) in numbers {
            if number_in(field, cx) != Some(number) {
                let text = number.to_string();
                field.update(cx, |field, cx| field.correct_text(&text, cx));
                has_corrected |= counts;
            }
        }
        has_corrected
    }

    pub(super) fn press_on_card(
        &mut self,
        control: PrintControl,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = self.printing.card.as_mut().filter(|card| card.is_open) else {
            return;
        };
        let choices = &mut card.choices;
        match control {
            PrintControl::Printers => self.show_list(List::Printers, window, cx),
            PrintControl::Papers => self.show_list(List::Papers, window, cx),
            PrintControl::Back => self.leave_list(window, cx),
            PrintControl::Listed(index) => {
                if card.list == List::Papers {
                    let (order, _) = choices.papers_by_use();
                    if let Some(paper) = order.get(index) {
                        choices.choose_paper(*paper);
                    }
                } else {
                    choices.choose_printer(index);
                    card.trouble = None;
                    self.connect_chosen_printer(cx);
                }
                self.leave_list(window, cx);
            }
            PrintControl::FewerCopies => choices.set_copies(choices.copies().saturating_sub(1)),
            PrintControl::MoreCopies => choices.set_copies(choices.copies() + 1),
            PrintControl::Pages(index) => {
                let choice = PageChoice::ALL[index.min(2)];
                choices.choose_pages(choice);
                if choice == PageChoice::Range {
                    let range = card.range.clone();
                    range.focus_handle(cx).focus(window, cx);
                    range.update(cx, Field::select_all);
                }
            }
            PrintControl::Orientation(index) => {
                choices.set_orientation(ORIENTATIONS[index.min(2)]);
            }
            PrintControl::FitToPaper => choices.toggle_fit(),
            PrintControl::Smaller => choices.set_percent(choices.next_percent(false)),
            PrintControl::Larger => choices.set_percent(choices.next_percent(true)),
            PrintControl::DoubleSided => choices.toggle_double_sided(),
            PrintControl::Grayscale => choices.toggle_grayscale(),
            PrintControl::PreviousSheet => {
                card.sheets.turn(-1);
            }
            PrintControl::NextSheet => {
                card.sheets.turn(1);
            }
            PrintControl::Cancel => self.close_print_card(window, cx),
            PrintControl::Start => self.start_printing(window, cx),
            PrintControl::Stop => {}
        }
        self.write_numbers(cx);
        cx.notify();
    }

    fn show_list(&mut self, list: List, window: &mut Window, cx: &mut Context<Self>) {
        let by_keyboard = window.last_input_was_keyboard();
        let Some(card) = &mut self.printing.card else {
            return;
        };
        card.list = list;
        card.is_listing = true;
        card.list_scroller = Scroller::default();
        let chosen = match list {
            List::Printers => card.choices.chosen(),
            List::Papers => {
                let (order, _) = card.choices.papers_by_use();
                let paper = card.choices.paper();
                let papers = card.choices.papers();
                order.iter().position(|index| papers[*index].id == paper.id)
            }
        };
        card.reveals = chosen;
        let focus = card.focus.clone();
        match chosen.filter(|_| by_keyboard) {
            Some(chosen) => self.focus_on_card(PrintControl::Listed(chosen), window, cx),
            None => focus.focus(window, cx),
        }
        cx.notify();
    }

    fn leave_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let by_keyboard = window.last_input_was_keyboard();
        let Some(card) = &mut self.printing.card else {
            return;
        };
        card.is_listing = false;
        let origin = match card.list {
            List::Printers => PrintControl::Printers,
            List::Papers => PrintControl::Papers,
        };
        let focus = card.focus.clone();
        if by_keyboard {
            self.focus_on_card(origin, window, cx);
        } else {
            focus.focus(window, cx);
        }
        cx.notify();
    }

    fn focus_on_card(
        &mut self,
        control: PrintControl,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = self.focus_of(Control::Print(control), cx);
        focus.focus(window, cx);
        self.reveal_listed(control);
        if let Some(row) = Row::of(control) {
            self.reveal_row(row, window, cx);
        }
        cx.notify();
    }

    fn step_on_card(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.write_numbers(cx);
        let Some(card) = &self.printing.card else {
            return;
        };
        let stops = card.stops();
        let focused = self.controls.focused(window);
        let current = stops.iter().position(|stop| match stop {
            Stop::Control(control) => focused == Some(Control::Print(*control)),
            Stop::Field(field) => field.read(cx).is_focused(window),
        });
        let count = stops.len();
        let next = match (current, forward) {
            (Some(index), true) => (index + 1) % count,
            (Some(index), false) => (index + count - 1) % count,
            (None, true) => 0,
            (None, false) => count - 1,
        };
        match &stops[next] {
            Stop::Control(control) => self.focus_on_card(*control, window, cx),
            Stop::Field(field) => {
                field.focus_handle(cx).focus(window, cx);
                field.update(cx, Field::select_all);
                let row = self.printing.card.as_ref().map(|card| {
                    if *field == card.copies {
                        Row::Copies
                    } else if *field == card.range {
                        Row::Range
                    } else {
                        Row::Scale
                    }
                });
                if let Some(row) = row {
                    self.reveal_row(row, window, cx);
                }
            }
        }
        cx.notify();
    }

    fn press_key_on_card(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use PrintControl as At;
        if event.keystroke.modifiers.modified() {
            return;
        }
        let Some(card) = &self.printing.card else {
            return;
        };
        let focused = match self.controls.focused(window) {
            Some(Control::Print(control)) => Some(control),
            _ => None,
        };
        let in_copies = card.copies.read(cx).is_focused(window);
        let in_percent = card.percent.read(cx).is_focused(window);
        let is_listing = card.is_listing;
        let beside = |index: usize, step: isize| index.saturating_add_signed(step).min(2);
        let action = match (event.keystroke.key.as_str(), focused) {
            ("enter", None) if !is_listing => Some(At::Start),
            ("up", _) if in_copies => Some(At::MoreCopies),
            ("down", _) if in_copies => Some(At::FewerCopies),
            ("up", _) if in_percent => Some(At::Larger),
            ("down", _) if in_percent => Some(At::Smaller),
            ("down" | "up", _) if is_listing => {
                self.step_on_card(event.keystroke.key == "down", window, cx);
                None
            }
            ("left", _) if is_listing => Some(At::Back),
            ("right" | "down", Some(At::Pages(index))) => Some(At::Pages(beside(index, 1))),
            ("left" | "up", Some(At::Pages(index))) => Some(At::Pages(beside(index, -1))),
            ("right" | "down", Some(At::Orientation(index))) => {
                Some(At::Orientation(beside(index, 1)))
            }
            ("left" | "up", Some(At::Orientation(index))) => {
                Some(At::Orientation(beside(index, -1)))
            }
            ("right" | "pagedown", _) => Some(At::NextSheet),
            ("left" | "pageup", _) => Some(At::PreviousSheet),
            _ => None,
        };
        if let Some(action) = action {
            self.press_on_card(action, window, cx);
            let follows = matches!(action, At::Orientation(_) | At::Pages(0 | 1));
            if follows {
                self.focus_on_card(action, window, cx);
            }
            cx.stop_propagation();
        }
    }

    pub(super) fn leaf_by_wheel(&mut self, distance: f32, is_wheel: bool, cx: &mut Context<Self>) {
        let Some(card) = &mut self.printing.card else {
            return;
        };
        if card.pushed * distance < 0.0 {
            card.pushed = 0.0;
        }
        card.pushed += distance / if is_wheel { NOTCH } else { PUSH };
        if card.pushed.abs() >= 0.99 {
            let step = if card.pushed > 0.0 { 1 } else { -1 };
            card.pushed = 0.0;
            card.sheets.turn(step);
            cx.notify();
        }
    }

    fn start_printing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.write_numbers(cx) {
            cx.notify();
            return;
        }
        let order = self.printing.card.as_ref().and_then(|card| {
            let (printer, settings) = card.choices.order()?;
            Some((card.choices.job.clone(), printer, settings, card.tab))
        });
        let (Some((job, printer, settings, tab)), Some(office)) =
            (order, self.printing.office.clone())
        else {
            return;
        };
        let card = self.printing.card.as_ref();
        let wishes = card.map(|card| card.choices.wishes().clone());
        let habits = card.map(|card| card.choices.new_habits());
        self.close_print_card(window, cx);
        let stage = Stage::Sending(cx.background_executor().now());
        let (news, control) = self.begin_run(tab, stage, job.opened_with_password, window, cx);
        self.printing.last = Some(Attempt {
            number: self.printing.attempts,
            tab,
            wishes,
        });
        let shelf = self.printing.shelf.clone();
        self.work_apart(cx, move || {
            let result = office.print(&job, &printer, &settings, &control);
            if let (Some(shelf), Some(habits), Ok(_)) = (shelf, habits, &result) {
                let _ = shelf.change(|entries| habits.write(entries));
            }
            finish(&*office, result, &news);
        });
    }

    pub(super) fn listening_card(
        &self,
        element: Stateful<Div>,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        element
            .track_focus(focus)
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|app, _: &Escape, window, cx| {
                let is_listing = app
                    .printing
                    .card
                    .as_ref()
                    .is_some_and(|card| card.is_listing);
                if is_listing {
                    app.leave_list(window, cx);
                } else {
                    app.close_print_card(window, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &FocusNext, window, cx| {
                app.step_on_card(true, window, cx);
            }))
            .on_action(cx.listener(|app, _: &FocusPrevious, window, cx| {
                app.step_on_card(false, window, cx);
            }))
            .on_key_down(cx.listener(|app, event: &KeyDownEvent, window, cx| {
                app.press_key_on_card(event, window, cx);
            }))
    }
}
