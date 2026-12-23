use crate::identity::Digested;
use crate::packing::{seal, unseal};
use recto_text::RecognizedLine;
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

const READING_METHOD: u32 = 1;
const EXTENSION: &str = "page";
const LARGEST_FILE: u64 = 4 * 1024 * 1024;
const LARGEST_FOLDER: u64 = 64 * 1024 * 1024;
const MOST_FILES: usize = 20_000;
const SAVES_BETWEEN_CLEANINGS: u32 = 50;

#[derive(Debug)]
pub(crate) struct Store {
    folder: PathBuf,
    saves: AtomicU32,
    temporary: AtomicU64,
    largest_folder: u64,
    times_forgotten: AtomicU64,
    changing: Mutex<()>,
}

pub fn usual_folder() -> Option<PathBuf> {
    let variable = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let base = if cfg!(windows) {
        variable("LOCALAPPDATA")?.join("Recto").join("Cache")
    } else if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library/Caches/Recto")
    } else {
        variable("XDG_CACHE_HOME")
            .or_else(|| Some(variable("HOME")?.join(".cache")))?
            .join("recto")
    };
    Some(base.join("recognized-text"))
}

impl Store {
    pub(crate) fn at(folder: PathBuf) -> Self {
        Self {
            folder,
            saves: AtomicU32::new(0),
            temporary: AtomicU64::new(0),
            largest_folder: LARGEST_FOLDER,
            times_forgotten: AtomicU64::new(0),
            changing: Mutex::default(),
        }
    }

    pub(crate) fn times_forgotten(&self) -> u64 {
        self.times_forgotten.load(Ordering::Acquire)
    }

    pub(crate) fn forget_open_documents(&self) {
        self.times_forgotten.fetch_add(1, Ordering::AcqRel);
    }

    fn change(&self) -> MutexGuard<'_, ()> {
        self.changing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn path_of(&self, identity: &Digested) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(READING_METHOD.to_le_bytes());
        hasher.update(identity);
        let digest = hasher.finalize();
        let name: String = digest[..20]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        self.folder.join(name).with_extension(EXTENSION)
    }

    pub(crate) fn load(&self, identity: &Digested) -> Option<Vec<RecognizedLine>> {
        let path = self.path_of(identity);
        let mut bytes = Vec::new();
        let file = File::open(&path).ok()?;
        file.take(LARGEST_FILE + 1).read_to_end(&mut bytes).ok()?;
        let lines = unseal(&bytes);
        if lines.is_none() {
            let _ = fs::remove_file(&path);
        } else if let Ok(file) = OpenOptions::new().append(true).open(&path) {
            let _ = file.set_modified(SystemTime::now());
        }
        lines
    }

    pub(crate) fn save_unless_forgotten_since(
        &self,
        times_forgotten: u64,
        identity: &Digested,
        lines: &[RecognizedLine],
    ) -> io::Result<()> {
        let _changing = self.change();
        if self.times_forgotten() != times_forgotten {
            return Ok(());
        }
        self.save(identity, lines)
    }

    fn save(&self, identity: &Digested, lines: &[RecognizedLine]) -> io::Result<()> {
        let bytes = seal(lines);
        if bytes.len() as u64 > LARGEST_FILE {
            return Ok(());
        }
        create_private_folder(&self.folder)?;
        let saves = self.saves.fetch_add(1, Ordering::Relaxed);
        if saves.is_multiple_of(SAVES_BETWEEN_CLEANINGS) {
            self.clean()?;
        }
        let number = self.temporary.fetch_add(1, Ordering::Relaxed);
        let temporary = self
            .folder
            .join(format!("{}-{number}.new", std::process::id()));
        let written = private_file(&temporary).and_then(|mut file| file.write_all(&bytes));
        let moved = written.and_then(|()| fs::rename(&temporary, self.path_of(identity)));
        if moved.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        moved
    }

    fn clean(&self) -> io::Result<()> {
        let mut files = Vec::new();
        let mut total = 0;
        for entry in fs::read_dir(&self.folder)?.flatten() {
            let path = entry.path();
            let Ok(details) = entry.metadata() else {
                continue;
            };
            let changed = details.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if !details.is_file() {
                continue;
            }
            if path.extension() == Some(OsStr::new(EXTENSION)) {
                total += details.len();
                files.push((changed, details.len(), path));
            } else if path.extension() == Some(OsStr::new("new")) && is_abandoned(changed) {
                let _ = fs::remove_file(&path);
            }
        }
        if total <= self.largest_folder && files.len() <= MOST_FILES {
            return Ok(());
        }
        files.sort();
        let mut count = files.len();
        for (_, length, path) in files {
            if total <= self.largest_folder / 4 * 3 && count <= MOST_FILES / 4 * 3 {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total -= length;
                count -= 1;
            }
        }
        Ok(())
    }

    pub(crate) fn clear(&self) -> io::Result<()> {
        let _changing = self.change();
        let mut outcome = Ok(());
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let extension = path.extension();
            if extension == Some(OsStr::new(EXTENSION)) || extension == Some(OsStr::new("new")) {
                match fs::remove_file(&path) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => outcome = Err(error),
                    _ => {}
                }
            }
        }
        outcome
    }
}

