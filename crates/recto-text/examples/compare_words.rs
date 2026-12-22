use recto_document::Document;
use recto_text::{LineBreaks, TextLayers};
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use unicode_normalization::UnicodeNormalization;

type Counts = HashMap<String, i64>;

const SHOWN: usize = 15;

fn count_words(text: &str, step: i64, counts: &mut Counts) -> usize {
    let text: String = text.nfkc().collect();
    let words = text.split_whitespace();
    words
        .map(|word| *counts.entry(word.to_owned()).or_default() += step)
        .count()
}

fn most_frequent(counts: &Counts, sign: i64) -> String {
    let mut words: Vec<(&String, i64)> = counts
        .iter()
        .map(|(word, count)| (word, count * sign))
        .filter(|&(_, count)| count > 0)
        .collect();
    words.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    words
        .iter()
        .take(SHOWN)
        .map(|(word, count)| format!("{word} ×{count}"))
        .collect::<Vec<_>>()
        .join("  ")
}

fn main() {
    for path in std::env::args().skip(1) {
        let document = match Document::open(Path::new(&path), None) {
            Ok(document) => document,
            Err(error) => {
                println!("{path}: {error}");
                continue;
            }
        };
        let output = Command::new("pdftotext")
            .args([&path, "-"])
            .output()
            .expect("pdftotext should be installed");
        let reference = String::from_utf8_lossy(&output.stdout).into_owned();
        let layers = TextLayers::new(document);
        let mut words = 0;
        let mut all = Counts::new();
        let (mut missing, mut extra) = (0, 0);
        for (page, expected) in (0..layers.page_count()).zip(reference.split('\u{000C}')) {
            let Some(layer) = layers.get(page) else {
                continue;
            };
            let mut counts = Counts::new();
            let text = layer.text_in(0..layer.len(), LineBreaks::JoinParagraphs);
            count_words(&text, 1, &mut counts);
            words += count_words(expected, -1, &mut counts);
            for (word, count) in counts {
                extra += count.max(0);
                missing -= count.min(0);
                *all.entry(word).or_default() += count;
            }
        }
        println!("{path}: {words} words in pdftotext, {missing} missing, {extra} extra");
        if missing + extra > 0 {
            println!("  missing: {}", most_frequent(&all, -1));
            println!("  extra:   {}", most_frequent(&all, 1));
        }
    }
}
