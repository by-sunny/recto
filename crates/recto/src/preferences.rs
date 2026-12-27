use crate::arrangement::PageLayout;
use crate::chrome::{Shade, Tool};
use crate::glass::{CLEAREST, DEFAULT_FROST, MOST_FROSTED};
use crate::markup::inks::Inkwell;
use crate::markup::pen::Thickness;
use crate::markup::pens::{FAMILIES, LINES, Pens, known_size, tag_of_family, tag_of_line};
use crate::storage::Entries;
use gpui::{SharedString, WindowAppearance};
use recto_i18n::Language;
use serde_json::Value;

const LONGEST_NAME: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn is_dark(self, system: WindowAppearance) -> bool {
        match self {
            Self::Light => false,
            Self::Dark => true,
            Self::System => matches!(
                system,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpeningZoom {
    #[default]
    ActualSize,
    Width,
    Page,
}

impl OpeningZoom {
    pub const ALL: [Self; 3] = [Self::ActualSize, Self::Width, Self::Page];

    fn tag(self) -> &'static str {
        match self {
            Self::ActualSize => "actual-size",
            Self::Width => "width",
            Self::Page => "page",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preferences {
    pub language: Option<Language>,
    pub appearance: Appearance,
    pub dark_pages: bool,
    pub frost: f32,
    pub reduce_motion: Option<bool>,
    pub opening_zoom: OpeningZoom,
    pub opening_layout: PageLayout,
    pub reopens: bool,
    pub author: SharedString,
    pub recognizes: bool,
    pub pens: Pens,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: None,
            appearance: Appearance::System,
            dark_pages: true,
            frost: DEFAULT_FROST,
            reduce_motion: None,
            opening_zoom: OpeningZoom::default(),
            opening_layout: PageLayout::default(),
            reopens: false,
            author: SharedString::default(),
            recognizes: true,
            pens: Pens::default(),
        }
    }
}

struct Entry {
    key: &'static str,
    take: fn(&mut Preferences, &Value) -> Option<()>,
    give: fn(&Preferences) -> Value,
}

fn choice<T: Copy>(value: &Value, all: &[T], tag: fn(T) -> &'static str) -> Option<T> {
    let wanted = value.as_str()?;
    all.iter().copied().find(|option| tag(*option) == wanted)
}

const fn color<const TOOL: usize>(key: &'static str) -> Entry {
    Entry {
        key,
        take: |preferences, value| {
            let inkwell = Inkwell::of_tool(Tool::ALL[TOOL]);
            let wanted = value.as_str()?;
            preferences.pens.shades[TOOL] = Shade::ALL
                .into_iter()
                .find(|shade| inkwell.tag(*shade) == wanted)?;
            Some(())
        },
        give: |preferences| {
            let inkwell = Inkwell::of_tool(Tool::ALL[TOOL]);
            inkwell.tag(preferences.pens.shades[TOOL]).into()
        },
    }
}

const ENTRIES: [Entry; 20] = [
    Entry {
        key: "language",
        take: |preferences, value| {
            preferences.language = Some(Language::from_tag(value.as_str()?)?);
            Some(())
        },
        give: |preferences| {
            preferences
                .language
                .map_or(Value::Null, |language| language.tag().into())
        },
    },
    Entry {
        key: "appearance",
        take: |preferences, value| {
            preferences.appearance = choice(value, &Appearance::ALL, Appearance::tag)?;
            Some(())
        },
        give: |preferences| preferences.appearance.tag().into(),
    },
    Entry {
        key: "dark-pages",
        take: |preferences, value| {
            preferences.dark_pages = value.as_bool()?;
            Some(())
        },
        give: |preferences| preferences.dark_pages.into(),
    },
    Entry {
        key: "glass",
        take: |preferences, value| {
            let frost = value.as_f64().filter(|frost| frost.is_finite())? as f32;
            preferences.frost = frost.clamp(CLEAREST, MOST_FROSTED);
            Some(())
        },
        give: |preferences| ((f64::from(preferences.frost) * 1000.0).round() / 1000.0).into(),
    },
    Entry {
        key: "reduce-motion",
        take: |preferences, value| {
            preferences.reduce_motion = Some(value.as_bool()?);
            Some(())
        },
        give: |preferences| preferences.reduce_motion.map_or(Value::Null, Value::from),
    },
    Entry {
        key: "opening-zoom",
        take: |preferences, value| {
            preferences.opening_zoom = choice(value, &OpeningZoom::ALL, OpeningZoom::tag)?;
            Some(())
        },
        give: |preferences| preferences.opening_zoom.tag().into(),
    },
    Entry {
        key: "opening-layout",
        take: |preferences, value| {
            preferences.opening_layout = choice(value, &PageLayout::ALL, PageLayout::tag)?;
            Some(())
        },
        give: |preferences| preferences.opening_layout.tag().into(),
    },
    Entry {
        key: "reopen-documents",
        take: |preferences, value| {
            preferences.reopens = value.as_bool()?;
            Some(())
        },
        give: |preferences| preferences.reopens.into(),
    },
    Entry {
        key: "annotation-author",
        take: |preferences, value| {
            let name: String = value.as_str()?.chars().take(LONGEST_NAME).collect();
            preferences.author = name.into();
            Some(())
        },
        give: |preferences| preferences.author.as_ref().into(),
    },
    Entry {
        key: "recognize-text",
        take: |preferences, value| {
            preferences.recognizes = value.as_bool()?;
            Some(())
        },
        give: |preferences| preferences.recognizes.into(),
    },
    color::<{ Tool::Highlight as usize }>("highlight-color"),
    color::<{ Tool::Underline as usize }>("underline-color"),
    color::<{ Tool::Draw as usize }>("drawing-color"),
    color::<{ Tool::Text as usize }>("text-color"),
    color::<{ Tool::Note as usize }>("note-color"),
    color::<{ Tool::Signature as usize }>("signature-color"),
    Entry {
        key: "line-style",
        take: |preferences, value| {
            preferences.pens.line = choice(value, &LINES, tag_of_line)?;
            Some(())
        },
        give: |preferences| tag_of_line(preferences.pens.line).into(),
    },
    Entry {
        key: "drawing-thickness",
        take: |preferences, value| {
            preferences.pens.thickness = choice(value, &Thickness::ALL, Thickness::tag)?;
            Some(())
        },
        give: |preferences| preferences.pens.thickness.tag().into(),
    },
    Entry {
        key: "text-font",
        take: |preferences, value| {
            preferences.pens.letters.family = choice(value, &FAMILIES, tag_of_family)?;
            Some(())
        },
        give: |preferences| tag_of_family(preferences.pens.letters.family).into(),
    },
    Entry {
        key: "text-size",
        take: |preferences, value| {
            preferences.pens.letters.size = known_size(value.as_f64()?)?;
            Some(())
        },
        give: |preferences| preferences.pens.letters.size.into(),
    },
];

impl Preferences {
    pub fn read(entries: &Entries) -> Self {
        let mut preferences = Self::default();
        for entry in ENTRIES {
            if let Some(value) = entries.get(entry.key) {
                let _ = (entry.take)(&mut preferences, value);
            }
        }
        preferences
    }

    pub fn write_changes(&self, before: &Self, entries: &mut Entries) {
        let usual = Self::default();
        for entry in ENTRIES {
            let value = (entry.give)(self);
            if value == (entry.give)(before) {
                continue;
            }
            if value == (entry.give)(&usual) {
                entries.shift_remove(entry.key);
            } else {
                entries.insert(entry.key.to_owned(), value);
            }
        }
    }

    pub fn merged_with(&self, before: &Self, stored: &Entries) -> Self {
        let mut entries = stored.clone();
        self.write_changes(before, &mut entries);
        Self::read(&entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::pens::Letters;
    use recto_edit::{FontFamily, MarkupStyle};
    use serde_json::json;

    fn entries(value: Value) -> Entries {
        value.as_object().cloned().unwrap_or_default()
    }

    fn unusual() -> Preferences {
        Preferences {
            language: Some(Language::PtBr),
            appearance: Appearance::Dark,
            dark_pages: false,
            frost: 0.25,
            reduce_motion: Some(false),
            opening_zoom: OpeningZoom::Page,
            opening_layout: PageLayout::PairsWithCover,
            reopens: true,
            author: "Ada \"L\"".into(),
            recognizes: false,
            pens: Pens {
                shades: [
                    Shade::Pink,
                    Shade::Green,
                    Shade::Yellow,
                    Shade::Pink,
                    Shade::Blue,
                    Shade::Yellow,
                ],
                line: MarkupStyle::Squiggly,
                thickness: Thickness::Thick,
                letters: Letters {
                    family: FontFamily::Serif,
                    size: 21.0,
                },
            },
        }
    }

    #[test]
    fn everything_survives_the_file() {
        let mut stored = Entries::new();
        unusual().write_changes(&Preferences::default(), &mut stored);
        assert_eq!(stored.len(), ENTRIES.len());
        assert_eq!(Preferences::read(&stored), unusual());
        Preferences::default().write_changes(&unusual(), &mut stored);
        assert!(stored.is_empty());
    }

    #[test]
    fn wrong_entries_fall_back_one_by_one() {
        let stored = entries(json!({
            "language": "tlh",
            "appearance": "sepia",
            "dark-pages": "yes",
            "glass": 40,
            "reduce-motion": 1,
            "opening-zoom": null,
            "opening-layout": ["single"],
            "reopen-documents": true,
            "annotation-author": "x".repeat(5000),
            "recognize-text": "no",
            "highlight-color": "black",
            "underline-color": "green",
            "drawing-color": "pink",
            "text-color": 3,
            "note-color": "",
            "signature-color": null,
            "line-style": "highlight",
            "drawing-thickness": 2,
            "text-font": "serif",
            "text-size": 5000,
        }));
        assert_eq!(stored.len(), ENTRIES.len());
        let read = Preferences::read(&stored);
        assert_eq!(read.frost, MOST_FROSTED);
        assert!(read.reopens);
        assert_eq!(read.author.len(), LONGEST_NAME);
        assert_eq!(read.pens.shades[Tool::Underline as usize], Shade::Green);
        assert_eq!(read.pens.letters.family, FontFamily::Serif);
        assert_eq!(read.pens.letters.size, 14.0);
        let mut rest = Preferences {
            frost: DEFAULT_FROST,
            reopens: false,
            author: SharedString::default(),
            ..read
        };
        rest.pens.shades[Tool::Underline as usize] = Shade::Blue;
        rest.pens.letters.family = FontFamily::Sans;
        assert_eq!(rest, Preferences::default());
    }

    #[test]
    fn only_changes_are_written() {
        let mut stored = entries(json!({"appearance": "sepia", "glass": 0.9, "new": 1}));
        let before = Preferences::read(&stored);
        let after = Preferences {
            reopens: true,
            ..before.clone()
        };
        after.write_changes(&before, &mut stored);
        assert_eq!(
            Value::Object(stored),
            json!({"appearance": "sepia", "glass": 0.9, "new": 1, "reopen-documents": true})
        );
    }

    #[test]
    fn two_windows_keep_the_changes_of_each_other() {
        let before = Preferences::default();
        let ours = Preferences {
            appearance: Appearance::Dark,
            ..before.clone()
        };
        let stored = entries(json!({"language": "de", "glass": 0.4}));
        let merged = ours.merged_with(&before, &stored);
        assert_eq!(merged.appearance, Appearance::Dark);
        assert_eq!(merged.language, Some(Language::De));
        assert_eq!(merged.frost, 0.4);
    }
}
