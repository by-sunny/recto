use crate::annotation::Alignment;
use crate::drawing::Color;
use crate::text::FontFamily;
use recto_document::PageRect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldId(pub(crate) usize);

#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    pub id: FieldId,
    pub name: String,
    pub label: Option<String>,
    pub kind: FieldKind,
    pub value: FieldValue,
    pub read_only: bool,
    pub locked_by_signature: bool,
    pub required: bool,
    pub widgets: Vec<FieldWidget>,
    pub style: FieldStyle,
    pub scripts: FieldScripts,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldKind {
    Text(TextOptions),
    CheckBox {
        choices: Vec<ButtonChoice>,
    },
    RadioGroup {
        choices: Vec<ButtonChoice>,
        can_be_cleared: bool,
    },
    DropDown {
        options: Vec<String>,
        accepts_own_text: bool,
    },
    ListBox {
        options: Vec<String>,
        allows_several: bool,
    },
    PushButton,
    Signature {
        signed: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextOptions {
    pub multiline: bool,
    pub password: bool,
    pub comb: bool,
    pub max_length: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonChoice {
    pub label: String,
    pub widgets: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    Text(String),
    Choices(Vec<usize>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldWidget {
    pub page: usize,
    pub area: PageRect,
    pub visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldStyle {
    pub font: FontFamily,
    pub size: Option<f32>,
    pub color: Color,
    pub alignment: Alignment,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextFit {
    pub size: f32,
    pub fits: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FieldScripts {
    pub calculates: bool,
    pub formats: bool,
    pub validates: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Xfa {
    #[default]
    None,
    AlongsideFields,
    Only,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormNotices {
    pub xfa: Xfa,
    pub calculated_fields: Vec<FieldId>,
    pub contains_scripts: bool,
}

impl FieldScripts {
    pub(crate) fn combined_with(self, other: Self) -> Self {
        Self {
            calculates: self.calculates || other.calculates,
            formats: self.formats || other.formats,
            validates: self.validates || other.validates,
        }
    }
}

impl FieldValue {
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Text(text) => text.is_empty(),
            Self::Choices(choices) => choices.is_empty(),
        }
    }
}

impl FormField {
    pub fn is_fillable(&self) -> bool {
        let kind_accepts_input = match &self.kind {
            FieldKind::Text(options) => !options.password,
            FieldKind::PushButton | FieldKind::Signature { .. } => false,
            _ => true,
        };
        kind_accepts_input
            && !self.locked_by_signature
            && (!self.read_only || self.scripts.calculates)
    }

    pub fn display_text(&self) -> String {
        match (&self.value, &self.kind) {
            (FieldValue::Text(text), _) => text.clone(),
            (
                FieldValue::Choices(chosen),
                FieldKind::DropDown { options, .. } | FieldKind::ListBox { options, .. },
            ) => chosen
                .iter()
                .filter_map(|index| options.get(*index).map(String::as_str))
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        }
    }

    pub(crate) fn choices(&self) -> &[ButtonChoice] {
        match &self.kind {
            FieldKind::CheckBox { choices } | FieldKind::RadioGroup { choices, .. } => choices,
            _ => &[],
        }
    }
}
