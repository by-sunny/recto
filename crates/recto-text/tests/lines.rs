mod support;

use recto_text::LineBreaks;
use support::*;

const NARROW: Column = Column {
    x: 50.0,
    top: 100.0,
    width: 230.0,
    size: 10.0,
};

const STORY: [&str; 6] = [
    "The quick brown fox jumps over the lazy dog while",
    "seventeen curious badgers examine a mysterious exam-",
    "ple of a wooden crate that was left on the pier, and",
    "nobody in Baden-Württemberg noticed how the evening",
    "tide slowly carried the small rowing boat away to",
    "the far shore.",
];

const REPLY: [&str; 6] = [
    "Meanwhile the harbour master counted all the ships",
    "arriving from distant islands and wrote their names",
    "into a heavy leather book, which he kept on a shelf",
    "beside the window of his office until the very last",
    "day of his long service, when he finally gave it to",
    "the museum.",
];

const STORY_TEXT: &str = "The quick brown fox jumps over the lazy dog while seventeen curious \
    badgers examine a mysterious example of a wooden crate that was left on the pier, and nobody \
    in Baden-Württemberg noticed how the evening tide slowly carried the small rowing boat away \
    to the far shore.";

const REPLY_TEXT: &str = "Meanwhile the harbour master counted all the ships arriving from \
    distant islands and wrote their names into a heavy leather book, which he kept on a shelf \
    beside the window of his office until the very last day of his long service, when he finally \
    gave it to the museum.";

fn beside(column: &Column, gutter: f32, drop: f32) -> Column {
    Column {
        x: column.x + column.width + gutter,
        top: column.top + drop,
        ..*column
    }
}

fn paragraph(lines: &[&str]) -> String {
    layer(NARROW.lines(lines).concat()).text()
}

#[test]
fn wrapped_lines_join_and_hyphenated_words_are_repaired() {
    assert_eq!(paragraph(&STORY), STORY_TEXT);
}

#[test]
fn line_breaks_can_be_kept() {
    let layer = layer(NARROW.lines(&STORY[..3]).concat());
    assert_eq!(
        layer.text_in(0..layer.len(), LineBreaks::KeepLines),
        "The quick brown fox jumps over the lazy dog while\n\
         seventeen curious badgers examine a mysterious example\n\
         of a wooden crate that was left on the pier, and"
    );
}

#[test]
fn hyphens_that_belong_to_a_word_stay() {
    let german = paragraph(&[
        "Die Bestimmungen für die gesamte Ein- und Ausfuhr-",
        "und Durchfuhr gelten auch in der Region Baden-",
        "Württemberg, wie die Behörde gestern in einer kur-",
        "zen Mitteilung an alle Zeitungen des Landes schrieb.",
    ]);
    assert!(german.contains("Ausfuhr- und Durchfuhr"), "{german}");
    assert!(german.contains("Region Baden-Württemberg"), "{german}");
    assert!(german.contains("einer kurzen Mitteilung"), "{german}");

    let english = paragraph(&[
        "A state-of-the-art engine drives this device-independent",
        "format, and every well-known viewer relies on device-",
        "independent colours, as do the state-of-the-",
        "art printers that were sold in the last few years here.",
    ]);
    assert!(
        english.contains("relies on device-independent"),
        "{english}"
    );
    assert!(
        english.contains("the state-of-the-art printers"),
        "{english}"
    );
}

#[test]
fn a_word_seen_whole_on_the_page_loses_its_hyphen() {
    let text = paragraph(&[
        "The option DefaultCMYK names a profile, and Default-",
        "CMYK is also used when no other profile was chosen by",
        "the person who prints the document on their printer.",
    ]);
    assert_eq!(text.matches("DefaultCMYK").count(), 2, "{text}");
}

#[test]
fn a_soft_hyphen_always_joins() {
    let page = raw(MAPPED, 10.0, 50.0, 100.0, "(Schiff\\002) Tj")
        + &raw(MAPPED, 10.0, 50.0, 112.0, "(fahrt mit\\002tags) Tj");
    assert_eq!(layer(page).text(), "Schifffahrt mit-tags");
}

