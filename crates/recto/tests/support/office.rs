use gpui::Window;
use recto::printing::office::Office;
use recto::recto_print::{
    Abilities, Control, Failure, Job, Margins, Outcome, OwnerWindow, Paper, Printer, PrinterState,
    SentJob, Settings,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::sleep;
use std::time::Duration;

const PULSE: Duration = Duration::from_millis(2);

#[derive(Debug, Clone)]
pub enum Answer {
    Sent,
    Saved(PathBuf),
    Cancelled,
    Gone,
    Refuses,
    Stopped(&'static str),
}

impl Answer {
    fn give(self) -> Result<Outcome, Failure> {
        match self {
            Self::Sent => Ok(Outcome::Sent(SentJob::default())),
            Self::Saved(path) => Ok(Outcome::Saved(path)),
            Self::Cancelled => Ok(Outcome::Cancelled),
            Self::Gone => Err(Failure::PrinterGone),
            Self::Refuses => Err(Failure::PrinterRefusesJobs),
            Self::Stopped(reason) => Err(Failure::Stopped(reason.to_owned())),
        }
    }
}

#[derive(Clone)]
pub struct Order {
    pub job: Job,
    pub printer: Option<Printer>,
    pub settings: Option<Settings>,
}

#[derive(Default)]
struct State {
    has_desktop_dialog: bool,
    hesitates: bool,
    desktop: Option<Answer>,
    installed: Vec<Printer>,
    has_no_service: bool,
    is_asleep: bool,
    nearby: Option<Vec<Printer>>,
    connected: Option<Option<Printer>>,
    printed: Option<Answer>,
    later: Option<Answer>,
    asked: usize,
    orders: Vec<Order>,
    cancelled: usize,
}

#[derive(Default)]
pub struct PretendedOffice {
    state: Mutex<State>,
}

pub fn abilities() -> Abilities {
    let margins = Margins {
        left: 4.2,
        top: 4.2,
        right: 4.2,
        bottom: 12.7,
    };
    let paper = |id: &str, loaded| Paper {
        loaded,
        ..Paper::from_standard_name(id)
            .expect("a known paper")
            .with_margins(margins)
    };
    Abilities {
        papers: vec![
            paper("iso_a4_210x297mm", true),
            paper("iso_a5_148x210mm", true),
            paper("iso_a3_297x420mm", false),
            paper("na_letter_8.5x11in", false),
            paper("na_legal_8.5x14in", false),
            paper("iso_dl_110x220mm", false),
            paper("jis_b5_182x257mm", false),
            paper("na_index-4x6_4x6in.borderless", false),
        ],
        default_paper: 0,
        color: true,
        choose_grayscale: true,
        usually_grayscale: false,
        double_sided: true,
        usually_double_sided: false,
        most_copies: 99,
    }
}

pub fn simple_abilities() -> Abilities {
    Abilities {
        color: false,
        choose_grayscale: false,
        double_sided: false,
        most_copies: 1,
        ..abilities()
    }
}

pub fn two_printers() -> Vec<Printer> {
    let mut office = Printer::pretended("Office LaserJet", true, abilities());
    office.is_default = true;
    office.location = Some("Second floor".to_owned());
    let mut attic = Printer::pretended("Attic", true, simple_abilities());
    attic.state = PrinterState::Paused;
    vec![attic, office]
}

impl PretendedOffice {
    pub fn with_desktop_dialog() -> Arc<Self> {
        let office = Self::default();
        office.state().has_desktop_dialog = true;
        Arc::new(office)
    }

    pub fn without_desktop_dialog(installed: Vec<Printer>) -> Arc<Self> {
        let office = Self::default();
        office.state().installed = installed;
        Arc::new(office)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("nobody panicked with the office")
    }

    fn wait_for<T>(&self, control: &Control, take: impl Fn(&mut State) -> Option<T>) -> Option<T> {
        loop {
            if let Some(answer) = take(&mut self.state()) {
                return Some(answer);
            }
            if control.is_cancelled() {
                self.state().cancelled += 1;
                return None;
            }
            sleep(PULSE);
        }
    }

    pub fn desktop_answers(&self, answer: Answer) {
        self.state().desktop = Some(answer);
    }

    pub fn has_no_service(&self) {
        self.state().has_no_service = true;
    }

    pub fn hesitates(&self) {
        self.state().hesitates = true;
    }

    pub fn makes_up_its_mind(&self) {
        self.state().hesitates = false;
    }

    pub fn falls_asleep(&self) {
        self.state().is_asleep = true;
    }

    pub fn wakes_up(&self) {
        self.state().is_asleep = false;
    }

    pub fn finds_nearby(&self, printers: Vec<Printer>) {
        self.state().nearby = Some(printers);
    }

    pub fn connects(&self, printer: Option<Printer>) {
        self.state().connected = Some(printer);
    }

    pub fn prints(&self, answer: Answer) {
        self.state().printed = Some(answer);
    }

    pub fn fails_later(&self, answer: Answer) {
        self.state().later = Some(answer);
    }

    pub fn times_asked(&self) -> usize {
        self.state().asked
    }

    pub fn times_cancelled(&self) -> usize {
        self.state().cancelled
    }

    pub fn orders(&self) -> Vec<Order> {
        self.state().orders.clone()
    }
}

impl Office for PretendedOffice {
    fn owner(&self, _: &Window) -> OwnerWindow {
        OwnerWindow::default()
    }

    fn ask_the_desktop(
        &self,
        job: &Job,
        _: &OwnerWindow,
        control: &Control,
    ) -> Result<Outcome, Failure> {
        let has_dialog = {
            let mut state = self.state();
            state.asked += 1;
            state.has_desktop_dialog
        };
        self.wait_for(control, |state| (!state.hesitates).then_some(()));
        if !has_dialog {
            return Err(Failure::NoSystemDialog);
        }
        let answer = self.wait_for(control, |state| state.desktop.take());
        let Some(answer) = answer else {
            return Ok(Outcome::Cancelled);
        };
        self.state().orders.push(Order {
            job: job.clone(),
            printer: None,
            settings: None,
        });
        answer.give()
    }

    fn installed(&self, control: &Control) -> Result<Vec<Printer>, Failure> {
        self.wait_for(control, |state| (!state.is_asleep).then_some(()));
        let state = self.state();
        if state.has_no_service {
            Err(Failure::NoPrintService)
        } else {
            Ok(state.installed.clone())
        }
    }

    fn nearby(&self, control: &Control) -> Result<Vec<Printer>, Failure> {
        let found = self.wait_for(control, |state| state.nearby.take());
        Ok(found.unwrap_or_default())
    }

    fn connect(&self, _: &Printer, control: &Control) -> Result<Option<Printer>, Failure> {
        match self.wait_for(control, |state| state.connected.take()) {
            Some(Some(printer)) => Ok(Some(printer)),
            Some(None) => Err(Failure::PrinterGone),
            None => Ok(None),
        }
    }

    fn print(
        &self,
        job: &Job,
        printer: &Printer,
        settings: &Settings,
        control: &Control,
    ) -> Result<Outcome, Failure> {
        self.state().orders.push(Order {
            job: job.clone(),
            printer: Some(printer.clone()),
            settings: Some(settings.clone()),
        });
        match self.wait_for(control, |state| state.printed.take()) {
            Some(answer) => answer.give(),
            None => Ok(Outcome::Cancelled),
        }
    }

    fn follow(&self, _: &SentJob) -> Result<(), Failure> {
        match self.state().later.take() {
            Some(answer) => answer.give().map(|_| ()),
            None => Ok(()),
        }
    }
}
