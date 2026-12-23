use crate::markup::outlines::outline;
use crate::markup::spot::PageSpot;
use crate::markup::tracing::{Placement, filled};
use crate::motion::unit;
use crate::theme::faded;
use gpui::{
    App, Font, FontFeatures, FontWeight, Hsla, Pixels, Result, Rgba, ShapedLine, SharedString,
    TextRun, Window, font, point, px,
};
use kurbo::{Affine, BezPath};
use recto_edit::FontFamily;
use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

pub const FAMILY: &str = "Inter";
pub const BODY: f32 = 13.0;
const SIZE_STEPS_PER_PIXEL: f32 = 8.0;

static REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
static MEDIUM: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.ttf");
static SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");

static FIGURES: LazyLock<FontFeatures> = LazyLock::new(|| features(&["tnum"]));

fn features(names: &[&str]) -> FontFeatures {
    FontFeatures(Arc::new(
        names.iter().map(|name| ((*name).to_owned(), 1)).collect(),
    ))
}

pub fn load_fonts(cx: &App) -> Result<()> {
    let text_system = cx.text_system().clone();
    text_system.add_fonts([REGULAR, MEDIUM, SEMIBOLD].map(Cow::Borrowed).to_vec())?;
    cx.background_executor()
        .spawn(async move {
            let on_pages = [
                FontFamily::Sans.font_file(),
                FontFamily::Serif.font_file(),
                FontFamily::Monospace.font_file(),
                crate::signatures::HANDWRITING,
            ];
            let on_pages = on_pages.map(Cow::Borrowed).to_vec();
            if let Err(error) = text_system.add_fonts(on_pages) {
                eprintln!("recto: {error}");
            }
            let fonts = [Face::STRONG, Face::NUMBER, Face::STRONG_NUMBER, Face::PLAIN]
                .map(|face| face.font());
            text_system.prewarm_fonts(&fonts);
        })
        .detach();
    Ok(())
}

pub fn warm_up(scripts: impl IntoIterator<Item = Script>, cx: &App) {
    let fonts: Vec<Font> = scripts.into_iter().map(Script::font).collect();
    if fonts.is_empty() {
        return;
    }
    let text_system = cx.text_system().clone();
    cx.background_executor()
        .spawn(async move {
            for font in fonts {
                text_system.prewarm_fonts(&[font]);
            }
        })
        .detach();
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub size: f32,
    pub weight: FontWeight,
    pub figures: bool,
}

impl Face {
    pub const PLAIN: Self = Self {
        size: BODY,
        weight: FontWeight::NORMAL,
        figures: false,
    };
    pub const STRONG: Self = Self {
        weight: FontWeight::MEDIUM,
        ..Self::PLAIN
    };
    pub const NUMBER: Self = Self {
        figures: true,
        ..Self::PLAIN
    };
    pub const STRONG_NUMBER: Self = Self {
        weight: FontWeight::SEMIBOLD,
        ..Self::NUMBER
    };

    pub const fn sized(self, size: f32) -> Self {
        Self { size, ..self }
    }

    pub fn font(&self) -> Font {
        Font {
            weight: self.weight,
            features: if self.figures {
                FIGURES.clone()
            } else {
                FontFeatures::default()
            },
            ..font(FAMILY)
        }
    }
}

#[derive(Clone)]
pub struct Lettering {
    line: ShapedLine,
}

#[derive(Debug, Clone, Copy)]
pub struct Fade {
    pub ends_at: f32,
    pub length: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Ink {
    pub color: Rgba,
    pub opacity: f32,
    pub scale: f32,
    pub fade: Option<Fade>,
}

impl Ink {
    pub fn new(color: Rgba) -> Self {
        Self {
            color,
            opacity: 1.0,
            scale: 1.0,
            fade: None,
        }
    }

    pub fn at(self, opacity: f32) -> Self {
        Self { opacity, ..self }
    }

    pub fn scaled(self, scale: f32) -> Self {
        Self { scale, ..self }
    }

