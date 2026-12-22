use recto_document::Document;
use recto_text::{LineBreaks, TextLayers};
use std::path::Path;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let path = arguments
        .next()
        .expect("usage: extract_text FILE [PAGE] [lines]");
    let page: Option<usize> = arguments.next().and_then(|page| page.parse().ok());
    let line_breaks = match arguments.next().as_deref() {
        Some("lines") => LineBreaks::KeepLines,
        _ => LineBreaks::JoinParagraphs,
    };
    let document = Document::open(Path::new(&path), None).expect("the file should open");
    let layers = TextLayers::new(document.clone());
    let pages = match page {
        Some(number) => number.saturating_sub(1)..number,
        None => 0..document.page_count(),
    };
    for page in pages {
        if let Some(layer) = layers.get(page) {
            println!("{}\u{000C}", layer.text_in(0..layer.len(), line_breaks));
        }
    }
}
