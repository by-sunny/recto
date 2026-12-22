use crate::file::{EncryptionError, NestedTooDeeply, StorageError, StructureError, UpdateTooLarge};
use recto_document::OpenError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("the page does not exist")]
    UnknownPage,
    #[error("the page cannot be changed")]
    PageNotEditable,
    #[error("the annotation does not exist")]
    UnknownAnnotation,
    #[error("the annotation is protected against this change")]
    NotAllowed,
    #[error("the position or size is not usable")]
    InvalidGeometry,
    #[error("this kind of annotation cannot be created")]
    UnsupportedContent,
    #[error("the form field does not exist")]
    UnknownField,
    #[error("the form field cannot be filled in")]
    NotFillable,
    #[error("the value does not fit this kind of form field")]
    InvalidValue,
    #[error("the text is longer than the {limit} characters the form field allows")]
    TooLong { limit: usize },
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("the document has not been stored in a file yet")]
    NoFile,
    #[error("the file was changed by another program")]
    ChangedOnDisk,
    #[error("the file no longer exists")]
    Missing,
    #[error("the changes cannot be encrypted: {0}")]
    Encryption(#[from] EncryptionError),
    #[error("the document is too damaged to add changes to it")]
    Damaged,
    #[error("the document would become too large")]
    TooLarge,
    #[error("the finished document could not be opened again")]
    Unverified,
    #[error(transparent)]
    Storage(#[from] StorageError),
}

impl From<StructureError> for SaveError {
    fn from(error: StructureError) -> Self {
        match error {
            StructureError::Encryption(error) => Self::Encryption(error),
            StructureError::Damaged => Self::Damaged,
        }
    }
}

impl From<NestedTooDeeply> for SaveError {
    fn from(_: NestedTooDeeply) -> Self {
        Self::Damaged
    }
}

impl From<UpdateTooLarge> for SaveError {
    fn from(_: UpdateTooLarge) -> Self {
        Self::TooLarge
    }
}

impl From<OpenError> for SaveError {
    fn from(_: OpenError) -> Self {
        Self::Unverified
    }
}
