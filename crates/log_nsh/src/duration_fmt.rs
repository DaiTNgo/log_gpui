//! How a length of time between two lines is written: the Time Gap of the
//! Main View, the Δt of a Line Selection and the Inspector's Time band all
//! write it this one way. No sign is added for a positive length: callers
//! put "+" or "Δt " before it.

/// `ms` written by its size: "12 ms" under a second; "12.4 s" under a
/// minute (one decimal when `subsecond`, the timestamps having parts of a
/// second, else "12 s"); "3 m 20 s" under an hour; "2 h 05 m" under a day;
/// then "1 d 4 h". A negative length gets a leading "−" (U+2212).
pub fn format_duration(ms: i64, subsecond: bool) -> String {
    let sign = if ms < 0 { "\u{2212}" } else { "" };
    let mut a = ms.unsigned_abs();
    // 59.96 s with a decimal would be "60.0 s": it is a minute.
    if subsecond && (1000..60_000).contains(&a) && (a + 50) / 100 >= 600 {
        a = 60_000;
    }
    let body = if a < 1000 {
        format!("{a} ms")
    } else if a < 60_000 {
        if subsecond {
            let tenths = (a + 50) / 100;
            format!("{}.{} s", tenths / 10, tenths % 10)
        } else {
            format!("{} s", a / 1000)
        }
    } else if a < 3_600_000 {
        format!("{} m {:02} s", a / 60_000, a / 1000 % 60)
    } else if a < 86_400_000 {
        format!("{} h {:02} m", a / 3_600_000, a / 60_000 % 60)
    } else {
        format!("{} d {} h", a / 86_400_000, a / 3_600_000 % 24)
    };
    format!("{sign}{body}")
}

#[cfg(test)]
mod tests {
    use super::format_duration;

    #[test]
    fn under_a_second_in_ms() {
        assert_eq!(format_duration(12, true), "12 ms");
        assert_eq!(format_duration(0, true), "0 ms");
        assert_eq!(format_duration(999, false), "999 ms");
    }

    #[test]
    fn under_a_minute_in_seconds() {
        assert_eq!(format_duration(12_400, true), "12.4 s");
        assert_eq!(format_duration(2_384, true), "2.4 s");
        assert_eq!(format_duration(12_000, false), "12 s");
        assert_eq!(format_duration(12_900, false), "12 s");
        assert_eq!(format_duration(59_960, true), "1 m 00 s");
    }

    #[test]
    fn under_an_hour_in_minutes_and_seconds() {
        assert_eq!(format_duration(200_000, true), "3 m 20 s");
        assert_eq!(format_duration(300_000, false), "5 m 00 s");
        assert_eq!(format_duration(872_100, true), "14 m 32 s");
    }

    #[test]
    fn under_a_day_in_hours_and_minutes() {
        assert_eq!(format_duration(2 * 3_600_000 + 5 * 60_000 + 30_000, true), "2 h 05 m");
        assert_eq!(format_duration(3_600_000, false), "1 h 00 m");
    }

    #[test]
    fn a_day_or_more_in_days_and_hours() {
        assert_eq!(format_duration(28 * 3_600_000, true), "1 d 4 h");
        assert_eq!(format_duration(86_400_000, false), "1 d 0 h");
    }

    #[test]
    fn negative_gets_a_minus() {
        assert_eq!(format_duration(-300, true), "\u{2212}300 ms");
        assert_eq!(format_duration(-200_000, false), "\u{2212}3 m 20 s");
    }
}
