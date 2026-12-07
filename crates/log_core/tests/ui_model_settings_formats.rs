//! Log Formats and their editor on the settings view-model (task 3.8). Replaces
//! the parts of `log_format_app_test` of `log_gpui` that do not need the app
//! to read a file again or to filter (those are in the deferred list).

use log_core::column::{ColumnLayoutState, PinnableColumn};
use log_core::columns::ColumnSettings;
use log_core::density::TextScale;
use log_core::filter_index::FilterIndex;
use log_core::log_format::{BUILT_IN, FormatChoice, LogFormatStore, compile_template};
use log_core::model::{FieldKey, LogEntry};
use log_core::parser::text::{parse_events_with, parse_text_bytes};
use log_core::timeline;
use log_core::ui_model::settings::columns::ColumnsInput;
use log_core::ui_model::settings::format_editor::FormatEditorModel;
use log_core::ui_model::settings::formats::{FormatLibrary, applied_format_id, log_format_uses};
use log_core::workspace::ProjectColorAccent;
use log_core::workspace::log_space::{LogFile, LogSpace, LogSpaceKind};
use log_core::workspace::state::WorkspaceState;
use std::path::PathBuf;

const ACCESS: &str = r#"10.0.4.17 - - [20/Oct/2026:10:00:01 +0000] "GET /health HTTP/1.1" 200 2 "-" "kube-probe/1.29"
203.0.113.9 - alice [20/Oct/2026:10:00:03 +0000] "POST /api/orders HTTP/1.1" 201 512 "https://shop.example/cart" "Mozilla/5.0"
198.51.100.23 - - [20/Oct/2026:10:00:05 +0000] "GET /static/app.js HTTP/2.0" 304 0 "https://shop.example/" "Mozilla/5.0"
"#;
const APP: &str = "2026-10-20 10:00:02 [INFO] [api] order received\n2026-10-20 10:00:04 [WARN] [api] slow gateway\n";

fn field(name: &str) -> PinnableColumn {
    PinnableColumn::Field(FieldKey::new(name))
}

fn nginx_entries() -> Vec<LogEntry> {
    let compiled = compile_template(BUILT_IN[0].1).unwrap();
    parse_events_with(ACCESS, Some(&compiled)).iter().map(LogEntry::from_event).collect()
}

/// The Web Log Space: `access.log` (ids `a`) and `app.log` (`b`).
fn web() -> (WorkspaceState, String) {
    let mut ws = WorkspaceState::default();
    ws.create_project("Default", ProjectColorAccent::Blue);
    let mut space = LogSpace::new("web".into(), "Web".into(), LogSpaceKind::Static);
    space.files.push(LogFile::new("a".into(), "access.log".into()));
    space.files.push(LogFile::new("b".into(), "app.log".into()));
    ws.active_project_mut().unwrap().log_spaces.push(space);
    (ws, "web".into())
}

fn library() -> (FormatLibrary, String) {
    let mut store = LogFormatStore::default();
    let id = store.add("nginx", BUILT_IN[0].1, vec![]);
    (FormatLibrary::with_store(store, PathBuf::from("/nonexistent/formats.json")), id)
}

