#![allow(clippy::unwrap_used)]

mod common;

use common::documents::{Objects, PageShape, add_page, four_rotations};
use common::{area, open, saved};
use recto_edit::{
    AnnotationContent, ChangeKind, FieldKind, FormField, NewAnnotation, PermittedChanges,
    SignatureEffect,
};

fn signed(level: Option<u8>) -> Vec<u8> {
    let permissions = if level.is_some() {
        "/Perms << /DocMDP 4 0 R >>"
    } else {
        ""
    };
    let mut objects = Objects::starting_with_catalog(&format!(
        "/AcroForm << /SigFlags 3 /Fields [3 0 R] >> {permissions}"
    ));
    objects.add("<< /Type /Annot /Subtype /Widget /FT /Sig /T (approval) /V 4 0 R /Rect [0 0 0 0] /F 132 >>");
    let reference = level
        .map(|level| {
            format!("/Reference [<< /TransformMethod /DocMDP /TransformParams << /P {level} >> >>]")
        })
        .unwrap_or_default();
    objects.add(format!(
        "<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /Name (Erika Muster) /Reason (Contract) /M (D:20240229123456Z) /ByteRange [0 000 0000 0000] /Contents <00> {reference} >>"
    ));
    let page = add_page(&mut objects, &PageShape::PLAIN, "signed", "/Annots [3 0 R]");
    let mut file = objects.finish(&[page]);
    let range = b"/ByteRange [0 000 0000 0000]";
    let position = file
        .windows(range.len())
        .position(|part| part == range)
        .unwrap();
    let end = file.len();
    let filled = format!("/ByteRange [0 100 0200 {:04}]", end - 200);
    file[position..position + filled.len()].copy_from_slice(filled.as_bytes());
    file
}

#[test]
fn describes_the_signatures_of_a_document() {
    let session = open(&signed(None));
    let signatures = session.signatures();
    assert!(signatures.is_signed());
    let [signature] = signatures.signatures.as_slice() else {
        panic!("the document has one signature");
    };
    assert_eq!(signature.field_name, "approval");
    assert_eq!(signature.signer.as_deref(), Some("Erika Muster"));
    assert_eq!(signature.reason.as_deref(), Some("Contract"));
    assert!(signature.signed_at.is_some());
    assert!(signature.covers_whole_file);
    assert_eq!(
        session.fields()[0].kind,
        FieldKind::Signature { signed: true }
    );
    assert_eq!(
        signatures.effect_of(ChangeKind::Annotations),
        SignatureEffect::ReportedAsLaterChange
    );
}

#[test]
fn knows_which_changes_a_certification_permits() {
    let effects = |level| {
        let session = open(&signed(Some(level)));
        let signatures = session.signatures();
        (
            signatures.permitted_changes,
            signatures.effect_of(ChangeKind::FormFields),
            signatures.effect_of(ChangeKind::Annotations),
        )
    };
    let (breaks, reported) = (
        SignatureEffect::BreaksCertification,
        SignatureEffect::ReportedAsLaterChange,
    );
    assert_eq!(effects(1), (Some(PermittedChanges::None), breaks, breaks));
    assert_eq!(
        effects(2),
        (Some(PermittedChanges::FormFields), reported, breaks)
    );
    assert_eq!(
        effects(3),
        (
            Some(PermittedChanges::FormFieldsAndAnnotations),
            reported,
            reported
        )
    );
}

#[test]
fn unsigned_documents_need_no_warning() {
    let session = open(&four_rotations());
    assert!(!session.signatures().is_signed());
    assert_eq!(
        session.signatures().effect_of(ChangeKind::Annotations),
        SignatureEffect::None
    );
}

#[test]
fn the_signed_bytes_stay_untouched() {
    let source = signed(None);
    let mut session = open(&source);
    session
        .add_annotation(NewAnnotation::new(
            0,
            AnnotationContent::highlight([area(30.0, 50.0, 200.0, 64.0)]),
        ))
        .unwrap();
    let updated = saved(&session);
    assert_eq!(&updated[..source.len()], source);
    let reopened = open(&updated);
    assert!(!reopened.signatures().signatures[0].covers_whole_file);
}

#[test]
fn fields_locked_by_a_signature_cannot_be_filled() {
    let lock = |action: &str| {
        let mut objects =
            Objects::starting_with_catalog("/AcroForm << /Fields [3 0 R 4 0 R 5 0 R] >>");
        objects.add(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Sig /T (approval) /V << /Type /Sig >> /Lock << {action} /Fields [(person)] >> /Rect [0 0 0 0] >>"
        ));
        objects.add(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (person.name) /Rect [20 20 90 40] >>",
        );
        objects
            .add("<< /Type /Annot /Subtype /Widget /FT /Tx /T (personal) /Rect [20 50 90 70] >>");
        let page = add_page(
            &mut objects,
            &PageShape::PLAIN,
            "locked",
            "/Annots [3 0 R 4 0 R 5 0 R]",
        );
        open(&objects.finish(&[page]))
            .fields()
            .iter()
            .map(FormField::is_fillable)
            .collect::<Vec<_>>()
    };
    assert_eq!(lock("/Action /Include"), [false, false, true]);
    assert_eq!(lock("/Action /Exclude"), [false, true, false]);
    assert_eq!(lock("/Action /All"), [false, false, false]);
    assert_eq!(lock(""), [false, true, true]);
}
