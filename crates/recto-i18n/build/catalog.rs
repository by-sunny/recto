use crate::plural::{Category, Condition};
use fluent_syntax::ast::{Entry, Expression, InlineExpression, PatternElement, VariantKey};
use fluent_syntax::parser::parse;
use fluent_syntax::unicode::unescape_unicode_to_string;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

pub const REFERENCE: &str = "en";
pub const LANGUAGE_PREFIX: &str = "language-";
const PLURAL_PREFIX: &str = "language-plural-";
const PROBE_LIMIT: u64 = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Number,
    Text,
}

pub const ARGUMENTS: [(&str, Kind); 13] = [
    ("number", Kind::Number),
    ("count", Kind::Number),
    ("page", Kind::Number),
    ("width", Kind::Number),
    ("height", Kind::Number),
    ("name", Kind::Text),
    ("author", Kind::Text),
    ("date", Kind::Text),
    ("time", Kind::Text),
    ("key", Kind::Text),
    ("version", Kind::Text),
    ("reason", Kind::Text),
    ("characters", Kind::Text),
];

pub const LANGUAGE_ARGUMENTS: [(&str, &[(&str, Kind)]); 9] = [
    ("language-percent", &[("value", Kind::Text)]),
    ("language-month", &[("month", Kind::Number)]),
    (
        "language-date",
        &[
            ("day", Kind::Number),
            ("day-padded", Kind::Text),
            ("month", Kind::Text),
            ("month-padded", Kind::Text),
            ("year", Kind::Text),
        ],
    ),
    (
        "language-time",
        &[
            ("hour", Kind::Text),
            ("hour12", Kind::Text),
            ("half", Kind::Text),
            ("minute", Kind::Text),
        ],
    ),
    (
        "language-date-time",
        &[("date", Kind::Text), ("time", Kind::Text)],
    ),
    ("language-bytes", &[("count", Kind::Number)]),
    ("language-kilobytes", &[("value", Kind::Text)]),
    ("language-megabytes", &[("value", Kind::Text)]),
    ("language-gigabytes", &[("value", Kind::Text)]),
];

pub const LANGUAGE_FACTS: [&str; 4] = [
    "language-name",
    "language-decimal",
    "language-group",
    "language-group-from",
];

pub type Pattern = Vec<Part>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Literal(String),
    Argument(String),
    Choice {
        argument: String,
        variants: Vec<Variant>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub case: Case,
    pub is_default: bool,
    pub pattern: Pattern,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Case {
    Exact(u64),
    Word(String),
}

#[derive(Debug, Clone)]
pub struct LanguageFile {
    pub tag: String,
    pub texts: BTreeMap<String, Pattern>,
    pub plurals: Vec<(Category, Condition)>,
    pub broken: Vec<Problem>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Problem {
    pub language: String,
    pub key: Option<String>,
    pub what: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "languages/{}.ftl: ", self.language)?;
        if let Some(key) = &self.key {
            write!(formatter, "{key}: ")?;
        }
        formatter.write_str(&self.what)
    }
}

pub fn read_languages(folder: &Path) -> Result<Vec<LanguageFile>, String> {
    let entries = std::fs::read_dir(folder)
        .map_err(|error| format!("cannot read {}: {error}", folder.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.extension().is_none_or(|extension| extension != "ftl") {
            continue;
        }
        let tag = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| format!("{} has an unusable name", path.display()))?;
        let source = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        files.push(LanguageFile::parse(tag, &source));
    }
    files.sort_by_cached_key(|file| (file.name().to_lowercase(), file.tag.clone()));
    Ok(files)
}

pub fn reference_of(files: &[LanguageFile]) -> Result<&LanguageFile, String> {
    files
        .iter()
        .find(|file| file.tag == REFERENCE)
        .ok_or_else(|| format!("languages/{REFERENCE}.ftl is missing"))
}

impl LanguageFile {
    pub fn parse(tag: &str, source: &str) -> Self {
        let mut file = Self {
            tag: tag.to_owned(),
            texts: BTreeMap::new(),
            plurals: Vec::new(),
            broken: Vec::new(),
        };
        let resource = match parse(source) {
            Ok(resource) => resource,
            Err((resource, errors)) => {
                for error in errors {
                    let line = source
                        .get(..error.pos.start)
                        .map_or(0, |before| before.matches('\n').count() + 1);
                    file.report(None, format!("line {line} cannot be read: {error}"));
                }
                resource
            }
        };
        for entry in &resource.body {
            match entry {
                Entry::Message(message) => {
                    let key = message.id.name;
                    if !message.attributes.is_empty() {
                        file.report(Some(key), "attributes are not supported".to_owned());
                    }
                    match message
                        .value
                        .as_ref()
                        .map(|value| read_pattern(&value.elements))
                    {
                        Some(Ok(pattern)) => file.add(key, pattern),
                        Some(Err(what)) => file.report(Some(key), what),
                        None => file.report(Some(key), "the text is empty".to_owned()),
                    }
                }
                Entry::Term(term) => file.report(
                    Some(term.id.name),
                    "terms with a leading minus are not supported".to_owned(),
                ),
                _ => {}
            }
        }
        file
    }

