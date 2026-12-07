//! Tabs and what they read (from the old GPUI `dormant_tab_test.rs`, and the
//! tab switching of `tab_keys_test.rs` without the keystrokes): `TestApp` on
//! the real `AppModel`.
//!
//! Not here: dropping the files of a Dormant Tab (and the live sources they
//! had) is done by `sync_live_sources`, which the GPUI shell runs until 3.7b
//! moves it; `dormant_tab_test.rs` stays in `log_gpui` for those cases
//! (`only_the_active_tab_reads_its_files`, `a_file_view_reads_its_own_file_only`,
//! `scratch_edits_are_saved_before_their_lines_go`). The tests here that cover
//! the same old file are removed from it only when 3.7b lands.

use log_core::ui_model::AppModel;
use log_core::ui_model::ports::{OpenViewPort as _, RawPort as _, SourcesPort as _};
use log_core::ui_model::testing::{TestApp, sample_lines};
use log_core::workspace::log_space::{ImportSource, LogSpaceKind};
use std::collections::BTreeSet;

type App = TestApp<AppModel>;

fn log_file(app: &App, name: &str, lines: usize) -> ImportSource {
    let path = app.dir.path().join(name);
    let text: String = (0..lines).map(|i| format!("2026-09-05 10:00:{:02} [INFO] [{name}] line {i}\n", i % 60)).collect();
    std::fs::write(&path, text).unwrap();
    ImportSource::Disk(path.to_string_lossy().into_owned())
}

fn new_space(app: &mut App, name: &str, files: &[ImportSource]) -> String {
    app.run(|m, cx| {
        m.create_log_space(name, LogSpaceKind::Live, files, cx);
    });
    active_space(app)
}

fn active_space(app: &App) -> String {
    let project = app.model.workspace.workspace_state.active_project().unwrap();
    project.working_set.active_tab().unwrap().target.space_id().unwrap().to_string()
}

fn file_ids(app: &App, space_id: &str) -> Vec<String> {
    let project = app.model.workspace.workspace_state.active_project().unwrap();
    project.log_space(space_id).unwrap().files.iter().map(|f| f.file_id.clone()).collect()
}

fn read_now(app: &App) -> BTreeSet<String> {
    app.model.workspace.parsed_files.keys().cloned().collect()
}

fn set(ids: &[String]) -> BTreeSet<String> {
    ids.iter().cloned().collect()
}

fn tab_of(app: &App, space_id: &str) -> usize {
    let project = app.model.workspace.workspace_state.active_project().unwrap();
    project.working_set.tabs().iter().position(|t| t.target.space_id() == Some(space_id)).unwrap()
}

fn active_tab(app: &App) -> Option<usize> {
    app.model.workspace.workspace_state.active_project().unwrap().working_set.active_tab_index()
}

#[test]
fn a_dormant_tab_stays_paused() {
    let mut app = App::open();
    app.no_warm_tabs();
    let (a, b) = (log_file(&app, "a.log", 5), log_file(&app, "b.log", 5));
    let first = new_space(&mut app, "First", &[a]);
    app.run(|m, cx| m.toggle_pause(cx));
    let _second = new_space(&mut app, "Second", &[b]);
    assert!(app.model.sources.live.paused_spaces.contains(&first));
    let at = tab_of(&app, &first);
    app.run(|m, cx| m.switch_to_tab(at, cx));
    assert!(app.model.sources.live.paused_spaces.contains(&first), "still paused when chosen again");
}

#[test]
fn returning_to_a_tab_keeps_where_it_was() {
    let mut app = App::open();
    app.no_warm_tabs();
    let (a, b) = (log_file(&app, "a.log", 300), log_file(&app, "b.log", 10));
    let first = new_space(&mut app, "First", &[a]);
    app.model.view.selected_row_pos = Some(200);
    let _second = new_space(&mut app, "Second", &[b]);
    let at = tab_of(&app, &first);
    app.run(|m, cx| m.switch_to_tab(at, cx));
    assert_eq!(app.model.view.selected_row_pos, Some(200));
}

#[test]
fn the_tab_strip_tells_dormant_tabs() {
    let mut app = App::open();
    app.no_warm_tabs();
    let (a, b) = (log_file(&app, "a.log", 5), log_file(&app, "b.log", 5));
    let first = new_space(&mut app, "First", &[a]);
    new_space(&mut app, "Second", &[b]);
    let (at, active) = (tab_of(&app, &first), tab_of(&app, &active_space(&app)));
    assert!(app.model.is_dormant_tab(at));
    assert!(!app.model.is_dormant_tab(active));
}

/// Choosing a Dormant Tab again fits its columns to the widest values
/// Indexing found, without reading every line again (task 7.4).
#[test]
fn a_dormant_tab_chosen_again_fits_its_columns_without_reading_its_lines() {
    let mut app = App::open();
    app.no_warm_tabs();
    let (a, b) = (log_file(&app, "a.log", 3000), log_file(&app, "b.log", 5));
    let first = new_space(&mut app, "First", &[a]);
    new_space(&mut app, "Second", &[b]);
    let at = tab_of(&app, &first);
    app.run(|m, cx| m.switch_to_tab(at, cx));
    let file = app
        .model
        .workspace
        .parsed_files
        .values()
        .next()
        .and_then(|p| p.indexed.clone())
        .expect("read through its Line Index");
    assert!(file.cached_entry(1500).is_none(), "the lines far from the top were not read");
    let every_line = log_core::column::FieldMaxChars::scan_entries(&app.model.rows_snapshot());
    let have = &app.model.settings.column_layout.max_chars;
    assert_eq!((have.level, have.module), (every_line.level, every_line.module));
}

#[test]
fn next_and_previous_tab_wrap_around_and_the_last_is_a_number() {
    let mut app = App::open();
    for name in ["one", "two", "three"] {
        let path = app.dir.path().join(format!("{name}.log"));
        std::fs::write(&path, sample_lines(3).join("\n")).unwrap();
        let source = ImportSource::Disk(path.to_string_lossy().into_owned());
        app.run(|m, cx| {
            m.create_log_space(name, LogSpaceKind::Static, &[source], cx);
        });
    }
    app.run(|m, cx| m.select_tab_number(1, cx));
    assert_eq!(active_tab(&app), Some(0));
    app.run(|m, cx| m.next_tab(cx));
    assert_eq!(active_tab(&app), Some(1));
    app.run(|m, cx| {
        m.prev_tab(cx);
        m.prev_tab(cx);
    });
    assert_eq!(active_tab(&app), Some(2), "wraps to the last tab");
    app.run(|m, cx| m.next_tab(cx));
    assert_eq!(active_tab(&app), Some(0), "wraps to the first tab");
    app.run(|m, cx| m.select_tab_number(9, cx));
    assert_eq!(active_tab(&app), Some(2), "the ninth is the last tab");
}

#[test]
fn leaving_the_raw_view_is_a_view_mode_switch_of_the_tab() {
    use log_core::workspace::working_set::ViewMode;
    let mut app = App::open_with_lines(&sample_lines(5));
    assert_eq!(app.model.view.view_mode, ViewMode::Parsed);
    app.run(|m, cx| m.toggle_view_mode(cx));
    assert_eq!(app.model.view.view_mode, ViewMode::Raw);
    app.run(|m, cx| m.toggle_view_mode(cx));
    assert_eq!(app.model.view.view_mode, ViewMode::Parsed);
    assert_eq!(app.model.workspace.view.len(), 5);
}
