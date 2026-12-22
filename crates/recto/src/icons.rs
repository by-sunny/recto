use crate::motion::{mix, unit};
use crate::theme::faded;
use gpui::{
    Background, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, Rgba, StrokeOptions,
    Window, point, px,
};
use kurbo::{Affine, BezPath, ParamCurve, ParamCurveArclen, PathEl, PathSeg};
use std::sync::LazyLock;

pub const ICON_SIZE: f32 = 20.0;
const LENGTH_ACCURACY: f64 = 0.01;
const HIDDEN_BELOW: f32 = 0.015;
const WHOLE_ABOVE: f32 = 0.995;
const PLAIN_WIDTH: f32 = 1.55;
const DOT_WIDTH: f32 = 2.7;
const LEAVING_SHARE: f32 = 0.52;
const ARRIVING_FROM: f32 = 0.44;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Sidebar,
    Search,
    Close,
    Markup,
    More,
    Highlighter,
    Underline,
    Text,
    Draw,
    Note,
    Signature,
    Undo,
    Minus,
    Plus,
    Up,
    Down,
    Copy,
    Chevron,
    Back,
    Check,
    Maximize,
    Restore,
    Leaf,
    Lock,
    Broken,
    StrikeOut,
    Squiggly,
    Trash,
    Pages,
    Contents,
}

#[derive(Debug, Clone, Copy)]
enum Presence {
    Always,
    Arrives,
    Leaves,
    Fills(f32),
}

struct Line {
    outline: &'static str,
    presence: Presence,
    width: f32,
    inked: bool,
}

const fn line(outline: &'static str, presence: Presence) -> Line {
    Line {
        outline,
        presence,
        width: PLAIN_WIDTH,
        inked: false,
    }
}

const fn dot(outline: &'static str) -> Line {
    Line {
        outline,
        presence: Always,
        width: DOT_WIDTH,
        inked: false,
    }
}

const fn inked(outline: &'static str) -> Line {
    Line {
        outline,
        presence: Arrives,
        width: PLAIN_WIDTH,
        inked: true,
    }
}

use Presence::{Always, Arrives, Fills, Leaves};

