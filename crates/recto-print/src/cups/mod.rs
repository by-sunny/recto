mod discovery;
mod message;
mod surroundings;
#[cfg(test)]
mod test_server;
#[cfg(test)]
mod tests;
mod transport;

pub(crate) use discovery::nearby_printers;

use crate::compose::Composition;
use crate::control::Control;
use crate::job::{Failure, Interruption, Job, Outcome, SentJob};
use crate::layout::Layout;
use crate::paper::{Margins, Paper};
use crate::printer::{Abilities, Printer, PrinterAddress, PrinterState, Settings};
use message::{Attributes, Group, Request, Response, Value};
use std::thread;
use std::time::{Duration, Instant};
use transport::{Server, TransportError};

const PATIENCE: Duration = Duration::from_secs(20);
const QUEUE_START_TIME: Duration = Duration::from_secs(15);
const FOLLOWING_PULSE: Duration = Duration::from_millis(250);
const HUNDREDTHS: f64 = 100.0;
const MOST_COPIES: i32 = 9999;

const NOT_FOUND: u16 = 0x0406;
const LOCAL_ADDRESS: &str = "ipp://localhost/";

const JOB_STOPPED_BY_SERVICE: i32 = 8;
const JOB_CANCELLED: i32 = 7;
const JOB_COMPLETED: i32 = 9;
const PRINTER_BUSY: i32 = 4;
const PRINTER_STOPPED: i32 = 5;

const PRINTER_DETAILS: &[&str] = &[
    "printer-name",
    "printer-info",
    "printer-location",
    "printer-uri-supported",
    "printer-state",
    "printer-is-accepting-jobs",
    "color-supported",
    "copies-supported",
    "media-supported",
    "media-default",
    "media-ready",
    "media-col-database",
    "media-left-margin-supported",
    "media-top-margin-supported",
    "media-right-margin-supported",
    "media-bottom-margin-supported",
    "print-color-mode-default",
    "print-color-mode-supported",
    "sides-default",
    "sides-supported",
];

#[derive(Debug, Clone)]
pub(crate) struct PrintService {
    server: Server,
    user: String,
    patience: Duration,
}

#[derive(Debug, Clone)]
pub(crate) struct QueuedJob {
    service: PrintService,
    printer: String,
    number: i32,
}

impl PrintService {
    pub fn of_this_computer() -> Result<Self, Failure> {
        let user = surroundings::user_name();
        let control = Control::default();
        surroundings::servers()
            .into_iter()
            .find(|server| server.connect(&control, PATIENCE).is_ok())
            .map(|server| Self {
                server,
                user,
                patience: PATIENCE,
            })
            .ok_or(Failure::NoPrintService)
    }

    pub fn printers(&self, control: &Control) -> Result<Vec<Printer>, Interruption> {
        let request = Request::new(message::GET_PRINTERS)
            .name("requesting-user-name", &self.user)
            .keywords("requested-attributes", PRINTER_DETAILS);
        let answer = self.ask("/", request, control)?;
        if answer.status == NOT_FOUND {
            return Ok(Vec::new());
        }
        ensure_success(&answer)?;
        let default = match surroundings::preferred_printer() {
            Some(name) => Some(name),
            None => self.default_printer(control)?,
        };
        Ok(answer
            .each(Group::Printer)
            .filter_map(|attributes| read_printer(attributes, default.as_deref()))
            .collect())
    }

    pub fn connect(&self, printer: &Printer, control: &Control) -> Result<Printer, Interruption> {
        let PrinterAddress::Nearby { device } = &printer.address else {
            return Ok(printer.clone());
        };
        let request = Request::new(message::CREATE_LOCAL_PRINTER)
            .uri("printer-uri", LOCAL_ADDRESS)
            .name("requesting-user-name", &self.user)
            .printer_group()
            .uri("device-uri", device)
            .name("printer-name", &printer.id)
            .text("printer-info", &printer.name);
        let answer = self.ask("/", request, control)?;
        if !answer.is_success() {
            return Err(match failure_of(answer.status, None) {
                Failure::Other(_) => Failure::PrinterGone,
                failure => failure,
            }
            .into());
        }
        let address = answer
            .group(Group::Printer)
            .and_then(|attributes| attributes.text("printer-uri-supported"))
            .ok_or(Failure::PrinterGone)?
            .to_owned();
        let deadline = Instant::now() + QUEUE_START_TIME;
        loop {
            let connected = self.printer_at(&address, control)?;
            if connected.state != PrinterState::Paused {
                return Ok(connected);
            }
            if Instant::now() >= deadline {
                return Err(Failure::PrinterGone.into());
            }
            thread::sleep(FOLLOWING_PULSE);
        }
    }

