use crate::annotation::Alignment;
use crate::form::model::{
    ButtonChoice, FieldId, FieldKind, FieldScripts, FieldStyle, FieldValue, FieldWidget, FormField,
    FormNotices, TextOptions, Xfa,
};
use crate::form::template::CalculatedNames;
use crate::text::{DefaultAppearance, DocumentFont, FontFamily};
use kurbo::Rect;
use recto_document::hayro_syntax::object::{
    Array, Dict, Name, Object, ObjectIdentifier, Rect as PdfRect, Stream, String as PdfString,
};
use recto_document::{Document, decode_text_string, unpack_within};
use std::collections::{HashMap, HashSet};

const TREE_DEPTH_LIMIT: usize = 32;
const FIELD_LIMIT: usize = 200_000;
const STATE_LIMIT: usize = 64;
const LOCK_LIMIT: usize = 64;
const NAME_LENGTH_LIMIT: usize = 4096;
const CONTENT_BUDGET: usize = 256 << 20;
const STREAM_VALUE_COST: usize = 1 << 20;
const LARGEST_STREAM_VALUE: usize = 16 << 20;
const HIDDEN: u32 = 1 << 1;
const NO_VIEW: u32 = 1 << 5;

const READ_ONLY: u32 = 1;
const REQUIRED: u32 = 1 << 1;
const MULTILINE: u32 = 1 << 12;
const PASSWORD: u32 = 1 << 13;
const NO_TOGGLE_TO_OFF: u32 = 1 << 14;
const RADIO: u32 = 1 << 15;
const PUSH_BUTTON: u32 = 1 << 16;
const COMBO: u32 = 1 << 17;
const EDITABLE: u32 = 1 << 18;
const FILE_SELECT: u32 = 1 << 20;
const MULTIPLE_SELECTION: u32 = 1 << 21;
const COMB: u32 = 1 << 24;
const RADIOS_IN_UNISON: u32 = 1 << 25;

#[derive(Debug, Default)]
pub(crate) struct Form {
    pub fields: Vec<StoredField>,
    pub notices: FormNotices,
    pub needs_appearances: bool,
    pub signature_fields: Vec<(String, ObjectIdentifier)>,
}

#[derive(Debug, Clone)]
pub(crate) struct StoredField {
    pub field: FormField,
    pub nodes: Vec<ObjectIdentifier>,
    pub widgets: Vec<StoredWidget>,
    pub states: Vec<Vec<u8>>,
    pub export_values: Vec<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub(crate) struct StoredWidget {
    pub object: ObjectIdentifier,
    pub state: Option<Vec<u8>>,
    pub is_drawn: bool,
    pub has_stored_state: bool,
    state_is_guessed: bool,
    pub appearance: DefaultAppearance,
    pub alignment: Alignment,
    pub position_on_page: usize,
    is_on: bool,
    position_in_field: usize,
}

#[derive(Clone)]
struct Inherited<'a> {
    name: String,
    kind: Option<Name<'a>>,
    flags: u32,
    value: Option<Object<'a>>,
    selection: Option<Array<'a>>,
    options: Option<Array<'a>>,
    appearance: Option<PdfString<'a>>,
    quadding: i32,
    max_length: Option<i32>,
    label: Option<String>,
    scripts: FieldScripts,
}

struct WidgetPlace {
    page: usize,
    index: usize,
}

struct Reader<'a> {
    document: &'a Document,
    places: HashMap<ObjectIdentifier, WidgetPlace>,
    calculated: HashSet<ObjectIdentifier>,
    visited: HashSet<ObjectIdentifier>,
    fields: Vec<(StoredField, Inherited<'a>)>,
    positions: HashMap<(String, u8), usize>,
    content_budget: usize,
    signature_fields: Vec<(String, ObjectIdentifier)>,
}

pub(crate) fn form_dictionary(document: &Document) -> Option<Dict<'_>> {
    let xref = document.pdf().xref();
    xref.get::<Dict<'_>>(xref.root_id())?
        .get::<Dict<'_>>("AcroForm")
}

