use crate::error::EditError;
use crate::form::model::{FieldKind, FieldValue, FormField};
use crate::text::normalize_line_ends;

pub(crate) fn accept_value(field: &FormField, value: FieldValue) -> Result<FieldValue, EditError> {
    if !field.is_fillable() {
        return Err(EditError::NotFillable);
    }
    match (&field.kind, value) {
        (FieldKind::Text(options), FieldValue::Text(text)) => {
            let text = normalize_line_ends(&text);
            let text = if options.multiline {
                text
            } else {
                text.replace('\n', " ")
            };
            match options.max_length {
                Some(limit) if text.chars().count() > limit => Err(EditError::TooLong { limit }),
                _ => Ok(FieldValue::Text(text)),
            }
        }
        (
            FieldKind::DropDown {
                options,
                accepts_own_text,
            },
            FieldValue::Text(text),
        ) => {
            let text = normalize_line_ends(&text).replace('\n', " ");
            if text.is_empty() {
                return Ok(FieldValue::Choices(Vec::new()));
            }
            match options.iter().position(|option| *option == text) {
                Some(position) => Ok(FieldValue::Choices(vec![position])),
                None if *accepts_own_text => Ok(FieldValue::Text(text)),
                None => Err(EditError::InvalidValue),
            }
        }
        (kind, FieldValue::Choices(mut chosen)) => {
            chosen.sort_unstable();
            chosen.dedup();
            let (count, allows_several, can_be_empty) = match kind {
                FieldKind::CheckBox { choices } => (choices.len(), false, true),
                FieldKind::RadioGroup {
                    choices,
                    can_be_cleared,
                } => (
                    choices.len(),
                    false,
                    *can_be_cleared || field.value.is_empty(),
                ),
                FieldKind::DropDown { options, .. } => (options.len(), false, true),
                FieldKind::ListBox {
                    options,
                    allows_several,
                } => (options.len(), *allows_several, true),
                _ => return Err(EditError::InvalidValue),
            };
            let in_range = chosen.last().is_none_or(|last| *last < count);
            let fits =
                (allows_several || chosen.len() <= 1) && (can_be_empty || !chosen.is_empty());
            if in_range && fits {
                Ok(FieldValue::Choices(chosen))
            } else {
                Err(EditError::InvalidValue)
            }
        }
        _ => Err(EditError::InvalidValue),
    }
}

pub(crate) fn value_after_press(field: &FormField, widget: usize) -> Result<FieldValue, EditError> {
    let pressed = field
        .choices()
        .iter()
        .position(|choice| choice.widgets.contains(&widget))
        .ok_or(EditError::InvalidValue)?;
    let is_selected = field.value == FieldValue::Choices(vec![pressed]);
    let stays_selected = matches!(
        field.kind,
        FieldKind::RadioGroup {
            can_be_cleared: false,
            ..
        }
    );
    Ok(FieldValue::Choices(if is_selected && !stays_selected {
        Vec::new()
    } else {
        vec![pressed]
    }))
}
