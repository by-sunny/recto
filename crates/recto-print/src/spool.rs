use rustix::fs::{MemfdFlags, memfd_create};
use std::env;
use std::fs::{File, Permissions};
use std::io::{self, Seek, SeekFrom};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const LARGEST_IN_MEMORY: usize = 64 * 1024 * 1024;

pub(crate) struct PrivateFile(File);

impl PrivateFile {
    pub fn create(expected_size: usize, never_on_disk: bool) -> io::Result<Self> {
        if never_on_disk || expected_size <= LARGEST_IN_MEMORY {
            in_memory().map(Self)
        } else {
            on_disk().map(Self)
        }
    }

    pub fn as_file(&self) -> &File {
        &self.0
    }

    pub fn rewind(&mut self) -> io::Result<()> {
        self.0.seek(SeekFrom::Start(0)).map(drop)
    }
}

fn in_memory() -> io::Result<File> {
    Ok(memfd_create("recto-print", MemfdFlags::CLOEXEC)?.into())
}

fn on_disk() -> io::Result<File> {
    let cache = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")));
    let file = cache
        .and_then(|folder| tempfile::tempfile_in(folder).ok())
        .map_or_else(tempfile::tempfile, Ok)?;
    file.set_permissions(Permissions::from_mode(0o600))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::fs::MetadataExt;

    fn shows_no_name_and_no_access(mut file: PrivateFile) {
        file.as_file().write_all(b"secret").unwrap();
        file.rewind().unwrap();
        let mut content = String::new();
        file.as_file().read_to_string(&mut content).unwrap();
        assert_eq!(content, "secret");
        assert_eq!(file.as_file().metadata().unwrap().nlink(), 0);
    }

    #[test]
    fn files_have_no_name_that_others_could_open() {
        shows_no_name_and_no_access(PrivateFile::create(10, false).unwrap());
        shows_no_name_and_no_access(PrivateFile::create(LARGEST_IN_MEMORY + 1, true).unwrap());
        let on_disk = PrivateFile::create(LARGEST_IN_MEMORY + 1, false).unwrap();
        assert_eq!(on_disk.as_file().metadata().unwrap().mode() & 0o077, 0);
        shows_no_name_and_no_access(on_disk);
    }
}
