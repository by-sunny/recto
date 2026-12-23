#![allow(clippy::unwrap_used)]

mod common;

use common::documents::{Objects, PageShape, add_page, annotated, four_rotations};
use common::render::Picture as Rendering;
use common::{area, document, open, saved};
use recto_edit::recto_document::hayro_syntax::object::{Array, Dict, Name};
use recto_edit::recto_document::{Document, PagePoint, PageRect};
use recto_edit::{
    Alignment, Annotation, AnnotationContent, Color, EditError, EditKind, EditSession, FontFamily,
    MarkupStyle, NewAnnotation, Picture, TextBox,
};

const RED: Color = Color::new(255, 0, 0);

fn is_red([red, green, blue]: [u8; 3]) -> bool {
    red > 200 && green < 90 && blue < 90
}

fn is_dark(color: [u8; 3]) -> bool {
    color.iter().all(|channel| *channel < 110)
}

fn point(x: f32, y: f32) -> PagePoint {
    PagePoint { x, y }
}

fn picture() -> Picture {
    let pixels = [255, 0, 0, 255].repeat(16);
    Picture::from_rgba(4, 4, pixels).unwrap()
}

fn text_box(area: PageRect) -> AnnotationContent {
    AnnotationContent::Text(TextBox {
        area,
        text: "Żółw (test) \\ ğ\nsecond".to_owned(),
        font: FontFamily::Serif,
        size: 11.0,
        alignment: Alignment::Right,
    })
}

fn one_of_each_kind() -> Vec<AnnotationContent> {
    let mut contents: Vec<AnnotationContent> = [
        MarkupStyle::Highlight,
        MarkupStyle::Underline,
        MarkupStyle::StrikeOut,
        MarkupStyle::Squiggly,
    ]
    .into_iter()
    .map(|style| {
        AnnotationContent::markup(
            style,
            [
                area(30.0, 130.0, 150.0, 146.0),
                area(30.0, 150.0, 90.0, 166.0),
            ],
        )
    })
    .collect();
    contents.extend([
        AnnotationContent::Note {
            position: point(200.0, 130.0),
        },
        AnnotationContent::Ink {
            strokes: vec![
                vec![point(30.0, 200.0), point(60.0, 190.0), point(90.0, 210.0)],
                vec![point(120.0, 200.0)],
            ],
            width: 4.0,
        },
        text_box(area(30.0, 220.0, 200.0, 250.0)),
        AnnotationContent::Picture {
            area: area(210.0, 200.0, 250.0, 220.0),
            picture: Some(picture()),
        },
    ]);
    contents
}

fn annotation_dictionary(document: &Document, page: usize, index: usize) -> Dict<'_> {
    document.pdf().pages()[page]
        .raw()
        .get::<Array<'_>>("Annots")
        .unwrap()
        .iter::<Dict<'_>>()
        .nth(index)
        .unwrap()
}

fn points_of(content: &AnnotationContent) -> Vec<PagePoint> {
    match content {
        AnnotationContent::Markup { quads, .. } => quads
            .iter()
            .flat_map(|quad| {
                [
                    quad.top_left,
                    quad.top_right,
                    quad.bottom_left,
                    quad.bottom_right,
                ]
            })
            .collect(),
        AnnotationContent::Ink { strokes, .. } => strokes.concat(),
        AnnotationContent::Note { position } => vec![*position],
        other => {
            let area = other.area().unwrap();
            vec![point(area.left, area.top), point(area.right, area.bottom)]
        }
    }
}

