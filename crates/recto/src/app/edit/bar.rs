use super::writing::{Subject, script_of};
use crate::app::frame::Scene;
use crate::app::parts::{Surface, Touchable, arriving_opacity, glass, place, snapped};
use crate::app::{Recto, Tab};
use crate::chrome::{
    BAR_HEIGHT, BUTTON, DOT, HALO, Mode, PALETTE_GAP, PALETTE_PADDING, Rect, Shade, Slot, Tool,
    Zone, stagger,
};
use crate::controls::Control;
use crate::glass::{Backdrop, denser};
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering};
use crate::markup::beads::{Bead, EditControl, ROW_PADDING, next_size, row_width};
use crate::markup::inks::{Inkwell, on_page};
use crate::markup::pen::Thickness;
use crate::markup::pens::Letters;
use crate::motion::{Beat, Spring, unit};
use crate::theme::{Palette, blend, faded, laid_over};
use gpui::{
    AnyElement, BorderStyle, Bounds, Context, Corners, Pixels, Point, Rgba, Role, SharedString,
    Toggled, Window, fill, point, prelude::*, px, quad, size, transparent_black,
};
use recto_edit::{Annotation, AnnotationContent, FontFamily, MarkupStyle};
use std::rc::Rc;

const ROW_HEIGHT: f32 = 42.0;
const ROW_FROST: f32 = 0.41;
const TRAY_AWAY: f32 = 8.0;
const TRAY_STAGGER: f32 = 0.09;
const SWITCHING_FROM: f32 = 0.22;
const FORMER_GONE: f32 = 0.55;
const BAR_ABOVE: f32 = 52.0;
const BAR_BELOW: f32 = 12.0;
const BAR_LOWEST: f32 = 64.0;
const EDGE: f32 = 10.0;
const SAMPLE_LETTERS: f32 = 15.0;
const HALO_WIDTH: f32 = 2.0;
const FORGET: f32 = 17.0;

pub(crate) struct Tray {
    pub tool: Tool,
    former: Option<Tool>,
    pub is_open: bool,
    share: Spring,
    content: Spring,
    width: Spring,
    along: Spring,
}

impl Default for Tray {
    fn default() -> Self {
        Self {
            tool: Tool::Draw,
            former: None,
            is_open: false,
            share: Spring::share(0.0, 0.26),
            content: Spring::share(0.0, 0.42),
            width: Spring::pixels(BUTTON, 0.34),
            along: Spring::pixels(0.0, 0.34),
        }
    }
}

impl Tray {
    pub fn is_visible(&self) -> bool {
        self.share.value() > 0.01
    }

    pub fn toggle(&mut self, tool: Tool, has_options: bool) {
        let was_same = self.tool == tool;
        if !has_options || (was_same && self.is_open) {
            self.is_open = false;
            return;
        }
        if !was_same {
            self.former = self.is_visible().then_some(self.tool);
            self.content.jump(if self.former.is_some() {
                SWITCHING_FROM
            } else {
                0.0
            });
        }
        self.tool = tool;
        self.is_open = true;
    }

    fn aim(&mut self, width: f32, along: f32) {
        let share = if self.is_open { 1.0 } else { 0.0 };
        if self.share.value() < 0.02 && self.is_open {
            self.along.jump(along);
            self.width.jump(BUTTON);
        }
        self.share.aim(share);
        self.content.aim(share);
        self.width.aim(if self.is_open { width } else { BUTTON });
        self.along.aim(along);
    }

    fn advance(&mut self, beat: Beat) -> bool {
        let mut moving = self.share.advance(beat.for_fading());
        moving |= self.content.advance(beat);
        moving |= self.width.advance(beat);
        moving |= self.along.advance(beat);
        moving
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Worn {
    shade: Option<Shade>,
    letters: Option<(FontFamily, f32)>,
    thickness: Option<Thickness>,
    has_comment: bool,
}

pub(crate) struct Bar {
    beads: Vec<Bead>,
    worn: Worn,
    anchor: Rect,
    pub is_open: bool,
    share: Spring,
    halo: Spring,
    inkwell: Inkwell,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            beads: Vec::new(),
            worn: Worn::default(),
            anchor: Rect::new(0.0, 0.0, 0.0, 0.0),
            is_open: false,
            share: Spring::share(0.0, 0.26),
            halo: Spring::share(0.0, 0.32),
            inkwell: Inkwell::Marker,
        }
    }
}