    fn add(&mut self, key: &str, pattern: Pattern) {
        if let Some(category) = key.strip_prefix(PLURAL_PREFIX) {
            let rule = plain_text(&pattern).unwrap_or_default();
            match (Category::from_keyword(category), Condition::parse(&rule)) {
                (None | Some(Category::Other), _) => {
                    self.report(Some(key), format!("there is no plural form \"{category}\""));
                }
                (_, Err(what)) => self.report(Some(key), what),
                (Some(category), Ok(condition)) => {
                    self.plurals.push((category, condition));
                    self.plurals.sort_by_key(|(category, _)| *category);
                }
            }
        } else if self.texts.insert(key.to_owned(), pattern).is_some() {
            self.report(Some(key), "the key appears twice".to_owned());
        }
    }

    fn report(&mut self, key: Option<&str>, what: String) {
        self.broken.push(Problem {
            language: self.tag.clone(),
            key: key.map(str::to_owned),
            what,
        });
    }

    pub fn name(&self) -> String {
        self.fact("language-name")
            .unwrap_or_else(|| self.tag.clone())
    }

    pub fn fact(&self, key: &str) -> Option<String> {
        self.texts.get(key).and_then(plain_text)
    }

    pub fn category(&self, count: u64) -> Category {
        self.plurals
            .iter()
            .find(|(_, condition)| condition.holds(count))
            .map_or(Category::Other, |(category, _)| *category)
    }

    fn categories_in_use(&self) -> BTreeSet<Category> {
        (0..PROBE_LIMIT).map(|count| self.category(count)).collect()
    }

    pub fn problems(&self, reference: &Self) -> Vec<Problem> {
        let mut problems = self.broken.clone();
        let mut add = |key: &str, what: String| {
            problems.push(Problem {
                language: self.tag.clone(),
                key: Some(key.to_owned()),
                what,
            });
        };
        for key in reference.texts.keys() {
            if !self.texts.contains_key(key) {
                add(key, "the text is missing".to_owned());
            }
        }
        for (key, pattern) in &self.texts {
            match reference.texts.get(key) {
                None => add(key, format!("the key is not in {REFERENCE}.ftl")),
                Some(expected) => {
                    for what in self.differences(key, pattern, expected) {
                        add(key, what);
                    }
                }
            }
        }
        problems.sort();
        problems
    }

    fn differences(&self, key: &str, pattern: &Pattern, expected: &Pattern) -> Vec<String> {
        let mut found = Vec::new();
        let used = arguments_of(pattern);
        if LANGUAGE_FACTS.contains(&key) {
            if plain_text(pattern).is_none() {
                found.push("arguments are not possible here".to_owned());
            }
            if key == "language-group-from"
                && plain_text(pattern).is_some_and(|text| text.parse::<u64>().is_err())
            {
                found.push("this has to be a whole number".to_owned());
            }
            return found;
        }
        if key.starts_with(LANGUAGE_PREFIX) {
            for argument in &used {
                if kind_of(key, argument).is_none() {
                    found.push(format!("there is no argument ${argument} here"));
                }
            }
            if used.is_empty() {
                found.push("the text has to use its argument".to_owned());
            }
        } else {
            let wanted = arguments_of(expected);
            for argument in used.iter().filter(|used| kind_of(key, used).is_none()) {
                found.push(format!("${argument} is not in the list of arguments"));
            }
            for argument in wanted.difference(&used) {
                found.push(format!("the argument ${argument} is missing"));
            }
            for argument in used.difference(&wanted) {
                found.push(format!("there is no argument ${argument} here"));
            }
        }
        self.check_choices(key, pattern, &mut found);
        if self.plurals.is_empty() {
            return found;
        }
        for argument in plural_arguments(expected) {
            if !plural_arguments(pattern).contains(&argument) {
                found.push(format!("the plural forms for ${argument} are missing"));
            }
        }
        found
    }

