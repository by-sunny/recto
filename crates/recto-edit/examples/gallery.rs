#[path = "../tests/common/mod.rs"]
mod common;

use common::documents::{FormOptions, PageShape, TEXT_LEFT, TEXT_LINES, TEXT_SIZE};
use common::documents::{annotated, form, four_rotations};
use recto_edit::recto_document::{Document, PagePoint, PageRect};
use recto_edit::{
    Alignment, AnnotationContent, Color, EditSession, FieldKind, FieldValue, FontFamily,
    MarkupStyle, NewAnnotation, Picture, TextBox, text_box_height,
};
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("a target folder is needed")?);
    std::fs::create_dir_all(&folder)?;
    match (std::env::args().nth(2), std::env::args().nth(3)) {
        (Some(source), password) => edit_file(&folder, Path::new(&source), password.as_deref()),
        _ => create_samples(&folder),
    }
}

fn create_samples(folder: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let sources = [
        ("rotations", four_rotations()),
        ("annotated", annotated()),
        ("form", form(&FormOptions::default())),
        (
            "form-bare",
            form(&FormOptions {
                with_appearances: false,
                form_entries: "/NeedAppearances true",
                ..FormOptions::default()
            }),
        ),
        (
            "form-rotated",
            form(&FormOptions {
                shape: PageShape {
                    media_box: [-20.0, 10.0, 440.0, 460.0],
                    crop_box: Some([0.0, 20.0, 420.0, 440.0]),
                    rotation: 90,
                },
                ..FormOptions::default()
            }),
        ),
    ];
    for (name, bytes) in sources {
        let source = folder.join(format!("{name}.pdf"));
        std::fs::write(&source, bytes)?;
        edit_file(folder, &source, None)?;
    }
    Ok(())
}

fn edit_file(
    folder: &Path,
    source: &Path,
    password: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let document = Document::open(source, password)?;
    let mut session = EditSession::unlocked_with(document.clone(), password).stored_at(source);
    for page in 0..document.page_count().min(6) {
        annotate(&mut session, page)?;
        change_existing(&mut session, page)?;
    }
    fill(&mut session)?;
    let name = source
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let shown = session.snapshot().document()?;
    session.save_as(&folder.join(format!("{name}-edited.pdf")))?;
    for page in 0..shown.page_count().min(6) {
        let picture = common::render::png(&shown, page, 2.0);
        std::fs::write(
            folder.join(format!("{name}-edited-{page}-hayro.png")),
            picture,
        )?;
    }
    Ok(())
}

fn line_area(index: usize, share: f32) -> PageRect {
    let (baseline, _) = TEXT_LINES[index];
    PageRect {
        left: TEXT_LEFT,
        top: baseline - TEXT_SIZE * 0.95,
        right: TEXT_LEFT + 270.0 * share,
        bottom: baseline + TEXT_SIZE * 0.25,
    }
}

fn signature() -> Picture {
    let (width, height) = (240_u32, 80_u32);
    let mut pixels = vec![0; (width * height * 4) as usize];
    for column in 0..width {
        let phase = column as f32 / 14.0;
        let center = 40.0 + 28.0 * phase.sin() * (1.0 - column as f32 / 300.0);
        for row in 0..height {
            let distance = (row as f32 - center).abs();
            let alpha = ((4.0 - distance) * 90.0).clamp(0.0, 255.0) as u8;
            let start = ((row * width + column) * 4) as usize;
            pixels[start..start + 4].copy_from_slice(&[20, 40, 140, alpha]);
        }
    }
    Picture::from_rgba(width, height, pixels).expect("the pixels match the size")
}

