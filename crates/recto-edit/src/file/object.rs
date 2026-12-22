use recto_document::hayro_syntax::object::{Dict, MaybeRef, Number, Object, ObjectIdentifier};
use std::collections::HashMap;

const COPY_DEPTH_LIMIT: usize = 100;
const ROUNDING: f64 = 100_000.0;
const NUMBER_TOLERANCE: f64 = 1e-6;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Null,
    Boolean(bool),
    Integer(i64),
    Real(f64),
    String(Vec<u8>),
    Name(Vec<u8>),
    Array(Vec<Value>),
    Dictionary(Dictionary),
    Reference(ObjectIdentifier),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Dictionary(Vec<(Vec<u8>, Value)>);

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StreamObject {
    pub dictionary: Dictionary,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Body {
    Value(Value),
    Stream(StreamObject),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NestedTooDeeply;

impl Value {
    pub fn name(name: &str) -> Self {
        Self::Name(name.as_bytes().to_vec())
    }

    pub fn text(text: &str) -> Self {
        Self::String(encode_text_string(text))
    }

    pub fn number(number: f64) -> Self {
        Self::Real((number * ROUNDING).round() / ROUNDING)
    }

    pub fn numbers(numbers: impl IntoIterator<Item = f64>) -> Self {
        Self::Array(numbers.into_iter().map(Self::number).collect())
    }

    pub fn copy_entry(entry: MaybeRef<Object<'_>>) -> Result<Self, NestedTooDeeply> {
        copy_entry(entry, COPY_DEPTH_LIMIT)
    }
}

impl Body {
    pub fn is_stored_as(&self, stored: Option<Object<'_>>) -> bool {
        match (self, stored) {
            (Self::Stream(stream), Some(Object::Stream(stored))) => {
                stored.raw_data().as_ref() == stream.data.as_slice()
                    && Dictionary::copy_of(stored.dict())
                        .is_ok_and(|copy| stream.dictionary.is_equivalent(&copy, &["Length"]))
            }
            (Self::Stream(_), _) | (_, None | Some(Object::Stream(_))) => false,
            (Self::Value(value), Some(stored)) => Value::copy_entry(MaybeRef::NotRef(stored))
                .is_ok_and(|copy| value.is_equivalent(&copy)),
        }
    }
}

impl Value {
    fn is_equivalent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Integer(_) | Self::Real(_), Self::Integer(_) | Self::Real(_)) => {
                let (own, other) = (self.as_number(), other.as_number());
                (own - other).abs() <= own.abs().max(1.0) * NUMBER_TOLERANCE
            }
            (Self::Array(own), Self::Array(other)) => {
                own.len() == other.len()
                    && own
                        .iter()
                        .zip(other)
                        .all(|(own, other)| own.is_equivalent(other))
            }
            (Self::Dictionary(own), Self::Dictionary(other)) => own.is_equivalent(other, &[]),
            _ => self == other,
        }
    }

    fn as_number(&self) -> f64 {
        match self {
            Self::Integer(number) => *number as f64,
            Self::Real(number) if number.is_finite() => *number,
            _ => 0.0,
        }
    }
}

impl From<Dictionary> for Value {
    fn from(dictionary: Dictionary) -> Self {
        Self::Dictionary(dictionary)
    }
}

impl From<ObjectIdentifier> for Value {
    fn from(id: ObjectIdentifier) -> Self {
        Self::Reference(id)
    }
}

impl Dictionary {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn typed(kind: &str) -> Self {
        Self::new().with("Type", Value::name(kind))
    }

