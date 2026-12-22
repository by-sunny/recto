mod support;

use recto_document::PagePoint;
use recto_text::{
    Likeness, LineBreaks, RecognizedCharacter, RecognizedLine, SearchOptions, SearchPattern,
    SearchResults, SearchState, Selection, TextLayer, TextLayers,
};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;
use support::*;

struct Hand {
    size: f32,
    degrees: f32,
    certainty: f32,
}

const CLEAR: Hand = Hand {
    size: 12.0,
    degrees: 0.0,
    certainty: 1.0,
};

const UNSURE: Hand = Hand {
    certainty: 0.6,
    ..CLEAR
};

fn read(hand: &Hand, x: f32, y: f32, text: &str) -> RecognizedLine {
    let width = hand.size * 0.5;
    let angle = hand.degrees.to_radians();
    RecognizedLine {
        origin: PagePoint { x, y },
        direction: (angle.cos(), angle.sin()),
        size: hand.size,
        characters: text
            .chars()
            .enumerate()
            .map(|(index, value)| RecognizedCharacter {
                value,
                start: width * index as f32,
                end: width * (index + 1) as f32,
                certainty: hand.certainty,
                alternatives: [None; 2],
            })
            .collect(),
    }
}

fn layer_with(content: &str, lines: Vec<RecognizedLine>) -> Arc<TextLayer> {
    let layers = layers(vec![content.into()]);
    layers.add_recognized(0, &lines);
    layers.get(0).expect("the page exists")
}

fn similar(layer: &TextLayer, query: &str) -> Vec<String> {
    layer
        .find_similar(&SearchPattern::new(query, SearchOptions::default()))
        .into_iter()
        .map(|range| layer.text_in(range, LineBreaks::JoinParagraphs))
        .collect()
}

fn exact(layer: &TextLayer, query: &str) -> Vec<String> {
    layer
        .find(&SearchPattern::new(query, SearchOptions::default()))
        .into_iter()
        .map(|range| layer.text_in(range, LineBreaks::JoinParagraphs))
        .collect()
}

#[test]
fn recognized_lines_can_be_searched_selected_and_copied() {
    let layer = layer_with(
        "",
        vec![
            read(&CLEAR, 50.0, 100.0, "Die Straße führt über"),
            read(&CLEAR, 50.0, 116.0, "den Fluss."),
        ],
    );
    assert_eq!(
        layer.text_in(0..layer.len(), LineBreaks::KeepLines),
        "Die Straße führt über\nden Fluss."
    );
    assert_eq!(exact(&layer, "strasse"), ["Straße"]);
    assert!(layer.is_recognized(0..3) && layer.has_recognized_text());
    let word = layer.word_at(at(80.0, 97.0)).unwrap();
    assert_eq!(layer.text_in(word.clone(), LineBreaks::KeepLines), "Straße");
    let area = layer.tight_areas(word)[0].bounds();
    assert!((area.left - 74.0).abs() < 0.1 && (area.right - 110.0).abs() < 0.1);
    assert!(area.top < 95.0 && area.top > 88.0 && area.bottom > 100.0 && area.bottom < 105.0);
}

#[test]
fn real_text_wins_over_recognized_text_in_the_same_place() {
    let real = put(SERIF, 12.0, 50.0, 100.0, "Aufgabe 1");
    let width = width_of(SERIF, 12.0, "Aufgabe 1");
    let layer = layer_with(
        &real,
        vec![
            read(&CLEAR, 50.0, 100.0, "Aufqabe l"),
            read(&CLEAR, 50.0 + width + 10.0, 100.0, "gelöst"),
        ],
    );
    let text = layer.text();
    assert!(
        text.starts_with("Aufgabe 1") && text.ends_with("gelöst"),
        "{text}"
    );
    assert!(!text.contains("Aufqabe"));
    assert!(!layer.is_recognized(0..9));
    assert!(layer.is_recognized(layer.len() - 6..layer.len()));
}