#[test]
fn short_lines_keep_their_breaks() {
    let address = ["Recto Verlag", "Musterstraße 12", "1010 Wien"];
    let page: String = (0..3)
        .map(|line| put(SERIF, 10.0, 50.0, 100.0 + 12.0 * line as f32, address[line]))
        .collect();
    assert_eq!(layer(page).text(), address.join("\n"));
}

#[test]
fn program_code_keeps_its_lines() {
    let code = [
        "$ define gs_exe DISK1:[DIR.GHOSTSCRIPT.BIN]",
        "$ define gs_lib DISK1:[DIR.GHOSTSCRIPT.EXE]",
        "$ gs :== $gs_exe:gs.exe",
    ];
    let page: String = (0..3)
        .map(|line| put(MONO, 9.0, 50.0, 100.0 + 11.0 * line as f32, code[line]))
        .collect();
    assert_eq!(layer(page).text(), code.join("\n"));
}

#[test]
fn paragraphs_split_at_indents_gaps_and_list_marks() {
    let mut page = NARROW.lines(&STORY[..2]).concat();
    page += &put(SERIF, 10.0, 50.0, 124.0, "ple of a crate.");
    page += &put(
        SERIF,
        10.0,
        65.0,
        136.0,
        "Indented start of a new paragraph.",
    );
    page += &put(SERIF, 10.0, 50.0, 165.0, "\u{0095} First point");
    page += &put(SERIF, 10.0, 50.0, 177.0, "\u{0095} Second point");
    assert_eq!(
        layer(page).text(),
        "The quick brown fox jumps over the lazy dog while seventeen curious badgers examine a \
         mysterious example of a crate.\nIndented start of a new paragraph.\n\n\
         • First point\n• Second point"
    );
}

#[test]
fn columns_are_read_one_after_the_other() {
    for (gutter, drop) in [(11.0, 0.0), (20.0, 0.0), (15.0, 3.0), (15.0, 6.0)] {
        let right = beside(&NARROW, gutter, drop);
        let page = NARROW.lines(&STORY).concat() + &right.lines(&REPLY).concat();
        let text = layer(page).text();
        assert_eq!(
            text,
            format!("{STORY_TEXT}\n\n{REPLY_TEXT}"),
            "{gutter} {drop}"
        );
    }
}

#[test]
fn columns_written_line_by_line_are_still_columns() {
    let left = NARROW.lines(&STORY);
    let right = beside(&NARROW, 20.0, 0.0).lines(&REPLY);
    let page: String = left
        .iter()
        .zip(&right)
        .map(|(l, r)| l.clone() + r)
        .collect();
    assert_eq!(layer(page).text(), format!("{STORY_TEXT}\n\n{REPLY_TEXT}"));
}

#[test]
fn a_headline_and_a_footer_frame_the_columns() {
    let right = beside(&NARROW, 20.0, 0.0);
    let page = put(SANS, 9.0, 280.0, 760.0, "Page 7")
        + &put(
            SANS,
            18.0,
            50.0,
            70.0,
            "A headline that runs across both columns",
        )
        + &NARROW.lines(&STORY).concat()
        + &right.lines(&REPLY).concat();
    assert_eq!(
        layer(page).text(),
        format!(
            "A headline that runs across both columns\n\n{STORY_TEXT}\n\n{REPLY_TEXT}\n\nPage 7"
        )
    );
}

#[test]
fn a_paragraph_continues_in_the_next_column() {
    let right = beside(&NARROW, 20.0, 0.0);
    let page = NARROW.lines(&STORY)[..5].concat() + &put(SERIF, 10.0, right.x, right.top, STORY[5]);
    let text =
        layer(page + &put(SERIF, 10.0, right.x, right.top + 12.0, "Then night fell.")).text();
    assert!(
        text.contains("away to the far shore.\nThen night fell."),
        "{text}"
    );
}

