use crate::lettering::Script;
use kurbo::{Affine, BezPath};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

type Known = HashMap<(Script, u32), Option<Arc<BezPath>>>;

static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);

#[derive(Default)]
pub struct Pen(pub BezPath);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), f64::from(y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), f64::from(y)));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0
            .quad_to((f64::from(cx), f64::from(cy)), (f64::from(x), f64::from(y)));
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.curve_to(
            (f64::from(ax), f64::from(ay)),
            (f64::from(bx), f64::from(by)),
            (f64::from(x), f64::from(y)),
        );
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

fn drawn(script: Script, glyph: u32) -> Option<BezPath> {
    let font = FontRef::new(script.bytes()).ok()?;
    let units = font
        .metrics(Size::unscaled(), LocationRef::default())
        .units_per_em;
    let mut pen = Pen::default();
    let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
    font.outline_glyphs()
        .get(GlyphId::new(glyph))?
        .draw(settings, &mut pen)
        .ok()?;
    let scale = 1.0 / f64::from(units.max(1));
    Some(Affine::scale_non_uniform(scale, -scale) * pen.0)
}

pub fn outline(script: Script, glyph: u32) -> Option<Arc<BezPath>> {
    KNOWN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry((script, glyph))
        .or_insert_with(|| drawn(script, glyph).map(Arc::new))
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Shape as _;

    #[test]
    fn letters_stand_on_their_line() {
        let font = FontRef::new(Script::Sans.bytes()).expect("a font");
        let glyph = font.charmap().map('H').expect("a letter").to_u32();
        let bounds = outline(Script::Sans, glyph)
            .expect("an outline")
            .bounding_box();
        assert!(bounds.y1.abs() < 0.01 && bounds.y0 < -0.6 && bounds.y0 > -0.9);
        assert!(outline(Script::Sans, u32::MAX).is_none());
    }
}
