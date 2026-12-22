use crate::annotation::{
    Added, Annotation, AnnotationId, Frame, Identity, StoredAnnotation, Style, Target, draw,
    keep_upright, turns_with_page, write_added, write_changed,
};
use crate::base::Base;
use crate::error::SaveError;
use crate::file::{Dictionary, Value};
use crate::form::{FieldId, FieldValue, FormWriter};
use crate::workspace::Workspace;
use recto_document::hayro_syntax::object::{Dict, MaybeRef, Name, Object, ObjectIdentifier};
use recto_document::{Document, PageGeometry};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    pub annotations: Arc<BTreeMap<AnnotationId, AnnotationChange>>,
    pub fields: Arc<BTreeMap<FieldId, Arc<FieldValue>>>,
}

#[derive(Debug, Clone)]
pub(crate) enum AnnotationChange {
    Added(Arc<Added>),
    Changed(Arc<Annotation>),
    Removed,
}

impl State {
    pub fn is_empty(&self) -> bool {
        self.annotations.is_empty() && self.fields.is_empty()
    }

    pub fn page_of(&self, id: AnnotationId) -> Option<usize> {
        match (id.0, self.annotations.get(&id)) {
            (Identity::Existing { page, .. }, _) => Some(page),
            (Identity::Added(_), Some(AnnotationChange::Added(added))) => {
                Some(added.annotation.page)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Purpose<'a> {
    Saving,
    Display { without: &'a [AnnotationId] },
}

impl Purpose<'_> {
    fn hides(&self, id: AnnotationId) -> bool {
        matches!(self, Self::Display { without } if without.contains(&id))
    }

    fn target(&self) -> Target {
        match self {
            Self::Saving => Target::File,
            Self::Display { .. } => Target::Screen,
        }
    }
}

pub(crate) struct Built {
    pub document: Document,
    pub update: Vec<u8>,
}

impl Built {
    fn unchanged(base: &Base) -> Self {
        Self {
            document: base.document.clone(),
            update: Vec::new(),
        }
    }
}

pub(crate) fn build(base: &Base, state: &State, purpose: Purpose<'_>) -> Result<Built, SaveError> {
    let mut pages: BTreeSet<usize> = state
        .annotations
        .keys()
        .filter_map(|id| state.page_of(*id))
        .collect();
    if let Purpose::Display { without } = purpose {
        pages.extend(without.iter().filter_map(|id| state.page_of(*id)));
        pages.extend(pages_needing_display_help(base));
    }
    let completes_form = purpose.target() == Target::Screen && has_undrawn_fields(base);
    if pages.is_empty() && state.fields.is_empty() && !completes_form {
        return Ok(Built::unchanged(base));
    }

    let structure = base.structure()?;
    let mut workspace = Workspace::new(&base.document, structure.next_object_number);
    for page in pages {
        write_page(base, state, purpose, page, &mut workspace)?;
    }
    if completes_form || !state.fields.is_empty() {
        let form = base.form();
        let completes_form = completes_form || form.needs_appearances;
        let mut writer = FormWriter::new(&base.document, form);
        for stored in &form.fields {
            match state.fields.get(&stored.field.id) {
                Some(value) => writer.change(stored, value, &mut workspace)?,
                None if completes_form
                    && (purpose.target() == Target::File || workspace.has_room_for_display()) =>
                {
                    writer.complete(stored, &mut workspace)?;
                }
                None => {}
            }
        }
        if !state.fields.is_empty() {
            writer.settle(&mut workspace)?;
        }
    }
    let objects = workspace.finish()?;
    if objects.is_empty() {
        return Ok(Built::unchanged(base));
    }
    let update = objects.render(structure, base.bytes())?;
    let document =
        Document::from_bytes([base.bytes(), &update].concat(), base.password.as_deref())?;
    let is_intact =
        document.page_count() == base.document.page_count() && objects.are_stored_in(&document);
    if is_intact {
        Ok(Built { document, update })
    } else {
        Err(SaveError::Unverified)
    }
}

fn pages_needing_display_help(base: &Base) -> impl Iterator<Item = usize> {
    (0..base.document.page_count()).filter(|page| {
        let is_turned = base.document.geometry(*page).is_some_and(turns_with_page);
        base.annotations(*page).iter().any(|stored| {
            stored.annotation.reply_to.is_none()
                && (!stored.has_appearance || stored.stays_upright && is_turned)
        }) && base.page_object(*page).is_some()
    })
}

fn has_undrawn_fields(base: &Base) -> bool {
    let form = base.form();
    form.needs_appearances
        || form.fields.iter().any(|stored| {
            let is_on = !stored.field.value.is_empty();
            stored.widgets.iter().any(|widget| {
                let lacks_state = widget.state.is_some() && !widget.has_stored_state;
                !widget.is_drawn || lacks_state && is_on
            })
        })
}

fn write_page(
    base: &Base,
    state: &State,
    purpose: Purpose<'_>,
    page: usize,
    workspace: &mut Workspace<'_>,
) -> Result<(), SaveError> {
    let page_object = base.page_object(page).ok_or(SaveError::Damaged)?;
    let geometry = base.document.geometry(page).ok_or(SaveError::Damaged)?;
    let entries = base.page_entries(page);
    let dropped = dropped_entries(base, state, page, &entries);
    let known: HashMap<AnnotationId, &StoredAnnotation> = base
        .annotations(page)
        .iter()
        .map(|stored| (stored.annotation.id, stored))
        .collect();
    let mut remaining = Vec::with_capacity(entries.len());
    let mut list_changed = !dropped.is_empty();

    for (index, entry) in entries.into_iter().enumerate() {
        let id = AnnotationId(Identity::Existing { page, index });
        if dropped.contains(&index) {
            continue;
        }
        if purpose.hides(id) {
            list_changed = true;
            continue;
        }
        let object = entry.as_obj_ref().map(ObjectIdentifier::from);
        let rewritten = match known.get(&id) {
            Some(stored) => {
                let source = dictionary_of(base, &entry);
                source
                    .map(|source| {
                        rewrite_existing(state, purpose, stored, &source, geometry, workspace)
                    })
                    .transpose()?
                    .flatten()
            }
            None => None,
        };
        match (rewritten, object) {
            (Some(dictionary), Some(object)) => {
                workspace.replace(object, dictionary);
                remaining.push(Value::Reference(object));
            }
            (Some(dictionary), None) => {
                let object = workspace.assets.objects.reserve();
                workspace.replace(object, dictionary);
                remaining.push(Value::Reference(object));
                list_changed = true;
            }
            (None, _) => remaining.push(Value::copy_entry(entry)?),
        }
    }

    for (id, change) in state.annotations.iter() {
        let AnnotationChange::Added(added) = change else {
            continue;
        };
        if added.annotation.page != page || purpose.hides(*id) {
            continue;
        }
        if let Some(dictionary) = write_added(
            added,
            page_object,
            geometry,
            &mut workspace.assets,
            purpose.target(),
        ) {
            let object = workspace.assets.objects.reserve();
            workspace.replace(object, dictionary);
            remaining.push(Value::Reference(object));
            list_changed = true;
        }
    }

    if list_changed {
        workspace
            .edit(page_object)?
            .set("Annots", Value::Array(remaining));
    }
    Ok(())
}

fn dictionary_of<'a>(base: &'a Base, entry: &MaybeRef<Object<'a>>) -> Option<Dict<'a>> {
    match entry {
        MaybeRef::Ref(reference) => base
            .document
            .pdf()
            .xref()
            .get::<Dict<'a>>((*reference).into()),
        MaybeRef::NotRef(Object::Dict(dictionary)) => Some(dictionary.clone()),
        MaybeRef::NotRef(_) => None,
    }
}

fn rewrite_existing(
    state: &State,
    purpose: Purpose<'_>,
    stored: &StoredAnnotation,
    source: &Dict<'_>,
    geometry: &PageGeometry,
    workspace: &mut Workspace<'_>,
) -> Result<Option<Dictionary>, SaveError> {
    let before = &stored.annotation;
    let current = match state.annotations.get(&before.id) {
        Some(AnnotationChange::Changed(current)) => Some(current.as_ref()),
        _ => None,
    };
    let rewritten = match current {
        Some(current) => Some(write_changed(
            source,
            Dictionary::copy_of(source)?,
            before,
            current,
            geometry,
            &mut workspace.assets,
            purpose.target(),
        )),
        None => None,
    };
    let is_redrawn = rewritten
        .as_ref()
        .is_some_and(|rewritten| rewritten.is_redrawn);
    let is_shown = purpose.target() == Target::Screen
        && before.reply_to.is_none()
        && workspace.has_room_for_display();
    let needs_turning =
        is_shown && stored.has_appearance && stored.stays_upright && turns_with_page(geometry);
    let needs_drawing = !stored.has_appearance && (is_shown || current.is_some());
    if is_redrawn || !(needs_turning || needs_drawing) {
        return Ok(rewritten.map(|rewritten| rewritten.dictionary));
    }
    let mut dictionary = match rewritten {
        Some(rewritten) => rewritten.dictionary,
        None => Dictionary::copy_of(source)?,
    };
    if needs_turning {
        keep_upright(&mut dictionary, source, geometry, &mut workspace.assets);
        return Ok(Some(dictionary));
    }
    let shown = current.unwrap_or(before);
    let style = Style {
        color: shown.color,
        opacity: shown.opacity,
        frame: &Frame::default(),
        target: purpose.target(),
    };
    if let Some(appearance) = draw(&shown.content, &style, geometry, &mut workspace.assets) {
        let stream = workspace.assets.objects.add(appearance.stream);
        let area = appearance.area;
        dictionary.set("AP", Dictionary::new().with("N", stream));
        dictionary.set("Rect", Value::numbers([area.x0, area.y0, area.x1, area.y1]));
    }
    Ok(Some(dictionary))
}

pub(crate) fn dropped_entries(
    base: &Base,
    state: &State,
    page: usize,
    entries: &[MaybeRef<Object<'_>>],
) -> HashSet<usize> {
    let mut dropped: HashSet<usize> = state
        .annotations
        .iter()
        .filter_map(|(id, change)| match (id.0, change) {
            (Identity::Existing { page: own, index }, AnnotationChange::Removed) if own == page => {
                Some(index)
            }
            _ => None,
        })
        .collect();
    if dropped.is_empty() {
        return dropped;
    }
    let mut followers: HashMap<ObjectIdentifier, Vec<usize>> = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(leader) = leader_of(base, entry) {
            followers.entry(leader).or_default().push(index);
        }
    }
    for (index, entry) in entries.iter().enumerate() {
        if let Some(object) = entry.as_obj_ref() {
            followers.entry(object.into()).or_default().push(index);
        }
    }
    let mut pending: Vec<usize> = dropped.iter().copied().collect();
    while let Some(index) = pending.pop() {
        let object = entries.get(index).and_then(MaybeRef::as_obj_ref);
        let following = object.and_then(|object| followers.remove(&object.into()));
        for follower in following.into_iter().flatten() {
            if dropped.insert(follower) {
                pending.push(follower);
            }
        }
    }
    dropped
}

fn leader_of(base: &Base, entry: &MaybeRef<Object<'_>>) -> Option<ObjectIdentifier> {
    let dictionary = dictionary_of(base, entry)?;
    let key = match dictionary.get::<Name<'_>>("Subtype").as_deref() {
        Some(b"Popup") => "Parent",
        Some(b"Widget" | b"Link") => return None,
        _ => "IRT",
    };
    dictionary.get_ref(key).map(ObjectIdentifier::from)
}
