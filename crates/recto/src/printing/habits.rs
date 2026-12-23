use crate::storage::Entries;
use serde_json::Value;

const PRINTER: &str = "printer";
const DOUBLE_SIDED: &str = "double-sided";
const GRAYSCALE: &str = "black-and-white";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Habits {
    pub printer: Option<String>,
    pub double_sided: Option<bool>,
    pub grayscale: Option<bool>,
}

impl Habits {
    pub fn read(entries: &Entries) -> Self {
        let printer = entries.get(PRINTER).and_then(Value::as_str);
        let switch = |key: &str| entries.get(key).and_then(Value::as_bool);
        Self {
            printer: printer.map(str::to_owned),
            double_sided: switch(DOUBLE_SIDED),
            grayscale: switch(GRAYSCALE),
        }
    }

    pub fn write(&self, entries: &mut Entries) {
        let values = [
            (PRINTER, self.printer.as_deref().map(Value::from)),
            (DOUBLE_SIDED, self.double_sided.map(Value::from)),
            (GRAYSCALE, self.grayscale.map(Value::from)),
        ];
        for (key, value) in values {
            match value {
                Some(value) => {
                    entries.insert(key.to_owned(), value);
                }
                None => {
                    entries.shift_remove(key);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn habits_survive_the_file_and_unreadable_ones_are_ignored() {
        let habits = Habits {
            printer: Some("Office".to_owned()),
            double_sided: Some(true),
            grayscale: None,
        };
        let mut entries = Entries::new();
        habits.write(&mut entries);
        assert_eq!(Habits::read(&entries), habits);
        Habits::default().write(&mut entries);
        assert!(entries.is_empty());
        let strange = json!({"printer": 4, "double-sided": "yes"});
        let strange = strange.as_object().cloned().unwrap_or_default();
        assert_eq!(Habits::read(&strange), Habits::default());
    }
}
