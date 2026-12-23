use std::fs::{File, Metadata, Permissions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, SystemTime};
use tempfile::{Builder, NamedTempFile};

const COMPARE_BUFFER: usize = 1 << 16;
const COARSEST_CLOCK_TICK: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    Unchanged,
    Changed,
    Missing,
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("the file is write protected")]
    WriteProtected,
    #[error("no new file can be created in this folder")]
    FolderNotWritable,
    #[error("there is not enough space on the disk")]
    DiskFull,
    #[error("the file could not be written")]
    Failed(#[source] std::io::Error),
}

#[derive(Clone)]
pub(crate) struct StoredContent {
    pub original: Arc<dyn AsRef<[u8]> + Send + Sync>,
    pub appended: Arc<[u8]>,
}

#[derive(Clone)]
pub(crate) struct DiskFile {
    pub path: PathBuf,
    known: Arc<Mutex<Known>>,
    writing: Arc<Mutex<()>>,
}

struct Known {
    content: StoredContent,
    ticket: u64,
    last_match: Option<Stamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    length: u64,
    modified: SystemTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comparison {
    WholeContent,
    StampIfReliable,
}

impl StoredContent {
    fn length(&self) -> u64 {
        ((*self.original).as_ref().len() + self.appended.len()) as u64
    }

    fn equals(&self, mut file: File) -> std::io::Result<bool> {
        let mut buffer = vec![0; COMPARE_BUFFER];
        for expected in [(*self.original).as_ref(), &self.appended] {
            for part in expected.chunks(COMPARE_BUFFER) {
                let read = &mut buffer[..part.len()];
                match file.read_exact(read) {
                    Err(error) if error.kind() == ErrorKind::UnexpectedEof => return Ok(false),
                    result => result?,
                }
                if read != part {
                    return Ok(false);
                }
            }
        }
        Ok(file.read(&mut buffer)? == 0)
    }
}

impl DiskFile {
    pub fn new(path: PathBuf, content: StoredContent, ticket: u64) -> Self {
        Self {
            path,
            known: Arc::new(Mutex::new(Known {
                content,
                ticket,
                last_match: None,
            })),
            writing: Arc::default(),
        }
    }

    pub fn state(&self) -> FileState {
        match self.writing.try_lock() {
            Err(TryLockError::WouldBlock) => FileState::Unchanged,
            _ => self.compare(Comparison::StampIfReliable),
        }
    }

    pub fn replace<E: From<StorageError>>(
        &self,
        content: StoredContent,
        ticket: u64,
        refuse: impl FnOnce(FileState) -> Option<E>,
    ) -> Result<(), E> {
        let _writing = locked(&self.writing);
        if locked(&self.known).ticket > ticket {
            return Ok(());
        }
        if let Some(reason) = refuse(self.compare(Comparison::WholeContent)) {
            return Err(reason);
        }
        replace_file(&self.path, &content, None)?;
        *locked(&self.known) = Known {
            content,
            ticket,
            last_match: None,
        };
        Ok(())
    }

