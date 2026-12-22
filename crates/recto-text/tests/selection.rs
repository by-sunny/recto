mod support;

use recto_document::PagePoint;
use recto_text::{
    LineBreaks, Selection, SelectionUnit, TextLayer, TextLayers, TextPosition, TextQuad,
};
use support::*;

const LEFT: Column = Column {
    x: 50.0,
    top: 100.0,
    width: 230.0,
    size: 10.0,
};

const STORY: [&str; 4] = [
    "The quick brown fox jumps over the lazy dog while",
    "seventeen curious badgers examine a mysterious exam-",
    "ple of a wooden crate that was left on the pier, and",
    "nobody noticed anything at all.",
];

const REPLY: [&str; 4] = [
    "Meanwhile the harbour master counted all the ships",
    "arriving from distant islands and wrote their names",
    "into a heavy leather book, which he kept on a shelf",
    "beside the window.",
];

fn two_columns() -> String {
    let right = Column { x: 300.0, ..LEFT };
    LEFT.lines(&STORY).concat() + &right.lines(&REPLY).concat()
}

fn select(layer: &TextLayer, unit: SelectionUnit, from: PagePoint, to: PagePoint) -> Selection {
    let mut selection = Selection::begin(layer, 0, from, unit);
    selection.extend_to(layer, 0, to);
    selection
}

fn text_of(layer: &TextLayer, selection: &Selection) -> String {
    layer.text_in(selection.range_on(0, layer), LineBreaks::JoinParagraphs)
}

fn assert_seamless(areas: &[TextQuad]) {
    for pair in areas.windows(2) {
        let (upper, lower) = (pair[0].bounds(), pair[1].bounds());
        assert!(
            (upper.bottom - lower.top).abs() < 0.001,
            "{upper:?} {lower:?}"
        );
    }
}

#[test]
fn selects_by_character_in_both_directions() {
    let layer = layer(two_columns());
    let from = point_of(&layer, "quick");
    let to = point_of(&layer, " fox");
    let forwards = select(&layer, SelectionUnit::Character, from, to);
    let backwards = select(&layer, SelectionUnit::Character, to, from);
    assert_eq!(text_of(&layer, &forwards), "quick brown");
    assert_eq!(text_of(&layer, &backwards), "quick brown");
    assert_eq!(forwards.areas_on(0, &layer), backwards.areas_on(0, &layer));
    assert!(Selection::begin(&layer, 0, from, SelectionUnit::Character).is_empty());
}

#[test]
fn a_selection_inside_one_column_leaves_the_other_alone() {
    let layer = layer(two_columns());
    let selection = select(
        &layer,
        SelectionUnit::Character,
        point_of(&layer, "brown"),
        point_of(&layer, " crate"),
    );
    assert_eq!(
        text_of(&layer, &selection),
        "brown fox jumps over the lazy dog while seventeen curious badgers examine a mysterious \
         example of a wooden"
    );
    let areas = selection.areas_on(0, &layer);
    assert_eq!(areas.len(), 3);
    assert_seamless(&areas);
    for area in &areas {
        assert!(area.is_axis_aligned());
        assert!(area.bounds().left >= 49.9 && area.bounds().right <= 280.1);
    }
}

#[test]
fn dragging_through_the_gutter_stays_in_the_column() {
    let layer = layer(two_columns());
    let start = point_of(&layer, "brown");
    let third_line = point_of(&layer, "wooden").y;
    let selection = select(
        &layer,
        SelectionUnit::Character,
        start,
        at(286.0, third_line),
    );
    assert!(text_of(&layer, &selection).ends_with("left on the pier, and"));
}

#[test]
fn positions_outside_the_text_snap_to_its_ends() {
    let layer = layer(two_columns());
    assert_eq!(layer.position_near(at(120.0, 20.0)), 0);
    assert_eq!(layer.position_near(at(20.0, 100.0)), 0);
    let end = layer.position_near(at(400.0, 700.0));
    assert_eq!(end, layer.len());
    let end_of_short_line = layer.position_near(at(270.0, point_of(&layer, "nobody").y));
    let before = layer.text_in(0..end_of_short_line, LineBreaks::JoinParagraphs);
    assert!(before.ends_with("anything at all."), "{before}");
}

