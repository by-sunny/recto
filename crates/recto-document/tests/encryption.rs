use recto_document::{Document, OpenError};

const ENCRYPTED: &[u8] = include_bytes!("files/encrypted.pdf");

#[test]
fn asks_for_a_password_then_accepts_the_right_one() {
    let open = |password| Document::from_bytes(ENCRYPTED.to_vec(), password);
    assert!(matches!(open(None), Err(OpenError::PasswordRequired)));
    assert!(matches!(open(Some("wrong")), Err(OpenError::WrongPassword)));
    assert_eq!(open(Some("secret")).unwrap().page_count(), 1);
}