    fn compare(&self, comparison: Comparison) -> FileState {
        let metadata = match std::fs::metadata(&self.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == ErrorKind::NotFound => return FileState::Missing,
            Err(_) => return FileState::Changed,
        };
        let stamp = Stamp::of(&metadata);
        let mut known = locked(&self.known);
        if comparison == Comparison::StampIfReliable && stamp.is_some() && known.last_match == stamp
        {
            return FileState::Unchanged;
        }
        let unchanged = metadata.len() == known.content.length()
            && File::open(&self.path)
                .and_then(|file| known.content.equals(file))
                .unwrap_or(false);
        if unchanged {
            known.last_match = stamp.filter(Stamp::is_reliable);
            FileState::Unchanged
        } else {
            FileState::Changed
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Stamp {
    fn of(metadata: &Metadata) -> Option<Self> {
        Some(Self {
            length: metadata.len(),
            modified: metadata.modified().ok()?,
        })
    }

    fn is_reliable(&self) -> bool {
        self.modified
            .elapsed()
            .is_ok_and(|age| age > COARSEST_CLOCK_TICK)
    }
}

pub(crate) fn replace_file(
    path: &Path,
    content: &StoredContent,
    permissions_from: Option<&Path>,
) -> Result<(), StorageError> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let existing = std::fs::metadata(&target).ok();
    if let Some(existing) = &existing {
        if existing.is_dir() {
            return Err(StorageError::Failed(ErrorKind::IsADirectory.into()));
        }
        ensure_writable(&target)?;
    }
    let folder = match target.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let permissions = existing
        .as_ref()
        .map(Metadata::permissions)
        .or_else(|| permissions_from.and_then(writable_permissions_of));
    let mut builder = Builder::new();
    builder.prefix(".recto-").suffix(".tmp");
    if permissions.is_none() {
        use_default_permissions(&mut builder);
    }
    let mut file = builder
        .tempfile_in(&folder)
        .map_err(describe_creation_failure)?;
    for part in [(*content.original).as_ref(), &content.appended] {
        file.write_all(part).map_err(describe_write_failure)?;
    }
    if let Some(existing) = &existing {
        keep_ownership(file.as_file(), existing);
    }
    if let Some(permissions) = permissions {
        file.as_file()
            .set_permissions(permissions)
            .map_err(describe_write_failure)?;
    }
    file.as_file().sync_all().map_err(describe_write_failure)?;
    put_in_place(file, &target).map_err(describe_write_failure)?;
    sync_folder(&folder);
    Ok(())
}

fn put_in_place(file: NamedTempFile, target: &Path) -> std::io::Result<()> {
    let (file, finished) = file.keep()?;
    drop(file);
    let moved = std::fs::rename(&finished, target);
    if moved.is_err() {
        let _ = std::fs::remove_file(&finished);
    }
    moved
}

fn ensure_writable(target: &Path) -> Result<(), StorageError> {
    match File::options().append(true).open(target) {
        Ok(_) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            Err(StorageError::WriteProtected)
        }
        Err(error) => Err(StorageError::Failed(error)),
    }
}

fn describe_creation_failure(error: std::io::Error) -> StorageError {
    match error.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem | ErrorKind::NotFound => {
            StorageError::FolderNotWritable
        }
        _ => describe_write_failure(error),
    }
}

fn describe_write_failure(error: std::io::Error) -> StorageError {
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => {
            StorageError::DiskFull
        }
        _ => StorageError::Failed(error),
    }
}

fn writable_permissions_of(path: &Path) -> Option<Permissions> {
    let permissions = std::fs::metadata(path).ok()?.permissions();
    Some(with_owner_write_access(permissions))
}

#[cfg(unix)]
fn with_owner_write_access(permissions: Permissions) -> Permissions {
    use std::os::unix::fs::PermissionsExt;
    Permissions::from_mode(permissions.mode() & 0o777 | 0o200)
}

#[cfg(not(unix))]
#[expect(
    clippy::permissions_set_readonly_false,
    reason = "only the write protection exists outside of Unix"
)]
fn with_owner_write_access(mut permissions: Permissions) -> Permissions {
    permissions.set_readonly(false);
    permissions
}

#[cfg(unix)]
fn use_default_permissions(builder: &mut Builder<'_, '_>) {
    use std::os::unix::fs::PermissionsExt;
    builder.permissions(Permissions::from_mode(0o666));
}

#[cfg(not(unix))]
fn use_default_permissions(_builder: &mut Builder<'_, '_>) {}

#[cfg(unix)]
fn keep_ownership(file: &File, replaced: &Metadata) {
    use std::os::unix::fs::{MetadataExt, fchown};
    let Ok(current) = file.metadata() else {
        return;
    };
    if current.gid() != replaced.gid() {
        let _ = fchown(file, None, Some(replaced.gid()));
    }
    if current.uid() != replaced.uid() {
        let _ = fchown(file, Some(replaced.uid()), None);
    }
}

#[cfg(not(unix))]
fn keep_ownership(_file: &File, _replaced: &Metadata) {}

#[cfg(unix)]
fn sync_folder(folder: &Path) {
    if let Ok(folder) = File::open(folder) {
        let _ = folder.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_folder(_folder: &Path) {}
