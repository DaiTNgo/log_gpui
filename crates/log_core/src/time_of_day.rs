//! A time of day typed by hand, read the same way by Go to and the Filter.

use chrono::{NaiveTime, Timelike};

/// Seconds since midnight of a typed time of day: `H:MM`, `HH:MM`,
/// `H:MM:SS`, `HH:MM:SS`, with an optional fraction of a second written with
/// `.` or `,` (`10:05:30.25`, `10:05:30,25`). The hour may have one digit;
/// minutes and seconds have two. A leap second (`:60`) is not a time of day.
pub(crate) fn parse_time_of_day(text: &str) -> Option<f64> {
    let text = text.trim().replacen(',', ".", 1);
    let (whole, fraction) = text.split_once('.').map_or((text.as_str(), None), |(w, f)| (w, Some(f)));
    let mut parts = whole.split(':');
    let (h, m, s) = (parts.next()?, parts.next()?, parts.next());
    // chrono takes one digit for minutes and seconds too; a typed time has two.
    let two_digits = |p: &str| p.len() == 2;
    if parts.next().is_some() || h.is_empty() || h.len() > 2 || !two_digits(m) || !s.is_none_or(two_digits) {
        return None;
    }
    if fraction.is_some() && s.is_none() {
        return None;
    }
    let fmt = if s.is_some() { "%H:%M:%S%.f" } else { "%H:%M" };
    let tod = NaiveTime::parse_from_str(&text, fmt).ok()?;
    if tod.nanosecond() >= 1_000_000_000 {
        return None;
    }
    Some(f64::from(tod.num_seconds_from_midnight()) + f64::from(tod.nanosecond()) / 1e9)
}

#[cfg(test)]
mod tests {
    use super::parse_time_of_day;

    #[test]
    fn reads_hours_minutes_seconds_and_fractions() {
        assert_eq!(parse_time_of_day("9:05"), Some(9.0 * 3600.0 + 300.0));
        assert_eq!(parse_time_of_day("09:05"), Some(9.0 * 3600.0 + 300.0));
        assert_eq!(parse_time_of_day("10:05:30"), Some(36_330.0));
        assert_eq!(parse_time_of_day("9:05:30"), Some(9.0 * 3600.0 + 330.0));
        assert_eq!(parse_time_of_day("10:05:30.25"), Some(36_330.25));
        assert_eq!(parse_time_of_day("10:05:30,25"), Some(36_330.25));
        assert_eq!(parse_time_of_day(" 10:05 "), Some(36_300.0));
    }

    #[test]
    fn refuses_what_is_not_a_time_of_day() {
        for text in [
            "", "12", "25:00", "10:60", "10:5", "100:05", "1:2:3:4", "10:05:3", "10:05:60", "10:05.5", "10:05:30.",
            "10:05:30,2,5", "abc", "10:05:30Z",
        ] {
            assert_eq!(parse_time_of_day(text), None, "{text}");
        }
    }
}
