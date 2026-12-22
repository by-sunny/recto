use crate::catalog::{
    ARGUMENTS, Case, Kind, LANGUAGE_ARGUMENTS, LANGUAGE_FACTS, LANGUAGE_PREFIX, LanguageFile, Part,
    Pattern, Problem, Variant, arguments_of, plain_text,
};
use std::fmt::Write;

type Argument = (&'static str, Kind);

pub fn generate(files: &[LanguageFile], reference: &LanguageFile, problems: &[Problem]) -> String {
    let usable = |file: &LanguageFile, key: &str| {
        !problems.iter().any(|problem| {
            problem.language == file.tag
                && problem.key.as_deref().is_none_or(|broken| broken == key)
        })
    };
    let pattern_of = |file: &'_ LanguageFile, key: &str| {
        file.texts
            .get(key)
            .filter(|_| usable(file, key))
            .cloned()
            .map(|pattern| (file.tag.clone(), pattern))
    };
    let mut code = String::new();
    write_language(&mut code, files, reference);
    code.push_str("impl Texts {\n");
    write_plural(&mut code, files);
    for (key, expected) in &reference.texts {
        if LANGUAGE_FACTS.contains(&key.as_str()) {
            continue;
        }
        let texts: Vec<_> = files
            .iter()
            .map(|file| (file.tag.as_str(), pattern_of(file, key)))
            .collect();
        let arguments = parameters(key, expected);
        if arguments.is_empty() {
            write_plain(&mut code, key, &texts, expected);
        } else {
            write_filled(&mut code, key, &texts, &arguments);
        }
    }
    code.push_str("}\n");
    code
}

type Given<'a> = (&'a str, Option<(String, Pattern)>);

