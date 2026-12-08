//! Filter on the view-model (task 3.4). Replaces, in
//! `crates/log_gpui/tests`: `filter_scan_test` (the scan tests and the Line
//! Index test), `filter_pause_test` (all but the Focus Pane check),
//! `filter_message_card_test` (the model part), `filter_change_test` (the
//! Matches/paints part), `filter_while_indexing_test` (the two index tests).
//! The Focus Pane assertions of those files wait for the join step.

#![cfg(feature = "testing")]

mod ui_model_query_common;

use log_core::filter::{ColumnFilter, FilterPass, FilterState};
use log_core::filter_index::{FilterIndex, MergeFile};
use log_core::highlight::HighlightRule;
use log_core::index::BytesSource;
use log_core::index::file::IndexedFile;
use log_core::index::indexing::{IndexOptions, IndexedData, index_more};
use log_core::ui_model::query::FilterPanel;
use log_core::ui_model::testing::TestApp;
use std::sync::Arc;
use ui_model_query_common::{Rig, timeout_lines};

fn rig(lines: &[String], indexed: bool) -> TestApp<Rig> {
    let mut app = TestApp::<Rig>::open();
    let path = Rig::write_file(app.dir.path(), lines);
    app.run(|m, cx| m.load(&path, indexed, cx));
    app
}

fn every_row(m: &Rig) -> Vec<usize> {
    m.q.filter_state.evaluate(&m.q.filter_index.read(&m.view.rows), &m.view.bind(&m.parsed)).to_vec()
}