const SHAPES: [(Icon, &[Line]); 30] = [
    (
        Icon::Sidebar,
        &[
            line(
                "M5.2 4h9.6a2.8 2.8 0 0 1 2.8 2.8v6.4a2.8 2.8 0 0 1-2.8 2.8H5.2a2.8 2.8 0 0 1-2.8-2.8V6.8A2.8 2.8 0 0 1 5.2 4Z",
                Always,
            ),
            line("M7.8 4v12", Always),
            line(
                "M5.2 4h2.6v12H5.2a2.8 2.8 0 0 1-2.8-2.8V6.8A2.8 2.8 0 0 1 5.2 4Z",
                Fills(0.3),
            ),
        ],
    ),
    (
        Icon::Search,
        &[
            line("M12.7 12.7 17.2 17.2", Always),
            line(
                "M12.6 12.6a5.5 5.5 0 1 0-7.8-7.8a5.5 5.5 0 1 0 7.8 7.8",
                Always,
            ),
        ],
    ),
    (
        Icon::Close,
        &[
            line("M5.2 5.2 14.8 14.8", Arrives),
            line("M14.8 5.2 5.2 14.8", Arrives),
        ],
    ),
    (
        Icon::Markup,
        &[
            line(
                "M4.2 15.8 5 12.3 13.4 3.9a1.9 1.9 0 0 1 2.7 2.7L7.7 15 4.2 15.8",
                Leaves,
            ),
            line("M11.8 5.5 14.5 8.2", Leaves),
            line("M4.4 10.6 8.3 14.4 15.8 5.8", Arrives),
        ],
    ),
    (
        Icon::More,
        &[dot("M4.6 10h.01"), dot("M10 10h.01"), dot("M15.4 10h.01")],
    ),
    (
        Icon::Highlighter,
        &[
            line(
                "M8 11.4 13.5 3.9a1.2 1.2 0 0 1 1.7-.3l1.6 1.2a1.2 1.2 0 0 1 .3 1.7L11.6 14 7.4 14.6Z",
                Arrives,
            ),
            inked("M3.4 17.4H16.6"),
        ],
    ),
    (
        Icon::Underline,
        &[
            line("M6 3.6V9a4 4 0 0 0 8 0V3.6", Arrives),
            line("M4.8 16.6H15.2", Arrives),
        ],
    ),
    (
        Icon::Text,
        &[
            line("M4.8 6V4.2H15.2V6", Arrives),
            line("M10 4.2V16", Arrives),
            line("M7.8 16H12.2", Arrives),
        ],
    ),
    (
        Icon::Draw,
        &[line(
            "M2.8 13.6C4.4 7.4 7 4.6 8.4 6.2S6.2 14.4 9 14.2S12.4 7.8 14 9.2S13.4 13.8 17.2 12.2",
            Arrives,
        )],
    ),
    (
        Icon::Note,
        &[line(
            "M16.4 11.4V6a2.4 2.4 0 0 0-2.4-2.4H6A2.4 2.4 0 0 0 3.6 6v8A2.4 2.4 0 0 0 6 16.4h5.4L16.4 11.4H13.6a2.2 2.2 0 0 0-2.2 2.2V16.4",
            Arrives,
        )],
    ),
    (
        Icon::Signature,
        &[
            line(
                "M2.8 12.4C6.4 11 8.6 4.6 7 3.6S3.4 8.4 5 12S8.4 12.6 9.6 10.4S10.4 13.4 12 11.6S13.4 12.4 17.2 11.4",
                Arrives,
            ),
            line("M3 16.6H17", Arrives),
        ],
    ),
    (
        Icon::Undo,
        &[
            line("M4 7.8H12.4a4.1 4.1 0 0 1 0 8.2H8", Arrives),
            line("M7.4 4.4 4 7.8 7.4 11.2", Arrives),
        ],
    ),
    (Icon::Minus, &[line("M5 10H15", Always)]),
    (
        Icon::Plus,
        &[line("M5 10H15", Always), line("M10 5V15", Always)],
    ),
    (Icon::Up, &[line("M5.4 12.2 10 7.6 14.6 12.2", Arrives)]),
    (Icon::Down, &[line("M5.4 7.8 10 12.4 14.6 7.8", Arrives)]),
    (
        Icon::Copy,
        &[
            line(
                "M7.4 7.2h7.2a1.8 1.8 0 0 1 1.8 1.8v6.2a1.8 1.8 0 0 1-1.8 1.8H9.2a1.8 1.8 0 0 1-1.8-1.8Z",
                Always,
            ),
            line(
                "M12.6 7V4.8A1.8 1.8 0 0 0 10.8 3H5.4A1.8 1.8 0 0 0 3.6 4.8V11a1.8 1.8 0 0 0 1.8 1.8H7.2",
                Always,
            ),
        ],
    ),
    (Icon::Chevron, &[line("M8 6.4 11.6 10 8 13.6", Always)]),
    (Icon::Back, &[line("M11.9 5.2 7.1 10 11.9 14.8", Always)]),
    (Icon::Check, &[line("M4.6 10.6 8.4 14.2 15.6 6.2", Arrives)]),
    (
        Icon::Maximize,
        &[line(
            "M6.4 4.6h7.2a1.8 1.8 0 0 1 1.8 1.8v7.2a1.8 1.8 0 0 1-1.8 1.8H6.4a1.8 1.8 0 0 1-1.8-1.8V6.4A1.8 1.8 0 0 1 6.4 4.6Z",
            Always,
        )],
    ),
    (
        Icon::Restore,
        &[
            line(
                "M5.6 7.4h5.4a1.6 1.6 0 0 1 1.6 1.6v5.4a1.6 1.6 0 0 1-1.6 1.6H5.6A1.6 1.6 0 0 1 4 14.4V9a1.6 1.6 0 0 1 1.6-1.6Z",
                Always,
            ),
            line("M8 4.4h6.2A1.8 1.8 0 0 1 16 6.2V12", Always),
        ],
    ),
    (
        Icon::Leaf,
        &[
            line(
                "M11.6 2.8H6.4A1.9 1.9 0 0 0 4.5 4.7V15.3a1.9 1.9 0 0 0 1.9 1.9h7.2a1.9 1.9 0 0 0 1.9-1.9V6.7L11.6 2.8",
                Arrives,
            ),
            line("M11.6 2.8V5.2a1.5 1.5 0 0 0 1.5 1.5H15.5", Arrives),
        ],
    ),
    (
        Icon::Lock,
        &[
            line(
                "M6 9h8a1.8 1.8 0 0 1 1.8 1.8v4.6a1.8 1.8 0 0 1-1.8 1.8H6a1.8 1.8 0 0 1-1.8-1.8v-4.6A1.8 1.8 0 0 1 6 9",
                Arrives,
            ),
            line("M6.8 9V6.2a3.2 3.2 0 0 1 6.4 0V9", Arrives),
        ],
    ),
    (
        Icon::Broken,
        &[
            line(
                "M4.5 9.4V4.7A1.9 1.9 0 0 1 6.4 2.8h5.2L15.5 6.7V9.4",
                Arrives,
            ),
            line(
                "M15.5 13.4v1.9a1.9 1.9 0 0 1-1.9 1.9H6.4a1.9 1.9 0 0 1-1.9-1.9V13.4",
                Arrives,
            ),
            line("M2.6 11.4H5.4", Arrives),
            line("M8.6 11.4H11.4", Arrives),
            line("M14.6 11.4H17.4", Arrives),
        ],
    ),
    (
        Icon::StrikeOut,
        &[
            line(
                "M13.7 6.4A3.6 3.6 0 0 0 10.2 3.8C8 3.8 6.4 5 6.4 6.8C6.4 8.2 7.4 9.1 9 9.7",
                Arrives,
            ),
            line(
                "M12.4 11.2A3 3 0 0 1 13.9 13.6C13.9 15.4 12.3 16.4 10.1 16.4A3.8 3.8 0 0 1 6.2 13.6",
                Arrives,
            ),
            line("M3.6 10.4H16.4", Arrives),
        ],
    ),
    (
        Icon::Squiggly,
        &[
            line("M6 2.8V7.8a4 4 0 0 0 8 0V2.8", Arrives),
            line(
                "M3.6 16.4C4.7 14.6 5.8 14.6 6.8 15.6S8.9 17.4 10 16.2S12.1 14.5 13.2 15.5S15.4 17.2 16.4 15.6",
                Arrives,
            ),
        ],
    ),
    (
        Icon::Trash,
        &[
            line("M4 5.6H16", Always),
            line(
                "M7.6 5.4V4.5A1.3 1.3 0 0 1 8.9 3.2h2.2a1.3 1.3 0 0 1 1.3 1.3V5.4",
                Always,
            ),
            line(
                "M5.4 5.8 6 15a1.8 1.8 0 0 0 1.8 1.7h4.4A1.8 1.8 0 0 0 14 15L14.6 5.8",
                Always,
            ),
        ],
    ),
    (
        Icon::Pages,
        &[line(
            "M6.6 3h6.8a1.7 1.7 0 0 1 1.7 1.7v10.6a1.7 1.7 0 0 1-1.7 1.7H6.6a1.7 1.7 0 0 1-1.7-1.7V4.7A1.7 1.7 0 0 1 6.6 3Z",
            Always,
        )],
    ),
    (
        Icon::Contents,
        &[
            line("M7.6 5.4H16", Always),
            line("M7.6 10H16", Always),
            line("M7.6 14.6H13.4", Always),
            dot("M4 5.4h.01"),
            dot("M4 10h.01"),
            dot("M4 14.6h.01"),
        ],
    ),
];

