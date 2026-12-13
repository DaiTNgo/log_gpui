//! The time a line says, on the file's own clock. Only a Parent Line has one:
//! a Continuation Line, or a line without a time, has none of its own.

use crate::parser::text::LineParser;

/// The time written in `line`, as seconds on the file's clock.
pub(crate) fn line_timestamp(line: &str) -> Option<f64> {
    iso_line_time(line).or_else(|| parsed_line_time(line))
}

/// `line_timestamp` by the whole parser (Auto-detect), with its allocations.
fn parsed_line_time(line: &str) -> Option<f64> {
    let entry = LineParser::new().parse(0, line);
    entry.has_time.then_some(entry.timestamp)
}

/// The time of a line that starts with an ISO-like time (`2026-10-19
/// 10:02:03.123`, a zone or not) then a space and more: what Auto-detect
/// reads for it, read byte by byte with no allocation. `None` when not sure
/// (any other layout, an access log line, an odd fraction or space): the
/// parser then reads it.
fn iso_line_time(line: &str) -> Option<f64> {
    let b = line.trim().as_bytes();
    let (mut end, seconds) = crate::parser::time::iso_at_start(b)?;
    // A zone, as Auto-detect takes it: `Z` or `±HH[:]MM`.
    match b.get(end) {
        Some(b'Z') => end += 1,
        Some(b'+' | b'-') => {
            let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
            if digit(end + 1) && digit(end + 2) {
                let at = if b.get(end + 3) == Some(&b':') { end + 4 } else { end + 3 };
                if !(digit(at) && digit(at + 1)) {
                    return None;
                }
                end = at + 2;
            } else {
                return None;
            }
        }
        _ => {}
    }
    // Then a space and more (the line is trimmed, so there is more).
    if !matches!(b.get(end), Some(b' ' | b'\t')) {
        return None;
    }
    // An access log line takes its time from its brackets.
    if memchr::memmem::find(b, b"] \"").is_some() {
        return None;
    }
    Some(seconds)
}

/// The newest time among `lines`, which is the clock of the file at its end.
pub(crate) fn newest_timestamp<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<f64> {
    lines.into_iter().filter_map(line_timestamp).fold(None, |best, t| Some(best.map_or(t, |b: f64| b.max(t))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_lines_have_a_time_and_others_do_not() {
        assert!(line_timestamp("2026-10-19 10:00:00 INFO started").is_some());
        assert_eq!(line_timestamp("    at com.example.Main(Main.java:10)"), None);
        assert_eq!(line_timestamp(""), None);
    }

    #[test]
    fn the_quick_read_agrees_with_the_parser() {
        let lines = [
            "2026-10-19 10:00:00 INFO started",
            "2026-10-19T10:00:00.123456 WARN x",
            "2026-10-19 10:00:00,789 ERROR [main] c.a.Service - boom",
            "2026-09-05 12:34:56,789 - payments.api - WARNING - Message",
            "2026-10-19T10:00:00Z [api] hello",
            "2026-10-19T10:00:00.5+07:00 INFO zoned",
            "2026-10-19T10:00:00.5+0700 INFO zoned",
            "2026-10-19T10:00:00-0300 INFO zoned",
            "  2026-10-19 10:00:00 INFO indented",
            "2026/10/19 10:00:00 INFO slashes",
            "2026-10-19 10:00:00\tINFO tab",
        ];
        for line in lines {
            let quick = iso_line_time(line);
            assert!(quick.is_some(), "{line}");
            assert_eq!(quick, parsed_line_time(line), "{line}");
        }
        // Left to the parser.
        for line in [
            "2026-10-19 10:00:00",
            "2026-10-19 10:00:00   ",
            "2026-10-19 10:00:00xINFO",
            "2026-10-19T10:00:00+07 INFO",
            "2026-10-19 10:00:00.1234567891 INFO long fraction",
            "2026-02-31 10:00:00 INFO no such day",
            "[2026-10-19 10:00:00] INFO bracketed",
            "10.0.0.1 - bob [20/Oct/2026:10:00:01 +0000] \"GET / HTTP/1.1\" 200 1",
            "{\"time\":\"2026-10-19T10:00:00Z\",\"msg\":\"x\"}",
            "Sep  5 12:34:56 host app[1]: x",
            "2026-10-19 10:00:00 [GET] \"x\" 200",
        ] {
            assert_eq!(iso_line_time(line), None, "{line}");
            assert_eq!(line_timestamp(line), parsed_line_time(line), "{line}");
        }
    }

    #[test]
    fn newest_wins_even_when_the_last_line_has_no_time() {
        let lines = [
            "2026-10-19 10:00:00 INFO a",
            "2026-10-19 10:00:05 INFO b",
            "  continued",
        ];
        let newest = newest_timestamp(lines).unwrap();
        assert_eq!(Some(newest), line_timestamp(lines[1]));
        assert_eq!(newest_timestamp(["no time here"]), None);
    }
}
