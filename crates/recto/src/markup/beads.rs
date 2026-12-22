use crate::chrome::{BUTTON, DOT_STEP_ACROSS, Shade};
use crate::markup::pen::Thickness;
use recto_edit::{AnnotationId, FieldId, FontFamily, MarkupStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bead {
    Shade(Shade),
    Line(MarkupStyle),
    Thickness(Thickness),
    Smaller,
    SizeValue,
    Larger,
    Family(FontFamily),
    Comment,
    Remove,
    Signature(usize),
    NewSignature,
    Gap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditControl {
    Tray(Bead),
    Bar(Bead),
    MarkSelection(MarkupStyle),
    Answer(usize),
    Strip,
    CloseStrip,
    Field(FieldId, usize),
    Choice(usize),
    Annotation(AnnotationId),
    ShowAnnotations,
    SignatureWay(usize),
    ClearSignature,
    ChooseSignaturePicture,
    RememberSignature,
    PlaceSignature,
    CancelSignature,
    ForgetSignature(usize),
}

pub const ROW_PADDING: f32 = 5.0;
const SIZE_WIDTH: f32 = 26.0;
const GAP: f32 = 8.0;
const DOTS_MARGIN: f32 = 4.5;
pub const SIGNATURE_WIDTH: f32 = 92.0;

impl Bead {
    pub fn width(self) -> f32 {
        match self {
            Self::Shade(Shade::Yellow | Shade::Blue) => DOT_STEP_ACROSS + DOTS_MARGIN,
            Self::Shade(_) => DOT_STEP_ACROSS,
            Self::SizeValue => SIZE_WIDTH,
            Self::Gap => GAP,
            Self::Signature(_) => SIGNATURE_WIDTH,
            _ => BUTTON,
        }
    }
}

pub fn row_width(beads: &[Bead]) -> f32 {
    ROW_PADDING * 2.0 + beads.iter().map(|bead| bead.width()).sum::<f32>()
}

pub const LETTER_SIZES: [f32; 14] = [
    8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0, 21.0, 24.0, 28.0, 36.0, 48.0, 72.0,
];

pub fn next_size(size: f32, larger: bool) -> f32 {
    let found = if larger {
        LETTER_SIZES.into_iter().find(|known| *known > size + 0.05)
    } else {
        LETTER_SIZES
            .into_iter()
            .rev()
            .find(|known| *known < size - 0.05)
    };
    found.unwrap_or(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letter_sizes_step_and_stop_at_the_ends() {
        assert_eq!(next_size(14.0, true), 16.0);
        assert_eq!(next_size(13.2, false), 12.0);
        assert_eq!(next_size(72.0, true), 72.0);
        assert_eq!(next_size(6.0, false), 6.0);
    }

    #[test]
    fn four_dots_are_as_wide_as_in_the_palette() {
        let dots: f32 = Shade::ALL
            .map(|shade| Bead::Shade(shade).width())
            .iter()
            .sum();
        assert_eq!(dots, crate::chrome::SHADES_WIDTH);
    }
}
