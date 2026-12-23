use crate::error::SaveError;
use crate::file::{Dictionary, Value};
use crate::form::appearance::{
    Fonts, TextLook, TextShape, WidgetFrame, draw_caption, draw_list, draw_text_field, draw_toggle,
    plan_text, visible_rows,
};
use crate::form::model::{FieldKind, FieldValue, TextFit, TextOptions, Xfa};
use crate::form::read::{Form, StoredField, StoredWidget, form_dictionary};
use crate::workspace::Workspace;
use recto_document::Document;
use recto_document::hayro_syntax::object::{Dict, MaybeRef, Object, ObjectIdentifier};
use std::collections::HashSet;

const TREE_DEPTH_LIMIT: usize = 32;

pub(crate) struct FormWriter<'a> {
    document: &'a Document,
    form: &'a Form,
    fonts: Fonts<'a>,
}

impl<'a> FormWriter<'a> {
    pub fn new(document: &'a Document, form: &'a Form) -> Self {
        Self {
            document,
            form,
            fonts: Fonts::new(form_dictionary(document).as_ref()),
        }
    }

    pub fn change(
        &mut self,
        stored: &StoredField,
        value: &FieldValue,
        workspace: &mut Workspace<'_>,
    ) -> Result<(), SaveError> {
        for node in &stored.nodes {
            let has_inherited_value = self.inherits_value(*node);
            let node = workspace.edit(*node)?;
            node.remove("RV");
            write_value(node, stored, value);
            if has_inherited_value && !node.contains("V") {
                node.set("V", Value::Array(Vec::new()));
            }
        }
        let nodes: HashSet<ObjectIdentifier> = stored.nodes.iter().copied().collect();
        let switched_on = widgets_switched_on(stored, value);
        for (index, widget) in stored.widgets.iter().enumerate() {
            let appearance = self.appearance(stored, widget, value, workspace)?;
            let dictionary = workspace.edit(widget.object)?;
            if !nodes.contains(&widget.object) {
                for key in ["V", "RV", "I"] {
                    dictionary.remove(key);
                }
            }
            set_state(dictionary, widget, switched_on.contains(&index));
            if let Some(appearance) = appearance {
                dictionary.set("AP", appearance);
            }
        }
        Ok(())
    }

    fn inherits_value(&self, node: ObjectIdentifier) -> bool {
        let xref = self.document.pdf().xref();
        let mut visited = HashSet::from([node]);
        let mut current = xref.get::<Dict<'_>>(node);
        while let Some(parent) = current
            .as_ref()
            .and_then(|node| node.get_ref("Parent"))
            .map(ObjectIdentifier::from)
        {
            if visited.len() > TREE_DEPTH_LIMIT || !visited.insert(parent) {
                return false;
            }
            current = xref.get::<Dict<'_>>(parent);
            if current.as_ref().is_some_and(|node| node.contains_key("V")) {
                return true;
            }
        }
        false
    }

    pub fn settle(&self, workspace: &mut Workspace<'_>) -> Result<(), SaveError> {
        if self.form.notices.xfa != Xfa::None {
            self.remove_from_form(&["XFA"], workspace)?;
            self.remove_from_catalog("NeedsRendering", workspace)?;
        }
        if self.form.needs_appearances {
            self.remove_from_form(&["NeedAppearances"], workspace)?;
        }
        Ok(())
    }

    pub fn complete(
        &mut self,
        stored: &StoredField,
        workspace: &mut Workspace<'_>,
    ) -> Result<(), SaveError> {
        let shows_value = matches!(
            stored.field.kind,
            FieldKind::Text(_) | FieldKind::DropDown { .. } | FieldKind::ListBox { .. }
        );
        let value = &stored.field.value;
        let switched_on = widgets_switched_on(stored, value);
        for (index, widget) in stored.widgets.iter().enumerate() {
            let is_outdated = self.form.needs_appearances && shows_value;
            if (!widget.is_drawn || is_outdated)
                && let Some(appearance) = self.appearance(stored, widget, value, workspace)?
            {
                workspace.edit(widget.object)?.set("AP", appearance);
            }
            let state_is_reliable =
                widget.is_drawn && widget.has_stored_state && !self.form.needs_appearances;
            if widget.state.is_some() && !state_is_reliable {
                let is_on = switched_on.contains(&index);
                set_state(workspace.edit(widget.object)?, widget, is_on);
            }
        }
        Ok(())
    }

