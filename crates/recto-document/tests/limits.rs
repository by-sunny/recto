mod support;

use recto_document::{Document, OutlineItem, Target};
use std::fmt::Write;
use std::time::{Duration, Instant};
use support::pdf_with;

const LONGEST_TITLE: usize = 1_000;
const LONGEST_ADDRESS: usize = 8_192;

fn open(catalog: &str, page: &str, rest: &[String]) -> Document {
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 3 0 R {catalog} >>"),
        "<< /Title (Sample) >>".to_owned(),
        "<< /Type /Pages /Kids [4 0 R] /Count 1 /MediaBox [0 0 600 800] >>".to_owned(),
        format!("<< /Type /Page /Parent 3 0 R {page} >>"),
    ];
    objects.extend_from_slice(rest);
    let objects: Vec<&str> = objects.iter().map(String::as_str).collect();
    Document::from_bytes(pdf_with(&objects), None).expect("the sample opens")
}

fn quickly<T>(work: impl FnOnce() -> T + Send + 'static) -> T
where
    T: Send + 'static,
{
    let (sender, result) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(work()));
    result
        .recv_timeout(Duration::from_secs(20))
        .expect("the document is read in a reasonable time")
}

#[test]
fn titles_and_addresses_are_cut() {
    let title = "T".repeat(300_000);
    let address = format!("https://example.org/{}", "a".repeat(300_000));
    let document = open(
        "/Outlines 5 0 R",
        "/Annots [7 0 R 8 0 R]",
        &[
            "<< /First 6 0 R >>".to_owned(),
            format!("<< /Title ({title}) >>"),
            format!("<< /Subtype /Link /Rect [0 0 9 9] /A << /S /URI /URI ({address}) >> >>"),
            "<< /Subtype /Link /Rect [0 0 9 9] /A << /S /URI /URI (  https://example.org/  ) >> >>"
                .to_owned(),
        ],
    );
    assert_eq!(document.outline()[0].title.len(), LONGEST_TITLE);
    let links = document.links(0);
    let [Target::Uri(long), Target::Uri(short)] = [&links[0].target, &links[1].target] else {
        panic!("two addresses");
    };
    assert_eq!(long.len(), LONGEST_ADDRESS + 1);
    assert_eq!(short, "https://example.org/");
}

#[test]
fn metadata_is_cut() {
    let long = "K".repeat(500_000);
    let info = format!("<< /Title (Sample) /Keywords ({long}) >>");
    let bytes = pdf_with(&[
        "<< /Type /Catalog /Pages 3 0 R >>",
        &info,
        "<< /Type /Pages /Kids [4 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 3 0 R >>",
    ]);
    let metadata = Document::from_bytes(bytes, None).unwrap().metadata();
    assert_eq!(metadata.title.as_deref(), Some("Sample"));
    assert_eq!(metadata.keywords.map(|text| text.len()), Some(4_000));
}

#[test]
fn an_endless_outline_ends() {
    let count = 60_000;
    let mut entries = vec!["<< /First 6 0 R >>".to_owned()];
    entries.extend((0..count).map(|index| format!("<< /Title (x) /Next {} 0 R >>", index + 7)));
    let document = open("/Outlines 5 0 R", "", &entries);
    let outline = quickly(move || document.outline());
    assert_eq!(outline.len(), 50_000);
}

#[test]
fn a_title_that_all_entries_share_is_not_read_for_ever() {
    let title = format!("({})", "T".repeat(1_000_000));
    let mut entries = vec!["<< /First 7 0 R >>".to_owned(), title];
    entries.extend((0..30_000).map(|index| format!("<< /Title 6 0 R /Next {} 0 R >>", index + 8)));
    let document = open("/Outlines 5 0 R", "", &entries);
    let started = Instant::now();
    let outline = quickly(move || document.outline());
    let titled = |items: &[OutlineItem]| items.iter().filter(|item| !item.title.is_empty()).count();
    assert!(
        (10..100).contains(&titled(&outline)),
        "{}",
        titled(&outline)
    );
    assert!(started.elapsed() < Duration::from_secs(15));
}

