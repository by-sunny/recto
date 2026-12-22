use recto_document::Document;
use recto_text::{LineBreaks, SearchOptions, SearchPattern, SearchState, Selection, TextLayers};
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const ROUNDS: usize = 9;

struct Timing {
    first: Duration,
    total: Duration,
    matches: usize,
}

fn search(layers: &TextLayers, query: &str, first_page: usize) -> Timing {
    let (sender, receiver) = channel();
    let started = Instant::now();
    let pattern = SearchPattern::new(query, SearchOptions::default());
    let _search = layers.search(pattern, first_page, move |update| {
        let _ = sender.send(update);
    });
    let mut first = None;
    let mut matches = 0;
    for update in receiver {
        if !update.matches.is_empty() {
            first.get_or_insert_with(|| started.elapsed());
        }
        matches += update.matches.len();
        if update.state != SearchState::Running {
            break;
        }
    }
    let total = started.elapsed();
    Timing {
        first: first.unwrap_or(total),
        total,
        matches,
    }
}

fn report(name: &str, mut timings: Vec<Timing>) {
    let milliseconds = |time: Duration| time.as_secs_f64() * 1000.0;
    timings.sort_by_key(|timing| timing.total);
    let middle = &timings[timings.len() / 2];
    let mut first: Vec<Duration> = timings.iter().map(|timing| timing.first).collect();
    first.sort();
    println!(
        "{name}: {} matches, first after {:.1} ms, all after {:.1} ms (fastest {:.1} ms)",
        middle.matches,
        milliseconds(first[first.len() / 2]),
        milliseconds(middle.total),
        milliseconds(timings[0].total),
    );
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let path = arguments
        .next()
        .expect("usage: measure_search FILE QUERY...");
    let document = Document::open(Path::new(&path), None).expect("the file should open");
    let first_page = document.page_count() / 2;
    for query in arguments {
        let fresh = (0..ROUNDS)
            .map(|_| search(&TextLayers::new(document.clone()), &query, first_page))
            .collect();
        report(&format!("{query:?} without layers"), fresh);
        let layers = TextLayers::new(document.clone());
        search(&layers, &query, first_page);
        let ready = (0..ROUNDS)
            .map(|_| search(&layers, &query, first_page))
            .collect();
        report(&format!("{query:?} with layers"), ready);
    }
    let layers = TextLayers::new(document);
    let started = Instant::now();
    let text = Selection::whole_document(layers.page_count()).text(&layers, LineBreaks::default());
    println!(
        "copy everything: {} KiB in {:.1} ms",
        text.len() / 1024,
        started.elapsed().as_secs_f64() * 1000.0
    );
}
