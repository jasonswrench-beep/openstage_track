//! SCORM 1.2 time spans, written HHHH:MM:SS.SS.

const MAX_HUNDREDTHS: u64 = 9999 * 360_000 + 59 * 6_000 + 5_999;

/// Adds two spans. Text that is not a span counts as zero.
pub fn add(a: &str, b: &str) -> String {
    let total = (parse(a) + parse(b)).min(MAX_HUNDREDTHS);
    format!(
        "{:04}:{:02}:{:02}.{:02}",
        total / 360_000,
        total / 6_000 % 60,
        total / 100 % 60,
        total % 100
    )
}

fn parse(span: &str) -> u64 {
    parse_hundredths(span).unwrap_or(0)
}

fn parse_hundredths(span: &str) -> Option<u64> {
    let mut parts = span.split(':');
    let (hours, minutes, seconds) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let (seconds, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));
    let hundredths = match fraction.len() {
        0 => 0,
        1 => number(fraction)? * 10,
        2 => number(fraction)?,
        _ => return None,
    };
    Some(number(hours)? * 360_000 + number(minutes)? * 6_000 + number(seconds)? * 100 + hundredths)
}

fn number(digits: &str) -> Option<u64> {
    (digits.len() <= 4 && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| digits.parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_with_carry() {
        assert_eq!(add("0000:59:59.75", "00:00:00.5"), "0001:00:00.25");
        assert_eq!(add("0000:00:00.00", "00:90:00"), "0001:30:00.00");
    }

    #[test]
    fn ignores_text_that_is_not_a_span() {
        for text in ["", "soon", "1:2", "00:00:00.123", "00:00:-1", "é:00:00"] {
            assert_eq!(add("0000:00:05.00", text), "0000:00:05.00", "{text}");
        }
    }

    #[test]
    fn stops_at_the_largest_span() {
        assert_eq!(add("9999:59:59.99", "0000:00:01.00"), "9999:59:59.99");
    }
}
