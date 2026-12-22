use super::*;
use crate::layout::{Delivery, Fit, Grid, GridOrder, PagesPerSheet, Sheet};
use crate::paper::{Margins, Paper};
use crate::printer::{Orientation, Scaling};
use crate::sample::{Sample, annotated, shapes_and_turns, unusual_structure};
use recto_render::{Renderer, Settings};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const RESOLUTION: f32 = 72.0;
const LARGEST_DIFFERENCE: f64 = 1.5;

struct Picture {
    width: usize,
    height: usize,
    bgra: Vec<u8>,
}

impl Picture {
    fn turned_right(&self) -> Self {
        let mut bgra = Vec::with_capacity(self.bgra.len());
        for row in 0..self.width {
            for column in 0..self.height {
                bgra.extend_from_slice(self.pixel(row, self.height - 1 - column));
            }
        }
        Self {
            width: self.height,
            height: self.width,
            bgra,
        }
    }

    fn pixel(&self, x: usize, y: usize) -> &[u8] {
        let start = (y * self.width + x) * 4;
        &self.bgra[start..start + 4]
    }

    fn color_at(&self, x: f64, y: f64) -> [u8; 3] {
        let pixel = self.pixel(x as usize, y as usize);
        [pixel[2], pixel[1], pixel[0]]
    }

    fn difference_to(&self, other: &Self) -> f64 {
        assert_eq!((self.width, self.height), (other.width, other.height));
        let sum: u64 = self
            .bgra
            .iter()
            .zip(&other.bgra)
            .map(|(one, two)| u64::from(one.abs_diff(*two)))
            .sum();
        sum as f64 / self.bgra.len() as f64
    }
}

fn pictures_of(document: &Document) -> Vec<Picture> {
    let renderer = Renderer::<()>::start(document.clone(), Settings::default(), |_| (), |_| {});
    (0..document.page_count())
        .map(|page| {
            let printed = renderer.print(page, RESOLUTION).unwrap();
            let (width, height) = (printed.width() as usize, printed.height() as usize);
            let bgra = printed.flat_map(|band| band.unwrap().pixels.bgra).collect();
            Picture {
                width,
                height,
                bgra,
            }
        })
        .collect()
}

fn composed(document: &Document, composition: &Composition) -> Document {
    let bytes = composition
        .write(document, Vec::new(), &Control::default())
        .unwrap();
    keep_for_inspection(&bytes);
    Document::from_bytes(bytes, None).unwrap()
}

fn keep_for_inspection(bytes: &[u8]) {
    let thread = std::thread::current();
    keep_named(thread.name().unwrap_or("sample"), bytes);
}

fn keep_named(name: &str, bytes: &[u8]) {
    if let Some(folder) = std::env::var_os("RECTO_PRINT_SAMPLES") {
        let name = name.replace("::", "-");
        std::fs::write(std::path::Path::new(&folder).join(name + ".pdf"), bytes).unwrap();
    }
}

#[test]
fn samples_open_and_can_be_kept() {
    let samples = [
        ("shapes", shapes_and_turns(), 12),
        ("annotated", annotated(), 2),
        ("unusual", unusual_structure(), 2),
    ];
    for (name, sample, page_count) in samples {
        let bytes = sample.bytes();
        keep_named(name, &bytes);
        assert_eq!(
            Document::from_bytes(bytes, None).unwrap().page_count(),
            page_count
        );
    }
}

fn whole(document: &Document) -> Composition {
    Composition {
        pages: (0..document.page_count()).collect(),
        layout: Layout::unchanged(),
        quarter_turns: 0,
        annotations: true,
    }
}

#[test]
fn pages_of_every_shape_look_the_same() {
    let document = shapes_and_turns().document();
    let result = composed(&document, &whole(&document));
    assert_eq!(result.page_count(), document.page_count());
    let last = document.page_count() - 1;
    let (before, after) = (pictures_of(&document), pictures_of(&result));
    for (page, (before, after)) in before.iter().zip(&after).enumerate().take(last) {
        let difference = before.difference_to(after);
        assert!(difference < LARGEST_DIFFERENCE, "page {page}: {difference}");
    }
    let magnified = result.page_size(last).unwrap();
    assert!((magnified.width - 595.28).abs() < 0.01, "{magnified:?}");
}

