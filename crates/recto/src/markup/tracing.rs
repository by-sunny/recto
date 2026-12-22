use crate::markup::inks::on_page;
use crate::markup::spot::PageSpot;
use crate::theme::faded;
use crate::turned::turned;
use crate::turns::Turns;
use gpui::{
    Bounds, Corners, FillOptions, FillRule, LineCap, LineJoin, Path, PathBuilder, PathStyle,
    Pixels, Point, RenderImage, StrokeOptions, Window,
};
use image::{Frame, RgbaImage};
use kurbo::{BezPath, ParamCurve, ParamCurveArclen, PathEl};
use recto_document::PageRect;
use recto_edit::{Color, Drawing, Element, Picture};
use std::sync::Arc;

const LENGTH_ACCURACY: f64 = 0.05;
const WHOLE: f32 = 0.999;

#[derive(Debug, Clone, Copy)]
pub struct Placement {
    pub page: PageSpot,
    pub offset: (f32, f32),
    pub opacity: f32,
    pub drawn: f32,
}

impl Placement {
    pub fn at_rest(page: PageSpot) -> Self {
        Self {
            page,
            offset: (0.0, 0.0),
            opacity: 1.0,
            drawn: 1.0,
        }
    }

    fn spot(&self, x: f32, y: f32) -> Point<Pixels> {
        self.page.window_point(x + self.offset.0, y + self.offset.1)
    }

    fn area(&self, area: PageRect) -> Bounds<Pixels> {
        let (x, y) = self.offset;
        self.page.window_area(PageRect {
            left: area.left + x,
            top: area.top + y,
            right: area.right + x,
            bottom: area.bottom + y,
        })
    }
}

#[derive(Default)]
pub struct Stamps {
    kept: Vec<Stamp>,
}

struct Stamp {
    picture: Picture,
    dark: bool,
    turns: Turns,
    image: Arc<RenderImage>,
    used: bool,
}

impl Stamps {
    fn image_of(&mut self, picture: &Picture, page: PageSpot) -> Option<Arc<RenderImage>> {
        let PageSpot { dark, turns, .. } = page;
        let known = self
            .kept
            .iter_mut()
            .find(|stamp| stamp.dark == dark && stamp.turns == turns && stamp.picture == *picture);
        if let Some(stamp) = known {
            stamp.used = true;
            return Some(stamp.image.clone());
        }
        let pixels = premultiplied(picture.rgba()?, dark);
        let buffer = RgbaImage::from_raw(picture.width(), picture.height(), pixels)?;
        let image = RenderImage::new(vec![Frame::new(buffer)]);
        let image = if turns == Turns::None {
            Arc::new(image)
        } else {
            turned(&image, turns)?
        };
        self.kept.push(Stamp {
            picture: picture.clone(),
            dark,
            turns,
            image: image.clone(),
            used: true,
        });
        Some(image)
    }

    pub fn sweep(&mut self, window: &mut Window, cx: &mut gpui::App) {
        self.kept.retain_mut(|stamp| {
            let keep = std::mem::take(&mut stamp.used);
            if !keep {
                cx.drop_image(stamp.image.clone(), Some(window));
            }
            keep
        });
    }
}

fn premultiplied(rgba: &[u8], dark: bool) -> Vec<u8> {
    let mut last = ([0; 3], [0.0; 3]);
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| {
            let source = [pixel[0], pixel[1], pixel[2]];
            if source != last.0 || last.1 == [0.0; 3] {
                let color = on_page(Color::new(source[0], source[1], source[2]), dark);
                last = (source, [color.r, color.g, color.b]);
            }
            let alpha = f32::from(pixel[3]) / 255.0;
            let [r, g, b] = last.1.map(|value| (value * alpha * 255.0).round() as u8);
            [b, g, r, pixel[3]]
        })
        .collect()
}

pub fn paint_drawing(drawing: &Drawing, at: Placement, stamps: &mut Stamps, window: &mut Window) {
    for element in &drawing.elements {
        match element {
            Element::Fill {
                path,
                color,
                opacity,
                ..
            } => {
                let opacity = opacity * at.opacity * at.drawn;
                paint_path(brush(), path, at, *color, opacity, window);
            }
            Element::Stroke {
                path,
                color,
                width,
                opacity,
                ..
            } => {
                let builder = pen_of(width * at.page.per_point);
                let opacity = opacity * at.opacity;
                if at.drawn >= WHOLE {
                    paint_path(builder, path, at, *color, opacity, window);
                } else {
                    paint_path(
                        builder,
                        &first_part(path, at.drawn),
                        at,
                        *color,
                        opacity,
                        window,
                    );
                }
            }
            Element::Picture { picture, area, .. } => {
                let Some(image) = stamps.image_of(picture, at.page) else {
                    continue;
                };
                let whole = at.area(*area);
                let shown = at.area(PageRect {
                    right: area.left + area.width() * at.drawn.clamp(0.0, 1.0),
                    ..*area
                });
                let _ = window.paint_image(shown, whole, Corners::default(), image, 0, false);
            }
        }
    }
}

fn pen_of(width: f32) -> PathBuilder {
    PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..StrokeOptions::default()
    }))
}

pub fn filled(path: &BezPath, at: Placement) -> Option<Path> {
    built(brush(), path, at)
}

fn brush() -> PathBuilder {
    PathBuilder::default().with_style(PathStyle::Fill(FillOptions {
        fill_rule: FillRule::NonZero,
    }))
}

pub fn stroked(path: &BezPath, width: f32, at: Placement) -> Option<Path> {
    built(pen_of(width * at.page.per_point), path, at)
}

fn paint_path(
    builder: PathBuilder,
    path: &BezPath,
    at: Placement,
    color: Color,
    opacity: f32,
    window: &mut Window,
) {
    if let Some(path) = built(builder, path, at) {
        window.paint_path(path, faded(on_page(color, at.page.dark), opacity));
    }
}

fn built(mut builder: PathBuilder, path: &BezPath, at: Placement) -> Option<Path> {
    let place = |spot: kurbo::Point| at.spot(spot.x as f32, spot.y as f32);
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
    builder.build().ok()
}

pub fn first_part(path: &BezPath, share: f32) -> BezPath {
    let segments: Vec<_> = path
        .segments()
        .map(|segment| (segment, segment.arclen(LENGTH_ACCURACY)))
        .collect();
    let whole: f64 = segments.iter().map(|(_, length)| length).sum();
    let mut left = whole * f64::from(share.clamp(0.0, 1.0));
    let mut drawn = Vec::new();
    for (segment, length) in segments {
        if left >= length {
            drawn.push(segment);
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
