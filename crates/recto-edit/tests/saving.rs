#![allow(clippy::unwrap_used)]

mod common;

use common::documents::{
    FormOptions, Objects, PageShape, add_page, annotated, form, four_rotations,
};
use common::{area, document, field, field_id, fixture, open, saved};
use recto_edit::recto_document::Document;
use recto_edit::recto_document::hayro_syntax::object::{Dict, ObjectIdentifier};
use recto_edit::{
    AnnotationContent, EditSession, FieldValue, FileState, NewAnnotation, SaveError, StorageError,
};
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

const ENCRYPTED: [(&str, &str); 5] = [
    ("encrypted-rc4-40.pdf", ""),
    ("encrypted-rc4-128.pdf", "secret"),
    ("encrypted-aes-128.pdf", "secret"),
    ("encrypted-aes-256.pdf", "secret"),
    ("encrypted-aes-256-r5.pdf", "secret"),
];

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("recto-edit-{}-{number}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str, content: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn highlight(page: usize) -> NewAnnotation {
    NewAnnotation::new(
        page,
        AnnotationContent::highlight([area(30.0, 50.0, 200.0, 64.0)]),
    )
    .with_comment("Zażółć (gęślą) \\ jaźń")
}

fn fill_name(session: &mut EditSession, name: &str) {
    let id = field_id(session, "person.name");
    session
        .set_field(id, FieldValue::Text(name.to_owned()))
        .unwrap();
}

