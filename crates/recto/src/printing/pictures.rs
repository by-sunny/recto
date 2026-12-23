use crate::session::{Picture, into_picture};
use recto_print::Job;
use recto_render::{Pixels, Renderer, Settings};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

const POINTS_PER_INCH: f32 = 72.0;
const MEMORY: usize = 16 * 1024 * 1024;
const MOST_KEPT: usize = 14;

#[derive(Default)]
struct Wanted {
    pages: Vec<usize>,
    drawing: Option<usize>,
    is_over: bool,
}

#[derive(Default)]
struct Orders {
    wanted: Mutex<Wanted>,
    changed: Condvar,
}

impl Orders {
    fn wanted(&self) -> MutexGuard<'_, Wanted> {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self) -> Option<usize> {
        let mut wanted = self.wanted();
        wanted.drawing = None;
        loop {
            if wanted.is_over {
                return None;
            }
            if !wanted.pages.is_empty() {
                wanted.drawing = Some(wanted.pages.remove(0));
                return wanted.drawing;
            }
            wanted = self
                .changed
                .wait(wanted)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

pub struct Pictures {
    orders: Arc<Orders>,
    ready: HashMap<usize, Preview>,
    failed: HashSet<usize>,
    recent: Vec<usize>,
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.orders.wanted().is_over = true;
        self.orders.changed.notify_one();
    }
}

#[derive(Clone)]
pub struct Preview {
    pub whole: Picture,
    pub half: Picture,
}

impl Preview {
    pub fn for_height(&self, height: f32) -> &Picture {
        let of_half = self.half.size(0).height.0 as f32;
        if height <= of_half * 1.15 {
            &self.half
        } else {
            &self.whole
        }
    }

    fn into_both(self) -> [Picture; 2] {
        [self.whole, self.half]
    }
}

struct Drawer {
    job: Job,
    longest_edge: f32,
    renderer: Option<Renderer<()>>,
}

impl Drawer {
    fn draw(&mut self, page: usize) -> Option<Preview> {
        let alone = self.job.page_alone(page)?;
        let size = alone.page_size(0)?;
        let resolution = POINTS_PER_INCH * self.longest_edge / size.width.max(size.height).max(1.0);
        let renderer = match &self.renderer {
            Some(renderer) => {
                renderer.replace_document(alone, &[0]);
                renderer
            }
            None => {
                let settings = Settings {
                    memory_budget: MEMORY,
                    painters: 1,
                    ..Settings::default()
                };
                let renderer = Renderer::start(alone, settings, |_| (), |_| {});
                self.renderer.insert(renderer)
            }
        };
        let printed = renderer.print(0, resolution)?;
        let (width, height) = (printed.width(), printed.height());
        let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
        for band in printed {
            bgra.extend_from_slice(&band.ok()?.pixels.bgra);
        }
        let whole = Pixels {
            width,
            height,
            bgra,
        };
        let half = into_picture(halved(&whole));
        Some(Preview {
            whole: into_picture(whole),
            half,
        })
    }

    fn work(mut self, orders: &Orders, deliver: impl Fn(usize, Option<Preview>)) {
        while let Some(page) = orders.next() {
            deliver(page, self.draw(page));
        }
    }
}

fn halved(pixels: &Pixels) -> Pixels {
    let (width, height) = (pixels.width.div_ceil(2), pixels.height.div_ceil(2));
    let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
    let across = |x: u32| x.min(pixels.width - 1) as usize;
    let down = |y: u32| y.min(pixels.height - 1) as usize;
    for y in 0..height {
        let rows = [down(y * 2), down(y * 2 + 1)];
        for x in 0..width {
            let columns = [across(x * 2), across(x * 2 + 1)];
            for channel in 0..4 {
                let sum: u32 = rows
                    .iter()
                    .flat_map(|row| columns.map(|column| row * pixels.width as usize + column))
                    .map(|pixel| u32::from(pixels.bgra[pixel * 4 + channel]))
                    .sum();
                bgra.push((sum / 4) as u8);
            }
        }
    }
    Pixels {
        width,
        height,
        bgra,
    }
}

impl Pictures {
    pub fn start(
        job: Job,
        longest_edge: f32,
        deliver: impl Fn(usize, Option<Preview>) + Send + 'static,
    ) -> Self {
        let orders = Arc::new(Orders::default());
        let drawer = Drawer {
            job,
            longest_edge,
            renderer: None,
        };
        let inbox = orders.clone();
        let _ = thread::Builder::new()
            .name("recto-preview".into())
            .spawn(move || drawer.work(&inbox, deliver));
        Self {
            orders,
            ready: HashMap::new(),
            failed: HashSet::new(),
            recent: Vec::new(),
        }
    }

