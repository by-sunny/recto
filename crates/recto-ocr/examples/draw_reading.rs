use recto_document::Document;
use recto_ocr::{Models, Picture, Recognizer, Request};
use recto_render::{Renderer, Settings};
use recto_text::{LineBreaks, TextLayers, TextQuad};
use std::error::Error;
use std::fs::File;
use std::path::Path;
use std::time::Instant;

const DOTS_PER_INCH: f32 = 170.0;
const SCALE: f32 = DOTS_PER_INCH / 72.0;
const REAL_TEXT: [u8; 3] = [20, 60, 220];
const RECOGNIZED_TEXT: [u8; 3] = [0, 150, 60];

struct Canvas {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

impl Canvas {
    fn draw(&mut self, quad: &TextQuad, color: [u8; 3]) {
        let corners = quad
            .corners()
            .map(|corner| (corner.x * SCALE, corner.y * SCALE));
        for (index, from) in corners.iter().enumerate() {
            let to = corners[(index + 1) % 4];
            let steps = ((to.0 - from.0).hypot(to.1 - from.1) * 2.0).ceil().max(1.0);
            for step in 0..=steps as usize {
                let share = step as f32 / steps;
                let x = from.0 + share * (to.0 - from.0);
                let y = from.1 + share * (to.1 - from.1);
                self.dot(x as i64, y as i64, color);
            }
        }
    }

    fn dot(&mut self, x: i64, y: i64, color: [u8; 3]) {
        let is_inside = x >= 0 && y >= 0 && x < self.width.into() && y < self.height.into();
        if is_inside {
            let at = (y as usize * self.width as usize + x as usize) * 3;
            self.rgb[at..at + 3].copy_from_slice(&color);
        }
    }

    fn save(&self, path: &str) -> Result<(), Box<dyn Error>> {
        let mut encoder = png::Encoder::new(File::create(path)?, self.width, self.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header()?.write_image_data(&self.rgb)?;
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    recto_render::initialize();
    let mut arguments = std::env::args().skip(1);
    let usage = "usage: draw_reading MODELS FILE PAGE OUT.png";
    let models = Models::in_folder(Path::new(&arguments.next().ok_or(usage)?))?;
    let document = Document::open(Path::new(&arguments.next().ok_or(usage)?), None)?;
    let page = arguments
        .next()
        .ok_or(usage)?
        .parse::<usize>()?
        .saturating_sub(1);
    let target = arguments.next().ok_or(usage)?;

    let layers = TextLayers::new(document.clone());
    let renderer: Renderer<()> = Renderer::start(document, Settings::default(), |_| (), |_| ());
    let drawn = renderer.print(page, DOTS_PER_INCH).ok_or("no such page")?;
    let mut canvas = Canvas {
        width: drawn.width(),
        height: drawn.height(),
        rgb: Vec::new(),
    };
    for band in drawn {
        let pixels = band.map_err(|_| "the page cannot be drawn")?.pixels.bgra;
        for pixel in pixels.as_chunks::<4>().0 {
            canvas.rgb.extend([pixel[2], pixel[1], pixel[0]]);
        }
    }
    let picture = Picture::from_rgb(canvas.width, canvas.height, canvas.rgb.clone())
        .ok_or("the page has no size")?;

    let before = layers.get(page).ok_or("no such page")?;
    let areas = before
        .unread()
        .map_or(Vec::new(), |unread| unread.areas.clone());
    let recognizer = Recognizer::new(models, 4)?;
    let started = Instant::now();
    let request = Request {
        unread: &areas,
        ..Request::whole_page(SCALE)
    };
    let lines = recognizer.read(&picture, &request)?;
    println!(
        "{} letters of real text, {} unread areas, {} lines read in {:.0} ms",
        before.len(),
        areas.len(),
        lines.len(),
        started.elapsed().as_secs_f64() * 1e3
    );
    layers.add_recognized(page, &lines);
    let layer = layers.get(page).ok_or("no such page")?;
    println!("{}", layer.text_in(0..layer.len(), LineBreaks::KeepLines));

    let mut next = 0;
    while next < layer.len() {
        let word = layer.word_around(next);
        let word = next..word.end.max(next + 1);
        next = word.end;
        let is_blank = layer
            .text_in(word.clone(), LineBreaks::KeepLines)
            .trim()
            .is_empty();
        if is_blank {
            continue;
        }
        let color = if layer.is_recognized(word.clone()) {
            RECOGNIZED_TEXT
        } else {
            REAL_TEXT
        };
        for quad in layer.tight_areas(word) {
            canvas.draw(&quad, color);
        }
    }
    canvas.save(&target)
}
