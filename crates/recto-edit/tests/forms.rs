#![allow(clippy::unwrap_used)]

mod common;

use common::documents::{FormOptions, Objects, PageShape, add_page, form};
use common::render::Picture as Rendering;
use common::{area, document, field, field_id, open, saved};
use recto_edit::recto_document::hayro_syntax::object::{
    Array, Dict, Name, Object, ObjectIdentifier, Stream, String as PdfString,
};
use recto_edit::recto_document::{Document, PagePoint, decode_text_string};
use recto_edit::{
    Alignment, AnnotationContent, Color, EditError, EditSession, FieldId, FieldKind, FieldValue,
    FontFamily, NewAnnotation, TextOptions, Xfa,
};

fn standard_form() -> EditSession {
    open(&form(&FormOptions::default()))
}

fn text(value: &str) -> FieldValue {
    FieldValue::Text(value.to_owned())
}

fn set(session: &mut EditSession, name: &str, value: FieldValue) {
    let id = field_id(session, name);
    session.set_field(id, value).unwrap();
}

fn acro_form(document: &Document) -> Dict<'_> {
    let xref = document.pdf().xref();
    xref.get::<Dict<'_>>(xref.root_id())
        .unwrap()
        .get::<Dict<'_>>("AcroForm")
        .unwrap()
}

fn widget_dictionary<'a>(document: &'a Document, field_name: &str) -> Vec<Dict<'a>> {
    document.pdf().pages()[0]
        .raw()
        .get::<Array<'_>>("Annots")
        .unwrap()
        .iter::<Dict<'_>>()
        .filter(|widget| {
            widget
                .get::<PdfString<'_>>("T")
                .or_else(|| widget.get::<Dict<'_>>("Parent")?.get::<PdfString<'_>>("T"))
                .is_some_and(|name| decode_text_string(name.as_bytes()) == field_name)
        })
        .collect()
}

fn appearance_text(document: &Document, field_name: &str) -> String {
    let widget = widget_dictionary(document, field_name).remove(0);
    let stream = widget
        .get::<Dict<'_>>("AP")
        .unwrap()
        .get::<Stream<'_>>("N")
        .unwrap();
    String::from_utf8(stream.decoded_data().unwrap().into_owned()).unwrap()
}

fn is_dark(color: [u8; 3]) -> bool {
    color.iter().all(|channel| *channel < 90)
}

#[test]
fn describes_every_field() {
    let session = standard_form();
    let names: Vec<String> = session
        .fields()
        .into_iter()
        .map(|field| field.name)
        .collect();
    assert_eq!(
        names,
        [
            "person.name",
            "person.city",
            "remarks",
            "account",
            "total",
            "agree",
            "color",
            "country",
            "languages",
            "send",
            "signature"
        ]
    );

    let name = field(&session, "person.name");
    assert_eq!(name.label.as_deref(), Some("Full name"));
    assert!(name.required && !name.read_only && name.is_fillable());
    assert_eq!(name.style.alignment, Alignment::Center);
    assert_eq!(name.style.size, None);
    assert_eq!(name.style.color, Color::new(0, 0, 153));
    let place = name.widgets[0].area;
    assert_eq!(
        [place.left, place.top, place.right, place.bottom],
        [100.0, 130.0, 300.0, 152.0]
    );

    let city = field(&session, "person.city");
    assert_eq!(city.value, text("Wien"));
    assert_eq!(city.style.font, FontFamily::Serif);
    assert_eq!(city.style.size, Some(12.0));
    assert_eq!(city.style.alignment, Alignment::Right);

    assert_eq!(
        field(&session, "account").kind,
        FieldKind::Text(TextOptions {
            comb: true,
            max_length: Some(10),
            ..TextOptions::default()
        })
    );
    let FieldKind::RadioGroup {
        choices,
        can_be_cleared,
    } = field(&session, "color").kind
    else {
        panic!("colour is a radio group");
    };
    assert!(!can_be_cleared);
    let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
    assert_eq!(labels, ["red", "green", "blue"]);

    let country = field(&session, "country");
    assert_eq!(
        country.kind,
        FieldKind::DropDown {
            options: vec![
                "Österreich".to_owned(),
                "Polska".to_owned(),
                "Schweiz".to_owned()
            ],
            accepts_own_text: true
        }
    );
    assert_eq!(country.value, FieldValue::Choices(vec![1]));
    assert_eq!(country.display_text(), "Polska");
    assert_eq!(
        field(&session, "signature").kind,
        FieldKind::Signature { signed: false }
    );
    assert!(!field(&session, "send").is_fillable());
}