#[test]
fn double_click_selects_words_and_extends_by_words() {
    let layer = layer(two_columns());
    let word = Selection::begin(&layer, 0, point_of(&layer, "rious"), SelectionUnit::Word);
    assert_eq!(text_of(&layer, &word), "curious");
    let mut words = word.clone();
    words.extend_to(&layer, 0, point_of(&layer, "teen"));
    assert_eq!(text_of(&layer, &words), "seventeen curious");
    words.extend_to(&layer, 0, point_of(&layer, "dgers"));
    assert_eq!(text_of(&layer, &words), "curious badgers");
}

#[test]
fn double_click_selects_both_halves_of_a_hyphenated_word() {
    let layer = layer(two_columns());
    for half in ["exam-", "ple"] {
        let word = Selection::begin(&layer, 0, point_of(&layer, half), SelectionUnit::Word);
        assert_eq!(text_of(&layer, &word), "example");
        assert_eq!(word.areas_on(0, &layer).len(), 2);
    }
}

#[test]
fn words_follow_the_unicode_rules() {
    let content = put(
        SERIF,
        10.0,
        50.0,
        100.0,
        "It’s 3.14, (really) größer than some_name!",
    );
    let layer = layer(content);
    for (inside, word) in [
        ("t’s", "It’s"),
        (".14", "3.14"),
        ("ally", "really"),
        ("ößer", "größer"),
        ("_name", "some_name"),
        ("(", "("),
    ] {
        let range = layer.word_around(offset_of(&layer, inside));
        assert_eq!(layer.text_in(range, LineBreaks::KeepLines), word);
    }
}

#[test]
fn triple_click_selects_a_line_or_a_paragraph() {
    let layer = layer(two_columns());
    let point = point_of(&layer, "curious");
    let line = Selection::begin(&layer, 0, point, SelectionUnit::Line);
    assert_eq!(
        text_of(&layer, &line),
        "seventeen curious badgers examine a mysterious exam-"
    );
    let paragraph = Selection::begin(&layer, 0, point, SelectionUnit::Paragraph);
    let text = text_of(&layer, &paragraph);
    assert!(text.starts_with("The quick") && text.ends_with("anything at all."));
    assert!(!text.contains('\n'));
}

#[test]
fn hit_testing_tells_text_from_empty_space() {
    let layer = layer(put(SANS, 12.0, 50.0, 100.0, "two words"));
    let letter = point_of(&layer, "o words");
    assert_eq!(layer.character_at(letter), Some(2));
    assert_eq!(layer.word_at(letter), Some(0..3));
    let space = point_of(&layer, " words");
    assert_eq!(layer.character_at(space), Some(3));
    assert_eq!(layer.word_at(space), None);
    for outside in [
        at(40.0, 96.0),
        at(300.0, 96.0),
        at(60.0, 80.0),
        at(60.0, 120.0),
    ] {
        assert_eq!(layer.character_at(outside), None);
        assert_eq!(layer.word_at(outside), None);
    }
}

#[test]
fn turned_text_has_turned_areas() {
    let content = "BT /F1 20 Tf 0.866 0.5 -0.5 0.866 200 400 Tm (Thirty degrees) Tj ET\n";
    let layer = layer(content);
    let areas = layer.areas(0..layer.len());
    let [area] = areas.as_slice() else {
        panic!("one line has one area");
    };
    assert!(!area.is_axis_aligned());
    let rise = area.top_start.y - area.top_end.y;
    let run = area.top_end.x - area.top_start.x;
    assert!((rise / run - 0.5774).abs() < 0.001);
    assert!((area.bottom_start.x - 200.0).abs() < 5.0);
    assert!((area.bottom_start.y - 400.0).abs() < 6.0);
    let middle = at(
        (area.top_start.x + area.bottom_end.x) / 2.0,
        (area.top_start.y + area.bottom_end.y) / 2.0,
    );
    assert!(area.contains(middle));
    assert!(layer.character_at(middle).is_some());
    let above_the_slope = at(area.top_start.x + 5.0, area.top_end.y + 5.0);
    assert!(layer.character_at(above_the_slope).is_none());
}