    pub fn load_every_font(&mut self) {
        let xref = self.document.pdf().xref();
        for widget in self.form.fields.iter().flat_map(|field| &field.widgets) {
            if let Some(source) = xref.get::<Dict<'_>>(widget.object) {
                self.fonts.load(widget.appearance.font.as_deref(), &source);
            }
        }
    }

    pub fn fit(&mut self, stored: &StoredField, widget: usize, text: &str) -> Option<TextFit> {
        let shape = match &stored.field.kind {
            FieldKind::Text(options) => shape_of(options),
            FieldKind::DropDown { .. } => TextShape::SingleLine,
            _ => return None,
        };
        let widget = stored.widgets.get(widget)?;
        let source = self.document.pdf().xref().get::<Dict<'_>>(widget.object)?;
        let frame = WidgetFrame::of(&source)?;
        let font = self.fonts.load(widget.appearance.font.as_deref(), &source);
        let look = TextLook {
            frame: &frame,
            font: &font,
            appearance: &widget.appearance,
            alignment: widget.alignment,
        };
        let plan = plan_text(&look, &shape, text);
        Some(TextFit {
            size: plan.size as f32,
            fits: plan.fits,
        })
    }

    fn appearance(
        &mut self,
        stored: &StoredField,
        widget: &StoredWidget,
        value: &FieldValue,
        workspace: &mut Workspace<'_>,
    ) -> Result<Option<Dictionary>, SaveError> {
        if widget.state.is_some() && widget.is_drawn {
            return Ok(None);
        }
        let xref = self.document.pdf().xref();
        let Some(source) = xref.get::<Dict<'_>>(widget.object) else {
            return Ok(None);
        };
        let Some(frame) = WidgetFrame::of(&source) else {
            return Ok(None);
        };
        let assets = &mut workspace.assets;
        if let Some(state) = &widget.state {
            let is_radio = matches!(stored.field.kind, FieldKind::RadioGroup { .. });
            let ink = &widget.appearance.ink;
            let mut states = Dictionary::new();
            for (name, is_on) in [(state.as_slice(), true), (b"Off", false)] {
                let stream = draw_toggle(&frame, is_radio, is_on, ink, assets);
                let stream = assets.objects.add(stream);
                states.set_raw(name, Value::Reference(stream));
            }
            return Ok(Some(Dictionary::new().with("N", states)));
        }
        let font = self.fonts.load(widget.appearance.font.as_deref(), &source);
        let look = TextLook {
            frame: &frame,
            font: &font,
            appearance: &widget.appearance,
            alignment: widget.alignment,
        };
        let stream = match (&stored.field.kind, value) {
            (FieldKind::Text(options), FieldValue::Text(text)) => draw_text_field(
                &look,
                &shape_of(options),
                &visible_text(options, text),
                assets,
            ),
            (FieldKind::DropDown { options, .. }, value) => {
                let text = match value {
                    FieldValue::Text(text) => text.as_str(),
                    FieldValue::Choices(chosen) => chosen
                        .first()
                        .and_then(|index| options.get(*index))
                        .map_or("", String::as_str),
                };
                draw_text_field(&look, &TextShape::SingleLine, text, assets)
            }
            (FieldKind::ListBox { options, .. }, FieldValue::Choices(chosen)) => {
                let rows = visible_rows(&frame, &widget.appearance);
                let first = first_visible_row(&source, chosen, options.len(), rows);
                draw_list(&look, options, chosen, first, assets)
            }
            (FieldKind::PushButton, _) => draw_caption(&look, assets),
            _ => return Ok(None),
        };
        let stream = assets.objects.add(stream);
        Ok(Some(Dictionary::new().with("N", stream)))
    }

    fn catalog(&self) -> Option<Dict<'a>> {
        let xref = self.document.pdf().xref();
        xref.get::<Dict<'_>>(xref.root_id())
    }

    fn remove_from_catalog(
        &self,
        key: &str,
        workspace: &mut Workspace<'_>,
    ) -> Result<(), SaveError> {
        if self
            .catalog()
            .is_some_and(|catalog| catalog.contains_key(key))
        {
            workspace
                .edit(self.document.pdf().xref().root_id())?
                .remove(key);
        }
        Ok(())
    }

    fn remove_from_form(
        &self,
        keys: &[&str],
        workspace: &mut Workspace<'_>,
    ) -> Result<(), SaveError> {
        let root = self.document.pdf().xref().root_id();
        let form = self
            .catalog()
            .and_then(|catalog| catalog.get_raw::<Object<'_>>("AcroForm"));
        let form = match form {
            Some(MaybeRef::Ref(form)) => Some(workspace.edit(ObjectIdentifier::from(form))?),
            _ => match workspace.edit(root)?.get_mut("AcroForm") {
                Some(Value::Dictionary(form)) => Some(form),
                _ => None,
            },
        };
        if let Some(form) = form {
            for key in keys {
                form.remove(key);
            }
        }
        Ok(())
    }
}

