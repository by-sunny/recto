use recto_document::{Document, OpenError};

const ENCRYPTED: &[u8] = include_bytes!("files/encrypted.pdf");

#[test]
fn asks_for_a_password_then_accepts_the_right_one() {
    let open = |password| Document::from_bytes(ENCRYPTED.to_vec(), password);
    assert!(matches!(open(None), Err(OpenError::PasswordRequired)));
    assert!(matches!(open(Some("wrong")), Err(OpenError::WrongPassword)));
    assert_eq!(open(Some("secret")).unwrap().page_count(), 1);
}

#[test]
fn a_document_keeps_its_password_for_later_versions() {
    let document = Document::from_bytes(ENCRYPTED.to_vec(), Some("secret")).unwrap();
    assert_eq!(document.password(), Some("secret"));
    let revised = document.revised(ENCRYPTED.to_vec()).unwrap();
    assert_eq!(revised.page_count(), 1);
    assert_eq!(revised.password(), Some("secret"));
}
