use gpui::Window;
use recto_print::{Control, Failure, Job, Outcome, OwnerWindow, Printer, SentJob, Settings};
use std::time::Duration;

const FOLLOWED_FOR: Duration = Duration::from_secs(30);

pub trait Office: Send + Sync + 'static {
    fn owner(&self, window: &Window) -> OwnerWindow;
    fn ask_the_desktop(
        &self,
        job: &Job,
        owner: &OwnerWindow,
        control: &Control,
    ) -> Result<Outcome, Failure>;
    fn installed(&self, control: &Control) -> Result<Vec<Printer>, Failure>;
    fn nearby(&self, control: &Control) -> Result<Vec<Printer>, Failure>;
    fn connect(&self, printer: &Printer, control: &Control) -> Result<Option<Printer>, Failure>;
    fn print(
        &self,
        job: &Job,
        printer: &Printer,
        settings: &Settings,
        control: &Control,
    ) -> Result<Outcome, Failure>;
    fn follow(&self, sent: &SentJob) -> Result<(), Failure>;
}

pub struct ThisComputer;

impl Office for ThisComputer {
    fn owner(&self, window: &Window) -> OwnerWindow {
        OwnerWindow::of(window)
    }

    fn ask_the_desktop(
        &self,
        job: &Job,
        owner: &OwnerWindow,
        control: &Control,
    ) -> Result<Outcome, Failure> {
        recto_print::print_with_system_dialog(job, owner, control)
    }

    fn installed(&self, control: &Control) -> Result<Vec<Printer>, Failure> {
        recto_print::installed_printers(control)
    }

    fn nearby(&self, control: &Control) -> Result<Vec<Printer>, Failure> {
        recto_print::nearby_printers(control)
    }

    fn connect(&self, printer: &Printer, control: &Control) -> Result<Option<Printer>, Failure> {
        recto_print::connect_printer(printer, control)
    }

    fn print(
        &self,
        job: &Job,
        printer: &Printer,
        settings: &Settings,
        control: &Control,
    ) -> Result<Outcome, Failure> {
        recto_print::print(job, printer, settings, control)
    }

    fn follow(&self, sent: &SentJob) -> Result<(), Failure> {
        sent.follow(FOLLOWED_FOR)
    }
}
