use crate::storage::create_private_folder;
use serde_json::{Value, json};
use std::fs::{File, TryLockError};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};

const PATIENCE: Duration = Duration::from_millis(1500);
const BETWEEN_TRIES: Duration = Duration::from_millis(10);
const LONGEST_MESSAGE: u64 = 1024 * 1024;
const TAKEN: &str = "taken";
const NAMES_OF_DISPLAYS: &[&str] = if cfg!(any(windows, target_os = "macos")) {
    &[]
} else {
    &["WAYLAND_DISPLAY", "DISPLAY"]
};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Visit {
    pub paths: Vec<PathBuf>,
    pub new_window: bool,
}

pub enum Meeting {
    First(Host),
    HandedOver,
    Alone,
}

pub struct Host {
    listener: UnixListener,
    _lock: File,
}

pub struct Answer(UnixStream);

impl Answer {
    pub fn taken(mut self) {
        let _ = writeln!(self.0, "{TAKEN}");
    }

    pub fn is_awaited(&self) -> bool {
        let mut stream = &self.0;
        if stream.set_nonblocking(true).is_err() {
            return true;
        }
        let read = stream.read(&mut [0_u8; 1]);
        let _ = stream.set_nonblocking(false);
        read.is_err_and(|error| error.kind() == io::ErrorKind::WouldBlock)
    }
}

impl Visit {
    fn to_message(&self) -> Option<String> {
        let paths: Option<Vec<_>> = self.paths.iter().map(|path| path.to_str()).collect();
        Some(json!({"paths": paths?, "new-window": self.new_window}).to_string())
    }

    fn from_message(message: &str) -> Option<Self> {
        let message: Value = serde_json::from_str(message).ok()?;
        let paths = message.get("paths")?.as_array()?;
        let absolute = |path: &Value| {
            let path = PathBuf::from(path.as_str()?);
            path.is_absolute().then_some(path)
        };
        Some(Self {
            paths: paths.iter().map(absolute).collect::<Option<_>>()?,
            new_window: message.get("new-window").and_then(Value::as_bool) == Some(true),
        })
    }
}

pub fn room_of_this_display() -> String {
    room_of(NAMES_OF_DISPLAYS, |name| std::env::var(name).ok())
}

fn room_of(names: &[&str], variable: impl Fn(&str) -> Option<String>) -> String {
    let display = names
        .iter()
        .find_map(|name| variable(name).filter(|name| !name.is_empty()))
        .unwrap_or_default();
    display
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .take(40)
        .collect()
}

pub fn meet(folder: &Path, room: &str, visit: &Visit) -> Meeting {
    let door = folder.join(format!("open-{room}"));
    let (lock, socket) = (door.with_extension("lock"), door.with_extension("socket"));
    if create_private_folder(folder).is_err() {
        return Meeting::Alone;
    }
    let deadline = Instant::now() + PATIENCE;
    loop {
        match hold(&lock) {
            Ok(Some(lock)) => {
                let _ = std::fs::remove_file(&socket);
                return UnixListener::bind(&socket).map_or(Meeting::Alone, |listener| {
                    Meeting::First(Host {
                        listener,
                        _lock: lock,
                    })
                });
            }
            Ok(None) => {}
            Err(_) => return Meeting::Alone,
        }
        let Some(message) = visit.to_message() else {
            return Meeting::Alone;
        };
        match hand_over(&socket, &message, deadline) {
            Ok(true) => return Meeting::HandedOver,
            Ok(false) | Err(_) if Instant::now() >= deadline => return Meeting::Alone,
            Ok(false) | Err(_) => thread::sleep(BETWEEN_TRIES),
        }
    }
}

