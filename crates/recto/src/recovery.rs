use crate::disk::Fingerprint;
use crate::storage::create_private_folder;
use std::fs::{self, File, TryLockError};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const LOCK: &str = "lock";
const BASE: &str = "base.pdf";
const CHANGES: &str = "changes";
const ABOUT: &str = "about";
const VERSION: &str = "recto-recovery 1";

#[derive(Debug)]
pub struct Shelter {
    folder: PathBuf,
    _lock: File,
    base_length: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Claim {
    _lock: Arc<File>,
}

#[derive(Debug, Clone)]
pub struct Rescued {
    pub claim: Claim,
    pub folder: PathBuf,
    pub path: PathBuf,
    pub on_disk: Option<Fingerprint>,
}

fn create_private_file(path: &Path) -> std::io::Result<File> {
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn write_safely(folder: &Path, name: &str, parts: &[&[u8]]) -> std::io::Result<()> {
    let temporary = folder.join(format!("{name}.new"));
    let mut file = create_private_file(&temporary)?;
    for part in parts {
        file.write_all(part)?;
    }
    file.sync_all()?;
    fs::rename(&temporary, folder.join(name))?;
    #[cfg(unix)]
    File::open(folder)?.sync_all()?;
    Ok(())
}

impl Shelter {
    pub fn build(parent: &Path) -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        create_private_folder(parent)?;
        let moment = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = parent.join(format!("{moment:x}-{}-{number}", std::process::id()));
        let _gate = gate_of(parent)?;
        create_private_folder(&folder)?;
        let lock = create_private_file(&folder.join(LOCK))?;
        lock.try_lock().map_err(|error| match error {
            TryLockError::Error(error) => error,
            TryLockError::WouldBlock => ErrorKind::WouldBlock.into(),
        })?;
        Ok(Self {
            folder,
            _lock: lock,
            base_length: None,
        })
    }

    pub fn keep(
        &mut self,
        path: &Path,
        on_disk: Fingerprint,
        base: &[u8],
        whole: &[u8],
    ) -> std::io::Result<()> {
        let changes = whole
            .get(base.len()..)
            .filter(|_| whole.starts_with(base))
            .ok_or(ErrorKind::InvalidData)?;
        if self.base_length != Some(base.len()) {
            write_safely(&self.folder, BASE, &[base])?;
            self.base_length = Some(base.len());
        }
        let head = format!("{VERSION}\n{} {:x}\n", on_disk.length, on_disk.sum);
        write_safely(&self.folder, ABOUT, &[head.as_bytes(), &bytes_of(path)])?;
        write_safely(&self.folder, CHANGES, &[changes])
    }

    pub fn tear_down(self) {
        let folder = self.folder.clone();
        drop(self);
        remove(&folder);
    }
}

pub fn remove(folder: &Path) {
    for name in [CHANGES, ABOUT, BASE, LOCK] {
        let _ = fs::remove_file(folder.join(name));
        let _ = fs::remove_file(folder.join(format!("{name}.new")));
    }
    let _ = fs::remove_dir(folder);
}

fn gate_of(parent: &Path) -> std::io::Result<File> {
    let gate = create_private_file(&parent.with_extension("lock"))?;
    match gate.lock() {
        Err(error) if error.kind() != ErrorKind::Unsupported => Err(error),
        _ => Ok(gate),
    }
}

pub fn abandoned(parent: &Path) -> Vec<Rescued> {
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let Ok(_gate) = gate_of(parent) else {
        return Vec::new();
    };
    let mut found: Vec<Rescued> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|folder| folder.is_dir())
        .filter_map(|folder| {
            let claim = Claim::on(&folder)?;
            if is_unfinished(&folder) {
                remove(&folder);
                return None;
            }
            read_about(&folder, claim)
        })
        .collect();
    found.sort_by(|a, b| a.folder.cmp(&b.folder));
    found
}

impl Claim {
    fn on(folder: &Path) -> Option<Self> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(folder.join(LOCK))
            .ok()?;
        match lock.try_lock() {
            Err(TryLockError::WouldBlock) => None,
            _ => Some(Self {
                _lock: Arc::new(lock),
            }),
        }
    }
}

fn is_unfinished(folder: &Path) -> bool {
    [BASE, ABOUT, CHANGES]
        .iter()
        .any(|name| matches!(folder.join(name).try_exists(), Ok(false)))
}