#[test]
fn every_kind_reads_back_as_it_was_added_on_every_page_rotation() {
    let mut session = open(&four_rotations()).written_by("Ümit");
    for page in 0..4 {
        for content in one_of_each_kind() {
            let is_text = matches!(content, AnnotationContent::Text(_));
            let new = NewAnnotation::new(page, content)
                .with_color(RED)
                .with_opacity(0.5)
                .with_comment(if is_text {
                    ""
                } else {
                    "Größe „ł“\nline two"
                });
            session.add_annotation(new).unwrap();
        }
    }
    let reopened = open(&saved(&session));
    for page in 0..4 {
        let expected = session.annotations(page);
        let found = reopened.annotations(page);
        assert_eq!(found.len(), one_of_each_kind().len());
        for (expected, found) in expected.iter().zip(&found) {
            assert_eq!(
                found.color,
                if can_be_coloured(found) {
                    RED
                } else {
                    Color::BLACK
                }
            );
            assert_eq!(found.opacity, 0.5);
            assert_eq!(found.author.as_deref(), Some("Ümit"));
            assert!(found.modified.is_some());
            if !matches!(found.content, AnnotationContent::Text(_)) {
                assert_eq!(found.comment, "Größe „ł“\nline two");
            }
            let pairs = points_of(&expected.content)
                .into_iter()
                .zip(points_of(&found.content));
            for (expected, found) in pairs {
                assert!(
                    (expected.x - found.x).abs() < 0.01 && (expected.y - found.y).abs() < 0.01,
                    "page {page}: {expected:?} became {found:?}"
                );
            }
        }
        let AnnotationContent::Text(text) = &found[6].content else {
            panic!("the seventh annotation is a text box");
        };
        assert_eq!(text.text, "Żółw (test) \\ ğ\nsecond");
        assert_eq!(text.font, FontFamily::Serif);
        assert_eq!(text.size, 11.0);
        assert_eq!(text.alignment, Alignment::Right);
    }
}

fn can_be_coloured(annotation: &Annotation) -> bool {
    !matches!(annotation.content, AnnotationContent::Picture { .. })
}

#[test]
fn changes_are_drawn_in_the_right_place_on_every_page_rotation() {
    let source = four_rotations();
    let before = document(&source);
    let mut session = open(&source);
    for page in 0..4 {
        for content in one_of_each_kind() {
            session
                .add_annotation(NewAnnotation::new(page, content).with_color(RED))
                .unwrap();
        }
    }
    let shown = session.snapshot().document().unwrap();
    for page in 0..4 {
        let empty = Rendering::of(&before, page, 2.0);
        let picture = Rendering::of(&shown, page, 2.0);
        let red_in = |area: [f32; 4]| picture.count(area, is_red);
        assert!(
            red_in([30.0, 130.0, 150.0, 146.0]) > 7000,
            "highlight on {page}"
        );
        assert!(red_in([30.0, 191.0, 126.0, 209.0]) > 700, "ink on {page}");
        assert!(red_in([118.0, 198.0, 122.0, 202.0]) > 30, "dot on {page}");
        assert!(red_in([100.0, 222.0, 200.0, 246.0]) > 150, "text on {page}");
        assert_eq!(
            red_in([211.0, 201.0, 249.0, 219.0]),
            76 * 36,
            "picture on {page}"
        );
        assert!(red_in([200.0, 130.0, 220.0, 150.0]) > 700, "note on {page}");
        assert_eq!(red_in([155.0, 125.0, 195.0, 185.0]), 0, "gap on {page}");
        assert_eq!(empty.count([20.0, 125.0, 260.0, 255.0], is_red), 0);
        assert_eq!(red_in([20.0, 50.0, 260.0, 112.0]), 0, "text area on {page}");
    }
}

#[test]
fn the_picture_is_the_same_before_and_after_saving() {
    for source in [four_rotations(), annotated()] {
        let mut session = open(&source);
        for page in 0..document(&source).page_count() {
            for content in one_of_each_kind() {
                session
                    .add_annotation(NewAnnotation::new(page, content))
                    .unwrap();
            }
        }
        let before = session.snapshot().document().unwrap();
        let after = open(&saved(&session)).snapshot().document().unwrap();
        for page in 0..before.page_count() {
            let before = Rendering::of(&before, page, 2.0);
            let after = Rendering::of(&after, page, 2.0);
            assert!(before.largest_difference(&after) <= 2, "page {page}");
        }
    }
}

