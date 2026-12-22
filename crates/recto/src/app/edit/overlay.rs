use super::Act;
use super::forms::paint_field_ring;
use super::objects::Grip;
use super::writing::Subject;
use crate::app::Recto;
use crate::app::pages::PageSheet;
use crate::edits::Look;
use crate::markup::inks::{DARK_INK, on_page};
use crate::markup::sweep::Span;
use crate::markup::tracing::{PageSpot, Placement, Stamps, paint_drawing};
use crate::patches::{Inks, Patches};
use crate::session::Picture;
use crate::theme::{Palette, faded};
use gpui::{
    App, BorderStyle, Bounds, BoxShadow, Corners, Entity, PathBuilder, Pixels, Window, fill, point,
    px, quad, size, transparent_black,
};
use recto_document::{PagePoint, PageRect};
use recto_edit::{AnnotationContent, Color, Drawing, MarkupStyle, NewAnnotation, Quad};
use std::cell::RefCell;
use std::rc::Rc;

const FRAME_AWAY: f32 = 5.0;
const FRAME_WIDTH: f32 = 1.5;
const FRAME_RADIUS: f32 = 4.0;
const GRIP: f32 = 10.0;

enum Layer {
    Highlight {
        quads: Vec<Quad>,
        color: Color,
        opacity: f32,
    },
    Drawing {
        drawing: Rc<Drawing>,
        offset: (f32, f32),
        drawn: f32,
        opacity: f32,
    },
    Copy {
        source: PageRect,
        offset: (f32, f32),
    },
    LiveStroke,
    Tint {
        area: PageRect,
        strength: f32,
    },
}

pub(super) enum Outline {
    Frame {
        area: PageRect,
        share: f32,
    },
    Grip {
        at: PagePoint,
        outward: (f32, f32),
        share: f32,
    },
    Field {
        area: PageRect,
        share: f32,
    },
    Box {
        area: PageRect,
    },
}

pub(in crate::app) struct PageOverlay {
    spot: PageSpot,
    mask: Bounds<Pixels>,
    pictures: Vec<(Bounds<Pixels>, Picture)>,
    layers: Vec<Layer>,
    outlines: Vec<Outline>,
}

impl Recto {
    pub(in crate::app) fn overlays(&self, sheets: &[PageSheet]) -> Vec<PageOverlay> {
        let dark = self.has_dark_pages();
        let Some(per_point) = self
            .current_tab()
            .and_then(super::super::Tab::reader)
            .map(|reader| reader.pixels_per_point() as f32)
        else {
            return Vec::new();
        };
        sheets
            .iter()
            .filter_map(|sheet| {
                let layers = self.layers_on(sheet.page);
                let outlines = self.outlines_on(sheet.page);
                (!layers.is_empty() || !outlines.is_empty()).then(|| PageOverlay {
                    spot: PageSpot {
                        origin: sheet.bounds.origin,
                        per_point,
                        dark,
                    },
                    mask: sheet.bounds,
                    pictures: sheet.pictures.clone(),
                    layers,
                    outlines,
                })
            })
            .collect()
    }

    fn layers_on(&self, page: usize) -> Vec<Layer> {
        let mut layers: Vec<Layer> = self
            .tints_on(page)
            .into_iter()
            .map(|tint| Layer::Tint {
                area: tint.area,
                strength: tint.strength,
            })
            .collect();
        if let Some(edits) = self.edits() {
            for held in edits.held_on(page) {
                match &held.look {
                    Look::Mark {
                        sweep,
                        style,
                        color,
                        opacity,
                    } => {
                        let quads = sweep.spans_on(page).map(|span| span.quad()).collect();
                        layers.extend(self.mark_layer(page, quads, *style, *color, *opacity));
                    }
                    Look::Drawing { drawing, drawn } => layers.push(Layer::Drawing {
                        drawing: drawing.clone(),
                        offset: (0.0, 0.0),
                        drawn: drawn.value(),
                        opacity: 1.0,
                    }),
                    Look::Copy { source, offset } => layers.push(Layer::Copy {
                        source: *source,
                        offset: *offset,
                    }),
                }
            }
        }
        if let Some(sweep) = &self.desk.marking {
            let quads: Vec<Quad> = sweep.spans_on(page).map(|span: Span| span.quad()).collect();
            let style = self.desk.style_of(self.tool);
            let color = self.desk.color_of(self.tool);
            layers.extend(self.mark_layer(page, quads, style, color, 1.0));
        }
        if let Some(Act::Stroke(stroke)) = &self.desk.act
            && stroke.page == page
        {
            layers.push(Layer::LiveStroke);
        }
        layers.extend(self.picked_layer(page));
        layers.extend(self.new_note_layer(page));
        layers
    }