    fn check_choices(&self, key: &str, pattern: &Pattern, found: &mut Vec<String>) {
        for part in pattern {
            let Part::Choice { argument, variants } = part else {
                continue;
            };
            let kind = kind_of(key, argument);
            let categories: Vec<_> = variants.iter().filter_map(Variant::category).collect();
            if kind == Some(Kind::Number)
                && categories.iter().any(|given| *given != Category::Other)
            {
                let in_use = self.categories_in_use();
                for category in in_use.iter().filter(|wanted| !categories.contains(wanted)) {
                    found.push(format!("the form [{}] is missing", category.keyword()));
                }
                for category in categories.iter().filter(|given| !in_use.contains(given)) {
                    found.push(format!("the form [{}] is never used", category.keyword()));
                }
            }
            for variant in variants {
                match (&variant.case, kind) {
                    (Case::Word(word), Some(Kind::Number)) if variant.category().is_none() => {
                        found.push(format!("there is no plural form [{word}]"));
                    }
                    (Case::Exact(value), Some(Kind::Text)) => {
                        found.push(format!("${argument} is a text and is never [{value}]"));
                    }
                    _ => {}
                }
                self.check_choices(key, &variant.pattern, found);
            }
        }
    }
}

impl Variant {
    pub fn category(&self) -> Option<Category> {
        match &self.case {
            Case::Word(word) => Category::from_keyword(word),
            Case::Exact(_) => None,
        }
    }
}

pub fn kind_of(key: &str, argument: &str) -> Option<Kind> {
    let table = if key.starts_with(LANGUAGE_PREFIX) {
        LANGUAGE_ARGUMENTS
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, arguments)| *arguments)?
    } else {
        ARGUMENTS.as_slice()
    };
    table
        .iter()
        .find(|(name, _)| *name == argument)
        .map(|(_, kind)| *kind)
}

pub fn arguments_of(pattern: &Pattern) -> BTreeSet<String> {
    let mut arguments = BTreeSet::new();
    for part in pattern {
        match part {
            Part::Literal(_) => {}
            Part::Argument(argument) => {
                arguments.insert(argument.clone());
            }
            Part::Choice { argument, variants } => {
                arguments.insert(argument.clone());
                for variant in variants {
                    arguments.extend(arguments_of(&variant.pattern));
                }
            }
        }
    }
    arguments
}

fn plural_arguments(pattern: &Pattern) -> BTreeSet<String> {
    let mut arguments = BTreeSet::new();
    for part in pattern {
        if let Part::Choice { argument, variants } = part {
            if variants.iter().any(|variant| variant.category().is_some()) {
                arguments.insert(argument.clone());
            }
            for variant in variants {
                arguments.extend(plural_arguments(&variant.pattern));
            }
        }
    }
    arguments
}

pub fn plain_text(pattern: &Pattern) -> Option<String> {
    pattern
        .iter()
        .map(|part| match part {
            Part::Literal(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn read_pattern(elements: &[PatternElement<&str>]) -> Result<Pattern, String> {
    let mut parts: Pattern = Vec::new();
    for element in elements {
        let part = match element {
            PatternElement::TextElement { value } => Part::Literal((*value).to_owned()),
            PatternElement::Placeable { expression } => read_expression(expression)?,
        };
        match (parts.last_mut(), part) {
            (Some(Part::Literal(before)), Part::Literal(text)) => before.push_str(&text),
            (_, part) => parts.push(part),
        }
    }
    Ok(parts)
}

fn read_expression(expression: &Expression<&str>) -> Result<Part, String> {
    match expression {
        Expression::Inline(InlineExpression::StringLiteral { value }) => Ok(Part::Literal(
            unescape_unicode_to_string(value).into_owned(),
        )),
        Expression::Inline(InlineExpression::VariableReference { id }) => {
            Ok(Part::Argument(id.name.to_owned()))
        }
        Expression::Select {
            selector: InlineExpression::VariableReference { id },
            variants,
        } => Ok(Part::Choice {
            argument: id.name.to_owned(),
            variants: variants
                .iter()
                .map(|variant| {
                    Ok(Variant {
                        case: match variant.key {
                            VariantKey::Identifier { name } => Case::Word(name.to_owned()),
                            VariantKey::NumberLiteral { value } => Case::Exact(
                                value
                                    .parse()
                                    .map_err(|_| format!("[{value}] is not a whole number"))?,
                            ),
                        },
                        is_default: variant.default,
                        pattern: read_pattern(&variant.value.elements)?,
                    })
                })
                .collect::<Result<_, String>>()?,
        }),
        _ => Err("only arguments, quoted characters and choices are supported".to_owned()),
    }
}
