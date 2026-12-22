use recto_edit::recto_document::{Document, PageRect};
use recto_edit::{AnnotationContent, EditSession, NewAnnotation};
use std::path::PathBuf;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(std::env::args().nth(1).ok_or("a PDF file is needed")?);
    let timed = |name: &str, action: &mut dyn FnMut() -> Result<(), Box<dyn std::error::Error>>| {
        let start = Instant::now();
        let result = action();
        println!(
            "{name:<32} {:>9.2} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
        result
    };
    let mut document = None;
    timed("open document", &mut || {
        document = Some(Document::open(&path, None)?);
        Ok(())
    })?;
    let document = document.ok_or("the document did not open")?;
    println!(
        "{} pages, {} MB",
        document.page_count(),
        document.pdf().data().as_ref().len() / 1_000_000
    );
    let mut session = EditSession::new(document).stored_at(&path);
    timed("form fields", &mut || {
        println!("{} fields", session.fields().len());
        Ok(())
    })?;
    timed("first display document", &mut || {
        session.snapshot().document()?;
        Ok(())
    })?;
    for round in ["first", "second"] {
        timed(&format!("{round} highlight"), &mut || {
            let area = PageRect {
                left: 50.0,
                top: 50.0,
                right: 200.0,
                bottom: 70.0,
            };
            session.add_annotation(NewAnnotation::new(0, AnnotationContent::highlight([area])))?;
            Ok(())
        })?;
        timed(&format!("display document after {round}"), &mut || {
            session.snapshot().document()?;
            Ok(())
        })?;
    }
    let copy = std::env::temp_dir().join("recto-edit-timing.pdf");
    timed("save", &mut || Ok(session.save_as(&copy)?))?;
    timed("save again", &mut || Ok(session.save()?))?;
    std::fs::remove_file(copy)?;
    Ok(())
}
