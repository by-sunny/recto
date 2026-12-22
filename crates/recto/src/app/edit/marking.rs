use super::Act;
use crate::app::Recto;
use crate::chrome::{Mode, Tool};
use crate::edits::{Look, Meeting};
use crate::markup::inks::on_page;
use crate::markup::pen::{Stroke, smooth_path};
use crate::markup::sweep::{Span, Sweep, spans_of};
use crate::markup::tracing::{PageSpot, Placement, stroked};
use crate::motion::Spring;
use crate::session::Reader;
use crate::theme::faded;
use gpui::{Context, Path, Pixels, Point, Window};
use recto_document::{PagePoint, PageRect};
use recto_edit::{AnnotationContent, AnnotationId, ChangeKind, Color, MarkupStyle, NewAnnotation};
use recto_text::{Selection, TextLayers};
use std::rc::Rc;
use std::time::{Duration, Instant};

const FROZEN_POINTS: usize = 48;
const LIVE_POINTS: usize = 8;
const SAME_DRAWING_WITHIN: Duration = Duration::from_millis(1400);
const SAME_DRAWING_REACH: f32 = 36.0;
const OUTSIDE_PAGE: f32 = 2.0;
const PAGES_AT_ONCE: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Key {
    origin: Point<Pixels>,
    per_point: f32,
    dark: bool,
}

pub(crate) struct LiveStroke {
    pub page: usize,
    pub stroke: Stroke,
    pub color: Color,
    pub width: f32,
    key: Option<Key>,
    frozen: Vec<Path>,
    frozen_points: usize,
}

impl std::fmt::Debug for LiveStroke {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LiveStroke")
            .field("page", &self.page)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct InkRun {
    id: AnnotationId,
    page: usize,
    color: Color,
    width: f32,
    ended: Instant,
}

impl LiveStroke {
    fn new(page: usize, at: PagePoint, color: Color, width: f32, scale: f32) -> Self {
        Self {
            page,
            stroke: Stroke::begin(at, scale),
            color,
            width,
            key: None,
            frozen: Vec::new(),
            frozen_points: 0,
        }
    }

    pub fn paint(&mut self, spot: PageSpot, window: &mut Window) {
        let key = Key {
            origin: spot.origin,
            per_point: spot.per_point,
            dark: spot.dark,
        };
        if self.key != Some(key) {
            self.key = Some(key);
            self.frozen.clear();
            self.frozen_points = 0;
        }
        let points = self.stroke.curve();
        while points.len() > self.frozen_points + FROZEN_POINTS + LIVE_POINTS {
            let end = self.frozen_points + FROZEN_POINTS;
            let part = &points[self.frozen_points..=end];
            self.frozen.extend(self.path_of(part, spot));
            self.frozen_points = end;
        }
        let color = faded(on_page(self.color, spot.dark), 1.0);
        for path in &self.frozen {
            window.paint_path(path.clone(), color);
        }
        if let Some(path) = self.path_of(&points[self.frozen_points..], spot) {
            window.paint_path(path, color);
        }
    }

    fn path_of(&self, points: &[PagePoint], spot: PageSpot) -> Option<Path> {
        stroked(&smooth_path(points), self.width, Placement::at_rest(spot))
    }
}

impl Reader {
    pub(super) fn place_on_page(&self, page: usize, view: crate::viewport::Spot) -> PagePoint {
        let origin = self.viewport.page_origin(page, &self.pages);
        let scale = self.pixels_per_point();
        PagePoint {
            x: ((view.x - origin.x) / scale) as f32,
            y: ((view.y - origin.y) / scale) as f32,
        }
    }

    pub(super) fn is_on_page(&self, page: usize, point: PagePoint) -> bool {
        self.document.page_size(page).is_some_and(|size| {
            PageRect {
                left: 0.0,
                top: 0.0,
                right: size.width,
                bottom: size.height,
            }
            .contains(point)
        })
    }

    fn within_page(&self, page: usize, point: PagePoint) -> PagePoint {
        let Some(size) = self.document.page_size(page) else {
            return point;
        };
        PagePoint {
            x: point.x.clamp(-OUTSIDE_PAGE, size.width + OUTSIDE_PAGE),
            y: point.y.clamp(-OUTSIDE_PAGE, size.height + OUTSIDE_PAGE),
        }
    }
}

fn spans_between(
    selection: &Selection,
    pages: impl Iterator<Item = usize>,
    layers: &TextLayers,
    style: MarkupStyle,
    waits: bool,
) -> Vec<Span> {
    pages
        .filter(|page| selection.pages().contains(page))
        .filter_map(|page| {
            let layer = if waits {
                layers.get(page)
            } else {
                layers.get_if_ready(page)
            }?;
            let range = selection.range_on(page, &layer);
            Some(spans_of(page, &layer.tight_areas(range)))
        })
        .flatten()
        .map(|span| {
            if style == MarkupStyle::Highlight {
                span.with_room_above()
            } else {
                span
            }
        })
        .collect()
}

impl Recto {
    pub fn is_marking(&self) -> bool {
        self.desk.marking.is_some()
    }