pub(crate) fn read_form(document: &Document) -> Form {
    let Some(form) = form_dictionary(document) else {
        return Form::default();
    };
    let calculated = form
        .get::<Array<'_>>("CO")
        .map(|order| {
            order
                .raw_iter()
                .filter_map(|entry| entry.as_obj_ref().map(ObjectIdentifier::from))
                .collect()
        })
        .unwrap_or_default();
    let mut reader = Reader {
        document,
        places: places_of_widgets(document),
        calculated,
        visited: HashSet::new(),
        fields: Vec::new(),
        positions: HashMap::new(),
        content_budget: CONTENT_BUDGET,
        signature_fields: Vec::new(),
    };
    let root = Inherited::root(&form);
    if let Some(fields) = form.get::<Array<'_>>("Fields") {
        for entry in fields.raw_iter() {
            if let Some(id) = entry.as_obj_ref() {
                reader.walk(id.into(), &root, TREE_DEPTH_LIMIT);
            }
        }
    }
    reader.collect_unlisted_widgets(&root);

    let needs_appearances = form.get::<bool>("NeedAppearances").unwrap_or(false);
    let mut fields: Vec<StoredField> = reader
        .fields
        .into_iter()
        .map(|(mut stored, own)| {
            stored.group_choices(&own, needs_appearances);
            stored
        })
        .collect();
    lock_signed_fields(document, &reader.signature_fields, &mut fields);
    let calculated_in_template = if fields.is_empty() {
        CalculatedNames::default()
    } else {
        CalculatedNames::read(&form)
    };
    let calculated_fields = fields
        .iter()
        .filter(|StoredField { field, .. }| {
            field.scripts.calculates || calculated_in_template.covers(&field.name)
        })
        .map(|stored| stored.field.id)
        .collect();
    let has_field_scripts = fields
        .iter()
        .any(|stored| stored.field.scripts != FieldScripts::default());
    Form {
        notices: FormNotices {
            xfa: xfa_kind(&form, fields.is_empty()),
            calculated_fields,
            contains_scripts: has_field_scripts || has_document_scripts(document),
        },
        needs_appearances,
        signature_fields: reader.signature_fields,
        fields,
    }
}

fn catalog(document: &Document) -> Option<Dict<'_>> {
    let xref = document.pdf().xref();
    xref.get::<Dict<'_>>(xref.root_id())
}

enum Lock {
    All,
    Only(HashSet<String>),
    AllExcept(HashSet<String>),
}

impl Lock {
    fn read(rules: &Dict<'_>) -> Option<Self> {
        let names = || {
            rules
                .get::<Array<'_>>("Fields")
                .map(|names| {
                    names
                        .iter::<PdfString<'_>>()
                        .map(|name| decode_text_string(name.as_bytes()))
                        .collect()
                })
                .unwrap_or_default()
        };
        match rules.get::<Name<'_>>("Action")?.as_ref() {
            b"All" => Some(Self::All),
            b"Include" => Some(Self::Only(names())),
            b"Exclude" => Some(Self::AllExcept(names())),
            _ => None,
        }
    }

    fn covers(&self, name: &str) -> bool {
        let is_named = |names: &HashSet<String>| {
            let parents = name.match_indices('.').map(|(end, _)| &name[..end]);
            parents.chain([name]).any(|name| names.contains(name))
        };
        match self {
            Self::All => true,
            Self::Only(names) => is_named(names),
            Self::AllExcept(names) => !is_named(names),
        }
    }
}

fn lock_signed_fields(
    document: &Document,
    signature_fields: &[(String, ObjectIdentifier)],
    fields: &mut [StoredField],
) {
    let xref = document.pdf().xref();
    for (_, id) in signature_fields.iter().take(LOCK_LIMIT) {
        let Some(field) = xref.get::<Dict<'_>>(*id) else {
            continue;
        };
        let Some(signature) = field.get::<Dict<'_>>("V") else {
            continue;
        };
        let signed_rules = signature
            .get::<Array<'_>>("Reference")
            .and_then(|references| {
                references
                    .iter::<Dict<'_>>()
                    .find(|reference| {
                        reference.get::<Name<'_>>("TransformMethod").as_deref() == Some(b"FieldMDP")
                    })?
                    .get::<Dict<'_>>("TransformParams")
            });
        let lock = signed_rules
            .or_else(|| field.get::<Dict<'_>>("Lock"))
            .and_then(|rules| Lock::read(&rules));
        if let Some(lock) = lock {
            for stored in fields.iter_mut() {
                stored.field.locked_by_signature |= lock.covers(&stored.field.name);
            }
        }
    }
}