fn write_language(code: &mut String, files: &[LanguageFile], reference: &LanguageFile) {
    let variants: Vec<_> = files.iter().map(|file| variant_of(&file.tag)).collect();
    let list = |prefix: &str| {
        variants
            .iter()
            .map(|variant| format!("{prefix}{variant}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let _ = write!(
        code,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]\n\
         pub enum Language {{ {} }}\n\
         impl Language {{\n\
         pub const ALL: [Self; {}] = [{}];\n\
         pub(crate) const REFERENCE: Self = Self::{};\n\
         pub(crate) const fn facts(self) -> &'static Facts {{ match self {{\n",
        list(""),
        files.len(),
        list("Self::"),
        variant_of(&reference.tag),
    );
    for file in files {
        let fact = |key: &str| {
            file.fact(key)
                .or_else(|| reference.fact(key))
                .unwrap_or_default()
        };
        let _ = writeln!(
            code,
            "Self::{} => &Facts {{ tag: {:?}, name: {:?}, decimal: {:?}, group: {:?}, \
             group_from: {} }},",
            variant_of(&file.tag),
            file.tag,
            file.name(),
            fact("language-decimal"),
            fact("language-group"),
            fact("language-group-from").parse::<u64>().unwrap_or(1000),
        );
    }
    code.push_str("}}\n}\n");
}

fn write_plural(code: &mut String, files: &[LanguageFile]) {
    code.push_str("fn plural(self, count: usize) -> Plural { match self.language() {\n");
    for file in files {
        let _ = write!(code, "Language::{} => ", variant_of(&file.tag));
        if file.plurals.is_empty() {
            code.push_str("Plural::Other,\n");
            continue;
        }
        code.push_str("{ ");
        for (category, condition) in &file.plurals {
            let _ = write!(
                code,
                "if {} {{ Plural::{category:?} }} else ",
                condition.as_rust()
            );
        }
        code.push_str("{ Plural::Other } }\n");
    }
    code.push_str("}}\n");
}

fn write_plain(code: &mut String, key: &str, texts: &[Given<'_>], reference: &Pattern) {
    let english = plain_text(reference).unwrap_or_default();
    let _ = writeln!(
        code,
        "{} const fn {}(self) -> &'static str {{ match self.language() {{",
        visibility(key),
        function_name(key)
    );
    for (tag, given) in texts {
        let text = given
            .as_ref()
            .and_then(|(_, pattern)| plain_text(pattern))
            .unwrap_or_else(|| english.clone());
        let _ = writeln!(code, "Language::{} => {text:?},", variant_of(tag));
    }
    code.push_str("}}\n");
}

fn write_filled(code: &mut String, key: &str, texts: &[Given<'_>], arguments: &[Argument]) {
    let parameters: Vec<_> = arguments
        .iter()
        .map(|(name, kind)| {
            let kind = match kind {
                Kind::Number => "usize",
                Kind::Text => "&str",
            };
            format!("{}: {kind}", parameter_name(name))
        })
        .collect();
    let names: Vec<_> = arguments
        .iter()
        .map(|(name, _)| parameter_name(name))
        .collect();
    let _ = write!(
        code,
        "{} fn {}(self, {}) -> String {{\nlet mut text = String::new();\nmatch self.language() {{\n",
        visibility(key),
        function_name(key),
        parameters.join(", ")
    );
    for (tag, given) in texts {
        let _ = write!(code, "Language::{} => {{ ", variant_of(tag));
        match given {
            Some((_, pattern)) => write_pattern(code, pattern, arguments),
            None => {
                let _ = write!(
                    code,
                    "return Self::new(Language::REFERENCE).{}({});",
                    function_name(key),
                    names.join(", ")
                );
            }
        }
        code.push_str(" }\n");
    }
    code.push_str("}\ntext }\n");
}

fn write_pattern(code: &mut String, pattern: &Pattern, arguments: &[Argument]) {
    for part in pattern {
        match part {
            Part::Literal(text) => {
                let mut letters = text.chars();
                let _ = match (letters.next(), letters.next()) {
                    (Some(only), None) => write!(code, "text.push({only:?}); "),
                    _ => write!(code, "text.push_str({text:?}); "),
                };
            }
            Part::Argument(name) => {
                let function = match kind_in(arguments, name) {
                    Kind::Number => "push_number",
                    Kind::Text => "push_text",
                };
                let _ = write!(
                    code,
                    "self.{function}(&mut text, {}); ",
                    parameter_name(name)
                );
            }
            Part::Choice { argument, variants } => {
                write_choice(code, argument, variants, arguments);
            }
        }
    }
}

fn write_choice(code: &mut String, argument: &str, variants: &[Variant], arguments: &[Argument]) {
    let is_number = kind_in(arguments, argument) == Kind::Number;
    let name = parameter_name(argument);
    let Some(default) = variants.iter().find(|variant| variant.is_default) else {
        return;
    };
    let (plurals, values): (Vec<_>, Vec<_>) = variants
        .iter()
        .filter(|variant| !variant.is_default)
        .partition(|variant| is_number && variant.category().is_some());
    if values.is_empty() {
        write_plural_choice(code, &name, &plurals, default, arguments);
        return;
    }
    let _ = write!(code, "match {name} {{ ");
    for variant in values {
        let _ = match &variant.case {
            Case::Exact(value) => write!(code, "{value} => {{ "),
            Case::Word(word) => write!(code, "{word:?} => {{ "),
        };
        write_pattern(code, &variant.pattern, arguments);
        code.push_str("} ");
    }
    code.push_str("_ => { ");
    write_plural_choice(code, &name, &plurals, default, arguments);
    code.push_str("} } ");
}

fn write_plural_choice(
    code: &mut String,
    name: &str,
    plurals: &[&Variant],
    default: &Variant,
    arguments: &[Argument],
) {
    if plurals.is_empty() {
        write_pattern(code, &default.pattern, arguments);
        return;
    }
    let _ = write!(code, "match self.plural({name}) {{ ");
    for variant in plurals {
        if let Some(category) = variant.category() {
            let _ = write!(code, "Plural::{category:?} => {{ ");
            write_pattern(code, &variant.pattern, arguments);
            code.push_str("} ");
        }
    }
    code.push_str("_ => { ");
    write_pattern(code, &default.pattern, arguments);
    code.push_str("} } ");
}

fn parameters(key: &str, pattern: &Pattern) -> Vec<Argument> {
    if key.starts_with(LANGUAGE_PREFIX) {
        return LANGUAGE_ARGUMENTS
            .iter()
            .find(|(name, _)| *name == key)
            .map_or_else(Vec::new, |(_, arguments)| arguments.to_vec());
    }
    let used = arguments_of(pattern);
    ARGUMENTS
        .into_iter()
        .filter(|(name, _)| used.contains(*name))
        .collect()
}

fn kind_in(arguments: &[Argument], name: &str) -> Kind {
    arguments
        .iter()
        .find(|(argument, _)| *argument == name)
        .map_or(Kind::Text, |(_, kind)| *kind)
}

fn visibility(key: &str) -> &'static str {
    if key.starts_with(LANGUAGE_PREFIX) {
        "pub(crate)"
    } else {
        "pub"
    }
}

fn function_name(key: &str) -> String {
    key.replace('-', "_")
}

fn parameter_name(argument: &str) -> String {
    argument.replace('-', "_")
}

fn variant_of(tag: &str) -> String {
    tag.split('-')
        .map(|part| {
            let mut letters = part.chars();
            letters.next().map_or_else(String::new, |first| {
                first.to_uppercase().collect::<String>() + &letters.as_str().to_lowercase()
            })
        })
        .collect()
}
