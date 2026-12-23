use crate::geometry::{PageGeometry, PageSize};
use crate::limits::LONGEST_METADATA;
use crate::link::{Link, links_on};
use crate::outline::{OutlineItem, outline_of};
use crate::target::{NamedDestinations, PageIndices, collect_named_destinations};
use crate::text_string::decode_text_start;
use hayro_syntax::object::{Dict, ObjectIdentifier};
use hayro_syntax::{DecryptionError, LoadPdfError, Pdf, PdfData};
use std::path::Path;
use std::sync::{Arc, OnceLock};

#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("the document needs a password")]
    PasswordRequired,
    #[error("the password is wrong")]
    WrongPassword,
    #[error("the document uses an unsupported kind of encryption")]
    UnsupportedEncryption,
    #[error("the document is damaged or not a PDF")]
    Damaged,
    #[error("the document needs too much memory or time")]
    TooDemanding,
    #[error("the file could not be read")]
    Unreadable(#[from] std::io::Error),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
}

#[derive(Clone)]
pub struct Document {
    shared: Arc<Shared>,
}

struct Shared {
    pdf: Pdf,
    password: Option<Box<str>>,
    geometries: Vec<PageGeometry>,
    page_indices: OnceLock<PageIndices>,
    named_destinations: OnceLock<NamedDestinations>,
    is_settled: OnceLock<()>,
}

impl Document {
    pub fn open(path: &Path, password: Option<&str>) -> Result<Self, OpenError> {
        Self::from_bytes(std::fs::read(path)?, password)
    }

    pub fn from_bytes(bytes: Vec<u8>, password: Option<&str>) -> Result<Self, OpenError> {
        Self::from_data(bytes.into(), password)
    }

    pub fn from_data(data: PdfData, password: Option<&str>) -> Result<Self, OpenError> {
        let pdf = Pdf::new_with_password(data, password.unwrap_or_default())
            .map_err(|error| describe_failure(error, password.is_some()))?;
        let geometries: Vec<_> = pdf.pages().iter().map(PageGeometry::of).collect();
        if geometries.is_empty() {
            return Err(OpenError::Damaged);
        }
        Ok(Self {
            shared: Arc::new(Shared {
                pdf,
                password: password.map(Box::from),
                geometries,
                page_indices: OnceLock::new(),
                named_destinations: OnceLock::new(),
                is_settled: OnceLock::new(),
            }),
        })
    }

    pub fn revised(&self, bytes: Vec<u8>) -> Result<Self, OpenError> {
        Self::from_bytes(bytes, self.password())
    }

    pub fn reopened(&self) -> Result<Self, OpenError> {
        Self::from_data(self.pdf().data().clone(), self.password())
    }

    pub fn settle(&self) {
        self.shared
            .is_settled
            .get_or_init(|| self.pdf().objects().into_iter().for_each(drop));
    }

    pub fn password(&self) -> Option<&str> {
        self.shared.password.as_deref()
    }

    pub fn pdf(&self) -> &Pdf {
        &self.shared.pdf
    }

    pub fn page_count(&self) -> usize {
        self.shared.geometries.len()
    }

    pub fn geometry(&self, page: usize) -> Option<&PageGeometry> {
        self.shared.geometries.get(page)
    }

    pub fn page_size(&self, page: usize) -> Option<PageSize> {
        self.geometry(page).map(PageGeometry::size)
    }

    pub fn links(&self, page: usize) -> Vec<Link> {
        links_on(self, page)
    }

    pub fn outline(&self) -> Vec<OutlineItem> {
        outline_of(self)
    }

    pub fn metadata(&self) -> Metadata {
        let raw = self.pdf().metadata();
        let text = |value: &Option<Box<[u8]>>| {
            value
                .as_deref()
                .map(|value| decode_text_start(value, LONGEST_METADATA))
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        };
        Metadata {
            title: text(&raw.title),
            author: text(&raw.author),
            subject: text(&raw.subject),
            keywords: text(&raw.keywords),
            creator: text(&raw.creator),
            producer: text(&raw.producer),
        }
    }

    pub(crate) fn catalog(&self) -> Option<Dict<'_>> {
        let xref = self.pdf().xref();
        xref.get::<Dict<'_>>(xref.root_id())
    }

    pub(crate) fn page_index(&self, id: ObjectIdentifier) -> Option<usize> {
        self.shared
            .page_indices
            .get_or_init(|| {
                self.pdf()
                    .pages()
                    .iter()
                    .enumerate()
                    .filter_map(|(index, page)| Some((page.raw().obj_id()?, index)))
                    .collect()
            })
            .get(&id)
            .copied()
    }

    pub(crate) fn named_destinations(&self) -> &NamedDestinations {
        self.shared
            .named_destinations
            .get_or_init(|| collect_named_destinations(self))
    }
}

fn describe_failure(error: LoadPdfError, password_given: bool) -> OpenError {
    match error {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) if password_given => {
            OpenError::WrongPassword
        }
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => OpenError::PasswordRequired,
        LoadPdfError::Decryption(_) => OpenError::UnsupportedEncryption,
        LoadPdfError::Invalid => OpenError::Damaged,
    }
}