fn xfa_kind(form: &Dict<'_>, no_fields: bool) -> Xfa {
    let present = matches!(
        form.get::<Object<'_>>("XFA"),
        Some(Object::Array(_) | Object::Stream(_))
    );
    match (present, no_fields) {
        (false, _) => Xfa::None,
        (true, true) => Xfa::Only,
        (true, false) => Xfa::AlongsideFields,
    }
}

fn has_document_scripts(document: &Document) -> bool {
    let Some(catalog) = catalog(document) else {
        return false;
    };
    let runs_on_open = catalog
        .get::<Dict<'_>>("OpenAction")
        .and_then(|action| action.get::<Name<'_>>("S"))
        .is_some_and(|kind| kind.as_ref() == b"JavaScript");
    let has_named_scripts = catalog
        .get::<Dict<'_>>("Names")
        .is_some_and(|names| names.contains_key("JavaScript"));
    runs_on_open || has_named_scripts
}

fn places_of_widgets(document: &Document) -> HashMap<ObjectIdentifier, WidgetPlace> {
    let xref = document.pdf().xref();
    let mut places = HashMap::new();
    for (page, content) in document.pdf().pages().iter().enumerate() {
        let Some(annotations) = content.raw().get::<Array<'_>>("Annots") else {
            continue;
        };
        for (index, entry) in annotations.raw_iter().enumerate() {
            let Some(id) = entry.as_obj_ref().map(ObjectIdentifier::from) else {
                continue;
            };
            let is_widget = xref
                .get::<Dict<'_>>(id)
                .and_then(|annotation| annotation.get::<Name<'_>>("Subtype"))
                .is_some_and(|kind| kind.as_ref() == b"Widget");
            if is_widget {
                places.entry(id).or_insert(WidgetPlace { page, index });
            }
        }
    }
    places
}

impl<'a> Inherited<'a> {
    fn root(form: &Dict<'a>) -> Self {
        Self {
            name: String::new(),
            kind: None,
            flags: 0,
            value: None,
            selection: None,
            options: None,
            appearance: form.get::<PdfString<'a>>("DA"),
            quadding: form.get::<i32>("Q").unwrap_or_default(),
            max_length: None,
            label: None,
            scripts: FieldScripts::default(),
        }
    }

    fn descend(&self, node: &Dict<'a>) -> Self {
        let mut own = self.clone();
        if let Some(part) = node.get::<PdfString<'_>>("T") {
            if !own.name.is_empty() {
                own.name.push('.');
            }
            let part = decode_text_string(part.as_bytes());
            let room = NAME_LENGTH_LIMIT.saturating_sub(own.name.len());
            own.name.extend(part.chars().take(room));
        }
        own.kind = node.get::<Name<'a>>("FT").or(own.kind);
        own.flags = node.get::<u32>("Ff").unwrap_or(own.flags);
        own.value = node.get::<Object<'a>>("V").or(own.value);
        own.selection = node.get::<Array<'a>>("I").or(own.selection);
        own.options = node.get::<Array<'a>>("Opt").or(own.options);
        own.appearance = node.get::<PdfString<'a>>("DA").or(own.appearance);
        own.quadding = node.get::<i32>("Q").unwrap_or(own.quadding);
        own.max_length = node.get::<i32>("MaxLen").or(own.max_length);
        own.label = node
            .get::<PdfString<'_>>("TU")
            .map(|label| decode_text_string(label.as_bytes()))
            .filter(|label| !label.trim().is_empty())
            .or(own.label);
        if let Some(actions) = node.get::<Dict<'_>>("AA") {
            own.scripts.calculates |= actions.contains_key("C");
            own.scripts.formats |= actions.contains_key("F") || actions.contains_key("K");
            own.scripts.validates |= actions.contains_key("V");
        }
        own
    }

    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    fn content_cost(&self) -> usize {
        let value = match &self.value {
            Some(Object::String(text)) => text.as_bytes().len(),
            Some(Object::Array(values)) => values.data().len(),
            Some(Object::Stream(_)) => STREAM_VALUE_COST,
            _ => 0,
        };
        let options = self
            .options
            .as_ref()
            .map_or(0, |options| options.data().len());
        self.name.len() + value + options + 1
    }
}

