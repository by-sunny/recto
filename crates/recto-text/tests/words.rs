mod support;

use recto_text::LineBreaks;
use support::*;

#[test]
fn finds_words_without_space_characters() {
    let page = raw(
        SANS,
        12.0,
        50.0,
        100.0,
        "[(These)-300(words)-280(have)-310(gaps)] TJ",
    );
    assert_eq!(layer(page).text(), "These words have gaps");
}

#[test]
fn kerning_does_not_split_words() {
    let page = raw(
        SANS,
        12.0,
        50.0,
        100.0,
        "[(A)80(V)90(A)-60(TAR)40(o)-50(f)] TJ",
    );
    assert_eq!(layer(page).text(), "AVATARof");
}

#[test]
fn letterspaced_text_keeps_its_words() {
    let page = raw(
        SANS,
        11.0,
        50.0,
        100.0,
        "3 Tc (LETTERSPACED HEADING) Tj 0 Tc",
    );
    assert_eq!(layer(page).text(), "LETTERSPACED HEADING");
}

#[test]
fn single_letters_with_ordinary_gaps_are_not_letterspacing() {
    let spaced = |text: &str| {
        let parts: Vec<String> = text.split(' ').map(|part| format!("({part})")).collect();
        raw(
            SERIF,
            10.0,
            50.0,
            100.0,
            &format!("[{}] TJ", parts.join("-278")),
        )
    };
    for text in ["0 1 2 3 4 5 6 7 8 9 10", "W x H", "S = 9, J = 5"] {
        assert_eq!(layer(spaced(text)).text(), text);
    }
}

#[test]
fn a_cancelled_space_does_not_split_a_word() {
    let page = raw(SANS, 10.0, 50.0, 100.0, "[(inv )278(empty)] TJ");
    assert_eq!(layer(page).text(), "invempty");
}

#[test]
fn ligatures_are_resolved_and_selectable_by_letter() {
    let page = raw(MAPPED, 12.0, 50.0, 100.0, "(a\\001ne o\\003ine \\004n) Tj");
    let layer = layer(page);
    assert_eq!(layer.text(), "affine ofline fin");
    let whole = layer.bounds(1..4).unwrap();
    let middle = layer.bounds(2..3).unwrap();
    assert!((middle.width() * 3.0 - whole.width()).abs() < 0.01);
    assert_eq!(layer.text_in(2..4, LineBreaks::KeepLines), "fi");
}

#[test]
fn separately_drawn_accents_join_their_letter() {
    let page = raw(
        SERIF,
        10.0,
        50.0,
        100.0,
        "[(f)] TJ [(\\250)333(u)-10(r)-300(caf)] TJ [(e)400(\\264)] TJ",
    );
    assert_eq!(layer(page).text(), "für café");
}

#[test]
fn symbol_font_bullets_become_real_bullets() {
    let page = raw(MAPPED, 12.0, 50.0, 100.0, "(\\006 item) Tj");
    assert_eq!(layer(page).text(), "• item");
}

#[test]
fn actual_text_replaces_what_is_drawn() {
    let page = "/Span << /ActualText (Recto) >> BDC BT /F1 12 Tf 50 700 Td (R3ct0) Tj ET EMC\n\
                /Span << /ActualText () >> BDC BT /F1 12 Tf 50 650 Td (ornament) Tj ET EMC\n\
                /Span << /ActualText <FEFF20AC> >> BDC BT /F1 12 Tf 50 600 Td (EUR) Tj ET EMC\n";
    let layer = layer(page);
    assert_eq!(layer.text(), "Recto\n\n€");
    let euro = layer.bounds(5..6).unwrap();
    assert!((euro.width() - width_of(SANS, 12.0, "EUR")).abs() < 0.1);
}

#[test]
fn invisible_text_is_extracted() {
    let page = raw(SANS, 12.0, 50.0, 100.0, "3 Tr (scanned words) Tj");
    assert_eq!(layer(page).text(), "scanned words");
}

