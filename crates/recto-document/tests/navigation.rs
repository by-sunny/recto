use recto_document::{Destination, Document, OpenError, PagePoint, PageRect, PageSize, Target};

fn pdf_with(objects: &[&str]) -> Vec<u8> {
    let mut file = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(file.len());
        file.extend(format!("{} 0 obj\n{body}\nendobj\n", index + 1).bytes());
    }
    let table_start = file.len();
    file.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        file.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    file.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 2 0 R >>\nstartxref\n{table_start}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    file
}

fn sample() -> Document {
    let bytes = pdf_with(&[
        "<< /Type /Catalog /Pages 3 0 R /Outlines 6 0 R /Names << /Dests << /Names [(chapter) [5 0 R /FitH 700]] >> >> >>",
        "<< /Title (Sample) /Author <FEFF00DC> >>",
        "<< /Type /Pages /Kids [4 0 R 5 0 R] /Count 2 /MediaBox [0 0 600 800] >>",
        "<< /Type /Page /Parent 3 0 R /Annots [9 0 R 10 0 R 11 0 R] >>",
        "<< /Type /Page /Parent 3 0 R /Rotate 90 >>",
        "<< /Type /Outlines /First 7 0 R /Last 7 0 R /Count 2 >>",
        "<< /Title (One) /Parent 6 0 R /Count 1 /First 8 0 R /Last 8 0 R /Dest [4 0 R /XYZ 10 790 2] >>",
        "<< /Title (Two) /Parent 7 0 R /Next 8 0 R /A << /S /GoTo /D (chapter) >> >>",
        "<< /Type /Annot /Subtype /Link /Rect [100 700 200 720] /A << /S /URI /URI (https://example.org/) >> >>",
        "<< /Type /Annot /Subtype /Link /Rect [10 10 20 20] /A << /S /Named /N /NextPage >> >>",
        "<< /Type /Annot /Subtype /Text /Rect [10 10 20 20] >>",
    ]);
    Document::from_bytes(bytes, None).expect("the sample is a valid PDF")
}

#[test]
fn reports_page_sizes_after_rotation() {
    let document = sample();
    assert_eq!(document.page_count(), 2);
    assert_eq!(
        document.page_size(0),
        Some(PageSize {
            width: 600.0,
            height: 800.0
        })
    );
    assert_eq!(
        document.page_size(1),
        Some(PageSize {
            width: 800.0,
            height: 600.0
        })
    );
    assert_eq!(document.page_size(2), None);
}

#[test]
fn converts_between_page_and_user_space_on_rotated_pages() {
    let document = sample();
    for page in 0..2 {
        let geometry = document.geometry(page).unwrap();
        let point = PagePoint { x: 120.0, y: 45.0 };
        let restored = geometry.point_to_page(geometry.point_to_user_space(point));
        assert!((restored.x - point.x).abs() < 0.01 && (restored.y - point.y).abs() < 0.01);
    }
}

#[test]
fn reads_metadata() {
    let metadata = sample().metadata();
    assert_eq!(metadata.title.as_deref(), Some("Sample"));
    assert_eq!(metadata.author.as_deref(), Some("Ü"));
    assert_eq!(metadata.subject, None);
}

#[test]
fn resolves_the_outline_and_stops_at_cycles() {
    let outline = sample().outline();
    assert_eq!(outline.len(), 1);
    assert_eq!(outline[0].title, "One");
    assert!(outline[0].initially_open);
    assert_eq!(
        outline[0].target,
        Some(Target::Page(Destination {
            page: 0,
            position: Some(PagePoint { x: 10.0, y: 10.0 }),
            zoom: Some(2.0),
        }))
    );
    let nested = &outline[0].children;
    assert_eq!(nested.len(), 1);
    assert!(matches!(
        nested[0].target,
        Some(Target::Page(Destination {
            page: 1,
            position: Some(_),
            zoom: None
        }))
    ));
}

#[test]
fn finds_links_with_their_area() {
    let links = sample().links(0);
    assert_eq!(links.len(), 2);
    assert_eq!(
        links[0].area,
        PageRect {
            left: 100.0,
            top: 80.0,
            right: 200.0,
            bottom: 100.0
        }
    );
    assert_eq!(
        links[0].target,
        Target::Uri("https://example.org/".to_owned())
    );
    assert_eq!(links[1].target, Target::NextPage);
    assert!(sample().links(1).is_empty());
}

#[test]
fn rejects_files_that_are_not_pdfs() {
    let result = Document::from_bytes(b"plain text".to_vec(), None);
    assert!(matches!(result, Err(OpenError::Damaged)));
}

#[test]
fn can_be_shared_between_threads() {
    fn assert_shareable<T: Send + Sync + Clone>() {}
    assert_shareable::<Document>();
}
