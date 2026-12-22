#![expect(
    unsafe_code,
    reason = "the bindings to Apple's PDFKit mark every call as unsafe, there is no safe wrapper"
)]

use dispatch2::run_on_main;
use objc2::AnyThread;
use objc2_app_kit::{NSPrintInfo, NSPrintPanelOptions};
use objc2_foundation::{NSCopying, NSData, NSString};
use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

pub(super) enum DialogResult {
    Finished,
    Closed,
    Unavailable,
}

pub(super) fn run_dialog(document: Vec<u8>, title: &str) -> DialogResult {
    run_on_main(|main_thread| {
        let data = NSData::from_vec(document);
        let opened = unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &data) };
        let Some(opened) = opened else {
            return DialogResult::Unavailable;
        };
        let settings = NSPrintInfo::sharedPrintInfo().copy();
        let operation = unsafe {
            opened.printOperationForPrintInfo_scalingMode_autoRotate(
                Some(&settings),
                PDFPrintScalingMode::PageScaleToFit,
                true,
                main_thread,
            )
        };
        let Some(operation) = operation else {
            return DialogResult::Unavailable;
        };
        operation.setJobTitle(Some(&NSString::from_str(title)));
        operation.setShowsPrintPanel(true);
        operation.setShowsProgressPanel(true);
        let panel = operation.printPanel();
        panel.setOptions(
            panel.options()
                | NSPrintPanelOptions::ShowsCopies
                | NSPrintPanelOptions::ShowsPageRange
                | NSPrintPanelOptions::ShowsPaperSize
                | NSPrintPanelOptions::ShowsOrientation
                | NSPrintPanelOptions::ShowsScaling
                | NSPrintPanelOptions::ShowsPreview,
        );
        if operation.runOperation() {
            DialogResult::Finished
        } else {
            DialogResult::Closed
        }
    })
}
