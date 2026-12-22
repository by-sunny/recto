use super::message::{
    CANCEL_JOB, CREATE_JOB, CREATE_LOCAL_PRINTER, GET_JOB_ATTRIBUTES, GET_PRINTERS, SEND_DOCUMENT,
};
use super::test_server::{Reply, TestServer};
use super::*;
use crate::pages::{PageRanges, Pages};
use crate::printer::{Orientation, Scaling};
use crate::sample::{Sample, shapes_and_turns};
use recto_document::Document;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn job() -> Job {
    Job::new(shapes_and_turns().document(), "Büro.pdf")
}

fn large_job() -> Job {
    let mut sample = Sample::new();
    for _ in 0..40 {
        let content = sample.add_stream("", &vec![b' '; 300_000]);
        sample.add_page(&format!("/MediaBox [0 0 100 100] /Contents {content} 0 R"));
    }
    Job::new(sample.document(), "Large")
}

fn office(server: &TestServer) -> Printer {
    let printers = server.service().printers(&Control::default()).unwrap();
    assert_eq!(printers.len(), 1);
    printers.into_iter().next().unwrap()
}

fn print_with(
    server: &TestServer,
    job: &Job,
    change: impl FnOnce(&mut Settings),
    control: &Control,
) -> Result<Outcome, Interruption> {
    let printer = office(server);
    let mut settings = Settings::suited_to(&printer, job);
    change(&mut settings);
    server.service().print(job, &printer, &settings, control)
}