    pub fn print(
        &self,
        job: &Job,
        printer: &Printer,
        settings: &Settings,
        control: &Control,
    ) -> Result<Outcome, Interruption> {
        let printer = self.connect(printer, control)?;
        let PrinterAddress::Installed { uri } = &printer.address else {
            return Err(Failure::PrinterGone.into());
        };
        let composition = Composition {
            pages: job.chosen_pages(&settings.pages)?,
            layout: Layout::on_paper(&settings.paper, settings.orientation, settings.scaling),
            quarter_turns: job.quarter_turns,
            annotations: job.annotations,
        };
        let landscape = composition
            .layout
            .reads_landscape(composition.first_page_size(&job.document));
        let queued = self.create_job(uri, job, &printer, settings, landscape, control)?;
        let sent = queued.send(job, &composition, control);
        if sent.is_err() {
            queued.cancel();
        }
        sent?;
        Ok(Outcome::Sent(SentJob::in_queue(queued)))
    }

    fn create_job(
        &self,
        uri: &str,
        job: &Job,
        printer: &Printer,
        settings: &Settings,
        landscape: bool,
        control: &Control,
    ) -> Result<QueuedJob, Interruption> {
        let copies = i32::try_from(settings.copies).unwrap_or(MOST_COPIES);
        let copies = copies.clamp(1, i32::try_from(printer.abilities.most_copies).unwrap_or(1));
        let mut request = Request::new(message::CREATE_JOB)
            .uri("printer-uri", uri)
            .name("requesting-user-name", &self.user)
            .name("job-name", &job.title)
            .job_group()
            .integer("copies", copies)
            .keyword("media", &settings.paper.id)
            .keyword("print-scaling", "none");
        if copies > 1 {
            request = request.keyword(
                "multiple-document-handling",
                "separate-documents-collated-copies",
            );
        }
        if printer.abilities.double_sided {
            let sides = match (settings.double_sided, landscape) {
                (false, _) => "one-sided",
                (true, false) => "two-sided-long-edge",
                (true, true) => "two-sided-short-edge",
            };
            request = request.keyword("sides", sides);
        }
        if printer.abilities.choose_grayscale {
            let mode = if settings.grayscale {
                "monochrome"
            } else {
                "color"
            };
            request = request.keyword("print-color-mode", mode);
        }
        let answer = self.ask(path_of(uri), request, control)?;
        ensure_success(&answer)?;
        let number = answer
            .group(Group::Job)
            .and_then(|attributes| attributes.integer("job-id"))
            .ok_or_else(|| Failure::Other("the print service named no job".to_owned()))?;
        Ok(QueuedJob {
            service: self.clone(),
            printer: uri.to_owned(),
            number,
        })
    }

    fn printer_at(&self, uri: &str, control: &Control) -> Result<Printer, Interruption> {
        let request = Request::new(message::GET_PRINTER_ATTRIBUTES)
            .uri("printer-uri", uri)
            .name("requesting-user-name", &self.user)
            .keywords("requested-attributes", PRINTER_DETAILS);
        let answer = self.ask(path_of(uri), request, control)?;
        ensure_success(&answer)?;
        answer
            .group(Group::Printer)
            .and_then(|attributes| read_printer(attributes, None))
            .ok_or_else(|| Failure::PrinterGone.into())
    }

    fn default_printer(&self, control: &Control) -> Result<Option<String>, Interruption> {
        let request = Request::new(message::GET_DEFAULT)
            .name("requesting-user-name", &self.user)
            .keyword("requested-attributes", "printer-name");
        let answer = self.ask("/", request, control)?;
        Ok(answer
            .group(Group::Printer)
            .and_then(|attributes| attributes.text("printer-name"))
            .map(str::to_owned))
    }

    fn ask(
        &self,
        path: &str,
        request: Request,
        control: &Control,
    ) -> Result<Response, Interruption> {
        self.server
            .connect(control, self.patience)
            .and_then(|exchange| exchange.ask(&self.server, path, &self.user, &request.finish()))
            .map_err(interruption_of)
    }
}

