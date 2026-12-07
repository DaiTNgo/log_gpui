//! The Columns section, Field Columns, the Detected Fields hint and the text
//! size, on the settings view-model (task 3.8). Replaces the pure parts of
//! `columns_app_test`, `detected_field_test`, `detected_fields_hint_test`,
//! `log_name_column_test` and `text_zoom_test` of `log_gpui`, which went
//! through a window to reach the same state.

use log_core::column::{ColumnLayoutState, PinnableColumn, compute_column_width};
use log_core::columns::{ColumnSettings, coverage_label};
use log_core::density::{Density, TextScale};
use log_core::extract::scan_kv;
use log_core::filter_index::FilterIndex;
use log_core::model::{FieldKey, LogEntry};
use log_core::parser::text::{parse_text_bytes, parse_text_bytes_with_config};
use log_core::ui_model::settings::columns::{ColumnsInput, DetectedHint, sync_log_name_column};
use log_core::ui_model::settings::line_config::{LineCache, UnreadReason, unread_column};
use log_core::workspace::session::SessionManifest;
use log_core::workspace::state::WorkspaceState;
use log_core::workspace::ProjectColorAccent;

/// A workspace with its one Project, as the app opens.
fn workspace() -> WorkspaceState {
    let mut ws = WorkspaceState::default();
    ws.create_project("Default", ProjectColorAccent::Blue);
    ws
}

/// What the open view looks like to the columns: the lines, their index, the
/// Project's choices and the layout the choices lead to.
struct View {
    entries: Vec<LogEntry>,
    index: FilterIndex,
    choices: ColumnSettings,
    layout: ColumnLayoutState,
    view_fields: Vec<String>,
    is_log_space: bool,
    space_files: Option<usize>,
    log_name_on: bool,
}

impl View {
    fn new(lines: &[String]) -> Self {
        let entries = parse_text_bytes(lines.join("\n").as_bytes()).unwrap();
        let index = FilterIndex::build(entries.as_slice());
        let mut view = Self {
            entries,
            index,
            choices: ColumnSettings::default(),
            layout: ColumnLayoutState::new(),
            view_fields: Vec::new(),
            is_log_space: true,
            space_files: Some(1),
            log_name_on: false,
        };
        view.sync();
        view
    }

    fn input(&self) -> ColumnsInput<'_> {
        ColumnsInput {
            index: &self.index,
            view_fields: &self.view_fields,
            choices: &self.choices,
            is_log_space: self.is_log_space,
            space_files: self.space_files,
            log_name_on: self.log_name_on,
            has_command: false,
        }
    }

    /// What `SettingsPort::sync_view_columns` does to the layout.
    fn sync(&mut self) {
        let scale = TextScale::default();
        let (canvas, pane) = (self.input().canvas_field_keys(), self.input().pane_columns());
        self.layout.set_view_columns(Default::default(), canvas, scale);
        self.layout.set_pane_columns(pane, scale);
    }

    /// The switch of the Columns section.
    fn show(&mut self, key: &str, shown: bool) {
        self.choices.set_pane_shown(key, shown);
        self.sync();
    }

    fn canvas(&self) -> Vec<PinnableColumn> {
        self.layout.columns()
    }

    fn pane(&self) -> Vec<PinnableColumn> {
        self.layout.as_pane().columns()
    }
}

fn field(name: &str) -> PinnableColumn {
    PinnableColumn::Field(FieldKey::new(name))
}

// ─── columns_app_test ────────────────────────────────────────────────────────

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

#[test]
fn turning_a_json_field_on_shows_its_column_in_the_focus_pane() {
    let mut v = View::new(&json_lines());
    assert!(v.canvas().contains(&field("region")), "the Canvas shows every Detected Field");
    let detected = v.input().groups("").detected;
    let region = detected.iter().find(|r| r.key == "region").expect("region is detected");
    assert!(!region.shown);
    assert_eq!(region.lines, 99);

    assert!(!v.pane().contains(&field("region")), "Detected Fields start off in the Focus Pane");
    v.show("region", true);
    assert_eq!(v.pane().last(), Some(&field("region")));
    assert!(v.canvas().contains(&field("region")), "the Canvas is not changed");
    v.show("region", false);
    assert!(!v.pane().contains(&field("region")));
    assert!(v.canvas().contains(&field("region")), "hiding in the Focus Pane never changes the Canvas");
}

