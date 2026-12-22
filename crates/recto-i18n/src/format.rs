use crate::texts::Texts;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::time::SystemTime;

const REPLACEMENT: char = '\u{FFFD}';

impl Texts {
    pub fn number(self, value: u64) -> String {
        let mut text = String::new();
        self.push_digits(&mut text, value);
        text
    }

    pub fn percent(self, fraction: f32) -> String {
        let value = (f64::from(fraction) * 100.0).round();
        self.language_percent(&self.number(value as u64))
    }

    pub fn file_size(self, bytes: u64) -> String {
        const KILOBYTE: u64 = 1_000;
        const MEGABYTE: u64 = 1_000_000;
        const GIGABYTE: u64 = 1_000_000_000;
        if bytes < KILOBYTE {
            self.language_bytes(usize::try_from(bytes).unwrap_or_default())
        } else if bytes < MEGABYTE - KILOBYTE / 2 {
            self.language_kilobytes(&self.number(rounded(bytes, KILOBYTE)))
        } else if bytes < GIGABYTE - MEGABYTE / 20 {
            self.language_megabytes(&self.tenths(rounded(bytes, MEGABYTE / 10)))
        } else {
            self.language_gigabytes(&self.tenths(rounded(bytes, GIGABYTE / 10)))
        }
    }

    pub fn date(self, moment: SystemTime) -> Option<String> {
        self.date_in(moment, TimeZone::system())
    }

    pub fn date_time(self, moment: SystemTime) -> Option<String> {
        self.date_time_in(moment, TimeZone::system())
    }

    fn date_in(self, moment: SystemTime, zone: TimeZone) -> Option<String> {
        let local = Timestamp::try_from(moment).ok()?.to_zoned(zone);
        let month = usize::try_from(local.month()).ok()?;
        Some(self.language_date(
            usize::try_from(local.day()).ok()?,
            &format!("{:02}", local.day()),
            &self.language_month(month),
            &format!("{month:02}"),
            &local.year().to_string(),
        ))
    }

    fn date_time_in(self, moment: SystemTime, zone: TimeZone) -> Option<String> {
        let date = self.date_in(moment, zone.clone())?;
        let local = Timestamp::try_from(moment).ok()?.to_zoned(zone);
        let hour12 = match local.hour() % 12 {
            0 => 12,
            hour => hour,
        };
        let time = self.language_time(
            &format!("{:02}", local.hour()),
            &hour12.to_string(),
            if local.hour() < 12 { "am" } else { "pm" },
            &format!("{:02}", local.minute()),
        );
        Some(self.language_date_time(&date, &time))
    }

    fn tenths(self, tenths: u64) -> String {
        let mut text = self.number(tenths / 10);
        if !tenths.is_multiple_of(10) {
            text.push_str(self.language().facts().decimal);
            text.push_str(&(tenths % 10).to_string());
        }
        text
    }

    pub(crate) fn push_number(self, text: &mut String, value: usize) {
        self.push_digits(text, value as u64);
    }

    fn push_digits(self, text: &mut String, value: u64) {
        let facts = self.language().facts();
        let digits = value.to_string();
        if value < facts.group_from {
            text.push_str(&digits);
            return;
        }
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                text.push_str(facts.group);
            }
            text.push(digit);
        }
    }

    pub(crate) fn push_text(self, text: &mut String, value: &str) {
        text.extend(value.chars().map(|letter| {
            if can_disturb_the_line(letter) {
                REPLACEMENT
            } else {
                letter
            }
        }));
    }
}

fn rounded(bytes: u64, unit: u64) -> u64 {
    bytes.saturating_add(unit / 2) / unit
}

fn can_disturb_the_line(letter: char) -> bool {
    letter.is_control()
        || matches!(letter, '\u{2028}' | '\u{2029}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;
    use std::time::Duration;

    const AFTERNOON: u64 = 1_797_948_300;
    const NEW_YEAR: u64 = 1_767_227_100;

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn date_times(seconds: u64) -> Vec<String> {
        Language::ALL
            .into_iter()
            .filter_map(|language| Texts::new(language).date_time_in(at(seconds), TimeZone::UTC))
            .collect()
    }

    #[test]
    fn dates_match_the_unicode_locale_data() {
        assert_eq!(
            date_times(AFTERNOON),
            [
                "22.12.2026, 14:05",
                "Dec 22, 2026, 2:05\u{A0}PM",
                "22 dic 2026, 14:05",
                "22 déc. 2026 à 14:05",
                "22 dic 2026, 14:05",
                "22 gru 2026, 14:05",
                "22 de dez. de 2026, 14:05",
                "22 Ara 2026 14:05",
            ]
        );
    }

    #[test]
    fn the_first_day_and_midnight_are_written_correctly() {
        assert_eq!(
            date_times(NEW_YEAR),
            [
                "01.01.2026, 00:25",
                "Jan 1, 2026, 12:25\u{A0}AM",
                "1 ene 2026, 00:25",
                "1er janv. 2026 à 00:25",
                "1 gen 2026, 00:25",
                "1 sty 2026, 00:25",
                "1 de jan. de 2026, 00:25",
                "1 Oca 2026 00:25",
            ]
        );
    }

    #[test]
    fn dates_follow_the_time_zone() {
        let vienna = TimeZone::fixed(jiff::tz::offset(1));
        let texts = Texts::new(Language::De);
        assert_eq!(
            texts.date_time_in(at(NEW_YEAR - 3_600), vienna).as_deref(),
            Some("01.01.2026, 00:25")
        );
    }

    #[test]
    fn moments_out_of_range_have_no_date() {
        let far = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(1 << 60));
        if let Some(far) = far {
            assert_eq!(Texts::default().date(far), None);
        }
    }
}
