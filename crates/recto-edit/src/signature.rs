use crate::form::Form;
use crate::time::parse_date;
use recto_document::hayro_syntax::object::{Array, Dict, Name, String as PdfString};
use recto_document::{Document, decode_text_string};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Signatures {
    pub signatures: Vec<Signature>,
    pub permitted_changes: Option<PermittedChanges>,
    pub has_usage_rights: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub field_name: String,
    pub signer: Option<String>,
    pub reason: Option<String>,
    pub signed_at: Option<SystemTime>,
    pub covers_whole_file: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermittedChanges {
    None,
    FormFields,
    FormFieldsAndAnnotations,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Annotations,
    FormFields,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureEffect {
    None,
    ReportedAsLaterChange,
    BreaksCertification,
}

impl Signatures {
    pub fn is_signed(&self) -> bool {
        !self.signatures.is_empty() || self.permitted_changes.is_some()
    }

    pub fn effect_of(&self, change: ChangeKind) -> SignatureEffect {
        if !self.is_signed() {
            return SignatureEffect::None;
        }
        match (self.permitted_changes, change) {
            (Some(PermittedChanges::None), _)
            | (Some(PermittedChanges::FormFields), ChangeKind::Annotations) => {
                SignatureEffect::BreaksCertification
            }
            _ => SignatureEffect::ReportedAsLaterChange,
        }
    }
}

pub(crate) fn read_signatures(document: &Document, form: &Form) -> Signatures {
    let xref = document.pdf().xref();
    let file_length = document.pdf().data().as_ref().len();
    let signatures = form
        .signature_fields
        .iter()
        .filter_map(|(name, field)| {
            let signature = xref.get::<Dict<'_>>(*field)?.get::<Dict<'_>>("V")?;
            Some(read_signature(name.clone(), &signature, file_length))
        })
        .collect();
    let permissions = xref
        .get::<Dict<'_>>(xref.root_id())
        .and_then(|catalog| catalog.get::<Dict<'_>>("Perms"));
    let certification = permissions
        .as_ref()
        .and_then(|permissions| permissions.get::<Dict<'_>>("DocMDP"));
    Signatures {
        signatures,
        permitted_changes: certification.map(|signature| permitted_changes(&signature)),
        has_usage_rights: permissions.is_some_and(|permissions| {
            permissions.contains_key("UR3") || permissions.contains_key("UR")
        }),
    }
}

fn read_signature(field_name: String, signature: &Dict<'_>, file_length: usize) -> Signature {
    let text = |key: &str| {
        signature
            .get::<PdfString<'_>>(key)
            .map(|text| decode_text_string(text.as_bytes()))
            .filter(|text| !text.trim().is_empty())
    };
    let covered_until = signature.get::<Array<'_>>("ByteRange").and_then(|range| {
        let numbers: Vec<usize> = range.iter::<usize>().take(4).collect();
        numbers.get(2)?.checked_add(*numbers.get(3)?)
    });
    Signature {
        field_name,
        signer: text("Name"),
        reason: text("Reason"),
        signed_at: text("M").and_then(|date| parse_date(&date)),
        covers_whole_file: covered_until == Some(file_length),
    }
}

fn permitted_changes(signature: &Dict<'_>) -> PermittedChanges {
    let level = signature
        .get::<Array<'_>>("Reference")
        .and_then(|references| {
            references
                .iter::<Dict<'_>>()
                .find(|reference| {
                    reference.get::<Name<'_>>("TransformMethod").as_deref() == Some(b"DocMDP")
                })?
                .get::<Dict<'_>>("TransformParams")?
                .get::<i32>("P")
        });
    match level {
        Some(1) => PermittedChanges::None,
        Some(3) => PermittedChanges::FormFieldsAndAnnotations,
        _ => PermittedChanges::FormFields,
    }
}