    pub fn ask_for(&mut self, pages: &[usize]) {
        for page in pages.iter().rev() {
            self.recent.retain(|known| known != page);
            self.recent.push(*page);
        }
        let missing = |page: &usize| !self.ready.contains_key(page) && !self.failed.contains(page);
        let missing: Vec<_> = pages.iter().copied().filter(missing).collect();
        let mut wanted = self.orders.wanted();
        let drawing = wanted.drawing;
        wanted.pages = missing;
        wanted.pages.retain(|page| Some(*page) != drawing);
        if !wanted.pages.is_empty() {
            self.orders.changed.notify_one();
        }
    }

    pub fn receive(&mut self, page: usize, preview: Option<Preview>) -> Vec<Picture> {
        let Some(preview) = preview else {
            self.failed.insert(page);
            return Vec::new();
        };
        let mut unneeded: Vec<_> = self.ready.insert(page, preview).into_iter().collect();
        if !self.recent.contains(&page) {
            self.recent.insert(0, page);
        }
        while self.ready.len() > MOST_KEPT {
            let is_ready = |known: &usize| self.ready.contains_key(known);
            let Some(oldest) = self.recent.iter().position(is_ready) else {
                break;
            };
            unneeded.extend(self.ready.remove(&self.recent.remove(oldest)));
        }
        unneeded.into_iter().flat_map(Preview::into_both).collect()
    }

    pub fn of_page(&self, page: usize) -> Option<&Preview> {
        self.ready.get(&page)
    }

    pub fn pages(&self) -> impl Iterator<Item = usize> {
        self.ready.keys().copied()
    }

    pub fn take_all(&mut self) -> Vec<Picture> {
        self.ready
            .drain()
            .flat_map(|(_, preview)| preview.into_both())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_picture_is_the_average_of_its_pixels() {
        let row = |values: [u8; 3]| values.into_iter().flat_map(|value| [value; 4]);
        let pixels = Pixels {
            width: 3,
            height: 3,
            bgra: row([0, 100, 40])
                .chain(row([100, 200, 80]))
                .chain(row([8, 16, 255]))
                .collect(),
        };
        let half = halved(&pixels);
        assert_eq!((half.width, half.height), (2, 2));
        let first: Vec<u8> = half.bgra.iter().step_by(4).copied().collect();
        assert_eq!(first, [100, 60, 12, 255]);
    }

    fn preview() -> Preview {
        let pixels = || Pixels {
            width: 1,
            height: 1,
            bgra: vec![255; 4],
        };
        Preview {
            whole: into_picture(pixels()),
            half: into_picture(pixels()),
        }
    }

    fn unattended() -> Pictures {
        Pictures {
            orders: Arc::default(),
            ready: HashMap::new(),
            failed: HashSet::new(),
            recent: Vec::new(),
        }
    }

    #[test]
    fn only_the_newest_wishes_are_drawn() {
        let mut pictures = unattended();
        pictures.ask_for(&[4, 5, 3]);
        assert_eq!(pictures.orders.next(), Some(4));
        pictures.ask_for(&[4, 5, 3]);
        assert_eq!(pictures.orders.wanted().pages, [5, 3]);
        pictures.ask_for(&[90, 91, 89]);
        assert!(pictures.receive(4, Some(preview())).is_empty());
        assert_eq!(pictures.orders.next(), Some(90));
        assert!(pictures.receive(90, None).is_empty());
        pictures.ask_for(&[90, 91, 89]);
        assert_eq!(pictures.orders.next(), Some(91));
        let orders = pictures.orders.clone();
        drop(pictures);
        assert_eq!(orders.next(), None);
    }

    #[test]
    fn leafing_through_everything_keeps_only_a_few_pictures() {
        let mut pictures = unattended();
        let mut dropped = 0;
        for page in 0..200 {
            pictures.ask_for(&[page, page + 1]);
            dropped += pictures.receive(page / 2, Some(preview())).len();
            dropped += pictures.receive(page, Some(preview())).len();
            assert!(pictures.pages().count() <= MOST_KEPT);
        }
        assert!(dropped > 0);
        assert!(pictures.of_page(199).is_some());
    }
}