fn passes_qpdf(file: &[u8], password: &str) {
    let folder = Folder::new("qpdf");
    let path = folder.file("checked.pdf", file);
    let Ok(output) = Command::new("qpdf")
        .arg("--check")
        .arg(format!("--password={password}"))
        .arg(&path)
        .output()
    else {
        return;
    };
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn check_update(original: &[u8], updated: &[u8]) {
    assert!(updated.len() > original.len());
    assert_eq!(&updated[..original.len()], original);
    passes_qpdf(updated, "");
}

#[test]
fn appends_to_every_kind_of_file_structure() {
    let sources = [
        form(&FormOptions::default()),
        fixture("object-streams.pdf"),
        fixture("linearized.pdf"),
        hybrid(),
    ];
    for source in sources {
        let mut session = open(&source);
        fill_name(&mut session, "Łukasz");
        session.add_annotation(highlight(0)).unwrap();
        let updated = saved(&session);
        check_update(&source, &updated);
        let ends_with_table = updated.windows(9).rposition(|part| part == b"trailer\n<")
            > updated.windows(9).rposition(|part| part == b"/Type /XR");
        let source_uses_table = source.windows(7).any(|part| part == b"trailer");
        assert_eq!(ends_with_table, source_uses_table);
        let reopened = open(&updated);
        assert_eq!(
            field(&reopened, "person.name").value,
            FieldValue::Text("Łukasz".to_owned())
        );
        assert_eq!(reopened.annotations(0).len(), 1);
    }
}

fn hybrid() -> Vec<u8> {
    let plain = form(&FormOptions::default());
    let table = plain
        .windows(6)
        .position(|part| part == b"\nxref\n")
        .unwrap()
        + 1;
    let count = document(&plain).pdf().len() + 1;
    let mut file = plain[..table].to_vec();
    let container = file.len();
    let hidden = "<< /Hidden (yes) >>";
    let members = format!("{} 0 ", count + 1);
    file.extend_from_slice(
        format!(
            "{count} 0 obj\n<< /Type /ObjStm /N 1 /First {} /Length {} >>\nstream\n{members}{hidden}\nendstream\nendobj\n",
            members.len(),
            members.len() + hidden.len()
        )
        .as_bytes(),
    );
    let stream = file.len();
    let mut rows = vec![2_u8];
    rows.extend_from_slice(&(count as u32).to_be_bytes());
    rows.push(0);
    file.extend_from_slice(
        format!(
            "{} 0 obj\n<< /Type /XRef /Size {} /W [1 4 1] /Index [{} 1] /Length {} >>\nstream\n",
            count + 2,
            count + 3,
            count + 1,
            rows.len()
        )
        .as_bytes(),
    );
    file.extend_from_slice(&rows);
    file.extend_from_slice(b"\nendstream\nendobj\n");
    let start = file.len();
    let old_table = String::from_utf8(plain[table..].to_vec()).unwrap();
    let (entries, trailer) = old_table.split_once("trailer\n<<").unwrap();
    let (trailer, _) = trailer.split_once("startxref").unwrap();
    let trailer = trailer.replacen(
        &format!("/Size {count}"),
        &format!("/Size {}", count + 3),
        1,
    );
    file.extend_from_slice(
        format!(
            "{entries}{count} 3\n{container:010} 00000 n \n0000000000 00000 f \n{stream:010} 00000 n \ntrailer\n<< /XRefStm {stream}{trailer}startxref\n{start}\n%%EOF\n"
        )
        .as_bytes(),
    );
    file
}

#[test]
fn objects_hidden_in_a_hybrid_file_stay_reachable() {
    let source = hybrid();
    passes_qpdf(&source, "");
    let hidden = ObjectIdentifier::new(document(&source).pdf().len() as u32 - 1, 0);
    let is_reachable = |bytes: &[u8]| {
        document(bytes)
            .pdf()
            .xref()
            .get::<Dict<'_>>(hidden)
            .is_some_and(|dictionary| dictionary.contains_key("Hidden"))
    };
    assert!(is_reachable(&source));
    let mut session = open(&source);
    session.add_annotation(highlight(0)).unwrap();
    assert!(is_reachable(&saved(&session)));
}

#[test]
fn encrypted_files_stay_encrypted_and_readable() {
    for (name, password) in ENCRYPTED {
        let source = fixture(name);
        for password in [password, "owner"] {
            let opened = Document::from_bytes(source.clone(), Some(password)).unwrap();
            let mut session = EditSession::new(opened);
            fill_name(&mut session, "Vertraulich");
            session.add_annotation(highlight(0)).unwrap();
            let updated = saved(&session);
            assert_eq!(&updated[..source.len()], source);
            passes_qpdf(&updated, password);
            assert!(!updated.windows(11).any(|part| part == b"Vertraulich"));
            let reopened = Document::from_bytes(updated, Some(password)).unwrap();
            let reopened = EditSession::new(reopened);
            assert_eq!(
                field(&reopened, "person.name").value,
                FieldValue::Text("Vertraulich".to_owned()),
                "{name}"
            );
            assert_eq!(
                reopened.annotations(0)[0].comment,
                "Zażółć (gęślą) \\ jaźń",
                "{name}"
            );
        }
    }
}

#[test]
fn writes_with_the_key_that_the_document_brings_along() {
    let source = fixture("encrypted-aes-256.pdf");
    let opened = Document::from_bytes(source, Some("secret")).unwrap();
    let mut session = EditSession::new(opened);
    session.check_writable().unwrap();
    session.add_annotation(highlight(0)).unwrap();
    let shown = session.snapshot().document().unwrap();
    assert_eq!(shown.password(), Some("secret"));
    let written = session.snapshot().to_bytes().unwrap();
    assert!(Document::from_bytes(written.clone(), None).is_err());
    let reopened = Document::from_bytes(written, Some("secret")).unwrap();
    assert_eq!(EditSession::new(reopened).annotations(0).len(), 1);
}

#[test]
fn reads_what_the_author_permits() {
    let permissions = |name: &str, password: &str| {
        let opened = Document::from_bytes(fixture(name), Some(password)).unwrap();
        EditSession::new(opened).permissions().unwrap()
    };
    let user = permissions("encrypted-aes-256.pdf", "secret");
    assert!(!user.annotate && !user.fill_forms && user.print && !user.opened_as_owner);
    let owner = permissions("encrypted-aes-256.pdf", "owner");
    assert!(owner.annotate && owner.fill_forms && owner.opened_as_owner);
    assert!(permissions("encrypted-aes-128.pdf", "secret").annotate);
    assert!(open(&four_rotations()).permissions().unwrap().annotate);
}

#[test]
fn repeated_saves_replace_the_own_update_instead_of_piling_up() {
    let folder = Folder::new("repeated");
    let source = form(&FormOptions::default());
    let path = folder.file("form.pdf", &source);
    let document = Document::open(&path, None).unwrap();
    let mut session = EditSession::new(document).stored_at(&path);
    let mut sizes = Vec::new();
    for name in ["Ada", "Bea", "Cem"] {
        fill_name(&mut session, name);
        assert!(session.has_unsaved_changes());
        session.save().unwrap();
        assert!(!session.has_unsaved_changes());
        let content = std::fs::read(&path).unwrap();
        check_update(&source, &content);
        let reopened = open(&content);
        assert_eq!(
            field(&reopened, "person.name").value,
            FieldValue::Text(name.to_owned())
        );
        sizes.push(content.len());
    }
    assert_eq!(sizes[0], sizes[1]);
    assert_eq!(sizes[1], sizes[2]);
    assert_eq!(folder.names(), ["form.pdf"]);
}

#[test]
fn later_sessions_append_to_earlier_ones() {
    let mut content = annotated();
    for round in 0..4 {
        let mut session = open(&content);
        session.add_annotation(highlight(0)).unwrap();
        let updated = saved(&session);
        check_update(&content, &updated);
        content = updated;
        assert_eq!(open(&content).annotations(0).len(), 8 + round);
    }
}

#[test]
fn undoing_everything_after_a_save_restores_the_original_bytes() {
    let folder = Folder::new("undo");
    let source = four_rotations();
    let path = folder.file("rotations.pdf", &source);
    let mut session =
        EditSession::new(Document::open(&path, None).unwrap()).stored_at(path.clone());
    session.add_annotation(highlight(0)).unwrap();
    session.add_annotation(highlight(1)).unwrap();
    session.save().unwrap();
    session.undo();
    assert!(session.has_unsaved_changes());
    session.save().unwrap();
    let content = std::fs::read(&path).unwrap();
    assert_eq!(open(&content).annotations(0).len(), 1);
    assert_eq!(open(&content).annotations(1).len(), 0);
    session.undo();
    session.save().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), source);
    session.redo();
    session.redo();
    session.save().unwrap();
    assert_eq!(open(&std::fs::read(&path).unwrap()).annotations(1).len(), 1);
}