#[test]
fn links_of_a_page_are_limited_and_listed_once() {
    let mut annotations = String::from("/Annots [");
    for index in 0..30_000 {
        let _ = write!(annotations, "{} 0 R ", index + 5);
    }
    annotations.push_str(&"5 0 R ".repeat(50_000));
    annotations.push(']');
    let link = "<< /Subtype /Link /Rect [0 0 9 9] /A << /S /Named /N /NextPage >> >>";
    let document = open("", &annotations, &vec![link.to_owned(); 30_000]);
    assert_eq!(quickly(move || document.links(0)).len(), 20_000);

    let repeated = format!("/Annots [{}]", "5 0 R ".repeat(1_000));
    let document = open("", &repeated, &[link.to_owned()]);
    assert_eq!(document.links(0).len(), 1);
}

#[test]
fn an_address_that_all_links_share_is_not_read_for_ever() {
    let mut annotations = String::from("/Annots [");
    let count = 15_000;
    for index in 0..count {
        let _ = write!(annotations, "{} 0 R ", index + 6);
    }
    annotations.push(']');
    let mut rest = vec![format!("(https://example.org/{})", "a".repeat(1_000_000))];
    rest.extend(vec![
        "<< /Subtype /Link /Rect [0 0 9 9] /A << /S /URI /URI 5 0 R >> >>"
            .to_owned();
        count
    ]);
    let document = open("", &annotations, &rest);
    let links = quickly(move || document.links(0));
    assert!((5..50).contains(&links.len()), "{}", links.len());
}

#[test]
fn names_that_branch_for_ever_are_read_once() {
    let levels = 30;
    let mut rest = vec![
        "<< /First 6 0 R >>".to_owned(),
        "<< /Title (One) /Dest (chapter) >>".to_owned(),
    ];
    rest.extend((0..levels).map(|level| {
        let next = format!("{} 0 R ", level + 8);
        format!("<< /Kids [{}] >>", next.repeat(10))
    }));
    rest.push("<< /Names [(chapter) [4 0 R /Fit]] >>".to_owned());
    let document = open("/Outlines 5 0 R /Names << /Dests 7 0 R >>", "", &rest);
    let outline = quickly(move || document.outline());
    let Some(Target::Page(destination)) = &outline[0].target else {
        panic!("a page");
    };
    assert_eq!(destination.page, 0);
}

#[test]
fn branches_that_stand_in_the_name_tree_itself_are_read() {
    let names = "/Outlines 5 0 R /Names << /Dests << /Kids [\
        << /Names [(first) [4 0 R /Fit]] >> << /Kids [<< /Names [(second) [4 0 R /Fit]] >>] >>] >> >>";
    let document = open(
        names,
        "",
        &[
            "<< /First 6 0 R >>".to_owned(),
            "<< /Title (One) /Dest (first) /Next 7 0 R >>".to_owned(),
            "<< /Title (Two) /Dest (second) >>".to_owned(),
        ],
    );
    let outline = document.outline();
    assert!(outline.len() == 2 && outline.iter().all(|item| item.target.is_some()));
}

#[test]
fn a_document_with_very_many_names_keeps_the_first_ones() {
    let mut names = String::from("/Outlines 5 0 R /Names << /Dests << /Names [");
    for index in 0..210_000 {
        let _ = write!(names, "(n{index}) 8 0 R ");
    }
    names.push_str("] >> >>");
    let document = open(
        &names,
        "",
        &[
            "<< /First 6 0 R >>".to_owned(),
            "<< /Title (One) /Dest (n5) /Next 7 0 R >>".to_owned(),
            "<< /Title (Two) /Dest (n209999) >>".to_owned(),
            "[4 0 R /Fit]".to_owned(),
        ],
    );
    let outline = quickly(move || document.outline());
    assert!(outline[0].target.is_some());
    assert!(outline[1].target.is_none());
}
