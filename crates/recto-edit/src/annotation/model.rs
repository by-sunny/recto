use crate::drawing::{Color, Picture};
use crate::text::FontFamily;
use recto_document::{PagePoint, PageRect};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnnotationId(pub(crate) Identity);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Identity {
    Existing { page: usize, index: usize },
    Added(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    pub id: AnnotationId,
    pub page: usize,
    pub content: AnnotationContent,
    pub color: Color,
    pub opacity: f32,
    pub comment: String,
    pub author: Option<String>,
    pub modified: Option<SystemTime>,
    pub reply_to: Option<AnnotationId>,
    pub is_signature: bool,
    pub abilities: Abilities,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewAnnotation {
    pub page: usize,
    pub content: AnnotationContent,
    pub color: Color,
    pub opacity: f32,
    pub comment: String,
    pub is_signature: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AnnotationContent {
    Markup {
        style: MarkupStyle,
        quads: Vec<Quad>,
    },
    Note {
        position: PagePoint,
    },
    Ink {
        strokes: Vec<Vec<PagePoint>>,
        width: f32,
    },
    Text(TextBox),
    Picture {
        area: PageRect,
        picture: Option<Picture>,
    },
    Unsupported {
        kind: String,
        area: PageRect,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarkupStyle {
    Highlight,
    Underline,
    StrikeOut,
    Squiggly,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    pub top_left: PagePoint,
    pub top_right: PagePoint,
    pub bottom_left: PagePoint,
    pub bottom_right: PagePoint,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextBox {
    pub area: PageRect,
    pub text: String,
    pub font: FontFamily,
    pub size: f32,
    pub alignment: Alignment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abilities {
    pub can_move: bool,
    pub can_resize: bool,
    pub can_restyle: bool,
    pub can_comment: bool,
    pub can_remove: bool,
}

impl Abilities {
    pub(crate) const NONE: Self = Self {
        can_move: false,
        can_resize: false,
        can_restyle: false,
        can_comment: false,
        can_remove: false,
    };

    pub(crate) fn full(content: &AnnotationContent) -> Self {
        let is_markup = matches!(content, AnnotationContent::Markup { .. });
        let is_note = matches!(content, AnnotationContent::Note { .. });
        let is_text = matches!(content, AnnotationContent::Text(_));
        Self {
            can_move: !is_markup,
            can_resize: !is_markup && !is_note,
            can_restyle: true,
            can_comment: !is_text,
            can_remove: true,
        }
    }
}

impl NewAnnotation {
    pub fn new(page: usize, content: AnnotationContent) -> Self {
        let color = match content {
            AnnotationContent::Markup {
                style: MarkupStyle::Highlight,
                ..
            }
            | AnnotationContent::Note { .. } => Color::YELLOW,
            _ => Color::BLACK,
        };
        Self {
            page,
            content,
            color,
            opacity: 1.0,
            comment: String::new(),
            is_signature: false,
        }
    }

    pub fn as_signature(mut self) -> Self {
        self.is_signature = true;
        self
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn with_comment(mut self, comment: impl Into<String>) -> Self {
        self.comment = comment.into();
        self
    }
}

impl From<PageRect> for Quad {
    fn from(area: PageRect) -> Self {
        let point = |x, y| PagePoint { x, y };
        Self {
            top_left: point(area.left, area.top),
            top_right: point(area.right, area.top),
            bottom_left: point(area.left, area.bottom),
            bottom_right: point(area.right, area.bottom),
        }
    }
}

impl Quad {
    pub(crate) fn corners(&self) -> [PagePoint; 4] {
        [
            self.top_left,
            self.top_right,
            self.bottom_left,
            self.bottom_right,
        ]
    }

    pub fn bounds(&self) -> Option<PageRect> {
        bounds_of(self.corners())
    }

    pub fn contains(&self, point: PagePoint) -> bool {
        let ring = [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ];
        let side = |from: PagePoint, to: PagePoint| {
            (to.x - from.x) * (point.y - from.y) - (to.y - from.y) * (point.x - from.x)
        };
        let sides: [f32; 4] = std::array::from_fn(|index| side(ring[index], ring[(index + 1) % 4]));
        sides.iter().all(|side| *side >= 0.0) || sides.iter().all(|side| *side <= 0.0)
    }
}

impl AnnotationContent {
    pub fn highlight(areas: impl IntoIterator<Item = PageRect>) -> Self {
        Self::markup(MarkupStyle::Highlight, areas)
    }

    pub fn markup(style: MarkupStyle, areas: impl IntoIterator<Item = PageRect>) -> Self {
        Self::Markup {
            style,
            quads: areas.into_iter().map(Quad::from).collect(),
        }
    }

    pub fn area(&self) -> Option<PageRect> {
        match self {
            Self::Markup { quads, .. } => bounds_of(quads.iter().flat_map(Quad::corners)),
            Self::Note { position } => Some(PageRect {
                left: position.x,
                top: position.y,
                right: position.x + NOTE_SIZE,
                bottom: position.y + NOTE_SIZE,
            }),
            Self::Ink { strokes, width } => {
                let area = bounds_of(strokes.iter().flatten().copied())?;
                let margin = width / 2.0;
                Some(PageRect {
                    left: area.left - margin,
                    top: area.top - margin,
                    right: area.right + margin,
                    bottom: area.bottom + margin,
                })
            }
            Self::Text(text) => Some(text.area),
            Self::Picture { area, .. } | Self::Unsupported { area, .. } => Some(*area),
        }
    }

    pub(crate) fn moved(&self, x: f32, y: f32) -> Self {
        let mut moved = self.clone();
        let shift = |point: &mut PagePoint| {
            point.x += x;
            point.y += y;
        };
        let shift_area = |area: &mut PageRect| {
            area.left += x;
            area.right += x;
            area.top += y;
            area.bottom += y;
        };
        match &mut moved {
            Self::Markup { quads, .. } => {
                for quad in quads {
                    shift(&mut quad.top_left);
                    shift(&mut quad.top_right);
                    shift(&mut quad.bottom_left);
                    shift(&mut quad.bottom_right);
                }
            }
            Self::Note { position } => shift(position),
            Self::Ink { strokes, .. } => strokes.iter_mut().flatten().for_each(shift),
            Self::Text(text) => shift_area(&mut text.area),
            Self::Picture { area, .. } | Self::Unsupported { area, .. } => shift_area(area),
        }
        moved
    }

    pub(crate) fn offset_to(&self, other: &Self) -> Option<(f32, f32)> {
        let (old, new) = (self.area()?, other.area()?);
        let offset = (new.left - old.left, new.top - old.top);
        self.moved(offset.0, offset.1)
            .is_same_shape_as(other)
            .then_some(offset)
    }

    pub(crate) fn is_moved_to(&self, other: &Self) -> bool {
        self != other && self.offset_to(other).is_some()
    }

    pub(crate) fn is_resized_to(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text(own), Self::Text(other)) => own.looks_like(other),
            (Self::Picture { picture, .. }, Self::Picture { picture: other, .. }) => {
                picture == other
            }
            (Self::Ink { strokes, .. }, Self::Ink { strokes: other, .. }) => {
                strokes.len() == other.len()
                    && strokes
                        .iter()
                        .zip(other)
                        .all(|(stroke, other)| stroke.len() == other.len())
            }
            _ => false,
        }
    }

    pub(crate) fn is_same_kind_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Markup { style, .. }, Self::Markup { style: other, .. }) => style == other,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }

    fn is_same_shape_as(&self, other: &Self) -> bool {
        let same_size = |own: &PageRect, other: &PageRect| {
            (own.width() - other.width()).abs() < SAME_POSITION
                && (own.height() - other.height()).abs() < SAME_POSITION
        };
        let near = |own: &PagePoint, other: &PagePoint| {
            (own.x - other.x).abs() < SAME_POSITION && (own.y - other.y).abs() < SAME_POSITION
        };
        match (self, other) {
            (Self::Note { .. }, Self::Note { .. }) => true,
            (
                Self::Ink { strokes, width },
                Self::Ink {
                    strokes: other_strokes,
                    width: other_width,
                },
            ) => {
                width == other_width
                    && strokes.len() == other_strokes.len()
                    && strokes.iter().zip(other_strokes).all(|(stroke, other)| {
                        stroke.len() == other.len()
                            && stroke
                                .iter()
                                .zip(other)
                                .all(|(own, other)| near(own, other))
                    })
            }
            (Self::Text(own), Self::Text(other)) => {
                same_size(&own.area, &other.area) && own.looks_like(other)
            }
            (
                Self::Picture { area, picture },
                Self::Picture {
                    area: other_area,
                    picture: other_picture,
                },
            ) => same_size(area, other_area) && picture == other_picture,
            _ => false,
        }
    }

    pub(crate) fn is_hit_by(&self, point: PagePoint, tolerance: f32) -> bool {
        match self {
            Self::Markup { quads, .. } => quads.iter().any(|quad| quad.contains(point)),
            Self::Ink { strokes, width } => {
                let reach = width / 2.0 + tolerance;
                strokes.iter().any(|stroke| {
                    let single = stroke.first().map(|only| (*only, *only));
                    single
                        .into_iter()
                        .chain(stroke.windows(2).map(|pair| (pair[0], pair[1])))
                        .any(|(start, end)| distance_to_segment(point, start, end) <= reach)
                })
            }
            _ => self.area().is_some_and(|area| {
                PageRect {
                    left: area.left - tolerance,
                    top: area.top - tolerance,
                    right: area.right + tolerance,
                    bottom: area.bottom + tolerance,
                }
                .contains(point)
            }),
        }
    }

    pub(crate) fn is_drawable(&self) -> bool {
        let finite = |point: &PagePoint| {
            point.x.is_finite()
                && point.y.is_finite()
                && point.x.abs() < LARGEST_COORDINATE
                && point.y.abs() < LARGEST_COORDINATE
        };
        let proper = |area: &PageRect| {
            finite(&PagePoint {
                x: area.left,
                y: area.top,
            }) && finite(&PagePoint {
                x: area.right,
                y: area.bottom,
            }) && area.width() > 0.0
                && area.height() > 0.0
        };
        match self {
            Self::Markup { quads, .. } => {
                !quads.is_empty()
                    && quads
                        .iter()
                        .flat_map(Quad::corners)
                        .all(|point| finite(&point))
            }
            Self::Note { position } => finite(position),
            Self::Ink { strokes, width } => {
                strokes.iter().any(|stroke| !stroke.is_empty())
                    && strokes.iter().flatten().all(finite)
                    && (0.0..=LARGEST_STROKE_WIDTH).contains(width)
            }
            Self::Text(text) => {
                proper(&text.area) && (SMALLEST_TEXT..=LARGEST_TEXT).contains(&text.size)
            }
            Self::Picture { area, .. } => proper(area),
            Self::Unsupported { .. } => false,
        }
    }
}

pub const NOTE_SIZE: f32 = 20.0;
const LARGEST_COORDINATE: f32 = 1_000_000.0;
const LARGEST_STROKE_WIDTH: f32 = 1000.0;
const SMALLEST_TEXT: f32 = 1.0;
const LARGEST_TEXT: f32 = 1000.0;

const SAME_POSITION: f32 = 0.001;

impl TextBox {
    fn looks_like(&self, other: &Self) -> bool {
        self.text == other.text
            && self.font == other.font
            && self.size == other.size
            && self.alignment == other.alignment
    }
}

fn distance_to_segment(point: PagePoint, start: PagePoint, end: PagePoint) -> f32 {
    let (along_x, along_y) = (end.x - start.x, end.y - start.y);
    let length_squared = along_x * along_x + along_y * along_y;
    let share = if length_squared > 0.0 {
        (((point.x - start.x) * along_x + (point.y - start.y) * along_y) / length_squared)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    (start.x + share * along_x - point.x).hypot(start.y + share * along_y - point.y)
}

fn bounds_of(points: impl IntoIterator<Item = PagePoint>) -> Option<PageRect> {
    points
        .into_iter()
        .map(|point| PageRect::from_corners(point, point))
        .reduce(|bounds, point| bounds.union(&point))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> PageRect {
        PageRect {
            left: 10.0,
            top: 20.0,
            right: 50.0,
            bottom: 30.0,
        }
    }

    #[test]
    fn quads_know_their_inside() {
        let quad = Quad::from(area());
        assert!(quad.contains(PagePoint { x: 11.0, y: 21.0 }));
        assert!(!quad.contains(PagePoint { x: 9.0, y: 21.0 }));
        assert_eq!(quad.bounds(), Some(area()));
    }

    #[test]
    fn moving_shifts_every_point() {
        let content = AnnotationContent::highlight([area()]);
        let moved = content.moved(5.0, -5.0).area().unwrap();
        assert_eq!((moved.left, moved.top), (15.0, 15.0));
        assert_eq!((moved.right, moved.bottom), (55.0, 25.0));
    }

    #[test]
    fn refuses_impossible_geometry() {
        assert!(!AnnotationContent::highlight([]).is_drawable());
        let position = PagePoint {
            x: f32::NAN,
            y: 1.0,
        };
        assert!(!AnnotationContent::Note { position }.is_drawable());
        let strokes = vec![Vec::new()];
        assert!(
            !AnnotationContent::Ink {
                strokes,
                width: 1.0
            }
            .is_drawable()
        );
    }
}
