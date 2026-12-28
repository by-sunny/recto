use super::writing::Subject;
use crate::actions::{Escape, FocusNext, FocusPrevious};
use crate::app::Recto;
use crate::app::frame::Scene;
use crate::app::parts::{Pill, Surface, Touchable, drawing, glass, place, snapped};
use crate::chrome::{Mode, Rect, Tool, Zone};
use crate::controls::Control;
use crate::glass::{Backdrop, denser};
use crate::icons::{Icon, Stamp};
use crate::lettering::{Face, Ink, Lettering, Script};
use crate::markup::beads::EditControl;
use crate::markup::inks::on_page;
use crate::markup::pen::{Stroke, smooth_path};
use crate::markup::spot::PageSpot;
use crate::markup::tracing::{Placement, Stamps, paint_drawing, stroked};
use crate::motion::{Beat, Spring, unit};
use crate::signatures::{Kept, MOST_KEPT, PictureTrouble, Signature, keep, read_all};
use crate::theme::{Palette, blend, faded, laid_over};
use crate::turns::Turns;
use crate::writer::{Form, Hand, Writer, WriterEvent};
use gpui::{
    AnyElement, App, BorderStyle, Bounds, Context, Corners, Entity, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathPromptOptions,
    Pixels, Point, Rgba, Role, Subscription, Toggled, Window, fill, point, prelude::*, px, quad,
    size,
};
use recto_document::PagePoint;
use recto_edit::{Alignment, AnnotationContent, Color, Drawing, NewAnnotation};
use std::path::PathBuf;
use std::rc::Rc;

const WIDTH: f32 = 468.0;
const PADDING: f32 = 20.0;
const RADIUS: f32 = 20.0;
const FROST: f32 = 0.8;
const GONE_BELOW: f32 = 0.25;
const SWITCH_HEIGHT: f32 = 32.0;
const PAD_HEIGHT: f32 = 172.0;
const PAD_RADIUS: f32 = 12.0;
const PAD_LINE: f32 = 0.74;
const PAD_MARGIN: f32 = 26.0;
const PEN_WIDTH: f32 = 2.6;
const NAME_SIZE: f32 = 58.0;
const ROW: f32 = 30.0;
const LINE: f32 = 18.0;
const SPACE: f32 = 14.0;
const BUTTON_HEIGHT: f32 = 34.0;
const BOX: f32 = 17.0;
const DIM: f32 = 0.12;
const EDGE: f32 = 12.0;
const DRAWING_RESPONSE: f32 = 0.9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Draw,
    Type,
    Picture,
}

impl Way {
    pub const ALL: [Self; 3] = [Self::Draw, Self::Type, Self::Picture];
}

pub(crate) struct Signing {
    pub way: Way,
    switch: Spring,
    strokes: Vec<Vec<PagePoint>>,
    live: Option<Stroke>,
    pad: Option<Bounds<Pixels>>,
    name: Entity<Writer>,
    picture: Option<Signature>,
    trouble: Option<PictureTrouble>,
    pub remembers: bool,
    pub is_open: bool,
    share: Spring,
    focus: FocusHandle,
    _listening: Subscription,
}

impl Signing {
    pub(super) fn is_gone(&self) -> bool {
        !self.is_open && self.share.value() < GONE_BELOW
    }
}

impl Recto {
    pub fn is_signing(&self) -> bool {
        self.desk
            .signing
            .as_ref()
            .is_some_and(|signing| signing.is_open)
    }

    pub(super) fn focus_of_signing(&self, cx: &App) -> Option<FocusHandle> {
        let signing = self.desk.signing.as_ref().filter(|open| open.is_open)?;
        Some(match signing.way {
            Way::Type => signing.name.focus_handle(cx),
            Way::Draw | Way::Picture => signing.focus.clone(),
        })
    }

    pub fn keep_signatures_in(&mut self, folder: PathBuf) {
        self.desk.signature_folder = Some(folder);
    }

    pub fn signature_count(&self) -> usize {
        self.desk.signatures.len()
    }