impl Bar {
    pub fn is_visible(&self) -> bool {
        self.share.value() > 0.01
    }

    fn advance(&mut self, beat: Beat) -> bool {
        let mut moving = self.share.advance(beat.for_fading());
        moving |= self.halo.advance(beat);
        moving
    }
}

pub(super) type Painter = Box<dyn FnOnce(Bounds<Pixels>, &mut Window)>;

#[derive(Clone, Copy)]
struct RowLook {
    scale: f32,
    share: f32,
    stagger: f32,
    live: bool,
    inkwell: Inkwell,
    zone: Zone,
}

pub(super) fn beads_of_tool(tool: Tool, signatures: usize) -> Vec<Bead> {
    match tool {
        Tool::Underline => [
            MarkupStyle::Underline,
            MarkupStyle::StrikeOut,
            MarkupStyle::Squiggly,
        ]
        .map(Bead::Line)
        .to_vec(),
        Tool::Draw => Thickness::ALL.map(Bead::Thickness).to_vec(),
        Tool::Signature if signatures > 0 => (0..signatures)
            .map(Bead::Signature)
            .chain([Bead::NewSignature])
            .collect(),
        _ => Vec::new(),
    }
}

fn beads_of(annotation: &Annotation) -> Vec<Bead> {
    let abilities = annotation.abilities;
    let mut beads = Vec::new();
    let is_picture = matches!(annotation.content, AnnotationContent::Picture { .. });
    if abilities.can_restyle && !is_picture {
        beads.extend(Shade::ALL.map(Bead::Shade));
        match annotation.content {
            AnnotationContent::Ink { .. } => {
                beads.extend(Thickness::ALL.map(Bead::Thickness));
            }
            AnnotationContent::Text(_) => beads.extend(LETTER_BEADS),
            _ => {}
        }
    }
    let is_note = matches!(annotation.content, AnnotationContent::Note { .. });
    if abilities.can_comment && !is_note {
        beads.push(Bead::Comment);
    }
    if abilities.can_remove {
        beads.push(Bead::Remove);
    }
    beads
}

const LETTER_BEADS: [Bead; 7] = [
    Bead::Smaller,
    Bead::SizeValue,
    Bead::Larger,
    Bead::Gap,
    Bead::Family(FontFamily::Sans),
    Bead::Family(FontFamily::Serif),
    Bead::Family(FontFamily::Monospace),
];

pub(in crate::app) fn icon_of_line(style: MarkupStyle) -> Icon {
    match style {
        MarkupStyle::Highlight => Icon::Highlighter,
        MarkupStyle::Underline => Icon::Underline,
        MarkupStyle::StrikeOut => Icon::StrikeOut,
        MarkupStyle::Squiggly => Icon::Squiggly,
    }
}

pub(in crate::app) fn sample_width(thickness: Thickness) -> f32 {
    match thickness {
        Thickness::Thin => 1.05,
        Thickness::Medium => 1.9,
        Thickness::Thick => 3.6,
    }
}