impl QueuedJob {
    fn send(
        &self,
        job: &Job,
        composition: &Composition,
        control: &Control,
    ) -> Result<(), Interruption> {
        let request = Request::new(message::SEND_DOCUMENT)
            .uri("printer-uri", &self.printer)
            .integer("job-id", self.number)
            .name("requesting-user-name", &self.service.user)
            .mime_type("document-format", "application/pdf")
            .boolean("last-document", true)
            .finish();
        let server = &self.service.server;
        let path = path_of(&self.printer);
        let mut upload = server
            .connect(control, self.service.patience)
            .and_then(|exchange| exchange.upload(server, path, &self.service.user, &request))
            .map_err(interruption_of)?;
        let answer = match composition.write(&job.document, &mut upload, control) {
            Ok(_) => upload.finish(),
            Err(crate::compose::ComposeError::Cancelled(_)) => return Err(Interruption::Cancelled),
            Err(crate::compose::ComposeError::Output(error)) => Err(upload.give_up(error)),
        };
        ensure_success(&answer.map_err(interruption_of)?)
    }

    fn cancel(&self) {
        let request = Request::new(message::CANCEL_JOB)
            .uri("printer-uri", &self.printer)
            .integer("job-id", self.number)
            .name("requesting-user-name", &self.service.user);
        let control = Control::default();
        let _ = self.service.ask(path_of(&self.printer), request, &control);
    }

    pub fn follow(&self, limit: Duration) -> Result<(), Failure> {
        let deadline = Instant::now() + limit;
        let control = Control::default();
        loop {
            let request = Request::new(message::GET_JOB_ATTRIBUTES)
                .uri("printer-uri", &self.printer)
                .integer("job-id", self.number)
                .name("requesting-user-name", &self.service.user)
                .keywords(
                    "requested-attributes",
                    &[
                        "job-state",
                        "job-state-reasons",
                        "job-printer-state-message",
                    ],
                );
            let Ok(answer) = self.service.ask(path_of(&self.printer), request, &control) else {
                return Ok(());
            };
            let Some(state) = answer.group(Group::Job) else {
                return Ok(());
            };
            match state.integer("job-state") {
                Some(JOB_STOPPED_BY_SERVICE) => return Err(Failure::Stopped(reason_of(state))),
                Some(JOB_COMPLETED | JOB_CANCELLED) | None => return Ok(()),
                Some(_) if Instant::now() >= deadline => return Ok(()),
                Some(_) => thread::sleep(FOLLOWING_PULSE),
            }
        }
    }
}

fn reason_of(state: &Attributes) -> String {
    let message = state
        .text("job-printer-state-message")
        .filter(|message| !message.is_empty());
    message
        .or_else(|| state.text("job-state-reasons"))
        .unwrap_or("unknown reason")
        .to_owned()
}

fn path_of(uri: &str) -> &str {
    let after_scheme = uri.split_once("://").map_or(uri, |(_, rest)| rest);
    after_scheme
        .find('/')
        .map_or("/", |start| &after_scheme[start..])
}

fn interruption_of(error: TransportError) -> Interruption {
    match error {
        TransportError::Cancelled(_) => Interruption::Cancelled,
        TransportError::Unreachable => Failure::NoPrintService.into(),
        TransportError::NoAnswer => Failure::NoAnswer.into(),
        TransportError::SignInRequired => Failure::SignInRequired.into(),
        TransportError::Refused(status) => failure_of(status, None).into(),
        TransportError::Unreadable => {
            Failure::Other("the print service gave an unreadable answer".to_owned()).into()
        }
        TransportError::Broken(error) => Failure::ConnectionLost(error).into(),
    }
}

fn ensure_success(answer: &Response) -> Result<(), Interruption> {
    if answer.is_success() {
        Ok(())
    } else {
        Err(failure_of(answer.status, answer.message()).into())
    }
}

fn failure_of(status: u16, message: Option<&str>) -> Failure {
    match status {
        0x0401..=0x0403 => Failure::SignInRequired,
        404 | NOT_FOUND | 0x0407 => Failure::PrinterGone,
        0x040A | 0x0411 => Failure::FormatRefused,
        0x0506 => Failure::PrinterRefusesJobs,
        status => Failure::Other(message.map_or_else(
            || format!("the print service answered with the code {status:#06x}"),
            str::to_owned,
        )),
    }
}