#[test]
fn text_drawn_twice_appears_once() {
    let outlined = raw(SANS, 12.0, 50.0, 100.0, "2 Tr (Outlined) Tj");
    assert_eq!(layer(outlined).text(), "Outlined");
    let bold = [50.0, 50.3]
        .map(|x| put(SANS, 12.0, x, 100.0, "Fake bold"))
        .concat();
    assert_eq!(layer(bold).text(), "Fake bold");
    let shadow = put(SANS, 12.0, 50.0, 100.0, "Shadow")
        + &put(SANS, 12.0, 50.0, 200.0, "between")
        + &put(SANS, 12.0, 50.4, 100.4, "Shadow");
    assert_eq!(layer(shadow).text(), "Shadow\n\nbetween");
}

#[test]
fn text_that_cannot_be_seen_on_the_page_is_left_out() {
    let page = put(SANS, 12.0, 50.0, 100.0, "inside")
        + &put(SANS, 12.0, 700.0, 100.0, "beside")
        + &put(SANS, 12.0, 50.0, 900.0, "below")
        + "q 50 600 40 20 re W n "
        + &put(SANS, 12.0, 50.0, 190.0, "cut away")
        + "Q "
        + &put(SANS, 12.0, 50.0, 300.0, "again");
    assert_eq!(layer(page).text(), "inside\n\ncut awa\n\nagain");
}

#[test]
fn fonts_without_names_fall_back_to_readable_codes() {
    let readable = put(NAMELESS, 12.0, 50.0, 100.0, "plain words here");
    assert_eq!(layer(readable).text(), "plain words here");
    let scrambled = put(NAMELESS, 12.0, 50.0, 100.0, "!\"#$%&'(");
    assert_eq!(layer(scrambled).text(), "\u{FFFD}".repeat(8));
}

#[test]
fn embedded_fonts_without_a_unicode_map_are_read_through_their_character_table() {
    let page = raw(EMBEDDED, 12.0, 50.0, 100.0, "<00010002000300040005> Tj");
    assert_eq!(layer(page).text(), "Größe");
}

#[test]
fn superscripts_stay_with_their_line() {
    let page = put(SERIF, 10.0, 50.0, 100.0, "area x")
        + &put(
            SERIF,
            7.0,
            50.0 + width_of(SERIF, 10.0, "area x"),
            96.0,
            "2",
        )
        + &put(SERIF, 10.0, 90.0, 100.0, "+ y below")
        + &put(SERIF, 10.0, 50.0, 112.0, "next line");
    assert_eq!(layer(page).text(), "area x2 + y below\nnext line");
}

#[test]
fn note_marks_before_a_word_are_separated() {
    let page =
        put(SERIF, 7.0, 50.0, 96.5, "1") + &put(SERIF, 10.0, 54.0, 100.0, "The note itself.");
    assert_eq!(layer(page).text(), "1 The note itself.");
}

#[test]
fn right_to_left_words_are_put_into_logical_order() {
    let page = raw(
        MAPPED,
        12.0,
        50.0,
        100.0,
        "(see \\255\\245\\254\\271 here) Tj",
    );
    let layer = layer(page);
    assert_eq!(layer.text(), "see שלום here");
    let first = layer.bounds(4..5).unwrap();
    let last = layer.bounds(7..8).unwrap();
    assert!(first.left > last.left);
    assert_eq!(layer.areas(4..8).len(), 1);
}

#[test]
fn numbers_keep_their_order_in_right_to_left_lines() {
    let page = raw(MAPPED, 12.0, 50.0, 100.0, "(\\255\\245 123 \\254\\271) Tj");
    assert_eq!(layer(page).text(), "של 123 ום");
}

#[test]
fn vertical_writing_runs_down_and_continues_to_the_left() {
    let page = raw(VERTICAL, 20.0, 400.0, 100.0, "<004100420043> Tj")
        + &raw(VERTICAL, 20.0, 370.0, 100.0, "<004400450046> Tj");
    let layer = layer(page);
    assert_eq!(layer.text(), "ABC\nDEF");
    let first = layer.bounds(0..1).unwrap();
    let third = layer.bounds(2..3).unwrap();
    assert!(third.top > first.bottom);
    assert!((first.left - third.left).abs() < 0.01);
}