#[test]
fn turned_views_are_printed_as_they_are_shown() {
    let document = annotated().document();
    let shown = pictures_of(&document);
    let turned_right = |picture: &Picture, times: u8| {
        (0..times).fold(
            Picture {
                width: picture.width,
                height: picture.height,
                bgra: picture.bgra.clone(),
            },
            |picture, _| picture.turned_right(),
        )
    };
    for quarter_turns in 0..4 {
        let composition = Composition {
            quarter_turns,
            ..whole(&document)
        };
        let printed = pictures_of(&composed(&document, &composition));
        for (shown, printed) in shown.iter().zip(&printed) {
            let difference = turned_right(shown, quarter_turns).difference_to(printed);
            assert!(
                difference < LARGEST_DIFFERENCE,
                "{quarter_turns}: {difference}"
            );
        }
    }
}

#[test]
fn a_single_page_looks_like_the_same_page_in_the_whole() {
    let job = Job {
        quarter_turns: 1,
        ..Job::new(annotated().document(), "Alone")
    };
    let whole = pictures_of(&composed(&job.document, &Composition::whole(&job)));
    for (page, shown) in whole.iter().enumerate() {
        let alone = pictures_of(&job.page_alone(page).unwrap());
        assert!(shown.difference_to(&alone[0]) < LARGEST_DIFFERENCE);
    }
}

#[test]
fn a_preview_shows_the_page_where_it_is_printed() {
    let document = shapes_and_turns().document();
    let mut settings = crate::Settings {
        pages: crate::Pages::All,
        copies: 1,
        paper: Paper::a4().with_margins(Margins {
            left: 10.0,
            top: 20.0,
            right: 10.0,
            bottom: 30.0,
        }),
        orientation: Orientation::Automatic,
        scaling: Scaling::FitToPaper,
        double_sided: false,
        grayscale: false,
    };
    for quarter_turns in [0, 1] {
        let job = Job {
            quarter_turns,
            ..Job::new(document.clone(), "Preview")
        };
        for page in 0..document.page_count() {
            let size = job.page_size(page);
            for scaling in [Scaling::FitToPaper, Scaling::Percent(50.0)] {
                settings.scaling = scaling;
                let view = settings.view_of(&job, page);
                assert_eq!(view.width > view.height, size.is_landscape());
                let shape = view.page.width / view.page.height;
                assert!((shape - size.width / size.height).abs() < 1e-6);
                if scaling == Scaling::FitToPaper {
                    assert!(view.page.left > 0.0 && view.page.top > 0.0);
                    assert!(view.page.left + view.page.width < view.width);
                    assert!(view.page.top + view.page.height < view.height);
                } else {
                    let middle = view.page.left + view.page.width / 2.0;
                    assert!((middle - view.width / 2.0).abs() < 1e-6);
                    assert!((view.page.width - size.width / 2.0).abs() < 1e-6);
                }
            }
        }
    }
}

#[test]
fn unusual_structures_look_the_same() {
    let document = unusual_structure().document();
    let result = composed(&document, &whole(&document));
    let (before, after) = (pictures_of(&document), pictures_of(&result));
    for (before, after) in before.iter().zip(&after) {
        assert!(before.difference_to(after) < LARGEST_DIFFERENCE);
    }
    let first = &after[0];
    assert_eq!(first.color_at(350.0, 390.0), [0, 153, 0]);
    assert_eq!(first.color_at(470.0, 390.0), [255, 255, 255]);
    assert_eq!(first.color_at(320.0, 620.0), [255, 255, 255]);
    assert_eq!(first.color_at(380.0, 620.0), [0, 0, 255]);
    assert_eq!(first.color_at(320.0, 720.0), [255, 255, 255]);
    assert_eq!(first.color_at(70.0, 432.0), [230, 128, 0]);
    assert!(!result.pdf().xref().has_optional_content_groups());
    let dark = (0..60).any(|x| first.color_at(60.0 + f64::from(x), 115.0)[0] < 100);
    assert!(dark, "the text with the font of the page is missing");
}

