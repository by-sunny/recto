use recto_document::Document;
use recto_text::TextLayers;
use std::path::Path;
use std::time::Instant;

fn main() {
    for path in std::env::args().skip(1) {
        let document = Document::open(Path::new(&path), None).expect("the file should open");
        let layers = TextLayers::new(document);
        let mut characters = 0;
        let mut times: Vec<(f64, usize)> = (0..layers.page_count())
            .map(|page| {
                let started = Instant::now();
                let layer = layers.get(page);
                characters += layer.map_or(0, |layer| layer.len());
                (started.elapsed().as_secs_f64() * 1000.0, page + 1)
            })
            .collect();
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize].0;
        let total: f64 = times.iter().map(|(time, _)| time).sum();
        println!(
            "{path}\n  {} pages, {characters} characters, {} KiB: median {:.2} ms, p95 {:.2} ms, slowest {:.2} ms (page {}), all pages {total:.0} ms",
            times.len(),
            layers.memory_used() / 1024,
            at(0.5),
            at(0.95),
            at(1.0),
            times[times.len() - 1].1,
        );
    }
}
