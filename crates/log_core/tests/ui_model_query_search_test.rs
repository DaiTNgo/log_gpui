//! Search on the view-model (task 3.4). Replaces, in `crates/log_gpui/tests`:
//! `search_scan_test` (both tests), `search_debounce_test` (all but the Live
//! test and the counter label), `search_history_test` (all but the Project
//! persistence). Time is the `TestApp` fake clock; the Scan runs inline and
//! `settle()` delivers its results, as the shell's inbox would.

#![cfg(feature = "testing")]

mod ui_model_query_common;

use log_core::ui_model::testing::{TestApp, live_lines, sample_lines};
use std::time::Duration;
use ui_model_query_common::{Rig, timeout_lines};

fn rig(lines: &[String]) -> TestApp<Rig> {
    let mut app = TestApp::<Rig>::open();
    let path = Rig::write_file(app.dir.path(), lines);
    app.run(|m, cx| m.load(&path, true, cx));
    app
}

fn matches(app: &TestApp<Rig>) -> Vec<usize> {
    app.model.search.matched_rows.to_vec()
}

/// Past the pause, and until the Scan it starts is done.
fn wait_for_scan(app: &mut TestApp<Rig>) {
    app.advance(Duration::from_millis(150));
    assert!(!app.model.q.search_scanning(), "the Scan ends");
}

fn type_text(app: &mut TestApp<Rig>, text: &str) {
    app.run(|m, cx| m.type_search_query(text, cx));
}

/// The Matches a search started at once (no pause) gives once its Scan is
/// done, for comparing.
fn matches_found_at_once(app: &mut TestApp<Rig>, text: &str) -> Vec<usize> {
    app.run(|m, cx| m.trigger_search_query(text, cx));
    wait_for_scan(app);
    matches(app)
}

// ---- search_scan_test

#[test]
fn enter_finds_the_matches_by_a_scan_and_goes_to_one() {
    let mut app = rig(&timeout_lines(3000, false));
    app.model.trigger_search_query("timeout", &mut app.cx);
    assert!(app.model.q.search_scanning(), "the lines are read off the model thread");
    app.settle();
    assert!(!app.model.q.search_scanning());
    assert_eq!(app.model.search.matched_rows.len(), 429);
    assert!(!app.model.jumped.is_empty(), "Enter goes to a Match");
}

#[test]
fn rows_built_again_find_the_matches_again_by_a_scan() {
    let mut app = rig(&timeout_lines(3000, false));
    app.run(|m, cx| m.trigger_search_query("timeout", cx));
    app.model.apply_filters_and_refresh(&mut app.cx);
    assert!(app.model.q.search_scanning(), "the Matches are found again off the model thread");
    app.settle();
    assert!(!app.model.q.search_scanning());
    assert_eq!(app.model.search.matched_rows.len(), 429);
}

// ---- search_debounce_test

fn alpha(n: usize) -> Vec<String> {
    live_lines("alpha", 0..n, 0)
}

#[test]
fn typing_quickly_scans_once_for_the_last_text() {
    let mut app = rig(&alpha(200));
    for text in ["u", "us", "use", "user=", "user=4"] {
        type_text(&mut app, text);
        app.advance(Duration::from_millis(30));
    }
    assert_eq!(app.model.scans, 0, "typing without a pause scans nothing");
    assert!(matches(&app).is_empty(), "the Matches wait for the pause");
    assert!(app.model.search.pending);
    wait_for_scan(&mut app);
    assert_eq!(app.model.scans, 1, "one scan, for the last text");
    let found = matches(&app);
    assert!(!found.is_empty());
    assert!(!app.model.search.pending);
    assert_eq!(found, matches_found_at_once(&mut app, "user=4"), "the same Matches as a search at once");
}

#[test]
fn a_newer_query_replaces_the_scan_of_the_one_before() {
    let mut app = rig(&alpha(200));
    type_text(&mut app, "user=4");
    wait_for_scan(&mut app);
    type_text(&mut app, "user=5");
    assert!(!app.model.q.search_scanning(), "nothing scans until the pause");
    assert!(app.model.search.pending);
    wait_for_scan(&mut app);
    assert_eq!(app.model.scans, 2);
    let found = matches(&app);
    assert_eq!(found, matches_found_at_once(&mut app, "user=5"), "only the newer query's Matches");
}

