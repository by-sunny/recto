use crate::markup::sweep::Sweep;
use crate::motion::{Beat, Spring};
use recto_document::{Document, PagePoint, PageRect};
use recto_edit::{
    Annotation, AnnotationContent, AnnotationId, Color, Drawing, EditError, EditSession, FieldId,
    FieldKind, FieldPreview, FieldValue, FontFamily, FormField, MarkupStyle, NewAnnotation, Quad,
    SaveError, Snapshot,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

const LONGEST_HOLD: Duration = Duration::from_secs(4);

#[derive(Debug, Default)]
pub struct Catalogue {
    pages: BTreeMap<usize, Vec<Annotation>>,
}

impl Catalogue {
    pub fn of(annotations: Vec<(usize, Vec<Annotation>)>) -> Self {
        let mut catalogue = Self::default();
        for (page, annotations) in annotations {
            catalogue.set(page, annotations);
        }
        catalogue
    }

    fn set(&mut self, page: usize, mut annotations: Vec<Annotation>) {
        annotations.retain(|annotation| annotation.reply_to.is_none());
        if annotations.is_empty() {
            self.pages.remove(&page);
            return;
        }
        let place = |annotation: &Annotation| {
            let area = annotation.content.area();
            area.map_or((0.0, 0.0), |area| (area.top, area.left))
        };
        annotations.sort_by(|a, b| {
            let (a, b) = (place(a), place(b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        self.pages.insert(page, annotations);
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    pub fn on_page(&self, page: usize) -> &[Annotation] {
        self.pages.get(&page).map_or(&[], Vec::as_slice)
    }

    pub fn all(&self) -> impl Iterator<Item = &Annotation> {
        self.pages.values().flatten()
    }

    pub fn is_near(&self, page: usize, point: PagePoint, reach: f32) -> bool {
        self.on_page(page).iter().any(|annotation| {
            annotation.content.area().is_some_and(|area| {
                PageRect {
                    left: area.left - reach,
                    top: area.top - reach,
                    right: area.right + reach,
                    bottom: area.bottom + reach,
                }
                .contains(point)
            })
        })
    }
}

#[derive(Debug)]
pub enum Look {
    Mark {
        sweep: Sweep,
        style: MarkupStyle,
        color: Color,
        opacity: f32,
    },
    Drawing {
        drawing: Rc<Drawing>,
        drawn: Spring,
    },
    Copy {
        source: PageRect,
        offset: (f32, f32),
    },
}

#[derive(Debug)]
pub struct Held {
    pub id: AnnotationId,
    pub page: usize,
    pub look: Look,
    contained_from: u64,
    age: f32,
}

impl Held {
    fn is_moving(&self) -> bool {
        match &self.look {
            Look::Mark { sweep, .. } => sweep.is_moving(),
            Look::Drawing { drawn, .. } => drawn.is_moving(),
            Look::Copy { .. } => false,
        }
    }

    fn advance(&mut self, beat: Beat) -> bool {
        self.age += beat.seconds;
        match &mut self.look {
            Look::Mark { sweep, .. } => sweep.advance(beat),
            Look::Drawing { drawn, .. } => drawn.advance(beat),
            Look::Copy { .. } => false,
        }
    }
}

pub struct Changes<'a> {
    session: &'a mut EditSession,
    steps: usize,
    pages: BTreeSet<usize>,
    fields: BTreeSet<FieldId>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Draft {
    New(NewAnnotation),
    Changed {
        id: AnnotationId,
        content: AnnotationContent,
        color: Color,
    },
    Comment {
        id: AnnotationId,
        comment: String,
    },
    Field {
        id: FieldId,
        value: FieldValue,
    },
}

impl Draft {
    fn apply(self, session: &mut EditSession) -> Result<usize, EditError> {
        let mut changes = Changes::on(session);
        match self {
            Self::New(new) => changes.add(new).map(|_| ()),
            Self::Changed { id, content, color } => changes.change_with(id, |annotation| {
                annotation.content = content;
                annotation.color = color;
            }),
            Self::Comment { id, comment } => {
                changes.change_with(id, |annotation| annotation.comment = comment)
            }
            Self::Field { id, value } => changes.fill(id, value),
        }?;
        Ok(changes.steps)
    }
}

pub struct WorkInProgress {
    snapshot: Snapshot,
    draft: Option<Draft>,
}

impl WorkInProgress {
    pub fn document(self) -> Result<Document, SaveError> {
        let document = self.snapshot.document()?;
        let Some(draft) = self.draft else {
            return Ok(document);
        };
        let mut session = EditSession::new(document.clone());
        match draft.apply(&mut session) {
            Ok(_) => session.snapshot().document(),
            Err(_) => Ok(document),
        }
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, SaveError> {
        let Some(draft) = self.draft.clone() else {
            return self.snapshot.to_bytes();
        };
        let document = self.snapshot.document()?;
        let mut session = EditSession::new(document);
        match draft.apply(&mut session) {
            Ok(_) => session.snapshot().to_bytes(),
            Err(_) => self.snapshot.to_bytes(),
        }
    }
}

impl<'a> Changes<'a> {
    fn on(session: &'a mut EditSession) -> Self {
        Self {
            session,
            steps: 0,
            pages: BTreeSet::new(),
            fields: BTreeSet::new(),
        }
    }

    pub fn change_with(
        &mut self,
        id: AnnotationId,
        change: impl FnOnce(&mut Annotation),
    ) -> Result<(), EditError> {
        let mut annotation = self
            .session
            .annotation(id)
            .ok_or(EditError::UnknownAnnotation)?;
        change(&mut annotation);
        self.change(&annotation)
    }

    pub fn session(&self) -> &EditSession {
        self.session
    }

    pub fn add(&mut self, new: NewAnnotation) -> Result<AnnotationId, EditError> {
        let page = new.page;
        let id = self.session.add_annotation(new)?;
        self.steps += 1;
        self.pages.insert(page);
        Ok(id)
    }

    pub fn change(&mut self, changed: &Annotation) -> Result<(), EditError> {
        let current = self
            .session
            .annotation(changed.id)
            .ok_or(EditError::UnknownAnnotation)?;
        self.session.change_annotation(changed)?;
        if self.session.annotation(changed.id).as_ref() != Some(&current) {
            self.steps += 1;
            self.pages.insert(changed.page);
        }
        Ok(())
    }

    pub fn shift(&mut self, id: AnnotationId, x: f32, y: f32) -> Result<(), EditError> {
        let current = self
            .session
            .annotation(id)
            .ok_or(EditError::UnknownAnnotation)?;
        self.session.move_annotation(id, x, y)?;
        if self.session.annotation(id).as_ref() != Some(&current) {
            self.steps += 1;
            self.pages.insert(current.page);
        }
        Ok(())
    }

    pub fn remove(&mut self, id: AnnotationId) -> Result<(), EditError> {
        let page = self
            .session
            .annotation(id)
            .ok_or(EditError::UnknownAnnotation)?
            .page;
        self.session.remove_annotations(&[id])?;
        self.steps += 1;
        self.pages.insert(page);
        Ok(())
    }

    pub fn fill(&mut self, id: FieldId, value: FieldValue) -> Result<(), EditError> {
        self.fill_with(id, |session| session.set_field(id, value))
    }

    pub fn press(&mut self, id: FieldId, widget: usize) -> Result<(), EditError> {
        self.fill_with(id, |session| session.press_button(id, widget))
    }

    fn fill_with(
        &mut self,
        id: FieldId,
        fill: impl FnOnce(&mut EditSession) -> Result<(), EditError>,
    ) -> Result<(), EditError> {
        let before = self.session.field(id).ok_or(EditError::UnknownField)?;
        fill(self.session)?;
        let after = self.session.field(id).ok_or(EditError::UnknownField)?;
        if before.value != after.value {
            self.steps += 1;
            self.fields.insert(id);
            self.pages
                .extend(after.widgets.iter().map(|widget| widget.page));
        }
        Ok(())
    }
}

enum Source {
    Edited {
        snapshot: Snapshot,
        hidden: Vec<AnnotationId>,
    },
    WithoutField(FieldPreview),
}

pub struct Order {
    source: Source,
    revision: u64,
}

impl Order {
    pub fn build(self) -> (u64, Result<Document, SaveError>) {
        let document = match self.source {
            Source::Edited { snapshot, hidden } => snapshot.document_without(&hidden),
            Source::WithoutField(preview) => preview.document(),
        };
        (self.revision, document)
    }
}

pub struct Overview {
    pub catalogue: Catalogue,
    pub fields: Vec<FormField>,
    pub stops: HashMap<usize, Vec<(FieldId, usize)>>,
}

pub struct Delivery {
    pub document: Document,
    pub pages: Vec<usize>,
}

#[derive(Debug, Clone, Copy)]
struct Stale {
    since: u64,
    until: u64,
}

#[derive(Debug, Default)]
struct StalePages(BTreeMap<usize, Stale>);

impl StalePages {
    fn mark(&mut self, page: usize, revision: u64) {
        self.0
            .entry(page)
            .and_modify(|stale| stale.until = revision)
            .or_insert(Stale {
                since: revision,
                until: revision,
            });
    }

    fn take_up_to(&mut self, revision: u64) -> Vec<usize> {
        let mut pages = Vec::new();
        self.0.retain(|page, stale| {
            if stale.since <= revision {
                pages.push(*page);
                stale.since = revision + 1;
            }
            stale.until > revision
        });
        pages
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn clear(&mut self) {
        self.0.clear();
    }
}

pub struct Edits {
    session: EditSession,
    done: Vec<usize>,
    undone: Vec<usize>,
    revision: u64,
    handed: u64,
    ordered: Option<u64>,
    stale: StalePages,
    finished: Option<(u64, Document)>,
    lifted: Option<AnnotationId>,
    blank: Option<FieldId>,
    held: Vec<Held>,
    pub catalogue: Catalogue,
    fields: Vec<FormField>,
    places: HashMap<FieldId, usize>,
    stops: HashMap<usize, Vec<(FieldId, usize)>>,
    page_count: usize,
    has_filled_fields: bool,
    touched: BTreeSet<usize>,
    version: u64,
    is_ready: bool,
}

impl Edits {
    pub fn sign_as(&mut self, author: &str, document: &Document) {
        let empty = EditSession::new(document.clone());
        let session = std::mem::replace(&mut self.session, empty);
        self.session = session.written_by(author);
    }

    pub fn new(document: Document, stored_at: Option<&Path>, author: &str) -> Self {
        let page_count = document.page_count();
        let session = EditSession::new(document).written_by(author);
        let session = match stored_at {
            Some(path) => session.stored_at(path),
            None => session,
        };
        Self {
            session,
            done: Vec::new(),
            undone: Vec::new(),
            revision: 1,
            handed: 0,
            ordered: None,
            stale: StalePages::default(),
            finished: None,
            lifted: None,
            blank: None,
            held: Vec::new(),
            catalogue: Catalogue::default(),
            fields: Vec::new(),
            places: HashMap::new(),
            stops: HashMap::new(),
            page_count,
            has_filled_fields: false,
            touched: BTreeSet::new(),
            version: 0,
            is_ready: false,
        }
    }

    pub fn session(&self) -> &EditSession {
        &self.session
    }

    pub fn is_ready(&self) -> bool {
        self.is_ready
    }

    pub fn handed(&self) -> u64 {
        self.handed
    }

    pub fn page_count(&self) -> usize {
        self.page_count
    }

    pub fn stops(&self, page: usize) -> &[(FieldId, usize)] {
        self.stops.get(&page).map_or(&[], Vec::as_slice)
    }

    pub fn has_filled_fields(&self) -> bool {
        self.has_filled_fields
    }

    pub fn work_in_progress(&mut self, draft: Option<Draft>) -> WorkInProgress {
        if draft.is_some() && !self.can_redo() {
            let steps = draft.map_or(0, |draft| draft.apply(&mut self.session).unwrap_or(0));
            let snapshot = self.session.snapshot();
            for _ in 0..steps {
                self.session.undo();
            }
            return WorkInProgress {
                snapshot,
                draft: None,
            };
        }
        WorkInProgress {
            snapshot: self.session.snapshot(),
            draft,
        }
    }

    pub fn become_ready(&mut self, overview: Overview) {
        self.is_ready = true;
        self.catalogue = overview.catalogue;
        for page in &self.touched {
            self.catalogue.set(*page, self.session.annotations(*page));
        }
        self.places = overview
            .fields
            .iter()
            .enumerate()
            .map(|(index, field)| (field.id, index))
            .collect();
        self.fields = if self.has_filled_fields {
            self.session.fields()
        } else {
            overview.fields
        };
        self.stops = overview.stops;
        if self.handed == 0 {
            self.handed = self.revision;
        }
    }

    pub fn is_untouched(&self) -> bool {
        self.revision == 1
    }

    pub fn mark_stale(&mut self, pages: impl IntoIterator<Item = usize>) {
        self.revision += 1;
        for page in pages {
            self.stale.mark(page, self.revision);
        }
    }

    pub fn is_changed(&self) -> bool {
        self.session.has_unsaved_changes()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn fields(&self) -> &[FormField] {
        &self.fields
    }

    pub fn families_to_write_in(&self) -> Vec<FontFamily> {
        families_to_write_in(&self.fields)
    }

    pub fn field(&self, id: FieldId) -> Option<&FormField> {
        self.fields.get(*self.places.get(&id)?)
    }

    pub fn change<T>(
        &mut self,
        change: impl FnOnce(&mut Changes<'_>) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        let mut changes = Changes::on(&mut self.session);
        let result = change(&mut changes);
        let Changes {
            steps,
            pages,
            fields,
            ..
        } = changes;
        self.has_filled_fields |= !fields.is_empty();
        if result.is_err() {
            for _ in 0..steps {
                self.session.undo();
            }
            if steps > 0 {
                self.undone.clear();
            }
            return result;
        }
        if steps > 0 {
            self.done.push(steps);
            self.undone.clear();
            self.note_change(pages, fields);
        }
        result
    }

    pub fn join_last_changes(&mut self) {
        if self.done.len() < 2 {
            return;
        }
        let last = self.done.pop().unwrap_or_default();
        if let Some(before) = self.done.last_mut() {
            *before += last;
        }
    }

    fn note_change(&mut self, pages: BTreeSet<usize>, fields: BTreeSet<FieldId>) {
        self.revision += 1;
        self.version += 1;
        self.touched.extend(&pages);
        for page in pages {
            self.catalogue.set(page, self.session.annotations(page));
            self.stale.mark(page, self.revision);
        }
        for id in fields {
            let known = self
                .places
                .get(&id)
                .and_then(|place| self.fields.get_mut(*place));
            if let (Some(known), Some(field)) = (known, self.session.field(id)) {
                *known = field;
            }
        }
        self.held
            .retain(|held| self.session.annotation(held.id).is_some());
    }

    pub fn group_count(&self) -> usize {
        self.done.len()
    }

    fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn undo(&mut self) -> Option<Vec<usize>> {
        let steps = self.done.pop()?;
        let pages = self.take_steps(steps, EditSession::undo);
        self.undone.push(steps);
        Some(pages)
    }

    pub fn redo(&mut self) -> Option<Vec<usize>> {
        let steps = self.undone.pop()?;
        let pages = self.take_steps(steps, EditSession::redo);
        self.done.push(steps);
        Some(pages)
    }

    fn take_steps(
        &mut self,
        steps: usize,
        step: impl Fn(&mut EditSession) -> Option<recto_edit::Edit>,
    ) -> Vec<usize> {
        let mut pages = BTreeSet::new();
        let mut fields = BTreeSet::new();
        for _ in 0..steps {
            if let Some(edit) = step(&mut self.session) {
                fields.extend(edit.fields);
                pages.extend(edit.pages);
            }
        }
        self.note_change(pages.clone(), fields);
        pages.into_iter().collect()
    }

    pub fn withdraw_last(&mut self) {
        if self.undo().is_some() {
            self.undone.pop();
        }
    }

    pub fn annotation_at(&self, page: usize, point: PagePoint, reach: f32) -> Option<Annotation> {
        if !self.catalogue.is_near(page, point, reach) {
            return None;
        }
        self.session.annotation_at(page, point, reach)
    }

    pub fn lifted(&self) -> Option<AnnotationId> {
        self.lifted
    }

    pub fn lift(&mut self, id: Option<AnnotationId>) {
        if self.lifted == id {
            return;
        }
        let pages: Vec<usize> = [self.lifted, id]
            .into_iter()
            .flatten()
            .filter_map(|id| self.session.annotation(id))
            .map(|annotation| annotation.page)
            .collect();
        self.lifted = id;
        if !pages.is_empty() {
            self.revision += 1;
            for page in pages {
                self.stale.mark(page, self.revision);
            }
        }
    }

    pub fn leave_blank(&mut self, id: Option<FieldId>) {
        if self.blank == id {
            return;
        }
        let pages: BTreeSet<usize> = [self.blank, id]
            .into_iter()
            .flatten()
            .filter_map(|id| self.field(id))
            .filter(|field| !field.value.is_empty())
            .flat_map(|field| field.widgets.iter().map(|widget| widget.page))
            .collect();
        self.blank = id;
        self.mark_stale(pages);
    }

    pub fn is_settled(&self) -> bool {
        self.stale.is_empty()
            && self.ordered.is_none()
            && self.finished.is_none()
            && self.held.is_empty()
    }

    pub fn hold(&mut self, id: AnnotationId, page: usize, look: Look) {
        self.held.push(Held {
            id,
            page,
            look,
            contained_from: self.revision,
            age: 0.0,
        });
    }

    pub fn drop_held(&mut self, id: AnnotationId) {
        self.held.retain(|held| held.id != id);
    }

    pub fn held_on(&self, page: usize) -> impl Iterator<Item = &Held> {
        self.held.iter().filter(move |held| held.page == page)
    }

    pub fn advance(&mut self, beat: Beat) -> bool {
        let mut moving = false;
        for held in &mut self.held {
            moving |= held.advance(beat);
        }
        moving
    }

    pub fn order(&mut self) -> Option<Order> {
        let is_due = !self.stale.is_empty()
            && self.ordered.is_none()
            && self
                .finished
                .as_ref()
                .is_none_or(|(revision, _)| *revision < self.revision);
        if !is_due {
            return None;
        }
        self.ordered = Some(self.revision);
        let without_field = self.blank.and_then(|id| {
            let value = match self.field(id)?.kind {
                FieldKind::Text(_) => FieldValue::Text(String::new()),
                _ => FieldValue::Choices(Vec::new()),
            };
            self.session.preview_field(id, value).ok()
        });
        Some(Order {
            source: without_field.map_or_else(
                || Source::Edited {
                    snapshot: self.session.snapshot(),
                    hidden: self.lifted.into_iter().collect(),
                },
                Source::WithoutField,
            ),
            revision: self.revision,
        })
    }

    pub fn receive(
        &mut self,
        revision: u64,
        result: Result<Document, SaveError>,
    ) -> Option<SaveError> {
        self.ordered = None;
        match result {
            Ok(document) => {
                self.finished = Some((revision, document));
                None
            }
            Err(error) => Some(error),
        }
    }

    pub fn forget_stale_pages(&mut self) {
        self.stale.clear();
        self.held.clear();
    }

    pub fn deliver(&mut self) -> Option<Delivery> {
        if self.finished.is_none() || self.held.iter().any(Held::is_moving) {
            return None;
        }
        let (revision, document) = self.finished.take()?;
        let pages = self.stale.take_up_to(revision);
        self.handed = self.handed.max(revision);
        Some(Delivery { document, pages })
    }

    pub fn release(&mut self, is_drawn: impl Fn(usize) -> bool) {
        let handed = self.handed;
        self.held.retain(|held| {
            let is_contained = held.contained_from <= handed && !held.is_moving();
            let is_overdue = held.age > LONGEST_HOLD.as_secs_f32();
            !(is_contained && (is_drawn(held.page) || is_overdue))
        });
    }

    pub fn mark_saved(&mut self, saved: recto_edit::Saved) {
        self.session.mark_saved(saved);
    }

    pub fn meeting(&self, page: usize, new: &AnnotationContent, color: Color) -> Meeting {
        let AnnotationContent::Markup { style, quads } = new else {
            return Meeting::Nothing;
        };
        for known in self.catalogue.on_page(page) {
            let AnnotationContent::Markup {
                style: known_style,
                quads: known_quads,
            } = &known.content
            else {
                continue;
            };
            if known_style != style || !known.abilities.can_restyle {
                continue;
            }
            let overlap = Overlap::of(known_quads, quads);
            if overlap.covers_both() {
                return Meeting::Same(known.clone());
            }
            if known.color == color && overlap.covers_new() {
                return Meeting::Inside;
            }
            if known.color == color && overlap.covers_known() {
                return Meeting::Extends(known.clone());
            }
        }
        Meeting::Nothing
    }
}

#[derive(Debug)]
pub enum Meeting {
    Nothing,
    Same(Annotation),
    Inside,
    Extends(Annotation),
}

const MOSTLY: f32 = 0.85;

struct Overlap {
    of_known: f32,
    of_new: f32,
}

impl Overlap {
    fn of(known: &[Quad], new: &[Quad]) -> Self {
        let areas =
            |quads: &[Quad]| -> Vec<PageRect> { quads.iter().filter_map(Quad::bounds).collect() };
        let (known, new) = (areas(known), areas(new));
        let size = |areas: &[PageRect]| -> f32 {
            areas.iter().map(|area| area.width() * area.height()).sum()
        };
        let shared: f32 = known
            .iter()
            .flat_map(|known| new.iter().map(move |new| (known, new)))
            .map(|(a, b)| {
                let width = a.right.min(b.right) - a.left.max(b.left);
                let height = a.bottom.min(b.bottom) - a.top.max(b.top);
                width.max(0.0) * height.max(0.0)
            })
            .sum();
        Self {
            of_known: shared / size(&known).max(f32::EPSILON),
            of_new: shared / size(&new).max(f32::EPSILON),
        }
    }

    fn covers_known(&self) -> bool {
        self.of_known > MOSTLY
    }

    fn covers_new(&self) -> bool {
        self.of_new > MOSTLY
    }

    fn covers_both(&self) -> bool {
        self.covers_known() && self.covers_new()
    }
}

fn families_to_write_in(fields: &[FormField]) -> Vec<FontFamily> {
    let takes_letters = |field: &&FormField| {
        matches!(field.kind, FieldKind::Text(_) | FieldKind::DropDown { .. }) && field.is_fillable()
    };
    let mut families = Vec::new();
    for field in fields.iter().filter(takes_letters) {
        if !families.contains(&field.style.font) {
            families.push(field.style.font);
        }
    }
    families
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fonts_of_fields_that_take_letters_are_warmed_up() {
        let field = |number: usize, entries: &str| {
            format!(
                "{number} 0 obj\n<</Type/Annot/Subtype/Widget/T(f{number})/Rect[0 0 90 20]{entries}>>\nendobj\n"
            )
        };
        let file = [
            "%PDF-1.7\n1 0 obj\n<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R 6 0 R 7 0 R]\
             /DA(/Helv 10 Tf 0 g)/DR<</Font<</Helv<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>\
             /Cour<</Type/Font/Subtype/Type1/BaseFont/Courier>>\
             /Time<</Type/Font/Subtype/Type1/BaseFont/Times-Roman>>>>>>>>>>\nendobj\n\
             2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>\nendobj\n\
             3 0 obj\n<</Type/Page/Parent 2 0 R/Annots[4 0 R 5 0 R 6 0 R 7 0 R]>>\nendobj\n"
                .to_owned(),
            field(4, "/FT/Tx/DA(/Cour 10 Tf 0 g)"),
            field(5, "/FT/Tx/DA(/Cour 10 Tf 0 g)"),
            field(6, "/FT/Tx/Ff 1/DA(/Time 10 Tf 0 g)"),
            field(7, "/FT/Btn/DA(/Helv 10 Tf 0 g)"),
            "trailer\n<</Root 1 0 R/Size 8>>\n%%EOF\n".to_owned(),
        ]
        .concat();
        let document = Document::from_bytes(file.into_bytes(), None).expect("the form opens");
        let fields = EditSession::new(document).fields();
        assert_eq!(fields.len(), 4);
        assert_eq!(families_to_write_in(&fields), [FontFamily::Monospace]);
        assert!(families_to_write_in(&fields[2..]).is_empty());
    }

    fn area(left: f32, right: f32) -> Quad {
        Quad::from(PageRect {
            left,
            top: 10.0,
            right,
            bottom: 22.0,
        })
    }

    #[test]
    fn a_page_that_changes_during_a_build_belongs_to_both_builds() {
        let mut stale = StalePages::default();
        stale.mark(4, 1);
        stale.mark(4, 2);
        stale.mark(9, 2);
        assert_eq!(stale.take_up_to(1), [4]);
        assert!(!stale.is_empty());
        assert_eq!(stale.take_up_to(1), [0; 0]);
        assert_eq!(stale.take_up_to(2), [4, 9]);
        assert!(stale.is_empty());
    }

    #[test]
    fn marking_the_same_words_again_meets_the_former_mark() {
        let overlap = |known: Quad, new: Quad| {
            let overlap = Overlap::of(&[known], &[new]);
            (overlap.covers_known(), overlap.covers_new())
        };
        let long = area(10.0, 100.0);
        assert_eq!(overlap(long, area(10.0, 101.0)), (true, true));
        assert_eq!(overlap(long, area(20.0, 60.0)), (false, true));
        assert_eq!(overlap(area(30.0, 50.0), area(10.0, 200.0)), (true, false));
        assert_eq!(overlap(long, area(80.0, 200.0)), (false, false));
        assert_eq!(overlap(long, area(120.0, 200.0)), (false, false));
    }
}
