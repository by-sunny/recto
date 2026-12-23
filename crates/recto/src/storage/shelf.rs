use serde_json::{Map, Value};
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

pub type Entries = Map<String, Value>;

const LARGEST: u64 = 8 * 1024 * 1024;
const TRIES: u32 = 100;
const BETWEEN_TRIES: Duration = Duration::from_millis(10);

#[derive(Debug, Clone)]
pub struct Shelf {
    path: PathBuf,
    keeps_damaged: bool,
}

struct Hold {
    _lock: File,
    is_alone: bool,
}

enum Contents {
    Missing,
    Damaged,
    Whole(Entries),
}

impl Shelf {
    pub fn new(folder: &Path, name: &str) -> Self {
        Self {
            path: folder.join(name).with_extension("json"),
            keeps_damaged: true,
        }
    }

    pub fn without_copies(self) -> Self {
        Self {
            keeps_damaged: false,
            ..self
        }
    }

    pub fn read(&self) -> Entries {
        match self.contents() {
            Ok(Contents::Whole(entries)) => entries,
            Ok(Contents::Missing | Contents::Damaged) | Err(_) => Entries::new(),
        }
    }

    pub fn change(&self, change: impl FnOnce(&mut Entries)) -> io::Result<Entries> {
        if let Some(folder) = self.path.parent() {
            create_private_folder(folder)?;
        }
        let hold = self.lock()?;
        let contents = self.contents()?;
        let is_damaged = matches!(contents, Contents::Damaged);
        if is_damaged && self.keeps_damaged {
            fs::rename(&self.path, self.path.with_extension("damaged.json"))?;
        }
        let mut entries = match contents {
            Contents::Whole(entries) => entries,
            Contents::Missing | Contents::Damaged => Entries::new(),
        };
        let before = entries.clone();
        change(&mut entries);
        let unfinished = self.unfinished(&hold);
        if entries != before || is_damaged {
            self.write(&entries, &unfinished)?;
        } else if hold.is_alone {
            let _ = fs::remove_file(&unfinished);
        }
        Ok(entries)
    }

    fn contents(&self) -> io::Result<Contents> {
        let mut bytes = Vec::new();
        match File::open(&self.path) {
            Ok(file) => file.take(LARGEST + 1).read_to_end(&mut bytes)?,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Contents::Missing),
            Err(error) => return Err(error),
        };
        if bytes.len() as u64 > LARGEST {
            return Ok(Contents::Damaged);
        }
        Ok(serde_json::from_slice(&bytes).map_or(Contents::Damaged, Contents::Whole))
    }

    fn lock(&self) -> io::Result<Hold> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.path.with_extension("lock"))?;
        for _ in 0..TRIES {
            match lock.try_lock() {
                Ok(()) => {
                    return Ok(Hold {
                        _lock: lock,
                        is_alone: true,
                    });
                }
                Err(TryLockError::WouldBlock) => thread::sleep(BETWEEN_TRIES),
                Err(TryLockError::Error(error)) if error.kind() == ErrorKind::Unsupported => {
                    return Ok(Hold {
                        _lock: lock,
                        is_alone: false,
                    });
                }
                Err(TryLockError::Error(error)) => return Err(error),
            }
        }
        Err(ErrorKind::TimedOut.into())
    }

    fn target(&self) -> PathBuf {
        fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone())
    }

    fn unfinished(&self, hold: &Hold) -> PathBuf {
        let target = self.target();
        if hold.is_alone {
            target.with_extension("unfinished")
        } else {
            target.with_extension(format!("{}.unfinished", std::process::id()))
        }
    }

    fn write(&self, entries: &Entries, unfinished: &Path) -> io::Result<()> {
        let target = self.target();
        let written = write_whole(unfinished, entries).and_then(|()| {
            if let Ok(known) = fs::metadata(&target) {
                fs::set_permissions(unfinished, known.permissions())?;
            }
            fs::rename(unfinished, &target)
        });
        if written.is_err() {
            let _ = fs::remove_file(unfinished);
        }
        written
    }
}

