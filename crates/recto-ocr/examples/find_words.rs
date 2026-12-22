use recto_document::Document;
use recto_ocr::{ReadingRoom, ReadingState, Setup};
use recto_text::{Likeness, SearchOptions, SearchPattern, TextLayers};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn main() {
    recto_render::initialize();
    recto_ocr::initialize();
    let mut arguments = std::env::args().skip(1);
    let usage = "usage: find_words STORE QUERY,QUERY,... FILE...";
    let store = arguments.next().map(PathBuf::from).expect(usage);
    let queries = arguments.next().expect(usage);
    let room = ReadingRoom::open(Setup {
        store: Some(store),
        ..Setup::default()
    });
    let (mut exact_time, mut similar_time) = (Duration::ZERO, Duration::ZERO);
    let (mut slowest, mut letters, mut searches) = (Duration::ZERO, 0, 0_u32);
    for (number, path) in arguments.enumerate() {
        let document = Document::open(Path::new(&path), None).expect("the file should open");
        let layers = TextLayers::new(document);
        let reading = room.read(layers.clone(), None, |_| ());
        while !matches!(
            reading.progress().state,
            ReadingState::Finished | ReadingState::Unavailable
        ) {
            std::thread::sleep(Duration::from_millis(5));
        }
        for query in queries.split(',') {
            let pattern = SearchPattern::new(query, SearchOptions::default());
            for page in 0..layers.page_count() {
                let Some(layer) = layers.get(page) else {
                    continue;
                };
                let started = Instant::now();
                let exact = layer.find(&pattern);
                exact_time += started.elapsed();
                let started = Instant::now();
                let similar = layer.find_similar(&pattern);
                similar_time += started.elapsed();
                slowest = slowest.max(started.elapsed());
                (letters, searches) = (letters + layer.len(), searches + 1);
                let exact = exact.into_iter().map(|range| (Likeness::Exact, range));
                let similar = similar.into_iter().map(|range| (Likeness::Similar, range));
                let found = exact.chain(similar);
                for (likeness, range) in found {
                    let around = range.start.saturating_sub(20)..range.end + 20;
                    println!(
                        "{query}\t{likeness:?}\t{}\t{}\t{:?}\t{:?}",
                        number + 1,
                        page + 1,
                        layer.text_in(range, Default::default()),
                        layer.text_in(around, Default::default()),
                    );
                }
            }
        }
    }
    let microseconds = |time: Duration| time.as_secs_f64() * 1e6 / f64::from(searches.max(1));
    eprintln!(
        "{searches} page searches with {} letters each: exact {:.0} µs, similar {:.0} µs, slowest {:.2} ms",
        letters / searches.max(1) as usize,
        microseconds(exact_time),
        microseconds(similar_time),
        slowest.as_secs_f64() * 1e3
    );
}