#[test]
fn highlighted_text_stays_readable() {
    let source = four_rotations();
    let mut session = open(&source);
    let line = area(28.0, 46.0, 300.0, 64.0);
    session
        .add_annotation(NewAnnotation::new(0, AnnotationContent::highlight([line])))
        .unwrap();
    let place = [28.0, 46.0, 300.0, 64.0];
    let before = Rendering::of(&document(&source), 0, 2.0);
    let after = Rendering::of(&document(&saved(&session)), 0, 2.0);
    let dark = before.count(place, is_dark);
    assert!(dark > 1000);
    assert!(after.count(place, is_dark) >= dark);
    assert_eq!(after.color_at(290.0, 47.0), [255, 221, 51]);
}

#[test]
fn overlapping_lines_are_not_highlighted_twice() {
    let mut session = open(&four_rotations());
    let lines = [
        area(30.0, 130.0, 150.0, 150.0),
        area(30.0, 145.0, 150.0, 165.0),
    ];
    let new = NewAnnotation::new(0, AnnotationContent::highlight(lines))
        .with_color(Color::new(100, 200, 100));
    session.add_annotation(new).unwrap();
    let picture = Rendering::of(&document(&saved(&session)), 0, 2.0);
    assert_eq!(picture.color_at(90.0, 135.0), picture.color_at(90.0, 147.0));
}

#[test]
fn reads_annotations_of_other_programs() {
    let session = open(&annotated());
    let annotations = session.annotations(0);
    let kinds: Vec<&str> = annotations
        .iter()
        .map(|annotation| match &annotation.content {
            AnnotationContent::Markup {
                style: MarkupStyle::Highlight,
                ..
            } => "highlight",
            AnnotationContent::Markup { .. } => "underline",
            AnnotationContent::Note { .. } => "note",
            AnnotationContent::Ink { .. } => "ink",
            AnnotationContent::Text(_) => "text",
            AnnotationContent::Picture { .. } => "picture",
            AnnotationContent::Unsupported { .. } => "other",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "highlight",
            "note",
            "note",
            "other",
            "ink",
            "text",
            "underline"
        ]
    );
    let highlight = &annotations[0];
    assert_eq!(highlight.comment, "Existing remark");
    assert_eq!(highlight.author.as_deref(), Some("Someone"));
    assert_eq!(highlight.color, Color::new(102, 255, 102));
    assert_eq!(
        highlight.content.area(),
        Some(area(28.0, 46.0, 200.0, 64.0))
    );
    assert_eq!(annotations[1].comment, "Łó");
    assert_eq!(annotations[2].reply_to, Some(annotations[1].id));
    assert!(!annotations[3].abilities.can_remove);
    assert!(!annotations[5].abilities.can_move, "it is locked");
}

#[test]
fn finds_the_annotation_below_the_pointer() {
    let session = open(&annotated());
    let at = |x, y| {
        session
            .annotation_at(0, point(x, y), 2.0)
            .map(|annotation| annotation.content)
    };
    assert!(matches!(
        at(100.0, 55.0),
        Some(AnnotationContent::Markup { .. })
    ));
    assert!(matches!(
        at(60.0, 220.0),
        Some(AnnotationContent::Ink { .. })
    ));
    assert!(matches!(
        at(310.0, 90.0),
        Some(AnnotationContent::Note { .. })
    ));
    assert_eq!(at(400.0, 280.0), None);
}

#[test]
fn recolours_existing_annotations_and_keeps_their_other_entries() {
    let source = annotated();
    let mut session = open(&source);
    let mut highlight = session.annotations(0).remove(0);
    highlight.color = RED;
    session.change_annotation(&highlight).unwrap();
    let result = document(&saved(&session));
    let dictionary = annotation_dictionary(&result, 0, 0);
    assert!(dictionary.contains_key("T") && dictionary.contains_key("Contents"));
    let picture = Rendering::of(&result, 0, 2.0);
    let [red, green, _] = picture.color_at(180.0, 50.0);
    assert!(red > 240 && green < 80, "80 percent red on white");
}

