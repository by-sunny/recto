use crate::arrangement::PIXELS_PER_POINT;
use crate::session::turns_direction;
use recto_document::Document;
use recto_document::hayro_syntax::object::DateTime;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LONGEST_FACT: usize = 1000;
const MILLIMETRES_PER_POINT: f32 = 25.4 / 72.0;
const SECONDS_PER_DAY: i64 = 86_400;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub file: String,
    pub folder: PathBuf,
    pub bytes: u64,
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub program: Option<String>,
    pub producer: Option<String>,
    pub created: Option<SystemTime>,
    pub changed: Option<SystemTime>,
    pub version: String,
}

pub fn harmless(text: &str) -> String {
    text.chars()
        .take(LONGEST_FACT)
        .map(|character| {
            if character.is_whitespace() {
                ' '
            } else if character.is_control() || turns_direction(character) {
                char::REPLACEMENT_CHARACTER
            } else {
                character
            }
        })
        .collect()
}

pub fn millimetres(points: f32) -> u32 {
    let millimetres = (points * MILLIMETRES_PER_POINT).round();
    millimetres.clamp(0.0, 1e9) as u32
}

pub fn millimetres_of_pixels(pixels: f64) -> u32 {
    millimetres((pixels / PIXELS_PER_POINT) as f32)
}

fn days_since_epoch(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn moment(date: &DateTime) -> Option<SystemTime> {
    let days = days_since_epoch(date.year.into(), date.month.into(), date.day.into());
    let minutes = i64::from(date.utc_offset_minute) * 60;
    let offset = i64::from(date.utc_offset_hour) * 3600
        + if date.utc_offset_hour < 0 {
            -minutes
        } else {
            minutes
        };
    let seconds = days * SECONDS_PER_DAY
        + i64::from(date.hour) * 3600
        + i64::from(date.minute) * 60
        + i64::from(date.second)
        - offset;
    let distance = Duration::from_secs(seconds.unsigned_abs());
    if seconds < 0 {
        UNIX_EPOCH.checked_sub(distance)
    } else {
        UNIX_EPOCH.checked_add(distance)
    }
}

impl Facts {
    pub fn of(document: &Document, path: &Path) -> Self {
        let metadata = document.metadata();
        let raw = document.pdf().metadata();
        let clean = |text: Option<String>| text.map(|text| harmless(&text));
        Self {
            file: path
                .file_name()
                .map(|name| harmless(&name.to_string_lossy()))
                .unwrap_or_default(),
            folder: path.parent().map(Path::to_owned).unwrap_or_default(),
            bytes: document.pdf().data().as_ref().len() as u64,
            title: clean(metadata.title),
            author: clean(metadata.author),
            subject: clean(metadata.subject),
            keywords: clean(metadata.keywords),
            program: clean(metadata.creator),
            producer: clean(metadata.producer),
            created: raw.creation_date.as_ref().and_then(moment),
            changed: raw.modification_date.as_ref().and_then(moment),
            version: version_of(document),
        }
    }
}

fn version_of(document: &Document) -> String {
    let name = format!("{:?}", document.pdf().version());
    let digits: Vec<char> = name.chars().filter(char::is_ascii_digit).collect();
    match digits[..] {
        [major, minor] => format!("{major}.{minor}"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(date: &DateTime) -> i64 {
        moment(date)
            .and_then(|moment| moment.duration_since(UNIX_EPOCH).ok())
            .map_or(-1, |time| time.as_secs() as i64)
    }

    #[test]
    fn dates_of_documents_become_moments() {
        let mut date = DateTime {
            year: 2026,
            month: 12,
            day: 22,
            hour: 17,
            minute: 30,
            second: 5,
            utc_offset_hour: 1,
            utc_offset_minute: 0,
        };
        assert_eq!(seconds(&date), 1_797_957_005);
        date.utc_offset_hour = -3;
        date.utc_offset_minute = 30;
        assert_eq!(seconds(&date), 1_797_957_005 + 4 * 3600 + 1800);
        assert_eq!(days_since_epoch(2000, 3, 1), 11_017);
        assert_eq!(days_since_epoch(1970, 1, 1), 0);
    }

    #[test]
    fn texts_from_documents_are_harmless() {
        assert_eq!(harmless("a\nb\u{202E}c\u{7}"), "a b\u{FFFD}c\u{FFFD}");
        assert_eq!(harmless(&"x".repeat(5000)).len(), LONGEST_FACT);
        assert_eq!((millimetres(595.28), millimetres(841.89)), (210, 297));
    }
}