fn hold(path: &Path) -> io::Result<Option<File>> {
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

fn hand_over(socket: &Path, message: &str, deadline: Instant) -> io::Result<bool> {
    let mut stream = UnixStream::connect(socket)?;
    let left = deadline
        .saturating_duration_since(Instant::now())
        .max(BETWEEN_TRIES);
    stream.set_read_timeout(Some(left))?;
    stream.set_write_timeout(Some(left))?;
    writeln!(stream, "{message}")?;
    let mut answer = String::new();
    BufReader::new(stream.take(64)).read_line(&mut answer)?;
    Ok(answer.trim_end() == TAKEN)
}

impl Host {
    pub fn welcome(self, mut hear: impl FnMut(Visit, Answer) -> bool + Send + 'static) {
        let _ = thread::Builder::new()
            .name("recto-visits".into())
            .spawn(move || {
                let Self { listener, _lock } = self;
                for stream in listener.incoming() {
                    let Ok(stream) = stream else {
                        thread::sleep(BETWEEN_TRIES);
                        continue;
                    };
                    if let Ok(visit) = listen_to(&stream)
                        && let Some(visit) = visit
                        && !hear(visit, Answer(stream))
                    {
                        return;
                    }
                }
            });
    }
}

fn listen_to(stream: &UnixStream) -> io::Result<Option<Visit>> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let mut message = String::new();
    BufReader::new(stream.take(LONGEST_MESSAGE)).read_line(&mut message)?;
    Ok(Visit::from_message(&message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch::visit_from;
    use crate::storage::{empty_folder, name_that_is_no_text};
    use std::sync::mpsc::channel;

    const FAR_PLACES: &[&str] = if cfg!(windows) {
        &[
            r"C:\Users\Jörg\Späte Übung.pdf",
            r"d:/kleine/Mappe.pdf",
            r"\\server\Ablage\a.pdf",
            r"\\?\C:\lang\a.pdf",
            r"\\?\UNC\server\Ablage\b.pdf",
        ]
    } else {
        &["/tmp/Späte Übung \"2\"\n.pdf", "/a.pdf"]
    };

    fn visit_with_a_file() -> Visit {
        visit_from([PathBuf::from("a.pdf")])
    }

    fn host_in(folder: &Path) -> Host {
        match meet(folder, "test", &Visit::default()) {
            Meeting::First(host) => host,
            Meeting::HandedOver | Meeting::Alone => panic!("the first one opens the room"),
        }
    }

    #[test]
    fn a_second_start_hands_its_files_over() {
        let folder = empty_folder();
        let (sender, heard) = channel();
        host_in(&folder).welcome(move |visit, answer| {
            answer.taken();
            sender.send(visit).is_ok()
        });
        let named = FAR_PLACES.iter().copied().chain(["here.pdf"]);
        let second = visit_from(named.map(PathBuf::from));
        assert_eq!(second.paths.len(), FAR_PLACES.len() + 1);
        let started = Instant::now();
        assert!(matches!(
            meet(&folder, "test", &second),
            Meeting::HandedOver
        ));
        assert!(started.elapsed() < Duration::from_millis(200));
        assert_eq!(heard.recv().expect("a visit"), second);
        assert!(matches!(meet(&folder, "other", &second), Meeting::First(_)));
    }

    #[test]
    fn a_program_that_does_not_answer_is_left_alone() {
        let folder = empty_folder();
        host_in(&folder).welcome(|_, answer| {
            std::mem::forget(answer);
            true
        });
        let started = Instant::now();
        assert!(matches!(
            meet(&folder, "test", &visit_with_a_file()),
            Meeting::Alone
        ));
        assert!(started.elapsed() < PATIENCE * 2);
    }

    #[test]
    fn a_visitor_who_has_left_is_noticed() {
        let folder = empty_folder();
        let (sender, answers) = channel();
        host_in(&folder).welcome(move |_, answer| sender.send(answer).is_ok());
        let place = folder.join("open-test.socket");
        let visitor = UnixStream::connect(place).expect("the door is open");
        writeln!(&visitor, "{{\"paths\":[]}}").expect("a message");
        let answer = answers.recv().expect("an answer");
        assert!(answer.is_awaited());
        drop(visitor);
        assert!(!answer.is_awaited());
    }

    #[test]
    fn the_next_one_takes_over_after_a_crash_or_an_exit() {
        let folder = empty_folder();
        drop(host_in(&folder));
        assert!(folder.join("open-test.socket").exists());
        let host = host_in(&folder);
        let leaving = thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            drop(host);
        });
        assert!(matches!(
            meet(&folder, "test", &visit_with_a_file()),
            Meeting::First(_)
        ));
        leaving.join().expect("the first one leaves");
    }

    #[test]
    fn strange_messages_are_refused() {
        assert_eq!(Visit::from_message("hello"), None);
        assert_eq!(Visit::from_message("{\"paths\":3}"), None);
        let whole = visit_with_a_file();
        let message = whole.to_message().expect("a message");
        assert_eq!(Visit::from_message(&message), Some(whole));
        for stranger in ["\"../b.pdf\"", "\"\"", "7"] {
            let mixed = message.replacen('[', &format!("[{stranger},"), 1);
            assert_eq!(Visit::from_message(&mixed), None, "{mixed}");
        }
    }

    #[test]
    fn a_name_that_is_no_text_is_opened_by_the_second_start_itself() {
        let folder = empty_folder();
        host_in(&folder).welcome(|_, answer| {
            answer.taken();
            true
        });
        let second = visit_from([PathBuf::from(name_that_is_no_text())]);
        assert!(matches!(meet(&folder, "test", &second), Meeting::Alone));
    }

    #[test]
    fn only_a_display_server_divides_the_rooms() {
        let desktop = |name: &str| match name {
            "WAYLAND_DISPLAY" => Some(String::new()),
            "DISPLAY" => Some("needs-to-be-defined:0".to_owned()),
            _ => None,
        };
        let names = ["WAYLAND_DISPLAY", "DISPLAY"];
        assert_eq!(room_of(&names, desktop), "needs-to-be-defined-0");
        assert_eq!(room_of(&[], desktop), "");
        let is_divided = cfg!(any(target_os = "linux", target_os = "freebsd"));
        assert_eq!(!NAMES_OF_DISPLAYS.is_empty(), is_divided);
    }

    #[test]
    fn a_folder_that_cannot_be_used_does_not_stop_the_start() {
        let folder = empty_folder();
        std::fs::write(folder.join("file"), "x").expect("a file");
        let blocked = meet(&folder.join("file"), "test", &Visit::default());
        assert!(matches!(blocked, Meeting::Alone));
        let long = folder.join("x".repeat(200));
        assert!(matches!(
            meet(&long, "test", &Visit::default()),
            Meeting::Alone
        ));
    }
}