    pub fn fading(self, ends_at: f32, length: f32) -> Self {
        Self {
            fade: Some(Fade { ends_at, length }),
            ..self
        }
    }
}

impl Lettering {
    pub fn shape(text: impl Into<SharedString>, face: Face, window: &Window) -> Self {
        let text = single_line(text.into());
        let run = TextRun {
            len: text.len(),
            font: face.font(),
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        Self {
            line: window
                .text_system()
                .shape_line(text, px(face.size), &[run], None),
        }
    }

    pub fn width(&self) -> f32 {
        self.line.width().as_f32()
    }

    pub fn x_of(&self, index: usize) -> f32 {
        self.line.x_for_index(index).as_f32()
    }

    pub fn index_near(&self, x: f32) -> usize {
        self.line.closest_index_for_x(px(x))
    }

    pub fn paint(&self, left: Pixels, middle: Pixels, ink: Ink, window: &mut Window) {
        if ink.opacity <= 0.0 {
            return;
        }
        let size = (self.line.font_size.as_f32() * ink.scale * SIZE_STEPS_PER_PIXEL).round()
            / SIZE_STEPS_PER_PIXEL;
        let baseline =
            middle + px((self.line.ascent.as_f32() - self.line.descent.as_f32()) / 2.0 * ink.scale);
        for run in &self.line.runs {
            for glyph in &*run.glyphs {
                let x = glyph.position.x.as_f32();
                let visible = ink.fade.map_or(1.0, |fade| {
                    unit((fade.ends_at - x) / fade.length.max(f32::EPSILON))
                });
                if visible <= 0.0 {
                    continue;
                }
                let origin = point(
                    left + px(x * ink.scale),
                    baseline + glyph.position.y * ink.scale,
                );
                let color = faded(ink.color, ink.opacity * visible);
                let painted = if glyph.is_emoji {
                    window.paint_emoji(origin, run.font_id, glyph.id, px(size))
                } else {
                    window.paint_glyph(origin, run.font_id, glyph.id, px(size), color)
                };
                if painted.is_err() {
                    return;
                }
            }
        }
    }
}

fn single_line(text: SharedString) -> SharedString {
    if text.contains(['\n', '\r']) {
        text.replace(['\n', '\r'], " ").into()
    } else {
        text
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Script {
    Interface,
    Handwriting,
    Sans,
    Serif,
    Monospace,
}

static PLAIN_LETTERS: LazyLock<FontFeatures> = LazyLock::new(|| {
    FontFeatures(Arc::new(
        ["kern", "liga", "clig", "calt"]
            .iter()
            .map(|name| ((*name).to_owned(), 0))
            .collect(),
    ))
});

impl Script {
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::Interface => REGULAR,
            Self::Handwriting => crate::signatures::HANDWRITING,
            Self::Sans => FontFamily::Sans.font_file(),
            Self::Serif => FontFamily::Serif.font_file(),
            Self::Monospace => FontFamily::Monospace.font_file(),
        }
    }

    pub fn font(self) -> Font {
        let family = match self {
            Self::Interface => return font(FAMILY),
            Self::Handwriting => return font(crate::signatures::HANDWRITING_FAMILY),
            Self::Sans => "Liberation Sans",
            Self::Serif => "Liberation Serif",
            Self::Monospace => "Liberation Mono",
        };
        Font {
            features: PLAIN_LETTERS.clone(),
            ..font(family)
        }
    }
}

impl Lettering {
    pub fn written(
        text: impl Into<SharedString>,
        script: Script,
        size: f32,
        window: &Window,
    ) -> Self {
        let text = single_line(text.into());
        let run = TextRun {
            len: text.len(),
            font: script.font(),
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        Self {
            line: window
                .text_system()
                .shape_line(text, px(size), &[run], None),
        }
    }

    pub fn paint_turned(
        &self,
        (left, baseline): (f32, f32),
        script: Script,
        page: PageSpot,
        color: Hsla,
        window: &mut Window,
    ) {
        let own = window.text_system().resolve_font(&script.font());
        let size = self.line.font_size;
        let mut letters = BezPath::new();
        for run in &self.line.runs {
            for glyph in &*run.glyphs {
                let x = left + glyph.position.x.as_f32();
                let y = baseline + glyph.position.y.as_f32();
                let known = (run.font_id == own)
                    .then(|| outline(script, glyph.id.0))
                    .flatten();
                if let Some(outline) = known {
                    let place = Affine::translate((f64::from(x), f64::from(y)))
                        * Affine::scale(f64::from(size.as_f32()));
                    letters.extend((place * outline.as_ref()).elements().iter().copied());
                    continue;
                }
                let origin = page.window_point(x, y);
                let _ = if glyph.is_emoji {
                    window.paint_emoji(origin, run.font_id, glyph.id, size)
                } else {
                    window.paint_glyph(origin, run.font_id, glyph.id, size, color)
                };
            }
        }
        if let Some(path) = filled(&letters, Placement::at_rest(page)) {
            window.paint_path(path, color);
        }
    }

    pub fn paint_on(&self, left: Pixels, baseline: Pixels, color: Hsla, window: &mut Window) {
        for run in &self.line.runs {
            for glyph in &*run.glyphs {
                let origin = point(left + glyph.position.x, baseline + glyph.position.y);
                let size = self.line.font_size;
                let painted = if glyph.is_emoji {
                    window.paint_emoji(origin, run.font_id, glyph.id, size)
                } else {
                    window.paint_glyph(origin, run.font_id, glyph.id, size, color)
                };
                if painted.is_err() {
                    return;
                }
            }
        }
    }
}
