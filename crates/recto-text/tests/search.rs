mod support;

use recto_text::{
    LineBreaks, SearchMatch, SearchOptions, SearchPattern, SearchState, SearchUpdate, TextLayers,
};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use support::*;

const EVERYTHING: SearchOptions = SearchOptions {
    match_case: true,
    match_accents: true,
    whole_words: true,
};

fn found(content: &str, query: &str, options: SearchOptions) -> Vec<String> {
    let layer = layer(content);
    layer
        .find(&SearchPattern::new(query, options))
        .into_iter()
        .map(|range| layer.text_in(range, LineBreaks::JoinParagraphs))
        .collect()
}

fn line(text: &str) -> String {
    put(SERIF, 10.0, 50.0, 100.0, text)
}

fn start(layers: &TextLayers, query: &str, first_page: usize) -> Receiver<SearchUpdate> {
    let (sender, receiver) = channel();
    let pattern = SearchPattern::new(query, SearchOptions::default());
    let search = layers.search(pattern, first_page, move |update| {
        let _ = sender.send(update);
    });
    std::mem::forget(search);
    receiver
}

fn collect(updates: &Receiver<SearchUpdate>) -> (Vec<SearchMatch>, SearchUpdate) {
    let mut matches = Vec::new();
    loop {
        let update = updates
            .recv_timeout(Duration::from_secs(20))
            .expect("the search reports until it ends");
        matches.extend(update.matches.clone());
        if update.state != SearchState::Running {
            return (matches, update);
        }
    }
}

#[test]
fn case_and_accents_are_ignored_by_default() {
    let content = line("Übergrößen, über Straße und STRASSE; Café und cafe");
    let loose = SearchOptions::default();
    assert_eq!(found(&content, "ü", loose), ["Ü", "ü", "u", "u"]);
    assert_eq!(found(&content, "uber", loose), ["Über", "über"]);
    assert_eq!(found(&content, "über", loose), ["Über", "über"]);
    assert_eq!(found(&content, "strasse", loose), ["Straße", "STRASSE"]);
    assert_eq!(found(&content, "straße", loose), ["Straße", "STRASSE"]);
    assert_eq!(found(&content, "GRÖSSEN", loose), ["größen"]);
    assert_eq!(found(&content, "café", loose), ["Café", "cafe"]);
}

#[test]
fn exact_case_accents_and_whole_words_can_be_demanded() {
    let content = line("Tür Tur tür Haustür Türen");
    let with = |match_case, match_accents, whole_words| SearchOptions {
        match_case,
        match_accents,
        whole_words,
    };
    assert_eq!(found(&content, "tür", with(false, false, false)).len(), 5);
    assert_eq!(
        found(&content, "Tür", with(true, false, false)),
        ["Tür", "Tur", "Tür"]
    );
    assert_eq!(
        found(&content, "tür", with(false, true, false)),
        ["Tür", "tür", "tür", "Tür"]
    );
    assert_eq!(
        found(&content, "tür", with(false, false, true)),
        ["Tür", "Tur", "tür"]
    );
    assert_eq!(found(&content, "tür", EVERYTHING), ["tür"]);
    assert_eq!(found(&line("Maß Mass"), "Maß", EVERYTHING), ["Maß"]);
}

#[test]
fn matches_span_line_breaks_and_hyphenation() {
    let content = put(SERIF, 10.0, 50.0, 100.0, "The internationali-")
        + &put(SERIF, 10.0, 50.0, 112.0, "zation of well-known soft-")
        + &put(SERIF, 10.0, 50.0, 124.0, "ware");
    let layer = layer(content.as_str());
    let find = |query: &str| layer.find(&SearchPattern::new(query, SearchOptions::default()));
    let word = find("internationalization");
    assert_eq!(word.len(), 1);
    assert_eq!(layer.areas(word[0].clone()).len(), 2);
    assert_eq!(find("The internationalization of").len(), 1);
    assert_eq!(find("known software").len(), 1);
    assert_eq!(find("soft-ware").len(), 1);
    assert_eq!(find("well-known").len(), 1);
    assert_eq!(find("of  well").len(), 1);
    assert_eq!(find("wellknown").len(), 0);
}

#[test]
fn typographic_signs_match_plain_ones() {
    let content = line("Don’t say \u{0093}no\u{0094} in 2010\u{0096}2020");
    let loose = SearchOptions::default();
    assert_eq!(found(&content, "don't say \"no\"", loose).len(), 1);
    assert_eq!(found(&content, "2010-2020", loose).len(), 1);
    let ligature = raw(MAPPED, 12.0, 50.0, 100.0, "(a\\001ne) Tj");
    assert_eq!(found(&ligature, "ffi", loose), ["ffi"]);
    assert_eq!(found(&ligature, "ine", loose), ["ine"]);
}