#[test]
fn table_cells_are_separated_by_tabs() {
    let rows = [
        ["Item", "Pieces", "Price"],
        ["Screw", "100", "4.20"],
        ["Hinge", "2", "7.95"],
        ["Handle", "1", "12.00"],
    ];
    let mut page = String::new();
    for (row, cells) in rows.iter().enumerate() {
        for (cell, x) in cells.iter().zip([50.0, 200.0, 300.0]) {
            page += &put(SANS, 10.0, x, 100.0 + 20.0 * row as f32, cell);
        }
    }
    let expected: Vec<String> = rows.iter().map(|row| row.join("\t")).collect();
    let layer = layer(page);
    assert_eq!(layer.text(), expected.join("\n"));
    let first_row = layer.line_around(0);
    let widths: Vec<f32> = layer
        .areas(first_row)
        .iter()
        .map(|area| area.bounds().width())
        .collect();
    assert_eq!(widths.len(), 3);
    assert!((widths[1] - width_of(SANS, 10.0, "Pieces")).abs() < 0.01);
}

#[test]
fn wrapped_table_cells_stay_whole() {
    let page = put(SANS, 10.0, 50.0, 100.0, "Screw")
        + &put(SANS, 10.0, 150.0, 100.0, "Countersunk head, made")
        + &put(SANS, 10.0, 150.0, 112.0, "of galvanised steel")
        + &put(SANS, 10.0, 300.0, 100.0, "0.12")
        + &put(SANS, 10.0, 50.0, 130.0, "Hinge")
        + &put(SANS, 10.0, 150.0, 130.0, "Brushed brass with four")
        + &put(SANS, 10.0, 150.0, 142.0, "holes")
        + &put(SANS, 10.0, 300.0, 130.0, "7.95");
    assert_eq!(
        layer(page).text(),
        "Screw\tCountersunk head, made of galvanised steel\t0.12\n\
         Hinge\tBrushed brass with four holes\t7.95"
    );
}

#[test]
fn a_drop_cap_opens_its_paragraph() {
    let page = put(SERIF, 34.0, 50.0, 123.0, "O")
        + &put(SERIF, 10.0, 78.0, 100.0, "nce upon a time there was")
        + &put(SERIF, 10.0, 78.0, 111.5, "a small boat on the lake,")
        + &put(SERIF, 10.0, 78.0, 123.0, "and it was painted green.");
    assert!(layer(page).text().starts_with("Once upon a time there was"));
}

#[test]
fn turned_text_is_read_separately() {
    let page = put(SANS, 11.0, 100.0, 100.0, "Upright text comes first.")
        + "BT /F1 11 Tf 0 1 -1 0 40 300 Tm (Upwards at the side) Tj ET\n"
        + "BT /F1 11 Tf -1 0 0 -1 400 300 Tm (Upside down) Tj ET\n"
        + "BT /F1 40 Tf 0.7071 0.7071 -0.7071 0.7071 150 500 Tm (DRAFT) Tj ET\n"
        + &put(SANS, 11.0, 100.0, 113.0, "It has two lines.");
    assert_eq!(
        layer(page).text(),
        "Upright text comes first.\nIt has two lines.\n\nUpwards at the side\n\nUpside down\n\nDRAFT"
    );
}

#[test]
fn page_rotation_does_not_change_the_text() {
    let content = NARROW.lines(&STORY).concat();
    for rotation in [0, 90, 180, 270] {
        let page = Page {
            content: content.clone(),
            entries: format!("/Rotate {rotation}"),
        };
        assert_eq!(layer(page).text(), STORY_TEXT);
    }
}

#[test]
fn slightly_tilted_scans_keep_their_lines() {
    let content = NARROW.lines(&STORY).concat();
    let tilted = format!("q 0.9997 0.0227 -0.0227 0.9997 20 -10 cm {content} Q");
    assert_eq!(layer(tilted).text(), STORY_TEXT);
}