#[test]
fn the_nginx_template_gives_columns_and_interleaves_by_time() {
    let access = nginx_entries();
    let app = parse_text_bytes(APP.as_bytes()).unwrap();
    let files: Vec<&[LogEntry]> = vec![&access, &app];
    let merged = timeline::merge(&files);
    let rows = timeline::materialize(&[("access.log", "a", &access[..]), ("app.log", "b", &app[..])], &merged);
    let order: Vec<String> = (0..rows.len()).map(|i| rows[i].raw_line.chars().take(10).collect()).collect();
    assert_eq!(order, vec!["10.0.4.17 ", "2026-10-20", "203.0.113.", "2026-10-20", "198.51.100"]);

    let index = FilterIndex::build_merged(&rows, &timeline::union_field_names(&files), &merged.effective_ts);
    let view_fields: Vec<String> = compile_template(BUILT_IN[0].1).unwrap().column_fields().map(str::to_string).collect();
    let mut choices = ColumnSettings::default();
    let make = |choices: &ColumnSettings| {
        let i = ColumnsInput {
            index: &index,
            view_fields: &view_fields,
            choices,
            is_log_space: true,
            space_files: Some(2),
            log_name_on: false,
            has_command: false,
        };
        (i.groups(""), i.canvas_field_keys(), i.pane_columns())
    };
    let (groups, canvas, pane) = make(&choices);
    assert!(canvas.contains(&FieldKey::new("client")) && canvas.contains(&FieldKey::new("status")), "{canvas:?}");
    let names: Vec<&str> = groups.from_format.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(names, vec!["client", "user", "request", "status", "bytes", "referrer", "agent"]);

    choices.set_pane_shown("referrer", false);
    let (_, canvas, pane_after) = make(&choices);
    let mut layout = ColumnLayoutState::new();
    layout.set_pane_columns(pane_after, TextScale::default());
    layout.set_view_columns(Default::default(), canvas, TextScale::default());
    let pane_cols = layout.as_pane().columns();
    assert!(!pane_cols.contains(&field("referrer")));
    assert!(pane_cols.contains(&field("agent")), "Log Format fields are on in the Focus Pane by default");
    assert!(layout.columns().contains(&field("referrer")), "the Canvas is not changed");
    assert!(pane.fields.iter().any(|f| f.as_str() == "referrer"), "on before the switch");
}

#[test]
fn a_glob_applies_the_format_and_auto_detect_turns_it_off() {
    let (ws, space_id) = web();
    let project = ws.active_project();
    let space = project.unwrap().log_space(&space_id).unwrap().clone();
    let mut store = LogFormatStore::default();
    let id = store.add("nginx", BUILT_IN[0].1, vec!["access*.log".into()]);
    let mut lib = FormatLibrary::with_store(store, PathBuf::new());
    let wanted = lib.wanted_formats(project, &space);
    assert_eq!(wanted, vec![("a".to_string(), Some(id.clone())), ("b".to_string(), None)], "only the file the glob matches");

    let mut ws = ws;
    ws.active_project_mut().unwrap().format_choices.spaces.insert(space_id.clone(), FormatChoice::AutoDetect);
    let wanted = lib.wanted_formats(ws.active_project(), &space);
    assert_eq!(wanted[0].1, None, "Auto-detect turns the glob off");
    lib.finish_reading();
}

#[test]
fn a_files_own_format_wins_over_its_log_spaces() {
    let (mut ws, space_id) = web();
    let mut store = LogFormatStore::default();
    let nginx = store.add("nginx", BUILT_IN[0].1, vec![]);
    let other = store.add("app", "%{TIMESTAMP:timestamp} %{GREEDY:message}", vec![]);
    let choices = &mut ws.active_project_mut().unwrap().format_choices;
    choices.spaces.insert(space_id.clone(), FormatChoice::Format(other.clone()));
    choices.files.insert("a".into(), FormatChoice::Format(nginx.clone()));
    let project = ws.active_project().unwrap();
    assert_eq!(applied_format_id(&store, project, &space_id, Some("a")).as_deref(), Some(nginx.as_str()));
    assert_eq!(applied_format_id(&store, project, &space_id, Some("b")).as_deref(), Some(other.as_str()));
    assert_eq!(applied_format_id(&store, project, &space_id, None).as_deref(), Some(other.as_str()), "a Log Space: the one chosen for it");
}

#[test]
fn log_format_from_a_space_opens_the_format_chosen_for_it() {
    let (mut ws, space_id) = web();
    let (lib, id) = library();
    ws.active_project_mut().unwrap().format_choices.spaces.insert(space_id.clone(), FormatChoice::Format(id.clone()));
    let got = applied_format_id(&lib.store, ws.active_project().unwrap(), &space_id, None);
    assert_eq!(got.as_deref(), Some(id.as_str()));
}

