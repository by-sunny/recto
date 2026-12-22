use recto_render::recto_document::{Document, PageRect};
use recto_render::{
    Glass, PageArea, PagePictures, PageState, Pixels, ReadingColors, Renderer, Rgb, Settings, View,
};
use std::error::Error;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const CANVAS: Rgb = Rgb::new(90, 110, 140);
const BLUR_PIXELS: f32 = 25.0;
const GLASS_MARGIN: u32 = 60;

type Picture = Arc<Pixels>;

struct Canvas {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

impl Canvas {
    fn new(width: u32, height: u32, color: Rgb) -> Self {
        let pixels = width as usize * height as usize;
        Self {
            width,
            height,
            rgb: [color.red, color.green, color.blue].repeat(pixels),
        }
    }

    fn paint(&mut self, picture: &Pixels, left: i64, top: i64, enlargement: i64) {
        for y in 0..i64::from(picture.height) * enlargement {
            for x in 0..i64::from(picture.width) * enlargement {
                let (to_x, to_y) = (left + x, top + y);
                if !(0..i64::from(self.width)).contains(&to_x)
                    || !(0..i64::from(self.height)).contains(&to_y)
                {
                    continue;
                }
                let from =
                    (y / enlargement * i64::from(picture.width) + x / enlargement) as usize * 4;
                let to = (to_y * i64::from(self.width) + to_x) as usize * 3;
                let [blue, green, red] = [
                    picture.bgra[from],
                    picture.bgra[from + 1],
                    picture.bgra[from + 2],
                ];
                self.rgb[to..to + 3].copy_from_slice(&[red, green, blue]);
            }
        }
    }

    fn save(&self, path: &str) -> Result<(), Box<dyn Error>> {
        let file = BufWriter::new(File::create(path)?);
        let mut encoder = png::Encoder::new(file, self.width, self.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header()?.write_image_data(&self.rgb)?;
        Ok(())
    }
}

fn wait(
    changes: &Receiver<()>,
    pictures: impl Fn() -> PagePictures<Picture>,
) -> Result<PagePictures<Picture>, Box<dyn Error>> {
    loop {
        let shown = pictures();
        match shown.state {
            PageState::Complete => return Ok(shown),
            PageState::Failed(failure) => return Err(failure.into()),
            PageState::Drawing => changes.recv_timeout(Duration::from_secs(60))?,
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    recto_render::initialize();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [path, page, scale, target, options @ ..] = arguments.as_slice() else {
        return Err("usage: draw <file> <page> <scale> <target.png> [dark|sepia] [glass]".into());
    };
    let wants = |option: &str| options.iter().any(|given| given == option);
    let document = Document::open(Path::new(path), None)?;
    let page = page.parse::<usize>()?.saturating_sub(1);
    let scale: f32 = scale.parse()?;
    let size = document.page_size(page).ok_or("no such page")?;
    let (changed, changes) = channel();
    let renderer = Renderer::start(document, Settings::default(), Arc::new, move |_| {
        let _ = changed.send(());
    });
    renderer.set_colors(if wants("dark") {
        Some(ReadingColors::DARK)
    } else if wants("sepia") {
        Some(ReadingColors::SEPIA)
    } else {
        None
    });
    let margin = if wants("glass") { GLASS_MARGIN } else { 0 };
    let outside = margin as f32 / scale;
    let wanted = PageArea {
        page,
        area: PageRect {
            left: -outside,
            top: -outside,
            right: size.width + outside,
            bottom: size.height + outside,
        },
        scale,
    };
    let mut view = View {
        visible: vec![wanted],
        ..View::default()
    };
    if wants("glass") {
        view.glass = Glass {
            behind: vec![wanted],
            canvas: CANVAS,
            blur_pixels: BLUR_PIXELS,
            ..Glass::default()
        };
    }
    renderer.show(view);
    let (shown, enlargement) = if wants("glass") {
        (wait(&changes, || renderer.blurred(wanted))?, 2)
    } else {
        (wait(&changes, || renderer.pictures(wanted))?, 1)
    };
    let mut canvas = Canvas::new(
        (size.width * scale).round() as u32 + 2 * margin,
        (size.height * scale).round() as u32 + 2 * margin,
        CANVAS,
    );
    for placement in &shown.placements {
        let across = (size.width * scale).round() / size.width;
        let down = (size.height * scale).round() / size.height;
        canvas.paint(
            &placement.image,
            (placement.area.left * across).round() as i64 + i64::from(margin),
            (placement.area.top * down).round() as i64 + i64::from(margin),
            enlargement,
        );
    }
    canvas.save(target)?;
    println!(
        "{}x{} from {} pictures",
        canvas.width,
        canvas.height,
        shown.placements.len()
    );
    Ok(())
}
