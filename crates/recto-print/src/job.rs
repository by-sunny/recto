use crate::compose::Composition;
use crate::control::{Cancelled, Control};
#[cfg(unix)]
use crate::cups::QueuedJob;
use crate::layout::Size;
use crate::pages::Pages;
use recto_document::Document;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone)]
pub struct Job {
    pub document: Document,
    pub title: String,
    pub current_page: usize,
    pub quarter_turns: u8,
    pub annotations: bool,
    pub opened_with_password: bool,
    pub author_allows_printing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    AuthorRestrictsPrinting,
    PrintedWithoutPassword,
}

#[derive(Debug, Clone)]
pub enum Outcome {
    Sent(SentJob),
    Saved(PathBuf),
    Cancelled,
}

#[derive(Debug, Clone, Default)]
pub struct SentJob {
    #[cfg(unix)]
    queued: Option<QueuedJob>,
}

#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("this desktop has no print dialog")]
    NoSystemDialog,
    #[error("the print service of this computer is not running")]
    NoPrintService,
    #[error("the printer is no longer available")]
    PrinterGone,
    #[error("the printer does not accept documents at the moment")]
    PrinterRefusesJobs,
    #[error("the printer asks for a user name and password")]
    SignInRequired,
    #[error("the printer cannot print this kind of document")]
    FormatRefused,
    #[error("the print service does not answer")]
    NoAnswer,
    #[error("the connection to the print service broke off")]
    ConnectionLost(#[source] io::Error),
    #[error("the print service stopped the job: {0}")]
    Stopped(String),
    #[error("page {} cannot be drawn", .page + 1)]
    PageUnreadable { page: usize },
    #[error("there is no page to print")]
    NoPages,
    #[error("the file for the print service cannot be written: {0}")]
    Storage(#[source] io::Error),
    #[error("{0}")]
    Other(String),
}

#[derive(Debug)]
pub(crate) enum Interruption {
    Cancelled,
    Failed(Failure),
}

impl Job {
    pub fn new(document: Document, title: impl Into<String>) -> Self {
        Self {
            document,
            title: title.into(),
            current_page: 0,
            quarter_turns: 0,
            annotations: true,
            opened_with_password: false,
            author_allows_printing: true,
        }
    }

    pub fn hints(&self) -> Vec<Hint> {
        let restricted = (!self.author_allows_printing).then_some(Hint::AuthorRestrictsPrinting);
        let readable = self
            .opened_with_password
            .then_some(Hint::PrintedWithoutPassword);
        restricted.into_iter().chain(readable).collect()
    }

    pub fn pages(&self, pages: &Pages) -> Vec<usize> {
        pages.resolve(self.document.page_count(), self.current_page)
    }

    pub fn page_alone(&self, page: usize) -> Option<Document> {
        let composition = Composition {
            pages: vec![page],
            ..Composition::whole(self)
        };
        let bytes = composition
            .write(&self.document, Vec::new(), &Control::default())
            .ok()?;
        Document::from_bytes(bytes, None).ok()
    }

    pub(crate) fn page_size(&self, page: usize) -> Size {
        crate::compose::page_size(&self.document, page, self.quarter_turns)
    }

    pub(crate) fn chosen_pages(&self, pages: &Pages) -> Result<Vec<usize>, Failure> {
        let chosen = self.pages(pages);
        if chosen.is_empty() {
            Err(Failure::NoPages)
        } else {
            Ok(chosen)
        }
    }
}

impl SentJob {
    #[cfg(unix)]
    pub(crate) fn in_queue(queued: QueuedJob) -> Self {
        Self {
            queued: Some(queued),
        }
    }

    #[cfg(unix)]
    pub fn follow(&self, limit: Duration) -> Result<(), Failure> {
        self.queued
            .as_ref()
            .map_or(Ok(()), |queued| queued.follow(limit))
    }

    #[cfg(not(unix))]
    pub fn follow(&self, _limit: Duration) -> Result<(), Failure> {
        Ok(())
    }
}

impl Interruption {
    pub fn into_result(self) -> Result<Outcome, Failure> {
        match self {
            Self::Cancelled => Ok(Outcome::Cancelled),
            Self::Failed(failure) => Err(failure),
        }
    }
}

impl From<Cancelled> for Interruption {
    fn from(_: Cancelled) -> Self {
        Self::Cancelled
    }
}

impl From<Failure> for Interruption {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}