#[test]
fn a_full_refresh_finds_the_same_matches() {
    let mut app = rig(&alpha(200));
    type_text(&mut app, "user=4");
    app.run(|m, cx| m.apply_filters_and_refresh(cx));
    wait_for_scan(&mut app);
    let found = matches(&app);
    assert_eq!(found, matches_found_at_once(&mut app, "user=4"));
}

#[test]
fn half_typed_time_range_text_does_not_refilter() {
    let mut app = rig(&alpha(60));
    let before = app.model.filter_changes;
    for text in ["2026-10", "2026-10-19 10:", "2026-10-19T"] {
        app.run(|m, cx| m.on_time_inputs_typed(text, "", cx));
        wait_for_scan(&mut app);
    }
    assert_eq!(app.model.filter_changes, before, "text that does not read leaves the Filter alone");
    app.run(|m, cx| m.on_time_inputs_typed("2026-10-19 10:00:20", "", cx));
    assert_eq!(app.model.filter_changes, before, "it waits for the pause");
    wait_for_scan(&mut app);
    assert_eq!(app.model.filter_changes, before + 1);
    assert!(app.model.q.filter_pass.len() < 62);
    // The same bounds written another way do not filter again.
    app.run(|m, cx| m.on_time_inputs_typed("2026-10-19 10:00:20.000", "", cx));
    wait_for_scan(&mut app);
    assert_eq!(app.model.filter_changes, before + 1);
}

#[test]
fn a_search_that_does_not_parse_keeps_the_matches_of_the_one_before() {
    let mut app = rig(&alpha(200));
    type_text(&mut app, "user=4");
    wait_for_scan(&mut app);
    let found = matches(&app);
    assert!(!found.is_empty());
    // Half typed: a regex that does not close.
    type_text(&mut app, "user=(4");
    wait_for_scan(&mut app);
    assert_eq!(matches(&app), found);
    assert_eq!(app.model.scans, 1, "no scan for text that does not parse");
}

// ---- search_history_test

fn type_search(app: &mut TestApp<Rig>, text: &str) {
    type_text(app, text);
    app.advance(Duration::from_millis(150));
}

fn clear_search(app: &mut TestApp<Rig>) {
    app.run(|m, cx| m.pick_search_history("", cx));
    app.model.q.search_history_streak = false;
    app.settle();
}

#[test]
fn a_search_is_remembered_once_per_typing() {
    let mut app = rig(&sample_lines(20));
    type_search(&mut app, "line");
    type_search(&mut app, "line 1");
    assert_eq!(app.model.history.items, ["line 1"], "the pause in the middle is not kept");
    clear_search(&mut app);
    type_search(&mut app, "INFO");
    assert_eq!(app.model.history.items, ["INFO", "line 1"]);
}

#[test]
fn up_and_down_step_through_recent_searches() {
    let mut app = rig(&sample_lines(20));
    type_search(&mut app, "line 1");
    clear_search(&mut app);
    type_search(&mut app, "INFO");
    clear_search(&mut app);

    let key = |app: &mut TestApp<Rig>, older: bool| app.run(|m, cx| m.step_search_history(older, cx));
    assert!(key(&mut app, true));
    assert_eq!(app.model.search.query, "INFO");
    assert!(key(&mut app, true));
    assert_eq!(app.model.search.query, "line 1");
    key(&mut app, false);
    key(&mut app, false);
    assert_eq!(app.model.search.query, "", "back to what was typed");
    key(&mut app, true);
    assert!(app.run(|m, cx| m.leave_search_history(cx)));
    assert_eq!(app.model.search.query, "", "Escape restores what was typed");
}

#[test]
fn up_in_a_field_with_text_is_not_taken() {
    let mut app = rig(&sample_lines(20));
    type_search(&mut app, "line 1");
    clear_search(&mut app);
    type_search(&mut app, "INFO");
    assert!(!app.run(|m, cx| m.step_search_history(true, cx)), "the field is not empty and not stepping");
    assert_eq!(app.model.search.query, "INFO");
    assert!(!app.run(|m, cx| m.leave_search_history(cx)), "it was not stepping");
}