#[test]
fn deleting_a_format_in_use_asks_and_goes_back_to_auto_detect() {
    let (mut ws, _) = web();
    let (mut lib, id) = library();
    ws.active_project_mut().unwrap().format_choices.files.insert("a".into(), FormatChoice::Format(id.clone()));
    let uses = log_format_uses(&ws.projects, &id);
    assert_eq!(uses.len(), 1);
    assert!(uses[0].place.contains("access.log"), "{:?}", uses[0]);
    // After the Confirm: the format and every choice of it are gone.
    lib.store.remove(&id);
    for p in &mut ws.projects {
        p.format_choices.forget(&id);
    }
    assert!(lib.store.formats.is_empty());
    assert!(log_format_uses(&ws.projects, &id).is_empty());
    assert_eq!(lib.wanted_formats(ws.active_project(), ws.active_project().unwrap().log_space("web").unwrap())[0].1, None);
}

#[test]
fn the_editor_keeps_the_last_preview_while_a_token_is_half_typed() {
    let access = nginx_entries();
    let app = parse_text_bytes(APP.as_bytes()).unwrap();
    let files: Vec<&[LogEntry]> = vec![&access, &app];
    let merged = timeline::merge(&files);
    let rows = timeline::materialize(&[("access.log", "a", &access[..]), ("app.log", "b", &app[..])], &merged);

    let mut editor = FormatEditorModel::new(None, None);
    editor.name_changed("nginx", &[]);
    editor.template_changed(BUILT_IN[0].1, &rows, 0);
    let p = editor.preview.as_ref().unwrap();
    assert!(editor.can_save());
    assert_eq!(p.lines.len(), 5);
    assert_eq!(p.matched(), 3, "{}", p.summary());
    assert!(p.first_unmatched.is_some());

    let typed = format!("{} %{{IP", BUILT_IN[0].1);
    let edit = editor.template_changed(&typed, &rows, 0);
    assert!(editor.stale && !editor.can_save());
    assert!(editor.template.visible_error().is_none(), "no error while typing");

    assert!(editor.settle_template(edit), "the error shows after a pause");
    let err = editor.template.visible_error().expect("shown");
    assert_eq!(&typed[err.span.clone()], "%{IP");
    assert!(err.message.contains("not closed"));
}

#[test]
fn with_no_format_applied_the_editor_opens_new_and_applies_to_the_file_only() {
    // The sample line is the template; the format is read by that file only.
    let mut editor = FormatEditorModel::new(None, None);
    editor.apply_to_file = Some("b".into());
    let app = parse_text_bytes(APP.as_bytes()).unwrap();
    let sample = "2026-10-20 10:00:02 [INFO] [api] order received";
    editor.name_changed("mine", &[]);
    editor.template_changed(sample, app.as_slice(), 0);
    assert_eq!(editor.id, None);
    assert_eq!(editor.preview.as_ref().unwrap().matched(), 1);
    let saved = editor.save("mine", sample, "").expect("usable");
    assert_eq!(saved.apply_to_file.as_deref(), Some("b"));
    assert_eq!(saved.apply_to_space, None, "not to the whole Log Space");
}

#[test]
fn a_new_format_made_from_a_file_applies_to_that_file_only_under_the_name_typed() {
    let mut editor = FormatEditorModel::new(None, None);
    editor.apply_to_file = Some("a".into());
    let access = nginx_entries();
    editor.name_changed("web access", &[]);
    editor.template_changed(BUILT_IN[0].1, access.as_slice(), 0);
    let saved = editor.save("web access", BUILT_IN[0].1, "").expect("usable");
    assert_eq!((saved.id, saved.name.as_str()), (None, "web access"));
    assert_eq!(saved.apply_to_file.as_deref(), Some("a"));
    assert_eq!(saved.apply_to_space, None);
}
