use crate::drawing::{Blend, Color, Drawing, Element, Picture};
use crate::file::{
    Body, Dictionary, NewObjects, StreamObject, Value, format_real, write_name, write_string,
};
use crate::text::{DocumentFont, FontFamily, FontUsage, face};
use kurbo::{Affine, BezPath, PathEl, Point, Rect};
use recto_document::PageRect;

pub(crate) struct Assets {
    pub objects: NewObjects,
    pub fonts: FontUsage,
}

impl Assets {
    pub fn starting_at(next_number: u32) -> Self {
        Self {
            objects: NewObjects::starting_at(next_number),
            fonts: FontUsage::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Ink {
    pub color: Color,
    components: Vec<f64>,
}

impl Ink {
    pub fn from_components(components: &[f64]) -> Option<Self> {
        Some(Self {
            color: Color::from_components(components)?,
            components: components.to_vec(),
        })
    }

    fn operator(&self, [gray, rgb, cmyk]: [&str; 3]) -> String {
        let operator = match self.components.len() {
            1 => gray,
            4 => cmyk,
            _ => rgb,
        };
        let numbers: Vec<String> = self
            .components
            .iter()
            .map(|component| format_real(*component))
            .collect();
        format!("{} {operator}\n", numbers.join(" "))
    }
}

impl From<Color> for Ink {
    fn from(color: Color) -> Self {
        Self {
            color,
            components: color.components().to_vec(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum TextSource<'a> {
    Bundled(FontFamily),
    Document {
        font: &'a DocumentFont,
        name: &'a [u8],
        resource: &'a Value,
    },
}

impl TextSource<'_> {
    pub fn advance(&self, character: char) -> f64 {
        match self {
            Self::Bundled(family) => face(*family).advance(character),
            Self::Document { font, .. } => font.advance(character),
        }
    }

    pub fn ascent(&self) -> f64 {
        match self {
            Self::Bundled(family) => face(*family).ascent(),
            Self::Document { font, .. } => font.ascent,
        }
    }

    pub fn descent(&self) -> f64 {
        match self {
            Self::Bundled(family) => face(*family).descent(),
            Self::Document { font, .. } => font.descent,
        }
    }
}

pub(crate) struct TextRun<'a> {
    pub text: &'a str,
    pub origin: Point,
    pub size: f64,
    pub ink: &'a Ink,
}

pub(crate) struct Canvas<'a> {
    assets: &'a mut Assets,
    content: Vec<u8>,
    elements: Vec<Element>,
    to_page: Affine,
    opacity: f32,
    blend: Blend,
    effects: Option<Dictionary>,
    fonts: Dictionary,
    pictures: Dictionary,
}

impl<'a> Canvas<'a> {
    pub fn new(assets: &'a mut Assets, to_page: Affine) -> Self {
        Self {
            assets,
            content: Vec::new(),
            elements: Vec::new(),
            to_page,
            opacity: 1.0,
            blend: Blend::Normal,
            effects: None,
            fonts: Dictionary::new(),
            pictures: Dictionary::new(),
        }
    }

    pub fn set_effects(&mut self, opacity: f32, blend: Blend) {
        self.opacity = opacity;
        self.blend = blend;
        if opacity >= 1.0 && blend == Blend::Normal {
            return;
        }
        let mode = match blend {
            Blend::Normal => "Normal",
            Blend::Multiply => "Multiply",
        };
        self.effects = Some(
            Dictionary::typed("ExtGState")
                .with("ca", Value::number(opacity.into()))
                .with("CA", Value::number(opacity.into()))
                .with("BM", Value::name(mode))
                .with("AIS", Value::Boolean(false)),
        );
        self.operators("/Effects gs\n");
    }

    pub fn operators(&mut self, operators: &str) {
        self.content.extend_from_slice(operators.as_bytes());
    }

    pub fn clip(&mut self, area: Rect) {
        self.rectangle(area);
        self.operators("W n\n");
    }

    pub fn fill(&mut self, path: &BezPath, ink: &Ink) {
        self.operators(&ink.operator(["g", "rg", "k"]));
        self.path(path);
        self.operators("f\n");
        self.elements.push(Element::Fill {
            path: self.to_page * path,
            color: ink.color,
            opacity: self.opacity,
            blend: self.blend,
        });
    }

    pub fn stroke(&mut self, path: &BezPath, ink: &Ink, width: f64) {
        self.operators(&ink.operator(["G", "RG", "K"]));
        self.operators(&format!("{} w 1 J 1 j\n", format_real(width)));
        self.path(path);
        self.operators("S\n");
        self.elements.push(Element::Stroke {
            path: self.to_page * path,
            color: ink.color,
            width: width as f32,
            opacity: self.opacity,
            blend: self.blend,
        });
    }

    pub fn text(&mut self, source: TextSource<'_>, run: &TextRun<'_>) {
        if run.text.is_empty() {
            return;
        }
        let codes = match source {
            TextSource::Bundled(family) => {
                let name = bundled_font_name(family);
                let reference = self
                    .assets
                    .fonts
                    .reference(family, &mut self.assets.objects);
                self.fonts.set(name, reference);
                self.content.extend_from_slice(b"BT\n");
                self.content
                    .extend_from_slice(format!("/{name} ").as_bytes());
                self.outline_text(family, run);
                self.assets
                    .fonts
                    .encode(family, run.text, &mut self.assets.objects)
            }
            TextSource::Document {
                font,
                name,
                resource,
            } => {
                self.fonts.set_raw(name, resource.clone());
                self.content.extend_from_slice(b"BT\n");
                write_name(&mut self.content, name);
                self.content.push(b' ');
                font.encode(run.text)
            }
        };
        self.operators(&format!("{} Tf\n", format_real(run.size)));
        self.operators(&run.ink.operator(["g", "rg", "k"]));
        self.operators(&format!(
            "1 0 0 1 {} {} Tm\n",
            format_real(run.origin.x),
            format_real(run.origin.y)
        ));
        write_string(&mut self.content, &codes);
        self.operators(" Tj\nET\n");
    }

    fn outline_text(&mut self, family: FontFamily, run: &TextRun<'_>) {
        let face = face(family);
        let mut outlines = BezPath::new();
        let mut pen = run.origin;
        for character in run.text.chars() {
            let placement = Affine::translate(pen.to_vec2()) * Affine::scale(run.size);
            outlines.extend(placement * face.outline(character));
            pen.x += face.advance(character) * run.size;
        }
        if !outlines.is_empty() {
            self.elements.push(Element::Fill {
                path: self.to_page * outlines,
                color: run.ink.color,
                opacity: self.opacity,
                blend: self.blend,
            });
        }
    }

    pub fn picture(&mut self, picture: &Picture, area: Rect) {
        let id = picture.store(&mut self.assets.objects);
        self.pictures.set("Picture", id);
        self.operators(&format!(
            "q {} 0 0 {} {} {} cm /Picture Do Q\n",
            format_real(area.width()),
            format_real(area.height()),
            format_real(area.x0),
            format_real(area.y0)
        ));
        let corners = [(area.x0, area.y0), (area.x1, area.y1)].map(|corner| {
            let point = self.to_page * Point::from(corner);
            recto_document::PagePoint {
                x: point.x as f32,
                y: point.y as f32,
            }
        });
        self.elements.push(Element::Picture {
            picture: picture.clone(),
            area: PageRect::from_corners(corners[0], corners[1]),
            opacity: self.opacity,
        });
    }

    fn rectangle(&mut self, area: Rect) {
        self.operators(&format!(
            "{} {} {} {} re\n",
            format_real(area.x0),
            format_real(area.y0),
            format_real(area.width()),
            format_real(area.height())
        ));
    }

    fn path(&mut self, path: &BezPath) {
        let mut current = Point::ZERO;
        let mut start = Point::ZERO;
        for element in path.elements() {
            let (points, operator, end) = match *element {
                PathEl::MoveTo(point) => {
                    start = point;
                    (vec![point], "m", point)
                }
                PathEl::LineTo(point) => (vec![point], "l", point),
                PathEl::QuadTo(control, point) => (
                    vec![
                        current.lerp(control, 2.0 / 3.0),
                        point.lerp(control, 2.0 / 3.0),
                        point,
                    ],
                    "c",
                    point,
                ),
                PathEl::CurveTo(first, second, point) => (vec![first, second, point], "c", point),
                PathEl::ClosePath => (Vec::new(), "h", start),
            };
            for point in points {
                self.operators(&format!(
                    "{} {} ",
                    format_real(point.x),
                    format_real(point.y)
                ));
            }
            self.operators(operator);
            self.operators("\n");
            current = end;
        }
    }

    pub fn finish(self, bounds: Rect, matrix: Option<Affine>) -> (Body, Drawing) {
        let mut resources = Dictionary::new();
        if let Some(effects) = self.effects {
            resources.set("ExtGState", Dictionary::new().with("Effects", effects));
        }
        if !self.fonts.is_empty() {
            resources.set("Font", self.fonts);
        }
        if !self.pictures.is_empty() {
            resources.set("XObject", self.pictures);
        }
        let mut dictionary = Dictionary::typed("XObject")
            .with("Subtype", Value::name("Form"))
            .with("FormType", Value::Integer(1))
            .with(
                "BBox",
                Value::numbers([bounds.x0, bounds.y0, bounds.x1, bounds.y1]),
            )
            .with("Resources", resources);
        if let Some(matrix) = matrix {
            dictionary.set("Matrix", Value::numbers(matrix.as_coeffs()));
        }
        (
            Body::Stream(StreamObject {
                dictionary,
                data: self.content,
            }),
            Drawing {
                elements: self.elements,
            },
        )
    }
}

fn bundled_font_name(family: FontFamily) -> &'static str {
    match family {
        FontFamily::Sans => "RectoSans",
        FontFamily::Serif => "RectoSerif",
        FontFamily::Monospace => "RectoMono",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_paths_and_draws_the_same_shape_on_the_page() {
        let mut assets = Assets::starting_at(1);
        let flipped = Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, 100.0]);
        let mut canvas = Canvas::new(&mut assets, flipped);
        canvas.set_effects(0.5, Blend::Multiply);
        let mut path = BezPath::new();
        path.move_to((10.0, 20.0));
        path.line_to((30.0, 20.0));
        path.quad_to((30.0, 50.0), (10.0, 20.0));
        path.close_path();
        canvas.fill(&path, &Color::new(255, 0, 0).into());
        let (body, drawing) = canvas.finish(Rect::new(0.0, 0.0, 50.0, 50.0), None);
        let Body::Stream(stream) = body else {
            panic!("an appearance is a stream");
        };
        assert_eq!(
            String::from_utf8(stream.data).unwrap(),
            "/Effects gs\n1 0 0 rg\n10 20 m\n30 20 l\n30 40 23.33333 40 10 20 c\nh\nf\n"
        );
        let [Element::Fill { path, .. }] = drawing.elements.as_slice() else {
            panic!("one filled shape was drawn");
        };
        assert_eq!(path.elements()[0], PathEl::MoveTo(Point::new(10.0, 80.0)));
    }
}
