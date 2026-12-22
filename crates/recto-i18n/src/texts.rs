use crate::language::Facts;

include!(concat!(env!("OUT_DIR"), "/texts.rs"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Texts {
    language: Language,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum Plural {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

impl Texts {
    pub const fn new(language: Language) -> Self {
        Self { language }
    }

    pub fn for_system() -> Self {
        Self::new(Language::from_system())
    }

    pub const fn language(self) -> Language {
        self.language
    }
}

impl Default for Texts {
    fn default() -> Self {
        Self::new(Language::default())
    }
}
