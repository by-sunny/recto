use crate::motion::mix;
use gpui::{Hsla, Rgba};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub canvas: Rgba,
    pub side: Rgba,
    pub paper: Rgba,
    pub ink: Rgba,
    pub second: Rgba,
    pub line: Rgba,
    pub press: Rgba,
    pub hover: Rgba,
    pub tint: Rgba,
    pub rim: Rgba,
    pub edge: Rgba,
    pub shade: Rgba,
    pub accent: Rgba,
    pub accent_fill: Rgba,
    pub on_accent: Rgba,
    pub alarm: Rgba,
    pub sheet_edge: Rgba,
    pub sheet_shade: Rgba,
    pub marks: [Rgba; 4],
    pub dots: [Rgba; 4],
    pub dot_edge: Rgba,
}

const fn opaque(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

const fn black(alpha: f32) -> Rgba {
    Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: alpha,
    }
}

const fn white(alpha: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: alpha,
    }
}

const LIGHT_MARKS: [Rgba; 4] = [
    opaque(0xffe27a),
    opaque(0xb9ecae),
    opaque(0xffc2d8),
    opaque(0xb7d9ff),
];

const DARK_MARKS: [Rgba; 4] = [
    opaque(0x6d5c14),
    opaque(0x2c5a2b),
    opaque(0x72304a),
    opaque(0x234e80),
];

pub const LIGHT: Palette = Palette {
    canvas: opaque(0xececee),
    side: opaque(0xf6f6f7),
    paper: opaque(0xffffff),
    ink: black(0.86),
    second: black(0.52),
    line: black(0.1),
    press: black(0.09),
    hover: black(0.055),
    tint: opaque(0xffffff),
    rim: white(0.9),
    edge: black(0.11),
    shade: black(0.2),
    accent: opaque(0x0b6fe8),
    accent_fill: opaque(0x0b6fe8),
    on_accent: opaque(0xffffff),
    alarm: opaque(0xc62f2a),
    sheet_edge: black(0.1),
    sheet_shade: black(0.2),
    marks: LIGHT_MARKS,
    dots: LIGHT_MARKS,
    dot_edge: black(0.18),
};

pub const DARK: Palette = Palette {
    canvas: opaque(0x161617),
    side: opaque(0x1e1e20),
    paper: opaque(0x242426),
    ink: white(0.9),
    second: white(0.55),
    line: white(0.11),
    press: white(0.15),
    hover: white(0.085),
    tint: opaque(0x2e2e31),
    rim: white(0.17),
    edge: black(0.55),
    shade: black(0.55),
    accent: opaque(0x4a9dff),
    accent_fill: opaque(0x2476e3),
    on_accent: opaque(0xffffff),
    alarm: opaque(0xff7a70),
    sheet_edge: white(0.06),
    sheet_shade: black(0.0),
    marks: DARK_MARKS,
    dots: [
        opaque(0xb6ae8a),
        opaque(0x96ad95),
        opaque(0xb998a5),
        opaque(0x91a7c0),
    ],
    dot_edge: black(0.18),
};

pub fn blend(from: Rgba, to: Rgba, share: f32) -> Rgba {
    Rgba {
        r: mix(from.r, to.r, share),
        g: mix(from.g, to.g, share),
        b: mix(from.b, to.b, share),
        a: mix(from.a, to.a, share),
    }
}

pub fn laid_over(color: Rgba, ground: Rgba) -> Rgba {
    Rgba {
        a: 1.0,
        ..blend(ground, Rgba { a: 1.0, ..color }, color.a)
    }
}

pub fn faded(color: Rgba, opacity: f32) -> Hsla {
    Hsla::from(Rgba {
        a: color.a * opacity,
        ..color
    })
}

impl Palette {
    pub fn with_pages_of(self, pages: Self) -> Self {
        Self {
            paper: pages.paper,
            marks: pages.marks,
            ..self
        }
    }

    pub fn on_stage(self, share: f32) -> Self {
        if share <= 0.0 {
            return self;
        }
        let fade = |color: Rgba| Rgba {
            a: color.a * (1.0 - share),
            ..color
        };
        Self {
            canvas: blend(self.canvas, black(1.0), share),
            sheet_edge: fade(self.sheet_edge),
            sheet_shade: fade(self.sheet_shade),
            ..self
        }
    }

    pub fn between(share: f32) -> Self {
        if share <= 0.0 {
            return LIGHT;
        }
        if share >= 1.0 {
            return DARK;
        }
        let pick = |of: fn(&Self) -> Rgba| blend(of(&LIGHT), of(&DARK), share);
        let row = |of: fn(&Self) -> &[Rgba; 4]| {
            std::array::from_fn(|index| blend(of(&LIGHT)[index], of(&DARK)[index], share))
        };
        Self {
            canvas: pick(|palette| palette.canvas),
            side: pick(|palette| palette.side),
            paper: pick(|palette| palette.paper),
            ink: pick(|palette| palette.ink),
            second: pick(|palette| palette.second),
            line: pick(|palette| palette.line),
            press: pick(|palette| palette.press),
            hover: pick(|palette| palette.hover),
            tint: pick(|palette| palette.tint),
            rim: pick(|palette| palette.rim),
            edge: pick(|palette| palette.edge),
            shade: pick(|palette| palette.shade),
            accent: pick(|palette| palette.accent),
            accent_fill: pick(|palette| palette.accent_fill),
            on_accent: pick(|palette| palette.on_accent),
            alarm: pick(|palette| palette.alarm),
            sheet_edge: pick(|palette| palette.sheet_edge),
            sheet_shade: pick(|palette| palette.sheet_shade),
            marks: row(|palette| &palette.marks),
            dots: row(|palette| &palette.dots),
            dot_edge: pick(|palette| palette.dot_edge),
        }
    }
}