fn read_printer(attributes: &Attributes, default: Option<&str>) -> Option<Printer> {
    let id = attributes.text("printer-name")?.to_owned();
    let uri = attributes.text("printer-uri-supported")?.to_owned();
    let filled = |name: &str| {
        attributes
            .text(name)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let state = if attributes.boolean("printer-is-accepting-jobs") == Some(false) {
        PrinterState::RefusesJobs
    } else {
        match attributes.integer("printer-state") {
            Some(PRINTER_STOPPED) => PrinterState::Paused,
            Some(PRINTER_BUSY) => PrinterState::Busy,
            _ => PrinterState::Ready,
        }
    };
    Some(Printer {
        name: filled("printer-info").unwrap_or_else(|| id.replace('_', " ")),
        location: filled("printer-location"),
        is_default: default == Some(id.as_str()),
        state,
        abilities: read_abilities(attributes),
        address: PrinterAddress::Installed { uri },
        id,
    })
}

fn read_abilities(attributes: &Attributes) -> Abilities {
    let papers = read_papers(attributes);
    let default = attributes.text("media-default");
    let default_paper = papers
        .iter()
        .position(|paper| Some(paper.id.as_str()) == default)
        .unwrap_or(0);
    let color = attributes.boolean("color-supported") == Some(true);
    let most_copies = match attributes.first("copies-supported") {
        Some(Value::Range(_, most) | Value::Integer(most)) => (*most).clamp(1, MOST_COPIES),
        _ => 1,
    };
    let choose_grayscale = color
        && attributes
            .texts("print-color-mode-supported")
            .any(|mode| mode == "monochrome");
    let double_sided = attributes
        .texts("sides-supported")
        .any(|sides| sides == "two-sided-long-edge");
    Abilities {
        papers,
        default_paper,
        color,
        choose_grayscale,
        usually_grayscale: choose_grayscale
            && attributes.text("print-color-mode-default") == Some("monochrome"),
        double_sided,
        usually_double_sided: double_sided
            && attributes
                .text("sides-default")
                .is_some_and(|sides| sides.starts_with("two-sided")),
        most_copies: most_copies.unsigned_abs(),
    }
}

fn read_papers(attributes: &Attributes) -> Vec<Paper> {
    let described: Vec<_> = attributes
        .all("media-col-database")
        .iter()
        .filter_map(Value::as_members)
        .filter_map(read_described_paper)
        .collect();
    let usual = usual_margins(attributes);
    let loaded: Vec<_> = attributes.texts("media-ready").collect();
    let mut papers: Vec<Paper> = Vec::new();
    for id in attributes.texts("media-supported") {
        if id.starts_with("custom_min") || id.starts_with("custom_max") {
            continue;
        }
        let Some(paper) = Paper::from_standard_name(id) else {
            continue;
        };
        if papers.iter().any(|known| known.id == paper.id) {
            continue;
        }
        let margins = if paper.borderless {
            Margins::default()
        } else {
            widest_margins(&described, &paper).unwrap_or(usual)
        };
        papers.push(Paper {
            loaded: loaded.contains(&id),
            ..paper.with_margins(margins)
        });
    }
    if papers.is_empty() {
        papers = standard_papers();
    }
    papers
}

pub(super) fn standard_papers() -> Vec<Paper> {
    ["iso_a4_210x297mm", "na_letter_8.5x11in"]
        .into_iter()
        .filter_map(Paper::from_standard_name)
        .collect()
}

struct DescribedPaper {
    width: f64,
    height: f64,
    margins: Margins,
}

fn read_described_paper(entry: &Attributes) -> Option<DescribedPaper> {
    let size = entry.first("media-size")?.as_members()?;
    let length = |attributes: &Attributes, name: &str| {
        attributes
            .integer(name)
            .map(|hundredths| f64::from(hundredths) / HUNDREDTHS)
    };
    let margin = |side: &str| length(entry, &format!("media-{side}-margin")).unwrap_or(0.0);
    Some(DescribedPaper {
        width: length(size, "x-dimension")?,
        height: length(size, "y-dimension")?,
        margins: Margins {
            left: margin("left"),
            top: margin("top"),
            right: margin("right"),
            bottom: margin("bottom"),
        },
    })
}

fn widest_margins(described: &[DescribedPaper], paper: &Paper) -> Option<Margins> {
    const TOLERANCE: f64 = 0.6;
    described
        .iter()
        .filter(|entry| {
            (entry.width - paper.width).abs() < TOLERANCE
                && (entry.height - paper.height).abs() < TOLERANCE
        })
        .map(|entry| entry.margins)
        .reduce(|widest, margins| Margins {
            left: widest.left.max(margins.left),
            top: widest.top.max(margins.top),
            right: widest.right.max(margins.right),
            bottom: widest.bottom.max(margins.bottom),
        })
}

fn usual_margins(attributes: &Attributes) -> Margins {
    let side = |side: &str| {
        attributes
            .all(&format!("media-{side}-margin-supported"))
            .iter()
            .filter_map(Value::as_integer)
            .max()
            .map_or(0.0, |hundredths| f64::from(hundredths) / HUNDREDTHS)
    };
    Margins {
        left: side("left"),
        top: side("top"),
        right: side("right"),
        bottom: side("bottom"),
    }
}
