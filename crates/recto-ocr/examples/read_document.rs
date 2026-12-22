use recto_document::Document;
use recto_ocr::{ModelSource, ReadingRoom, ReadingState, Setup};
use recto_text::{LineBreaks, SearchOptions, SearchPattern, TextLayers};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

fn main() {
    recto_render::initialize();
    recto_ocr::initialize();
    let mut arguments = std::env::args().skip(1);
    let path = arguments
        .next()
        .expect("usage: read_document FILE [STORE|-] [THREADS] [text]");
    let store = arguments
        .next()
        .filter(|store| store != "-")
        .map(PathBuf::from);
    let threads = arguments.next().and_then(|threads| threads.parse().ok());
    let shows_text = arguments.next().is_some();
    let defaults = Setup::default();
    let document = Document::open(Path::new(&path), None).expect("the file should open");
    let layers = TextLayers::new(document);
    let begin = usage();
    let started = Instant::now();
    let room = ReadingRoom::open(Setup {
        models: ModelSource::Usual,
        store,
        threads: threads.unwrap_or(defaults.threads),
    });
    let (sender, updates) = channel();
    let reading = room.read(layers.clone(), None, move |progress| {
        let _ = sender.send(progress);
    });
    let _search = std::env::var("QUERY").ok().map(|query| {
        std::thread::sleep(Duration::from_millis(300));
        let pattern = SearchPattern::new(&query, SearchOptions::default());
        layers.search(pattern, 0, move |update| {
            for found in &update.matches {
                println!(
                    "{:6.2} s page {} {:?} {:?}",
                    started.elapsed().as_secs_f64(),
                    found.page + 1,
                    found.likeness(),
                    found.context.found
                );
            }
        })
    });
    let mut first = None;
    let (mut most_here, mut most_in_helpers) = (0, 0);
    loop {
        if let Ok(progress) = updates.recv_timeout(Duration::from_millis(20))
            && progress.page.is_some()
        {
            first = first.or(Some(started.elapsed()));
        }
        let now = usage();
        most_here = most_here.max(now.memory);
        most_in_helpers = most_in_helpers.max(now.memory_of_helpers);
        if !matches!(
            reading.progress().state,
            ReadingState::Checking | ReadingState::Reading
        ) {
            break;
        }
    }
    let finished = started.elapsed();
    let progress = reading.progress();
    std::thread::sleep(Duration::from_secs(1));
    let after = usage();
    println!(
        "{:?}: {} of {} pages read ({} in the document), first after {:.2} s, all after {:.2} s",
        progress.state,
        progress.read,
        progress.expected,
        layers.page_count(),
        first.unwrap_or_default().as_secs_f64(),
        finished.as_secs_f64(),
    );
    println!(
        "processor time {:.1} s here and {:.1} s in the helpers",
        after.here - begin.here,
        after.in_helpers - begin.in_helpers,
    );
    println!(
        "memory before {} MB, at most {} MB here and {} MB in the helpers, one second after {} MB and {} MB",
        begin.memory, most_here, most_in_helpers, after.memory, after.memory_of_helpers,
    );
    if shows_text {
        for page in 0..layers.page_count() {
            if let Some(layer) = layers.get(page) {
                let text = layer.text_in(0..layer.len(), LineBreaks::KeepLines);
                println!("==== {}\n{text}", page + 1);
            }
        }
    }
}

struct Usage {
    here: f64,
    in_helpers: f64,
    memory: usize,
    memory_of_helpers: usize,
}

fn file(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn memory_of(process: &str) -> usize {
    let pages: usize = file(&format!("/proc/{process}/statm"))
        .split_whitespace()
        .nth(1)
        .and_then(|pages| pages.parse().ok())
        .unwrap_or(0);
    pages * 4096 / 1_000_000
}

fn usage() -> Usage {
    let status = file("/proc/self/stat");
    let ticks: Vec<f64> = status
        .rsplit(')')
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .skip(11)
        .take(4)
        .filter_map(|field| field.parse().ok())
        .collect();
    let threads = std::fs::read_dir("/proc/self/task").into_iter().flatten();
    let helpers: usize = threads
        .flatten()
        .map(|thread| file(&thread.path().join("children").to_string_lossy()))
        .flat_map(|children| {
            children
                .split_whitespace()
                .map(memory_of)
                .collect::<Vec<usize>>()
        })
        .sum();
    Usage {
        here: ticks.iter().take(2).sum::<f64>() / 100.0,
        in_helpers: ticks.iter().skip(2).sum::<f64>() / 100.0,
        memory: memory_of("self"),
        memory_of_helpers: helpers,
    }
}