#[test]
fn annotations_become_part_of_the_page() {
    let document = annotated().document();
    let result = composed(&document, &whole(&document));
    assert!(
        result
            .pdf()
            .pages()
            .iter()
            .all(|page| !page.raw().contains_key("Annots"))
    );
    let after = pictures_of(&result);
    let page = &after[0];
    let at = |x: f64, y: f64| page.color_at(x, 841.0 - y);
    assert_eq!(at(240.0, 725.0), [255, 255, 0]);
    assert_eq!(at(350.0, 620.0), [0, 128, 255]);
    assert_eq!(at(325.0, 425.0), [230, 77, 153]);
    assert_eq!(at(325.0, 525.0), [255, 255, 255]);
    assert_eq!(at(425.0, 525.0), [255, 255, 255]);
    assert_eq!(at(475.0, 725.0), [255, 255, 255]);
    let word = (55..90).any(|x| at(f64::from(x), 612.0)[0] < 100);
    assert!(word, "the value of the form field is missing");
    let turned = page.turned_right();
    assert!(turned.difference_to(&after[1]) < LARGEST_DIFFERENCE);
}

#[test]
fn annotations_can_be_left_out_but_form_values_stay() {
    let document = annotated().document();
    let composition = Composition {
        annotations: false,
        ..whole(&document)
    };
    let page = &pictures_of(&composed(&document, &composition))[0];
    assert_eq!(page.color_at(240.0, 116.0), [255, 255, 255]);
    assert_eq!(page.color_at(350.0, 221.0), [255, 255, 255]);
    let word = (55..90).any(|x| page.color_at(f64::from(x), 229.0)[0] < 100);
    assert!(word, "the value of the form field is missing");
}

#[test]
fn chosen_pages_keep_their_order_and_share_their_content() {
    let document = shapes_and_turns().document();
    let once = Composition {
        pages: vec![8],
        ..whole(&document)
    };
    let often = Composition {
        pages: vec![8; 300],
        ..whole(&document)
    };
    let size = |composition: &Composition| {
        let control = Control::default();
        composition
            .write(&document, Vec::new(), &control)
            .unwrap()
            .len()
    };
    assert!(size(&often) < size(&once) + 300 * 450);
    let mixed = Composition {
        pages: vec![9, 0, 9],
        ..whole(&document)
    };
    let widths: Vec<_> = composed(&document, &mixed)
        .pdf()
        .pages()
        .iter()
        .map(|page| page.render_dimensions().0.round())
        .collect();
    assert_eq!(widths, [1200.0, 595.0, 1200.0]);
}

#[test]
fn sheets_have_exactly_the_size_of_the_paper() {
    let document = shapes_and_turns().document();
    for scaling in [Scaling::FitToPaper, Scaling::Percent(100.0)] {
        let margins = Margins {
            left: 5.0,
            top: 5.0,
            right: 5.0,
            bottom: 5.0,
        };
        let paper = Paper::a4().with_margins(margins);
        let composition = Composition {
            layout: Layout::on_paper(&paper, Orientation::Automatic, scaling),
            ..whole(&document)
        };
        let result = composed(&document, &composition);
        for page in 0..result.page_count() {
            let size = result.page_size(page).unwrap();
            assert!((size.width - 595.276).abs() < 0.01, "{size:?}");
            assert!((size.height - 841.89).abs() < 0.01, "{size:?}");
        }
    }
}

#[test]
fn several_pages_share_a_sheet() {
    let document = shapes_and_turns().document();
    let composition = Composition {
        layout: Layout {
            sheet: Some(Sheet::from(&Paper::a4())),
            orientation: Orientation::Automatic,
            fit: Fit::WithinMargins,
            factor: 1.0,
            delivery: Delivery::AsRead,
            grid: Grid {
                pages: PagesPerSheet::Four,
                order: GridOrder::from_name("lrtb"),
            },
        },
        ..whole(&document)
    };
    assert_eq!(composed(&document, &composition).page_count(), 3);
}

#[test]
fn damaged_files_are_composed_without_harm() {
    let samples = [shapes_and_turns(), annotated(), unusual_structure()];
    let rounds = std::env::var("RECTO_DAMAGE_ROUNDS")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(300);
    let mut random = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move |limit: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % limit as u64) as usize
    };
    let samples = samples.map(Sample::bytes);
    let mut opened = 0;
    for round in 0..rounds {
        let mut bytes = samples[round % samples.len()].clone();
        for _ in 0..=next(6) {
            let position = next(bytes.len());
            match next(3) {
                0 => bytes[position] = next(256) as u8,
                1 => {
                    bytes.remove(position);
                }
                _ => {
                    let end = (position + next(60)).min(bytes.len());
                    let part = bytes[position..end].to_vec();
                    let target = next(bytes.len());
                    bytes.splice(target..target, part);
                }
            }
        }
        if let Ok(document) = Document::from_bytes(bytes, None) {
            opened += 1;
            let output = whole(&document)
                .write(&document, Vec::new(), &Control::default())
                .unwrap();
            let result = Document::from_bytes(output, None).unwrap();
            assert_eq!(result.page_count(), document.page_count());
        }
    }
    assert!(opened > rounds / 2);
}