    fn picked_layer(&self, page: usize) -> Option<Layer> {
        let picked = self
            .desk
            .picked
            .as_ref()
            .filter(|picked| picked.page == page)?;
        let is_being_written = self
            .desk
            .writing
            .as_ref()
            .is_some_and(|writing| matches!(writing.subject, Subject::Text(_)));
        if is_being_written {
            return None;
        }
        match &picked.drawing {
            Some(drawing) => Some(Layer::Drawing {
                drawing: drawing.clone(),
                offset: picked.offset,
                drawn: picked.drawn.value(),
                opacity: 1.0,
            }),
            None if picked.offset != (0.0, 0.0) => Some(Layer::Copy {
                source: picked.annotation.content.area()?,
                offset: picked.offset,
            }),
            None => None,
        }
    }

    fn new_note_layer(&self, page: usize) -> Option<Layer> {
        let note = self.new_note().filter(|note| note.page == page)?;
        let position = PagePoint {
            x: note.anchor.left,
            y: note.anchor.top,
        };
        let new =
            NewAnnotation::new(page, AnnotationContent::Note { position }).with_color(note.color);
        let drawing = self.edits()?.session().preview(&new)?;
        Some(Layer::Drawing {
            drawing: Rc::new(drawing),
            offset: (0.0, 0.0),
            drawn: 1.0,
            opacity: 1.0,
        })
    }

    fn outlines_on(&self, page: usize) -> Vec<Outline> {
        let mut outlines = Vec::new();
        if let Some((area, share)) = self.ring_on(page) {
            outlines.push(Outline::Field { area, share });
        }
        if let Some(Act::Place(placing)) = &self.desk.act {
            outlines.extend(self.box_being_drawn(placing, page));
        }
        let Some(picked) = self
            .desk
            .picked
            .as_ref()
            .filter(|picked| picked.page == page && !self.is_writing_text())
        else {
            return outlines;
        };
        let share = picked.share.value();
        for area in self.frames_of_picked() {
            outlines.push(Outline::Frame { area, share });
        }
        if let Some(area) = self.frames_of_picked().first() {
            outlines.extend(
                Grip::of(&picked.annotation)
                    .iter()
                    .map(|grip| Outline::Grip {
                        at: grip.place(*area),
                        outward: grip.outward(),
                        share,
                    }),
            );
        }
        outlines
    }

    fn mark_layer(
        &self,
        page: usize,
        quads: Vec<Quad>,
        style: MarkupStyle,
        color: Color,
        opacity: f32,
    ) -> Option<Layer> {
        if quads.is_empty() {
            return None;
        }
        if style == MarkupStyle::Highlight {
            return Some(Layer::Highlight {
                quads,
                color,
                opacity,
            });
        }
        let new = NewAnnotation::new(page, AnnotationContent::Markup { style, quads })
            .with_color(color)
            .with_opacity(opacity);
        let drawing = self.edits()?.session().preview(&new)?;
        Some(Layer::Drawing {
            drawing: Rc::new(drawing),
            offset: (0.0, 0.0),
            drawn: 1.0,
            opacity: 1.0,
        })
    }
}

fn is_level(quad: &Quad) -> bool {
    let straight = |from: PagePoint, to: PagePoint| {
        (from.x - to.x).abs() < 0.01 || (from.y - to.y).abs() < 0.01
    };
    straight(quad.top_left, quad.top_right) && straight(quad.top_left, quad.bottom_left)
}

pub(in crate::app) struct Easel {
    pub overlays: Vec<PageOverlay>,
    pub palette: Palette,
    pub stamps: Rc<RefCell<Stamps>>,
    pub app: Entity<Recto>,
}

impl Easel {
    pub fn paint(
        self,
        area: Bounds<Pixels>,
        patches: &mut Patches,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut stamps = self.stamps.borrow_mut();
        for overlay in &self.overlays {
            let mask = gpui::ContentMask {
                bounds: overlay.mask.intersect(&area),
            };
            window.with_content_mask(Some(mask), |window| {
                for layer in &overlay.layers {
                    self.paint_layer(layer, overlay, patches, &mut stamps, window, cx);
                }
            });
            for outline in &overlay.outlines {
                self.paint_outline(outline, overlay.spot, window);
            }
        }
        stamps.sweep(window, cx);
    }