#[test]
fn a_watermark_does_not_catch_the_selection() {
    let content = LEFT.lines(&STORY).concat()
        + "BT /F1 60 Tf 0.7071 0.7071 -0.7071 0.7071 100 620 Tm (DRAFT) Tj ET\n";
    let layer = layer(content);
    let from = point_of(&layer, "quick");
    for x in (60..280).step_by(7) {
        for y in (105..145).step_by(5) {
            let selection = select(
                &layer,
                SelectionUnit::Character,
                from,
                at(x as f32, y as f32),
            );
            assert!(!text_of(&layer, &selection).contains("DRAFT"));
        }
    }
}

fn three_pages() -> TextLayers {
    layers(vec![
        put(SERIF, 10.0, 50.0, 100.0, "First page ends with a hyphen-").into(),
        put(SERIF, 10.0, 50.0, 100.0, "ated word. Second page.").into(),
        put(SERIF, 10.0, 50.0, 100.0, "Third page.").into(),
    ])
}

#[test]
fn selections_run_across_pages() {
    let layers = three_pages();
    let (first, third) = (layers.get(0).unwrap(), layers.get(2).unwrap());
    let mut selection = Selection::begin(
        &first,
        0,
        point_of(&first, "ends"),
        SelectionUnit::Character,
    );
    selection.extend_to(&third, 2, point_of(&third, " page"));
    assert_eq!(selection.pages(), 0..=2);
    assert_eq!(
        selection.text(&layers, LineBreaks::JoinParagraphs),
        "ends with a hyphenated word. Second page.\nThird"
    );
    let second = layers.get(1).unwrap();
    assert_eq!(selection.range_on(1, &second), 0..second.len());
    assert_eq!(selection.range_on(3, &second), 0..0);
    assert_eq!(selection.areas_on(2, &third).len(), 1);
}

#[test]
fn select_all_covers_every_page() {
    let layers = three_pages();
    let selection = Selection::whole_document(layers.page_count());
    assert_eq!(
        selection.text(&layers, LineBreaks::JoinParagraphs),
        "First page ends with a hyphenated word. Second page.\nThird page."
    );
    let many = (0..40)
        .map(|page| put(SERIF, 10.0, 50.0, 100.0, &format!("Page {page}")).into())
        .collect();
    let text = Selection::whole_document(40).text(&layers_of(many), LineBreaks::KeepLines);
    let expected: Vec<String> = (0..40).map(|page| format!("Page {page}")).collect();
    assert_eq!(text, expected.join("\n"));
}

fn layers_of(pages: Vec<Page>) -> TextLayers {
    layers(pages)
}

#[test]
fn a_range_can_be_selected_directly() {
    let layers = three_pages();
    let selection = Selection::of_range(1, 0..4);
    assert_eq!(selection.start(), TextPosition { page: 1, offset: 0 });
    assert_eq!(selection.end(), TextPosition { page: 1, offset: 4 });
    assert_eq!(selection.text(&layers, LineBreaks::KeepLines), "ated");
}

#[test]
fn an_empty_page_offers_an_empty_selection() {
    let layer = layer("");
    assert!(layer.is_empty());
    let selection = select(
        &layer,
        SelectionUnit::Word,
        at(10.0, 10.0),
        at(500.0, 500.0),
    );
    assert!(selection.is_empty());
    assert!(selection.areas_on(0, &layer).is_empty());
    assert_eq!(layer.word_around(5), 0..0);
    assert_eq!(layer.paragraph_around(0), 0..0);
}