#[test]
fn circles_and_deep_nesting_end() {
    let mut sample = Sample::new();
    let circle = sample.add("[4 0 R 3 0 R 2 0 R 1 0 R]");
    assert_eq!(circle, 3);
    sample.add("<< /Self 4 0 R /Other 3 0 R >>");
    let deep = sample.add(format!("{}{}", "[".repeat(5000), "]".repeat(5000)));
    let content = sample.add_stream("", b"0 0 10 10 re f");
    sample.add_page(&format!(
        "/MediaBox [0 0 100 100] /Contents {content} 0 R \
         /Resources << /Properties << /A 3 0 R /B 4 0 R /C {deep} 0 R >> >>"
    ));
    let document = sample.document();
    assert_eq!(composed(&document, &whole(&document)).page_count(), 1);
}

#[test]
fn unpacking_a_bomb_stops_at_the_limit() {
    let bomb = compress(&vec![b' '; 300 * 1024 * 1024]);
    let mut sample = Sample::new();
    let content = sample.add_stream("/Filter /FlateDecode", &bomb);
    let drawn = sample.add_stream("", b"1 0 0 rg 0 0 100 100 re f");
    sample.add_page(&format!(
        "/MediaBox [0 0 100 100] /Contents [{content} 0 R {drawn} 0 R]"
    ));
    let document = sample.document();
    let output = whole(&document)
        .write(&document, Vec::new(), &Control::default())
        .unwrap();
    assert!(output.len() < 100_000, "{}", output.len());
    let page = &pictures_of(&Document::from_bytes(output, None).unwrap())[0];
    assert_eq!(page.color_at(50.0, 50.0), [255, 0, 0]);
}

fn compress(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

#[test]
fn files_named_by_a_stream_are_never_read() {
    let mut sample = Sample::new();
    let content = sample.add_stream("/F (/etc/passwd) /FFilter /FlateDecode", b"0 0 9 9 re f");
    sample.add_page(&format!("/MediaBox [0 0 100 100] /Contents {content} 0 R"));
    let document = sample.document();
    let output = whole(&document)
        .write(&document, Vec::new(), &Control::default())
        .unwrap();
    assert!(!output.windows(6).any(|part| part == b"passwd"));
}

#[test]
fn composing_reports_progress_and_can_be_cancelled() {
    let document = shapes_and_turns().document();
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    let control = Control::new(move |progress| {
        assert_eq!(progress.count, 12);
        assert_eq!(counter.fetch_add(1, Ordering::Relaxed) + 1, progress.number);
    });
    whole(&document)
        .write(&document, Vec::new(), &control)
        .unwrap();
    assert_eq!(seen.load(Ordering::Relaxed), 12);
    control.cancel();
    let stopped = whole(&document).write(&document, Vec::new(), &control);
    assert!(matches!(stopped, Err(ComposeError::Cancelled(_))));
}

struct Counter(usize);

impl Write for Counter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_full_disk_is_reported() {
    struct Full;
    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::StorageFull.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let document = shapes_and_turns().document();
    let stopped = whole(&document).write(&document, Full, &Control::default());
    assert!(matches!(stopped, Err(ComposeError::Output(_))));
}

#[test]
#[ignore = "needs RECTO_DOCUMENTS"]
fn timings() {
    let password = std::env::var("RECTO_PASSWORD").ok();
    for path in std::env::var("RECTO_DOCUMENTS").unwrap().split(':') {
        let path = std::path::Path::new(path);
        let document = match Document::open(path, password.as_deref()) {
            Ok(document) => document,
            Err(error) => {
                println!("{}: {error}", path.display());
                continue;
            }
        };
        let start = std::time::Instant::now();
        let written = whole(&document)
            .write(&document, Counter(0), &Control::default())
            .unwrap();
        let elapsed = start.elapsed();
        println!(
            "{}: {} pages, {} bytes in {elapsed:?}",
            path.display(),
            document.page_count(),
            written.0,
        );
        let bytes = whole(&document)
            .write(&document, Vec::new(), &Control::default())
            .unwrap();
        keep_named(&path.file_stem().unwrap().to_string_lossy(), &bytes);
    }
}
