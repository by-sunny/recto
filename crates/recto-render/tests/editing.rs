#[path = "../src/sample.rs"]
#[allow(dead_code)]
mod sample;
#[path = "support/stage.rs"]
#[allow(dead_code)]
mod stage;

use recto_render::recto_document::{Document, PageRect};
use recto_render::{PageArea, PagePictures, PageState, Pixels, Settings, Update, View};
use sample::Sample;
use stage::{Picture, Stage, use_helper};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(30);
const PAGES: usize = 4;
const SCALE: f32 = 3.0;

struct File {
    bytes: Vec<u8>,
    contents: Vec<usize>,
}

impl File {
    fn new() -> Self {
        let mut sample = Sample::new();
        let contents = (0..PAGES)
            .map(|_| sample.add_page(400, 400, "", &filled_with(0)))
            .collect();
        Self {
            contents,
            bytes: sample.bytes(),
        }
    }

    fn edited(&self, page: usize, level: u8) -> Self {
        Self {
            bytes: with_new_content(&self.bytes, self.contents[page], &filled_with(level)),
            contents: self.contents.clone(),
        }
    }

    fn document(&self) -> Document {
        Document::from_bytes(self.bytes.clone(), None).expect("the edited sample is valid")
    }
}

fn with_new_content(file: &[u8], object: usize, content: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(file);
    let former_table = text
        .rsplit("startxref\n")
        .next()
        .and_then(|rest| rest.lines().next())
        .expect("the sample ends with its table");
    let mut revised = file.to_vec();
    let start = revised.len() + 1;
    let update = format!(
        "\n{object} 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
        content.len()
    );
    revised.extend_from_slice(update.as_bytes());
    let table = revised.len();
    let closing = format!(
        "xref\n{object} 1\n{start:010} 00000 n \ntrailer << /Size 9999 /Root 1 0 R \
         /Prev {former_table} >>\nstartxref\n{table}\n%%EOF"
    );
    revised.extend_from_slice(closing.as_bytes());
    revised
}

fn filled_with(level: u8) -> String {
    format!("{} g 0 0 400 400 re f", f32::from(level) / 255.0)
}

fn center_level(pixels: &Pixels) -> u8 {
    let center = pixels.height / 2 * pixels.width + pixels.width / 2;
    pixels.bgra[center as usize * 4]
}

fn levels(shown: &PagePictures<Picture>) -> HashSet<u8> {
    shown
        .placements
        .iter()
        .map(|placement| center_level(&placement.image))
        .collect()
}

fn pointers(shown: &PagePictures<Picture>) -> Vec<*const Pixels> {
    shown
        .placements
        .iter()
        .map(|placement| Arc::as_ptr(&placement.image))
        .collect()
}

fn opened(file: &File) -> (Stage, Vec<PageArea>) {
    use_helper();
    let stage = Stage::open(file.document(), Settings::default());
    let areas: Vec<_> = (0..PAGES).map(|page| stage.whole(page, SCALE)).collect();
    let mut view = View {
        visible: areas.clone(),
        ..View::default()
    };
    view.glass.behind = areas.clone();
    stage.renderer.show(view);
    for area in &areas {
        stage.wait_for_page(*area, PATIENCE);
        stage.wait_until(PATIENCE, "thumbnail and glass", |stage| {
            stage.renderer.thumbnail(area.page).is_some()
                && stage.renderer.blurred(*area).state == PageState::Complete
        });
    }
    assert!(stage.renderer.pictures(areas[0]).placements.len() > 4);
    while stage
        .updates
        .recv_timeout(Duration::from_millis(50))
        .is_ok()
    {}
    (stage, areas)
}

#[test]
fn only_the_named_page_is_drawn_again_and_it_never_flashes() {
    let file = File::new();
    let (stage, areas) = opened(&file);
    let before: Vec<_> = areas
        .iter()
        .map(|area| {
            (
                pointers(&stage.renderer.pictures(*area)),
                pointers(&stage.renderer.blurred(*area)),
            )
        })
        .collect();

    stage
        .renderer
        .replace_document(file.edited(1, 200).document(), &[1]);
    let count = before[1].0.len();
    loop {
        let shown = stage.renderer.pictures(areas[1]);
        assert_eq!(shown.placements.len(), count);
        let levels = levels(&shown);
        match shown.state {
            PageState::Drawing => assert_eq!(levels, HashSet::from([0])),
            PageState::Complete => {
                assert_eq!(levels, HashSet::from([200]));
                break;
            }
            PageState::Failed(failure) => panic!("{failure}"),
        }
    }
    stage.wait_until(PATIENCE, "new glass", |stage| {
        stage.renderer.blurred(areas[1]).state == PageState::Complete
    });
    for page in [0, 2, 3] {
        let area = areas[page];
        assert_eq!(pointers(&stage.renderer.pictures(area)), before[page].0);
        assert_eq!(pointers(&stage.renderer.blurred(area)), before[page].1);
    }
    std::thread::sleep(Duration::from_millis(100));
    for update in stage.updates.try_iter() {
        assert!(
            matches!(
                update,
                Update::Picture { page: 1 }
                    | Update::Thumbnail { page: 1 }
                    | Update::Glass { page: 1 }
            ),
            "{update:?}"
        );
    }
    let thumbnail = stage.renderer.thumbnail(1).expect("there is a thumbnail");
    assert_eq!(center_level(&thumbnail), 200);
}

