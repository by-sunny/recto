#[path = "../src/sample.rs"]
#[allow(dead_code)]
mod sample;
#[path = "support/stage.rs"]
#[allow(dead_code)]
mod stage;

use recto_render::recto_document::{Document, PageRect};
use recto_render::{
    Annotations, Glass, PageArea, PageState, Pixels, ReadingColors, Rgb, Settings, Update, View,
};
use sample::{Sample, colorful_photo, mixed_page};
use stage::{Stage, use_helper};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(30);
const WHITE: [u8; 4] = [255; 4];

fn numbered_pages(count: usize) -> Document {
    let mut sample = Sample::new();
    for number in 1..=count {
        sample.add_page(
            300,
            400,
            "",
            &format!("BT /F1 30 Tf 40 300 Td (Page {number}) Tj ET"),
        );
    }
    sample.document()
}

fn with_painters(painters: usize) -> Settings {
    Settings {
        painters,
        ..Settings::default()
    }
}

fn pixel(pixels: &Pixels, x: u32, y: u32) -> [u8; 4] {
    let at = (y * pixels.width + x) as usize * 4;
    [0, 1, 2, 3].map(|channel| pixels.bgra[at + channel])
}

#[test]
fn visible_pages_come_before_upcoming_ones_and_thumbnails() {
    use_helper();
    let stage = Stage::open(numbered_pages(12), with_painters(1));
    let view = View {
        visible: vec![stage.whole(6, 1.0)],
        upcoming: vec![stage.whole(7, 1.0), stage.whole(8, 1.0)],
        thumbnails: vec![1, 0],
        glass: Glass {
            behind: vec![stage.whole(6, 1.0)],
            ..Glass::default()
        },
        ..View::default()
    };
    stage.renderer.show(view);
    let order: Vec<Update> = (0..10)
        .map(|_| stage.updates.recv_timeout(PATIENCE).unwrap())
        .collect();
    assert_eq!(
        order,
        vec![
            Update::Thumbnail { page: 6 },
            Update::Picture { page: 6 },
            Update::Glass { page: 6 },
            Update::Thumbnail { page: 7 },
            Update::Thumbnail { page: 8 },
            Update::Picture { page: 7 },
            Update::Picture { page: 8 },
            Update::Thumbnail { page: 1 },
            Update::Thumbnail { page: 0 },
            Update::Thumbnail { page: 5 },
        ]
    );
}

#[test]
fn rushing_through_a_thousand_pages_leaves_no_backlog() {
    use_helper();
    let stage = Stage::open(numbered_pages(1000), with_painters(2));
    let start = Instant::now();
    for page in 0..999 {
        stage.show(&[page], 2.0);
    }
    let last = stage.show(&[999], 2.0)[0];
    let shown = stage.wait_for_page(last, PATIENCE);
    assert_eq!(shown.state, PageState::Complete);
    let waited = start.elapsed();
    let drawn: HashSet<usize> = stage
        .updates
        .try_iter()
        .filter_map(|update| match update {
            Update::Picture { page } => Some(page),
            _ => None,
        })
        .collect();
    assert!(
        drawn.len() < 300,
        "{} pages were drawn in {waited:?} although nobody looked at them",
        drawn.len()
    );
}

#[test]
fn memory_stays_within_the_budget_and_evicted_pictures_never_return() {
    use_helper();
    let budget = 8 * 1024 * 1024;
    let stage = Stage::open(
        numbered_pages(60),
        Settings {
            memory_budget: budget,
            ..Settings::default()
        },
    );
    let mut evicted = HashSet::new();
    let mut held = Vec::new();
    for page in (0..60).chain((0..60).rev()) {
        let area = stage.show(&[page], 2.0)[0];
        for image in stage.renderer.take_evicted() {
            evicted.insert(Arc::as_ptr(&image));
            held.push(image);
        }
        let shown = stage.wait_for_page(area, PATIENCE);
        for placement in shown.placements {
            assert!(!evicted.contains(&Arc::as_ptr(&placement.image)));
        }
        assert!(stage.renderer.memory_used() <= budget);
    }
    assert!(evicted.len() > 60, "{}", evicted.len());
}

#[test]
fn a_smaller_budget_takes_effect_at_once() {
    use_helper();
    let stage = Stage::open(numbered_pages(20), Settings::default());
    for area in stage.show(&(0..20).collect::<Vec<_>>(), 1.0) {
        stage.wait_for_page(area, PATIENCE);
    }
    stage.renderer.show(View::default());
    stage.renderer.set_memory_budget(0);
    stage.wait_until(PATIENCE, "an empty store", |stage| {
        stage.renderer.memory_used() == 0
    });
    assert!(stage.renderer.take_evicted().len() >= 20);
}

