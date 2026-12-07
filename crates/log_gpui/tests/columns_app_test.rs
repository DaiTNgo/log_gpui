//! The Columns section and Field Columns in the real app.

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

fn field(name: &str) -> PinnableColumn {
    PinnableColumn::Field(FieldKey::new(name))
}

fn columns(h: &mut Harness) -> Vec<PinnableColumn> {
    h.view.read_with(&h.cx, |app, _| app.model.settings.column_layout.columns())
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
fn turning_a_json_field_on_shows_its_column_in_the_focus_pane(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &json_lines());
    assert!(columns(&mut h).contains(&field("region")), "the Canvas shows every Detected Field");
    let detected = h.view.read_with(&h.cx, |app, _| app.column_groups("").detected);
    let region = detected.iter().find(|r| r.key == "region").expect("region is detected");
    assert!(!region.shown);
    assert_eq!(region.lines, 99);

    assert!(!pane(&mut h).contains(&field("region")), "Detected Fields start off in the Focus Pane");
    show(&mut h, "region", true);
    assert_eq!(pane(&mut h).last(), Some(&field("region")));
    assert!(columns(&mut h).contains(&field("region")), "the Canvas is not changed");
    show(&mut h, "region", false);
    assert!(!pane(&mut h).contains(&field("region")));
    assert!(columns(&mut h).contains(&field("region")), "hiding in the Focus Pane never changes the Canvas");
    h.cx.simulate_resize(gpui::size(gpui::px(1400.0), gpui::px(900.0)));
    h.cx.run_until_parked();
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
fn field_columns_pin_in_view_order_and_auto_fit(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &json_lines());
    h.view.update(&mut h.cx, |app, cx| {
        app.toggle_pin_column(field("user"), cx);
        app.toggle_pin_column(PinnableColumn::Level, cx);
    });
    let pinned = h.view.read_with(&h.cx, |app, _| app.model.settings.column_layout.pinned_columns().to_vec());
    assert_eq!(pinned, vec![PinnableColumn::Level, field("user")]);

    h.view.update(&mut h.cx, |app, cx| {
        app.model.settings.column_layout.set_width(field("user"), 300.0);
        app.auto_fit_column(field("user"), cx);
    });
    let (width, density) = h.view.read_with(&h.cx, |app, _| (app.model.settings.column_layout.width(field("user")), app.model.settings.density));
    let fitted = log_gpui::column::compute_column_width(field("user"), "svc-billing".len(), density.font_size(), 48.0);
    assert_eq!(width, fitted);
}

#[gpui::test]
fn coverage_shows_99_percent(cx: &mut TestAppContext) {
    let h = common::open_app_with_lines(cx, &json_lines());
    let (covered, total) = h.view.read_with(&h.cx, |app, _| app.index().coverage("region"));
    assert_eq!((covered, total), (99, 100));
    assert_eq!(log_gpui::columns::coverage_label(covered, total).as_deref(), Some("99%"));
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

#[gpui::test]
fn source_is_an_ordinary_column_of_the_focus_pane(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &json_lines());
    show(&mut h, "source", true);
    assert!(pane(&mut h).contains(&PinnableColumn::Source));
    assert!(!h.view.read_with(&h.cx, |app, _| app.model.settings.column_layout.source_visible), "the Canvas is not changed");
    let row = h.view.read_with(&h.cx, |app, _| app.column_groups("").built_in.into_iter().find(|r| r.key == "source"));
    assert!(row.expect("Source has a switch").shown);
    show(&mut h, "source", false);
    assert!(!pane(&mut h).contains(&PinnableColumn::Source));
}

#[gpui::test]
fn column_settings_survive_a_save(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &json_lines());
    show(&mut h, "user", true);
    show(&mut h, "level", false);
    let manifest = h.view.read_with(&h.cx, |app, _| {
        log_gpui::workspace::session::SessionManifest::from_workspace(&app.model.workspace.workspace_state)
    });
    let back = log_gpui::workspace::session::SessionManifest::from_json(&manifest.to_json().unwrap()).unwrap();
    let ws = back.into_workspace();
    let columns = &ws.projects[0].columns;
    assert_eq!(columns.pane_choice("user"), Some(true));
    assert_eq!(columns.pane_choice("level"), Some(false));
}

