use crate::annotation::{
    Abilities, Added, Annotation, AnnotationContent, AnnotationId, Frame, Identity, NewAnnotation,
    Style, Target, draw,
};
use crate::base::Base;
use crate::build::{AnnotationChange, Purpose, State, build, dropped_entries};
use crate::drawing::{Assets, Drawing};
use crate::error::{EditError, SaveError};
use crate::file::{DiskFile, FileState, Permissions, replace_file};
use crate::form::{
    FieldId, FieldValue, FormField, FormNotices, FormWriter, TextFit, accept_value,
    value_after_press,
};
use crate::signature::Signatures;
use crate::text::normalize_line_ends;
use recto_document::{Document, PagePoint};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct EditSession {
    base: Arc<Base>,
    steps: Vec<Step>,
    position: usize,
    saved_revision: u64,
    next_revision: u64,
    next_serial: u64,
    author: Option<String>,
    file: Option<DiskFile>,
    next_ticket: AtomicU64,
    last_marked_ticket: u64,
}

struct Step {
    state: State,
    revision: u64,
    edit: Edit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub kind: EditKind,
    pub pages: Vec<usize>,
    pub fields: Vec<FieldId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditKind {
    AddAnnotation,
    ChangeAnnotation,
    MoveAnnotation,
    RemoveAnnotation,
    FillForm,
}

impl Edit {
    fn of(kind: EditKind, pages: Vec<usize>) -> Self {
        Self {
            kind,
            pages,
            fields: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct Snapshot {
    base: Arc<Base>,
    state: State,
    revision: u64,
    ticket: u64,
    file: Option<DiskFile>,
}

#[derive(Clone)]
pub struct FieldPreview(Snapshot);

#[must_use]
pub struct Saved {
    revision: u64,
    ticket: u64,
    file: DiskFile,
}

impl EditSession {
    pub fn new(document: Document) -> Self {
        Self {
            base: Arc::new(Base::new(document)),
            steps: Vec::new(),
            position: 0,
            saved_revision: 0,
            next_revision: 1,
            next_serial: 0,
            author: None,
            file: None,
            next_ticket: AtomicU64::new(1),
            last_marked_ticket: 0,
        }
    }

    pub fn stored_at(mut self, path: impl Into<PathBuf>) -> Self {
        let content = self.base.content(Vec::new());
        self.file = Some(DiskFile::new(path.into(), content, 0));
        self
    }

    pub fn written_by(mut self, author: impl Into<String>) -> Self {
        self.author = Some(normalize_line_ends(&author.into()).replace('\n', " "))
            .filter(|author| !author.trim().is_empty());
        self
    }

    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(|file| file.path.as_path())
    }

    pub fn check_writable(&self) -> Result<(), SaveError> {
        self.base.structure().map(|_| ())
    }

    pub fn permissions(&self) -> Result<Permissions, SaveError> {
        Ok(self
            .base
            .structure()?
            .encryption
            .as_ref()
            .map_or(Permissions::UNRESTRICTED, |encryption| {
                encryption.permissions
            }))
    }

    pub fn signatures(&self) -> &Signatures {
        self.base.signatures()
    }

    fn state(&self) -> State {
        match self.position.checked_sub(1) {
            Some(index) => self.steps[index].state.clone(),
            None => State::default(),
        }
    }

    fn revision(&self) -> u64 {
        match self.position.checked_sub(1) {
            Some(index) => self.steps[index].revision,
            None => 0,
        }
    }

    fn commit(&mut self, state: State, mut edit: Edit) {
        edit.pages.sort_unstable();
        edit.pages.dedup();
        self.steps.truncate(self.position);
        self.steps.push(Step {
            state,
            revision: self.next_revision,
            edit,
        });
        self.next_revision += 1;
        self.position = self.steps.len();
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.revision() != self.saved_revision
    }

    pub fn undoable_edit(&self) -> Option<&Edit> {
        let index = self.position.checked_sub(1)?;
        self.steps.get(index).map(|step| &step.edit)
    }

    pub fn redoable_edit(&self) -> Option<&Edit> {
        self.steps.get(self.position).map(|step| &step.edit)
    }

    pub fn undo(&mut self) -> Option<Edit> {
        let edit = self.undoable_edit().cloned()?;
        self.position -= 1;
        Some(edit)
    }

    pub fn redo(&mut self) -> Option<Edit> {
        let edit = self.redoable_edit().cloned()?;
        self.position += 1;
        Some(edit)
    }
}

impl EditSession {
    pub fn annotations(&self, page: usize) -> Vec<Annotation> {
        let state = self.state();
        let dropped = dropped_entries(&self.base, &state, page, &self.base.page_entries(page));
        let existing = self
            .base
            .annotations(page)
            .iter()
            .map(|stored| &stored.annotation)
            .filter(|annotation| match annotation.id.0 {
                Identity::Existing { index, .. } => !dropped.contains(&index),
                Identity::Added(_) => true,
            })
            .map(|annotation| match state.annotations.get(&annotation.id) {
                Some(AnnotationChange::Changed(changed)) => changed.as_ref().clone(),
                _ => annotation.clone(),
            });
        let added = state
            .annotations
            .values()
            .filter_map(|change| match change {
                AnnotationChange::Added(added) if added.annotation.page == page => {
                    Some(added.annotation.clone())
                }
                _ => None,
            });
        existing.chain(added).collect()
    }

    pub fn annotation(&self, id: AnnotationId) -> Option<Annotation> {
        match (id.0, self.state().annotations.get(&id)) {
            (_, Some(AnnotationChange::Added(added))) => Some(added.annotation.clone()),
            (Identity::Existing { page, .. }, _) => self
                .annotations(page)
                .into_iter()
                .find(|annotation| annotation.id == id),
            _ => None,
        }
    }

    pub fn annotation_at(
        &self,
        page: usize,
        point: PagePoint,
        tolerance: f32,
    ) -> Option<Annotation> {
        self.annotations(page)
            .into_iter()
            .rev()
            .filter(|annotation| annotation.reply_to.is_none())
            .find(|annotation| annotation.content.is_hit_by(point, tolerance))
    }

    pub fn add_annotation(&mut self, new: NewAnnotation) -> Result<AnnotationId, EditError> {
        self.check_page(new.page)?;
        check_new_content(&new.content)?;
        check_opacity(new.opacity)?;
        let abilities = Abilities::full(&new.content);
        if !new.comment.is_empty() && !abilities.can_comment {
            return Err(EditError::NotAllowed);
        }
        let serial = self.next_serial;
        let id = AnnotationId(Identity::Added(serial));
        let now = SystemTime::now();
        let page = new.page;
        let annotation = Annotation {
            id,
            page,
            abilities,
            content: with_clean_text(new.content),
            color: new.color,
            opacity: new.opacity,
            comment: normalize_line_ends(&new.comment),
            author: self.author.clone(),
            modified: Some(now),
            reply_to: None,
            is_signature: new.is_signature,
        };
        let moment = now
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let added = Added {
            annotation,
            name: format!("recto-{moment:x}-{serial}"),
        };
        self.next_serial += 1;
        let mut state = self.state();
        Arc::make_mut(&mut state.annotations).insert(id, AnnotationChange::Added(Arc::new(added)));
        self.commit(state, Edit::of(EditKind::AddAnnotation, vec![page]));
        Ok(id)
    }

    pub fn change_annotation(&mut self, changed: &Annotation) -> Result<(), EditError> {
        let current = self
            .annotation(changed.id)
            .ok_or(EditError::UnknownAnnotation)?;
        check_change(&current, changed)?;
        let kind = if current.content.is_moved_to(&changed.content)
            && current.comment == changed.comment
            && current.color == changed.color
            && current.opacity == changed.opacity
        {
            EditKind::MoveAnnotation
        } else {
            EditKind::ChangeAnnotation
        };
        let next = Annotation {
            content: if current.content == changed.content {
                current.content.clone()
            } else {
                with_clean_text(changed.content.clone())
            },
            color: changed.color,
            opacity: changed.opacity,
            comment: if current.comment == changed.comment {
                current.comment.clone()
            } else {
                normalize_line_ends(&changed.comment)
            },
            ..current.clone()
        };
        if next == current {
            return Ok(());
        }
        let page = current.page;
        let next = Annotation {
            modified: Some(SystemTime::now()),
            ..next
        };
        let mut state = self.state();
        let changes = Arc::make_mut(&mut state.annotations);
        let change = match changes.get(&changed.id) {
            Some(AnnotationChange::Added(added)) => AnnotationChange::Added(Arc::new(Added {
                annotation: next,
                name: added.name.clone(),
            })),
            _ => AnnotationChange::Changed(Arc::new(next)),
        };
        changes.insert(changed.id, change);
        self.commit(state, Edit::of(kind, vec![page]));
        Ok(())
    }

    pub fn move_annotation(&mut self, id: AnnotationId, x: f32, y: f32) -> Result<(), EditError> {
        let mut annotation = self.annotation(id).ok_or(EditError::UnknownAnnotation)?;
        annotation.content = annotation.content.moved(x, y);
        self.change_annotation(&annotation)
    }

    pub fn remove_annotations(&mut self, ids: &[AnnotationId]) -> Result<(), EditError> {
        let mut state = self.state();
        let mut pages = Vec::new();
        let mut known: HashMap<AnnotationId, (usize, bool)> = HashMap::new();
        for id in ids {
            if !known.contains_key(id) {
                let page = state.page_of(*id).ok_or(EditError::UnknownAnnotation)?;
                let listed = self.annotations(page).into_iter();
                known
                    .extend(listed.map(|annotation| {
                        (annotation.id, (page, annotation.abilities.can_remove))
                    }));
            }
            let (page, can_remove) = *known.get(id).ok_or(EditError::UnknownAnnotation)?;
            if !can_remove {
                return Err(EditError::NotAllowed);
            }
            pages.push(page);
            let changes = Arc::make_mut(&mut state.annotations);
            match id.0 {
                Identity::Added(_) => {
                    changes.remove(id);
                }
                Identity::Existing { .. } => {
                    changes.insert(*id, AnnotationChange::Removed);
                }
            }
        }
        if !pages.is_empty() {
            self.commit(state, Edit::of(EditKind::RemoveAnnotation, pages));
        }
        Ok(())
    }

    pub fn drawing(&self, id: AnnotationId) -> Option<Drawing> {
        let annotation = self.annotation(id)?;
        self.draw(
            annotation.page,
            &annotation.content,
            &Style {
                color: annotation.color,
                opacity: annotation.opacity,
                frame: &Frame::default(),
                target: Target::Screen,
            },
        )
    }

    pub fn preview(&self, new: &NewAnnotation) -> Option<Drawing> {
        self.draw(
            new.page,
            &new.content,
            &Style {
                color: new.color,
                opacity: new.opacity,
                frame: &Frame::default(),
                target: Target::Screen,
            },
        )
    }

    fn draw(&self, page: usize, content: &AnnotationContent, style: &Style<'_>) -> Option<Drawing> {
        let geometry = self.base.document.geometry(page)?;
        if !content.is_drawable() {
            return None;
        }
        let mut assets = Assets::starting_at(1);
        draw(content, style, geometry, &mut assets).map(|appearance| appearance.drawing)
    }

    fn check_page(&self, page: usize) -> Result<(), EditError> {
        if page >= self.base.document.page_count() {
            return Err(EditError::UnknownPage);
        }
        self.base
            .page_object(page)
            .map(|_| ())
            .ok_or(EditError::PageNotEditable)
    }
}

fn with_clean_text(mut content: AnnotationContent) -> AnnotationContent {
    if let AnnotationContent::Text(text) = &mut content {
        text.text = normalize_line_ends(&text.text);
    }
    content
}

fn check_opacity(opacity: f32) -> Result<(), EditError> {
    if (0.0..=1.0).contains(&opacity) {
        Ok(())
    } else {
        Err(EditError::InvalidGeometry)
    }
}

fn check_new_content(content: &AnnotationContent) -> Result<(), EditError> {
    if matches!(
        content,
        AnnotationContent::Unsupported { .. } | AnnotationContent::Picture { picture: None, .. }
    ) {
        return Err(EditError::UnsupportedContent);
    }
    if content.is_drawable() {
        Ok(())
    } else {
        Err(EditError::InvalidGeometry)
    }
}

fn check_change(current: &Annotation, changed: &Annotation) -> Result<(), EditError> {
    let abilities = current.abilities;
    let require = |ability: bool| {
        if ability {
            Ok(())
        } else {
            Err(EditError::NotAllowed)
        }
    };
    if changed.page != current.page {
        return Err(EditError::UnsupportedContent);
    }
    require(
        changed.author == current.author
            && changed.reply_to == current.reply_to
            && changed.is_signature == current.is_signature
            && changed.abilities == current.abilities,
    )?;
    check_opacity(changed.opacity)?;
    if current.comment != changed.comment {
        require(abilities.can_comment)?;
    }
    if current.color != changed.color || current.opacity != changed.opacity {
        require(abilities.can_restyle)?;
    }
    if current.content == changed.content {
        return Ok(());
    }
    require(abilities.can_move || abilities.can_resize || abilities.can_restyle)?;
    if !current.content.is_same_kind_as(&changed.content) {
        return Err(EditError::UnsupportedContent);
    }
    if !changed.content.is_drawable() {
        return Err(EditError::InvalidGeometry);
    }
    if current.content.is_moved_to(&changed.content) {
        require(abilities.can_move)
    } else if current.content.is_resized_to(&changed.content) {
        require(abilities.can_resize)
    } else {
        require(abilities.can_restyle)
    }
}

impl EditSession {
    pub fn form_notices(&self) -> &FormNotices {
        &self.base.form().notices
    }

    pub fn fields(&self) -> Vec<FormField> {
        let state = self.state();
        self.base
            .form()
            .fields
            .iter()
            .map(|stored| current_field(&stored.field, &state))
            .collect()
    }

    pub fn field(&self, id: FieldId) -> Option<FormField> {
        let stored = self.base.field(id)?;
        Some(current_field(&stored.field, &self.state()))
    }

    pub fn field_at(&self, page: usize, point: PagePoint) -> Option<(FieldId, usize)> {
        self.base.form().fields.iter().rev().find_map(|stored| {
            let widget = stored.field.widgets.iter().position(|widget| {
                widget.visible && widget.page == page && widget.area.contains(point)
            })?;
            Some((stored.field.id, widget))
        })
    }

    pub fn tab_order(&self, page: usize) -> Vec<(FieldId, usize)> {
        let mut stops: Vec<(usize, FieldId, usize)> = Vec::new();
        for stored in &self.base.form().fields {
            let widgets = stored.field.widgets.iter().zip(&stored.widgets).enumerate();
            for (index, (place, widget)) in widgets {
                if place.page == page && place.visible {
                    stops.push((widget.position_on_page, stored.field.id, index));
                }
            }
        }
        stops.sort_unstable();
        stops
            .into_iter()
            .map(|(_, field, widget)| (field, widget))
            .collect()
    }

    pub fn text_fit(&self, id: FieldId, widget: usize, text: &str) -> Option<TextFit> {
        let form = self.base.form();
        FormWriter::new(&self.base.document, form).fit(self.base.field(id)?, widget, text)
    }

    pub fn rehearse_filling(&self) {
        FormWriter::new(&self.base.document, self.base.form()).load_every_font();
    }

    pub fn set_field(&mut self, id: FieldId, value: FieldValue) -> Result<(), EditError> {
        self.set_fields(vec![(id, value)])
    }

    pub fn preview_field(&self, id: FieldId, value: FieldValue) -> Result<FieldPreview, EditError> {
        let mut snapshot = self.snapshot();
        self.fill(&mut snapshot.state, vec![(id, value)])?;
        Ok(FieldPreview(snapshot))
    }

    pub fn set_fields(&mut self, values: Vec<(FieldId, FieldValue)>) -> Result<(), EditError> {
        let mut state = self.state();
        let filled = self.fill(&mut state, values)?;
        if !filled.fields.is_empty() {
            self.commit(state, filled);
        }
        Ok(())
    }

    fn fill(
        &self,
        state: &mut State,
        values: Vec<(FieldId, FieldValue)>,
    ) -> Result<Edit, EditError> {
        let mut filled = Edit::of(EditKind::FillForm, Vec::new());
        for (id, value) in values {
            let stored = self.base.field(id).ok_or(EditError::UnknownField)?;
            let current = current_field(&stored.field, state);
            let value = accept_value(&current, value)?;
            if value == current.value {
                continue;
            }
            let widgets = &stored.field.widgets;
            filled
                .pages
                .extend(widgets.iter().map(|widget| widget.page));
            if !filled.fields.contains(&id) {
                filled.fields.push(id);
            }
            let fields = Arc::make_mut(&mut state.fields);
            if value == stored.field.value {
                fields.remove(&id);
            } else {
                fields.insert(id, Arc::new(value));
            }
        }
        Ok(filled)
    }

    pub fn press_button(&mut self, id: FieldId, widget: usize) -> Result<(), EditError> {
        let field = self.field(id).ok_or(EditError::UnknownField)?;
        let value = value_after_press(&field, widget)?;
        self.set_field(id, value)
    }
}

fn current_field(field: &FormField, state: &State) -> FormField {
    let mut field = field.clone();
    if let Some(value) = state.fields.get(&field.id) {
        field.value = value.as_ref().clone();
    }
    field
}

impl EditSession {
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            base: self.base.clone(),
            state: self.state(),
            revision: self.revision(),
            ticket: self.next_ticket.fetch_add(1, Ordering::Relaxed),
            file: self.file.clone(),
        }
    }