#[test]
fn moving_an_existing_annotation_keeps_its_appearance() {
    let mut recoloured = open(&annotated());
    let mut ink = recoloured.annotations(0).remove(4);
    ink.color = RED;
    recoloured.change_annotation(&ink).unwrap();

    let source = saved(&recoloured);
    let mut session = open(&source);
    let ink = session.annotations(0).remove(4);
    session.move_annotation(ink.id, 100.0, -20.0).unwrap();
    assert_eq!(
        session.undoable_edit().unwrap().kind,
        EditKind::MoveAnnotation
    );
    let result = saved(&session);
    let look = |bytes: &[u8]| {
        annotation_dictionary(&document(bytes), 0, 4)
            .get::<Dict<'_>>("AP")
            .unwrap()
            .get_ref("N")
    };
    assert_eq!(look(&source), look(&result));

    let moved = open(&result).annotations(0).remove(4);
    let (old, new) = (ink.content.area().unwrap(), moved.content.area().unwrap());
    assert!((new.left - old.left - 100.0).abs() < 0.01);
    assert!((new.top - old.top + 20.0).abs() < 0.01);
    let picture = Rendering::of(&document(&result), 0, 2.0);
    assert_eq!(picture.count([30.0, 205.0, 128.0, 275.0], is_red), 0);
    assert!(picture.count([135.0, 190.0, 228.0, 250.0], is_red) > 500);
}

#[test]
fn deleting_a_note_takes_its_popup_and_replies_along() {
    let source = annotated();
    let mut session = open(&source);
    let note = session.annotations(0).remove(1);
    session.remove_annotations(&[note.id]).unwrap();
    assert_eq!(session.annotations(0).len(), 5);
    let result = document(&saved(&session));
    let kinds: Vec<String> = result.pdf().pages()[0]
        .raw()
        .get::<Array<'_>>("Annots")
        .unwrap()
        .iter::<Dict<'_>>()
        .map(|annotation| {
            annotation
                .get::<Name<'_>>("Subtype")
                .unwrap()
                .as_str()
                .to_owned()
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "Highlight",
            "Circle",
            "Ink",
            "FreeText",
            "Link",
            "Underline"
        ]
    );
    session.undo().unwrap();
    assert_eq!(session.annotations(0).len(), 7);
}

#[test]
fn unsupported_and_locked_annotations_stay_untouched() {
    let source = annotated();
    let mut session = open(&source);
    let annotations = session.annotations(0);
    for index in [3, 5] {
        let mut annotation = annotations[index].clone();
        assert_eq!(
            session.remove_annotations(&[annotation.id]),
            Err(EditError::NotAllowed)
        );
        assert_eq!(
            session.move_annotation(annotation.id, 5.0, 5.0),
            Err(EditError::NotAllowed)
        );
        annotation.comment = "changed".to_owned();
        assert_eq!(
            session.change_annotation(&annotation),
            Err(EditError::NotAllowed)
        );
    }
    let highlight = annotations[0].id;
    session.remove_annotations(&[highlight]).unwrap();
    let result = document(&saved(&session));
    let circle = annotation_dictionary(&result, 0, 3);
    assert!(circle.contains_key("Secret"));
    let before = document(&source);
    assert_eq!(circle.data(), annotation_dictionary(&before, 0, 4).data());
}