#[test]
fn marks_follow_the_tilt_of_a_line() {
    let hand = Hand {
        degrees: 3.0,
        ..CLEAR
    };
    let layer = layer_with(
        "",
        vec![
            read(&CLEAR, 50.0, 60.0, "eine gerade Zeile darüber"),
            read(&hand, 50.0, 100.0, "schief geschrieben"),
        ],
    );
    let start = offset_of(&layer, "schief");
    let area = layer.tight_areas(start..start + 18)[0];
    let slope = (area.top_end.y - area.top_start.y) / (area.top_end.x - area.top_start.x);
    assert!(
        (slope - 3.0_f32.to_radians().tan()).abs() < 0.002,
        "{slope}"
    );
    let along = 105.0;
    let end = at(
        50.0 + along,
        100.0 + along * 3.0_f32.to_radians().tan() - 3.0,
    );
    let found = layer.word_at(end).unwrap();
    assert_eq!(layer.text_in(found, LineBreaks::KeepLines), "geschrieben");
}

#[test]
fn steep_lines_get_their_own_direction() {
    let upwards = Hand {
        degrees: -90.0,
        ..CLEAR
    };
    let layer = layer_with(
        "",
        vec![
            read(&CLEAR, 50.0, 60.0, "waagrecht"),
            read(&upwards, 30.0, 300.0, "Achse"),
        ],
    );
    let start = offset_of(&layer, "Achse");
    let area = layer.tight_areas(start..start + 5)[0].bounds();
    assert!(area.height() > 25.0 && area.width() < 14.0, "{area:?}");
    assert!((area.bottom - 300.0).abs() < 0.1);
}

#[test]
fn notes_beside_text_are_read_after_it_and_tables_row_by_row() {
    let mut lines: Vec<RecognizedLine> = (0..5)
        .map(|row| {
            let y = 100.0 + 16.0 * row as f32;
            read(&CLEAR, 50.0, y, "links steht der ganze Text")
        })
        .collect();
    lines.extend((0..4).map(|row| read(&CLEAR, 300.0, 107.0 + 19.0 * row as f32, "eine Notiz")));
    let layer = layer_with("", lines);
    let text = layer.text_in(0..layer.len(), LineBreaks::KeepLines);
    assert!(text.rfind("links") < text.find("Notiz"), "{text}");

    let cells = (0..4)
        .flat_map(|row| {
            let y = 100.0 + 20.0 * row as f32;
            [
                read(&CLEAR, 50.0, y, &format!("200{row}")),
                read(&CLEAR, 150.0, y, &format!("{row} t")),
            ]
        })
        .collect();
    let table = layer_with("", cells);
    assert_eq!(
        table.text_in(0..table.len(), LineBreaks::KeepLines),
        "2000\t0 t\n2001\t1 t\n2002\t2 t\n2003\t3 t"
    );
}

#[test]
fn a_table_with_uneven_base_lines_is_read_row_by_row() {
    let hand = Hand {
        size: 11.37,
        ..CLEAR
    };
    let cells = [
        (190.63, 99.22, "Menge"),
        (70.33, 99.73, "Jahr"),
        (310.79, 99.95, "Preis"),
        (310.04, 123.13, "7,50"),
        (189.91, 123.85, "41 t"),
        (70.44, 124.12, "2001"),
        (310.52, 146.82, "8,20"),
        (189.92, 147.61, "43 t"),
        (70.44, 147.96, "2002"),
        (310.03, 171.03, "9,90"),
        (190.42, 171.81, "52 t"),
        (70.53, 172.84, "2005"),
    ];
    let lines = cells.map(|(x, y, text)| read(&hand, x, y, text)).to_vec();
    let layer = layer_with("", lines);
    assert_eq!(
        layer.text_in(0..layer.len(), LineBreaks::KeepLines),
        "Jahr\tMenge\tPreis\n2001\t41 t\t7,50\n2002\t43 t\t8,20\n2005\t52 t\t9,90"
    );
}