impl<'a> Reader<'a> {
    fn dictionary(&self, id: ObjectIdentifier) -> Option<Dict<'a>> {
        self.document.pdf().xref().get::<Dict<'a>>(id)
    }

    fn walk(&mut self, id: ObjectIdentifier, above: &Inherited<'a>, remaining_depth: usize) {
        if remaining_depth == 0 || self.visited.len() >= FIELD_LIMIT || !self.visited.insert(id) {
            return;
        }
        let Some(node) = self.dictionary(id) else {
            return;
        };
        let own = above.descend(&node);
        let children: Vec<ObjectIdentifier> = node
            .get::<Array<'_>>("Kids")
            .map(|kids| {
                kids.raw_iter()
                    .filter_map(|kid| kid.as_obj_ref().map(ObjectIdentifier::from))
                    .collect()
            })
            .unwrap_or_default();
        let mut widgets = Vec::new();
        for child in children {
            let is_field = self
                .dictionary(child)
                .is_some_and(|child| child.contains_key("T") || child.contains_key("Kids"));
            if is_field {
                self.walk(child, &own, remaining_depth - 1);
            } else if self.visited.insert(child) {
                widgets.push(child);
            }
        }
        if widgets.is_empty() && self.places.contains_key(&id) {
            widgets.push(id);
        }
        self.add_field(id, &own, &widgets);
    }

    fn collect_unlisted_widgets(&mut self, root: &Inherited<'a>) {
        let mut unlisted: Vec<_> = self
            .places
            .iter()
            .filter(|(id, _)| !self.visited.contains(id))
            .map(|(id, place)| (place.page, place.index, *id))
            .collect();
        unlisted.sort_unstable();
        for (_, _, widget) in unlisted {
            let mut chain = vec![widget];
            while chain.len() < TREE_DEPTH_LIMIT
                && let Some(parent) = chain
                    .last()
                    .and_then(|id| self.dictionary(*id))
                    .and_then(|node| node.get_ref("Parent"))
                    .map(ObjectIdentifier::from)
                && !chain.contains(&parent)
            {
                chain.push(parent);
            }
            let mut own = root.clone();
            let mut owner = widget;
            for id in chain.into_iter().rev() {
                if let Some(node) = self.dictionary(id) {
                    own = own.descend(&node);
                    if node.contains_key("T") {
                        owner = id;
                    }
                }
            }
            self.visited.insert(widget);
            self.add_field(owner, &own, &[widget]);
        }
    }

    fn add_field(
        &mut self,
        id: ObjectIdentifier,
        own: &Inherited<'a>,
        widgets: &[ObjectIdentifier],
    ) {
        let kind_code = match own.kind.as_deref() {
            Some(b"Tx") => 0,
            Some(b"Btn") if own.has(PUSH_BUTTON) => 1,
            Some(b"Btn") if own.has(RADIO) => 2,
            Some(b"Btn") => 3,
            Some(b"Ch") if own.has(COMBO) => 4,
            Some(b"Ch") => 5,
            Some(b"Sig") => 6,
            _ => return,
        };
        let Some(remaining) = self.content_budget.checked_sub(own.content_cost()) else {
            return;
        };
        self.content_budget = remaining;
        if kind_code == 6 {
            self.signature_fields.push((own.name.clone(), id));
        }
        let mut own = own.clone();
        let mut public = Vec::new();
        let mut stored = Vec::new();
        for (index, widget) in widgets.iter().enumerate() {
            if let Some((place, details, scripts)) =
                self.read_widget(*widget, kind_code, index, &own, *widget == id)
            {
                public.push(place);
                stored.push(details);
                own.scripts = scripts;
            }
        }
        if public.is_empty() {
            return;
        }
        own.scripts.calculates |= self.calculated.contains(&id);

        let key = (own.name.clone(), kind_code);
        if !own.name.is_empty()
            && let Some(position) = self.positions.get(&key)
        {
            let (existing, _) = &mut self.fields[*position];
            existing.nodes.push(id);
            existing.field.widgets.extend(public);
            existing.widgets.extend(stored);
            existing.field.scripts = existing.field.scripts.combined_with(own.scripts);
            return;
        }
        let position = self.fields.len();
        let field = StoredField::new(FieldId(position), id, &own, kind_code, public, stored);
        self.positions.insert(key, position);
        self.fields.push((field, own));
    }

    fn read_widget(
        &self,
        id: ObjectIdentifier,
        kind_code: u8,
        index: usize,
        field: &Inherited<'a>,
        is_field_itself: bool,
    ) -> Option<(FieldWidget, StoredWidget, FieldScripts)> {
        let place = self.places.get(&id)?;
        let widget = self.dictionary(id)?;
        let own = if is_field_itself {
            field.clone()
        } else {
            field.descend(&widget)
        };
        let geometry = self.document.geometry(place.page)?;
        let area = widget.get::<PdfRect>("Rect")?;
        let area = Rect::new(area.x0, area.y0, area.x1, area.y1);
        if !area.is_finite() {
            return None;
        }
        let flags = widget.get::<u32>("F").unwrap_or_default();
        let is_toggle = matches!(kind_code, 2 | 3);
        let drawn_state = is_toggle.then(|| on_state(&widget)).flatten();
        let normal = widget
            .get::<Dict<'_>>("AP")
            .and_then(|appearance| appearance.get::<Object<'_>>("N"));
        let is_drawn = if is_toggle {
            drawn_state.is_some()
        } else {
            matches!(normal, Some(Object::Stream(_)))
        };
        let current = widget
            .get::<Name<'_>>("AS")
            .map(|state| state.as_ref().to_vec())
            .filter(|state| state != b"Off");
        let is_on = current.is_some();
        let state_is_guessed = is_toggle && drawn_state.is_none() && current.is_none();
        let state = is_toggle.then(|| {
            drawn_state.or(current).unwrap_or_else(|| {
                if kind_code == 3 {
                    b"Yes".to_vec()
                } else {
                    index.to_string().into_bytes()
                }
            })
        });
        Some((
            FieldWidget {
                page: place.page,
                area: geometry.rect_to_page(area),
                visible: flags & (HIDDEN | NO_VIEW) == 0,
            },
            StoredWidget {
                object: id,
                state,
                is_drawn,
                has_stored_state: widget.contains_key("AS"),
                state_is_guessed,
                appearance: own
                    .appearance
                    .as_ref()
                    .map(|source| DefaultAppearance::parse(source.as_bytes()))
                    .unwrap_or_default(),
                alignment: Alignment::from_quadding(own.quadding),
                position_on_page: place.index,
                is_on,
                position_in_field: index,
            },
            own.scripts,
        ))
    }
}