#[test]
fn signatures_are_recognised_and_other_stamps_are_not() {
    let mut session = open(&annotated());
    let known = session.annotations(0).len();
    let contents: Vec<AnnotationContent> = one_of_each_kind()
        .into_iter()
        .filter(|content| {
            matches!(
                content,
                AnnotationContent::Ink { .. } | AnnotationContent::Picture { .. }
            )
        })
        .collect();
    assert_eq!(contents.len(), 2);
    for content in contents {
        let plain = NewAnnotation::new(0, content);
        session
            .add_annotation(plain.clone().as_signature())
            .unwrap();
        session.add_annotation(plain).unwrap();
    }
    let marks = |session: &EditSession| -> Vec<bool> {
        let annotations = session.annotations(0);
        annotations[known..]
            .iter()
            .map(|annotation| annotation.is_signature)
            .collect()
    };
    assert_eq!(marks(&session), [true, false, true, false]);
    let mut reopened = open(&saved(&session));
    assert_eq!(marks(&reopened), [true, false, true, false]);

    let signature = reopened.annotations(0)[known].clone();
    reopened.move_annotation(signature.id, 4.0, 5.0).unwrap();
    let mut forged = reopened.annotations(0)[known + 1].clone();
    forged.is_signature = true;
    assert!(reopened.change_annotation(&forged).is_err());
    assert_eq!(marks(&open(&saved(&reopened))), [true, false, true, false]);
}

#[test]
fn undo_and_redo_walk_through_every_state() {
    let mut session = open(&four_rotations());
    assert!(session.undo().is_none() && !session.has_unsaved_changes());
    let id = session
        .add_annotation(NewAnnotation::new(
            2,
            AnnotationContent::Note {
                position: point(50.0, 50.0),
            },
        ))
        .unwrap();
    session.move_annotation(id, 10.0, 0.0).unwrap();
    let mut note = session.annotation(id).unwrap();
    note.comment = "hello".to_owned();
    session.change_annotation(&note).unwrap();
    session.remove_annotations(&[id]).unwrap();
    assert!(session.annotations(2).is_empty());

    let kinds: Vec<EditKind> = std::iter::from_fn(|| session.undo())
        .inspect(|edit| assert_eq!(edit.pages, [2]))
        .map(|edit| edit.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            EditKind::RemoveAnnotation,
            EditKind::ChangeAnnotation,
            EditKind::MoveAnnotation,
            EditKind::AddAnnotation
        ]
    );
    assert!(!session.has_unsaved_changes());
    session.redo().unwrap();
    session.redo().unwrap();
    assert_eq!(
        session.annotation(id).unwrap().content,
        AnnotationContent::Note {
            position: point(60.0, 50.0)
        }
    );
    session.move_annotation(id, 1.0, 1.0).unwrap();
    assert!(session.redo().is_none(), "a new edit ends the old branch");
}

#[test]
fn changes_without_effect_are_not_recorded() {
    let mut session = open(&annotated());
    let annotation = session.annotations(0).remove(0);
    session.change_annotation(&annotation).unwrap();
    session.remove_annotations(&[]).unwrap();
    assert!(session.undoable_edit().is_none());
}

#[test]
fn refuses_unusable_input() {
    let mut session = open(&four_rotations());
    let mut add = |page, content| session.add_annotation(NewAnnotation::new(page, content));
    let note = |x| AnnotationContent::Note {
        position: point(x, 1.0),
    };
    assert_eq!(add(9, note(1.0)), Err(EditError::UnknownPage));
    assert_eq!(add(0, note(f32::NAN)), Err(EditError::InvalidGeometry));
    assert_eq!(add(0, note(1e30)), Err(EditError::InvalidGeometry));
    let empty = AnnotationContent::Picture {
        area: area(0.0, 0.0, 1.0, 1.0),
        picture: None,
    };
    assert_eq!(add(0, empty), Err(EditError::UnsupportedContent));
}

#[test]
fn hides_single_annotations_while_they_are_dragged() {
    let session: EditSession = open(&annotated());
    let ink = session.annotations(0).remove(4);
    let hidden = session.snapshot().document_without(&[ink.id]).unwrap();
    let is_blue = |[red, green, blue]: [u8; 3]| blue > 200 && red < 90 && green < 90;
    let place = [30.0, 205.0, 128.0, 275.0];
    assert_eq!(Rendering::of(&hidden, 0, 2.0).count(place, is_blue), 0);
    let shown = session.snapshot().document().unwrap();
    assert!(Rendering::of(&shown, 0, 2.0).count(place, is_blue) > 500);
    assert!(!session.has_unsaved_changes());
}