#[test]
fn reading_errors_are_forgiven() {
    let mut misread = read(&UNSURE, 50.0, 100.0, "die Balterienmasse nimmt zu");
    misread.characters[6].alternatives = [Some('k'), None];
    let layer = layer_with(
        "",
        vec![
            misread,
            read(&UNSURE, 50.0, 130.0, "Halb werts zeit"),
            read(&UNSURE, 50.0, 160.0, "zweiLösungen"),
            read(&UNSURE, 50.0, 190.0, "jede Minuk"),
        ],
    );
    assert_eq!(exact(&layer, "Bakterienmasse"), [""; 0]);
    assert_eq!(similar(&layer, "Bakterienmasse"), ["Balterienmasse"]);
    assert_eq!(similar(&layer, "bakterien"), ["Balterien"]);
    assert_eq!(similar(&layer, "Halbwertszeit"), ["Halb werts zeit"]);
    assert_eq!(similar(&layer, "zwei Lösungen"), ["zweiLösungen"]);
    assert_eq!(similar(&layer, "Minute"), ["Minuk"]);
    assert_eq!(similar(&layer, "nimmt"), [""; 0]);
}

#[test]
fn words_read_with_certainty_and_short_queries_stay_strict() {
    let layer = layer_with(
        "",
        vec![read(
            &CLEAR,
            50.0,
            100.0,
            "Das Wort war gut, der Kasten leer",
        )],
    );
    for query in ["Wert", "Kosten", "gar", "wie", "dar", "Lehrer"] {
        assert_eq!(similar(&layer, query), [""; 0], "{query}");
    }
    let unsure = layer_with("", vec![read(&UNSURE, 50.0, 100.0, "so ist es wie immer")]);
    for query in ["is", "se", "esw", "wort"] {
        assert_eq!(similar(&unsure, query), [""; 0], "{query}");
    }
    let real = support::layer(put(SERIF, 12.0, 50.0, 100.0, "Balterienmasse"));
    assert_eq!(similar(&real, "Bakterienmasse"), [""; 0]);
}

#[test]
fn strict_options_switch_the_forgiveness_off() {
    let layer = layer_with("", vec![read(&UNSURE, 50.0, 100.0, "Balterienmasse")]);
    let strict = SearchOptions {
        match_case: true,
        ..SearchOptions::default()
    };
    assert!(
        layer
            .find_similar(&SearchPattern::new("Bakterienmasse", strict))
            .is_empty()
    );
    let whole = SearchOptions {
        whole_words: true,
        ..SearchOptions::default()
    };
    let find = |query: &str| layer.find_similar(&SearchPattern::new(query, whole)).len();
    assert_eq!((find("Bakterienmasse"), find("Bakterien")), (1, 0));
}

#[test]
fn a_search_reports_pages_that_are_read_later() {
    let layers = TextLayers::new(document(vec![
        put(SERIF, 12.0, 50.0, 100.0, "Tangente").into(),
        "".into(),
        put(SERIF, 12.0, 50.0, 100.0, "eine Tangente").into(),
    ]));
    let (sender, updates) = channel();
    let pattern = SearchPattern::new("Tangente", SearchOptions::default());
    let search = layers.search(pattern, 1, move |update| {
        let _ = sender.send(update);
    });
    let mut results = SearchResults::starting_at(1, 3);
    let next = || updates.recv_timeout(Duration::from_secs(20)).unwrap();
    while results.state() == SearchState::Running {
        results.receive(next());
    }
    let pages = |results: &SearchResults| -> Vec<(usize, Likeness)> {
        results
            .matches()
            .iter()
            .map(|found| (found.page, found.likeness()))
            .collect()
    };
    assert_eq!(
        pages(&results),
        [(2, Likeness::Exact), (0, Likeness::Exact)]
    );
    results.step(1);
    results.step(1);
    assert_eq!(results.current().unwrap().page, 0);

    layers.add_recognized(
        1,
        &[
            read(&CLEAR, 50.0, 100.0, "die Tangente"),
            read(&UNSURE, 50.0, 150.0, "Tangenle"),
        ],
    );
    let update = next();
    assert_eq!(
        (update.refreshed, update.state),
        (Some(1), SearchState::Finished)
    );
    results.receive(update);
    assert_eq!(
        pages(&results),
        [
            (1, Likeness::Exact),
            (2, Likeness::Exact),
            (0, Likeness::Exact),
            (1, Likeness::Similar)
        ]
    );
    assert_eq!(results.position(), Some(2));
    let on_page: Vec<usize> = results.on_page(1).map(|(index, _)| index).collect();
    assert_eq!(on_page, [0, 3]);

    let mut on_a_note = results.matches()[0].clone();
    on_a_note.range = 0..0;
    results.add_beside_text(vec![on_a_note]);
    assert_eq!((pages(&results).len(), results.position()), (5, Some(3)));
    layers.add_recognized(1, &[]);
    results.receive(next());
    assert_eq!(pages(&results).len(), 3);
    assert_eq!(results.matches()[0].range, 0..0);
    assert_eq!(results.current().map(|found| found.page), Some(0));
    drop(search);
    layers.add_recognized(1, &[read(&CLEAR, 50.0, 100.0, "Tangente")]);
    assert!(updates.recv_timeout(Duration::from_millis(50)).is_err());
}

