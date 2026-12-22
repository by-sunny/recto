#[allow(dead_code)]
#[path = "../build/catalog.rs"]
mod catalog;
#[allow(dead_code)]
#[path = "../build/plural.rs"]
mod plural;

use catalog::{LANGUAGE_PREFIX, LanguageFile, Part, Pattern, plain_text};
use std::path::Path;

const NO_BREAK_SPACES: [char; 2] = ['\u{A0}', '\u{202F}'];
const LONG_LABEL_FACTOR: f64 = 1.5;
const LONG_LABEL_EXTRA: usize = 8;
const CONTROL_LIMIT: usize = 32;
const CONTROL_GROUPS: [&str; 10] = [
    "annotate-",
    "common-",
    "edit-",
    "page-",
    "search-",
    "sidebar-",
    "signature-",
    "text-",
    "view-",
    "window-",
];

fn all_languages() -> Vec<LanguageFile> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("languages");
    catalog::read_languages(&folder).expect("the language files can be read")
}

fn english(files: &[LanguageFile]) -> &LanguageFile {
    catalog::reference_of(files).expect("English exists")
}

fn problems_in(source: &str, reference: &str) -> Vec<String> {
    let reference = LanguageFile::parse("en", reference);
    LanguageFile::parse("xx", source)
        .problems(&reference)
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn literals(pattern: &Pattern) -> Vec<&str> {
    let mut found = Vec::new();
    for part in pattern {
        match part {
            Part::Literal(text) => found.push(text.as_str()),
            Part::Argument(_) => {}
            Part::Choice { variants, .. } => {
                for variant in variants {
                    found.extend(literals(&variant.pattern));
                }
            }
        }
    }
    found
}

fn report(findings: Vec<String>) {
    assert!(findings.is_empty(), "\n{}\n", findings.join("\n"));
}

#[test]
fn every_language_has_the_same_texts_with_the_same_arguments() {
    let files = all_languages();
    let reference = english(&files);
    report(
        files
            .iter()
            .flat_map(|file| file.problems(reference))
            .map(|problem| problem.to_string())
            .collect(),
    );
}

#[test]
fn a_missing_text_is_reported() {
    assert_eq!(
        problems_in("a = Eins", "a = One\nb = Two"),
        ["languages/xx.ftl: b: the text is missing"]
    );
}

#[test]
fn a_text_that_english_does_not_have_is_reported() {
    assert_eq!(
        problems_in("a = Eins\nb = Zwei", "a = One"),
        ["languages/xx.ftl: b: the key is not in en.ftl"]
    );
}

#[test]
fn different_arguments_are_reported() {
    assert_eq!(
        problems_in("a = { $count } Seiten", "a = Page { $number }"),
        [
            "languages/xx.ftl: a: the argument $number is missing",
            "languages/xx.ftl: a: there is no argument $count here",
        ]
    );
}

#[test]
fn missing_and_useless_plural_forms_are_reported() {
    let reference = "language-plural-one = i = 1\na = { $count ->\n [one] x\n *[other] y\n }";
    let rules = "language-plural-one = i = 1\nlanguage-plural-few = i % 10 = 2..4\n";
    let incomplete = format!("{rules}a = {{ $count ->\n [one] x\n [two] y\n *[other] z\n }}");
    assert_eq!(
        problems_in(&incomplete, reference),
        [
            "languages/xx.ftl: a: the form [few] is missing",
            "languages/xx.ftl: a: the form [two] is never used",
        ]
    );
    let without = format!("{rules}a = {{ $count }} z");
    assert_eq!(
        problems_in(&without, reference),
        ["languages/xx.ftl: a: the plural forms for $count are missing"]
    );
}

#[test]
fn unreadable_lines_and_repeated_keys_are_reported() {
    let problems = problems_in("a = Eins\na = Eins\n?? what", "a = One");
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].contains("line 3"), "{problems:?}");
    assert!(
        problems[1].contains("the key appears twice"),
        "{problems:?}"
    );
}