    pub(in crate::app) fn has_dark_pages(&self) -> bool {
        self.chrome.paper.target() > 0.5
    }

    pub(in crate::app) fn marks_while_dragging(&self) -> bool {
        self.mode == Mode::Markup && self.tool.marks_text() && self.drag.is_some()
    }

    pub(in crate::app) fn can_edit(&self) -> bool {
        self.edits().is_some()
            && self
                .current_tab()
                .and_then(super::super::Tab::reader)
                .and_then(|reader| reader.facts.as_ref())
                .is_none_or(|facts| facts.obstacle.is_none())
    }

    pub(super) fn begin_stroke(&mut self, page: usize, point: PagePoint) {
        self.desk.act = Some(Act::Stroke(LiveStroke::new(
            page,
            point,
            self.desk.color_of(Tool::Draw),
            self.desk.thickness.points(),
            self.per_point(),
        )));
    }

    pub(super) fn extend_stroke(&self, stroke: &mut LiveStroke, view: crate::viewport::Spot) {
        if let Some(reader) = self.current_tab().and_then(super::super::Tab::reader) {
            let point = reader.place_on_page(stroke.page, view);
            let point = reader.within_page(stroke.page, point);
            stroke.stroke.extend(point);
        }
    }

    pub(super) fn finish_stroke(&mut self, stroke: &LiveStroke, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let points = stroke.stroke.finish();
        let new = NewAnnotation::new(
            stroke.page,
            AnnotationContent::Ink {
                strokes: vec![points.clone()],
                width: stroke.width,
            },
        )
        .with_color(stroke.color);
        let Some(drawing) = self.edits().and_then(|edits| edits.session().preview(&new)) else {
            return;
        };
        let run = self
            .desk
            .ink_run
            .take()
            .filter(|run| self.continues(run, stroke, now));
        let id = match run {
            Some(run) => self.change(
                |changes| {
                    let mut annotation = changes
                        .session()
                        .annotation(run.id)
                        .ok_or(recto_edit::EditError::UnknownAnnotation)?;
                    if let AnnotationContent::Ink { strokes, .. } = &mut annotation.content {
                        strokes.push(points);
                    }
                    changes.change(&annotation)?;
                    Ok(run.id)
                },
                cx,
            ),
            None => self.change(|changes| changes.add(new), cx),
        };
        let Some(id) = id else {
            return;
        };
        self.desk.ink_run = Some(InkRun {
            id,
            page: stroke.page,
            color: stroke.color,
            width: stroke.width,
            ended: now,
        });
        if let Some(edits) = self.edits_mut() {
            let look = Look::Drawing {
                drawing: Rc::new(drawing),
                drawn: Spring::share(1.0, 0.1),
            };
            edits.hold(id, stroke.page, look);
        }
    }

    fn continues(&self, run: &InkRun, stroke: &LiveStroke, now: Instant) -> bool {
        let is_same_pen = run.page == stroke.page
            && run.color == stroke.color
            && run.width == stroke.width
            && now.saturating_duration_since(run.ended) < SAME_DRAWING_WITHIN;
        let area = self
            .edits()
            .and_then(|edits| edits.session().annotation(run.id))
            .and_then(|annotation| annotation.content.area());
        is_same_pen
            && area.is_some_and(|area| {
                let near = PageRect {
                    left: area.left - SAME_DRAWING_REACH,
                    top: area.top - SAME_DRAWING_REACH,
                    right: area.right + SAME_DRAWING_REACH,
                    bottom: area.bottom + SAME_DRAWING_REACH,
                };
                stroke
                    .stroke
                    .finish()
                    .iter()
                    .any(|point| near.contains(*point))
            })
    }

    pub(in crate::app) fn follow_marking(&mut self) {
        if !self.marks_while_dragging() {
            return;
        }
        let Some(drag) = self.drag else {
            return;
        };
        let (from, at) = (self.view_spot(drag.from), self.view_spot(drag.at));
        let Some(reader) = self.current_tab().and_then(super::super::Tab::reader) else {
            return;
        };
        let place = |view| {
            let (page, point) = reader.place_at(view);
            let offset = reader
                .texts
                .get_if_ready(page)
                .map_or(0, |layer| layer.position_near(point));
            (page, offset)
        };
        let backwards = place(at) < place(from);
        let visible = reader.viewport.visible_pages(&reader.pages);
        let style = self.desk.style_of(self.tool);
        let spans = reader
            .selection
            .as_ref()
            .map(|selection| spans_between(selection, visible, &reader.texts, style, false))
            .unwrap_or_default();
        self.desk
            .marking
            .get_or_insert_with(Sweep::default)
            .follow(&spans, backwards);
    }