fn annotate(session: &mut EditSession, page: usize) -> Result<(), recto_edit::EditError> {
    session.add_annotation(
        NewAnnotation::new(
            page,
            AnnotationContent::highlight([line_area(0, 1.0), line_area(1, 0.5)]),
        )
        .with_comment("Two lines"),
    )?;
    for (style, index, color) in [
        (MarkupStyle::Underline, 1, Color::new(0, 120, 255)),
        (MarkupStyle::StrikeOut, 2, Color::new(230, 0, 0)),
    ] {
        session.add_annotation(
            NewAnnotation::new(
                page,
                AnnotationContent::markup(style, [line_area(index, 1.0)]),
            )
            .with_color(color),
        )?;
    }
    session.add_annotation(
        NewAnnotation::new(
            page,
            AnnotationContent::markup(MarkupStyle::Squiggly, [line_area(2, 0.6)]),
        )
        .with_color(Color::new(0, 150, 60)),
    )?;
    session.add_annotation(
        NewAnnotation::new(
            page,
            AnnotationContent::Note {
                position: PagePoint { x: 5.0, y: 48.0 },
            },
        )
        .with_comment("Zażółć gęślą jaźń"),
    )?;
    let strokes = vec![
        vec![
            PagePoint { x: 30.0, y: 130.0 },
            PagePoint { x: 45.0, y: 120.0 },
            PagePoint { x: 60.0, y: 140.0 },
            PagePoint { x: 75.0, y: 120.0 },
            PagePoint { x: 90.0, y: 135.0 },
        ],
        vec![PagePoint { x: 100.0, y: 128.0 }],
    ];
    session.add_annotation(
        NewAnnotation::new(
            page,
            AnnotationContent::Ink {
                strokes,
                width: 3.0,
            },
        )
        .with_color(Color::new(200, 0, 160))
        .with_opacity(0.6),
    )?;
    let text = "Über Łódź to İstanbul, çok güzel ąęśćż. Ελλάδα, Київ.";
    for (index, (font, alignment)) in [
        (FontFamily::Sans, Alignment::Left),
        (FontFamily::Serif, Alignment::Center),
    ]
    .into_iter()
    .enumerate()
    {
        let left = 115.0 + index as f32 * 80.0;
        let width = 75.0;
        session.add_annotation(
            NewAnnotation::new(
                page,
                AnnotationContent::Text(TextBox {
                    area: PageRect {
                        left,
                        top: 114.0,
                        right: left + width,
                        bottom: 114.0 + text_box_height(text, font, 7.5, width),
                    },
                    text: text.to_owned(),
                    font,
                    size: 7.5,
                    alignment,
                }),
            )
            .with_color(Color::new(120, 40, 0)),
        )?;
    }
    session.add_annotation(NewAnnotation::new(
        page,
        AnnotationContent::Picture {
            area: PageRect {
                left: 185.0,
                top: 8.0,
                right: 275.0,
                bottom: 38.0,
            },
            picture: Some(signature()),
        },
    ))?;
    Ok(())
}

fn change_existing(session: &mut EditSession, page: usize) -> Result<(), recto_edit::EditError> {
    for mut annotation in session.annotations(page) {
        if annotation.author.is_none() && annotation.comment == "Two lines" {
            break;
        }
        if annotation.abilities.can_restyle {
            annotation.color = Color::new(255, 140, 0);
            session.change_annotation(&annotation)?;
        }
        if annotation.abilities.can_move {
            session.move_annotation(annotation.id, 20.0, 10.0)?;
        }
    }
    Ok(())
}

fn fill(session: &mut EditSession) -> Result<(), recto_edit::EditError> {
    for field in session.fields() {
        if !field.is_fillable() {
            continue;
        }
        let value = match &field.kind {
            FieldKind::Text(options) if options.multiline => FieldValue::Text(
                "First line\nA longer second line that has to wrap: żółć, ığdır.".to_owned(),
            ),
            FieldKind::Text(options) => {
                let text = if options.comb {
                    "AB12ÜŻ"
                } else {
                    "Łukasz Öztürk"
                };
                let limit = options.max_length.unwrap_or(usize::MAX);
                FieldValue::Text(text.chars().take(limit).collect())
            }
            FieldKind::ListBox { options, .. } if options.len() > 3 => {
                FieldValue::Choices(vec![1, 3])
            }
            FieldKind::DropDown { .. } => FieldValue::Choices(vec![0]),
            FieldKind::RadioGroup { choices, .. } => FieldValue::Choices(vec![choices.len() / 2]),
            _ => FieldValue::Choices(vec![0]),
        };
        session.set_field(field.id, value)?;
    }
    Ok(())
}
