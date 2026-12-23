#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod reading {
    use std::fs::{self, File};
    use std::os::unix::fs::FileExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread;
    use std::time::{Duration, Instant};

    const READERS: usize = 16;
    const LONGEST: Duration = Duration::from_millis(1500);
    const MOST_FILES: usize = 10_000;
    const DEEPEST_FOLDER: usize = 8;
    const MOST_FACES: usize = 64;
    const MOST_TABLES: usize = 128;
    const LARGEST_TABLE: usize = 64 * 1024;
    const HEAD: usize = 4096;
    const TABLES_FROM: usize = 12;
    const TABLE_ENTRY: usize = 16;
    const COLLECTION: &[u8] = b"ttcf";
    const ENDINGS: [&str; 4] = ["ttf", "ttc", "otf", "otc"];
    const NEEDED_TABLES: [(&[u8; 4], usize); 3] = [
        (b"name", LARGEST_TABLE),
        (b"OS/2", LARGEST_TABLE),
        (b"post", 32),
    ];

    static IS_DONE: AtomicBool = AtomicBool::new(false);

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Stretch {
        start: usize,
        length: usize,
    }

    pub fn start() {
        let home = std::env::home_dir().filter(|home| home.has_root());
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|data| data.has_root());
        let (sender, files) = channel();
        let files = Arc::new(Mutex::new(files));
        let until = Instant::now() + LONGEST;
        spawn(move || {
            let mut left = MOST_FILES;
            for folder in folders(home.as_deref(), data) {
                list(&folder, DEEPEST_FOLDER, &mut left, until, &sender);
            }
        });
        for _ in 0..READERS {
            let files = files.clone();
            spawn(move || read_files(&files, until));
        }
    }

    pub fn stop() {
        IS_DONE.store(true, Ordering::Relaxed);
    }

    fn spawn(work: impl FnOnce() + Send + 'static) {
        let _ = thread::Builder::new()
            .name("fonts-ahead".into())
            .spawn(work);
    }

    fn is_over(until: Instant) -> bool {
        IS_DONE.load(Ordering::Relaxed) || Instant::now() > until
    }

    fn folders(home: Option<&Path>, data: Option<PathBuf>) -> Vec<PathBuf> {
        let at_home = |place: &str| home.map(|home| home.join(place));
        let system = ["/usr/share/fonts", "/usr/local/share/fonts"].map(PathBuf::from);
        let data = data.or_else(|| at_home(".local/share"));
        system
            .into_iter()
            .chain(data.map(|data| data.join("fonts")))
            .chain(at_home(".fonts"))
            .collect()
    }

    fn list(
        folder: &Path,
        depth: usize,
        left: &mut usize,
        until: Instant,
        found: &Sender<PathBuf>,
    ) {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if *left == 0 || is_over(until) {
                return;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() && depth > 0 {
                list(&path, depth - 1, left, until, found);
            } else if kind.is_file() && is_font(&path) {
                *left -= 1;
                let _ = found.send(path);
            }
        }
    }

    fn is_font(path: &Path) -> bool {
        path.extension()
            .and_then(|ending| ending.to_str())
            .is_some_and(|ending| {
                ENDINGS
                    .iter()
                    .any(|known| ending.eq_ignore_ascii_case(known))
            })
    }

    fn read_files(files: &Mutex<Receiver<PathBuf>>, until: Instant) {
        let mut buffer = vec![0; LARGEST_TABLE];
        while !is_over(until) {
            let next = files.lock().unwrap_or_else(PoisonError::into_inner).recv();
            let Ok(path) = next else {
                return;
            };
            if let Ok(file) = File::open(path) {
                touch(&mut buffer, |bytes, start| {
                    file.read_at(bytes, start).unwrap_or(0)
                });
            }
        }
    }

    fn touch(buffer: &mut [u8], mut read: impl FnMut(&mut [u8], u64) -> usize) {
        let mut head = [0; HEAD];
        let length = read(&mut head, 0);
        let head = &head[..length];
        if !head.starts_with(COLLECTION) {
            for table in needed(head) {
                read(&mut buffer[..table.length], table.start as u64);
            }
            return;
        }
        let mut known = Vec::new();
        let count = number(head, 8).unwrap_or(0).min(MOST_FACES);
        for face in (0..count).filter_map(|face| number(head, 12 + face * 4)) {
            let mut directory = [0; HEAD];
            let length = read(&mut directory, face as u64);
            for table in needed(&directory[..length]) {
                if !known.contains(&table) {
                    known.push(table);
                    read(&mut buffer[..table.length], table.start as u64);
                }
            }
        }
    }

    fn number(bytes: &[u8], at: usize) -> Option<usize> {
        let four = bytes.get(at..)?.first_chunk::<4>()?;
        usize::try_from(u32::from_be_bytes(*four)).ok()
    }

    fn needed(directory: &[u8]) -> Vec<Stretch> {
        let count = directory
            .get(4..)
            .and_then(|rest| rest.first_chunk::<2>())
            .map_or(0, |count| usize::from(u16::from_be_bytes(*count)));
        let entries = (0..count.min(MOST_TABLES)).filter_map(|index| {
            let at = TABLES_FROM + index * TABLE_ENTRY;
            Some((directory.get(at..)?.first_chunk::<4>()?, at))
        });
        NEEDED_TABLES
            .iter()
            .filter_map(|(needed, most)| {
                let (_, at) = entries.clone().find(|(name, _)| name == needed)?;
                Some(Stretch {
                    start: number(directory, at + 8)?,
                    length: number(directory, at + 12)?.min(*most),
                })
            })
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn font(tables: &[(&[u8; 4], u32, u32)]) -> Vec<u8> {
            let mut bytes = vec![0, 1, 0, 0];
            bytes.extend((tables.len() as u16).to_be_bytes());
            bytes.extend([0; 6]);
            for (name, start, length) in tables {
                bytes.extend(*name);
                bytes.extend([0; 4]);
                bytes.extend(start.to_be_bytes());
                bytes.extend(length.to_be_bytes());
            }
            bytes
        }

        fn reads(bytes: &[u8]) -> Vec<(u64, usize)> {
            let mut seen = Vec::new();
            touch(&mut vec![0; LARGEST_TABLE], |target, start| {
                seen.push((start, target.len()));
                let from = usize::try_from(start).unwrap_or(usize::MAX);
                let rest = bytes.get(from..).unwrap_or_default();
                let length = rest.len().min(target.len());
                target[..length].copy_from_slice(&rest[..length]);
                length
            });
            seen
        }

        #[test]
        fn only_the_parts_that_name_a_font_are_read() {
            let bytes = font(&[
                (b"OS/2", 5000, 96),
                (b"glyf", 6000, 900_000),
                (b"name", 906_000, 700),
                (b"post", 907_000, 40_000),
            ]);
            assert_eq!(
                reads(&bytes),
                [(0, HEAD), (906_000, 700), (5000, 96), (907_000, 32)]
            );
        }

        #[test]
        fn the_name_of_a_real_font_lies_in_what_is_read() {
            let table = needed(crate::signatures::HANDWRITING)
                .into_iter()
                .find(|table| {
                    let part = &crate::signatures::HANDWRITING[table.start..][..table.length];
                    let letters: Vec<u8> =
                        "Caveat".encode_utf16().flat_map(u16::to_be_bytes).collect();
                    part.windows(letters.len()).any(|window| window == letters)
                });
            assert!(table.is_some());
        }

        #[test]
        fn a_collection_reads_a_shared_table_once() {
            let mut bytes = b"ttcf\0\x01\0\0\0\0\0\x02".to_vec();
            bytes.extend(20_u32.to_be_bytes());
            bytes.extend(20_u32.to_be_bytes());
            bytes.extend(font(&[(b"name", 300, 50)]));
            assert_eq!(
                reads(&bytes),
                [(0, HEAD), (20, HEAD), (300, 50), (20, HEAD)]
            );
        }

        #[test]
        fn hostile_files_cannot_make_it_read_much() {
            let endless = font(&[(b"name", u32::MAX, u32::MAX); 200]);
            assert_eq!(
                reads(&endless),
                [(0, HEAD), (u64::from(u32::MAX), LARGEST_TABLE)]
            );
            let mut faces = b"ttcf\0\x01\0\0\xff\xff\xff\xff".to_vec();
            faces.extend([0; 4000]);
            assert!(reads(&faces).len() <= MOST_FACES + 1);
            for bytes in [&b""[..], b"ttcf", b"\0\x01\0\0\xff", &[0xff; 5000]] {
                assert_eq!(reads(bytes), [(0, HEAD)]);
            }
        }

        #[test]
        fn folders_follow_the_home_of_the_user() {
            let home = Path::new("/home/ada");
            let usual = folders(Some(home), None);
            assert_eq!(usual[2], Path::new("/home/ada/.local/share/fonts"));
            assert_eq!(usual[3], Path::new("/home/ada/.fonts"));
            let moved = folders(Some(home), Some(PathBuf::from("/data")));
            assert_eq!(moved[2], Path::new("/data/fonts"));
            assert_eq!(folders(None, None).len(), 2);
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use reading::{start, stop};

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub fn start() {}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub fn stop() {}
