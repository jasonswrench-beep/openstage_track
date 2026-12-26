//! ISO 8601 dates and durations, as far as xAPI uses them.

/// A moment, and whether it was written in UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timestamp {
    /// Milliseconds since 1970.
    pub millis: i64,
    pub utc: bool,
}

/// Reads a date and time such as `2026-01-31T09:30:00.250Z`. Without a zone it
/// is taken as UTC but `utc` is false.
pub fn timestamp(text: &str) -> Option<Timestamp> {
    let (date, time) = text.split_once('T')?;
    let (year, month, day) = match date.split('-').collect::<Vec<_>>()[..] {
        [year, month, day] => (number(year, 4)?, number(month, 2)?, number(day, 2)?),
        _ if date.len() == 8 => (
            number(date.get(..4)?, 4)?,
            number(date.get(4..6)?, 2)?,
            number(date.get(6..)?, 2)?,
        ),
        _ => return None,
    };
    if !(1..=12).contains(&month) || !(1..=days_in(year, month)).contains(&day) {
        return None;
    }

    let split = time.find(['Z', '+', '-']).unwrap_or(time.len());
    let (clock, zone) = time.split_at(split);
    let offset = match zone {
        "" | "Z" => 0,
        // xAPI refuses this one: it says that the zone is not known.
        "-00" | "-0000" | "-00:00" => return None,
        _ => {
            let digits = zone[1..].replace(':', "");
            let minutes = match digits.len() {
                2 => number(&digits, 2)? * 60,
                4 => number(digits.get(..2)?, 2)? * 60 + number(digits.get(2..)?, 2)?,
                _ => return None,
            };
            if zone.starts_with('-') {
                -minutes
            } else {
                minutes
            }
        }
    };

    let (whole, fraction) = clock.split_once(['.', ',']).unwrap_or((clock, "0"));
    if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (hour, minute, second) = match whole.split(':').collect::<Vec<_>>()[..] {
        [hour, minute, second] => (number(hour, 2)?, number(minute, 2)?, number(second, 2)?),
        [hour, minute] if !clock.contains(['.', ',']) => (number(hour, 2)?, number(minute, 2)?, 0),
        _ if whole.len() == 6 => (
            number(whole.get(..2)?, 2)?,
            number(whole.get(2..4)?, 2)?,
            number(whole.get(4..)?, 2)?,
        ),
        _ => return None,
    };
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let millis: i64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    let minutes = (days_from_1970(year, month, day) * 24 + hour) * 60 + minute - offset;
    Some(Timestamp {
        millis: (minutes * 60 + second) * 1000 + millis,
        utc: !zone.is_empty() && offset == 0,
    })
}

fn number(digits: &str, length: usize) -> Option<i64> {
    let valid = digits.len() == length && digits.bytes().all(|byte| byte.is_ascii_digit());
    valid.then(|| digits.parse().ok())?
}

fn days_in(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn days_from_1970(year: i64, month: i64, day: i64) -> i64 {
    let before = |year: i64| year * 365 + year / 4 - year / 100 + year / 400;
    let months: i64 = (1..month).map(|month| days_in(year, month)).sum();
    before(year - 1) - before(1969) + months + day - 1
}

/// Whether text is a duration such as `PT1M30S` or `P2W`. Only the last part
/// may have a decimal fraction.
pub fn is_duration(text: &str) -> bool {
    let Some(text) = text.strip_prefix('P') else {
        return false;
    };
    if let Some(weeks) = text.strip_suffix('W') {
        return is_amount(weeks);
    }
    let (date, time) = match text.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (text, None),
    };
    if time == Some("") || (date.is_empty() && time.is_none()) {
        return false;
    }
    let is_last = time.is_none();
    are_parts(date, "YMD", is_last) && are_parts(time.unwrap_or_default(), "HMS", true)
}

fn are_parts(mut text: &str, mut units: &str, may_end_in_fraction: bool) -> bool {
    while !text.is_empty() {
        let Some(end) = text.find(|c: char| c.is_ascii_alphabetic()) else {
            return false;
        };
        let (amount, rest) = text.split_at(end);
        let Some(at) = units.find(&rest[..1]) else {
            return false;
        };
        let whole = amount.bytes().all(|byte| byte.is_ascii_digit());
        if !is_amount(amount) || !(whole || (may_end_in_fraction && rest.len() == 1)) {
            return false;
        }
        text = &rest[1..];
        units = &units[at + 1..];
    }
    true
}

fn is_amount(text: &str) -> bool {
    let (whole, fraction) = text.split_once(['.', ',']).unwrap_or((text, "0"));
    [whole, fraction]
        .iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Writes milliseconds as a duration.
pub fn duration(millis: i64) -> String {
    let millis = millis.max(0);
    format!("PT{}.{:03}S", millis / 1000, millis % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_timestamps() {
        let at = |text| timestamp(text).map(|time| (time.millis, time.utc));
        assert_eq!(at("1970-01-01T00:00:00Z"), Some((0, true)));
        assert_eq!(
            at("2024-02-29T12:00:00.5Z"),
            Some((1_709_208_000_500, true))
        );
        assert_eq!(
            at("2024-02-29T14:00:00.500123+02:00"),
            Some((1_709_208_000_500, false))
        );
        assert_eq!(
            at("2024-02-29T12:00:00+00:00"),
            Some((1_709_208_000_000, true))
        );
        assert_eq!(at("20240229T120000Z"), Some((1_709_208_000_000, true)));
        assert_eq!(at("2024-02-29T12:00:00"), Some((1_709_208_000_000, false)));
        for wrong in [
            "",
            "2024-02-29",
            "2023-02-29T00:00:00Z",
            "2024-13-01T00:00:00Z",
            "2024-01-01T24:01:00Z",
            "2024-01-01T00:00:00-00:00",
            "2024-01-01T00:00:00.Z",
            "2024-01-01 00:00:00Z",
            "yesterdayT00:00:00Z",
            "2024-01-01T00:00:00é",
        ] {
            assert_eq!(at(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn reads_durations() {
        for right in [
            "PT0S",
            "PT1M30.5S",
            "P1Y2M3DT4H5M6S",
            "P2W",
            "PT1.5H",
            "P1D",
        ] {
            assert!(is_duration(right), "{right}");
        }
        for wrong in [
            "", "P", "PT", "1M", "PT1", "PTS", "PT1S1M", "PT1.5H1S", "P1H", "PT-1S",
        ] {
            assert!(!is_duration(wrong), "{wrong}");
        }
        assert_eq!(duration(61_005), "PT61.005S");
    }
}