#[test]
fn values_read_back_after_saving() {
    let mut session = standard_form();
    let values = [
        ("person.name", text("Łukasz Öztürk")),
        ("person.city", text("")),
        ("remarks", text("one\ntwo (three) \\ four")),
        ("account", text("1234567890")),
        ("agree", FieldValue::Choices(vec![0])),
        ("color", FieldValue::Choices(vec![2])),
        ("country", FieldValue::Choices(vec![0])),
        ("languages", FieldValue::Choices(vec![0, 3])),
    ];
    for (name, value) in &values {
        set(&mut session, name, value.clone());
    }
    for session in [&session, &open(&saved(&session))] {
        for (name, value) in &values {
            assert_eq!(field(session, name).value, *value, "{name}");
        }
    }
}

#[test]
fn stores_values_the_way_other_programs_expect() {
    let mut session = standard_form();
    set(&mut session, "color", FieldValue::Choices(vec![1]));
    set(&mut session, "agree", FieldValue::Choices(vec![0]));
    set(&mut session, "country", FieldValue::Choices(vec![0]));
    set(&mut session, "languages", FieldValue::Choices(vec![1, 3]));
    let result = document(&saved(&session));

    let radios = widget_dictionary(&result, "color");
    let states: Vec<String> = radios
        .iter()
        .map(|widget| widget.get::<Name<'_>>("AS").unwrap().as_str().to_owned())
        .collect();
    assert_eq!(states, ["Off", "1", "Off"]);
    let parent = radios[0].get::<Dict<'_>>("Parent").unwrap();
    assert_eq!(parent.get::<Name<'_>>("V").unwrap().as_str(), "1");
    assert!(radios.iter().all(|widget| !widget.contains_key("V")));

    let agree = widget_dictionary(&result, "agree").remove(0);
    assert_eq!(agree.get::<Name<'_>>("V").unwrap().as_str(), "Yes");
    assert_eq!(agree.get::<Name<'_>>("AS").unwrap().as_str(), "Yes");

    let country = widget_dictionary(&result, "country").remove(0);
    assert_eq!(country.get::<PdfString<'_>>("V").unwrap().as_bytes(), b"at");

    let languages = widget_dictionary(&result, "languages").remove(0);
    let chosen: Vec<Vec<u8>> = languages
        .get::<Array<'_>>("V")
        .unwrap()
        .iter::<PdfString<'_>>()
        .map(|value| value.as_bytes().to_vec())
        .collect();
    assert_eq!(chosen, [b"English".to_vec(), b"T\xFCrk\xE7e".to_vec()]);
    let indices: Vec<i32> = languages.get::<Array<'_>>("I").unwrap().iter().collect();
    assert_eq!(indices, [1, 3]);
}

#[test]
fn uses_the_font_of_the_field_when_it_has_all_characters() {
    let mut session = standard_form();
    set(&mut session, "person.city", text("Graz"));
    let result = document(&saved(&session));
    let content = appearance_text(&result, "city");
    assert!(content.contains("/TiRo 12 Tf\n0.6 0 0 rg"), "{content}");
    assert!(content.contains("(Graz) Tj"), "{content}");

    set(&mut session, "person.city", text("Łódź"));
    let result = document(&saved(&session));
    let content = appearance_text(&result, "city");
    assert!(content.contains("/RectoSerif 12 Tf"), "{content}");
}

#[test]
fn values_appear_inside_their_field_on_every_page_rotation() {
    for rotation in [0, 90, 180, 270] {
        let bytes = form(&FormOptions {
            shape: PageShape {
                rotation,
                media_box: [-20.0, 10.0, 440.0, 460.0],
                crop_box: Some([0.0, 20.0, 420.0, 440.0]),
            },
            ..FormOptions::default()
        });
        let mut session = open(&bytes);
        set(&mut session, "remarks", text("Zażółć gęślą\njaźń"));
        set(&mut session, "account", text("7"));
        let empty = Rendering::of(&document(&bytes), 0, 2.0);
        let picture = Rendering::of(&document(&saved(&session)), 0, 2.0);
        let upper_left = [22.0, 162.0, 90.0, 190.0];
        assert_eq!(empty.count(upper_left, is_dark), 0);
        assert!(picture.count(upper_left, is_dark) > 200, "{rotation}");
        assert_eq!(picture.count([110.0, 163.0, 197.0, 217.0], is_dark), 0);
        assert!(picture.count([211.0, 162.0, 228.0, 180.0], is_dark) > 20);
        assert_eq!(picture.count([232.0, 163.0, 245.0, 180.0], is_dark), 0);
    }
}

#[test]
fn buttons_follow_their_rules_when_pressed() {
    let mut session = standard_form();
    let agree = field_id(&session, "agree");
    session.press_button(agree, 0).unwrap();
    assert_eq!(field(&session, "agree").value, FieldValue::Choices(vec![0]));
    session.press_button(agree, 0).unwrap();
    assert!(field(&session, "agree").value.is_empty());

    let color = field_id(&session, "color");
    session.press_button(color, 2).unwrap();
    session.press_button(color, 1).unwrap();
    assert_eq!(field(&session, "color").value, FieldValue::Choices(vec![1]));
    session.press_button(color, 1).unwrap();
    assert_eq!(field(&session, "color").value, FieldValue::Choices(vec![1]));
    assert_eq!(
        session.set_field(color, FieldValue::Choices(Vec::new())),
        Err(EditError::InvalidValue)
    );
    assert_eq!(session.press_button(color, 7), Err(EditError::InvalidValue));
}

#[test]
fn refuses_values_that_do_not_fit() {
    let mut session = standard_form();
    let mut attempt = |name: &str, value| {
        let id = field_id(&session, name);
        session.set_field(id, value)
    };
    assert_eq!(
        attempt("account", text("12345678901")),
        Err(EditError::TooLong { limit: 10 })
    );
    assert_eq!(
        attempt("agree", FieldValue::Choices(vec![1])),
        Err(EditError::InvalidValue)
    );
    assert_eq!(attempt("agree", text("Yes")), Err(EditError::InvalidValue));
    assert_eq!(
        attempt("country", FieldValue::Choices(vec![0, 1])),
        Err(EditError::InvalidValue)
    );
    assert_eq!(
        attempt("send", FieldValue::Choices(vec![0])),
        Err(EditError::NotFillable)
    );
    assert_eq!(attempt("signature", text("x")), Err(EditError::NotFillable));
    assert_eq!(attempt("country", text("Italia")), Ok(()));
    assert_eq!(attempt("person.name", text("a\nb")), Ok(()));
    assert_eq!(field(&session, "country").value, text("Italia"));
    assert_eq!(field(&session, "person.name").value, text("a b"));
}

#[test]
fn an_edit_names_the_fields_it_changed() {
    let mut session = standard_form();
    let name = field_id(&session, "person.name");
    let before = session.fields();
    session.set_field(name, text("Zoë")).unwrap();
    let changed = |session: &EditSession| -> Vec<FieldId> {
        let after = session.fields();
        let pairs = before.iter().zip(&after);
        pairs
            .filter(|(before, after)| before != after)
            .map(|(before, _)| before.id)
            .collect()
    };
    assert_eq!(session.undoable_edit().unwrap().fields, [name]);
    assert_eq!(changed(&session), [name]);
    session
        .set_fields(vec![(name, text("Ada")), (name, text("Zoë"))])
        .unwrap();
    assert_eq!(session.undoable_edit().unwrap().fields, [name]);
    session.undo();
    assert_eq!(session.undo().unwrap().fields, [name]);
    assert!(changed(&session).is_empty());
    assert_eq!(session.redo().unwrap().fields, [name]);
    session
        .add_annotation(NewAnnotation::new(
            0,
            AnnotationContent::highlight([area(10.0, 10.0, 60.0, 20.0)]),
        ))
        .unwrap();
    assert!(session.undoable_edit().unwrap().fields.is_empty());
}

#[test]
fn undo_covers_form_fields_and_annotations_together() {
    let mut session = standard_form();
    set(&mut session, "person.name", text("Ada"));
    let content = AnnotationContent::Note {
        position: PagePoint { x: 5.0, y: 5.0 },
    };
    session
        .add_annotation(NewAnnotation::new(0, content))
        .unwrap();
    set(&mut session, "person.name", text("Bea"));
    session.undo();
    assert_eq!(field(&session, "person.name").value, text("Ada"));
    session.undo();
    assert!(session.annotations(0).is_empty());
    session.undo();
    assert_eq!(field(&session, "person.name").value, text(""));
    assert!(!session.has_unsaved_changes());
}

#[test]
fn calculated_fields_are_reported_and_can_be_filled_by_hand() {
    let mut session = standard_form();
    let total = field(&session, "total");
    assert!(total.read_only && total.scripts.calculates && total.is_fillable());
    assert_eq!(session.form_notices().calculated_fields, [total.id]);
    assert!(session.form_notices().contains_scripts);
    set(&mut session, "total", text("42"));
    let result = document(&saved(&session));
    assert!(widget_dictionary(&result, "total")[0].contains_key("AA"));
}

#[test]
fn shows_and_completes_forms_without_appearances() {
    let bytes = form(&FormOptions {
        with_appearances: false,
        form_entries: "/NeedAppearances true",
        ..FormOptions::default()
    });
    let mut session = open(&bytes);
    let city = [312.0, 132.0, 398.0, 150.0];
    let is_red = |[red, green, blue]: [u8; 3]| red > 130 && green < 80 && blue < 80;
    let original = Rendering::of(&document(&bytes), 0, 2.0);
    assert_eq!(original.count(city, is_red), 0);
    let shown = session.snapshot().document().unwrap();
    assert!(Rendering::of(&shown, 0, 2.0).count(city, is_red) > 50);
    assert_eq!(saved(&session), bytes, "showing values changes nothing");

    set(&mut session, "color", FieldValue::Choices(vec![0]));
    let result = document(&saved(&session));
    assert!(!acro_form(&result).contains_key("NeedAppearances"));
    let picture = Rendering::of(&result, 0, 2.0);
    assert!(picture.count(city, is_red) > 50);
    assert!(is_dark(picture.color_at(68.0, 238.0)));
    assert!(!is_dark(picture.color_at(98.0, 238.0)));
}

#[test]
fn xfa_data_is_reported_and_removed_once_a_field_changes() {
    let bytes = form(&FormOptions {
        form_entries: "/XFA [(template) (placeholder)]",
        ..FormOptions::default()
    });
    let mut session = open(&bytes);
    assert_eq!(session.form_notices().xfa, Xfa::AlongsideFields);
    set(&mut session, "person.name", text("Ada"));
    let result = document(&saved(&session));
    assert!(!acro_form(&result).contains_key("XFA"));
    assert_eq!(open(&saved(&session)).form_notices().xfa, Xfa::None);

    let mut objects = Objects::starting_with_catalog(
        "/NeedsRendering true /AcroForm << /Fields [] /XFA [(template) (placeholder)] >>",
    );
    let page = add_page(&mut objects, &PageShape::PLAIN, "Please wait", "");
    let session = open(&objects.finish(&[page]));
    assert_eq!(session.form_notices().xfa, Xfa::Only);
    assert!(session.fields().is_empty());
}

fn designed_form(template: &str, is_split: bool) -> Vec<u8> {
    let mut objects =
        Objects::starting_with_catalog("/AcroForm << /Fields [3 0 R 4 0 R] /XFA 5 0 R >>");
    for (name, flags, left) in [("Amount", 0, 20), ("Total", 1, 220)] {
        objects.add(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (form1[0].#subform[0].{name}[0]) \
             /Ff {flags} /Rect [{left} 100 {} 120] /F 4 >>",
            left + 100
        ));
    }
    if is_split {
        objects.add("[(config) 6 0 R (template) 7 0 R]");
        objects.add_stream("", b"<config/>");
    }
    objects.add_stream("", template.as_bytes());
    let page = add_page(
        &mut objects,
        &PageShape::PLAIN,
        "designed",
        "/Annots [3 0 R 4 0 R]",
    );
    objects.finish(&[page])
}

#[test]
fn sums_that_only_the_xfa_part_knows_are_reported() {
    let template = |script: &str| {
        format!(
            "<template><subform name=\"form1\"><subform>\
             <field name=\"Amount\"><calculate override=\"error\"/></field>\
             <field name=\"Total\" access=\"readOnly\"><calculate>{script}</calculate></field>\
             </subform></subform></template>"
        )
    };
    let total = "form1[0].#subform[0].Total[0]";
    for is_split in [true, false] {
        let sums = template("<script>Sum(Amount)</script>");
        let session = open(&designed_form(&sums, is_split));
        let id = field_id(&session, total);
        assert_eq!(session.form_notices().calculated_fields, [id]);

        let session = open(&designed_form(&template(""), is_split));
        assert_eq!(session.form_notices().xfa, Xfa::AlongsideFields);
        assert!(session.form_notices().calculated_fields.is_empty());
    }
}

#[test]
fn fields_with_the_same_name_share_their_value() {
    let mut objects = Objects::starting_with_catalog("/AcroForm << /Fields [3 0 R 4 0 R] >>");
    for left in [20, 220] {
        objects.add(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (date) /Rect [{left} 100 {} 120] /F 4 >>",
            left + 100
        ));
    }
    let page = add_page(
        &mut objects,
        &PageShape::PLAIN,
        "twins",
        "/Annots [3 0 R 4 0 R]",
    );
    let mut session = open(&objects.finish(&[page]));
    assert_eq!(session.fields().len(), 1);
    assert_eq!(field(&session, "date").widgets.len(), 2);
    set(&mut session, "date", text("24.12."));
    let result = document(&saved(&session));
    for number in [3, 4] {
        let widget = result
            .pdf()
            .xref()
            .get::<Dict<'_>>(ObjectIdentifier::new(number, 0))
            .unwrap();
        assert_eq!(
            widget.get::<PdfString<'_>>("V").unwrap().as_bytes(),
            b"24.12."
        );
        assert!(widget.contains_key("AP"));
    }
}

#[test]
fn finds_widgets_that_the_form_does_not_list() {
    let mut objects = Objects::starting_with_catalog("/AcroForm << /Fields [] >>");
    objects.add("<< /FT /Tx /T (group) /MaxLen 4 /Kids [4 0 R] >>");
    objects
        .add("<< /Type /Annot /Subtype /Widget /Parent 3 0 R /T (part) /Rect [20 100 90 120] >>");
    let page = add_page(&mut objects, &PageShape::PLAIN, "lost", "/Annots [4 0 R]");
    let mut session = open(&objects.finish(&[page]));
    let part = field(&session, "group.part");
    assert!(matches!(part.kind, FieldKind::Text(options) if options.max_length == Some(4)));
    assert_eq!(
        session.field_at(0, PagePoint { x: 50.0, y: 190.0 }),
        Some((part.id, 0))
    );
    set(&mut session, "group.part", text("abc"));
    assert_eq!(
        field(&open(&saved(&session)), "group.part").value,
        text("abc")
    );
}

#[test]
fn password_fields_are_never_stored() {
    let mut objects = Objects::starting_with_catalog("/AcroForm << /Fields [3 0 R] >>");
    objects.add(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /Ff 8192 /T (secret) /Rect [20 100 90 120] >>",
    );
    let page = add_page(&mut objects, &PageShape::PLAIN, "secret", "/Annots [3 0 R]");
    let mut session = open(&objects.finish(&[page]));
    let id = field_id(&session, "secret");
    assert_eq!(
        session.set_field(id, text("hunter2")),
        Err(EditError::NotFillable)
    );
}

#[test]
fn keeps_the_text_searchable() {
    let mut session = standard_form();
    set(&mut session, "person.name", text("Łukasz"));
    let result = document(&saved(&session));
    let widget = widget_dictionary(&result, "name").remove(0);
    let fonts = widget
        .get::<Dict<'_>>("AP")
        .and_then(|appearance| appearance.get::<Stream<'_>>("N"))
        .and_then(|stream| stream.dict().get::<Dict<'_>>("Resources"))
        .and_then(|resources| resources.get::<Dict<'_>>("Font"))
        .unwrap();
    let font = fonts.get::<Dict<'_>>("RectoSans").unwrap();
    let map = font.get::<Stream<'_>>("ToUnicode").unwrap();
    let map = String::from_utf8(map.decoded_data().unwrap().into_owned()).unwrap();
    assert!(map.contains("<0001> <0141>"), "{map}");
    assert!(matches!(
        font.get::<Object<'_>>("DescendantFonts"),
        Some(Object::Array(_))
    ));
}

#[test]
fn tells_which_text_size_is_used_and_whether_the_text_fits() {
    let session = standard_form();
    let fit = |name: &str, text: &str| session.text_fit(field_id(&session, name), 0, text).unwrap();
    assert_eq!(fit("person.city", "Graz").size, 12.0);
    assert!(fit("person.city", "Graz").fits);
    assert!(!fit("person.city", "Klagenfurt am Woerthersee").fits);
    let (short, long) = (
        fit("person.name", "Ada"),
        fit("person.name", &"long name ".repeat(6)),
    );
    assert!(short.size > 15.0 && long.size < short.size && long.fits);
    assert!(!fit("remarks", &"many words ".repeat(60)).fits);
    assert!(
        session
            .text_fit(field_id(&session, "agree"), 0, "")
            .is_none()
    );
}

#[test]
fn shows_a_value_while_it_is_being_typed() {
    let session = standard_form();
    let id = field_id(&session, "remarks");
    let typing = session.preview_field(id, text("typing")).unwrap();
    let picture = Rendering::of(&typing.document().unwrap(), 0, 2.0);
    assert!(picture.count([22.0, 162.0, 90.0, 176.0], is_dark) > 100);
    assert!(session.undoable_edit().is_none());
    assert!(!session.has_unsaved_changes());
}

#[test]
fn visits_fields_in_the_order_of_the_page() {
    let session = standard_form();
    let names: Vec<String> = session
        .tab_order(0)
        .into_iter()
        .map(|(id, widget)| format!("{}{widget}", session.field(id).unwrap().name))
        .collect();
    assert_eq!(
        names[..6],
        [
            "person.name0",
            "person.city0",
            "remarks0",
            "account0",
            "total0",
            "agree0"
        ]
    );
    assert_eq!(names[6..9], ["color0", "color1", "color2"]);
    assert!(session.tab_order(5).is_empty());
}

#[test]
fn keeps_showing_a_value_that_is_not_among_the_options() {
    let mut objects = Objects::starting_with_catalog(
        "/AcroForm << /NeedAppearances true /Fields [3 0 R 4 0 R] >>",
    );
    objects.add("<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 131072 /T (list) /Opt [(a)] /V (old) /Rect [20 100 190 120] >>");
    objects.add("<< /Type /Annot /Subtype /Widget /FT /Tx /T (other) /Rect [220 100 290 120] >>");
    let page = add_page(
        &mut objects,
        &PageShape::PLAIN,
        "choice",
        "/Annots [3 0 R 4 0 R]",
    );
    let mut session = open(&objects.finish(&[page]));
    assert_eq!(field(&session, "list").value, text("old"));
    set(&mut session, "other", text("x"));
    let result = document(&saved(&session));
    assert!(appearance_text(&result, "list").contains("(old) Tj"));
}

fn incomplete_form(form_entries: &str, field_entries: &str) -> Vec<u8> {
    let mut objects = Objects::starting_with_catalog(&format!(
        "/AcroForm << {form_entries} /DA (/Helv 12 Tf 0 g) /Fields [3 0 R 4 0 R] >>"
    ));
    objects.add(format!(
        "<< /Type /Annot /Subtype /Widget /T (old) /Rect [20 100 120 120] /F 4 {field_entries} >>"
    ));
    objects
        .add("<< /Type /Annot /Subtype /Widget /FT /Tx /T (other) /Rect [220 100 290 120] /F 4 >>");
    let empty = objects.add_stream("/Type /XObject /Subtype /Form /BBox [0 0 100 20]", b"");
    let mark = objects.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 20]",
        b"0 g 0 0 100 20 re f",
    );
    assert_eq!((empty, mark), (5, 6));
    let page = add_page(
        &mut objects,
        &PageShape::PLAIN,
        "incomplete",
        "/Annots [3 0 R 4 0 R]",
    );
    objects.finish(&[page])
}

fn dark_pixels_in_old_field(document: &Document) -> usize {
    Rendering::of(document, 0, 2.0).count([20.0, 180.0, 120.0, 200.0], is_dark)
}

#[test]
fn untouched_fields_keep_showing_their_value_when_another_one_changes() {
    let fields = [
        "/FT /Btn /V /Yes",
        "/FT /Btn /V /Agreed /MK << /CA (n) >>",
        "/FT /Btn /Ff 32768 /V /second /MK << /CA (n) >>",
        "/FT /Btn /V /Yes /AS /Off /AP << /N << /Yes 6 0 R /Off 5 0 R >> >>",
        "/FT /Btn /V /Yes /AP << /N << /Yes 6 0 R /Off 5 0 R >> >>",
        "/FT /Btn /Ff 32768 /V /Yes /AS /Off /AP << /N << /Yes 6 0 R /Off 5 0 R >> >>",
        "/FT /Tx /V (12500.00) /AA << /F << /S /JavaScript /JS (x) >> >> /AP << /N 5 0 R >>",
        "/FT /Ch /Ff 131072 /Opt [(abc)] /V (abc) /AP << /N 5 0 R >>",
        "/FT /Btn /Ff 65536 /AP << /N 6 0 R >>",
    ];
    for entries in fields {
        let source = incomplete_form("/NeedAppearances true", entries);
        let mut session = open(&source);
        assert!(
            dark_pixels_in_old_field(&session.snapshot().document().unwrap()) > 100,
            "{entries}"
        );
        let before = field(&session, "old").value;
        set(&mut session, "other", text("x"));
        let updated = saved(&session);
        assert!(
            dark_pixels_in_old_field(&document(&updated)) > 100,
            "{entries}"
        );
        assert_eq!(field(&open(&updated), "old").value, before, "{entries}");
    }
}

#[test]
fn a_check_box_is_reported_the_way_it_is_shown() {
    let states = "/AP << /N << /Yes 6 0 R /Off 5 0 R >> >>";
    let value = |entries: &str| {
        let source = incomplete_form("", &format!("/FT /Btn {entries} {states}"));
        let session = open(&source);
        let shown = dark_pixels_in_old_field(&session.snapshot().document().unwrap()) > 100;
        let is_on = !field(&session, "old").value.is_empty();
        assert_eq!(shown, is_on, "{entries}");
        is_on
    };
    assert!(value("/V /Yes /AS /Yes"));
    assert!(!value("/V /Yes /AS /Off"));
    assert!(value("/V /Yes"));
    assert!(value("/AS /Yes"));
    assert!(!value(""));
}

#[test]
fn clearing_a_list_overrides_an_inherited_choice() {
    let mut objects = Objects::starting_with_catalog("/AcroForm << /Fields [3 0 R] >>");
    objects.add("<< /T (group) /FT /Ch /V (a) /Opt [(a) (b)] /Kids [4 0 R] >>");
    objects
        .add("<< /Type /Annot /Subtype /Widget /T (list) /Parent 3 0 R /Rect [20 100 90 150] >>");
    let page = add_page(&mut objects, &PageShape::PLAIN, "list", "/Annots [4 0 R]");
    let mut session = open(&objects.finish(&[page]));
    assert_eq!(
        field(&session, "group.list").value,
        FieldValue::Choices(vec![0])
    );
    set(&mut session, "group.list", FieldValue::Choices(Vec::new()));
    let reopened = open(&saved(&session));
    assert!(field(&reopened, "group.list").value.is_empty());
}

#[test]
fn checks_the_glyphs_of_embedded_fonts() {
    let font = include_bytes!("../assets/fonts/LiberationSerif-Regular.ttf");
    let with_font = |name: &str, program: &[u8]| {
        let mut objects = Objects::starting_with_catalog(
            "/AcroForm << /Fields [3 0 R] /DA (/Own 12 Tf 0 g) /DR << /Font << /Own 4 0 R >> >> >>",
        );
        objects.add("<< /Type /Annot /Subtype /Widget /FT /Tx /T (own) /Rect [20 100 190 120] >>");
        let widths = "500 ".repeat(224);
        objects.add(format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /{name} /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [128 /Lslash /uni6F22] >> /FirstChar 32 /LastChar 255 /Widths [{widths}] /FontDescriptor << /Type /FontDescriptor /FontName /{name} /Flags 32 /FontFile2 5 0 R >> >>"
        ));
        objects.add_stream("", program);
        let page = add_page(&mut objects, &PageShape::PLAIN, "own", "/Annots [3 0 R]");
        open(&objects.finish(&[page]))
    };
    let content = |mut session: EditSession, value: &str| {
        set(&mut session, "own", text(value));
        appearance_text(&document(&saved(&session)), "own")
    };
    assert!(content(with_font("Own", font), "Graz").contains("/Own 12 Tf"));
    assert!(content(with_font("Own", font), "\u{141}").contains("/Own 12 Tf"));
    assert!(content(with_font("Own", font), "\u{6F22}").contains("/Recto"));
    assert!(content(with_font("ABCDEF+Own", font), "Graz").contains("/Recto"));
    assert!(content(with_font("Own", b"broken"), "Graz").contains("/Recto"));
}
