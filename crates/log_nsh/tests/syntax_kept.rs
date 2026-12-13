//! Syntax Color kept with a row (`ParsedRow::message_syntax`, `line_syntax`):
//! the same colors as `file::spans_of` in a light and a dark theme, the
//! whole line tokenized once while the row is kept, and colored again from
//! the theme in use. Its own test binary: it changes the theme colors,
//! which are the process's.

use log_core::zed_theme::{Catalog, LOG_NSH_LIGHT};
use log_nsh::file::{LogFile, spans_of};
use std::ops::Range;

fn as_spans(line: &str) -> Vec<(Range<usize>, u32)> {
    spans_of(line).into_iter().map(|s| (s.start..s.end, s.color)).collect()
}

#[test]
fn a_row_is_tokenized_once_and_colored_by_the_theme_in_use() {
    let path = std::env::temp_dir().join(format!("log_nsh_syntax_kept_{}.log", std::process::id()));
    // A short line, and one of ~100 KB: the whole line is given to the
    // tokenizer (`log_core::syntax_color::tokenize`, which colors its first
    // 4 KB), the same as `spans_of`.
    let mut long = String::from("2026-12-08 10:00:01.000 WARN billing.gateway slow");
    let mut k = 0;
    while long.len() < 100_000 {
        long.push_str(&format!(" item{k}={} sku=\"A-{k}\" at=/api/v1/items/{k}", k * 31 % 997));
        k += 1;
    }
    let text = format!("2026-12-08 10:00:00.000 ERROR api.auth user=42 failed after 3 tries: \"bad token\" at /v1/login\n{long}\n");
    std::fs::write(&path, text).unwrap();
    let f = LogFile::open(&path).unwrap();
    let rows = f.parsed(0, 2);
    let _ = std::fs::remove_file(&path);
    assert_eq!(rows.len(), 2);
    let dark = Catalog::load(None).themes.into_iter().find(|t| t.dark).expect("a dark theme bundled").tokens;

    log_nsh::probe::use_theme(&LOG_NSH_LIGHT);
    log_nsh::probe::take();
    let light_colors: Vec<_> = rows.iter().map(|r| r.message_syntax()).collect();
    for r in &rows {
        assert_eq!(r.message_syntax(), as_spans(r.message()), "light, MESSAGE");
        assert_eq!(r.line_syntax(), as_spans(r.raw.as_str()), "light, the stored line");
    }
    // Each row's MESSAGE and line tokenized once, however often drawn.
    assert_eq!(log_nsh::probe::take().row_syntax, 4);

    // A dark theme: the kept rows colored again, nothing tokenized again.
    log_nsh::probe::use_theme(&dark);
    for r in &rows {
        assert_eq!(r.message_syntax(), as_spans(r.message()), "dark, MESSAGE");
        assert_eq!(r.line_syntax(), as_spans(r.raw.as_str()), "dark, the stored line");
    }
    assert_ne!(rows.iter().map(|r| r.message_syntax()).collect::<Vec<_>>(), light_colors, "dark colors differ");
    assert_eq!(log_nsh::probe::take().row_syntax, 0);
    log_nsh::probe::use_theme(&LOG_NSH_LIGHT);
    assert_eq!(rows.iter().map(|r| r.message_syntax()).collect::<Vec<_>>(), light_colors);
}