fn is_abandoned(changed: SystemTime) -> bool {
    changed
        .elapsed()
        .is_ok_and(|age| age > std::time::Duration::from_secs(3_600))
}

#[cfg(unix)]
fn create_private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
}

#[cfg(not(unix))]
fn create_private_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)
}

#[cfg(unix)]
fn private_file(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn private_file(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_document::PagePoint;
    use recto_text::RecognizedCharacter;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("recto-ocr-store-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn lines(text: &str) -> Vec<RecognizedLine> {
        vec![RecognizedLine {
            origin: PagePoint { x: 50.5, y: 100.25 },
            direction: (1.0, 0.0),
            size: 12.0,
            characters: text
                .chars()
                .enumerate()
                .map(|(index, value)| RecognizedCharacter {
                    value,
                    start: index as f32 * 6.0,
                    end: index as f32 * 6.0 + 5.5,
                    certainty: 1.0,
                    alternatives: [Some('ß'), None],
                })
                .collect(),
        }]
    }

    #[test]
    fn lines_survive_being_stored() {
        let folder = Folder::new("round");
        let store = Store::at(folder.0.clone());
        let identity = [7; 32];
        assert_eq!(store.load(&identity), None);
        store.save(&identity, &lines("Größe 中 ≈ 5")).unwrap();
        assert_eq!(store.load(&identity), Some(lines("Größe 中 ≈ 5")));
        assert_eq!(store.load(&[8; 32]), None);
        store.save(&identity, &[]).unwrap();
        assert_eq!(store.load(&identity), Some(Vec::new()));
        store.clear().unwrap();
        assert_eq!(store.load(&identity), None);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    }

    #[test]
    fn documents_that_were_open_while_forgetting_leave_nothing() {
        let folder = Folder::new("forgotten");
        let store = Store::at(folder.0.clone());
        let before = store.times_forgotten();
        let save = |opened: u64, page: u8| {
            let lines = lines("geheim");
            store
                .save_unless_forgotten_since(opened, &[page; 32], &lines)
                .unwrap();
        };
        save(before, 1);
        assert!(store.load(&[1; 32]).is_some());
        store.forget_open_documents();
        store.clear().unwrap();
        save(before, 2);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
        save(store.times_forgotten(), 3);
        assert!(store.load(&[3; 32]).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_the_stored_text() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("private");
        let store = Store::at(folder.0.clone());
        store.save(&[1; 32], &lines("geheim")).unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&folder.0), 0o700);
        assert_eq!(mode(&store.path_of(&[1; 32])), 0o600);
    }

    #[test]
    fn damaged_files_are_removed_and_never_believed() {
        let folder = Folder::new("damage");
        let store = Store::at(folder.0.clone());
        let identity = [3; 32];
        store.save(&identity, &lines("Text auf der Seite")).unwrap();
        let path = store.path_of(&identity);
        let whole = fs::read(&path).unwrap();
        for position in 0..whole.len() {
            let mut damaged = whole.clone();
            damaged[position] ^= 0x11;
            assert_eq!(unseal(&damaged), None, "{position}");
            assert_eq!(unseal(&whole[..position]), None, "{position}");
        }
        fs::write(&path, &whole[..whole.len() / 2]).unwrap();
        assert_eq!(store.load(&identity), None);
        assert!(!path.exists());
    }

    #[test]
    fn the_folder_stays_within_its_limit() {
        let folder = Folder::new("limit");
        let mut store = Store::at(folder.0.clone());
        let one = seal(&lines("Seite")).len() as u64;
        store.largest_folder = one * 10;
        for page in 0..30_u8 {
            store.save(&[page; 32], &lines("Seite")).unwrap();
            let old = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(u64::from(page));
            let file = OpenOptions::new()
                .append(true)
                .open(store.path_of(&[page; 32]));
            file.unwrap().set_modified(old).unwrap();
        }
        fs::write(folder.0.join("foreign.txt"), "stays").unwrap();
        store.clean().unwrap();
        let kept: Vec<u8> = (0..30)
            .filter(|&page| store.path_of(&[page; 32]).exists())
            .collect();
        assert_eq!(kept, (23..30).collect::<Vec<u8>>());
        assert!(folder.0.join("foreign.txt").exists());
    }
}
