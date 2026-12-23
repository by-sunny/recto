use recto_document::Document;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::time::SystemTime;

const BUFFER: usize = 1 << 16;
const START: u64 = 0xcbf2_9ce4_8422_2325;
const FACTOR: u64 = 0x0000_0100_0000_01b3;
const LOOKS_BEFORE_MISSING: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    length: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    pub fn of(path: &Path) -> Option<Self> {
        let metadata = std::fs::metadata(path).ok()?;
        Some(Self {
            length: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint {
    pub length: u64,
    pub sum: u64,
}

impl Fingerprint {
    pub fn of(bytes: &[u8]) -> Self {
        let mut sum = Sum(START);
        sum.add(bytes);
        Self {
            length: bytes.len() as u64,
            sum: sum.0,
        }
    }

    pub fn of_file(path: &Path) -> std::io::Result<Self> {
        let mut file = BufReader::with_capacity(BUFFER, File::open(path)?);
        let mut buffer = vec![0; BUFFER];
        let (mut sum, mut length) = (Sum(START), 0);
        loop {
            let mut filled = 0;
            while filled < buffer.len() {
                match file.read(&mut buffer[filled..])? {
                    0 => break,
                    read => filled += read,
                }
            }
            sum.add(&buffer[..filled]);
            length += filled as u64;
            if filled < buffer.len() {
                return Ok(Self { length, sum: sum.0 });
            }
        }
    }
}

struct Sum(u64);

impl Sum {
    fn add(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.0 = (self.0 ^ u64::from_le_bytes(*word)).wrapping_mul(FACTOR);
            self.0 ^= self.0 >> 29;
        }
        for byte in rest {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(FACTOR);
        }
    }
}

#[derive(Debug, Clone)]
pub enum Content {
    Opened,
    Saved(Fingerprint),
}

impl Content {
    pub fn is_in(&self, path: &Path, opened: &Document) -> bool {
        let Ok(found) = Fingerprint::of_file(path) else {
            return false;
        };
        match self {
            Self::Saved(known) => found == *known,
            Self::Opened => found == Fingerprint::of(opened.pdf().data().as_ref()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    Nothing,
    Changed,
    Missing,
}

#[derive(Debug, Clone)]
pub struct Watch {
    pub content: Content,
    known: Option<Stamp>,
    seen: Option<Stamp>,
    missed: u8,
    told_missing: bool,
}

impl Watch {
    pub fn new(content: Content, known: Option<Stamp>) -> Self {
        Self {
            content,
            known,
            seen: known,
            missed: 0,
            told_missing: false,
        }
    }

    pub fn look(&mut self, now: Option<Stamp>) -> News {
        let Some(now) = now else {
            self.missed = self.missed.saturating_add(1);
            self.seen = None;
            if self.missed >= LOOKS_BEFORE_MISSING && !self.told_missing {
                self.told_missing = true;
                return News::Missing;
            }
            return News::Nothing;
        };
        self.missed = 0;
        self.told_missing = false;
        let is_settled = self.seen == Some(now);
        self.seen = Some(now);
        if is_settled && self.known != Some(now) {
            News::Changed
        } else {
            News::Nothing
        }
    }

    pub fn length(&self) -> Option<u64> {
        self.known.map(|stamp| stamp.length)
    }

    pub fn is_missing(&self) -> bool {
        self.told_missing
    }

    pub fn accept(&mut self) {
        self.known = self.seen;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn stamp(second: u64) -> Option<Stamp> {
        Some(Stamp {
            length: 10,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(second)),
        })
    }

    #[test]
    fn a_change_counts_once_the_file_is_quiet() {
        let mut watch = Watch::new(Content::Opened, stamp(1));
        assert_eq!(watch.look(stamp(1)), News::Nothing);
        assert_eq!(watch.look(stamp(2)), News::Nothing);
        assert_eq!(watch.look(stamp(3)), News::Nothing);
        assert_eq!(watch.look(stamp(3)), News::Changed);
        watch.accept();
        assert_eq!(watch.look(stamp(3)), News::Nothing);
    }

    #[test]
    fn a_file_that_is_replaced_quickly_is_not_missing() {
        let mut watch = Watch::new(Content::Opened, stamp(1));
        assert_eq!(watch.look(None), News::Nothing);
        assert_eq!(watch.look(None), News::Nothing);
        assert_eq!(watch.look(stamp(2)), News::Nothing);
        let looks: Vec<_> = (0..5).map(|_| watch.look(None)).collect();
        assert_eq!(
            looks.iter().filter(|news| **news == News::Missing).count(),
            1
        );
    }

    #[test]
    fn a_file_has_the_fingerprint_of_its_bytes() {
        let folder = std::env::temp_dir().join(format!("recto-print-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let path = folder.join("sample");
        for length in [0, 7, 8, BUFFER, BUFFER + 13] {
            let bytes: Vec<u8> = (0..length).map(|index| (index * 31 % 251) as u8).collect();
            std::fs::write(&path, &bytes).expect("a file");
            let found = Fingerprint::of_file(&path).expect("readable");
            assert_eq!(found, Fingerprint::of(&bytes), "{length}");
        }
        assert_ne!(Fingerprint::of(b"abcdefgh"), Fingerprint::of(b"abcdefgi"));
        let _ = std::fs::remove_dir_all(folder);
    }
}
