use crate::texts::Language;

pub struct Facts {
    pub tag: &'static str,
    pub name: &'static str,
    pub decimal: &'static str,
    pub group: &'static str,
    pub group_from: u64,
}

impl Default for Language {
    fn default() -> Self {
        Self::REFERENCE
    }
}

impl Language {
    pub const fn tag(self) -> &'static str {
        self.facts().tag
    }

    pub const fn name(self) -> &'static str {
        self.facts().name
    }

    pub fn from_system() -> Self {
        Self::from_preferences(sys_locale::get_locales())
    }

    pub fn from_preferences<Tag: AsRef<str>>(preferences: impl IntoIterator<Item = Tag>) -> Self {
        preferences
            .into_iter()
            .find_map(|tag| Self::from_tag(tag.as_ref()))
            .unwrap_or_default()
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        let wanted: Vec<_> = subtags(tag).collect();
        let base = *wanted.first()?;
        let is_same = |left: &str, right: &str| left.eq_ignore_ascii_case(right);
        let exact = Self::ALL.into_iter().find(|language| {
            let own: Vec<_> = subtags(language.tag()).collect();
            own.len() == wanted.len()
                && own
                    .iter()
                    .zip(&wanted)
                    .all(|(own, wanted)| is_same(own, wanted))
        });
        let general = || {
            Self::ALL
                .into_iter()
                .find(|language| is_same(language.tag(), base))
        };
        let related = || {
            Self::ALL.into_iter().find(|language| {
                subtags(language.tag())
                    .next()
                    .is_some_and(|own| is_same(own, base))
            })
        };
        exact.or_else(general).or_else(related)
    }
}

fn subtags(tag: &str) -> impl Iterator<Item = &str> {
    tag.split(['.', '@'])
        .next()
        .unwrap_or_default()
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_fall_back_to_their_language() {
        for (tag, language) in [
            ("de", Language::De),
            ("de-AT", Language::De),
            ("de_AT.UTF-8", Language::De),
            ("DE-ch", Language::De),
            ("de-Latn-LI", Language::De),
            ("sr_RS@latin", Language::En),
            ("pt-BR", Language::PtBr),
            ("pt_PT.UTF-8", Language::PtBr),
            ("pt", Language::PtBr),
            ("en-GB", Language::En),
            ("fr-CA", Language::Fr),
            ("es-419", Language::Es),
            ("tr_TR", Language::Tr),
        ] {
            assert_eq!(Language::from_preferences([tag]), language, "{tag}");
        }
    }

    #[test]
    fn unknown_tags_are_not_guessed() {
        for tag in [
            "",
            "C",
            "C.UTF-8",
            "POSIX",
            "nl",
            "den",
            "d",
            "-",
            "_.@",
            "zh-Hant-TW",
        ] {
            assert_eq!(Language::from_tag(tag), None, "{tag}");
        }
    }

    #[test]
    fn the_first_known_preference_wins() {
        assert_eq!(
            Language::from_preferences(["nl-NL", "de-AT", "en"]),
            Language::De
        );
        assert_eq!(Language::from_preferences(["en-US", "de-AT"]), Language::En);
        assert_eq!(Language::from_preferences(["nl", "sv"]), Language::En);
        assert_eq!(Language::from_preferences([""; 0]), Language::En);
    }

    #[test]
    fn a_saved_tag_finds_its_language_again() {
        for language in Language::ALL {
            assert_eq!(Language::from_tag(language.tag()), Some(language));
        }
    }
}