    pub(super) fn begin_signature_tool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.has_read_signatures {
            self.offer_signatures(window, cx);
            return;
        }
        self.desk.has_read_signatures = true;
        let Some(folder) = self.desk.signature_folder.clone() else {
            self.offer_signatures(window, cx);
            return;
        };
        let reading = cx
            .background_executor()
            .spawn(async move { read_all(&folder) });
        cx.spawn_in(window, async move |app, cx| {
            let kept = reading.await;
            let _ = app.update_in(cx, |app, window, cx| {
                app.desk.signatures.splice(0..0, kept);
                if app.tool == Tool::Signature && app.mode == Mode::Markup {
                    app.offer_signatures(window, cx);
                }
            });
        })
        .detach();
    }

    fn offer_signatures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.signatures.is_empty() {
            self.open_signing(window, cx);
            return;
        }
        if self.desk.signature.is_none() {
            self.desk.signature = Some(0);
        }
        self.desk.tray.toggle(Tool::Signature, true);
        cx.notify();
    }

    pub(super) fn open_signing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_tray(cx);
        let hand = Hand {
            script: Script::Handwriting,
            size: NAME_SIZE,
            color: self.signature_ink(),
            alignment: Alignment::Center,
            inset: PAD_MARGIN,
            first_baseline: PAD_HEIGHT * PAD_LINE - 6.0,
            spacing: NAME_SIZE,
            turns: Turns::None,
        };
        let texts = self.texts;
        let name = cx.new(|cx| Writer::new("", Form::Line, hand, cx));
        name.update(cx, |name, _| {
            name.describe(texts.signature_type_hint(), "");
            name.limit(Some(60));
        });
        let listening = cx.subscribe_in(&name, window, Self::signature_name_changed);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut share = Spring::share(0.0, 0.28);
        share.aim(1.0);
        self.desk.signing = Some(Signing {
            way: Way::Draw,
            switch: Spring::share(0.0, 0.36),
            strokes: Vec::new(),
            live: None,
            pad: None,
            name,
            picture: None,
            trouble: None,
            remembers: false,
            is_open: true,
            share,
            focus,
            _listening: listening,
        });
        cx.notify();
    }

    fn signature_ink(&self) -> Rgba {
        on_page(self.desk.color_of(Tool::Signature), self.has_dark_pages())
    }

    fn signature_name_changed(
        &mut self,
        _: &Entity<Writer>,
        event: &WriterEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            WriterEvent::Finished => self.accept_signature(window, cx),
            WriterEvent::Left => self.close_signing(window, cx),
            WriterEvent::Next => self.step_through_panel(true, window, cx),
            WriterEvent::Previous => self.step_through_panel(false, window, cx),
            _ => cx.notify(),
        }
    }

    fn step_through_panel(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let has_signature = self.has_signature(cx);
        let can_be_kept = self.desk.signature_folder.is_some();
        let Some(signing) = &self.desk.signing else {
            return;
        };
        let (way, name) = (signing.way, signing.name.focus_handle(cx));
        let mut stops: Vec<Option<EditControl>> =
            (0..3).map(EditControl::SignatureWay).map(Some).collect();
        match way {
            Way::Draw => {}
            Way::Type => stops.push(None),
            Way::Picture => stops.push(Some(EditControl::ChooseSignaturePicture)),
        }
        stops.extend(can_be_kept.then_some(Some(EditControl::RememberSignature)));
        stops.extend(has_signature.then_some(Some(EditControl::ClearSignature)));
        stops.push(Some(EditControl::CancelSignature));
        stops.extend(has_signature.then_some(Some(EditControl::PlaceSignature)));
        let current = if name.is_focused(window) {
            stops.iter().position(Option::is_none)
        } else {
            let focused = self.controls.focused(window);
            stops
                .iter()
                .position(|stop| stop.is_some() && stop.map(Control::Edit) == focused)
        };
        let count = stops.len();
        let next = match (current, forward) {
            (Some(index), true) => (index + 1) % count,
            (Some(index), false) => (index + count - 1) % count,
            (None, true) => 0,
            (None, false) => count - 1,
        };
        let focus = match stops[next] {
            Some(control) => self.focus_of(Control::Edit(control), cx),
            None => name,
        };
        focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn close_signing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(signing) = &mut self.desk.signing {
            signing.is_open = false;
            signing.share.aim(0.0);
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    pub(super) fn choose_way(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(signing) = &mut self.desk.signing else {
            return;
        };
        let way = Way::ALL[index.min(2)];
        signing.way = way;
        signing.switch.aim(index as f32);
        if way == Way::Type {
            let name = signing.name.clone();
            name.focus_handle(cx).focus(window, cx);
        } else {
            let focus = signing.focus.clone();
            focus.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn clear_signature(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let color = self.signature_ink();
        let Some(signing) = &mut self.desk.signing else {
            return;
        };
        signing.strokes.clear();
        signing.live = None;
        signing.picture = None;
        signing.trouble = None;
        let hand = Hand {
            color,
            ..signing.name.read(cx).hand()
        };
        signing.name.clone().update(cx, |name, cx| {
            name.set_hand(hand);
            name.select_all(cx);
            name.insert("", window, cx);
        });
        cx.notify();
    }

    pub(super) fn toggle_remembering(&mut self, cx: &mut Context<Self>) {
        if let Some(signing) = &mut self.desk.signing {
            signing.remembers = !signing.remembers;
            cx.notify();
        }
    }

    pub(super) fn choose_signature_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.texts.picture_choose().into()),
        });
        cx.spawn_in(window, async move |app, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move { Signature::from_file(&path) })
                .await;
            let _ = app.update(cx, |app, cx| {
                if let Some(signing) = &mut app.desk.signing {
                    match result {
                        Ok(picture) => {
                            signing.picture = Some(picture);
                            signing.trouble = None;
                        }
                        Err(trouble) => signing.trouble = Some(trouble),
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn signature_so_far(&self, cx: &Context<Self>) -> Option<Signature> {
        let signing = self.desk.signing.as_ref()?;
        match signing.way {
            Way::Draw => Signature::from_strokes(&signing.strokes),
            Way::Type => {
                let color = self.desk.color_of(Tool::Signature);
                Signature::from_name(signing.name.read(cx).text().trim(), color)
            }
            Way::Picture => signing.picture.clone(),
        }
    }

    fn has_signature(&self, cx: &Context<Self>) -> bool {
        self.desk
            .signing
            .as_ref()
            .is_some_and(|signing| match signing.way {
                Way::Draw => !signing.strokes.is_empty(),
                Way::Type => !signing.name.read(cx).text().trim().is_empty(),
                Way::Picture => signing.picture.is_some(),
            })
    }

    pub(super) fn accept_signature(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(signature) = self.signature_so_far(cx) else {
            return;
        };
        let remembers = self
            .desk
            .signing
            .as_ref()
            .is_some_and(|signing| signing.remembers);
        self.close_signing(window, cx);
        self.desk.signatures.insert(
            0,
            Kept {
                shape: signature.clone(),
                file: None,
            },
        );
        while self.desk.signatures.len() > MOST_KEPT {
            let position = self
                .desk
                .signatures
                .iter()
                .rposition(|kept| kept.file.is_none())
                .filter(|position| *position > 0)
                .unwrap_or(self.desk.signatures.len() - 1);
            self.desk.signatures.remove(position);
        }
        self.desk.signature = Some(0);
        if remembers && let Some(folder) = self.desk.signature_folder.clone() {
            let shape = signature.clone();
            let keeping = cx
                .background_executor()
                .spawn(async move { keep(&folder, &shape) });
            cx.spawn(async move |app, cx| {
                let result = keeping.await;
                let _ = app.update(cx, |app, cx| match result {
                    Ok(file) => {
                        if let Some(kept) = app
                            .desk
                            .signatures
                            .iter_mut()
                            .find(|kept| kept.shape == signature)
                        {
                            kept.file = Some(file);
                        }
                    }
                    Err(error) => {
                        app.say(app.texts.settings_failed(&error.to_string()), cx);
                    }
                });
            })
            .detach();
        }
        self.place_in_view(window, cx);
    }

    pub(super) fn forget_signature(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.desk.signatures.len() {
            return;
        }
        let kept = self.desk.signatures.remove(index);
        if let Some(file) = kept.file {
            cx.background_executor()
                .spawn(async move {
                    let _ = std::fs::remove_file(file);
                })
                .detach();
        }
        self.desk.signature = (!self.desk.signatures.is_empty()).then_some(0);
        if self.desk.signatures.is_empty() {
            self.close_tray(cx);
        }
        cx.notify();
    }

    pub(super) fn middle_of_view(&self) -> Option<(usize, PagePoint)> {
        let reader = self.current_tab()?.reader()?;
        let frame = reader.viewport.frame();
        let view = crate::viewport::Spot::new(frame.width / 2.0, frame.height * 0.45);
        let (page, point) = reader.place_at(view);
        let size = reader.document.page_size(page)?;
        Some((
            page,
            PagePoint {
                x: point.x.clamp(0.0, size.width),
                y: point.y.clamp(0.0, size.height),
            },
        ))
    }

    pub(super) fn place_in_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_edit(cx) {
            return;
        }
        let Some((page, point)) = self.middle_of_view() else {
            return;
        };
        match self.tool {
            Tool::Text => self.begin_text(page, point, None, window, cx),
            Tool::Note => self.begin_note(page, point, window, cx),
            Tool::Signature => {
                self.place_signature(page, point, cx);
            }
            _ => {}
        }
    }

    pub(super) fn place_signature(
        &mut self,
        page: usize,
        at: PagePoint,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(kept) = self
            .desk
            .signature
            .and_then(|index| self.desk.signatures.get(index))
        else {
            return false;
        };
        let content = kept.shape.placed_around(at);
        let new = NewAnnotation::new(page, content)
            .with_color(self.desk.color_of(Tool::Signature))
            .as_signature();
        let Some(id) = self.change(|changes| changes.add(new), cx) else {
            return false;
        };
        self.pick(id, cx);
        if let Some(picked) = &mut self.desk.picked
            && !self.still
        {
            picked.drawn.jump(0.0);
            picked.drawn = Spring::share(0.0, DRAWING_RESPONSE);
            picked.drawn.aim(1.0);
        }
        true
    }

    pub(super) fn settle_signing(&mut self, beat: Beat) -> bool {
        let Some(signing) = &mut self.desk.signing else {
            return false;
        };
        let mut moving = signing.share.advance(beat.for_fading());
        moving |= signing.switch.advance(beat);
        if !signing.is_open && !signing.share.is_moving() {
            self.desk.signing = None;
        }
        moving
    }

    pub(super) fn glass_of_signing(&self, scene: &Scene) -> Option<Rect> {
        self.desk.signing.as_ref()?;
        Some(Rect::new(
            (scene.room.width - WIDTH) / 2.0,
            40.0,
            WIDTH,
            (scene.room.height - 80.0).max(200.0),
        ))
    }

    pub(super) fn signature_painter(
        &self,
        index: usize,
        color: Rgba,
        opacity: f32,
    ) -> super::bar::Painter {
        const MARGIN: f32 = 12.0;
        let Some(kept) = self.desk.signatures.get(index) else {
            return Box::new(|_, _| ());
        };
        let (shape, stamps) = (kept.shape.clone(), self.desk.stamps.clone());
        let dark = self.chrome.dark.target() > 0.5;
        Box::new(move |bounds, window| {
            let room = (
                bounds.size.width.as_f32() - MARGIN * 2.0,
                bounds.size.height.as_f32() - MARGIN,
            );
            let width = room.0.min(room.1 / shape.aspect().max(0.01));
            let height = width * shape.aspect();
            let origin = bounds.center() - point(px(width / 2.0), px(height / 2.0));
            let page = PageSpot::upright(origin, 1.0, dark);
            match shape.within(0.0, 0.0, width) {
                AnnotationContent::Ink { strokes, .. } => {
                    for stroke in &strokes {
                        let path = stroked(&smooth_path(stroke), 1.4, Placement::at_rest(page));
                        if let Some(path) = path {
                            window.paint_path(path, faded(color, opacity));
                        }
                    }
                }
                AnnotationContent::Picture {
                    area,
                    picture: Some(picture),
                } => {
                    let drawing = Drawing {
                        elements: vec![recto_edit::Element::Picture {
                            picture,
                            area,
                            opacity: 1.0,
                        }],
                    };
                    paint_drawing(
                        &drawing,
                        Placement::at_rest(page),
                        &mut stamps.borrow_mut(),
                        window,
                    );
                }
                _ => {}
            }
        })
    }

    fn press_pad(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(signing) = &mut self.desk.signing else {
            return;
        };
        if let Some(at) = signing.pad.and_then(|pad| on_pad(pad, event.position)) {
            signing.live = Some(Stroke::begin(at, 1.0));
            cx.notify();
        }
    }

    fn drag_on_pad(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(signing) = &mut self.desk.signing
            && let Some(pad) = signing.pad
            && let Some(live) = &mut signing.live
        {
            live.extend(near_pad(pad, position));
            cx.notify();
        }
    }

    fn release_pad(&mut self, cx: &mut Context<Self>) {
        if let Some(signing) = &mut self.desk.signing
            && let Some(live) = signing.live.take()
        {
            signing.strokes.push(live.finish());
            cx.notify();
        }
    }

    pub(super) fn signing_panel(
        &mut self,
        scene: &Scene,
        backdrop: &Rc<Backdrop>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let has_signature = self.has_signature(cx);
        let signing = self.desk.signing.as_ref()?;
        let share = signing.share.value();
        let live = signing.is_open;
        let (way, switch, remembers) = (signing.way, signing.switch.value(), signing.remembers);
        let focus = signing.focus.clone();
        let texts = self.texts;
        let palette = scene.palette;
        let width = WIDTH.min(scene.room.width - EDGE * 2.0);
        let room = width - PADDING * 2.0;
        let hint = Self::paragraph(texts.signature_is_picture(), room, window);
        let height = PADDING * 2.0
            + SWITCH_HEIGHT
            + SPACE
            + PAD_HEIGHT
            + 10.0
            + ROW
            + 6.0
            + hint.len() as f32 * LINE
            + SPACE
            + BUTTON_HEIGHT;
        let scale = if self.still { 1.0 } else { 0.96 + 0.04 * share };
        let bounds = snapped(
            Rect::new(
                (scene.room.width - width) / 2.0,
                ((scene.room.height - height) * 0.45).max(EDGE) + (1.0 - scale) * 160.0,
                width,
                height,
            ),
            window,
        );
        let mut parts = self.way_switch(way, switch, room, live, palette, window, cx);
        let pad_top = PADDING + SWITCH_HEIGHT + SPACE;
        let pad = Rect::new(PADDING, pad_top, room, PAD_HEIGHT);
        parts.push(self.pad(pad, way, live, palette, window, cx));
        let row_top = pad_top + PAD_HEIGHT + 10.0;
        if self.desk.signature_folder.is_some() {
            parts.push(self.remember_box(row_top, remembers, live, palette, window, cx));
        }
        let clear = texts.signature_clear();
        let clear_width = Pill::width(clear, window) - 6.0;
        let clear_pill = Pill::quiet(
            clear,
            Rect::new(width - PADDING - clear_width, row_top, clear_width, ROW),
        );
        if has_signature {
            parts.push(self.pill(
                Control::Edit(EditControl::ClearSignature),
                clear_pill,
                live,
                window,
                cx,
            ));
        }
        let hint_top = row_top + ROW + 6.0;
        let button_top = height - PADDING - BUTTON_HEIGHT;
        let insert = texts.signature_place();
        let insert_width = Pill::width(insert, window);
        let mut right = width - PADDING - insert_width;
        let main = Pill::main(
            insert,
            Rect::new(right, button_top, insert_width, BUTTON_HEIGHT),
        );
        let main = self.pill(
            Control::Edit(EditControl::PlaceSignature),
            main,
            live && has_signature,
            window,
            cx,
        );
        parts.push(
            place(Rect::new(0.0, 0.0, width, height))
                .opacity(if has_signature { 1.0 } else { 0.4 })
                .child(main)
                .into_any_element(),
        );
        let cancel = texts.common_cancel();
        let cancel_width = Pill::width(cancel, window);
        right -= cancel_width + 8.0;
        parts.push(self.pill(
            Control::Edit(EditControl::CancelSignature),
            Pill::quiet(
                cancel,
                Rect::new(right, button_top, cancel_width, BUTTON_HEIGHT),
            ),
            live,
            window,
            cx,
        ));
        let opacity = unit(share * 1.3);
        let surface =
            Surface::round(RADIUS, denser(self.preferences.frost, FROST)).appearing(opacity);
        let card = place(bounds)
            .opacity(opacity)
            .occlude()
            .child(glass(&self.desk.panes.signing, surface, backdrop, palette))
            .child(
                place(Rect::new(0.0, 0.0, width, height))
                    .opacity(if live { 1.0 } else { unit(share * 2.0 - 1.0) })
                    .child(drawing(move |bounds, window, _| {
                        let mut middle = bounds.top() + px(hint_top + LINE / 2.0);
                        for line in &hint {
                            let left = bounds.left() + px(PADDING);
                            line.paint(left, middle, Ink::new(palette.second), window);
                            middle += px(LINE);
                        }
                    }))
                    .children(parts),
            );
        let whole = Rect::new(0.0, 0.0, scene.room.width, scene.room.height);
        let shade = Rgba {
            a: DIM,
            ..gpui::rgb(0)
        };
        let mut element = place(whole)
            .id("signing")
            .child(drawing(move |bounds, window, _| {
                window.paint_quad(fill(bounds, faded(shade, share)));
            }));
        if live {
            element = element
                .occlude()
                .role(Role::Dialog)
                .aria_label(texts.signature_new())
                .track_focus(&focus)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_action(cx.listener(|app, _: &Escape, window, cx| {
                    app.close_signing(window, cx);
                }))
                .on_action(cx.listener(|app, _: &FocusNext, window, cx| {
                    app.step_through_panel(true, window, cx);
                }))
                .on_action(cx.listener(|app, _: &FocusPrevious, window, cx| {
                    app.step_through_panel(false, window, cx);
                }))
                .on_key_down(cx.listener(|app, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter" && app.controls.focused(window).is_none() {
                        app.accept_signature(window, cx);
                        cx.stop_propagation();
                    }
                }));
        }
        Some(element.child(card).into_any_element())
    }

    #[expect(clippy::too_many_arguments, reason = "one part of the panel")]
    fn way_switch(
        &mut self,
        way: Way,
        switch: f32,
        room: f32,
        live: bool,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let texts = self.texts;
        let part = room / 3.0;
        let ground = place(Rect::new(PADDING, PADDING, room, SWITCH_HEIGHT))
            .child(drawing(move |bounds, window, _| {
                let radius = px(9.0);
                window.paint_quad(fill(bounds, faded(palette.press, 0.45)).corner_radii(radius));
                let slab = Bounds {
                    origin: bounds.origin + point(px(part * switch + 2.0), px(2.0)),
                    size: size(px(part - 4.0), px(SWITCH_HEIGHT - 4.0)),
                };
                window.paint_drop_shadows(
                    slab,
                    Corners::all(px(7.0)),
                    &[
                        gpui::BoxShadow::new(px(0.0), px(1.0), faded(palette.shade, 0.6))
                            .blur_radius(px(2.0)),
                    ],
                );
                let ground = laid_over(
                    Rgba {
                        a: 0.12,
                        ..gpui::rgb(0xffffff)
                    },
                    palette.tint,
                );
                window.paint_quad(fill(slab, ground).corner_radii(px(7.0)));
            }))
            .into_any_element();
        let mut parts = vec![ground];
        for (index, own) in Way::ALL.into_iter().enumerate() {
            let label = match own {
                Way::Draw => texts.signature_draw(),
                Way::Type => texts.signature_type(),
                Way::Picture => texts.signature_picture(),
            };
            let near = unit(1.0 - (switch - index as f32).abs());
            let face = if near > 0.5 {
                Face::STRONG
            } else {
                Face::PLAIN
            };
            let text = Lettering::shape(label, face, window);
            let color = blend(palette.second, palette.ink, near);
            let what = Touchable {
                role: Role::Tab,
                rect: Rect::new(PADDING + part * index as f32, PADDING, part, SWITCH_HEIGHT),
                radius: 9.0,
                glow: false,
                tip: false,
                contained: true,
                ..Touchable::round(
                    Control::Edit(EditControl::SignatureWay(index)),
                    label,
                    0.0,
                    0.0,
                )
            }
            .arriving(1.0, live)
            .within(Zone::Top);
            parts.push(
                self.touchable(
                    what,
                    move |bounds, _, window, _| {
                        let left = bounds.center().x - px(text.width() / 2.0);
                        text.paint(left, bounds.center().y, Ink::new(color), window);
                    },
                    window,
                    cx,
                )
                .aria_selected(own == way)
                .into_any_element(),
            );
        }
        parts
    }

    fn pad(
        &mut self,
        area: Rect,
        way: Way,
        live: bool,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let texts = self.texts;
        let ink = self.signature_ink();
        let dark = self.has_dark_pages();
        let Some(signing) = &self.desk.signing else {
            return gpui::Empty.into_any_element();
        };
        let mut strokes: Vec<Vec<PagePoint>> = signing.strokes.clone();
        strokes.extend(signing.live.as_ref().map(Stroke::curve));
        let is_empty = match way {
            Way::Draw => strokes.is_empty(),
            Way::Type => signing.name.read(cx).text().is_empty(),
            Way::Picture => signing.picture.is_none(),
        };
        let (picture, name, stamps) = (
            signing.picture.clone(),
            signing.name.clone(),
            self.desk.stamps.clone(),
        );
        let hint = match (way, signing.trouble) {
            (Way::Draw, _) => texts.signature_draw_hint(),
            (Way::Type, _) => texts.signature_type_hint(),
            (Way::Picture, Some(PictureTrouble::TooLarge)) => texts.picture_too_large(),
            (Way::Picture, Some(_)) => texts.picture_unreadable(),
            (Way::Picture, None) => "",
        };
        let is_trouble = way == Way::Picture && signing.trouble.is_some();
        let hint = Lettering::shape(hint, Face::PLAIN, window);
        let paper = on_page(Color::WHITE, dark);
        let ruling = on_page(Color::BLACK, dark);
        let app = cx.entity();
        let painter = drawing(move |bounds: Bounds<Pixels>, window: &mut Window, cx| {
            app.update(cx, |app, _| {
                if let Some(signing) = &mut app.desk.signing {
                    signing.pad = Some(bounds);
                }
            });
            window.paint_quad(quad(
                bounds,
                Corners::all(px(PAD_RADIUS)),
                paper,
                px(0.5),
                faded(palette.edge, 1.0),
                BorderStyle::Solid,
            ));
            if way != Way::Picture {
                let line = Bounds {
                    origin: bounds.origin + point(px(PAD_MARGIN), px(PAD_HEIGHT * PAD_LINE)),
                    size: size(bounds.size.width - px(PAD_MARGIN * 2.0), px(1.0)),
                };
                window.paint_quad(fill(line, faded(ruling, 0.22)));
            }
            if is_empty || is_trouble {
                let left = bounds.center().x - px(hint.width() / 2.0);
                let height = if way == Way::Picture {
                    0.78
                } else {
                    PAD_LINE + 0.12
                };
                hint.paint(
                    left,
                    bounds.top() + px(PAD_HEIGHT * height),
                    Ink::new(palette.second),
                    window,
                );
            }
            let page = PageSpot::upright(bounds.origin, 1.0, dark);
            match way {
                Way::Draw => {
                    for stroke in &strokes {
                        let path = smooth_path(stroke);
                        if let Some(path) = stroked(&path, PEN_WIDTH, Placement::at_rest(page)) {
                            window.paint_path(path, ink);
                        }
                    }
                    follow_pen(app, window);
                }
                Way::Picture => {
                    if let Some(Signature::Picture(picture)) = &picture {
                        paint_centered(picture, bounds, dark, &mut stamps.borrow_mut(), window);
                    }
                }
                Way::Type => {}
            }
        });
        let mut element = place(area).id("pad").overflow_hidden().child(painter);
        if live && way == Way::Draw {
            element = element
                .cursor(gpui::CursorStyle::Crosshair)
                .role(Role::Canvas)
                .aria_label(texts.signature_draw_hint())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|app, event, _, cx| {
                        app.press_pad(event, cx);
                        cx.stop_propagation();
                    }),
                );
        }
        if way == Way::Type {
            element = element.child(name);
        }
        if way == Way::Picture {
            let label = texts.picture_choose();
            let width = Pill::width(label, window);
            let top = if is_empty {
                (PAD_HEIGHT - BUTTON_HEIGHT) / 2.0
            } else {
                PAD_HEIGHT - BUTTON_HEIGHT - 8.0
            };
            let pill = Pill::quiet(
                label,
                Rect::new((area.width - width) / 2.0, top, width, BUTTON_HEIGHT),
            );
            let control = Control::Edit(EditControl::ChooseSignaturePicture);
            element = element.child(self.pill(control, pill, live, window, cx));
        }
        element.into_any_element()
    }

    fn remember_box(
        &mut self,
        top: f32,
        remembers: bool,
        live: bool,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = self.texts.signature_remember();
        let text = Lettering::shape(label, Face::PLAIN, window);
        let what = Touchable {
            role: Role::CheckBox,
            rect: Rect::new(PADDING - 6.0, top, text.width() + BOX + 26.0, ROW),
            radius: 8.0,
            tip: false,
            contained: true,
            ..Touchable::round(
                Control::Edit(EditControl::RememberSignature),
                label,
                0.0,
                0.0,
            )
        }
        .arriving(1.0, live);
        self.touchable(
            what,
            move |bounds, _, window, _| {
                let middle = bounds.center().y;
                let own = Bounds {
                    origin: point(bounds.left() + px(6.0), middle - px(BOX / 2.0)),
                    size: size(px(BOX), px(BOX)),
                };
                let (ground, edge) = if remembers {
                    (palette.accent_fill, palette.accent_fill)
                } else {
                    (
                        Rgba {
                            a: 0.0,
                            ..palette.tint
                        },
                        palette.second,
                    )
                };
                window.paint_quad(quad(
                    own,
                    Corners::all(px(5.0)),
                    ground,
                    px(1.2),
                    edge,
                    BorderStyle::Solid,
                ));
                if remembers {
                    Stamp {
                        scale: 0.66,
                        width: Some(2.2),
                        ..Stamp::new(Icon::Check, palette.on_accent)
                    }
                    .paint(own.center(), window);
                }
                let left = own.right() + px(9.0);
                text.paint(left, middle, Ink::new(palette.ink), window);
            },
            window,
            cx,
        )
        .aria_toggled(if remembers {
            Toggled::True
        } else {
            Toggled::False
        })
        .into_any_element()
    }

    pub(super) fn is_writing_text(&self) -> bool {
        matches!(
            self.desk.writing.as_ref().map(|writing| &writing.subject),
            Some(Subject::Text(_))
        )
    }

    pub(super) fn is_writing_new_text(&self) -> bool {
        matches!(
            self.desk.writing.as_ref().map(|writing| &writing.subject),
            Some(Subject::Text(draft)) if draft.id.is_none()
        )
    }
}