fn widgets_switched_on(stored: &StoredField, value: &FieldValue) -> HashSet<usize> {
    match value {
        FieldValue::Choices(chosen) => chosen
            .first()
            .and_then(|choice| stored.field.choices().get(*choice))
            .map(|choice| choice.widgets.iter().copied().collect())
            .unwrap_or_default(),
        FieldValue::Text(_) => HashSet::new(),
    }
}

fn set_state(dictionary: &mut Dictionary, widget: &StoredWidget, is_on: bool) {
    if let Some(state) = &widget.state {
        let state = if is_on { state } else { &b"Off"[..] };
        dictionary.set("AS", Value::Name(state.to_vec()));
    }
}

fn write_value(node: &mut Dictionary, stored: &StoredField, value: &FieldValue) {
    let export = |index: &usize| {
        stored
            .export_values
            .get(*index)
            .map(|export| Value::String(export.clone()))
    };
    match (&stored.field.kind, value) {
        (
            FieldKind::CheckBox { .. } | FieldKind::RadioGroup { .. },
            FieldValue::Choices(chosen),
        ) => {
            let state = chosen
                .first()
                .and_then(|index| stored.states.get(*index))
                .map_or(&b"Off"[..], Vec::as_slice);
            node.set("V", Value::Name(state.to_vec()));
        }
        (_, FieldValue::Text(text)) => {
            node.set("V", Value::text(text));
            node.remove("I");
        }
        (FieldKind::ListBox { .. }, FieldValue::Choices(chosen)) => {
            let exports: Vec<Value> = chosen.iter().filter_map(export).collect();
            match <[Value; 1]>::try_from(exports) {
                Ok([single]) => node.set("V", single),
                Err(exports) if exports.is_empty() => {
                    node.remove("V");
                }
                Err(exports) => node.set("V", Value::Array(exports)),
            }
            write_selection(node, chosen);
        }
        (_, FieldValue::Choices(chosen)) => {
            let export = chosen.first().and_then(export);
            node.set("V", export.unwrap_or_else(|| Value::text("")));
            write_selection(node, chosen);
        }
    }
}

fn write_selection(node: &mut Dictionary, chosen: &[usize]) {
    if chosen.is_empty() {
        node.remove("I");
    } else {
        let indices = chosen
            .iter()
            .map(|index| Value::Integer(*index as i64))
            .collect();
        node.set("I", Value::Array(indices));
    }
}

fn shape_of(options: &TextOptions) -> TextShape {
    match options.max_length {
        Some(cells) if options.comb => TextShape::Comb(cells),
        _ if options.multiline => TextShape::Multiline,
        _ => TextShape::SingleLine,
    }
}

fn visible_text(options: &TextOptions, text: &str) -> String {
    if options.password {
        "*".repeat(text.chars().count())
    } else {
        text.to_owned()
    }
}

fn first_visible_row(
    widget: &Dict<'_>,
    chosen: &[usize],
    option_count: usize,
    row_count: usize,
) -> usize {
    let stored = widget
        .get::<i32>("TI")
        .and_then(|row| usize::try_from(row).ok())
        .unwrap_or_default();
    let last_start = option_count.saturating_sub(row_count);
    let start = match chosen.first() {
        Some(first) if (stored..stored.saturating_add(row_count)).contains(first) => stored,
        Some(first) => *first,
        None => stored,
    };
    start.min(last_start)
}