impl Recto {
    pub(in crate::app) fn name_of_line(&self, style: MarkupStyle) -> &'static str {
        match style {
            MarkupStyle::Highlight => self.texts.annotate_highlight(),
            MarkupStyle::Underline => self.texts.annotate_underline(),
            MarkupStyle::StrikeOut => self.texts.annotate_strike_out(),
            MarkupStyle::Squiggly => self.texts.annotate_squiggly(),
        }
    }

    pub(in crate::app) fn name_of_ink(&self, inkwell: Inkwell, shade: Shade) -> &'static str {
        match (inkwell, shade) {
            (Inkwell::Marker, _) => self.name_of_shade(shade),
            (Inkwell::Pen, Shade::Yellow) => self.texts.color_black(),
            (Inkwell::Pen, Shade::Green) => self.texts.color_green(),
            (Inkwell::Pen, Shade::Pink) => self.texts.color_red(),
            (Inkwell::Pen, Shade::Blue) => self.texts.color_blue(),
        }
    }

    pub(in crate::app) fn color_of_dot(
        &self,
        inkwell: Inkwell,
        shade: Shade,
        palette: &Palette,
    ) -> Rgba {
        match inkwell {
            Inkwell::Marker => palette.dots[shade.index()],
            Inkwell::Pen => on_page(inkwell.color(shade), self.has_dark_pages()),
        }
    }

    pub(in crate::app) fn color_of_palette_dot(&self, shade: Shade, palette: &Palette) -> Rgba {
        blend(
            self.color_of_dot(Inkwell::Marker, shade, palette),
            self.color_of_dot(Inkwell::Pen, shade, palette),
            self.desk.inkwell.value(),
        )
    }

    pub(in crate::app) fn close_tray(&mut self, cx: &mut Context<Self>) -> bool {
        let was_open = std::mem::take(&mut self.desk.tray.is_open);
        if was_open {
            cx.notify();
        }
        was_open
    }

    fn anchor_of_bar(&self) -> Option<Rect> {
        if let Some(writing) = &self.desk.writing
            && let Subject::Text(draft) = &writing.subject
        {
            return self.room_rect(draft.page, draft.area);
        }
        let page = self.desk.picked.as_ref()?.page;
        let frames = self.frames_of_picked();
        let height = self
            .current_tab()
            .and_then(Tab::reader)?
            .viewport
            .frame()
            .height as f32;
        let shown = frames
            .iter()
            .filter_map(|frame| self.room_rect(page, *frame))
            .find(|frame| frame.bottom() > 0.0 && frame.y < height);
        shown.or_else(|| self.room_rect(page, *frames.first()?))
    }

    fn beads_of_bar(&self) -> Vec<Bead> {
        if self.is_writing_text() {
            let mut beads = Shade::ALL.map(Bead::Shade).to_vec();
            beads.extend(LETTER_BEADS);
            beads.push(Bead::Remove);
            return beads;
        }
        self.picked_annotation().map(beads_of).unwrap_or_default()
    }

    pub(super) fn chosen_shade(&self) -> Option<Shade> {
        if let Some(writing) = &self.desk.writing
            && let Subject::Text(draft) = &writing.subject
        {
            return Inkwell::Pen.shade_of(draft.color);
        }
        let annotation = self.picked_annotation()?;
        Inkwell::of_content(&annotation.content).shade_of(annotation.color)
    }

    fn letters_in_use(&self) -> Option<(FontFamily, f32)> {
        if let Some(writing) = &self.desk.writing
            && let Subject::Text(draft) = &writing.subject
        {
            return Some((draft.family, draft.size));
        }
        match &self.picked_annotation()?.content {
            AnnotationContent::Text(text) => Some((text.font, text.size)),
            _ => None,
        }
    }

    fn worn_by_object(&self) -> Worn {
        let thickness = match self.desk.picked_content() {
            Some(AnnotationContent::Ink { width, .. }) => Thickness::of_width(*width),
            _ => None,
        };
        Worn {
            shade: self.chosen_shade(),
            letters: self.letters_in_use(),
            thickness,
            has_comment: self
                .picked_annotation()
                .is_some_and(|annotation| !annotation.comment.is_empty()),
        }
    }

    pub(super) fn settle_rows(&mut self, beat: Beat, window: &Window) -> bool {
        let is_shaping = self.desk.act.as_ref().is_some_and(super::Act::is_shaping);
        let is_scrolling = self
            .current_tab()
            .and_then(Tab::reader)
            .is_some_and(|reader| reader.viewport.is_moving());
        let is_noting = self.desk.card.is_some() && self.new_note().is_some();
        let is_appearing = self
            .desk
            .picked
            .as_ref()
            .is_some_and(|picked| picked.drawn.is_moving());
        let beads = self.beads_of_bar();
        let anchor = self.anchor_of_bar();
        let is_open = anchor.is_some()
            && !beads.is_empty()
            && !is_shaping
            && !is_scrolling
            && !is_noting
            && !is_appearing
            && self.mode != Mode::Search;
        let worn = self.worn_by_object();
        let inkwell = self
            .picked_annotation()
            .filter(|_| !self.is_writing_text())
            .map_or(Inkwell::Pen, |annotation| {
                Inkwell::of_content(&annotation.content)
            });
        let bar = &mut self.desk.bar;
        bar.is_open = is_open;
        if is_open {
            bar.beads = beads;
            bar.worn = worn;
            bar.inkwell = inkwell;
            if let Some(anchor) = anchor {
                bar.anchor = anchor;
            }
        }
        bar.share.aim(if is_open { 1.0 } else { 0.0 });
        if let Some(shade) = worn.shade {
            let goal = shade.index() as f32;
            if bar.share.value() < 0.05 {
                bar.halo.jump(goal);
            } else {
                bar.halo.aim(goal);
            }
        }
        let mut moving = bar.advance(beat);
        moving |= self.settle_tray(beat, window);
        let is_pen = Inkwell::of_tool(self.tool) == Inkwell::Pen;
        self.desk.inkwell.aim(if is_pen { 1.0 } else { 0.0 });
        moving |= self.desk.inkwell.advance(beat.for_fading());
        moving
    }

    fn settle_tray(&mut self, beat: Beat, window: &Window) -> bool {
        let width_of_window = self.room(window).width;
        if self.mode != Mode::Markup {
            self.desk.tray.is_open = false;
        }
        let tool = self.desk.tray.tool;
        let position = Tool::ALL.iter().position(|known| *known == tool);
        let along = if self.is_wide() {
            let kit = self.chrome.kit.bounds();
            let index = position.unwrap_or_default() as f32;
            kit.y + PALETTE_PADDING + index * (BUTTON + PALETTE_GAP) + BUTTON / 2.0
        } else {
            let from_right = self
                .chrome
                .row
                .center_from_right(Slot::Tool(tool))
                .unwrap_or_default();
            width_of_window - crate::chrome::BAR_PADDING - from_right
        };
        let width = row_width(&beads_of_tool(tool, self.desk.signatures.len()));
        self.desk.tray.aim(width, along);
        self.desk.tray.advance(beat)
    }

    pub(super) fn tray_place(&self, scene: &Scene) -> Rect {
        let tray = &self.desk.tray;
        let width = tray.width.value().max(BUTTON);
        if self.is_wide() {
            let kit = self.chrome.kit.bounds();
            let right = kit.x - TRAY_AWAY;
            return Rect::new(
                right - width,
                tray.along.value() - ROW_HEIGHT / 2.0,
                width,
                ROW_HEIGHT,
            );
        }
        let left = (tray.along.value() - width / 2.0)
            .clamp(EDGE, (scene.room.width - width - EDGE).max(EDGE));
        Rect::new(left, BAR_HEIGHT + TRAY_AWAY, width, ROW_HEIGHT)
    }

    fn bar_place(&self, scene: &Scene) -> (Rect, bool) {
        let bar = &self.desk.bar;
        let width = row_width(&bar.beads);
        let anchor = bar.anchor;
        let left = (anchor.x + anchor.width.min(320.0) / 2.0 - width / 2.0)
            .clamp(EDGE, (scene.room.width - width - EDGE).max(EDGE));
        let is_above = anchor.y - BAR_ABOVE > BAR_LOWEST;
        let top = if is_above {
            (anchor.y - BAR_ABOVE).min(scene.room.height - ROW_HEIGHT - EDGE)
        } else {
            (anchor.bottom() + BAR_BELOW).clamp(
                BAR_LOWEST,
                (scene.room.height - ROW_HEIGHT - EDGE).max(BAR_LOWEST),
            )
        };
        (Rect::new(left, top, width, ROW_HEIGHT), is_above)
    }

    pub(super) fn glass_of_rows(&self, scene: &Scene) -> Vec<Rect> {
        let mut places = Vec::new();
        if self.desk.tray.is_visible() || self.desk.tray.is_open {
            let place = self.tray_place(scene);
            let width = row_width(&beads_of_tool(
                self.desk.tray.tool,
                self.desk.signatures.len(),
            ));
            places.push(Rect::new(
                place.right() - width.max(place.width),
                place.y,
                width.max(place.width),
                place.height,
            ));
        }
        if self.desk.bar.is_visible() || self.desk.bar.is_open {
            places.push(self.bar_place(scene).0);
        }
        places
    }

    pub(super) fn tray(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.desk.tray.is_visible() || scene.away >= 0.995 {
            return None;
        }
        let tool = self.desk.tray.tool;
        let beads = beads_of_tool(tool, self.desk.signatures.len());
        let bounds = snapped(self.tray_place(scene), window);
        let opacity = unit(self.desk.tray.share.value() * 2.2);
        let look = RowLook {
            scale: 1.0,
            share: self.desk.tray.content.value(),
            stagger: TRAY_STAGGER,
            live: self.desk.tray.is_open,
            inkwell: Inkwell::of_tool(tool),
            zone: Zone::Palette,
        };
        let natural = row_width(&beads);
        let shift = if self.is_wide() {
            bounds.width - natural
        } else {
            (bounds.width - natural) / 2.0
        };
        let row = self.row(&beads, EditControl::Tray, look, scene.palette, window, cx);
        let leaving = unit((FORMER_GONE - look.share) / (FORMER_GONE - SWITCHING_FROM));
        let former = self
            .desk
            .tray
            .former
            .filter(|_| leaving > 0.0)
            .map(|former| {
                let beads = beads_of_tool(former, self.desk.signatures.len());
                let look = RowLook {
                    share: 1.0,
                    stagger: 0.0,
                    live: false,
                    inkwell: Inkwell::of_tool(former),
                    ..look
                };
                let width = row_width(&beads);
                let row = self.row(&beads, EditControl::Tray, look, scene.palette, window, cx);
                let shift = if self.is_wide() {
                    bounds.width - width
                } else {
                    (bounds.width - width) / 2.0
                };
                place(Rect::new(shift, 0.0, width, ROW_HEIGHT))
                    .opacity(leaving)
                    .children(row)
            });
        let radius = ROW_HEIGHT / 2.0;
        let surface =
            Surface::round(radius, denser(self.preferences.frost, ROW_FROST)).appearing(opacity);
        Some(
            place(bounds)
                .id("tray")
                .role(Role::Toolbar)
                .aria_label(self.name_of(tool))
                .opacity(opacity)
                .occlude()
                .child(glass(
                    &self.desk.panes.tray,
                    surface,
                    backdrop,
                    scene.palette,
                ))
                .child(
                    place(Rect::new(0.0, 0.0, bounds.width, bounds.height))
                        .overflow_hidden()
                        .children(former)
                        .child(place(Rect::new(shift, 0.0, natural, ROW_HEIGHT)).children(row)),
                )
                .into_any_element(),
        )
    }

    pub(super) fn object_bar(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let share = self.desk.bar.share.value();
        if share < 0.02 {
            return None;
        }
        let (goal, is_above) = self.bar_place(scene);
        let beads = self.desk.bar.beads.clone();
        let (scale, drift) = if self.still {
            (1.0, 0.0)
        } else {
            (0.88 + 0.12 * share, (1.0 - share) * 6.0)
        };
        let bounds = snapped(
            Rect::new(
                goal.x + goal.width * (1.0 - scale) / 2.0,
                goal.y
                    + drift
                    + if is_above {
                        ROW_HEIGHT * (1.0 - scale)
                    } else {
                        0.0
                    },
                goal.width * scale,
                ROW_HEIGHT * scale,
            ),
            window,
        );
        let look = RowLook {
            scale,
            share: 1.0,
            stagger: 0.0,
            live: self.desk.bar.is_open,
            inkwell: self.desk.bar.inkwell,
            zone: Zone::Palette,
        };
        let opacity = unit(share * 1.4);
        let halo = self
            .desk
            .bar
            .worn
            .shade
            .filter(|_| matches!(beads.first(), Some(Bead::Shade(_))))
            .map(|_| self.desk.bar.halo.value());
        let row = self.row(&beads, EditControl::Bar, look, scene.palette, window, cx);
        let palette = scene.palette;
        let ring = halo.map(|halo| {
            let center = ROW_PADDING + Bead::Shade(Shade::Yellow).width()
                - crate::chrome::DOT_STEP_ACROSS / 2.0
                + halo * crate::chrome::DOT_STEP_ACROSS;
            crate::app::parts::drawing(move |bounds, window, _| {
                paint_halo(
                    bounds.origin
                        + point(px(center * scale), px(bounds.size.height.as_f32() / 2.0)),
                    scale,
                    &palette,
                    window,
                );
            })
        });
        let surface = Surface::round(
            ROW_HEIGHT / 2.0 * scale,
            denser(self.preferences.frost, ROW_FROST),
        )
        .appearing(opacity);
        Some(
            place(bounds)
                .id("object-bar")
                .role(Role::Toolbar)
                .aria_label(self.texts.annotate_tools())
                .opacity(opacity)
                .occlude()
                .child(glass(&self.desk.panes.bar, surface, backdrop, palette))
                .children(ring)
                .children(row)
                .into_any_element(),
        )
    }

    fn name_of_bead(&self, bead: Bead, inkwell: Inkwell) -> SharedString {
        let texts = self.texts;
        match bead {
            Bead::Shade(shade) => self.name_of_ink(inkwell, shade).into(),
            Bead::Line(style) => self.name_of_line(style).into(),
            Bead::Thickness(Thickness::Thin) => texts.annotate_thin().into(),
            Bead::Thickness(Thickness::Medium) => texts.annotate_medium().into(),
            Bead::Thickness(Thickness::Thick) => texts.annotate_thick().into(),
            Bead::Smaller => texts.annotate_smaller_text().into(),
            Bead::Larger => texts.annotate_larger_text().into(),
            Bead::SizeValue => texts.annotate_text_size().into(),
            Bead::Family(FontFamily::Sans) => texts.annotate_font_sans().into(),
            Bead::Family(FontFamily::Serif) => texts.annotate_font_serif().into(),
            Bead::Family(FontFamily::Monospace) => texts.annotate_font_mono().into(),
            Bead::Comment => {
                if self.desk.bar.worn.has_comment {
                    texts.note_edit().into()
                } else {
                    texts.note_add().into()
                }
            }
            Bead::Remove => texts.edit_delete().into(),
            Bead::Signature(_) => texts.annotate_signature().into(),
            Bead::NewSignature => texts.signature_new().into(),
            Bead::Gap => SharedString::default(),
        }
    }

    fn size_on_bar(&self) -> String {
        let size = self.desk.bar.worn.letters.map_or(0.0, |(_, size)| size);
        if (size - size.round()).abs() < 0.05 {
            format!("{size:.0}")
        } else {
            format!("{size:.1}")
        }
    }

    fn is_chosen(&self, bead: Bead, is_tray: bool) -> bool {
        let worn = self.desk.bar.worn;
        match bead {
            Bead::Line(style) => self.desk.line == style,
            Bead::Thickness(thickness) if is_tray => self.desk.thickness == thickness,
            Bead::Thickness(thickness) => worn.thickness == Some(thickness),
            Bead::Family(family) => worn.letters.is_some_and(|(own, _)| own == family),
            Bead::Signature(index) => self.desk.signature == Some(index),
            Bead::Shade(shade) => worn.shade == Some(shade),
            _ => false,
        }
    }

    fn row(
        &mut self,
        beads: &[Bead],
        control: impl Fn(Bead) -> EditControl,
        look: RowLook,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut elements = Vec::new();
        let mut x = ROW_PADDING;
        for (index, bead) in beads.iter().copied().enumerate() {
            let width = bead.width();
            let left = x;
            x += width;
            if bead == Bead::Gap {
                continue;
            }
            let share = if look.stagger > 0.0 {
                stagger(look.share, index, look.stagger)
            } else {
                look.share
            };
            let rect = Rect::new(
                left * look.scale,
                (ROW_HEIGHT - BUTTON) / 2.0 * look.scale,
                width * look.scale,
                BUTTON * look.scale,
            );
            let is_tray = matches!(control(bead), EditControl::Tray(_));
            let chosen = self.is_chosen(bead, is_tray);
            let is_dot = matches!(bead, Bead::Shade(_));
            let what = Touchable {
                rect,
                radius: BUTTON / 2.0 * look.scale,
                glow: !is_dot && bead != Bead::SizeValue,
                tip: bead != Bead::SizeValue,
                role: if is_dot {
                    Role::RadioButton
                } else {
                    Role::Button
                },
                ..Touchable::round(
                    Control::Edit(control(bead)),
                    self.name_of_bead(bead, look.inkwell),
                    0.0,
                    0.0,
                )
            }
            .arriving(share, look.live && bead != Bead::SizeValue)
            .within(look.zone);
            let paint = self.bead_painter(bead, chosen, share, look, palette, window);
            let element = self.touchable(
                what,
                move |bounds, _, window, _| paint(bounds, window),
                window,
                cx,
            );
            let toggles = !matches!(
                bead,
                Bead::Smaller | Bead::Larger | Bead::Comment | Bead::Remove | Bead::NewSignature
            );
            elements.push(if bead == Bead::SizeValue {
                element
                    .role(Role::Status)
                    .aria_label(self.texts.annotate_text_size())
                    .aria_value(self.size_on_bar())
                    .into_any_element()
            } else if toggles && look.live {
                element
                    .aria_toggled(if chosen {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .into_any_element()
            } else {
                element.into_any_element()
            });
            if is_tray && let Bead::Signature(kept) = bead {
                let area = Rect::new(left + width - FORGET + 2.0, 2.0, FORGET, FORGET);
                let live = look.live && share > 0.9;
                elements.push(self.forget_button(kept, bead, area, live, palette, window, cx));
            }
        }
        elements
    }

    #[expect(clippy::too_many_arguments, reason = "one part of the row")]
    fn forget_button(
        &mut self,
        index: usize,
        bead: Bead,
        area: Rect,
        live: bool,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let control = Control::Edit(EditControl::ForgetSignature(index));
        let over = self
            .controls
            .warmth(control)
            .max(self.controls.warmth(Control::Edit(EditControl::Tray(bead))));
        let what = Touchable {
            rect: area,
            radius: FORGET / 2.0,
            glow: false,
            ..Touchable::round(control, self.texts.signature_forget(), 0.0, 0.0)
        }
        .arriving(1.0, live)
        .within(Zone::Palette);
        self.touchable(
            what,
            move |bounds, feel, window, _| {
                let shown = over.max(if feel.focused { 1.0 } else { 0.0 });
                let ground = laid_over(palette.press, palette.tint);
                window
                    .paint_quad(fill(bounds, faded(ground, shown)).corner_radii(px(FORGET / 2.0)));
                Stamp {
                    scale: 0.5,
                    opacity: shown,
                    width: Some(2.4),
                    ..Stamp::new(Icon::Close, laid_over(palette.ink, palette.tint))
                }
                .paint(bounds.center(), window);
            },
            window,
            cx,
        )
        .into_any_element()
    }

    fn bead_painter(
        &self,
        bead: Bead,
        chosen: bool,
        share: f32,
        look: RowLook,
        palette: Palette,
        window: &Window,
    ) -> Painter {
        let color = if chosen {
            palette.accent
        } else {
            laid_over(palette.ink, palette.tint)
        };
        let scale = look.scale * (0.7 + 0.3 * share);
        let opacity = arriving_opacity(share);
        let stamp = |icon: Icon, width: Option<f32>, size: f32| {
            let stamp = Stamp {
                flow: share,
                scale: scale * size,
                opacity,
                width,
                ..Stamp::new(icon, color)
            };
            Box::new(move |bounds: Bounds<Pixels>, window: &mut Window| {
                stamp.paint(bounds.center(), window);
            })
        };
        match bead {
            Bead::Shade(shade) => {
                let dot = self.color_of_dot(look.inkwell, shade, &palette);
                let shift = match shade {
                    Shade::Yellow => 2.25,
                    Shade::Blue => -2.25,
                    _ => 0.0,
                };
                Box::new(move |bounds, window| {
                    let center = bounds.center() + point(px(shift * look.scale), px(0.0));
                    paint_ink_dot(center, look.scale, share, dot, &palette, window);
                })
            }
            Bead::Line(style) => stamp(icon_of_line(style), None, 1.0),
            Bead::Thickness(thickness) => stamp(Icon::Draw, Some(sample_width(thickness)), 1.0),
            Bead::Smaller => stamp(Icon::Minus, None, 0.86),
            Bead::Larger => stamp(Icon::Plus, None, 0.86),
            Bead::Comment => stamp(Icon::Note, None, 1.0),
            Bead::Remove => stamp(Icon::Trash, None, 1.0),
            Bead::NewSignature => stamp(Icon::Plus, None, 1.0),
            Bead::SizeValue => {
                let text = Lettering::shape(self.size_on_bar(), Face::NUMBER, window);
                let ink = Ink::new(palette.ink).scaled(look.scale).at(opacity);
                Box::new(move |bounds, window| {
                    let left = bounds.center().x - px(text.width() * look.scale / 2.0);
                    text.paint(left, bounds.center().y, ink, window);
                })
            }
            Bead::Family(family) => {
                let text = Lettering::written(
                    "Aa",
                    script_of(family),
                    SAMPLE_LETTERS * look.scale,
                    window,
                );
                Box::new(move |bounds, window| {
                    let left = bounds.center().x - px(text.width() / 2.0);
                    let baseline = bounds.center().y + px(SAMPLE_LETTERS * look.scale * 0.35);
                    text.paint_on(left, baseline, faded(color, opacity), window);
                })
            }
            Bead::Signature(index) => {
                let painter = self.signature_painter(index, color, opacity);
                Box::new(move |bounds, window| {
                    if chosen {
                        window.paint_quad(
                            fill(bounds, faded(palette.press, 0.7)).corner_radii(px(BUTTON / 2.0)),
                        );
                    }
                    painter(bounds, window);
                })
            }
            Bead::Gap => Box::new(|_, _| ()),
        }
    }

    pub(super) fn press_bead(
        &mut self,
        bead: Bead,
        is_tray: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match bead {
            Bead::Shade(shade) => self.recolor_object(shade, window, cx),
            Bead::Line(style) => {
                self.choose_line(style, cx);
                self.close_tray(cx);
            }
            Bead::Thickness(thickness) if is_tray => {
                self.choose_thickness(thickness, cx);
                self.close_tray(cx);
            }
            Bead::Thickness(thickness) => self.restyle_picked(
                |annotation| {
                    if let AnnotationContent::Ink { width, .. } = &mut annotation.content {
                        *width = thickness.points();
                    }
                },
                cx,
            ),
            Bead::Smaller | Bead::Larger => {
                let larger = bead == Bead::Larger;
                self.change_letters(|_, size| *size = next_size(*size, larger), window, cx);
            }
            Bead::Family(chosen) => {
                self.change_letters(|family, _| *family = chosen, window, cx);
            }
            Bead::Comment if self.is_writing() => self.finish_writing(window, cx),
            Bead::Comment => {
                if let Some(annotation) = self.picked_annotation().cloned() {
                    self.open_card(&annotation, window, cx);
                }
            }
            Bead::Remove => {
                self.discard_writing(window, cx);
                self.remove_picked(cx);
                self.focus.focus(window, cx);
            }
            Bead::Signature(index) => {
                self.desk.signature = Some(index);
                self.close_tray(cx);
            }
            Bead::NewSignature => self.open_signing(window, cx),
            Bead::SizeValue | Bead::Gap => {}
        }
        cx.notify();
    }

    pub(in crate::app) fn recolor_object(
        &mut self,
        shade: Shade,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let pen = Inkwell::Pen.color(shade);
        if self.restyle_writing(|draft| draft.color = pen, window, cx) {
            if self.is_writing_new_text() {
                self.choose_shade(Tool::Text, shade, cx);
            }
            return;
        }
        self.restyle_picked(
            |annotation| {
                annotation.color = Inkwell::of_content(&annotation.content).color(shade);
            },
            cx,
        );
    }

    fn change_letters(
        &mut self,
        change: impl Fn(&mut FontFamily, &mut f32),
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let is_writing = self.restyle_writing(
            |draft| change(&mut draft.family, &mut draft.size),
            window,
            cx,
        );
        if !is_writing {
            self.restyle_picked_text(change, window, cx);
        }
        if self.is_writing_new_text()
            && let Some((family, size)) = self.letters_in_use()
        {
            self.choose_letters(Letters { family, size }, cx);
        }
    }

    fn discard_writing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.writing.take().is_some() {
            self.close_card(cx);
            self.focus.focus(window, cx);
        }
    }
}

