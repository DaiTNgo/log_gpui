//! The Columns section and Field Columns in the real app: what still needs
//! Filter (3.4) or the cell painter. The rest is
//! `log_core/tests/ui_model_settings_columns.rs`.

mod common;

use common::Harness;
use gpui::TestAppContext;
use log_gpui::column::PinnableColumn;
use log_gpui::model::FieldKey;
use log_gpui::ui::cells::{TextCell, shows_placeholder};

fn json_lines() -> Vec<String> {
    let mut lines: Vec<String> = (0..99)
        .map(|i| {
            let level = if i % 10 == 0 { "error" } else { "info" };
            let module = if i % 2 == 0 { "DB" } else { "API" };
            format!(
                r#"{{"time":"2026-10-19T10:{:02}:{:02}Z","level":"{level}","module":"{module}","msg":"m{i}","user":"u{}","region":"r{}"}}"#,
                i / 60,
                i % 60,
                i % 3,
                i % 2
            )
        })
        .collect();
    lines.push(r#"{"time":"2026-10-19T10:01:40Z","level":"info","module":"DB","msg":"last","user":"svc-billing"}"#.into());
    lines.push("  at Pool.get(Pool.java:10)".into());
    lines
}

/// The switch of the Columns section: it shows or hides a column of the
/// Focus Pane.
fn show(h: &mut Harness, key: &str, shown: bool) {
    h.view.update(&mut h.cx, |app, cx| app.set_column_shown(key, shown, cx));
    h.cx.run_until_parked();
}

/// The columns the Focus Pane lays out in the Parsed View.
fn pane(h: &mut Harness) -> Vec<PinnableColumn> {
    h.view.read_with(&h.cx, |app, _| app.pane_columns().expect("Parsed View").columns())
}

fn visible(h: &mut Harness) -> usize {
    h.view.read_with(&h.cx, |app, _| app.model.query.filter_pass.len())
}

#[gpui::test]
fn a_hidden_column_still_filters(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &json_lines());
    show(&mut h, "level", false);
    assert!(!pane(&mut h).contains(&PinnableColumn::Level));
    h.view.update(&mut h.cx, |app, cx| app.filter_toggle_value("level", "error", cx));
    h.cx.run_until_parked();
    assert_eq!(visible(&mut h), 10);
}

#[gpui::test]
fn a_continuation_line_shows_the_placeholder_in_field_columns(cx: &mut TestAppContext) {
    let h = common::open_app_with_lines(cx, &json_lines());
    let placeholder = h.view.read_with(&h.cx, |app, _| {
        let rows = app.rows_snapshot();
        let last = rows.last().unwrap();
        last.is_continuation() && shows_placeholder(last, TextCell::Field(FieldKey::new("user")))
    });
    assert!(placeholder);
}