fn on_pad(pad: Bounds<Pixels>, position: Point<Pixels>) -> Option<PagePoint> {
    pad.contains(&position).then(|| near_pad(pad, position))
}

fn near_pad(pad: Bounds<Pixels>, position: Point<Pixels>) -> PagePoint {
    let local = position - pad.origin;
    PagePoint {
        x: local.x.as_f32().clamp(2.0, pad.size.width.as_f32() - 2.0),
        y: local.y.as_f32().clamp(2.0, pad.size.height.as_f32() - 2.0),
    }
}

fn follow_pen(app: Entity<Recto>, window: &mut Window) {
    let moving = app.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase.bubble() {
            moving.update(cx, |app, cx| app.drag_on_pad(event.position, cx));
        }
    });
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase.bubble() {
            app.update(cx, |app, cx| app.release_pad(cx));
        }
    });
}

fn paint_centered(
    picture: &recto_edit::Picture,
    pad: Bounds<Pixels>,
    dark: bool,
    stamps: &mut Stamps,
    window: &mut Window,
) {
    let aspect = picture.height() as f32 / picture.width().max(1) as f32;
    let room = (
        pad.size.width.as_f32() - PAD_MARGIN * 2.0,
        PAD_HEIGHT - BUTTON_HEIGHT - 30.0,
    );
    let width = room.0.min(room.1 / aspect.max(0.01));
    let height = width * aspect;
    let page = PageSpot::upright(
        pad.origin
            + point(
                px((pad.size.width.as_f32() - width) / 2.0),
                px(14.0 + (room.1 - height) / 2.0),
            ),
        1.0,
        dark,
    );
    let drawing = Drawing {
        elements: vec![recto_edit::Element::Picture {
            picture: picture.clone(),
            area: recto_document::PageRect {
                left: 0.0,
                top: 0.0,
                right: width,
                bottom: height,
            },
            opacity: 1.0,
        }],
    };
    paint_drawing(&drawing, Placement::at_rest(page), stamps, window);
}
