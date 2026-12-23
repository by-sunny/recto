use serde_json::Value;

static STORED: &str = include_str!("../assets/licences.json");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    pub name: String,
    pub version: String,
    pub licence: String,
    pub text: usize,
}

#[derive(Debug, Default)]
pub struct Licences {
    pub components: Vec<Component>,
    pub texts: Vec<String>,
}

pub fn read() -> Licences {
    let stored: Value = serde_json::from_str(STORED).unwrap_or_default();
    let list = |key: &str| {
        stored
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let text = |value: Option<&Value>| value.and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut components: Vec<_> = list("components")
        .iter()
        .map(|entry| Component {
            name: text(entry.get(0)),
            version: text(entry.get(1)),
            licence: text(entry.get(2)),
            text: entry
                .get(3)
                .and_then(Value::as_u64)
                .and_then(|text| usize::try_from(text).ok())
                .unwrap_or(usize::MAX),
        })
        .collect();
    components.sort_by_key(|component| component.name.to_lowercase());
    Licences {
        components,
        texts: list("texts")
            .iter()
            .map(|value| text(Some(value)))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_component_has_its_licence() {
        let licences = read();
        assert!(licences.components.len() > 300);
        for component in &licences.components {
            let text = licences.texts.get(component.text);
            let is_whole = text.is_some_and(|text| text.len() > 200);
            assert!(is_whole, "{component:?} {text:?}");
        }
        for name in ["gpui", "hayro", "Inter", "Foxit fonts", "rten"] {
            assert!(licences.components.iter().any(|known| known.name == name));
        }
    }

    #[test]
    fn the_changes_to_the_reading_models_are_named() {
        let licences = read();
        let models = licences
            .components
            .iter()
            .find(|component| component.name.starts_with("PP-OCRv6"))
            .expect("the models are listed");
        assert_eq!(models.licence, "Apache-2.0");
        let text = &licences.texts[models.text];
        for part in [
            "PaddlePaddle Authors",
            "Changes made for Recto",
            "Apache License",
        ] {
            assert!(text.contains(part), "{part}");
        }
    }
}
