use super::habits::Habits;
use recto_print::{
    Job, Orientation, PageRanges, Pages, Paper, Printer, PrinterState, RangeError, Scaling,
    Settings,
};
use std::rc::Rc;

pub const LEAST_PERCENT: u32 = 10;
pub const MOST_PERCENT: u32 = 400;
const MOST_COPIES: u32 = 9999;
const FINE_STEP: u32 = 5;
const SAME_EDGE: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageChoice {
    #[default]
    All,
    Current,
    Range,
}

impl PageChoice {
    pub const ALL: [Self; 3] = [Self::All, Self::Current, Self::Range];
}

pub const ORIENTATIONS: [Orientation; 3] = [
    Orientation::Automatic,
    Orientation::Portrait,
    Orientation::Landscape,
];

#[derive(Debug, Clone, PartialEq)]
pub struct Wishes {
    pub printer: Option<String>,
    pub copies: u32,
    pub page_choice: PageChoice,
    pub range: String,
    pub paper: Option<Paper>,
    pub orientation: Orientation,
    pub fits: bool,
    pub percent: u32,
    pub double_sided: Option<bool>,
    pub grayscale: Option<bool>,
}

impl Default for Wishes {
    fn default() -> Self {
        Self {
            printer: None,
            copies: 1,
            page_choice: PageChoice::All,
            range: String::new(),
            paper: None,
            orientation: Orientation::Automatic,
            fits: true,
            percent: 100,
            double_sided: None,
            grayscale: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    Listing,
    LookingAround,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Obstacle {
    Paused,
    RefusesJobs,
}

pub struct Choices {
    pub job: Job,
    pub search: Search,
    wishes: Wishes,
    habits: Habits,
    printers: Vec<Printer>,
    chosen: Option<usize>,
    known: Option<Printer>,
    pages: Result<Rc<Vec<usize>>, RangeError>,
    last_pages: Rc<Vec<usize>>,
}

fn has_same_size(one: &Paper, other: &Paper) -> bool {
    (one.width - other.width).abs() < SAME_EDGE
        && (one.height - other.height).abs() < SAME_EDGE
        && one.borderless == other.borderless
}

impl Choices {
    pub fn new(job: Job, wishes: Wishes) -> Self {
        let mut choices = Self {
            job,
            search: Search::Listing,
            wishes,
            habits: Habits::default(),
            printers: Vec::new(),
            chosen: None,
            known: None,
            pages: Err(RangeError::Empty),
            last_pages: Rc::default(),
        };
        choices.find_pages();
        choices
    }

    pub fn wishes(&self) -> &Wishes {
        &self.wishes
    }

    pub fn printers(&self) -> &[Printer] {
        &self.printers
    }

    pub fn printer(&self) -> Option<&Printer> {
        self.printers.get(self.chosen?)
    }

    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    pub fn receive_installed(&mut self, printers: Vec<Printer>, habits: Habits) {
        self.printers = printers;
        self.habits = habits;
        self.search = Search::LookingAround;
        let last = self.wanted_printer();
        self.chosen = match last {
            Some(last) => self.position_of(&last),
            None => self.usual_printer(),
        };
        self.learn_about_printer();
    }

    pub fn receive_nearby(&mut self, printers: Vec<Printer>) {
        self.search = Search::Finished;
        for printer in printers {
            if self.printers.iter().all(|known| known.id != printer.id) {
                self.printers.push(printer);
            }
        }
        if self.chosen.is_none() {
            self.chosen = self
                .wanted_printer()
                .and_then(|last| self.position_of(&last))
                .or_else(|| self.usual_printer());
        }
        self.learn_about_printer();
    }

    pub fn receive_connected(&mut self, id: &str, mut connected: Printer) {
        if let Some(position) = self.position_of(id) {
            let shown = &mut self.printers[position];
            connected.name = std::mem::take(&mut shown.name);
            *shown = connected;
        }
        self.learn_about_printer();
    }

    fn learn_about_printer(&mut self) {
        if let Some(printer) = self.printer().filter(|printer| printer.is_connected()) {
            self.known = Some(printer.clone());
        }
    }

    pub fn is_printer_unknown(&self) -> bool {
        self.printer()
            .is_some_and(|printer| !printer.is_connected())
    }

    fn wanted_printer(&self) -> Option<String> {
        self.wishes
            .printer
            .clone()
            .or_else(|| self.habits.printer.clone())
    }

    fn position_of(&self, id: &str) -> Option<usize> {
        self.printers.iter().position(|printer| printer.id == id)
    }

    fn usual_printer(&self) -> Option<usize> {
        self.printers
            .iter()
            .position(|printer| printer.is_default)
            .or((!self.printers.is_empty()).then_some(0))
    }

    pub fn choose_printer(&mut self, index: usize) {
        if let Some(printer) = self.printers.get(index) {
            self.wishes.printer = Some(printer.id.clone());
            self.chosen = Some(index);
        }
        self.learn_about_printer();
    }

    pub fn obstacle(&self) -> Option<Obstacle> {
        match self.printer()?.state {
            PrinterState::Paused => Some(Obstacle::Paused),
            PrinterState::RefusesJobs => Some(Obstacle::RefusesJobs),
            PrinterState::Ready | PrinterState::Busy => None,
        }
    }

    fn known_printer(&self) -> Option<&Printer> {
        self.known.as_ref()
    }

    pub fn most_copies(&self) -> u32 {
        self.known_printer()
            .map_or(MOST_COPIES, |printer| printer.abilities.most_copies)
            .clamp(1, MOST_COPIES)
    }

    pub fn copies(&self) -> u32 {
        self.wishes.copies.clamp(1, self.most_copies())
    }

    pub fn set_copies(&mut self, copies: u32) {
        self.wishes.copies = copies.clamp(1, self.most_copies());
    }

    pub fn choose_pages(&mut self, choice: PageChoice) {
        self.wishes.page_choice = choice;
        self.find_pages();
    }

    pub fn set_range(&mut self, range: &str) {
        self.wishes.range = range.to_owned();
        self.find_pages();
    }

    fn named_pages(&self) -> Result<Pages, RangeError> {
        Ok(match self.wishes.page_choice {
            PageChoice::All => Pages::All,
            PageChoice::Current => Pages::Current,
            PageChoice::Range => {
                let count = self.job.document.page_count();
                Pages::Ranges(PageRanges::parse(&self.wishes.range, count)?)
            }
        })
    }

    fn find_pages(&mut self) {
        self.pages = self
            .named_pages()
            .map(|pages| Rc::new(self.job.pages(&pages)));
        if let Ok(pages) = &self.pages {
            self.last_pages = pages.clone();
        }
    }

    pub fn range_error(&self) -> Option<RangeError> {
        self.pages.as_ref().err().copied()
    }

    pub fn shown_pages(&self) -> Rc<Vec<usize>> {
        self.last_pages.clone()
    }

    pub fn papers(&self) -> &[Paper] {
        self.known_printer()
            .map_or(&[], |printer| &printer.abilities.papers)
    }

    pub fn papers_by_use(&self) -> (Vec<usize>, usize) {
        let papers = self.papers();
        let (mut order, others): (Vec<_>, Vec<_>) =
            (0..papers.len()).partition(|index| papers[*index].loaded);
        let loaded = order.len();
        order.extend(others);
        (order, loaded)
    }

    pub fn paper(&self) -> Paper {
        let papers = self.papers();
        let wished = self.wishes.paper.as_ref().and_then(|wished| {
            papers
                .iter()
                .find(|paper| paper.id == wished.id)
                .or_else(|| papers.iter().find(|paper| has_same_size(paper, wished)))
        });
        match (wished, self.known_printer()) {
            (Some(paper), _) => paper.clone(),
            (None, Some(printer)) => Settings::suited_to(printer, &self.job).paper,
            (None, None) => self.wishes.paper.clone().unwrap_or_else(Paper::a4),
        }
    }

    pub fn choose_paper(&mut self, index: usize) {
        if let Some(paper) = self.papers().get(index) {
            self.wishes.paper = Some(paper.clone());
        }
    }

    pub fn set_orientation(&mut self, orientation: Orientation) {
        self.wishes.orientation = orientation;
    }

    pub fn toggle_fit(&mut self) {
        self.wishes.fits = !self.wishes.fits;
    }

    pub fn set_percent(&mut self, percent: u32) {
        self.wishes.percent = percent.clamp(LEAST_PERCENT, MOST_PERCENT);
    }

    pub fn next_percent(&self, larger: bool) -> u32 {
        let percent = self.wishes.percent;
        let next = if larger {
            (percent / FINE_STEP + 1) * FINE_STEP
        } else {
            (percent.div_ceil(FINE_STEP).max(1) - 1) * FINE_STEP
        };
        next.clamp(LEAST_PERCENT, MOST_PERCENT)
    }

    pub fn can_print_double_sided(&self) -> bool {
        self.known_printer()
            .is_some_and(|printer| printer.abilities.double_sided)
    }

    pub fn can_choose_grayscale(&self) -> bool {
        self.known_printer()
            .is_some_and(|printer| printer.abilities.choose_grayscale)
    }

    fn habit(&self, habit: fn(&Habits) -> Option<bool>) -> Option<bool> {
        let id = &self.known_printer()?.id;
        (self.habits.printer.as_ref() == Some(id))
            .then(|| habit(&self.habits))
            .flatten()
    }

    pub fn is_double_sided(&self) -> bool {
        self.can_print_double_sided()
            && self
                .wishes
                .double_sided
                .or_else(|| self.habit(|habits| habits.double_sided))
                .or_else(|| Some(self.known_printer()?.abilities.usually_double_sided))
                .unwrap_or(false)
    }

    pub fn toggle_double_sided(&mut self) {
        self.wishes.double_sided = Some(!self.is_double_sided());
    }

    pub fn is_grayscale(&self) -> bool {
        self.can_choose_grayscale()
            && self
                .wishes
                .grayscale
                .or_else(|| self.habit(|habits| habits.grayscale))
                .or_else(|| Some(self.known_printer()?.abilities.usually_grayscale))
                .unwrap_or(false)
    }

    pub fn toggle_grayscale(&mut self) {
        self.wishes.grayscale = Some(!self.is_grayscale());
    }

    pub fn prints_without_color(&self) -> bool {
        self.is_grayscale()
            || self
                .known_printer()
                .is_some_and(|printer| !printer.abilities.color)
    }

    pub fn layout(&self) -> Settings {
        Settings {
            pages: self.named_pages().unwrap_or_default(),
            copies: self.copies(),
            paper: self.paper(),
            orientation: self.wishes.orientation,
            scaling: if self.wishes.fits {
                Scaling::FitToPaper
            } else {
                Scaling::Percent(f64::from(self.wishes.percent))
            },
            double_sided: self.is_double_sided(),
            grayscale: self.is_grayscale(),
        }
    }

    pub fn order(&self) -> Option<(Printer, Settings)> {
        let printer = self.printer().filter(|printer| printer.is_connected())?;
        let is_possible = self.pages.as_ref().is_ok_and(|pages| !pages.is_empty())
            && printer.state != PrinterState::RefusesJobs;
        is_possible.then(|| (printer.clone(), self.layout()))
    }

    pub fn new_habits(&self) -> Habits {
        Habits {
            printer: self.printer().map(|printer| printer.id.clone()),
            double_sided: self
                .can_print_double_sided()
                .then(|| self.is_double_sided()),
            grayscale: self.can_choose_grayscale().then(|| self.is_grayscale()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_document::Document;
    use recto_print::Abilities;

    const TWO_PAGES: &[u8] = b"%PDF-1.7\n1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n2 0 obj\n<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2/MediaBox[0 0 595 842]>>\nendobj\n3 0 obj\n<</Type/Page/Parent 2 0 R>>\nendobj\n4 0 obj\n<</Type/Page/Parent 2 0 R>>\nendobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";

    fn choices() -> Choices {
        let document = Document::from_bytes(TWO_PAGES.to_vec(), None).expect("a document");
        Choices::new(Job::new(document, "Two"), Wishes::default())
    }

    fn abilities() -> Abilities {
        let paper = |id: &str, loaded| Paper {
            loaded,
            ..Paper::from_standard_name(id).expect("a paper")
        };
        Abilities {
            papers: vec![
                paper("na_letter_8.5x11in", false),
                paper("iso_a5_148x210mm", true),
                paper("iso_a4_210x297mm", true),
            ],
            default_paper: 2,
            color: true,
            choose_grayscale: true,
            usually_grayscale: false,
            double_sided: true,
            usually_double_sided: true,
            most_copies: 20,
        }
    }

    fn simple() -> Abilities {
        Abilities {
            choose_grayscale: false,
            double_sided: false,
            usually_double_sided: false,
            color: false,
            most_copies: 1,
            ..abilities()
        }
    }

    fn two_printers() -> Vec<Printer> {
        let office = Printer::pretended("Office", true, abilities());
        let mut old = Printer::pretended("Old one", true, simple());
        old.is_default = true;
        vec![office, old]
    }

    fn habits_of(printer: &str) -> Habits {
        Habits {
            printer: Some(printer.to_owned()),
            double_sided: Some(false),
            grayscale: Some(true),
        }
    }

    #[test]
    fn the_last_printer_comes_before_the_default() {
        let mut fresh = choices();
        fresh.receive_installed(two_printers(), Habits::default());
        assert_eq!(
            fresh.printer().map(|printer| printer.id.as_str()),
            Some("Old_one")
        );
        let mut again = choices();
        again.receive_installed(two_printers(), habits_of("Office"));
        assert_eq!(
            again.printer().map(|printer| printer.id.as_str()),
            Some("Office")
        );
        assert!(!again.is_double_sided() && again.is_grayscale());
    }

    #[test]
    fn a_missing_last_printer_is_waited_for_before_another_one_is_taken() {
        let mut waiting = choices();
        waiting.receive_installed(two_printers(), habits_of("Hall"));
        assert!(waiting.printer().is_none() && waiting.order().is_none());
        waiting.receive_nearby(vec![Printer::pretended("Hall", false, simple())]);
        assert_eq!(
            waiting.printer().map(|printer| printer.id.as_str()),
            Some("Hall")
        );
        assert!(waiting.order().is_none());
        waiting.receive_connected("Hall", Printer::pretended("hall-7", true, abilities()));
        assert_eq!(
            waiting.printer().map(|printer| printer.name.as_str()),
            Some("Hall")
        );
        assert!(waiting.order().is_some());
        let mut gone = choices();
        gone.receive_installed(two_printers(), habits_of("Hall"));
        gone.receive_nearby(Vec::new());
        assert_eq!(
            gone.printer().map(|printer| printer.id.as_str()),
            Some("Old_one")
        );
    }

    #[test]
    fn the_former_possibilities_stay_until_a_new_printer_is_known() {
        let mut choices = choices();
        choices.receive_installed(two_printers(), habits_of("Office"));
        choices.toggle_double_sided();
        choices.receive_nearby(vec![Printer::pretended("Hall", false, simple())]);
        choices.choose_printer(2);
        assert!(choices.is_printer_unknown() && choices.order().is_none());
        assert!(choices.is_double_sided() && !choices.papers().is_empty());
        choices.receive_connected("Hall", Printer::pretended("Hall", true, simple()));
        assert!(!choices.is_printer_unknown() && choices.order().is_some());
        assert!(!choices.is_double_sided());
    }

    #[test]
    fn choices_follow_what_the_printer_can_do() {
        let mut choices = choices();
        choices.receive_installed(two_printers(), Habits::default());
        choices.choose_printer(0);
        assert!(choices.is_double_sided());
        choices.set_copies(500);
        assert_eq!(choices.copies(), 20);
        choices.choose_paper(1);
        assert_eq!(choices.paper().name.as_deref(), Some("A5"));
        assert_eq!(choices.papers_by_use(), (vec![1, 2, 0], 2));
        choices.toggle_grayscale();
        choices.choose_printer(1);
        assert!(!choices.is_double_sided() && !choices.is_grayscale());
        assert!(choices.prints_without_color());
        assert_eq!(choices.copies(), 1);
        assert_eq!(choices.paper().name.as_deref(), Some("A5"));
        choices.choose_printer(0);
        assert!(choices.is_grayscale());
        assert_eq!(choices.copies(), 20);
    }

    #[test]
    fn an_unreadable_range_prints_nothing_and_keeps_the_preview() {
        let mut choices = choices();
        choices.receive_installed(two_printers(), Habits::default());
        choices.choose_pages(PageChoice::Range);
        assert_eq!(choices.range_error(), Some(RangeError::Empty));
        choices.set_range("2");
        assert_eq!(*choices.shown_pages(), [1]);
        assert!(choices.order().is_some());
        choices.set_range("2-9");
        assert_eq!(
            choices.range_error(),
            Some(RangeError::BeyondEnd { page_count: 2 })
        );
        assert!(choices.order().is_none());
        assert_eq!(*choices.shown_pages(), [1]);
        choices.choose_pages(PageChoice::All);
        assert_eq!(*choices.shown_pages(), [0, 1]);
    }

    #[test]
    fn the_scale_moves_in_even_steps() {
        let mut choices = choices();
        assert_eq!(choices.next_percent(true), 105);
        choices.set_percent(71);
        assert_eq!(choices.next_percent(true), 75);
        assert_eq!(choices.next_percent(false), 70);
        choices.set_percent(3);
        assert_eq!(choices.wishes().percent, LEAST_PERCENT);
        assert_eq!(choices.next_percent(false), LEAST_PERCENT);
        choices.set_percent(9000);
        assert_eq!(choices.next_percent(true), MOST_PERCENT);
    }
}
