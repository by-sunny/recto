use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SECONDS_PER_DAY: i64 = 86_400;

pub(crate) fn format_date(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default();
    let (year, month, day) = date_of(seconds.div_euclid(SECONDS_PER_DAY));
    let clock = seconds.rem_euclid(SECONDS_PER_DAY);
    format!(
        "D:{year:04}{month:02}{day:02}{:02}{:02}{:02}Z",
        clock / 3600,
        clock / 60 % 60,
        clock % 60
    )
}

pub(crate) fn parse_date(text: &str) -> Option<SystemTime> {
    let text = text.trim().strip_prefix("D:").unwrap_or(text.trim());
    let digits = text.bytes().take_while(u8::is_ascii_digit).count().min(14);
    let (date, zone) = text.split_at(digits);
    let field = |start: usize, length: usize, default: i64| match date.get(start..start + length) {
        Some(part) => part.parse().ok(),
        None if start >= date.len() => Some(default),
        None => None,
    };
    let year = field(0, 4, -1).filter(|year| *year > 0)?;
    let month = field(4, 2, 1).filter(|month| (1..=12).contains(month))?;
    let day = field(6, 2, 1).filter(|day| (1..=31).contains(day))?;
    let clock = field(8, 2, 0)? * 3600 + field(10, 2, 0)? * 60 + field(12, 2, 0)?;
    let seconds = days_until(year, month, day) * SECONDS_PER_DAY + clock - zone_offset(zone);
    UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(seconds).ok()?))
}

fn zone_offset(zone: &str) -> i64 {
    let sign = match zone.bytes().next() {
        Some(b'+') => 1,
        Some(b'-') => -1,
        _ => return 0,
    };
    let mut parts = zone[1..]
        .split(|character: char| !character.is_ascii_digit())
        .map(|part| part.parse::<i64>().unwrap_or_default().min(99));
    let hours = parts.next().unwrap_or_default();
    let minutes = parts.next().unwrap_or_default();
    sign * (hours * 3600 + minutes * 60)
}

fn days_until(year: i64, month: i64, day: i64) -> i64 {
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = shifted_year.div_euclid(400);
    let year_of_era = shifted_year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn date_of(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn formats_known_moments() {
        assert_eq!(format_date(at(0)), "D:19700101000000Z");
        assert_eq!(format_date(at(1_709_210_096)), "D:20240229123456Z");
        assert_eq!(format_date(at(1_798_761_599)), "D:20261231235959Z");
    }

    #[test]
    fn reads_dates_with_and_without_zone() {
        assert_eq!(
            parse_date("D:20240229133456+01'00'"),
            Some(at(1_709_210_096))
        );
        assert_eq!(parse_date("D:20240229123456Z"), Some(at(1_709_210_096)));
        assert_eq!(parse_date("19700102"), Some(at(86_400)));
        assert_eq!(parse_date("D:2024"), Some(at(1_704_067_200)));
        for broken in [
            "",
            "D:",
            "D:20",
            "D:20241",
            "D:20249901",
            "D:äöü",
            "D:99999999999999999999",
        ] {
            assert_eq!(parse_date(broken), None, "{broken}");
        }
    }

    #[test]
    fn dates_survive_a_round_trip() {
        for day in (0..40_000).step_by(17) {
            let time = at(day * 86_400 + 3_723);
            assert_eq!(parse_date(&format_date(time)), Some(time));
        }
    }
}