    pub fn file_state(&self) -> Option<FileState> {
        self.file.as_ref().map(DiskFile::state)
    }

    pub fn save(&mut self) -> Result<(), SaveError> {
        let saved = self.snapshot().save()?;
        self.mark_saved(saved);
        Ok(())
    }

    pub fn save_as(&mut self, path: &Path) -> Result<(), SaveError> {
        let saved = self.snapshot().save_as(path)?;
        self.mark_saved(saved);
        Ok(())
    }

    pub fn mark_saved(&mut self, saved: Saved) {
        if saved.ticket < self.last_marked_ticket {
            return;
        }
        self.last_marked_ticket = saved.ticket;
        self.saved_revision = saved.revision;
        self.file = Some(saved.file);
    }
}

impl FieldPreview {
    pub fn document(&self) -> Result<Document, SaveError> {
        self.0.document()
    }
}

impl Snapshot {
    pub fn document(&self) -> Result<Document, SaveError> {
        self.document_without(&[])
    }

    pub fn document_without(&self, hidden: &[AnnotationId]) -> Result<Document, SaveError> {
        let purpose = Purpose::Display { without: hidden };
        Ok(build(&self.base, &self.state, purpose)?.document)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, SaveError> {
        Ok([self.base.bytes(), &self.update()?].concat())
    }

    pub fn save(&self) -> Result<Saved, SaveError> {
        let file = self.file.as_ref().ok_or(SaveError::NoFile)?;
        let content = self.base.content(self.update()?);
        file.replace(content, self.ticket, |state| match state {
            FileState::Unchanged => None,
            FileState::Changed => Some(SaveError::ChangedOnDisk),
            FileState::Missing => Some(SaveError::Missing),
        })?;
        Ok(Saved {
            revision: self.revision,
            ticket: self.ticket,
            file: file.clone(),
        })
    }

    pub fn save_as(&self, path: &Path) -> Result<Saved, SaveError> {
        let content = self.base.content(self.update()?);
        let similar = self.file.as_ref().map(|file| file.path.as_path());
        replace_file(path, &content, similar)?;
        Ok(Saved {
            revision: self.revision,
            ticket: self.ticket,
            file: DiskFile::new(path.to_path_buf(), content, self.ticket),
        })
    }

    fn update(&self) -> Result<Vec<u8>, SaveError> {
        if self.state.is_empty() {
            return Ok(Vec::new());
        }
        Ok(build(&self.base, &self.state, Purpose::Saving)?.update)
    }
}