struct Traced {
    segments: Vec<(PathSeg, f64)>,
    length: f64,
}

impl Traced {
    fn of(outline: &str) -> Self {
        let path = BezPath::from_svg(outline).unwrap_or_default();
        let segments: Vec<_> = path
            .segments()
            .map(|segment| (segment, segment.arclen(LENGTH_ACCURACY)))
            .collect();
        let length = segments.iter().map(|(_, length)| length).sum();
        Self { segments, length }
    }

    fn first(&self, share: f32) -> BezPath {
        if share >= WHOLE_ABOVE {
            return BezPath::from_path_segments(self.segments.iter().map(|(segment, _)| *segment));
        }
        let mut left = self.length * f64::from(share);
        let mut drawn = Vec::new();
        for (segment, length) in &self.segments {
            if left >= *length {
                drawn.push(*segment);
                left -= length;
                continue;
            }
            if left > LENGTH_ACCURACY {
                let end = segment.inv_arclen(left, LENGTH_ACCURACY);
                drawn.push(segment.subsegment(0.0..end));
            }
            break;
        }
        BezPath::from_path_segments(drawn.into_iter())
    }
}

static TRACED: LazyLock<Vec<Vec<Traced>>> = LazyLock::new(|| {
    SHAPES
        .iter()
        .map(|(_, lines)| lines.iter().map(|line| Traced::of(line.outline)).collect())
        .collect()
});

#[derive(Debug, Clone, Copy)]
pub struct Stamp {
    pub icon: Icon,
    pub flow: f32,
    pub scale: f32,
    pub opacity: f32,
    pub turn: f32,
    pub width: Option<f32>,
    pub color: Rgba,
    pub ink: Rgba,
}

