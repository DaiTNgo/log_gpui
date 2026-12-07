//! Taking the lines the Focus Pane lists out: their stored text, in view
//! order, Continuation Lines included. Moved from
//! `log_gpui/tests/focus_export_test.rs` (task 3.6).

use log_core::focus::FocusRow;
use log_core::model::LogEntry;
use log_core::parser::text::parse_entries;
use log_core::ui_model::focus::focus_pane_export;
use std::sync::Arc;

fn entries() -> Vec<LogEntry> {
    parse_entries(
        "2026-10-19 10:00:01 INFO request ok\n\
         2026-10-19 10:00:02 ERROR db timeout\n\
         \x20   at db.Pool.get(Pool.java:10)\n\
         2026-10-19 10:00:03 INFO cache miss\n\
         2026-10-19 10:00:04 ERROR db down",
    )
}

fn pane(rows: &[usize]) -> Vec<FocusRow> {
    rows.iter().map(|&ix| FocusRow::Entry(ix)).collect()
}

#[test]
fn the_export_is_the_listed_lines_with_their_continuation_lines() {
    let rows = entries();
    // The pane lists the two ERROR lines (what Search "error" finds).
    let (text, count) = focus_pane_export(&rows, &pane(&[1, 4]), &[], false);
    assert_eq!(
        text,
        "2026-10-19 10:00:02 ERROR db timeout\n    at db.Pool.get(Pool.java:10)\n2026-10-19 10:00:04 ERROR db down\n"
    );
    assert_eq!(count, 3);
}

#[test]
fn a_continuation_line_listed_with_its_parent_is_taken_once() {
    let rows = entries();
    let (text, count) = focus_pane_export(&rows, &pane(&[1, 2]), &[], false);
    assert_eq!(text, "2026-10-19 10:00:02 ERROR db timeout\n    at db.Pool.get(Pool.java:10)\n");
    assert_eq!(count, 2);
}

#[test]
fn an_empty_pane_exports_nothing() {
    let rows = entries();
    assert_eq!(focus_pane_export(&rows, &[], &[], false), (String::new(), 0));
}

#[test]
fn a_log_space_of_several_files_names_each_line_with_its_file() {
    let mut rows = entries();
    for e in &mut rows {
        e.source = Some(Arc::from("app.log"));
    }
    rows[4].source = Some(Arc::from("db.log"));
    let (text, count) = focus_pane_export(&rows, &pane(&[1, 4]), &[], true);
    assert_eq!(
        text,
        "app.log: 2026-10-19 10:00:02 ERROR db timeout\napp.log:     at db.Pool.get(Pool.java:10)\ndb.log: 2026-10-19 10:00:04 ERROR db down\n"
    );
    assert_eq!(count, 3);
    // Without the Source Column the names stay out.
    let (plain, _) = focus_pane_export(&rows, &pane(&[4]), &[], false);
    assert_eq!(plain, "2026-10-19 10:00:04 ERROR db down\n");
}