#[gpui::test]
fn the_focus_pane_has_its_own_columns(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &json_lines());
    show(&mut h, "user", true);
    show(&mut h, "level", false);
    h.view.update(&mut h.cx, |app, cx| app.toggle_pin_column(PinnableColumn::Timestamp, cx));
    let pane = h.view.read_with(&h.cx, |app, _| app.pane_columns()).expect("Parsed View");
    assert!(pane.columns().contains(&field("user")) && !pane.columns().contains(&PinnableColumn::Level));
    assert!(columns(&mut h).contains(&PinnableColumn::Level), "the Canvas keeps LEVEL");
    assert!(pane.pinned_columns().is_empty(), "the pane scrolls as one");
    h.view.update(&mut h.cx, |app, _| app.model.view.view_mode = log_gpui::workspace::working_set::ViewMode::Raw);
    assert!(h.view.read_with(&h.cx, |app, _| app.pane_columns()).is_none(), "the Raw View lists raw lines");
}

#[gpui::test]
fn the_canvas_shows_every_detected_field_without_any_choice(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &json_lines());
    let cols = columns(&mut h);
    assert!(cols.contains(&field("user")) && cols.contains(&field("region")), "{cols:?}");
    assert!(cols.contains(&PinnableColumn::Timestamp) && cols.contains(&PinnableColumn::Level) && cols.contains(&PinnableColumn::Module));
    assert!(!cols.contains(&PinnableColumn::Source) && !cols.contains(&PinnableColumn::Stream), "one file has no Source or Stream");
}

#[gpui::test]
fn hiding_fixed_columns_in_the_focus_pane_leaves_the_canvas_alone(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &json_lines());
    for key in ["timestamp", "level", "module"] {
        show(&mut h, key, false);
    }
    let pane = pane(&mut h);
    assert!(!pane.contains(&PinnableColumn::Level));
    let cols = columns(&mut h);
    assert!(cols.contains(&PinnableColumn::Timestamp) && cols.contains(&PinnableColumn::Level) && cols.contains(&PinnableColumn::Module));
}

#[gpui::test]
fn a_file_with_many_json_keys_gets_a_column_for_each(cx: &mut TestAppContext) {
    let lines: Vec<String> = (0..5)
        .map(|i| {
            let keys: String = (0..30).map(|k| format!(r#","key{k}":"v{i}""#)).collect();
            format!(r#"{{"time":"2026-10-19T10:00:0{i}Z","level":"info","msg":"m"{keys}}}"#)
        })
        .collect();
    let mut h = common::open_app_with_lines(cx, &lines);
    let cols = columns(&mut h);
    for k in 0..30 {
        assert!(cols.contains(&field(&format!("key{k}"))), "key{k} is a column");
    }
}

#[gpui::test]
fn the_focus_pane_orders_fields_by_source_whatever_order_they_were_turned_on(cx: &mut TestAppContext) {
    let mut h = common::open_app_with_lines(cx, &json_lines());
    let canvas: Vec<PinnableColumn> = columns(&mut h).into_iter().filter(|c| matches!(c, PinnableColumn::Field(_))).collect();
    let (a, b) = (canvas.iter().position(|c| *c == field("user")).unwrap(), canvas.iter().position(|c| *c == field("region")).unwrap());
    let (first, second) = if a < b { ("user", "region") } else { ("region", "user") };
    show(&mut h, second, true);
    show(&mut h, first, true);
    let fields: Vec<PinnableColumn> = pane(&mut h).into_iter().filter(|c| matches!(c, PinnableColumn::Field(_))).collect();
    assert_eq!(fields, vec![field(first), field(second)], "Detected Fields keep the order they were found in");
}

#[gpui::test]
fn an_old_session_with_column_labels_opens_and_shows_original_names(cx: &mut TestAppContext) {
    let h = common::open_app_with_lines(cx, &json_lines());
    let manifest = h.view.read_with(&h.cx, |app, _| {
        log_gpui::workspace::session::SessionManifest::from_workspace(&app.model.workspace.workspace_state)
    });
    let mut value: serde_json::Value = serde_json::from_str(&manifest.to_json().unwrap()).unwrap();
    value["projects"][0]["columns"] = serde_json::json!({"labels": {"module": "Service"}, "fields": ["user"]});
    let json = value.to_string();
    assert!(json.contains("Service"), "the old shape is in the file");
    let ws = log_gpui::workspace::session::SessionManifest::from_json(&json).unwrap().into_workspace();
    assert_eq!(ws.projects[0].columns, Default::default());
    assert_eq!(h.view.read_with(&h.cx, |app, _| app.model.settings.column_layout.header_text(PinnableColumn::Module).to_string()), "MODULE");
}
