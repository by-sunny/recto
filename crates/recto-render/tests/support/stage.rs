use recto_render::recto_document::{Document, PageRect};
use recto_render::{PageArea, PagePictures, PageState, Pixels, Renderer, Settings, Update, View};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

pub type Picture = Arc<Pixels>;

pub struct Stage {
    pub renderer: Renderer<Picture>,
    pub updates: Receiver<Update>,
    pub document: Document,
}

pub fn use_helper() {
    recto_render::initialize_with(Path::new(env!("CARGO_BIN_EXE_recto-render-test-helper")));
}

impl Stage {
    pub fn open(document: Document, settings: Settings) -> Self {
        let (sender, updates) = channel();
        let renderer = Renderer::start(document.clone(), settings, Arc::new, move |update| {
            let _ = sender.send(update);
        });
        Self {
            renderer,
            updates,
            document,
        }
    }

    pub fn whole(&self, page: usize, scale: f32) -> PageArea {
        let size = self.document.page_size(page).expect("the page exists");
        PageArea {
            page,
            area: PageRect {
                left: 0.0,
                top: 0.0,
                right: size.width,
                bottom: size.height,
            },
            scale,
        }
    }

    pub fn show(&self, pages: &[usize], scale: f32) -> Vec<PageArea> {
        let visible: Vec<_> = pages.iter().map(|page| self.whole(*page, scale)).collect();
        self.renderer.show(View {
            visible: visible.clone(),
            ..View::default()
        });
        visible
    }

    pub fn wait_for_page(&self, area: PageArea, limit: Duration) -> PagePictures<Picture> {
        let start = Instant::now();
        loop {
            let shown = self.renderer.pictures(area);
            if shown.state != PageState::Drawing {
                return shown;
            }
            assert!(
                start.elapsed() < limit,
                "page {} is still being drawn after {limit:?}",
                area.page
            );
            thread::sleep(Duration::from_millis(1));
        }
    }

    pub fn wait_until(&self, limit: Duration, what: &str, mut done: impl FnMut(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < limit, "waited too long: {what}");
            thread::sleep(Duration::from_millis(1));
        }
    }
}
