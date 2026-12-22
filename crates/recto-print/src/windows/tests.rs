use super::calls::PrintingDevice;
use super::*;
use crate::pages::PageRanges;
use crate::sample::{annotated, shapes_and_turns};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const PDF_PRINTER: &str = "Microsoft Print to PDF";

fn printer_under_test() -> Option<(PrintingDevice, String)> {
    let name = std::env::var("RECTO_TEST_PRINTER").unwrap_or_else(|_| PDF_PRINTER.to_owned());
    let device = PrintingDevice::named(&name)?;
    println!("printing on {name}: {:?}", device.shape());
    Some((device, name))
}

#[test]
fn an_unknown_printer_is_not_there() {
    assert!(PrintingDevice::named("Recto has no such printer").is_none());
}

#[test]
fn chosen_pages_arrive_in_a_file() {
    let Some((device, name)) = printer_under_test() else {
        println!("skipped, there is no printer that writes files");
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("printed.pdf");
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    let control = Control::new(move |progress| counter.store(progress.number, Ordering::Relaxed));
    let job = Job::new(shapes_and_turns().document(), "Recto test");
    let pages = Pages::Ranges(PageRanges::parse("1-2, 5", 12).unwrap());
    print_on(&device, &job, &pages, Some(&file), &control).unwrap();
    drop(device);
    assert_eq!(seen.load(Ordering::Relaxed), 3);
    if let Some(folder) = std::env::var_os("RECTO_PRINT_SAMPLES") {
        std::fs::copy(&file, Path::new(&folder).join("windows.pdf")).unwrap();
    }
    if name == PDF_PRINTER {
        let printed = finished_document(&file);
        assert_eq!(printed.page_count(), 3);
    }
}

fn finished_document(file: &Path) -> Document {
    for _ in 0..100 {
        if let Ok(document) = Document::open(file, None) {
            return document;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("the printer wrote no document");
}

#[test]
fn a_cancelled_job_ends_early() {
    let Some((device, _)) = printer_under_test() else {
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("cancelled.pdf");
    let control = Control::default();
    control.cancel();
    let job = Job::new(annotated().document(), "Recto test");
    let outcome = print_on(&device, &job, &Pages::All, Some(&file), &control);
    assert!(matches!(outcome, Err(Interruption::Cancelled)));
}