    pub(in crate::app) fn drop_marking(&mut self) {
        if self.desk.marking.take().is_some() {
            self.drag = None;
            self.with_reader(|reader| reader.selection = None);
        }
    }

    pub(in crate::app) fn finish_marking(&mut self, cx: &mut Context<Self>) {
        let sweep = self.desk.marking.take();
        let style = self.desk.style_of(self.tool);
        let color = self.desk.color_of(self.tool);
        self.mark_selected_text(style, color, sweep, cx);
    }

    pub(in crate::app) fn mark_selected_text(
        &mut self,
        style: MarkupStyle,
        color: Color,
        sweep: Option<Sweep>,
        cx: &mut Context<Self>,
    ) {
        if !self.may_edit(cx) {
            return;
        }
        self.hint_before_editing(ChangeKind::Annotations, cx);
        let Some(id) = self.current else {
            return;
        };
        let Some((selection, layers)) = self
            .with_reader(|reader| {
                let selection = reader.selection.take()?;
                Some((selection, reader.texts.clone()))
            })
            .flatten()
        else {
            return;
        };
        cx.notify();
        let last = layers.page_count().saturating_sub(1);
        let pages = *selection.pages().start()..(*selection.pages().end()).min(last) + 1;
        let is_ready = pages.len() <= 3
            && pages
                .clone()
                .all(|page| layers.get_if_ready(page).is_some());
        if is_ready {
            let spans = spans_between(&selection, pages, &layers, style, false);
            self.mark_spans(&spans, style, color, sweep, false, cx);
            return;
        }
        cx.spawn(async move |app, cx| {
            let mut groups = None;
            for start in pages.clone().step_by(PAGES_AT_ONCE) {
                let part = start..(start + PAGES_AT_ONCE).min(pages.end);
                let (selection, layers) = (selection.clone(), layers.clone());
                let spans = cx
                    .background_executor()
                    .spawn(async move { spans_between(&selection, part, &layers, style, true) })
                    .await;
                let goes_on = app.update(cx, |app, cx| {
                    let is_current = app.current == Some(id);
                    if is_current {
                        let before = app.edits().map(Self::group_count);
                        let continues = groups.is_some() && groups == before;
                        app.mark_spans(&spans, style, color, None, continues, cx);
                        let after = app.edits().map(Self::group_count);
                        if continues || after != before {
                            groups = after;
                        }
                    }
                    is_current
                });
                if !matches!(goes_on, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    fn mark_spans(
        &mut self,
        spans: &[Span],
        style: MarkupStyle,
        color: Color,
        sweep: Option<Sweep>,
        continues: bool,
        cx: &mut Context<Self>,
    ) {
        let mut pages: Vec<usize> = spans.iter().map(Span::page).collect();
        pages.dedup();
        let Some(edits) = self.edits() else {
            return;
        };
        let marks: Vec<(usize, AnnotationContent, Meeting)> = pages
            .into_iter()
            .map(|page| {
                let quads = spans.iter().filter(|span| span.page() == page);
                let content = AnnotationContent::Markup {
                    style,
                    quads: quads.map(Span::quad).collect(),
                };
                let meeting = edits.meeting(page, &content, color);
                (page, content, meeting)
            })
            .collect();
        let count = self.edits().map(Recto::group_count);
        let added = self.change(
            |changes| {
                let mut added = Vec::new();
                for (page, content, meeting) in marks {
                    match meeting {
                        Meeting::Nothing => {
                            let new = NewAnnotation::new(page, content).with_color(color);
                            added.push((page, changes.add(new)?));
                        }
                        Meeting::Inside => {}
                        Meeting::Same(mut known) | Meeting::Extends(mut known) => {
                            known.color = color;
                            known.content = content;
                            changes.change(&known)?;
                        }
                    }
                }
                Ok(added)
            },
            cx,
        );
        if continues
            && self.edits().map(Recto::group_count) != count
            && let Some(edits) = self.edits_mut()
        {
            edits.join_last_changes();
        }
        let mut sweep = sweep;
        for (page, id) in added.unwrap_or_default() {
            let own: Vec<Span> = spans
                .iter()
                .filter(|span| span.page() == page)
                .copied()
                .collect();
            let sweep = sweep.take().unwrap_or_else(|| Sweep::across(&own));
            if let Some(edits) = self.edits_mut() {
                let look = Look::Mark {
                    sweep,
                    style,
                    color,
                    opacity: 1.0,
                };
                edits.hold(id, page, look);
            }
        }
    }

    fn group_count(edits: &crate::edits::Edits) -> usize {
        edits.group_count()
    }
}
