#![cfg_attr(
    not(any(target_os = "linux", target_os = "freebsd")),
    allow(
        dead_code,
        reason = "some layouts are only asked for by the dialogs of Linux desktops"
    )
)]

mod compose;
mod control;
#[cfg(unix)]
mod cups;
mod job;
mod layout;
#[cfg(all(target_os = "macos", feature = "system-dialogs"))]
mod macos;
mod pages;
mod paper;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod portal;
mod printer;
#[cfg(any(test, all(windows, feature = "system-dialogs")))]
mod raster;
#[cfg(test)]
#[path = "../tests/support/sample.rs"]
mod sample;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod spool;
mod system;
#[cfg(all(windows, feature = "system-dialogs"))]
mod windows;

pub use control::{Control, Progress};
pub use job::{Failure, Hint, Job, Outcome, SentJob};
pub use pages::{PageRanges, Pages, RangeError};
pub use paper::{Margins, Paper};
pub use printer::{
    Abilities, Orientation, PageOnSheet, Printer, PrinterState, Scaling, Settings, SheetView,
};
pub use recto_document;
pub use system::{
    OwnerWindow, connect_printer, installed_printers, nearby_printers, print,
    print_with_system_dialog,
};