#[test]
fn a_substitute_can_be_taken_back_at_once() {
    let file = File::new();
    let (stage, areas) = opened(&file);
    let before = pointers(&stage.renderer.pictures(areas[2]));
    stage
        .renderer
        .substitute_page(2, Some(file.edited(2, 90).document()));
    let shown = stage.wait_for_page(areas[2], PATIENCE);
    assert_eq!(levels(&shown), HashSet::from([90]));
    stage.renderer.substitute_page(2, None);
    let shown = stage.renderer.pictures(areas[2]);
    assert_eq!(shown.state, PageState::Complete);
    assert_eq!(pointers(&shown), before);
}

#[test]
fn a_finished_edit_ends_the_substitute() {
    let file = File::new();
    let (stage, areas) = opened(&file);
    stage
        .renderer
        .substitute_page(0, Some(file.edited(0, 90).document()));
    stage.wait_for_page(areas[0], PATIENCE);
    stage
        .renderer
        .replace_document(file.edited(0, 170).document(), &[0]);
    let shown = stage.wait_for_page(areas[0], PATIENCE);
    assert_eq!(levels(&shown), HashSet::from([170]));
}

#[test]
fn many_edits_in_a_row_end_with_the_newest() {
    let mut file = File::new();
    let (stage, areas) = opened(&file);
    for level in 1..=60 {
        file = file.edited(3, level);
        stage.renderer.replace_document(file.document(), &[3]);
        assert!(!stage.renderer.pictures(areas[3]).placements.is_empty());
    }
    let shown = stage.wait_for_page(areas[3], PATIENCE);
    assert_eq!(levels(&shown), HashSet::from([60]));
}

#[test]
fn printing_after_an_edit_prints_the_edited_page() {
    let file = File::new();
    let (stage, _) = opened(&file);
    let before = stage.renderer.print(1, 72.0).expect("the page exists");
    stage
        .renderer
        .replace_document(file.edited(1, 120).document(), &[1]);
    let after = stage.renderer.print(1, 72.0).expect("the page exists");
    for (printed, level) in [(after, 120), (before, 0)] {
        for band in printed {
            assert_eq!(
                center_level(&band.expect("the band is printed").pixels),
                level
            );
        }
    }
}

#[test]
fn a_different_file_may_have_other_pages() {
    let (stage, _) = opened(&File::new());
    let mut sample = Sample::new();
    for _ in 0..7 {
        sample.add_page(200, 300, "", &filled_with(33));
    }
    stage
        .renderer
        .replace_document(sample.document(), &(0..7).collect::<Vec<_>>());
    assert_eq!(stage.renderer.document().page_count(), 7);
    let area = PageArea {
        area: PageRect {
            left: 0.0,
            top: 0.0,
            right: 200.0,
            bottom: 300.0,
        },
        page: 6,
        scale: 2.0,
    };
    stage.renderer.show(View {
        visible: vec![area],
        ..View::default()
    });
    let shown = stage.wait_for_page(area, PATIENCE);
    assert_eq!(levels(&shown), HashSet::from([33]));
}

#[test]
fn restless_use_always_ends_with_the_right_picture() {
    let mut file = File::new();
    let (stage, _) = opened(&file);
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut roll = |sides: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % sides
    };
    let mut levels_now = [0_u8; PAGES];
    for round in 0..600 {
        let page = roll(PAGES as u64) as usize;
        match roll(12) {
            0 => {
                let level = 10 + roll(240) as u8;
                file = file.edited(page, level);
                levels_now[page] = level;
                stage.renderer.replace_document(file.document(), &[page]);
            }
            1 => stage
                .renderer
                .substitute_page(page, Some(file.edited(page, 5).document())),
            2 => stage.renderer.substitute_page(page, None),
            3 => stage
                .renderer
                .set_memory_budget((1 + roll(64) as usize) << 20),
            4 => stage.renderer.show(View::default()),
            5 => drop(
                stage
                    .renderer
                    .print(page, 90.0)
                    .into_iter()
                    .flatten()
                    .next(),
            ),
            _ => {
                let scale = [0.5, 1.0, 2.0, 3.0, 5.0][roll(5) as usize];
                stage.show(&[page, (page + 1) % PAGES], scale);
            }
        }
        stage.renderer.take_evicted();
        if roll(4) == 0 {
            std::thread::sleep(Duration::from_micros(roll(4000)));
        }
        if round % 50 == 49 {
            for page in 0..PAGES {
                stage.renderer.substitute_page(page, None);
            }
            for (page, level) in levels_now.iter().enumerate() {
                let area = stage.show(&[page], 2.0)[0];
                let shown = stage.wait_for_page(area, PATIENCE);
                assert_eq!(shown.state, PageState::Complete);
                assert_eq!(levels(&shown), HashSet::from([*level]), "round {round}");
            }
        }
    }
}
