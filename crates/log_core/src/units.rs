//! Byte sizes as the app shows them.

/// `512 B`, `1.5 KB`, `48 MB`: every byte size the app shows reads this way.
///
/// Base 1024. Below 10 one decimal, from 10 up none; the value is rounded
/// first, so `10239` reads `10 KB`, not `10.0 KB`, and a value that rounds up
/// to 1024 moves to the next unit. TB is the largest unit.
pub fn format_bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut v = n as f64 / 1024.0;
    let mut u = 0;
    while v.round() >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if (v * 10.0).round() < 100.0 { format!("{v:.1} {}", UNITS[u]) } else { format!("{v:.0} {}", UNITS[u]) }
}

#[cfg(test)]
mod tests {
    use super::format_bytes;

    #[test]
    fn bytes_below_one_kb() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
    }

    #[test]
    fn one_decimal_below_ten() {
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(10_137), "9.9 KB");
        assert_eq!(format_bytes(1_153_434), "1.1 MB");
    }

    #[test]
    fn none_from_ten_up() {
        assert_eq!(format_bytes(10_240), "10 KB");
        // 9.999 KB rounds to 10, so it takes the form of 10.
        assert_eq!(format_bytes(10_239), "10 KB");
        assert_eq!(format_bytes(48 * 1024 * 1024), "48 MB");
        assert_eq!(format_bytes(48_200_000), "46 MB");
        assert_eq!(format_bytes(290 * 1024 * 1024), "290 MB");
    }

    #[test]
    fn rounding_up_to_1024_moves_to_the_next_unit() {
        assert_eq!(format_bytes(1024 * 1024 - 1), "1.0 MB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(1023 * 1024), "1023 KB");
    }

    #[test]
    fn tb_is_the_cap() {
        assert_eq!(format_bytes(1 << 40), "1.0 TB");
        assert_eq!(format_bytes(5000 << 40), "5000 TB");
        assert_eq!(format_bytes(u64::MAX), "16777216 TB");
    }
}