#[test]
fn zooming_shows_the_former_picture_until_the_new_one_is_ready() {
    use_helper();
    let stage = Stage::open(numbered_pages(1), Settings::default());
    let before = stage.show(&[0], 1.0)[0];
    let first = stage.wait_for_page(before, PATIENCE);
    assert!(first.placements.iter().all(|placement| placement.current));
    let after = PageArea {
        scale: 3.0,
        ..before
    };
    let meanwhile = stage.renderer.pictures(after);
    assert_eq!(meanwhile.state, PageState::Drawing);
    assert!(!meanwhile.placements.is_empty());
    assert!(
        meanwhile
            .placements
            .iter()
            .all(|placement| !placement.current)
    );
    stage.show(&[0], 3.0);
    let sharp = stage.wait_for_page(after, PATIENCE);
    let width: u32 = sharp
        .placements
        .iter()
        .filter(|placement| placement.area.top == 0.0)
        .map(|placement| placement.image.width)
        .sum();
    assert_eq!(width, 900);
}

#[test]
fn a_page_at_extreme_zoom_is_drawn_in_tiles() {
    use_helper();
    let stage = Stage::open(mixed_page(), Settings::default());
    let area = PageArea {
        page: 0,
        area: PageRect {
            left: 32.0,
            top: 60.0,
            right: 54.0,
            bottom: 73.0,
        },
        scale: 200.0,
    };
    stage.renderer.show(View {
        visible: vec![area],
        ..View::default()
    });
    let shown = stage.wait_for_page(area, PATIENCE);
    assert_eq!(shown.state, PageState::Complete);
    assert!(shown.placements.len() > 6);
    assert!(shown.placements.iter().any(|placement| {
        placement
            .image
            .bgra
            .as_chunks::<4>()
            .0
            .contains(&[0, 0, 0, 255])
    }));
}

#[test]
fn annotations_can_be_left_out_page_by_page() {
    use_helper();
    let mut sample = Sample::new();
    let look = sample.add_stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100]",
        b"1 0 0 rg 0 0 100 100 re f",
    );
    let note = sample.add(format!(
        "<< /Type /Annot /Subtype /Square /Rect [100 100 200 200] /AP << /N {look} 0 R >> >>"
    ));
    let bare = sample.add_stream("", b"");
    for _ in 0..2 {
        sample.add_page_with(&format!(
            "/MediaBox [0 0 300 300] /Contents {bare} 0 R /Annots [{note} 0 R]"
        ));
    }
    let stage = Stage::open(sample.document(), Settings::default());
    let center = |page: usize| {
        let area = stage.show(&[page], 1.0)[0];
        let shown = stage.wait_for_page(area, PATIENCE);
        pixel(&shown.placements[0].image, 150, 150)
    };
    let red = [0, 0, 255, 255];
    assert_eq!((center(0), center(1)), (red, red));
    stage
        .renderer
        .set_annotations(Annotations::HiddenOn(HashSet::from([1])));
    assert_eq!((center(0), center(1)), (red, WHITE));
    stage.renderer.set_annotations(Annotations::Hidden);
    assert_eq!((center(0), center(1)), (WHITE, WHITE));
}

#[test]
fn dark_colors_turn_the_paper_and_leave_photos_alone() {
    use_helper();
    let mut sample = Sample::new();
    let photo = sample.add_image(200, 150, &colorful_photo(200, 150));
    let mut scan = vec![250_u8; 200 * 150 * 3];
    for row in (20..130).step_by(12) {
        scan[(row * 200 + 30) * 3..(row * 200 + 170) * 3].fill(20);
    }
    let scan = sample.add_image(200, 150, &scan);
    sample.add_page(
        300,
        400,
        &format!("/XObject << /Photo {photo} 0 R /Scan {scan} 0 R >>"),
        "q 200 0 0 150 50 220 cm /Photo Do Q q 200 0 0 150 50 30 cm /Scan Do Q 0 0 20 20 re f",
    );
    let stage = Stage::open(sample.document(), Settings::default());
    let area = stage.show(&[0], 1.0)[0];
    let light = stage.wait_for_page(area, PATIENCE).placements[0]
        .image
        .clone();
    stage.renderer.set_colors(Some(ReadingColors::DARK));
    let dark = stage.wait_for_page(area, PATIENCE).placements[0]
        .image
        .clone();
    let ReadingColors { paper, ink } = ReadingColors::DARK;
    assert_eq!(
        pixel(&dark, 290, 200),
        [paper.blue, paper.green, paper.red, 255]
    );
    assert_eq!(pixel(&dark, 5, 395), [ink.blue, ink.green, ink.red, 255]);
    for (x, y) in [(60, 40), (150, 100), (240, 170)] {
        assert_eq!(pixel(&dark, x, y), pixel(&light, x, y));
    }
    assert!(pixel(&light, 55, 225)[0] > 240);
    assert!(pixel(&dark, 55, 225)[0] < 45);
}