#[test]
fn late_and_overlapping_saves_never_bring_back_an_older_state() {
    let folder = Folder::new("overlapping");
    let path = folder.file("rotations.pdf", &four_rotations());
    let mut session =
        EditSession::new(Document::open(&path, None).unwrap()).stored_at(path.clone());
    session.add_annotation(highlight(0)).unwrap();
    let older = session.snapshot();
    session.add_annotation(highlight(1)).unwrap();
    let newer = session.snapshot();
    session.add_annotation(highlight(2)).unwrap();

    let newer = newer.save().unwrap();
    let older = older.save().unwrap();
    let content = std::fs::read(&path).unwrap();
    assert_eq!(open(&content).annotations(1).len(), 1);
    session.mark_saved(newer);
    session.mark_saved(older);
    assert!(session.has_unsaved_changes());
    session.undo();
    assert!(!session.has_unsaved_changes());
    assert_eq!(session.file_state(), Some(FileState::Unchanged));

    session.redo();
    let snapshots: Vec<_> = (0..8).map(|_| session.snapshot()).collect();
    std::thread::scope(|scope| {
        for snapshot in &snapshots {
            scope.spawn(|| snapshot.save().map(|_| ()).unwrap());
        }
    });
    assert_eq!(open(&std::fs::read(&path).unwrap()).annotations(2).len(), 1);
}

#[test]
fn notices_changes_by_other_programs() {
    let folder = Folder::new("foreign");
    let source = four_rotations();
    let path = folder.file("rotations.pdf", &source);
    let mut session =
        EditSession::new(Document::open(&path, None).unwrap()).stored_at(path.clone());
    session.add_annotation(highlight(0)).unwrap();
    assert_eq!(session.file_state(), Some(FileState::Unchanged));

    let mut foreign = source.clone();
    foreign[source.len() - 2] = b' ';
    std::fs::write(&path, &foreign).unwrap();
    assert_eq!(session.file_state(), Some(FileState::Changed));
    assert!(matches!(session.save(), Err(SaveError::ChangedOnDisk)));
    assert_eq!(std::fs::read(&path).unwrap(), foreign);
    assert!(session.has_unsaved_changes());

    std::fs::remove_file(&path).unwrap();
    assert_eq!(session.file_state(), Some(FileState::Missing));
    assert!(matches!(session.save(), Err(SaveError::Missing)));

    session.save_as(&path).unwrap();
    assert_eq!(session.file_state(), Some(FileState::Unchanged));
    std::fs::write(&path, &source).unwrap();
    assert_eq!(session.file_state(), Some(FileState::Changed));
}