#[test]
fn a_hidden_column_leaves_the_pane_but_keeps_its_index_column() {
    // The Filter condition itself is 3.4's (`filter_toggle_value`); here: the
    // column the condition is on is still there to filter by.
    let mut v = View::new(&json_lines());
    v.show("level", false);
    assert!(!v.pane().contains(&PinnableColumn::Level));
    assert!(v.index.column("level").is_some(), "hiding a column never drops its values");
}

#[test]
fn field_columns_pin_in_view_order_and_auto_fit() {
    let mut v = View::new(&json_lines());
    v.layout.toggle_pin(field("user"));
    v.layout.toggle_pin(PinnableColumn::Level);
    assert_eq!(v.layout.pinned_columns().to_vec(), vec![PinnableColumn::Level, field("user")]);

    v.layout.set_width(field("user"), 300.0);
    v.layout.auto_fit(field("user"), TextScale::default());
    let fitted = compute_column_width(field("user"), "svc-billing".len(), Density::Compact.font_size(), 48.0);
    assert_eq!(v.layout.width(field("user")), fitted);
}

#[test]
fn coverage_shows_99_percent() {
    let v = View::new(&json_lines());
    let (covered, total) = v.index.coverage("region");
    assert_eq!((covered, total), (99, 100));
    assert_eq!(coverage_label(covered, total).as_deref(), Some("99%"));
}

#[test]
fn source_is_an_ordinary_column_of_the_focus_pane() {
    let mut v = View::new(&json_lines());
    v.show("source", true);
    assert!(v.pane().contains(&PinnableColumn::Source));
    assert!(!v.layout.source_visible, "the Canvas is not changed");
    let row = v.input().groups("").built_in.into_iter().find(|r| r.key == "source");
    assert!(row.expect("Source has a switch").shown);
    v.show("source", false);
    assert!(!v.pane().contains(&PinnableColumn::Source));
}

#[test]
fn column_settings_survive_a_save() {
    let mut ws = workspace();
    ws.active_project_mut().unwrap().columns.set_pane_shown("user", true);
    ws.active_project_mut().unwrap().columns.set_pane_shown("level", false);
    let manifest = SessionManifest::from_workspace(&ws);
    let back = SessionManifest::from_json(&manifest.to_json().unwrap()).unwrap().into_workspace();
    let columns = &back.projects[0].columns;
    assert_eq!(columns.pane_choice("user"), Some(true));
    assert_eq!(columns.pane_choice("level"), Some(false));
}

#[test]
fn the_focus_pane_has_its_own_columns() {
    let mut v = View::new(&json_lines());
    v.show("user", true);
    v.show("level", false);
    v.layout.toggle_pin(PinnableColumn::Timestamp);
    let pane = v.layout.as_pane();
    assert!(pane.columns().contains(&field("user")) && !pane.columns().contains(&PinnableColumn::Level));
    assert!(v.canvas().contains(&PinnableColumn::Level), "the Canvas keeps LEVEL");
    assert!(pane.pinned_columns().is_empty(), "the pane scrolls as one");
}

#[test]
fn the_canvas_shows_every_detected_field_without_any_choice() {
    let v = View::new(&json_lines());
    let cols = v.canvas();
    assert!(cols.contains(&field("user")) && cols.contains(&field("region")), "{cols:?}");
    assert!(cols.contains(&PinnableColumn::Timestamp) && cols.contains(&PinnableColumn::Level) && cols.contains(&PinnableColumn::Module));
    assert!(!cols.contains(&PinnableColumn::Source) && !cols.contains(&PinnableColumn::Stream), "one file has no Source or Stream");
}