#[test]
fn dark_pages_stay_dark() {
    use_helper();
    let mut sample = Sample::new();
    sample.add_page(
        300,
        400,
        "",
        "0.05 0.05 0.1 rg 0 0 300 400 re f 1 g BT /F1 30 Tf 40 300 Td (Slide) Tj ET",
    );
    let stage = Stage::open(sample.document(), Settings::default());
    stage.renderer.set_colors(Some(ReadingColors::DARK));
    let area = stage.show(&[0], 1.0)[0];
    let shown = stage.wait_for_page(area, PATIENCE);
    assert_eq!(pixel(&shown.placements[0].image, 5, 5), [26, 13, 13, 255]);
}

#[test]
fn blurred_copies_reach_over_the_page_edge() {
    use_helper();
    let stage = Stage::open(numbered_pages(1), Settings::default());
    let canvas = Rgb::new(40, 90, 140);
    let band = PageArea {
        page: 0,
        area: PageRect {
            left: 0.0,
            top: 0.0,
            right: 300.0,
            bottom: 40.0,
        },
        scale: 2.0,
    };
    stage.renderer.show(View {
        visible: vec![stage.whole(0, 2.0)],
        glass: Glass {
            behind: vec![band],
            canvas,
            blur_pixels: 20.0,
            ..Glass::default()
        },
        ..View::default()
    });
    stage.wait_until(PATIENCE, "a blurred copy", |stage| {
        stage.renderer.blurred(band).state == PageState::Complete
    });
    let blurred = stage.renderer.blurred(band);
    let covered = blurred
        .placements
        .iter()
        .map(|placement| placement.area)
        .reduce(|a, b| a.union(&b))
        .unwrap();
    assert!(covered.left <= -30.0 && covered.top <= -30.0 && covered.right >= 330.0);
    let first = &blurred.placements[0];
    let outside = pixel(&first.image, 0, 0);
    assert!(
        outside
            .iter()
            .zip([canvas.blue, canvas.green, canvas.red, 255])
            .all(|(found, expected)| found.abs_diff(expected) <= 1),
        "{outside:?}"
    );
    let points_per_pixel = first.area.width() / first.image.width as f32;
    assert_eq!(points_per_pixel, 1.0);
    let at_edge = ((0.0 - first.area.left) / points_per_pixel) as u32;
    let below = ((60.0 - first.area.top) / points_per_pixel) as u32;
    let half_way = pixel(&first.image, at_edge, below)[0];
    assert!((190..=206).contains(&half_way), "{half_way}");
}

#[test]
fn printed_bands_equal_the_page_on_screen() {
    use_helper();
    let stage = Stage::open(mixed_page(), Settings::default());
    stage.renderer.set_colors(Some(ReadingColors::DARK));
    let printed = stage.renderer.print(0, 144.0).unwrap();
    let (width, height) = (printed.width(), printed.height());
    assert_eq!((width, height), (1190, 1684));
    let mut rows = 0;
    let mut page = Vec::new();
    for band in printed {
        let band = band.unwrap();
        assert_eq!((band.top, band.pixels.width), (rows, width));
        rows += band.pixels.height;
        page.extend(band.pixels.bgra);
    }
    assert_eq!(rows, height);
    stage.renderer.set_colors(None);
    let area = stage.show(&[0], 2.0)[0];
    for placement in stage.wait_for_page(area, PATIENCE).placements {
        let left = (placement.area.left * 2.0).round() as usize;
        let top = (placement.area.top * 2.0).round() as usize;
        let tile = &placement.image;
        for (row, line) in tile.bgra.chunks_exact(tile.width as usize * 4).enumerate() {
            let start = ((top + row) * width as usize + left) * 4;
            let largest = line
                .iter()
                .zip(&page[start..start + line.len()])
                .map(|(a, b)| a.abs_diff(*b))
                .max();
            assert!(largest <= Some(4), "row {}: {largest:?}", top + row);
        }
    }
}

#[test]
fn very_fine_prints_arrive_in_parts() {
    use_helper();
    let stage = Stage::open(numbered_pages(1), Settings::default());
    let printed = stage.renderer.print(0, 1200.0).unwrap();
    let height = printed.height();
    assert_eq!((printed.width(), height), (5000, 6667));
    let rows: u32 = printed.map(|band| band.unwrap().pixels.height).sum();
    assert_eq!(rows, height);
}
