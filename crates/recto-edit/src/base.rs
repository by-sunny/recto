use crate::annotation::{StoredAnnotation, objects_on_several_pages, read_page};
use crate::error::SaveError;
use crate::file::{FileStructure, StoredContent, StructureError};
use crate::form::{FieldId, Form, StoredField, read_form};
use crate::signature::{Signatures, read_signatures};
use recto_document::Document;
use recto_document::hayro_syntax::object::{Array, Dict, MaybeRef, Object, ObjectIdentifier};
use std::collections::HashSet;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, OnceLock};

const ANNOTATION_CONTENT_LIMIT: usize = 64 << 20;

pub(crate) struct Base {
    pub document: Document,
    pub password: Option<String>,
    annotations: Vec<OnceLock<Vec<StoredAnnotation>>>,
    annotation_budget: AtomicUsize,
    objects_on_several_pages: OnceLock<HashSet<ObjectIdentifier>>,
    form: OnceLock<Form>,
    signatures: OnceLock<Signatures>,
    structure: OnceLock<Result<FileStructure, StructureError>>,
}

impl Base {
    pub fn new(document: Document, password: Option<String>) -> Self {
        Self {
            annotations: (0..document.page_count())
                .map(|_| OnceLock::new())
                .collect(),
            document,
            password,
            annotation_budget: AtomicUsize::new(ANNOTATION_CONTENT_LIMIT),
            objects_on_several_pages: OnceLock::new(),
            form: OnceLock::new(),
            signatures: OnceLock::new(),
            structure: OnceLock::new(),
        }
    }

    pub fn bytes(&self) -> &[u8] {
        self.document.pdf().data().as_ref()
    }

    pub fn content(&self, appended: Vec<u8>) -> StoredContent {
        StoredContent {
            original: Arc::new(self.document.pdf().data().clone()),
            appended: Arc::from(appended),
        }
    }

    pub fn structure(&self) -> Result<&FileStructure, SaveError> {
        self.structure
            .get_or_init(|| {
                let password = self.password.as_deref().unwrap_or_default();
                FileStructure::inspect(self.document.pdf(), password)
            })
            .as_ref()
            .map_err(|error| (*error).into())
    }

    pub fn form(&self) -> &Form {
        self.form.get_or_init(|| read_form(&self.document))
    }

    pub fn field(&self, id: FieldId) -> Option<&StoredField> {
        self.form().fields.get(id.0)
    }

    pub fn signatures(&self) -> &Signatures {
        self.signatures
            .get_or_init(|| read_signatures(&self.document, self.form()))
    }

    pub fn page_object(&self, page: usize) -> Option<ObjectIdentifier> {
        let content = self.document.pdf().pages().get(page)?.raw();
        let id = content.obj_id()?;
        let stored = self.document.pdf().xref().get::<Dict<'_>>(id)?;
        std::ptr::eq(stored.data(), content.data()).then_some(id)
    }

    pub fn annotations(&self, page: usize) -> &[StoredAnnotation] {
        let Some(slot) = self.annotations.get(page) else {
            return &[];
        };
        slot.get_or_init(|| {
            let shared = self
                .objects_on_several_pages
                .get_or_init(|| objects_on_several_pages(&self.document));
            read_page(
                &self.document,
                page,
                shared,
                self.page_object(page).is_some(),
                &self.annotation_budget,
            )
        })
    }

    pub fn page_entries(&self, page: usize) -> Vec<MaybeRef<Object<'_>>> {
        self.document
            .pdf()
            .pages()
            .get(page)
            .and_then(|page| page.raw().get::<Array<'_>>("Annots"))
            .map(|annotations| annotations.raw_iter().collect())
            .unwrap_or_default()
    }
}
