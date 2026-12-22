use recto_i18n::{Language, Texts};

const POLISH: Texts = Texts::new(Language::Pl);
const GERMAN: Texts = Texts::new(Language::De);

fn in_every_language(text: impl Fn(Texts) -> String) -> Vec<(&'static str, String)> {
    Language::ALL
        .into_iter()
        .map(|language| (language.tag(), text(Texts::new(language))))
        .collect()
}

fn expected(texts: [&str; 8]) -> Vec<(&'static str, String)> {
    ["de", "en", "es", "fr", "it", "pl", "pt-BR", "tr"]
        .into_iter()
        .zip(texts.map(str::to_owned))
        .collect()
}

#[test]
fn languages_are_listed_by_their_own_names() {
    let names: Vec<_> = Language::ALL.into_iter().map(Language::name).collect();
    assert_eq!(
        names,
        [
            "Deutsch",
            "English",
            "Español",
            "Français",
            "Italiano",
            "Polski",
            "Português (Brasil)",
            "Türkçe",
        ]
    );
}

#[test]
fn polish_has_three_forms() {
    let one = [1];
    let few = [2, 3, 4, 22, 23, 24, 32, 102, 1002];
    let many = [
        0, 5, 9, 10, 11, 12, 13, 14, 15, 19, 20, 21, 25, 31, 100, 101, 111, 112, 114, 1012,
    ];
    for count in one {
        assert_eq!(POLISH.page_count(count), format!("{count} strona"));
    }
    for count in few {
        assert_eq!(POLISH.page_count(count), format!("{count} strony"));
        assert_eq!(POLISH.search_count(count), format!("{count} wyniki"));
    }
    for count in many {
        assert_eq!(POLISH.page_count(count), format!("{count} stron"));
        assert_eq!(POLISH.search_count(count), format!("{count} wyników"));
    }
}

#[test]
fn zero_and_one_follow_the_language() {
    assert_eq!(
        in_every_language(|texts| texts.page_count(0)),
        expected([
            "0 Seiten",
            "0 pages",
            "0 páginas",
            "0 page",
            "0 pagine",
            "0 stron",
            "0 página",
            "0 sayfa",
        ])
    );
    assert_eq!(
        in_every_language(|texts| texts.page_count(1)),
        expected([
            "1 Seite",
            "1 page",
            "1 página",
            "1 page",
            "1 pagina",
            "1 strona",
            "1 página",
            "1 sayfa",
        ])
    );
}

#[test]
fn numbers_inside_texts_are_grouped() {
    assert_eq!(
        in_every_language(|texts| texts.page_count(1234)),
        expected([
            "1.234 Seiten",
            "1,234 pages",
            "1234 páginas",
            "1\u{202F}234 pages",
            "1234 pagine",
            "1234 strony",
            "1.234 páginas",
            "1.234 sayfa",
        ])
    );
}

#[test]
fn numbers_match_the_unicode_locale_data() {
    assert_eq!(
        in_every_language(|texts| texts.number(1_234_567)),
        expected([
            "1.234.567",
            "1,234,567",
            "1.234.567",
            "1\u{202F}234\u{202F}567",
            "1.234.567",
            "1\u{A0}234\u{A0}567",
            "1.234.567",
            "1.234.567",
        ])
    );
}

#[test]
fn percentages_match_the_unicode_locale_data() {
    assert_eq!(
        in_every_language(|texts| texts.percent(1.2)),
        expected([
            "120\u{A0}%",
            "120%",
            "120\u{A0}%",
            "120\u{A0}%",
            "120%",
            "120%",
            "120%",
            "%120",
        ])
    );
    assert_eq!(GERMAN.percent(0.333), "33\u{A0}%");
    assert_eq!(GERMAN.percent(-1.0), "0\u{A0}%");
    assert_eq!(GERMAN.percent(f32::NAN), "0\u{A0}%");
}

#[test]
fn file_sizes_use_the_units_of_the_language() {
    assert_eq!(
        in_every_language(|texts| texts.file_size(2_449_000)),
        expected([
            "2,4\u{A0}MB",
            "2.4\u{A0}MB",
            "2,4\u{A0}MB",
            "2,4\u{A0}Mo",
            "2,4\u{A0}MB",
            "2,4\u{A0}MB",
            "2,4\u{A0}MB",
            "2,4\u{A0}MB",
        ])
    );
}

#[test]
fn file_sizes_move_to_the_next_unit_after_rounding() {
    let cases = [
        (0, "0\u{A0}Byte"),
        (1, "1\u{A0}Byte"),
        (999, "999\u{A0}Byte"),
        (1_000, "1\u{A0}kB"),
        (999_499, "999\u{A0}kB"),
        (999_500, "1\u{A0}MB"),
        (2_000_000, "2\u{A0}MB"),
        (999_949_999, "999,9\u{A0}MB"),
        (999_950_000, "1\u{A0}GB"),
        (1_250_000_000_000, "1.250\u{A0}GB"),
        (u64::MAX, "18.446.744.073,7\u{A0}GB"),
    ];
    for (bytes, text) in cases {
        assert_eq!(GERMAN.file_size(bytes), text);
    }
}

#[test]
fn arguments_go_where_the_language_wants_them() {
    assert_eq!(GERMAN.page_position(3, 12), "Seite 3 von 12");
    assert_eq!(Texts::new(Language::Tr).link_to_page(5), "5. sayfaya git");
    assert_eq!(
        Texts::new(Language::Fr).unsaved_title("Bail.pdf"),
        "Enregistrer les modifications de «\u{A0}Bail.pdf\u{A0}»\u{202F}?"
    );
}

#[test]
fn values_cannot_break_or_turn_the_line() {
    assert_eq!(
        GERMAN.password_title("a\nb\u{202E}fdp.exe\u{0}"),
        "„a\u{FFFD}b\u{FFFD}fdp.exe\u{FFFD}“ ist geschützt"
    );
}

#[test]
fn labels_work_in_constant_tables() {
    const TOOLS: [fn(Texts) -> &'static str; 2] = [Texts::annotate_highlight, Texts::annotate_draw];
    assert_eq!(
        TOOLS.map(|label| label(GERMAN)),
        ["Hervorheben", "Zeichnen"]
    );
}
