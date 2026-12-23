use log::{LevelFilter, Log, Metadata, Record};
use std::collections::HashSet;
use std::io::Write;
use std::sync::{LazyLock, Mutex, PoisonError};

const WISH: &str = "RECTO_LOG";
const MOST_DIFFERENT: usize = 100;

static SPEAKER: LazyLock<Speaker> = LazyLock::new(|| Speaker {
    said: wished_level().is_none().then(Mutex::default),
});

pub fn start() {
    if log::set_logger(&*SPEAKER).is_ok() {
        log::set_max_level(wished_level().unwrap_or(LevelFilter::Error));
    }
}

fn wished_level() -> Option<LevelFilter> {
    std::env::var(WISH).ok()?.parse().ok()
}

struct Speaker {
    said: Option<Mutex<HashSet<String>>>,
}

impl Speaker {
    fn is_new(&self, line: &str) -> bool {
        let Some(said) = &self.said else {
            return true;
        };
        let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
        said.len() < MOST_DIFFERENT && said.insert(line.to_owned())
    }
}

impl Log for Speaker {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!("recto: {} ({})", record.args(), record.target());
        if self.is_new(&line) {
            let _ = writeln!(std::io::stderr(), "{line}");
        }
    }

    fn flush(&self) {}
}