#[test]
fn a_selection_stays_on_its_words_when_a_page_was_read() {
    let real = put(SERIF, 12.0, 50.0, 200.0, "ausgewählt ist nur dieses Wort");
    let layers = layers(vec![real.into(), "".into()]);
    let before = layers.get(0).expect("the page exists");
    let start = offset_of(&before, "nur");
    let mut selection = Selection::of_range(0, start..start + 10);
    let mut whole = Selection::whole_document(2);
    assert_eq!(selection.text(&layers, LineBreaks::KeepLines), "nur dieses");

    layers.add_recognized(0, &[read(&CLEAR, 50.0, 100.0, "eine neue Zeile darüber")]);
    let after = layers.get(0).expect("the page exists");
    assert_ne!(selection.text(&layers, LineBreaks::KeepLines), "nur dieses");
    selection.follow(0, &before, &after);
    assert_eq!(selection.text(&layers, LineBreaks::KeepLines), "nur dieses");
    whole.follow(0, &before, &after);
    assert!(
        whole
            .text(&layers, LineBreaks::KeepLines)
            .starts_with("eine neue")
    );
    let last = offset_of(&before, "Wort");
    let mut at_the_end = Selection::of_range(0, last..before.len());
    layers.add_recognized(0, &[read(&CLEAR, 50.0, 300.0, "darunter")]);
    let with_more = layers.get(0).expect("the page exists");
    at_the_end.follow(0, &before, &with_more);
    assert_eq!(at_the_end.text(&layers, LineBreaks::KeepLines), "Wort");
    let mut from_the_start = Selection::of_range(0, 0..last);
    let text = from_the_start.text(
        &TextLayers::new(layers.document().clone()),
        LineBreaks::KeepLines,
    );
    from_the_start.follow(0, &before, &after);
    assert_eq!(
        from_the_start.range_on(0, &after).start,
        offset_of(&after, &text[..4])
    );

    let kept = selection.clone();
    selection.follow(1, &before, &after);
    assert_eq!(selection, kept);
}

#[test]
fn pictures_and_outlines_without_text_are_reported() {
    let picture = "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray \
                   /BitsPerComponent 8";
    let open = |content: String| {
        let bytes = pdf_with_resources(
            vec![content.into()],
            "/XObject << /P 3 0 R >>",
            &[(picture, "x")],
        );
        let document = recto_document::Document::from_bytes(bytes, None);
        TextLayers::new(document.expect("the document is valid"))
            .get(0)
            .expect("the page exists")
    };
    let placed = |x: i32, y: i32, width: i32, height: i32| {
        format!("q {width} 0 0 {height} {x} {y} cm /P Do Q\n")
    };
    let text: String = (0..20)
        .map(|row| {
            put(
                SERIF,
                12.0,
                50.0,
                60.0 + 14.0 * row as f32,
                "Der Text ist echt und lang.",
            )
        })
        .collect();

    let scan = open(placed(0, 0, 600, 800));
    let unread = scan.unread().expect("the scan is unread");
    assert!(unread.share_of_page > 0.95 && unread.letters_beside == 0);
    assert_eq!(unread.pictures.len(), 1);

    let mixed = open(text.clone() + &placed(50, 100, 300, 200));
    let unread = mixed.unread().expect("the picture is unread");
    assert!((0.1..0.2).contains(&unread.share_of_page), "{unread:?}");
    assert!(unread.letters_beside > 300);
    assert!(
        unread
            .areas
            .iter()
            .all(|area| area.top > 480.0 && area.right < 360.0)
    );

    assert!(
        open(text.clone() + &placed(50, 100, 20, 20))
            .unread()
            .is_none()
    );
    let behind = open(placed(45, 468, 145, 286) + &text);
    assert!(behind.unread().is_none(), "{:?}", behind.unread());
    let hidden = text.replace(" Tf", " Tf 3 Tr");
    assert!(open(placed(0, 0, 600, 800) + &hidden).unread().is_none());

    let letter = "0 0 m 3 0 l 4 6 5 6 6 0 c 9 0 l 6 9 l 2 9 l h f\n";
    let outlines: String = (0..60)
        .map(|index| format!("q 1 0 0 1 {} 500 cm {letter} Q\n", 50 + index * 8))
        .collect();
    assert!(open(outlines.clone()).unread().is_some());
    assert!(open(text + &outlines).unread().is_none());
    assert!(open(String::new()).unread().is_none());
}