fn failure_with(replies: &[(u16, Reply)]) -> (TestServer, Failure) {
    let server = TestServer::with(replies);
    match print_with(&server, &large_job(), |_| {}, &Control::default()) {
        Err(Interruption::Failed(failure)) => (server, failure),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_printer_is_described_with_what_it_can_do() {
    let printer = office(&TestServer::start());
    assert_eq!(
        (printer.id.as_str(), printer.name.as_str()),
        ("Office", "Office printer")
    );
    assert_eq!(printer.state, PrinterState::Ready);
    let abilities = &printer.abilities;
    assert_eq!(abilities.papers.len(), 2);
    assert_eq!(
        abilities.papers[abilities.default_paper].name.as_deref(),
        Some("A4")
    );
    assert_eq!(abilities.papers[1].margins.top, 5.0);
    assert_eq!(abilities.most_copies, 99);
    assert!(abilities.color && abilities.choose_grayscale && abilities.double_sided);
}

#[test]
fn a_computer_without_printers_has_an_empty_list() {
    let server = TestServer::with(&[(GET_PRINTERS, Reply::Status(NOT_FOUND))]);
    assert!(
        server
            .service()
            .printers(&Control::default())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_job_carries_every_setting() {
    let server = TestServer::start();
    let change = |settings: &mut Settings| {
        settings.pages = Pages::Ranges(PageRanges::parse("5,1-2", 12).unwrap());
        settings.copies = 3;
        settings.double_sided = true;
        settings.grayscale = true;
        settings.scaling = Scaling::Percent(100.0);
    };
    let outcome = print_with(&server, &job(), change, &Control::default()).unwrap();
    let Outcome::Sent(sent) = outcome else {
        panic!("{outcome:?}");
    };
    sent.follow(Duration::from_secs(1)).unwrap();
    let created = &server.heard(CREATE_JOB)[0];
    assert!(created.head.starts_with("POST /printers/Office HTTP/1.1"));
    assert!(created.head.contains("Authorization: PeerCred someone"));
    let operation = created.request.group(Group::Operation).unwrap();
    assert_eq!(operation.text("job-name"), Some("Büro.pdf"));
    let wishes = created.request.group(Group::Job).unwrap();
    assert_eq!(wishes.integer("copies"), Some(3));
    assert_eq!(wishes.text("media"), Some("iso_a4_210x297mm"));
    assert_eq!(wishes.text("print-scaling"), Some("none"));
    assert_eq!(wishes.text("print-color-mode"), Some("monochrome"));
    assert_eq!(wishes.text("sides"), Some("two-sided-short-edge"));
    let document = Document::from_bytes(server.heard(SEND_DOCUMENT)[0].document.clone(), None);
    assert_eq!(document.unwrap().page_count(), 3);
    assert!(server.heard(CANCEL_JOB).is_empty());
}

#[test]
fn portrait_pages_turn_over_the_long_edge() {
    let server = TestServer::start();
    let change = |settings: &mut Settings| {
        settings.double_sided = true;
        settings.orientation = Orientation::Portrait;
    };
    print_with(&server, &job(), change, &Control::default()).unwrap();
    let created = &server.heard(CREATE_JOB)[0];
    let wishes = created.request.group(Group::Job).unwrap();
    assert_eq!(wishes.text("sides"), Some("two-sided-long-edge"));
    assert_eq!(wishes.text("print-color-mode"), Some("color"));
}

#[test]
fn refusals_are_told_apart() {
    let create = |reply| failure_with(&[(CREATE_JOB, reply)]).1;
    assert!(matches!(
        create(Reply::Status(0x0406)),
        Failure::PrinterGone
    ));
    assert!(matches!(
        create(Reply::HttpStatus(404)),
        Failure::PrinterGone
    ));
    assert!(matches!(
        create(Reply::Status(0x0506)),
        Failure::PrinterRefusesJobs
    ));
    assert!(matches!(
        create(Reply::Status(0x0403)),
        Failure::SignInRequired
    ));
    assert!(matches!(
        create(Reply::HttpStatus(401)),
        Failure::SignInRequired
    ));
    assert!(matches!(create(Reply::Silence), Failure::NoAnswer));
    let Failure::Other(reason) = create(Reply::Status(0x0500)) else {
        panic!();
    };
    assert_eq!(reason, "not today");
    assert!(matches!(create(Reply::Nonsense), Failure::Other(_)));
    let (_, format) = failure_with(&[(SEND_DOCUMENT, Reply::Status(0x040A))]);
    assert!(matches!(format, Failure::FormatRefused));
}

#[test]
fn a_printer_that_vanishes_during_the_transfer_is_noticed() {
    for reply in [Reply::HangsUpDuringUpload, Reply::HangsUp, Reply::Silence] {
        let (server, failure) = failure_with(&[(SEND_DOCUMENT, reply)]);
        let is_expected = match reply {
            Reply::Silence => matches!(failure, Failure::NoAnswer),
            _ => matches!(failure, Failure::ConnectionLost(_) | Failure::Other(_)),
        };
        assert!(is_expected, "{reply:?}: {failure:?}");
        let cancelled = &server.heard(CANCEL_JOB)[0];
        let operation = cancelled.request.group(Group::Operation).unwrap();
        assert_eq!(operation.integer("job-id"), Some(42));
    }
}

#[test]
fn a_cancelled_job_is_withdrawn() {
    let server = TestServer::start();
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    let slot: Arc<std::sync::OnceLock<Control>> = Arc::default();
    let own = slot.clone();
    let control = Control::new(move |progress| {
        counter.store(progress.number, Ordering::Relaxed);
        if progress.number == 5
            && let Some(control) = own.get()
        {
            control.cancel();
        }
    });
    let _ = slot.set(control.clone());
    let outcome = print_with(&server, &large_job(), |_| {}, &control);
    assert!(matches!(outcome, Err(Interruption::Cancelled)));
    assert_eq!(seen.load(Ordering::Relaxed), 5);
    assert_eq!(server.heard(CANCEL_JOB).len(), 1);
}

#[test]
fn a_job_that_the_service_gives_up_later_is_reported() {
    let answer = Request::new(0)
        .job_group()
        .integer("job-state", JOB_STOPPED_BY_SERVICE)
        .keyword("job-state-reasons", "job-aborted-by-system")
        .text("job-printer-state-message", "Filter failed")
        .finish();
    let answer = Response::read(&answer).unwrap();
    assert_eq!(
        reason_of(answer.group(Group::Job).unwrap()),
        "Filter failed"
    );
    let server = TestServer::with(&[(GET_JOB_ATTRIBUTES, Reply::HangsUp)]);
    let outcome = print_with(&server, &job(), |_| {}, &Control::default()).unwrap();
    let Outcome::Sent(sent) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(sent.follow(Duration::from_secs(1)).is_ok());
}

#[test]
fn a_printer_nearby_is_connected_before_printing() {
    let server = TestServer::start();
    let nearby = Printer {
        address: PrinterAddress::Nearby {
            device: "ipp://printer.local/ipp/print".to_owned(),
        },
        ..office(&server)
    };
    let settings = Settings::suited_to(&nearby, &job());
    let control = Control::default();
    server
        .service()
        .print(&job(), &nearby, &settings, &control)
        .unwrap();
    let created = &server.heard(CREATE_LOCAL_PRINTER)[0];
    let wishes = created.request.group(Group::Printer).unwrap();
    assert_eq!(
        wishes.text("device-uri"),
        Some("ipp://printer.local/ipp/print")
    );
    let server = TestServer::with(&[(CREATE_LOCAL_PRINTER, Reply::Status(NOT_FOUND))]);
    let outcome = server.service().print(&job(), &nearby, &settings, &control);
    assert!(matches!(
        outcome,
        Err(Interruption::Failed(Failure::PrinterGone))
    ));
}

#[test]
fn a_missing_service_is_reported() {
    let service = PrintService {
        server: Server::Socket("/nowhere/cups.sock".into()),
        user: "someone".to_owned(),
        patience: PATIENCE,
    };
    let printers = service.printers(&Control::default());
    assert!(matches!(
        printers,
        Err(Interruption::Failed(Failure::NoPrintService))
    ));
}