fn on_state(widget: &Dict<'_>) -> Option<Vec<u8>> {
    let states = widget.get::<Dict<'_>>("AP")?.get::<Dict<'_>>("N")?;
    let mut names: Vec<Vec<u8>> = states
        .keys()
        .filter(|name| name.as_ref() != b"Off")
        .take(STATE_LIMIT)
        .filter(|name| states.get::<Stream<'_>>(name).is_some())
        .map(|name| name.as_ref().to_vec())
        .collect();
    names.sort_unstable();
    names.into_iter().next()
}

impl StoredField {
    fn new(
        id: FieldId,
        node: ObjectIdentifier,
        own: &Inherited<'_>,
        kind_code: u8,
        public: Vec<FieldWidget>,
        widgets: Vec<StoredWidget>,
    ) -> Self {
        let appearance = widgets
            .first()
            .map(|widget| widget.appearance.clone())
            .unwrap_or_default();
        let alignment = widgets
            .first()
            .map_or(Alignment::Left, |widget| widget.alignment);
        let (export_values, options) = match kind_code {
            4 | 5 => read_options(own.options.as_ref()),
            _ => (Vec::new(), Vec::new()),
        };
        let value = match kind_code {
            0 => FieldValue::Text(own.value.as_ref().map(text_of).unwrap_or_default()),
            4 | 5 => chosen_options(own, &export_values, &options, kind_code == 4),
            _ => FieldValue::Choices(Vec::new()),
        };
        let kind = match kind_code {
            0 => {
                let max_length = own
                    .max_length
                    .and_then(|length| usize::try_from(length).ok())
                    .filter(|length| *length > 0);
                let multiline = own.has(MULTILINE);
                let password = own.has(PASSWORD);
                FieldKind::Text(TextOptions {
                    multiline,
                    password,
                    comb: own.has(COMB)
                        && max_length.is_some()
                        && !multiline
                        && !password
                        && !own.has(FILE_SELECT),
                    max_length,
                })
            }
            1 => FieldKind::PushButton,
            2 => FieldKind::RadioGroup {
                choices: Vec::new(),
                can_be_cleared: !own.has(NO_TOGGLE_TO_OFF),
            },
            3 => FieldKind::CheckBox {
                choices: Vec::new(),
            },
            4 => FieldKind::DropDown {
                options,
                accepts_own_text: own.has(EDITABLE),
            },
            5 => FieldKind::ListBox {
                options,
                allows_several: own.has(MULTIPLE_SELECTION),
            },
            _ => FieldKind::Signature {
                signed: matches!(own.value, Some(Object::Dict(_))),
            },
        };
        Self {
            field: FormField {
                id,
                name: own.name.clone(),
                label: own.label.clone(),
                kind,
                value,
                read_only: own.has(READ_ONLY),
                locked_by_signature: false,
                required: own.has(REQUIRED),
                widgets: public,
                style: FieldStyle {
                    font: appearance
                        .font
                        .as_deref()
                        .and_then(|name| std::str::from_utf8(name).ok())
                        .map_or(FontFamily::Sans, |name| DocumentFont::standard(name).family),
                    size: (appearance.size > 0.0).then_some(appearance.size as f32),
                    color: appearance.ink.color,
                    alignment,
                },
                scripts: own.scripts,
            },
            nodes: vec![node],
            widgets,
            states: Vec::new(),
            export_values,
        }
    }

    fn name_guessed_state(&mut self, value: Option<&Object<'_>>) {
        let Some(Object::Name(value)) = value else {
            return;
        };
        let is_known = self
            .widgets
            .iter()
            .any(|widget| !widget.state_is_guessed && widget.state.as_deref() == Some(value));
        let guessed_count = self
            .widgets
            .iter()
            .filter(|widget| widget.state_is_guessed)
            .count();
        let is_check_box = matches!(self.field.kind, FieldKind::CheckBox { .. });
        if value.as_ref() == b"Off" || is_known || !(is_check_box || guessed_count == 1) {
            return;
        }
        for widget in &mut self.widgets {
            if widget.state_is_guessed {
                widget.state = Some(value.as_ref().to_vec());
            }
        }
    }

    fn group_choices(&mut self, own: &Inherited<'_>, needs_appearances: bool) {
        let grouped_by_state = match &self.field.kind {
            FieldKind::CheckBox { .. } => true,
            FieldKind::RadioGroup { .. } => own.has(RADIOS_IN_UNISON),
            _ => return,
        };
        self.name_guessed_state(own.value.as_ref());
        let labels: Vec<String> = own
            .options
            .as_ref()
            .map(|options| {
                options
                    .iter::<Object<'_>>()
                    .map(|label| text_of(&label))
                    .collect()
            })
            .unwrap_or_default();
        let mut states: Vec<Vec<u8>> = Vec::new();
        let mut choices: Vec<ButtonChoice> = Vec::new();
        let mut known: HashMap<&[u8], usize> = HashMap::new();
        let mut switched_on = None;
        for (index, widget) in self.widgets.iter().enumerate() {
            let Some(state) = &widget.state else {
                continue;
            };
            let position = match known.get(state.as_slice()) {
                Some(position) if grouped_by_state => {
                    choices[*position].widgets.push(index);
                    *position
                }
                _ => {
                    known.insert(state, choices.len());
                    states.push(state.clone());
                    choices.push(ButtonChoice {
                        label: labels
                            .get(widget.position_in_field)
                            .filter(|label| !label.is_empty())
                            .cloned()
                            .unwrap_or_else(|| decode_text_string(state)),
                        widgets: vec![index],
                    });
                    choices.len() - 1
                }
            };
            if widget.is_on && switched_on.is_none() {
                switched_on = Some(position);
            }
        }
        let has_visible_state =
            !needs_appearances && self.widgets.iter().any(|widget| widget.has_stored_state);
        let selected = match &own.value {
            _ if has_visible_state => switched_on,
            Some(value) => selected_state(value, &states, &choices, switched_on),
            None => switched_on,
        };
        self.field.value = FieldValue::Choices(selected.into_iter().collect());
        self.states = states;
        if let FieldKind::CheckBox { choices: slot } | FieldKind::RadioGroup { choices: slot, .. } =
            &mut self.field.kind
        {
            *slot = choices;
        }
    }
}

fn selected_state(
    value: &Object<'_>,
    states: &[Vec<u8>],
    choices: &[ButtonChoice],
    switched_on: Option<usize>,
) -> Option<usize> {
    let value = match value {
        Object::Name(name) => name.as_ref().to_vec(),
        Object::String(text) => text.as_bytes().to_vec(),
        _ => return switched_on,
    };
    if value == b"Off" {
        return None;
    }
    let text = decode_text_string(&value);
    switched_on
        .filter(|position| states[*position] == value)
        .or_else(|| states.iter().position(|state| *state == value))
        .or_else(|| choices.iter().position(|choice| choice.label == text))
}

fn text_of(value: &Object<'_>) -> String {
    let text = match value {
        Object::String(text) => decode_text_string(text.as_bytes()),
        Object::Name(name) => decode_text_string(name),
        Object::Number(number) => number.to_string(),
        Object::Stream(stream) => unpack_within(stream, LARGEST_STREAM_VALUE)
            .map(|data| decode_text_string(&data))
            .unwrap_or_default(),
        _ => String::new(),
    };
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn read_options(options: Option<&Array<'_>>) -> (Vec<Vec<u8>>, Vec<String>) {
    let bytes = |value: &Object<'_>| match value {
        Object::String(text) => text.as_bytes().to_vec(),
        Object::Name(name) => name.as_ref().to_vec(),
        _ => Vec::new(),
    };
    let Some(options) = options else {
        return (Vec::new(), Vec::new());
    };
    options
        .iter::<Object<'_>>()
        .map(|entry| match entry {
            Object::Array(pair) => {
                let mut parts = pair.iter::<Object<'_>>();
                let export = parts.next();
                let label = parts.next();
                (
                    export.as_ref().map(bytes).unwrap_or_default(),
                    label.or(export).as_ref().map(text_of).unwrap_or_default(),
                )
            }
            value => (bytes(&value), text_of(&value)),
        })
        .unzip()
}

fn chosen_options(
    own: &Inherited<'_>,
    export_values: &[Vec<u8>],
    labels: &[String],
    is_drop_down: bool,
) -> FieldValue {
    let mut positions: HashMap<String, usize> = HashMap::new();
    if own.value.is_some() {
        let exports = export_values.iter().map(|export| {
            decode_text_string(export)
                .replace("\r\n", "\n")
                .replace('\r', "\n")
        });
        for (index, text) in exports
            .enumerate()
            .chain(labels.iter().cloned().enumerate())
        {
            positions.entry(text).or_insert(index);
        }
    }
    let position = |value: &Object<'_>| positions.get(&text_of(value)).copied();
    match &own.value {
        Some(Object::Array(values)) => {
            let mut chosen: Vec<usize> = values
                .iter::<Object<'_>>()
                .filter_map(|value| position(&value))
                .collect();
            chosen.sort_unstable();
            chosen.dedup();
            FieldValue::Choices(chosen)
        }
        Some(value @ (Object::String(_) | Object::Name(_))) => match position(value) {
            Some(position) => FieldValue::Choices(vec![position]),
            None if is_drop_down && !text_of(value).is_empty() => FieldValue::Text(text_of(value)),
            None => FieldValue::Choices(Vec::new()),
        },
        _ => {
            let chosen = own
                .selection
                .as_ref()
                .map(|selection| {
                    selection
                        .iter::<i32>()
                        .filter_map(|index| usize::try_from(index).ok())
                        .filter(|index| *index < labels.len())
                        .collect()
                })
                .unwrap_or_default();
            FieldValue::Choices(chosen)
        }
    }
}