impl Stamp {
    pub fn new(icon: Icon, color: Rgba) -> Self {
        Self {
            icon,
            flow: 1.0,
            scale: 1.0,
            opacity: 1.0,
            turn: 0.0,
            width: None,
            color,
            ink: color,
        }
    }

    pub fn paint(self, center: Point<Pixels>, window: &mut Window) {
        let Some(index) = SHAPES.iter().position(|(icon, _)| *icon == self.icon) else {
            return;
        };
        let lines = SHAPES[index].1;
        let replaces = lines.iter().any(|line| matches!(line.presence, Leaves));
        for (line, traced) in lines.iter().zip(&TRACED[index]) {
            let (drawn, opacity) = match line.presence {
                Always => (1.0, 1.0),
                Arrives if replaces => (
                    unit((self.flow - ARRIVING_FROM) / (1.0 - ARRIVING_FROM)),
                    1.0,
                ),
                Arrives => (unit(self.flow), 1.0),
                Leaves => (1.0 - unit(self.flow / LEAVING_SHARE), 1.0),
                Fills(strength) => (1.0, mix(0.0, strength, unit(self.flow))),
            };
            if drawn < HIDDEN_BELOW || opacity * self.opacity < HIDDEN_BELOW {
                continue;
            }
            let color = if line.inked { self.ink } else { self.color };
            let color = faded(color, opacity * self.opacity);
            let mut path = traced.first(drawn);
            if self.turn != 0.0 {
                let middle =
                    kurbo::Point::new(f64::from(ICON_SIZE) / 2.0, f64::from(ICON_SIZE) / 2.0);
                path.apply_affine(Affine::rotate_about(
                    f64::from(self.turn).to_radians(),
                    middle,
                ));
            }
            if matches!(line.presence, Fills(_)) {
                paint_filled(&path, center, self.scale, color, window);
            } else {
                let width = self.width.unwrap_or(line.width);
                paint_stroked(&path, center, self.scale, width, color, window);
            }
        }
    }
}

pub fn paint_stroked(
    path: &BezPath,
    center: Point<Pixels>,
    scale: f32,
    width: f32,
    color: impl Into<Background>,
    window: &mut Window,
) {
    let builder = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width * scale,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..StrokeOptions::default()
    }));
    paint_with(builder, path, center, scale, color.into(), window);
}

fn paint_filled(
    path: &BezPath,
    center: Point<Pixels>,
    scale: f32,
    color: impl Into<Background>,
    window: &mut Window,
) {
    paint_with(
        PathBuilder::fill(),
        path,
        center,
        scale,
        color.into(),
        window,
    );
}

fn paint_with(
    mut builder: PathBuilder,
    path: &BezPath,
    center: Point<Pixels>,
    scale: f32,
    color: Background,
    window: &mut Window,
) {
    let place = |spot: kurbo::Point| {
        point(
            center.x + px((spot.x as f32 - ICON_SIZE / 2.0) * scale),
            center.y + px((spot.y as f32 - ICON_SIZE / 2.0) * scale),
        )
    };
    for element in path.elements() {
        match *element {
            PathEl::MoveTo(to) => builder.move_to(place(to)),
            PathEl::LineTo(to) => builder.line_to(place(to)),
            PathEl::QuadTo(control, to) => builder.curve_to(place(to), place(control)),
            PathEl::CurveTo(first, second, to) => {
                builder.cubic_bezier_to(place(to), place(first), place(second));
            }
            PathEl::ClosePath => builder.close(),
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Shape;

    #[test]
    fn every_outline_can_be_read_and_stays_inside_its_box() {
        for (index, (icon, lines)) in SHAPES.iter().enumerate() {
            for (line, traced) in lines.iter().zip(&TRACED[index]) {
                assert!(traced.length > 0.0, "{icon:?} {}", line.outline);
                let bounds = traced.first(1.0).bounding_box();
                assert!(bounds.x0 >= 1.0 && bounds.x1 <= 19.0, "{icon:?} {bounds:?}");
                assert!(bounds.y0 >= 1.0 && bounds.y1 <= 19.0, "{icon:?} {bounds:?}");
            }
        }
    }

    #[test]
    fn half_of_a_stroke_has_half_of_its_length() {
        for traced in TRACED.iter().flatten() {
            let half = traced.first(0.5).perimeter(LENGTH_ACCURACY);
            assert!((half - traced.length / 2.0).abs() < 0.1);
        }
    }
}
