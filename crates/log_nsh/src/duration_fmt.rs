//! A span of time as a short label: "12 ms", "12.4 s", "3 m 20 s",
//! "2 h 05 m", "1 d 4 h". Shared by the Time Gap mark and Δt. No nsh in here.

/// `ms` as a label. The absolute value is written; a negative span gets a
/// leading "−" (U+2212), and no "+" is added (the caller adds "+" or "Δt ").
/// Under a minute, `subsecond` writes one decimal ("12.4 s"), else whole
/// seconds ("12 s").
pub fn format_duration(ms: i64, subsecond: bool) -> String {
    let sign = if ms < 0 { "\u{2212}" } else { "" };
    let ms = ms.unsigned_abs();
    const S: u64 = 1_000;
    const M: u64 = 60 * S;
    const H: u64 = 60 * M;
    const D: u64 = 24 * H;
    let body = if ms < S {
        format!("{ms} ms")
    } else if ms < M {
        if subsecond { format!("{}.{} s", ms / S, ms % S / 100) } else { format!("{} s", ms / S) }
    } else if ms < H {
        format!("{} m {} s", ms / M, ms % M / S)
    } else if ms < D {
        format!("{} h {:02} m", ms / H, ms % H / M)
    } else {
        format!("{} d {} h", ms / D, ms % D / H)
    };
    format!("{sign}{body}")
}

#[cfg(test)]
mod tests {
    use super::format_duration;

    #[test]
    fn under_a_second_in_ms() {
        assert_eq!(format_duration(12, true), "12 ms");
        assert_eq!(format_duration(0, false), "0 ms");
        assert_eq!(format_duration(999, false), "999 ms");
    }

    #[test]
    fn under_a_minute_in_seconds() {
        assert_eq!(format_duration(12_400, true), "12.4 s");
        assert_eq!(format_duration(12_400, false), "12 s");
        assert_eq!(format_duration(20_000, false), "20 s");
        assert_eq!(format_duration(1_000, true), "1.0 s");
        // Tenths are cut, not rounded: never "60.0 s".
        assert_eq!(format_duration(59_960, true), "59.9 s");
    }

    #[test]
    fn under_an_hour_in_minutes_and_seconds() {
        assert_eq!(format_duration(200_000, true), "3 m 20 s");
        assert_eq!(format_duration(60_000, false), "1 m 0 s");
    }

    #[test]
    fn under_a_day_in_hours_and_minutes() {
        assert_eq!(format_duration(2 * 3_600_000 + 5 * 60_000, true), "2 h 05 m");
        assert_eq!(format_duration(3_600_000, false), "1 h 00 m");
    }

    #[test]
    fn a_day_or_more_in_days_and_hours() {
        assert_eq!(format_duration(28 * 3_600_000, true), "1 d 4 h");
    }

    #[test]
    fn negative_gets_a_minus_and_no_plus() {
        assert_eq!(format_duration(-12_400, true), "\u{2212}12.4 s");
        assert_eq!(format_duration(-200_000, false), "\u{2212}3 m 20 s");
    }
}
