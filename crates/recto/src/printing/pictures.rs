use crate::session::{Picture, into_picture};
use recto_print::Job;
use recto_render::{Pixels, Renderer, Settings};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

const POINTS_PER_INCH: f32 = 72.0;
const MEMORY: usize = 16 * 1024 * 1024;
const MOST_KEPT: usize = 14;

pub struct Pictures {
    orders: Sender<usize>,
    asked: HashSet<usize>,
    ready: HashMap<usize, Preview>,
    recent: Vec<usize>,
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

    fn work(mut self, orders: &Receiver<usize>, deliver: impl Fn(usize, Preview)) {
        let mut waiting = Vec::new();
        loop {
            if waiting.is_empty() {
                match orders.recv() {
                    Ok(page) => waiting.push(page),
                    Err(_) => return,
                }
            }
            waiting.extend(orders.try_iter());
            if let Some(page) = waiting.pop()
                && let Some(picture) = self.draw(page)
            {
                deliver(page, picture);
            }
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
        deliver: impl Fn(usize, Preview) + Send + 'static,
    ) -> Self {
        let (orders, inbox) = channel();
        let drawer = Drawer {
            job,
            longest_edge,
            renderer: None,
        };
        let _ = thread::Builder::new()
            .name("recto-preview".into())
            .spawn(move || drawer.work(&inbox, deliver));
        Self {
            orders,
            asked: HashSet::new(),
            ready: HashMap::new(),
            recent: Vec::new(),
        }
    }

    pub fn ask_for(&mut self, pages: &[usize]) {
        for page in pages.iter().rev() {
            self.recent.retain(|known| known != page);
            self.recent.push(*page);
            if self.asked.insert(*page) {
                let _ = self.orders.send(*page);
            }
        }
    }

    pub fn receive(&mut self, page: usize, preview: Preview) -> Vec<Picture> {
        let mut unneeded: Vec<_> = self.ready.insert(page, preview).into_iter().collect();
        while self.ready.len() > MOST_KEPT && self.recent.len() > MOST_KEPT {
            let oldest = self.recent.remove(0);
            self.asked.remove(&oldest);
            unneeded.extend(self.ready.remove(&oldest));
        }
        unneeded.into_iter().flat_map(Preview::into_both).collect()
    }

    pub fn of_page(&self, page: usize) -> Option<&Preview> {
        self.ready.get(&page)
    }

    pub fn pages(&self) -> impl Iterator<Item = usize> {
        self.ready.keys().copied()
    }

    pub fn into_all(self) -> impl Iterator<Item = Picture> {
        self.ready.into_values().flat_map(Preview::into_both)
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
}