    pub fn copy_of(source: &Dict<'_>) -> Result<Self, NestedTooDeeply> {
        copy_dictionary(source, COPY_DEPTH_LIMIT)
    }

    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.set(key, value);
        self
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.set_raw(key.as_bytes(), value.into());
    }

    pub fn set_raw(&mut self, key: &[u8], value: Value) {
        match self.0.iter_mut().find(|(existing, _)| existing == key) {
            Some((_, slot)) => *slot = value,
            None => self.0.push((key.to_vec(), value)),
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let position = self
            .0
            .iter()
            .position(|(existing, _)| existing == key.as_bytes())?;
        Some(self.0.remove(position).1)
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0
            .iter()
            .find(|(existing, _)| existing == key.as_bytes())
            .map(|(_, value)| value)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.0
            .iter_mut()
            .find(|(existing, _)| existing == key.as_bytes())
            .map(|(_, value)| value)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn is_equivalent(&self, other: &Self, added_later: &[&str]) -> bool {
        let known = other
            .0
            .iter()
            .filter(|(key, _)| !added_later.iter().any(|added| added.as_bytes() == key))
            .count();
        let other: HashMap<&[u8], &Value> = other.entries().collect();
        self.0.len() == known
            && self.entries().all(|(key, value)| {
                other
                    .get(key)
                    .is_some_and(|other| value.is_equivalent(other))
            })
    }

    pub fn entries(&self) -> impl Iterator<Item = (&[u8], &Value)> {
        self.0.iter().map(|(key, value)| (key.as_slice(), value))
    }
}

fn copy_entry(entry: MaybeRef<Object<'_>>, depth: usize) -> Result<Value, NestedTooDeeply> {
    let remaining = depth.checked_sub(1).ok_or(NestedTooDeeply)?;
    Ok(match entry {
        MaybeRef::Ref(reference) => Value::Reference(reference.into()),
        MaybeRef::NotRef(object) => match object {
            Object::Null(_) | Object::Stream(_) => Value::Null,
            Object::Boolean(value) => Value::Boolean(value),
            Object::Number(number) => copy_number(number),
            Object::String(string) => Value::String(string.as_bytes().to_vec()),
            Object::Name(name) => Value::Name(name.as_ref().to_vec()),
            Object::Dict(dictionary) => Value::Dictionary(copy_dictionary(&dictionary, remaining)?),
            Object::Array(array) => Value::Array(
                array
                    .raw_iter()
                    .map(|item| copy_entry(item, remaining))
                    .collect::<Result<_, _>>()?,
            ),
        },
    })
}

fn copy_dictionary(source: &Dict<'_>, depth: usize) -> Result<Dictionary, NestedTooDeeply> {
    source
        .entries()
        .map(|(key, value)| Ok((key.as_ref().to_vec(), copy_entry(value, depth)?)))
        .collect::<Result<_, _>>()
        .map(Dictionary)
}

fn copy_number(number: Number) -> Value {
    number
        .to_string()
        .parse()
        .map_or_else(|_| Value::Real(number.as_f64()), Value::Integer)
}

pub(crate) fn encode_text_string(text: &str) -> Vec<u8> {
    if text
        .bytes()
        .all(|byte| matches!(byte, b'\t' | b'\n' | b'\r' | b' '..=b'~'))
    {
        return text.as_bytes().to_vec();
    }
    [0xFE, 0xFF]
        .into_iter()
        .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_document::decode_text_string;
    use recto_document::hayro_syntax::object::FromBytes;

    #[test]
    fn copies_every_kind_of_entry() {
        let source =
            b"<< /A 12 /B 1.50 /C (x\\)y) /D /N#20m /E [1 0 R null true] /F << /G <FF00> >> >>";
        let copy = Dictionary::copy_of(&Dict::from_bytes(source).unwrap()).unwrap();
        assert_eq!(copy.get("A"), Some(&Value::Integer(12)));
        assert_eq!(copy.get("B"), Some(&Value::Real(1.5)));
        assert_eq!(copy.get("C"), Some(&Value::String(b"x)y".to_vec())));
        assert_eq!(copy.get("D"), Some(&Value::name("N m")));
        assert_eq!(
            copy.get("E"),
            Some(&Value::Array(vec![
                Value::Reference(ObjectIdentifier::new(1, 0)),
                Value::Null,
                Value::Boolean(true),
            ]))
        );
        assert_eq!(
            copy.get("F"),
            Some(&Value::Dictionary(
                Dictionary::new().with("G", Value::String(vec![0xFF, 0]))
            ))
        );
    }

    #[test]
    fn refuses_extreme_nesting_instead_of_dropping_data() {
        let source = format!("<< /A {}{} >>", "[".repeat(300), "]".repeat(300));
        let dictionary = Dict::from_bytes(source.as_bytes()).unwrap();
        assert_eq!(Dictionary::copy_of(&dictionary), Err(NestedTooDeeply));
    }

    #[test]
    fn text_strings_survive_a_round_trip() {
        for text in ["plain", "Łódź ğüşıöç", "emoji 😀", "(brackets) \\ \n"] {
            assert_eq!(decode_text_string(&encode_text_string(text)), text);
        }
    }
}