    fn paint_layer(
        &self,
        layer: &Layer,
        overlay: &PageOverlay,
        patches: &mut Patches,
        stamps: &mut Stamps,
        window: &mut Window,
        cx: &mut App,
    ) {
        let spot = overlay.spot;
        match layer {
            Layer::Highlight {
                quads,
                color,
                opacity,
            } => {
                let inks = self.inks_of(*color, *opacity, spot.dark);
                for quad in quads {
                    let area = quad.bounds().filter(|_| is_level(quad));
                    let is_painted = area.is_some_and(|area| {
                        patches.paint(spot.window_area(area), &overlay.pictures, inks, window)
                    });
                    if !is_painted {
                        paint_quad(quad, spot, faded(inks.surface, 0.45), window);
                    }
                }
            }
            Layer::Drawing {
                drawing,
                offset,
                drawn,
                opacity,
            } => {
                let placement = Placement {
                    offset: *offset,
                    drawn: *drawn,
                    opacity: *opacity,
                    ..Placement::at_rest(spot)
                };
                paint_drawing(drawing, placement, stamps, window);
            }
            Layer::Copy { source, offset } => {
                let shift = point(px(offset.0 * spot.per_point), px(offset.1 * spot.per_point));
                let mut target = spot.window_area(*source);
                target.origin += shift;
                window.with_content_mask(
                    Some(gpui::ContentMask {
                        bounds: target.intersect(&window.content_mask().bounds),
                    }),
                    |window| {
                        window.paint_quad(fill(target, self.palette.paper));
                        for (place, picture) in &overlay.pictures {
                            let mut place = *place;
                            place.origin += shift;
                            let square = Corners::default();
                            let _ =
                                window.paint_image(place, place, square, picture.clone(), 0, false);
                        }
                    },
                );
            }
            Layer::Tint { area, strength } => {
                let bounds = spot.window_area(*area);
                let tint = faded(self.palette.accent, *strength);
                window.paint_quad(fill(bounds, tint).corner_radii(px(3.0)));
            }
            Layer::LiveStroke => self.app.clone().update(cx, |app, _| {
                let Some(mut act) = app.desk.act.take() else {
                    return;
                };
                if let Act::Stroke(stroke) = &mut act {
                    stroke.paint(spot, window);
                }
                app.desk.act = Some(act);
            }),
        }
    }

    fn paint_outline(&self, outline: &Outline, spot: PageSpot, window: &mut Window) {
        let palette = &self.palette;
        match outline {
            Outline::Frame { area, share } => {
                let away = FRAME_AWAY + (1.0 - share) * 4.0;
                window.paint_quad(quad(
                    spot.window_area(*area).dilate(px(away)),
                    Corners::all(px(FRAME_RADIUS)),
                    transparent_black(),
                    px(FRAME_WIDTH),
                    faded(palette.accent, *share),
                    BorderStyle::Solid,
                ));
            }
            Outline::Grip { at, outward, share } => {
                let center = spot.window_point(at.x, at.y)
                    + point(px(outward.0 * FRAME_AWAY), px(outward.1 * FRAME_AWAY));
                let radius = px(GRIP / 2.0 * (0.6 + 0.4 * share));
                let bounds = Bounds {
                    origin: center - point(radius, radius),
                    size: size(radius * 2.0, radius * 2.0),
                };
                window.paint_drop_shadows(
                    bounds,
                    Corners::all(radius),
                    &[
                        BoxShadow::new(px(0.0), px(1.0), faded(palette.shade, *share))
                            .blur_radius(px(2.0)),
                    ],
                );
                window.paint_quad(quad(
                    bounds,
                    Corners::all(radius),
                    faded(gpui::rgb(0xffffff), *share),
                    px(FRAME_WIDTH),
                    faded(palette.accent, *share),
                    BorderStyle::Solid,
                ));
            }
            Outline::Field { area, share } => {
                paint_field_ring(spot.window_area(*area), *share, palette, window);
            }
            Outline::Box { area } => {
                window.paint_quad(quad(
                    spot.window_area(*area),
                    Corners::all(px(FRAME_RADIUS)),
                    faded(palette.accent, 0.06),
                    px(1.0),
                    faded(palette.accent, 0.7),
                    BorderStyle::Solid,
                ));
            }
        }
    }

    fn inks_of(&self, color: Color, opacity: f32, dark: bool) -> Inks {
        let (paper, ink) = if dark {
            let ink = gpui::rgb(
                u32::from(DARK_INK.red) << 16
                    | u32::from(DARK_INK.green) << 8
                    | u32::from(DARK_INK.blue),
            );
            (crate::theme::DARK.paper, ink)
        } else {
            (gpui::rgb(0xffffff), gpui::rgb(0x000000))
        };
        let surface = on_page(color, dark);
        Inks {
            paper,
            ink,
            surface: crate::theme::blend(paper, surface, opacity),
            text: ink,
        }
    }
}

fn paint_quad(quad: &Quad, spot: PageSpot, color: gpui::Hsla, window: &mut Window) {
    let mut outline = PathBuilder::fill();
    let at = |point: PagePoint| spot.window_point(point.x, point.y);
    outline.move_to(at(quad.top_left));
    outline.line_to(at(quad.top_right));
    outline.line_to(at(quad.bottom_right));
    outline.line_to(at(quad.bottom_left));
    outline.close();
    if let Ok(path) = outline.build() {
        window.paint_path(path, color);
    }
}