fn write_whole(path: &Path, entries: &Entries) -> io::Result<()> {
    let mut bytes = serde_json::to_vec_pretty(entries)?;
    bytes.push(b'\n');
    let mut file = private_file(path)?;
    file.write_all(&bytes)?;
    file.sync_data()
}

#[cfg(unix)]
fn private_file(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    File::options()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn private_file(path: &Path) -> io::Result<File> {
    File::create(path)
}

#[cfg(unix)]
pub fn create_private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
}

#[cfg(not(unix))]
pub fn create_private_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicU32, Ordering};

    pub fn empty_folder() -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!(
            "recto-shelf-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&folder).expect("a folder for tests");
        folder
    }

    #[cfg(unix)]
    pub fn name_that_is_no_text() -> OsString {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(b"/\xFF.pdf".to_vec())
    }

    #[cfg(windows)]
    pub fn name_that_is_no_text() -> OsString {
        use std::os::windows::ffi::OsStringExt;
        let mut name: Vec<u16> = r"C:\".encode_utf16().collect();
        name.push(0xD83D);
        name.extend(".pdf".encode_utf16());
        OsString::from_wide(&name)
    }

    fn put(shelf: &Shelf, key: &str, value: impl Into<Value>) {
        let value = value.into();
        loop {
            let written = shelf.change(|entries| {
                entries.insert(key.to_owned(), value.clone());
            });
            match written {
                Ok(_) => return,
                Err(error) if error.kind() == ErrorKind::TimedOut => {}
                Err(error) => panic!("the shelf is not written: {error}"),
            }
        }
    }

    #[test]
    fn keeps_what_it_does_not_know() {
        let shelf = Shelf::new(&empty_folder(), "settings");
        fs::write(&shelf.path, r#"{"future":{"a":[1,2]},"glass":0.5}"#).expect("a file");
        put(&shelf, "glass", 0.25);
        let entries = shelf.read();
        assert_eq!(entries["future"]["a"][1], 2);
        assert_eq!(entries["glass"], 0.25);
    }

    #[test]
    fn a_damaged_file_is_put_aside_and_not_lost() {
        let shelf = Shelf::new(&empty_folder(), "settings");
        for damage in ["{\"glass\": 0.", "", "[1,2]", "\u{0}\u{0}"] {
            fs::write(&shelf.path, damage).expect("a file");
            assert!(shelf.read().is_empty());
            put(&shelf, "glass", 0.3);
            assert_eq!(shelf.read()["glass"], 0.3);
            let aside = shelf.path.with_extension("damaged.json");
            assert_eq!(fs::read_to_string(aside).expect("the old file"), damage);
        }
    }

    #[test]
    fn many_writers_lose_nothing() {
        let folder = empty_folder();
        let writers: Vec<_> = (0..8)
            .map(|writer| {
                let shelf = Shelf::new(&folder, "settings");
                thread::spawn(move || {
                    for turn in 0..10 {
                        put(&shelf, &format!("{writer}-{turn}"), turn);
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().expect("a writer finishes");
        }
        assert_eq!(Shelf::new(&folder, "settings").read().len(), 80);
        let left: Vec<_> = fs::read_dir(&folder)
            .expect("the folder")
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.contains("unfinished"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_file_stays_a_link() {
        let folder = empty_folder();
        let real = folder.join("elsewhere.json");
        fs::write(&real, "{}").expect("a file");
        let shelf = Shelf::new(&folder, "settings");
        std::os::unix::fs::symlink(&real, &shelf.path).expect("a link");
        put(&shelf, "glass", 0.4);
        assert!(shelf.path.is_symlink());
        assert!(fs::read_to_string(real).expect("the file").contains("0.4"));
    }

    #[test]
    fn a_folder_that_cannot_be_used_is_reported() {
        let folder = empty_folder();
        fs::write(folder.join("file"), "x").expect("a file");
        let shelf = Shelf::new(&folder.join("file"), "settings");
        assert!(shelf.read().is_empty());
        assert!(shelf.change(|entries| entries.clear()).is_err());
    }
}