#[test]
fn a_changed_annotation_gets_an_appearance_if_it_had_none() {
    let mut session = open(&annotated());
    let mut highlight = session.annotations(0).remove(0);
    highlight.comment = "new remark".to_owned();
    session.change_annotation(&highlight).unwrap();
    let result = document(&saved(&session));
    assert!(annotation_dictionary(&result, 0, 0).contains_key("AP"));
    assert!(!annotation_dictionary(&result, 0, 5).contains_key("AP"));
}

#[test]
fn sessions_and_snapshots_can_move_between_threads() {
    fn assert_sendable<T: Send>() {}
    fn assert_shareable<T: Send + Sync + Clone>() {}
    assert_sendable::<EditSession>();
    assert_shareable::<recto_edit::Snapshot>();
}

#[test]
fn live_drawings_look_like_the_stored_annotations() {
    let source = document(&four_rotations());
    let mut session = open(&four_rotations());
    for page in 0..4 {
        for content in one_of_each_kind() {
            if matches!(content, AnnotationContent::Picture { .. }) {
                continue;
            }
            let new = NewAnnotation::new(page, content).with_color(Color::new(40, 120, 220));
            let preview = session.preview(&new).unwrap();
            let id = session.add_annotation(new).unwrap();
            assert_eq!(session.drawing(id).unwrap(), preview);
        }
        let drawings: Vec<_> = session
            .annotations(page)
            .iter()
            .map(|annotation| session.drawing(annotation.id).unwrap())
            .collect();
        let shown = session.snapshot().document().unwrap();
        let live = Rendering::with_drawings(&source, page, 2.0, &drawings);
        let stored = Rendering::of(&shown, page, 2.0);
        let empty = Rendering::of(&source, page, 2.0);
        assert!(empty.count_differences(&stored, 40) > 20_000);
        assert!(live.count_differences(&stored, 40) < 20, "page {page}");
    }
}

#[test]
fn refuses_what_could_not_be_stored() {
    let mut session = open(&annotated());
    let text = NewAnnotation::new(0, text_box(area(10.0, 10.0, 90.0, 40.0)));
    assert_eq!(
        session.add_annotation(text.clone().with_comment("remark")),
        Err(EditError::NotAllowed)
    );
    let id = session.add_annotation(text).unwrap();
    let mut annotation = session.annotation(id).unwrap();
    annotation.comment = "remark".to_owned();
    assert_eq!(
        session.change_annotation(&annotation),
        Err(EditError::NotAllowed)
    );
    let mut highlight = session.annotations(0).remove(0);
    highlight.author = Some("Somebody else".to_owned());
    assert_eq!(
        session.change_annotation(&highlight),
        Err(EditError::NotAllowed)
    );
}

#[test]
fn a_text_box_turned_by_another_program_is_not_redrawn_upright() {
    let mut objects = Objects::starting_with_catalog("");
    let look = objects.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 40 90] /Matrix [0 1 -1 0 0 0]",
        b"1 0 0 rg 0 0 40 90 re f",
    );
    let text = objects.add(format!("<< /Type /Annot /Subtype /FreeText /Rect [20 20 110 60] /Rotate 90 /DA (/Helv 11 Tf) /Contents (Turned) /AP << /N {look} 0 R >> >>"));
    let page = add_page(
        &mut objects,
        &PageShape::PLAIN,
        "turned",
        &format!("/Annots [{text} 0 R]"),
    );
    let mut session = open(&objects.finish(&[page]));
    let turned = session.annotations(0).remove(0);
    assert!(turned.abilities.can_move && !turned.abilities.can_restyle);
    session.move_annotation(turned.id, 10.0, 0.0).unwrap();
    let result = document(&saved(&session));
    let dictionary = annotation_dictionary(&result, 0, 0);
    assert_eq!(dictionary.get::<i32>("Rotate"), Some(90));
}