#[test]
fn texts_follow_the_typographic_rules() {
    let mut findings = Vec::new();
    for file in all_languages() {
        for (key, pattern) in &file.texts {
            let mut note = |what: &str| findings.push(format!("{}: {key}: {what}", file.tag));
            for text in literals(pattern) {
                if text.contains(['\u{2014}', '\u{2013}']) {
                    note("a dash is used");
                }
                if text.contains(['"', '\'']) {
                    note("a straight quote is used");
                }
                if text.contains("...") {
                    note("three dots instead of one character");
                }
                if text.contains("  ") {
                    note("two spaces in a row");
                }
                for mark in ["…", "»", "%", "?", "!", ":", ";"] {
                    if text.contains(&format!(" {mark}")) {
                        note("a normal space before a mark can break the line there");
                    }
                }
                if text.contains("« ") {
                    note("a normal space after an opening quote can break the line there");
                }
            }
            let ends: Vec<_> = pattern.first().into_iter().chain(pattern.last()).collect();
            for end in ends {
                if let Part::Literal(text) = end
                    && !key.starts_with(LANGUAGE_PREFIX)
                    && (pattern.first() == Some(end) && text.starts_with(char::is_whitespace)
                        || pattern.last() == Some(end) && text.ends_with(char::is_whitespace))
                {
                    note("a space at the edge");
                }
            }
        }
    }
    report(findings);
}

#[test]
fn french_marks_are_kept_with_their_word() {
    let files = all_languages();
    let french = files.iter().find(|file| file.tag == "fr").expect("French");
    let mut findings = Vec::new();
    for (key, pattern) in &french.texts {
        for text in literals(pattern) {
            let letters: Vec<_> = text.chars().collect();
            for (index, mark) in letters.iter().enumerate() {
                let before = index.checked_sub(1).map(|index| letters[index]);
                if matches!(mark, '?' | '!' | ';' | '»')
                    && before.is_some_and(|before| !NO_BREAK_SPACES.contains(&before))
                {
                    findings.push(format!("{key}: no space before {mark}"));
                }
            }
        }
    }
    report(findings);
}

#[test]
fn sentences_end_alike_in_every_language() {
    let files = all_languages();
    let reference = english(&files);
    let mark_of = |pattern: &Pattern| {
        let text = literals(pattern).last().map_or("", |text| *text).to_owned();
        text.chars()
            .last()
            .filter(|mark| ['.', '?', '…', ':'].contains(mark))
    };
    let mut findings = Vec::new();
    for file in &files {
        for (key, pattern) in &file.texts {
            let Some(expected) = reference.texts.get(key) else {
                continue;
            };
            let abbreviated = key.starts_with(LANGUAGE_PREFIX)
                || key.starts_with("key-")
                || key.starts_with("common-o");
            if !abbreviated && mark_of(pattern) != mark_of(expected) {
                findings.push(format!(
                    "{}: {key}: ends with {:?} instead of {:?}",
                    file.tag,
                    mark_of(pattern),
                    mark_of(expected)
                ));
            }
        }
    }
    report(findings);
}

#[test]
fn labels_that_are_much_longer_than_in_english() {
    let files = all_languages();
    let reference = english(&files);
    let length = |text: &str| text.chars().count();
    let mut too_long = Vec::new();
    for file in &files {
        let mut labels: Vec<_> = file
            .texts
            .iter()
            .filter(|(key, _)| !key.starts_with(LANGUAGE_PREFIX))
            .filter_map(|(key, pattern)| {
                let text = plain_text(pattern)?;
                let original = plain_text(reference.texts.get(key)?)?;
                let is_label = !text.ends_with(['.', '?']);
                is_label.then_some((key, text, original))
            })
            .collect();
        labels.sort_by_key(|(_, text, original)| {
            std::cmp::Reverse(length(text).saturating_sub(length(original)))
        });
        println!("\n{} ({})", file.name(), file.tag);
        for (key, text, original) in labels {
            let (own, other) = (length(&text), length(&original));
            if own >= other + LONG_LABEL_EXTRA && own as f64 >= other as f64 * LONG_LABEL_FACTOR {
                println!("  {own:>3} instead of {other:>2}  {key}: {text} ({original})");
            }
            let is_control = CONTROL_GROUPS.iter().any(|group| key.starts_with(group));
            if is_control && own > CONTROL_LIMIT {
                too_long.push(format!("{}: {key}: {own} characters: {text}", file.tag));
            }
        }
    }
    report(too_long);
}