fn read_about(folder: &Path, claim: Claim) -> Option<Rescued> {
    let about = fs::read(folder.join(ABOUT)).ok()?;
    let mut lines = about.splitn(3, |byte| *byte == b'\n');
    let mut line = || lines.next();
    if line()? != VERSION.as_bytes() {
        return None;
    }
    let print = std::str::from_utf8(line()?).ok()?;
    let on_disk = print.split_once(' ').and_then(|(length, sum)| {
        Some(Fingerprint {
            length: length.parse().ok()?,
            sum: u64::from_str_radix(sum, 16).ok()?,
        })
    });
    Some(Rescued {
        claim,
        folder: folder.to_owned(),
        path: path_from(line()?),
        on_disk,
    })
}

#[cfg(unix)]
fn bytes_of(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes().to_owned()
}

#[cfg(windows)]
fn bytes_of(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let units = path.as_os_str().encode_wide();
    units.flat_map(u16::to_le_bytes).collect()
}

#[cfg(unix)]
fn path_from(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

#[cfg(windows)]
fn path_from(bytes: &[u8]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let (units, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = units.iter().copied().map(u16::from_le_bytes).collect();
    PathBuf::from(std::ffi::OsString::from_wide(&units))
}

impl Rescued {
    pub fn clear_away(self) {
        let Self { claim, folder, .. } = self;
        drop(claim);
        remove(&folder);
    }

    pub fn read(&self) -> std::io::Result<Vec<u8>> {
        let mut bytes = fs::read(self.folder.join(BASE))?;
        bytes.extend(fs::read(self.folder.join(CHANGES))?);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::name_that_is_no_text;

    fn parent(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("recto-recovery-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn changes_survive_a_program_that_ended() {
        let parent = parent("survive");
        let path = Path::new("/somewhere/Übung 3.pdf");
        let print = Fingerprint::of(b"base");
        let mut shelter = Shelter::build(&parent).expect("a shelter");
        shelter
            .keep(path, print, b"base", b"base and more")
            .expect("kept");
        shelter
            .keep(path, print, b"base", b"base and even more")
            .expect("kept");
        assert!(abandoned(&parent).is_empty());
        drop(shelter);
        let found = abandoned(&parent);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].path.as_path(), found[0].on_disk),
            (path, Some(print))
        );
        assert_eq!(found[0].read().expect("bytes"), b"base and even more");
        assert!(abandoned(&parent).is_empty());
        let folder = found[0].folder.clone();
        drop(found);
        assert_eq!(abandoned(&parent).len(), 1);
        remove(&folder);
        assert!(abandoned(&parent).is_empty());
        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    fn a_name_that_is_no_text_leads_back_to_the_same_file() {
        let parent = parent("no-text");
        let path = PathBuf::from(name_that_is_no_text());
        let mut shelter = Shelter::build(&parent).expect("a shelter");
        shelter
            .keep(&path, Fingerprint::of(b"a"), b"a", b"ab")
            .expect("kept");
        drop(shelter);
        assert_eq!(abandoned(&parent)[0].path, path);
        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    fn a_shelter_that_was_never_finished_is_cleared_away() {
        let parent = parent("unfinished");
        let shelter = Shelter::build(&parent).expect("a shelter");
        let folder = shelter.folder.clone();
        fs::write(folder.join(BASE), b"half").expect("written");
        drop(shelter);
        assert!(abandoned(&parent).is_empty());
        assert!(!folder.exists());
        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    fn work_that_this_version_cannot_read_is_kept() {
        let parent = parent("foreign");
        let mut shelter = Shelter::build(&parent).expect("a shelter");
        shelter
            .keep(Path::new("/a.pdf"), Fingerprint::of(b"a"), b"a", b"ab")
            .expect("kept");
        let folder = shelter.folder.clone();
        fs::write(folder.join(ABOUT), "recto-recovery 2\nother\n/a.pdf").expect("written");
        drop(shelter);
        assert!(abandoned(&parent).is_empty());
        assert_eq!(fs::read(folder.join(CHANGES)).expect("changes"), b"b");
        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    fn nothing_is_left_after_saving() {
        let parent = parent("saved");
        let mut shelter = Shelter::build(&parent).expect("a shelter");
        shelter
            .keep(Path::new("/a.pdf"), Fingerprint::of(b"a"), b"a", b"ab")
            .expect("kept");
        shelter.tear_down();
        assert_eq!(fs::read_dir(&parent).expect("the folder").count(), 0);
        let _ = fs::remove_dir_all(parent);
    }
}
