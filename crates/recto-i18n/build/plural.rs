#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

impl Category {
    pub const RULED: [Self; 5] = [Self::Zero, Self::One, Self::Two, Self::Few, Self::Many];

    pub fn keyword(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::One => "one",
            Self::Two => "two",
            Self::Few => "few",
            Self::Many => "many",
            Self::Other => "other",
        }
    }

    pub fn from_keyword(keyword: &str) -> Option<Self> {
        Self::RULED
            .into_iter()
            .chain([Self::Other])
            .find(|category| category.keyword() == keyword)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    Constant(bool),
    Range {
        modulus: Option<u64>,
        ranges: Vec<(u64, u64)>,
        inside: bool,
    },
    All(Vec<Condition>),
    Any(Vec<Condition>),
}

impl Condition {
    pub fn parse(rule: &str) -> Result<Self, String> {
        let rule = rule.split('@').next().unwrap_or_default();
        let any = split_words(rule, "or")
            .into_iter()
            .map(|part| {
                split_words(&part, "and")
                    .iter()
                    .map(|relation| parse_relation(relation))
                    .collect::<Result<Vec<_>, _>>()
                    .map(all_of)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(any_of(any))
    }

    pub fn holds(&self, count: u64) -> bool {
        match self {
            Self::Constant(value) => *value,
            Self::Range {
                modulus,
                ranges,
                inside,
            } => {
                let value = modulus.map_or(count, |modulus| count % modulus);
                let found = ranges
                    .iter()
                    .any(|(first, last)| (*first..=*last).contains(&value));
                found == *inside
            }
            Self::All(conditions) => conditions.iter().all(|condition| condition.holds(count)),
            Self::Any(conditions) => conditions.iter().any(|condition| condition.holds(count)),
        }
    }

    pub fn as_rust(&self) -> String {
        match self {
            Self::Constant(value) => value.to_string(),
            Self::Range {
                modulus,
                ranges,
                inside,
            } => {
                let value =
                    modulus.map_or("count".to_owned(), |modulus| format!("count % {modulus}"));
                let ranges: Vec<_> = ranges
                    .iter()
                    .map(|(first, last)| {
                        if first == last {
                            first.to_string()
                        } else {
                            format!("{first}..={last}")
                        }
                    })
                    .collect();
                let negation = if *inside { "" } else { "!" };
                format!("{negation}matches!({value}, {})", ranges.join(" | "))
            }
            Self::All(conditions) => join(conditions, " && "),
            Self::Any(conditions) => join(conditions, " || "),
        }
    }
}

fn join(conditions: &[Condition], operator: &str) -> String {
    let parts: Vec<_> = conditions
        .iter()
        .map(|condition| match condition {
            Condition::All(_) | Condition::Any(_) => format!("({})", condition.as_rust()),
            _ => condition.as_rust(),
        })
        .collect();
    parts.join(operator)
}

fn all_of(mut conditions: Vec<Condition>) -> Condition {
    if conditions.contains(&Condition::Constant(false)) {
        return Condition::Constant(false);
    }
    conditions.retain(|condition| *condition != Condition::Constant(true));
    match conditions.len() {
        0 => Condition::Constant(true),
        1 => conditions.remove(0),
        _ => Condition::All(conditions),
    }
}

fn any_of(mut conditions: Vec<Condition>) -> Condition {
    if conditions.contains(&Condition::Constant(true)) {
        return Condition::Constant(true);
    }
    conditions.retain(|condition| *condition != Condition::Constant(false));
    match conditions.len() {
        0 => Condition::Constant(false),
        1 => conditions.remove(0),
        _ => Condition::Any(conditions),
    }
}

fn split_words(rule: &str, separator: &str) -> Vec<String> {
    let words: Vec<_> = rule.split_whitespace().collect();
    words
        .split(|word| *word == separator)
        .map(|part| part.join(" "))
        .collect()
}

fn parse_relation(relation: &str) -> Result<Condition, String> {
    let unreadable = || format!("cannot read the plural rule \"{relation}\"");
    let (left, right, inside) = match relation.split_once("!=") {
        Some((left, right)) => (left, right, false),
        None => {
            let (left, right) = relation.split_once('=').ok_or_else(unreadable)?;
            (left, right, true)
        }
    };
    let (operand, modulus) = match left.split_once('%') {
        Some((operand, modulus)) => {
            let modulus = parse_number(modulus)
                .filter(|modulus| *modulus > 0)
                .ok_or_else(unreadable)?;
            (operand.trim(), Some(modulus))
        }
        None => (left.trim(), None),
    };
    let ranges = right
        .split(',')
        .map(|range| match range.split_once("..") {
            Some((first, last)) => Some((parse_number(first)?, parse_number(last)?)),
            None => parse_number(range).map(|value| (value, value)),
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(unreadable)?;
    let condition = Condition::Range {
        modulus,
        ranges,
        inside,
    };
    match operand {
        "n" | "i" => Ok(condition),
        "v" | "w" | "f" | "t" | "c" | "e" => Ok(Condition::Constant(condition.holds(0))),
        _ => Err(unreadable()),
    }
}

fn parse_number(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}