/// JSON lines whose `user` has more values than Filter keeps.
fn json_lines() -> Vec<String> {
    (0..2000).map(|i| format!(r#"{{"time":"2026-09-05T10:00:00Z","level":"info","msg":"hi","user":"u{i}"}}"#)).collect()
}

// ---- the Scan (filter_scan_test)

#[test]
fn a_custom_value_on_the_message_is_found_by_a_scan() {
    let mut app = rig(&timeout_lines(3000, true), true);
    app.model.q.filter_state.add_custom("message", "TIMEOUT");
    app.model.apply_filter_change(&mut app.cx);
    // Nothing was read on the model thread: the Scan reads the lines.
    assert!(app.model.q.filter_is_scanning());
    assert!(app.model.q.filter_pass.is_empty());
    assert!(app.model.q.filter_scanning.is_some());
    app.settle();
    assert!(!app.model.q.filter_is_scanning());
    assert_eq!(app.model.q.filter_scanning, None);
    let rows = every_row(&app.model);
    assert_eq!(app.model.q.filter_pass, rows);
    // Each timeout line, and the stack line under one.
    assert_eq!(rows.len(), 429 + 86);
}

#[test]
fn a_custom_value_on_a_column_with_too_many_values_is_found_by_a_scan() {
    let mut app = rig(&json_lines(), true);
    assert!(app.model.q.filter_index.read(&app.model.view.rows).column("user").is_some_and(|c| !c.is_filterable()));
    // A Filter saved before the column had too many values.
    app.model.q.filter_state.add_custom("user", "u12");
    app.model.apply_filter_change(&mut app.cx);
    assert!(app.model.q.filter_is_scanning());
    app.settle();
    let expected: Vec<usize> = (0..2000).filter(|i| format!("u{i}").contains("u12")).collect();
    assert_eq!(app.model.q.filter_pass, expected);
}

#[test]
fn a_new_filter_stops_the_scan_of_the_one_before() {
    let mut app = rig(&timeout_lines(3000, true), true);
    app.model.q.filter_state.add_custom("message", "timeout");
    app.model.apply_filter_change(&mut app.cx);
    app.model.q.filter_state.remove_custom("message", "timeout");
    app.model.q.filter_state.add_custom("message", "done 29");
    app.model.apply_filter_change(&mut app.cx);
    app.settle();
    let rows = every_row(&app.model);
    assert_eq!(app.model.q.filter_pass, rows, "only the rows of the new Filter");
    assert!(!rows.is_empty());
}

#[test]
fn a_value_filter_applies_at_once_without_a_scan() {
    let mut app = rig(&timeout_lines(3000, true), true);
    app.model.q.filter_state.toggle_value("module", "api");
    app.model.apply_filter_change(&mut app.cx);
    assert!(!app.model.q.filter_is_scanning());
    assert_eq!(app.model.q.filter_pass.len(), app.model.view.len());
}

#[test]
fn each_entry_at_gives_a_continuation_line_its_parent() {
    let text: String = timeout_lines(3000, true).iter().map(|l| format!("{l}\n")).collect();
    let file = IndexedFile::index_now(Arc::new(BytesSource::new(text.into_bytes())), Default::default()).unwrap();
    // A stack line, a line far from it, and the last line.
    let at = [1, 2, 900, file.len() - 1];
    let mut seen = Vec::new();
    file.each_entry_at(&at, |line, entry, parent| {
        seen.push((line, entry.raw_line.to_string(), parent.raw_line.to_string()));
    })
    .unwrap();
    let text_of = |n: usize| file.entry(n).unwrap().raw_line.to_string();
    assert_eq!(seen.len(), 4);
    assert_eq!(seen[0], (1, text_of(1), text_of(0)), "the stack line has its Parent Line");
    assert_eq!(seen[1], (2, text_of(2), text_of(2)));
    assert_eq!(seen[2].1, text_of(900));
    assert_eq!(seen[3].1, text_of(file.len() - 1));
}

// ---- Pause (filter_pause_test)

fn pause_lines() -> Vec<String> {
    vec![
        "2026-10-19 10:00:01 [INFO] [API] open".to_string(),
        "2026-10-19 10:00:02 [ERROR] [DB] request timeout".to_string(),
        "2026-10-19 10:00:03 [WARN] [API] slow".to_string(),
        "2026-10-19 10:00:04 [DEBUG] [DB] pool ok".to_string(),
    ]
}

#[test]
fn a_card_summary_names_its_values_and_counts_the_rest() {
    let f = ColumnFilter { column: "level".into(), values: vec!["error".into(), "warn".into()], ..Default::default() };
    assert_eq!(f.chip_text("Level", |v| v.to_uppercase()), "Level: ERROR, WARN");
    let f = ColumnFilter {
        column: "module".into(),
        values: vec!["db".into(), "api".into(), "auth".into()],
        custom: vec!["pay".into()],
        hide: true,
    };
    assert_eq!(f.chip_text("Module", |v| v.to_string()), "not Module: db, api +2");
    let f = ColumnFilter { column: "message".into(), custom: vec!["timeout".into()], ..Default::default() };
    assert_eq!(f.chip_text("Message", |v| v.to_string()), "Message: contains “timeout”");
}

#[test]
fn pausing_is_not_saved_and_a_change_applies_the_filter_again() {
    let mut f = FilterState::new();
    f.toggle_value("level", "ERROR");
    f.paused = true;
    assert!(!f.is_applied());
    let saved: FilterState = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert!(!saved.paused, "a reopened view has its Filter on");
    f.toggle_value("level", "WARN");
    assert!(!f.paused);
}

#[test]
fn a_filter_narrows_the_pass_whatever_the_sidebar_shows() {
    let mut app = rig(&pause_lines(), true);
    app.model.q.filter_state.toggle_value("level", "ERROR");
    app.model.apply_filter_change(&mut app.cx);
    app.settle();
    assert_eq!(app.model.q.filter_pass.len(), 1);
}

#[test]
fn a_paused_filter_shows_every_line_and_keeps_its_conditions() {
    let mut app = rig(&pause_lines(), true);
    let m = &mut app.model;
    m.q.filter_state.set_hide("level", true);
    m.q.filter_state.toggle_value("level", "DEBUG");
    m.apply_filter_change(&mut app.cx);
    app.settle();
    assert_eq!(app.model.q.filter_pass.len(), 3);
    app.model.q.filter_state.paused = !app.model.q.filter_state.paused;
    app.model.apply_filter_change(&mut app.cx);
    app.settle();
    assert_eq!(app.model.q.filter_pass.len(), 4, "DEBUG shows while paused");
    assert!(app.model.q.filter_state.is_value_ticked("level", "debug"));
    app.model.q.filter_state.paused = !app.model.q.filter_state.paused;
    app.model.apply_filter_change(&mut app.cx);
    app.settle();
    assert_eq!(app.model.q.filter_pass.len(), 3);
    // Changing a condition while paused applies the Filter again.
    app.model.q.filter_state.paused = true;
    app.model.q.filter_state.toggle_value("level", "WARN");
    assert!(!app.model.q.filter_state.paused);
    app.model.apply_filter_change(&mut app.cx);
    app.settle();
    assert_eq!(app.model.q.filter_pass.len(), 2);
}

// ---- Message card (filter_message_card_test)

#[test]
fn message_is_picked_from_add_filter_and_takes_a_custom_value() {
    let mut app = rig(&timeout_lines(300, false), true);
    let mut panel = FilterPanel::default();
    panel.toggle_picker();
    assert!(panel.picker_open);
    // Message is always available, whatever the index says.
    assert!(panel.pick_column("message", true));
    assert_eq!(panel.expanded.as_deref(), Some("message"));
    assert!(!panel.picker_open);
    assert!(app.model.q.filter_state.add_custom("message", "TIMEOUT"));
    app.model.apply_filter_change(&mut app.cx);
    app.settle();
    let rows = every_row(&app.model);
    assert_eq!(rows.len(), 43);
    assert_eq!(app.model.q.filter_pass, rows);
}

// ---- Filter panel (new: the state `FilterUi` keeps)

#[test]
fn the_panel_opens_one_column_at_a_time_and_a_column_not_available_is_not_picked() {
    let mut panel = FilterPanel::default();
    panel.toggle_column("level");
    assert_eq!(panel.expanded.as_deref(), Some("level"));
    panel.toggle_column("module");
    assert_eq!(panel.expanded.as_deref(), Some("module"));
    panel.toggle_column("module");
    assert_eq!(panel.expanded, None, "the open one closes");
    panel.toggle_picker();
    assert!(!panel.pick_column("thread", false));
    assert!(panel.picker_open && panel.expanded.is_none(), "nothing changed");
}

#[test]
fn the_value_search_resets_for_each_column() {
    let mut panel = FilterPanel::default();
    assert!(!panel.value_search_scope_changed(), "no column, no change");
    panel.toggle_column("level");
    assert!(panel.value_search_scope_changed());
    assert!(!panel.value_search_scope_changed());
    panel.column_cleared("level");
    assert!(panel.value_search_scope_changed(), "the column closed");
    panel.cleared();
    assert!(panel.take_inputs_dirty());
    assert!(!panel.take_inputs_dirty());
}

// ---- A Filter change keeps Matches and paints (filter_change_test)

fn change_lines() -> Vec<String> {
    let levels = ["INFO", "ERROR", "WARN", "INFO"];
    (0..40)
        .map(|i| format!("2026-10-19 10:{:02}:{:02} {} request {i} user={}", i / 60, i % 60, levels[i % 4], i % 7))
        .collect()
}

#[test]
fn matches_and_highlights_survive_a_filter_change() {
    let mut app = rig(&change_lines(), true);
    let color = log_core::palette::next_rule_color(0);
    app.model.rules.push(HighlightRule::new(1, "level", &["warn".to_string()], &[], color).unwrap());
    app.run(|m, cx| m.rules_changed(cx));
    app.run(|m, cx| m.trigger_search_query("user=3", cx));
    let matches = app.model.search.matched_rows.clone();
    let paints = app.model.q.highlight_paints.clone();
    let counts = app.model.q.rule_counts.clone();
    let total = app.model.search.total_matches();
    assert!(total > 0);

    app.model.q.filter_state.toggle_value("level", "error");
    app.run(|m, cx| m.apply_filter_change(cx));
    assert!(Arc::ptr_eq(&matches, &app.model.search.matched_rows), "Matches were not recomputed");
    assert!(Arc::ptr_eq(&paints, &app.model.q.highlight_paints), "paints were not recomputed");
    assert_eq!(counts, app.model.q.rule_counts);
    assert_eq!(app.model.search.total_matches(), total);
    assert_eq!(app.model.q.filter_pass.len(), 10);

    app.model.q.filter_state.clear();
    app.run(|m, cx| m.apply_filter_change(cx));
    assert!(Arc::ptr_eq(&matches, &app.model.search.matched_rows));
    assert_eq!(app.model.q.filter_pass.len(), 40);
}

#[test]
fn no_filter_keeps_no_list_of_rows() {
    let mut app = rig(&change_lines(), true);
    assert_eq!(app.model.q.filter_pass, FilterPass::All { rows: 40 });
    app.model.q.filter_state.toggle_value("level", "error");
    app.run(|m, cx| m.apply_filter_change(cx));
    assert!(matches!(app.model.q.filter_pass, FilterPass::Rows(_)));
    // Paused, every row passes again: no list either.
    app.model.q.filter_state.paused = true;
    app.run(|m, cx| m.apply_filter_change(cx));
    assert_eq!(app.model.q.filter_pass, FilterPass::All { rows: 40 });
    app.model.q.filter_state.paused = false;
    app.model.q.filter_state.clear();
    app.run(|m, cx| m.apply_filter_change(cx));
    assert_eq!(app.model.q.filter_pass, FilterPass::All { rows: 40 });
}

#[test]
fn a_view_with_no_painting_rule_keeps_no_byte_per_row() {
    let mut app = rig(&change_lines(), true);
    assert_eq!(app.model.q.highlight_paints.len(), 40);
    assert_eq!(app.model.q.highlight_paints.heap_bytes(), 0);
    let color = log_core::palette::next_rule_color(0);
    app.model.rules.push(HighlightRule::new(1, "level", &["warn".to_string()], &[], color).unwrap());
    app.run(|m, cx| m.rules_changed(cx));
    assert!(app.model.q.highlight_paints.heap_bytes() >= 40);
    assert_eq!(app.model.q.highlight_paints.iter().filter(|p| p.is_some()).count(), 10);
    app.model.rules[0].enabled = false;
    app.run(|m, cx| m.rules_changed(cx));
    assert_eq!(app.model.q.highlight_paints.heap_bytes(), 0, "the last rule turned off");
    assert!(app.model.q.highlight_paints.iter().all(|p| p.is_none()));
}

// ---- The values read so far (filter_while_indexing_test)

fn halves() -> (String, String) {
    let line = |i: usize, module: &str| format!("2026-09-05 10:00:{:02} [INFO] [{module}] line {i}\n", i % 60);
    let first: String = (0..100).map(|i| line(i, if i % 2 == 0 { "API" } else { "DB" })).collect();
    let second: String = (100..200).map(|i| line(i, if i % 4 == 0 { "SEARCH" } else { "API" })).collect();
    (first, second)
}

fn counts(index: &FilterIndex, key: &str) -> Vec<(String, usize)> {
    index.column(key).map_or(Vec::new(), |c| c.values.iter().map(|v| (v.display.clone(), v.count)).collect())
}

#[test]
fn the_values_so_far_grow_with_the_lines_read() {
    let (first, second) = halves();
    let options = IndexOptions::default();
    let mut data = IndexedData::default();
    index_more(&mut data, first.clone().into_bytes(), &options, false);
    let so_far = FilterIndex::values_so_far(&[MergeFile { index: &data.filter, source: None }]);
    assert_eq!(counts(&so_far, "module"), [("API".to_string(), 50), ("DB".to_string(), 50)]);

    index_more(&mut data, second.clone().into_bytes(), &options, false);
    let so_far = FilterIndex::values_so_far(&[MergeFile { index: &data.filter, source: None }]);
    assert_eq!(counts(&so_far, "module"), counts(&data.filter, "module"), "once read, the counts are the file's");
    assert_eq!(counts(&so_far, "module").last(), Some(&("SEARCH".to_string(), 25)));
    assert_eq!(so_far.coverage("module"), data.filter.coverage("module"));
}

#[test]
fn the_values_so_far_of_several_files_add_up() {
    let (first, second) = halves();
    let options = IndexOptions::default();
    let (mut a, mut b) = (IndexedData::default(), IndexedData::default());
    index_more(&mut a, first.into_bytes(), &options, false);
    index_more(&mut b, second.into_bytes(), &options, false);
    let files = [MergeFile { index: &a.filter, source: Some("a.log") }, MergeFile { index: &b.filter, source: Some("b.log") }];
    let so_far = FilterIndex::values_so_far(&files);
    assert_eq!(
        counts(&so_far, "module"),
        [("API".to_string(), 125), ("DB".to_string(), 50), ("SEARCH".to_string(), 25)],
        "values in file order, counts added",
    );
    assert_eq!(counts(&so_far, "source"), [("a.log".to_string(), 100), ("b.log".to_string(), 100)]);
}