#[test]
fn the_current_match_stays_in_its_place_when_text_appears_above_it() {
    let content = put(SERIF, 12.0, 50.0, 300.0, "Tangente eins")
        + &put(SERIF, 12.0, 50.0, 400.0, "Tangente zwei");
    let layers = layers(vec![content.into()]);
    let (sender, updates) = channel();
    let pattern = SearchPattern::new("Tangente", SearchOptions::default());
    let _search = layers.search(pattern, 0, move |update| {
        let _ = sender.send(update);
    });
    let next = || {
        updates
            .recv_timeout(Duration::from_secs(20))
            .expect("the search reports")
    };
    let mut results = SearchResults::starting_at(0, 1);
    while results.state() == SearchState::Running {
        results.receive(next());
    }
    results.select(0);
    let place = |results: &SearchResults| {
        let found = results.current().expect("a match is current");
        found.areas[0].bounds().top
    };
    let before = place(&results);
    layers.add_recognized(
        0,
        &[
            read(&CLEAR, 50.0, 100.0, "eine Tangente weiter oben im Bild"),
            read(
                &CLEAR,
                50.0,
                120.0,
                "und noch viel mehr Text in dieser Zeile",
            ),
        ],
    );
    results.receive(next());
    assert_eq!(results.matches().len(), 3);
    assert_eq!(results.position(), Some(1));
    assert!((place(&results) - before).abs() < 0.01);
}

#[test]
fn matches_of_a_page_are_counted_once_when_it_is_read_again() {
    let crowded: String = (0..60)
        .map(|row| put(SANS, 5.0, 10.0, 20.0 + 8.0 * row as f32, &"ab ".repeat(40)))
        .collect();
    let layers = layers((0..4).map(|_| crowded.clone().into()).collect());
    let (sender, updates) = channel();
    let search = layers.search(
        SearchPattern::new("a", SearchOptions::default()),
        0,
        move |update| {
            let _ = sender.send(update);
        },
    );
    let next = || {
        updates
            .recv_timeout(Duration::from_secs(20))
            .expect("the search reports")
    };
    let mut results = SearchResults::starting_at(0, 4);
    while results.state() == SearchState::Running {
        results.receive(next());
    }
    assert_eq!(results.matches().len(), 9_600);
    for _ in 0..8 {
        layers.add_recognized(2, &[read(&CLEAR, 50.0, 700.0, "a")]);
        results.receive(next());
        assert_eq!(results.state(), SearchState::Finished);
        assert_eq!(results.matches().len(), 9_601);
    }
    drop(search);
}

#[test]
fn hostile_recognized_lines_are_ignored() {
    let broken = |change: fn(&mut RecognizedLine)| {
        let mut line = read(&CLEAR, 50.0, 100.0, "kaputt");
        change(&mut line);
        line
    };
    let layer = layer_with(
        "",
        vec![
            broken(|line| line.size = f32::NAN),
            broken(|line| line.origin.x = f32::INFINITY),
            broken(|line| line.direction = (0.0, 0.0)),
            broken(|line| line.characters[2].start = f32::NAN),
            broken(|line| line.characters.clear()),
            broken(|line| line.origin.y = -5_000.0),
        ],
    );
    assert!(layer.len() <= 6);
    layers(vec!["".into()]).add_recognized(7, &[]);
}