#[test]
fn never_overwrites_a_foreign_change_that_kept_size_and_time() {
    let folder = Folder::new("same-stamp");
    let source = four_rotations();
    let path = folder.file("rotations.pdf", &source);
    let long_ago = SystemTime::now() - Duration::from_secs(3600);
    let set_time = || {
        let file = File::options().write(true).open(&path).unwrap();
        file.set_modified(long_ago).unwrap();
    };
    set_time();
    let mut session = EditSession::new(Document::open(&path, None).unwrap()).stored_at(&path);
    session.add_annotation(highlight(0)).unwrap();
    assert_eq!(session.file_state(), Some(FileState::Unchanged));

    let mut foreign = source.clone();
    foreign[source.len() - 2] = b' ';
    std::fs::write(&path, &foreign).unwrap();
    set_time();
    assert!(matches!(session.save(), Err(SaveError::ChangedOnDisk)));
    assert_eq!(std::fs::read(&path).unwrap(), foreign);
}

#[test]
fn saving_under_another_name_leaves_the_original_alone() {
    let folder = Folder::new("rename");
    let source = four_rotations();
    let path = folder.file("first.pdf", &source);
    let other = folder.0.join("second.pdf");
    let mut session = EditSession::new(Document::open(&path, None).unwrap()).stored_at(&path);
    session.add_annotation(highlight(0)).unwrap();
    session.save_as(&other).unwrap();
    assert_eq!(session.path(), Some(other.as_path()));
    assert_eq!(std::fs::read(&path).unwrap(), source);
    check_update(&source, &std::fs::read(&other).unwrap());
    session.add_annotation(highlight(1)).unwrap();
    session.save().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), source);
    assert!(matches!(
        EditSession::new(document(&source)).save(),
        Err(SaveError::NoFile)
    ));
    let missing_folder = folder.0.join("nowhere/third.pdf");
    assert!(matches!(
        session.save_as(&missing_folder),
        Err(SaveError::Storage(StorageError::FolderNotWritable))
    ));
}

fn session_at(path: &Path) -> EditSession {
    let mut session = EditSession::new(Document::open(path, None).unwrap()).stored_at(path);
    session.add_annotation(highlight(0)).unwrap();
    session
}

#[test]
fn saves_while_another_program_reads_the_file() {
    let folder = Folder::new("watched");
    let path = folder.file("watched.pdf", &four_rotations());
    let mut session = session_at(&path);
    let mut other_program = File::open(&path).unwrap();
    session.save().unwrap();
    let mut seen = Vec::new();
    other_program.read_to_end(&mut seen).unwrap();
    assert_eq!(seen, four_rotations());
    check_update(&seen, &std::fs::read(&path).unwrap());
    assert_eq!(folder.names(), ["watched.pdf"]);
}

