//! Detected Fields in the app: turning one on and filtering by it. Finding and
//! counting pairs is `log_core/tests/ui_model_settings_columns.rs`.

mod common;

use common::Harness;
use gpui::TestAppContext;
use log_gpui::column::PinnableColumn;
use log_gpui::focus::FocusPaneNotice;
use log_gpui::model::FieldKey;

// ─── In the app ──────────────────────────────────────────────────────────────

fn lines() -> Vec<String> {
    (0..20)
        .map(|i| {
            let user = ["alice", "bob"][i % 2];
            format!(r#"2026-10-20 10:00:{i:02} INFO [api] charge ok user={user} amount={i}.50 note="order {i}""#)
        })
        .collect()
}

fn show(h: &mut Harness, key: &str, on: bool) {
    h.view.update(&mut h.cx, |a, cx| a.set_column_shown(key, on, cx));
    h.cx.run_until_parked();
}

fn user_col() -> PinnableColumn {
    PinnableColumn::Field(FieldKey::new("user"))
}

#[gpui::test]
fn turning_a_detected_field_on_makes_a_column_that_filters(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &lines());
    let detected = h.view.read_with(&h.cx, |a, _| a.column_groups("").detected);
    let user = detected.iter().find(|r| r.key == "user").expect("user is detected");
    assert!(!user.shown);
    assert_eq!(user.lines, 20);
    assert!(h.view.read_with(&h.cx, |a, _| a.index().column("user").is_none()), "off: not filterable");

    show(&mut h, "user", true);
    assert!(h.view.read_with(&h.cx, |a, _| a.pane_columns().unwrap().columns().contains(&user_col())));
    let note = h.view.read_with(&h.cx, |a, _| a.rows_snapshot()[0].span_text("note").map(str::to_string));
    assert_eq!(note, None, "only fields turned on are read");
    h.view.update(&mut h.cx, |a, cx| a.filter_toggle_value("user", "alice", cx));
    h.cx.run_until_parked();
    assert_eq!(h.view.read_with(&h.cx, |a, _| a.model.query.filter_pass.len()), 10);

    show(&mut h, "user", false);
    assert!(!h.view.read_with(&h.cx, |a, _| a.pane_columns().unwrap().columns().contains(&user_col())));
    assert!(h.view.read_with(&h.cx, |a, _| a.model.query.filter_state.column("user").is_some_and(|c| c.is_active())), "the condition stays");
    let notice = h.view.read_with(&h.cx, |a, _| a.focus_pane_notice()).unwrap();
    assert!(matches!(notice, FocusPaneNotice::UnreadColumn { can_turn_on: true, .. }), "{notice:?}");
    assert!(notice.title().contains("column turned off"));
    h.view.update(&mut h.cx, |a, cx| a.turn_column_back_on("user", cx));
    h.cx.run_until_parked();
    assert_eq!(h.view.read_with(&h.cx, |a, _| a.model.query.filter_pass.len()), 10);
}