pub(in crate::app) fn paint_ink_dot(
    center: Point<Pixels>,
    scale: f32,
    opacity: f32,
    color: Rgba,
    palette: &Palette,
    window: &mut Window,
) {
    let radius = px(DOT / 2.0 * scale);
    let bounds = Bounds {
        origin: center - point(radius, radius),
        size: size(radius * 2.0, radius * 2.0),
    };
    let is_lost = (color.r + color.g + color.b) < 0.6 && palette.tint.r < 0.5;
    let edge = if is_lost {
        faded(palette.second, opacity)
    } else {
        faded(palette.dot_edge, opacity * 0.625)
    };
    window.paint_quad(fill(bounds, faded(color, opacity)).corner_radii(radius));
    window.paint_quad(quad(
        bounds,
        Corners::all(radius),
        transparent_black(),
        px(0.5),
        edge,
        BorderStyle::Solid,
    ));
}

fn paint_halo(center: Point<Pixels>, scale: f32, palette: &Palette, window: &mut Window) {
    let radius = px(HALO / 2.0 * scale);
    window.paint_quad(quad(
        Bounds {
            origin: center - point(radius, radius),
            size: size(radius * 2.0, radius * 2.0),
        },
        Corners::all(radius),
        transparent_black(),
        px(HALO_WIDTH),
        faded(palette.accent, 1.0),
        BorderStyle::Solid,
    ));
}
