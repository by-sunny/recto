use hayro::hayro_interpret::InterpreterSettings;
use hayro::kurbo::{Affine, Cap, Join, Stroke};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::color::{AlphaColor, Srgb};
use hayro::vello_cpu::peniko::{BlendMode, Compose, Mix};
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{PixmapSettings, RenderCache, RenderSettings, render, render_into};
use recto_edit::recto_document::Document;
use recto_edit::{Blend, Color, Drawing, Element};

pub struct Picture {
    pub width: usize,
    pub height: usize,
    pixels: Vec<u8>,
    scale: f32,
}

impl Picture {
    pub fn of(document: &Document, page: usize, scale: f32) -> Self {
        let rendered = render_page(document, page, scale);
        Self {
            width: usize::from(rendered.width()),
            height: usize::from(rendered.height()),
            pixels: rendered.data_as_u8_slice().to_vec(),
            scale,
        }
    }

    pub fn with_drawings(
        document: &Document,
        page: usize,
        scale: f32,
        drawings: &[Drawing],
    ) -> Self {
        let size = document.page_size(page).expect("the page exists");
        let mut context =
            RenderContext::new((size.width * scale) as u16, (size.height * scale) as u16);
        let geometry = document.geometry(page).expect("the page exists");
        let zoom = Affine::scale(scale.into());
        render_into(
            &document.pdf().pages()[page],
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &plain_settings(),
            &mut context,
            zoom * geometry.user_space_to_page(),
        );
        context.set_transform(zoom);
        for element in drawings.iter().flat_map(|drawing| &drawing.elements) {
            draw_element(&mut context, element);
        }
        context.flush();
        let mut pixmap = Pixmap::new(context.width(), context.height());
        context.render_with(
            &mut pixmap,
            &mut Resources::default(),
            RasterizerSettings {
                target_init: TargetInit::Clear(WHITE),
                ..Default::default()
            },
        );
        Self {
            width: usize::from(pixmap.width()),
            height: usize::from(pixmap.height()),
            pixels: pixmap.data_as_u8_slice().to_vec(),
            scale,
        }
    }

    pub fn count_differences(&self, other: &Self, tolerance: u8) -> usize {
        assert_eq!(self.pixels.len(), other.pixels.len());
        self.pixels
            .iter()
            .zip(&other.pixels)
            .filter(|(own, other)| own.abs_diff(**other) > tolerance)
            .count()
    }

    pub fn color_at(&self, x: f32, y: f32) -> [u8; 3] {
        let column = ((x * self.scale) as usize).min(self.width - 1);
        let row = ((y * self.scale) as usize).min(self.height - 1);
        let start = (row * self.width + column) * 4;
        [
            self.pixels[start],
            self.pixels[start + 1],
            self.pixels[start + 2],
        ]
    }

    pub fn count(&self, area: [f32; 4], matches: impl Fn([u8; 3]) -> bool) -> usize {
        let [left, top, right, bottom] = area.map(|edge| (edge * self.scale) as usize);
        (top..bottom.min(self.height))
            .flat_map(|row| (left..right.min(self.width)).map(move |column| (row, column)))
            .filter(|(row, column)| {
                let start = (row * self.width + column) * 4;
                matches([
                    self.pixels[start],
                    self.pixels[start + 1],
                    self.pixels[start + 2],
                ])
            })
            .count()
    }

    pub fn is_equal_to(&self, other: &Self) -> bool {
        self.pixels == other.pixels
    }

    pub fn largest_difference(&self, other: &Self) -> u8 {
        self.pixels
            .iter()
            .zip(&other.pixels)
            .map(|(own, other)| own.abs_diff(*other))
            .max()
            .unwrap_or_default()
    }
}

fn draw_element(context: &mut RenderContext, element: &Element) {
    let paint = |color: Color, opacity: f32| -> AlphaColor<Srgb> {
        AlphaColor::from_rgba8(color.red, color.green, color.blue, 255).with_alpha(opacity)
    };
    let mix = |blend: Blend| {
        let mix = match blend {
            Blend::Normal => Mix::Normal,
            Blend::Multiply => Mix::Multiply,
        };
        BlendMode::new(mix, Compose::SrcOver)
    };
    match element {
        Element::Fill {
            path,
            color,
            opacity,
            blend,
        } => {
            context.set_blend_mode(mix(*blend));
            context.set_paint(paint(*color, *opacity));
            context.fill_path(path);
        }
        Element::Stroke {
            path,
            color,
            width,
            opacity,
            blend,
        } => {
            context.set_blend_mode(mix(*blend));
            context.set_paint(paint(*color, *opacity));
            context.set_stroke(
                Stroke::new((*width).into())
                    .with_caps(Cap::Round)
                    .with_join(Join::Round),
            );
            context.stroke_path(path);
        }
        Element::Picture { .. } => {}
    }
}

fn plain_settings() -> RenderSettings {
    RenderSettings {
        hinting: false,
        glyph_caching: false,
        ..RenderSettings::default()
    }
}

fn render_page(document: &Document, page: usize, scale: f32) -> Pixmap {
    let page = &document.pdf().pages()[page];
    render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &plain_settings(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    )
}

pub fn png(document: &Document, page: usize, scale: f32) -> Vec<u8> {
    render_page(document, page, scale)
        .into_png()
        .expect("a rendered page can be stored")
}
