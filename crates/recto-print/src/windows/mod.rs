mod calls;
#[cfg(test)]
mod tests;

use crate::compose::Composition;
use crate::control::{Control, Progress};
use crate::job::{Failure, Interruption, Job, Outcome, SentJob};
use crate::layout::{Delivery, Fit, Grid, Layout};
use crate::pages::Pages;
use crate::printer::Orientation;
use crate::raster::Band;
use calls::{Answer, CallError, PrintingDevice, Question};
use recto_document::Document;
use recto_render::{Renderer, Settings};
use std::path::Path;

pub(crate) fn print_with_system_dialog(
    job: &Job,
    owner: isize,
    control: &Control,
) -> Result<Outcome, Interruption> {
    control.check()?;
    let question = Question {
        owner,
        page_count: job.document.page_count(),
    };
    let Some(Answer { device, pages }) = calls::ask(&question).map_err(describe)? else {
        return Err(Interruption::Cancelled);
    };
    print_on(&device, job, &pages, None, control)?;
    Ok(Outcome::Sent(SentJob::default()))
}

fn print_on(
    device: &PrintingDevice,
    job: &Job,
    pages: &Pages,
    file: Option<&Path>,
    control: &Control,
) -> Result<(), Interruption> {
    let shape = device.shape();
    if !shape.is_usable() {
        return Err(Failure::PrinterGone.into());
    }
    let mut composition = Composition {
        pages: job.chosen_pages(pages)?,
        layout: Layout {
            sheet: Some(shape.sheet()),
            orientation: Orientation::Automatic,
            fit: Fit::WithinMargins,
            factor: 1.0,
            delivery: Delivery::AsFed,
            grid: Grid::default(),
        },
        quarter_turns: job.quarter_turns,
        annotations: job.annotations,
    };
    if shape.sheet().is_landscape() {
        composition.layout.orientation = Orientation::Landscape;
    }
    let sheets = composition
        .write(&job.document, Vec::new(), &control.silent())
        .map_err(|error| error.into_interruption(Failure::Storage))?;
    let sheets =
        Document::from_bytes(sheets, None).map_err(|error| Failure::Other(error.to_string()))?;
    let renderer = Renderer::<()>::start(sheets.clone(), Settings::default(), |_| (), |_| {});
    control.check()?;
    let running = device.start(&job.title, file).map_err(describe)?;
    for page in 0..sheets.page_count() {
        control.check()?;
        running.start_page().map_err(describe)?;
        let source = composition.pages.get(page).copied().unwrap_or(page);
        let unreadable = || Failure::PageUnreadable { page: source };
        let drawn = renderer
            .print(page, shape.drawing_resolution())
            .ok_or_else(unreadable)?;
        let size = (drawn.width(), drawn.height());
        for band in drawn {
            control.check()?;
            let band = band.map_err(|_| unreadable())?;
            let tile = shape.tile(
                size,
                &Band {
                    top: band.top,
                    width: band.pixels.width,
                    height: band.pixels.height,
                    bgra: &band.pixels.bgra,
                },
            );
            if let Some(tile) = tile {
                running.draw(&tile).map_err(describe)?;
            }
        }
        running.end_page().map_err(describe)?;
        control.report(Progress {
            number: page + 1,
            count: sheets.page_count(),
        });
    }
    running.finish().map_err(describe)
}

fn describe(error: CallError) -> Interruption {
    match error {
        CallError::Cancelled => Interruption::Cancelled,
        CallError::PrinterGone => Failure::PrinterGone.into(),
        CallError::NoPrintService => Failure::NoPrintService.into(),
        CallError::NoDialog(_) => Failure::NoSystemDialog.into(),
        CallError::Failed(reason) => Failure::Other(reason).into(),
    }
}