#[test]
fn an_empty_query_finds_nothing() {
    for query in ["", "   ", "\u{00AD}"] {
        assert!(SearchPattern::new(query, SearchOptions::default()).is_empty());
        assert!(found(&line("some text"), query, SearchOptions::default()).is_empty());
        let updates = start(&layers(vec![line("some text").into()]), query, 0);
        let (matches, last) = collect(&updates);
        assert!(matches.is_empty());
        assert_eq!(last.state, SearchState::Finished);
    }
}

fn numbered_pages(count: usize) -> TextLayers {
    layers(
        (0..count)
            .map(|page| {
                let text = if page % 2 == 0 {
                    format!("Even page {page} mentions a lighthouse on the northern coast.")
                } else {
                    format!("Odd page {page} is quiet.")
                };
                line(&text).into()
            })
            .collect(),
    )
}

#[test]
fn the_search_starts_at_the_current_page_and_wraps_around() {
    let updates = start(&numbered_pages(100), "lighthouse", 41);
    let (matches, last) = collect(&updates);
    let pages: Vec<usize> = matches.iter().map(|found| found.page).collect();
    let expected: Vec<usize> = (42..100).step_by(2).chain((0..41).step_by(2)).collect();
    assert_eq!(pages, expected);
    assert_eq!(last.state, SearchState::Finished);
    assert_eq!((last.pages_searched, last.page_count), (100, 100));
}

#[test]
fn matches_carry_their_areas_and_surrounding_text() {
    let (matches, _) = collect(&start(&numbered_pages(3), "LIGHTHOUSE", 2));
    let found = &matches[0];
    assert_eq!(found.page, 2);
    assert_eq!(found.areas.len(), 1);
    assert_eq!(found.context.before, "Even page 2 mentions a ");
    assert_eq!(found.context.found, "lighthouse");
    assert_eq!(found.context.after, " on the northern coast.");
}

#[test]
fn long_surroundings_are_cut_at_words() {
    let text = "one two three four five six seven eight nine ten eleven twelve needle \
                thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty one two three four";
    let content = put(SERIF, 6.0, 20.0, 100.0, text);
    let (matches, _) = collect(&start(&layers(vec![content.into()]), "needle", 0));
    let context = &matches[0].context;
    assert!(context.before.starts_with("six seven"));
    assert!(context.before.ends_with("twelve "));
    assert!(context.after.starts_with(" thirteen"));
    assert!(text.contains(&format!("{} ", context.after.trim())));
    assert!(context.after.chars().count() <= 80);
}

#[test]
fn a_cancelled_search_goes_quiet() {
    let layers = numbered_pages(300);
    let (sender, receiver) = channel();
    let pattern = SearchPattern::new("page", SearchOptions::default());
    let search = layers.search(pattern, 0, move |update| {
        let _ = sender.send(update);
    });
    receiver
        .recv_timeout(Duration::from_secs(20))
        .expect("the first pages report");
    search.cancel();
    while receiver.recv_timeout(Duration::from_secs(20)).is_ok() {}
    assert!(receiver.recv().is_err());

    let (sender, receiver) = channel();
    drop(layers.search(
        SearchPattern::new("quiet", SearchOptions::default()),
        0,
        move |update| {
            let _ = sender.send(update);
        },
    ));
    let last = receiver.iter().last();
    assert!(last.is_none_or(|update| update.state == SearchState::Running));
}

#[test]
fn too_many_matches_end_the_search() {
    let crowded: Vec<Page> = (0..12)
        .map(|_| {
            (0..90)
                .map(|row| put(SANS, 5.0, 10.0, 20.0 + 8.0 * row as f32, &"ab ".repeat(40)))
                .collect::<String>()
                .into()
        })
        .collect();
    let (matches, last) = collect(&start(&layers(crowded), "a", 0));
    assert_eq!(last.state, SearchState::TooManyMatches);
    assert_eq!(matches.len(), 20_000);
}

#[test]
fn several_searches_share_the_layers() {
    let layers = numbered_pages(60);
    let updates: Vec<_> = ["lighthouse", "quiet", "page"]
        .iter()
        .map(|query| start(&layers, query, 10))
        .collect();
    let counts: Vec<usize> = updates
        .iter()
        .map(|update| collect(update).0.len())
        .collect();
    assert_eq!(counts, [30, 30, 60]);
}