#[test]
fn hiding_fixed_columns_in_the_focus_pane_leaves_the_canvas_alone() {
    let mut v = View::new(&json_lines());
    for key in ["timestamp", "level", "module"] {
        v.show(key, false);
    }
    assert!(!v.pane().contains(&PinnableColumn::Level));
    let cols = v.canvas();
    assert!(cols.contains(&PinnableColumn::Timestamp) && cols.contains(&PinnableColumn::Level) && cols.contains(&PinnableColumn::Module));
}

#[test]
fn a_file_with_many_json_keys_gets_a_column_for_each() {
    let lines: Vec<String> = (0..5)
        .map(|i| {
            let keys: String = (0..30).map(|k| format!(r#","key{k}":"v{i}""#)).collect();
            format!(r#"{{"time":"2026-10-19T10:00:0{i}Z","level":"info","msg":"m"{keys}}}"#)
        })
        .collect();
    let v = View::new(&lines);
    let cols = v.canvas();
    for k in 0..30 {
        assert!(cols.contains(&field(&format!("key{k}"))), "key{k} is a column");
    }
}

#[test]
fn the_focus_pane_orders_fields_by_source_whatever_order_they_were_turned_on() {
    let mut v = View::new(&json_lines());
    let canvas: Vec<PinnableColumn> = v.canvas().into_iter().filter(|c| matches!(c, PinnableColumn::Field(_))).collect();
    let (a, b) = (canvas.iter().position(|c| *c == field("user")).unwrap(), canvas.iter().position(|c| *c == field("region")).unwrap());
    let (first, second) = if a < b { ("user", "region") } else { ("region", "user") };
    v.show(second, true);
    v.show(first, true);
    let fields: Vec<PinnableColumn> = v.pane().into_iter().filter(|c| matches!(c, PinnableColumn::Field(_))).collect();
    assert_eq!(fields, vec![field(first), field(second)], "Detected Fields keep the order they were found in");
}

#[test]
fn an_old_session_with_column_labels_opens_and_shows_original_names() {
    let manifest = SessionManifest::from_workspace(&workspace());
    let mut value: serde_json::Value = serde_json::from_str(&manifest.to_json().unwrap()).unwrap();
    value["projects"][0]["columns"] = serde_json::json!({"labels": {"module": "Service"}, "fields": ["user"]});
    let json = value.to_string();
    assert!(json.contains("Service"), "the old shape is in the file");
    let ws = SessionManifest::from_json(&json).unwrap().into_workspace();
    assert_eq!(ws.projects[0].columns, Default::default());
    assert_eq!(ColumnLayoutState::new().header_text(PinnableColumn::Module), "MODULE");
}

// ─── detected_field_test ─────────────────────────────────────────────────────

fn pairs(text: &str) -> Vec<(&str, &str)> {
    scan_kv(text).into_iter().map(|(k, v)| (&text[k], &text[v])).collect()
}

#[test]
fn finds_logfmt_pairs_with_quoted_values_as_written() {
    assert_eq!(
        pairs(r#"charge ok user=alice amount=12.50 note="first order""#),
        vec![("user", "alice"), ("amount", "12.50"), ("note", r#""first order""#)]
    );
}

#[test]
fn a_comparison_is_not_a_pair() {
    assert!(pairs("a == b").is_empty());
    assert!(pairs("x==y").is_empty());
    assert!(pairs("a= b").is_empty(), "no value");
    assert!(pairs("1+x=2").is_empty(), "a key starts after a space or separator");
}

#[test]
fn the_first_of_a_repeated_key_is_used() {
    assert_eq!(pairs("retry id=1 id=2"), vec![("id", "1")]);
}

#[test]
fn an_escaped_quote_stays_in_the_string() {
    assert_eq!(pairs(r#"msg="say \"hi\" now" next=1"#), vec![("msg", r#""say \"hi\" now""#), ("next", "1")]);
}

#[test]
fn keys_may_hold_dots_and_dashes() {
    assert_eq!(pairs("http.status=200 req-id=7f,x=1"), vec![("http.status", "200"), ("req-id", "7f,x=1")]);
}

fn rows(text: &str) -> Vec<LogEntry> {
    parse_text_bytes(text.as_bytes()).unwrap()
}

#[test]
fn counts_lines_per_key_without_reading_the_field() {
    let es = rows("2026-10-20 10:00:01 INFO a user=alice\n  at x user=nobody\n2026-10-20 10:00:02 INFO b user=bob tenant=acme\n");
    let index = FilterIndex::build(es.as_slice());
    assert_eq!(index.kv_counts().get(&FieldKey::new("user")), Some(&2), "continuation lines do not count");
    assert_eq!(index.kv_counts().get(&FieldKey::new("tenant")), Some(&1));
    assert!(index.column("user").is_none(), "not a Filter column until turned on");
}

#[test]
fn counts_follow_lines_coming_and_leaving() {
    let es = rows("2026-10-20 10:00:01 INFO a user=alice\n2026-10-20 10:00:02 INFO b tenant=acme\n");
    let mut index = FilterIndex::build(&es[..1]);
    index.append(&es[1..]);
    assert_eq!(index.kv_counts().get(&FieldKey::new("tenant")), Some(&1), "a new key comes with its line");
    index.truncate(&es[1..], &es[..1]);
    assert!(!index.kv_counts().contains_key(&FieldKey::new("user")), "a key without lines goes");
}

fn kv_lines() -> Vec<String> {
    (0..20)
        .map(|i| {
            let user = ["alice", "bob"][i % 2];
            format!(r#"2026-10-20 10:00:{i:02} INFO [api] charge ok user={user} amount={i}.50 note="order {i}""#)
        })
        .collect()
}

#[test]
fn turning_a_detected_field_on_makes_a_column_that_filters() {
    // Off: counted, listed, not a Filter column and not read.
    let mut v = View::new(&kv_lines());
    let detected = v.input().groups("").detected;
    let user = detected.iter().find(|r| r.key == "user").expect("user is detected");
    assert!(!user.shown);
    assert_eq!(user.lines, 20);
    assert!(v.index.column("user").is_none(), "off: not filterable");
    assert_eq!(unread_column(&v.index, "user"), Some(UnreadReason::DetectedOff));

    // On: the pane lays it out, lines are read with it, and the index has its column.
    v.choices.set_pane_shown("user", true);
    let mut cache = LineCache::default();
    let config = cache.config(&v.choices);
    assert_eq!(cache.fields(), ["user".to_string()], "only fields turned on are read");
    let read = parse_text_bytes_with_config(kv_lines().join("\n").as_bytes(), &config).unwrap().entries;
    assert_eq!(read[0].span_text("note"), None, "only fields turned on are read");
    assert_eq!(read[0].span_text("user"), Some("alice"));
    v.entries = read;
    v.index = FilterIndex::build(v.entries.as_slice());
    v.sync();
    assert!(v.pane().contains(&field("user")));
    let counted: usize = v.index.column("user").expect("Filter has the new column").values.iter().map(|x| x.count).sum();
    assert_eq!(counted, 20);
    assert_eq!(v.index.column("user").unwrap().values.iter().find(|x| x.display == "alice").map(|x| x.count), Some(10));

    // Off again: the condition would stay, and says why no line passes.
    v.choices.set_pane_shown("user", false);
    cache.config(&v.choices);
    assert!(cache.fields().is_empty());
    v.sync();
    assert!(!v.pane().contains(&field("user")));
}

#[test]
fn a_quoted_value_shows_with_its_quotes() {
    let mut choices = ColumnSettings::default();
    choices.set_pane_shown("note", true);
    let config = LineCache::default().config(&choices);
    let mut entries = rows(&kv_lines().join("\n"));
    config.apply(&mut entries);
    assert_eq!(entries[3].span_text("note"), Some(r#""order 3""#));
}

// ─── detected_fields_hint_test ───────────────────────────────────────────────

fn hint_lines() -> Vec<String> {
    (0..30)
        .map(|i| {
            let tail = if i % 3 == 0 { format!(" region=eu{}", i % 2) } else { String::new() };
            format!("2026-10-19 10:00:{:02} INFO request done user={} status=200{tail}", i, i % 4)
        })
        .collect()
}

#[test]
fn the_hint_names_the_fields_with_the_most_lines() {
    let v = View::new(&hint_lines());
    let hint = v.input().detected_hint(true).expect("a hint");
    assert_eq!(hint.names[..2], ["status".to_string(), "user".to_string()]);
    assert_eq!(hint.label(), "3 fields detected: status, user, region");
}

#[test]
fn turning_a_field_on_hides_the_hint() {
    let mut v = View::new(&hint_lines());
    v.show("user", true);
    assert_eq!(v.input().detected_hint(true), None);
}

#[test]
fn a_dismissed_hint_stays_dismissed_for_the_log_space() {
    let v = View::new(&hint_lines());
    // `open` is false once the Log Space says it was dismissed (AppModel::detected_fields_hint).
    assert_eq!(v.input().detected_hint(false), None);
    // Kept with the Log Space, so it survives a restart.
    let mut ws = workspace();
    let project = ws.active_project_mut().unwrap();
    let space = log_core::workspace::log_space::LogSpace::new("s1".into(), "S".into(), log_core::workspace::log_space::LogSpaceKind::Static);
    let id = space.id.clone();
    project.log_spaces.push(space);
    project.log_space_mut(&id).unwrap().detected_hint_dismissed = true;
    let back = SessionManifest::from_json(&SessionManifest::from_workspace(&ws).to_json().unwrap()).unwrap().into_workspace();
    assert!(back.projects[0].log_spaces[0].detected_hint_dismissed);
}

#[test]
fn no_hint_without_detected_fields() {
    let lines: Vec<String> = (1..=10).map(|i| format!("2026-10-19 10:00:{:02} INFO line {i}", i % 60)).collect();
    let v = View::new(&lines);
    assert_eq!(v.input().detected_hint(true), None);
}

#[test]
fn the_label_counts_the_fields_left_out() {
    let hint = DetectedHint { names: vec!["a".into(), "b".into(), "c".into()], total: 7 };
    assert_eq!(hint.label(), "7 fields detected: a, b, c and 4 more");
}

// ─── log_name_column_test (layout part) ──────────────────────────────────────

fn space_lines(tag: &str, n: usize, second: usize) -> String {
    (0..n).map(|i| format!("2026-10-19 10:00:{:02} INFO [{tag}] line {i}\n", (second + i) % 60)).collect()
}

fn merged(named: &[(&str, &[LogEntry])]) -> FilterIndex {
    use log_core::timeline;
    let files: Vec<&[LogEntry]> = named.iter().map(|(_, e)| *e).collect();
    let timeline = timeline::merge(&files);
    let named: Vec<(&str, &str, &[LogEntry])> = named.iter().map(|(n, e)| (*n, *n, *e)).collect();
    let rows = timeline::materialize(&named, &timeline);
    FilterIndex::build_merged(&rows, &timeline::union_field_names(&files), &timeline.effective_ts)
}

fn values(index: &FilterIndex, key: &str) -> Vec<(String, usize)> {
    index.column(key).map_or(Vec::new(), |c| c.values.iter().map(|v| (v.display.clone(), v.count)).collect())
}

#[test]
fn a_new_piece_of_a_split_file_joins_its_log_name() {
    let first = rows(&space_lines("A", 3, 0));
    let second = rows(&space_lines("A", 2, 10));
    let one = merged(&[("message.0", &first)]);
    assert_eq!(values(&one, "log_name"), [("message".to_string(), 3)]);
    let both = merged(&[("message.0", &first), ("message.1", &second)]);
    assert_eq!(values(&both, "log_name"), [("message".to_string(), 5)], "one value, the lines of both files");
    assert_eq!(values(&both, "source").len(), 2, "the Source Column still tells them apart");
}

#[test]
fn the_log_name_column_starts_hidden_and_follows_its_switch() {
    let (api, api1, db) = (rows(&space_lines("API", 4, 0)), rows(&space_lines("API", 4, 20)), rows(&space_lines("DB", 4, 40)));
    let index = merged(&[("api.log", &api), ("api.log.1", &api1), ("db.log", &db)]);
    let names = values(&index, "log_name");
    assert_eq!(names.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["api.log", "db.log"]);

    let first_lines: Vec<String> = space_lines("API", 4, 0).lines().map(String::from).collect();
    let mut v = View::new(&first_lines);
    v.index = index;
    v.space_files = Some(3);
    v.layout.set_source_visible(true);
    let laid_out = |v: &View| v.layout.columns().contains(&PinnableColumn::LogName);
    assert!(!laid_out(&v), "hidden until turned on");
    let row = v.input().groups("").built_in.into_iter().find(|r| r.key == "log_name");
    assert!(row.is_some_and(|r| !r.shown && r.switchable), "the Columns section has its switch");

    // The switch is kept by the Log Space; the layout follows the open view.
    v.log_name_on = true;
    assert!(v.input().shown("log_name"));
    let visible = v.input().log_name_visible();
    sync_log_name_column(&mut v.layout, visible, TextScale::default());
    let order = v.layout.columns();
    let at = |c| order.iter().position(|x| *x == c);
    assert_eq!(at(PinnableColumn::LogName), at(PinnableColumn::Source).map(|i| i + 1), "right after Source: {order:?}");
    v.layout.toggle_pin(PinnableColumn::LogName);
    assert!(v.layout.is_pinned(PinnableColumn::LogName), "it can be pinned");

    v.log_name_on = false;
    let visible = v.input().log_name_visible();
    sync_log_name_column(&mut v.layout, visible, TextScale::default());
    assert!(!laid_out(&v));
    assert!(v.index.column("log_name").is_some(), "the values stay for the Filter");
}

// ─── text_zoom_test ──────────────────────────────────────────────────────────

#[test]
fn zoom_resizes_text_rows_and_columns() {
    use log_core::ui_model::settings::settings::zoom_steps;
    let mut layout = ColumnLayoutState::new();
    let size = |zoom: i8, layout: &ColumnLayoutState| {
        let scale = TextScale::new(Density::Compact, zoom);
        (scale.font_size(), scale.row_height(), layout.width(PinnableColumn::Timestamp))
    };
    let base = size(0, &layout);
    // ⌘= twice.
    let zoom = zoom_steps(zoom_steps(0, 1), 1);
    layout.update_density(TextScale::new(Density::Compact, zoom));
    let larger = size(zoom, &layout);
    assert_eq!(larger.0, base.0 + 2.0);
    assert!(larger.1 > base.1 && larger.2 > base.2, "{base:?} → {larger:?}");
    // ⌘−, then ⌘0.
    assert_eq!(size(zoom_steps(zoom, -1), &layout).0, base.0 + 1.0);
    layout.update_density(TextScale::new(Density::Compact, 0));
    assert_eq!(size(0, &layout), base);
}

#[test]
fn a_layout_saved_at_another_size_scales_its_unmeasured_columns() {
    let mut layout = ColumnLayoutState::new();
    let before = layout.width(PinnableColumn::Timestamp);
    layout.update_density(TextScale::new(Density::Compact, 3));
    let after = layout.width(PinnableColumn::Timestamp);
    assert!((after - before * 15.0 / 12.0).abs() < 0.5, "{before} → {after}");
    assert_eq!(layout.fitted_font, 15.0);
}