#[cfg(unix)]
mod on_unix {
    use super::*;
    use std::fs::Permissions;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn mode_of(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn keeps_permissions() {
        let folder = Folder::new("permissions");
        for mode in [0o600, 0o640, 0o664] {
            let path = folder.file("private.pdf", &four_rotations());
            std::fs::set_permissions(&path, Permissions::from_mode(mode)).unwrap();
            let mut session = session_at(&path);
            session.save().unwrap();
            assert_eq!(mode_of(&path), mode);
            let copy = folder.0.join(format!("copy-{mode:o}.pdf"));
            session.save_as(&copy).unwrap();
            assert_eq!(mode_of(&copy), mode);
        }
    }

    #[test]
    fn respects_write_protection() {
        let folder = Folder::new("protected");
        let path = folder.file("protected.pdf", &four_rotations());
        std::fs::set_permissions(&path, Permissions::from_mode(0o444)).unwrap();
        let mut session = session_at(&path);
        assert!(matches!(
            session.save(),
            Err(SaveError::Storage(StorageError::WriteProtected))
        ));
        assert_eq!(std::fs::read(&path).unwrap(), four_rotations());
        assert_eq!(folder.names(), ["protected.pdf"]);
    }

    #[test]
    fn writes_through_symbolic_links() {
        let folder = Folder::new("links");
        let target = folder.file("target.pdf", &four_rotations());
        let link = folder.0.join("link.pdf");
        symlink(&target, &link).unwrap();
        session_at(&link).save().unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert!(std::fs::read(&target).unwrap().len() > four_rotations().len());
    }
}

#[test]
fn a_folder_as_target_is_not_mistaken_for_a_protected_file() {
    let folder = Folder::new("directory");
    let path = folder.file("kept.pdf", &four_rotations());
    let target = folder.0.join("a folder.pdf");
    std::fs::create_dir(&target).unwrap();
    let mut session = session_at(&path);
    assert!(matches!(
        session.save_as(&target),
        Err(SaveError::Storage(StorageError::Failed(error)))
            if error.kind() == ErrorKind::IsADirectory
    ));
    assert!(target.is_dir());
    assert_eq!(std::fs::read(&path).unwrap(), four_rotations());
}

#[test]
fn accepts_files_without_a_final_line_end() {
    let mut source = four_rotations();
    while source.ends_with(b"\n") {
        source.pop();
    }
    let mut session = open(&source);
    session.add_annotation(highlight(0)).unwrap();
    check_update(&source, &saved(&session));
}

#[test]
fn writes_offsets_from_the_header_when_something_comes_before_it() {
    let source = [b"HTTP junk\r\n\r\n".to_vec(), four_rotations()].concat();
    let mut session = open(&source);
    session.add_annotation(highlight(3)).unwrap();
    let updated = saved(&session);
    check_update(&source, &updated);
    assert_eq!(open(&updated).annotations(3).len(), 1);
}

#[test]
fn repairs_the_cross_references_of_damaged_files() {
    let intact = form(&FormOptions::default());
    let text = String::from_utf8_lossy(&intact).into_owned();
    let table = text.rfind("xref\n0").unwrap();
    let without_table = intact[..table].to_vec();
    let mut wrong_start = intact.clone();
    let start = text.rfind("startxref\n").unwrap() + 10;
    wrong_start[start] = b'9';
    let shifted = {
        let content = intact.iter().position(|byte| *byte == b'\n').unwrap() + 1;
        let mut shifted = intact.clone();
        shifted.splice(content..content, *b"%inserted later\n");
        shifted
    };
    for damaged in [without_table, wrong_start, shifted] {
        let mut session = open(&damaged);
        fill_name(&mut session, "Ada");
        let updated = saved(&session);
        check_update(&damaged, &updated);
        assert_eq!(
            field(&open(&updated), "person.name").value,
            FieldValue::Text("Ada".to_owned())
        );
    }
}

#[test]
fn repairs_damaged_files_with_object_streams() {
    let mut damaged = fixture("object-streams.pdf");
    let start = damaged
        .windows(9)
        .rposition(|part| part == b"startxref")
        .unwrap();
    damaged.truncate(start);
    damaged.extend_from_slice(b"startxref\n7\n%%EOF\n");
    let mut session = open(&damaged);
    fill_name(&mut session, "Ada");
    let updated = saved(&session);
    check_update(&damaged, &updated);
    assert_eq!(open(&updated).fields().len(), 11);
}

#[test]
fn repairs_damaged_encrypted_files() {
    for (name, password) in ENCRYPTED {
        let mut damaged = fixture(name);
        let start = damaged
            .windows(9)
            .rposition(|part| part == b"startxref")
            .unwrap();
        damaged.truncate(start);
        let opened = Document::from_bytes(damaged.clone(), Some(password)).unwrap();
        let mut session = EditSession::new(opened);
        fill_name(&mut session, "Ada");
        let updated = saved(&session);
        assert_eq!(&updated[..damaged.len()], damaged, "{name}");
        passes_qpdf(&updated, password);
    }
}

#[test]
fn keeps_the_generation_of_changed_objects() {
    let mut objects = Objects::starting_with_catalog("");
    let page = add_page(&mut objects, &PageShape::PLAIN, "generations", "");
    let mut source = objects.finish(&[page]);
    let start = source.len();
    let text = String::from_utf8_lossy(&source).into_owned();
    let body = text.split(&format!("{page} 0 obj\n")).nth(1).unwrap();
    let body = body.split("\nendobj").next().unwrap().to_owned();
    let previous = text
        .rsplit("startxref\n")
        .next()
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .to_owned();
    source.extend_from_slice(format!("{page} 3 obj\n{body}\nendobj\n").as_bytes());
    source.extend_from_slice(
        format!("2 0 obj\n<< /Type /Pages /Count 1 /Kids [{page} 3 R] >>\nendobj\n").as_bytes(),
    );
    let pages_start = start + format!("{page} 3 obj\n{body}\nendobj\n").len();
    let table = source.len();
    source.extend_from_slice(
        format!(
            "xref\n2 1\n{pages_start:010} 00000 n \n{page} 1\n{start:010} 00003 n \ntrailer\n<< /Size {} /Root 1 0 R /Prev {previous} >>\nstartxref\n{table}\n%%EOF\n",
            page + 1
        )
        .as_bytes(),
    );
    let mut session = open(&source);
    session.add_annotation(highlight(0)).unwrap();
    let updated = saved(&session);
    check_update(&source, &updated);
    let appended = String::from_utf8_lossy(&updated[source.len()..]).into_owned();
    assert!(appended.contains(&format!("{page} 3 obj")));
    assert_eq!(open(&updated).annotations(0).len(), 1);
}

fn with_section(mut file: Vec<u8>, objects: &[(u32, &str)], freed: &[u32]) -> Vec<u8> {
    let text = String::from_utf8_lossy(&file).into_owned();
    let previous = text.rsplit("startxref\n").next().unwrap();
    let previous = previous.lines().next().unwrap().to_owned();
    let mut table = String::from("xref\n");
    for (number, body) in objects {
        table.push_str(&format!("{number} 1\n{:010} 00000 n \n", file.len()));
        file.extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    for number in freed {
        table.push_str(&format!("{number} 1\n0000000000 00001 f \n"));
    }
    let start = file.len();
    file.extend_from_slice(
        format!(
            "{table}trailer\n<< /Size 400 /Root 1 0 R /Prev {previous} >>\nstartxref\n{start}\n%%EOF\n"
        )
        .as_bytes(),
    );
    file
}

#[test]
fn replaces_a_very_long_chain_of_sections_and_keeps_deleted_objects_deleted() {
    let mut source = with_section(four_rotations(), &[(300, "(deleted later)")], &[]);
    source = with_section(source, &[], &[300]);
    for round in 0..210 {
        source = with_section(source, &[(301, &format!("(round {round})"))], &[]);
    }
    let mut session = open(&source);
    session.add_annotation(highlight(0)).unwrap();
    let updated = saved(&session);
    check_update(&source, &updated);
    let appended = String::from_utf8_lossy(&updated[source.len()..]).into_owned();
    assert!(!appended.contains("/Prev"));
    let result = document(&updated);
    let exists = |number| {
        result
            .pdf()
            .xref()
            .get::<recto_document::hayro_syntax::object::Object<'_>>(ObjectIdentifier::new(
                number, 0,
            ))
            .is_some()
    };
    assert!(exists(301) && !exists(300));
}

#[test]
fn repairs_files_with_an_unfinished_stream_without_losing_objects() {
    let intact = four_rotations();
    let end = intact
        .windows(9)
        .position(|part| part == b"endstream")
        .unwrap();
    let mut damaged = intact.clone();
    damaged[end + 8] = b'x';
    let table = damaged
        .windows(9)
        .rposition(|part| part == b"startxref")
        .unwrap();
    damaged.truncate(table);
    let before = document(&damaged);
    let contents = |document: &Document| -> Vec<usize> {
        document
            .pdf()
            .pages()
            .iter()
            .map(|page| page.page_stream().map_or(0, <[u8]>::len))
            .collect()
    };
    let mut session = open(&damaged);
    session.add_annotation(highlight(3)).unwrap();
    let updated = saved(&session);
    assert_eq!(contents(&document(&updated))[1..], contents(&before)[1..]);
    assert!(contents(&before)[1..].iter().all(|length| *length > 0));
}

#[test]
fn moves_to_a_stream_section_if_a_lost_object_is_compressed() {
    let hybrid = hybrid();
    let hidden = document(&hybrid).pdf().len() as u32 - 1;
    let broken = with_section(hybrid, &[], &[]);
    let start = broken
        .windows(5)
        .rposition(|part| part == b"xref\n")
        .unwrap();
    let start = broken[..start]
        .windows(5)
        .rposition(|part| part == b"xref\n")
        .unwrap();
    let mut source = broken.clone();
    source.splice(
        start + 5..start + 5,
        format!("{hidden} 1\n0000000020 00000 n \n").into_bytes(),
    );
    let mut session = open(&source);
    session.add_annotation(highlight(0)).unwrap();
    let updated = saved(&session);
    passes_qpdf(&updated, "");
    let result = document(&updated);
    let hidden = ObjectIdentifier::new(hidden, 0);
    let found = result.pdf().xref().get::<Dict<'_>>(hidden);
    assert!(found.is_some_and(|dictionary| dictionary.contains_key("Hidden")));
}
