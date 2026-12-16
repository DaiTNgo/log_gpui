//! The Commands with `args` for what the user does on a View (openspec
//! change `agent-group-mcp`, tasks 5.1–5.7, their part of 5.11), headless
//! (`nsh-testing`): Search, Filter, Columns, rows, Bookmarks, Markers,
//! Highlight Rules and Focus Tabs, each run on an Agent Tab in the
//! background (only that tab changes: the user's tab, the tab shown and
//! the tabs stay) and on the user's tab (as the UI does there, Undo
//! included). Its own test binary (the open path is one per process).
//!

use log_nsh::view_testing::{self as vt, Seen};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};
use std::io::Write;
use std::time::Duration;

// WARN at row 1, ERROR at rows 3 and 5 (0-based).
const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting payment service\n\
2026-12-08 10:00:02.000 WARN api payment timeout on gateway\n\
2026-12-08 10:00:03.000 INFO api checkout ok\n\
2026-12-08 10:00:04.000 ERROR billing payment refused\n\
2026-12-08 10:00:05.000 INFO api timeout talking to cache\n\
2026-12-08 10:00:06.000 ERROR billing code 503 from upstream\n";

/// Runs `f` on a tokio runtime in its own thread while the test thread keeps
/// the headless app going (as the MCP Server's handlers run).
fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl Future<Output = R> + Send + 'static) -> R {
    let t = std::thread::spawn(move || tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f));
    while !t.is_finished() {
        app.wait(Duration::from_millis(20)).unwrap();
    }
    t.join().unwrap()
}

fn seen(app: &mut Headless, view: Option<u32>) -> Seen {
    off_ui(app, vt::seen(view))
}

/// Waits until View `view` holds what `done` asks for, and gives it.
fn wait_seen(app: &mut Headless, view: Option<u32>, done: impl Fn(&Seen) -> bool) -> Seen {
    let mut last = seen(app, view);
    for _ in 0..80 {
        if done(&last) {
            return last;
        }
        app.wait(Duration::from_millis(50)).unwrap();
        last = seen(app, view);
    }
    panic!("View {view:?} never got there: {last:?}");
}

fn run(app: &mut Headless, view: Option<u32>, id: &str, args: Value) -> Result<Value, String> {
    let id = id.to_string();
    off_ui(app, async move { vt::run_command(view, &id, args).await })
}

fn ok(app: &mut Headless, view: Option<u32>, id: &str, args: Value) -> Value {
    run(app, view, id, args.clone()).unwrap_or_else(|e| panic!("{id} {args} on {view:?}: {e}"))
}

fn err(app: &mut Headless, view: Option<u32>, id: &str, args: Value) -> String {
    match run(app, view, id, args.clone()) {
        Ok(v) => panic!("{id} {args} on {view:?} ran: {v}"),
        Err(e) => e,
    }
}

/// The level column of View `view`'s Filter, if it has a condition.
fn level(app: &mut Headless, view: Option<u32>) -> Option<vt::FilterCol> {
    off_ui(app, vt::filter_of(view)).0.into_iter().find(|c| c.key == "level")
}

#[test]
fn view_commands_run_on_the_view_they_are_given() {
    let path = std::env::temp_dir().join(format!("log_nsh_view_commands_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_cfg_view_commands_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    vt::enable();
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    let space = off_ui(&mut app, vt::shown_space()).expect("a log tab shows");
    let agent = Some(off_ui(&mut app, vt::open_agent_tab(1, space)).expect("an Agent Tab"));
    wait_seen(&mut app, agent, |s| s.space == Some(space));
    let key = off_ui(&mut app, vt::space_key(agent)).expect("the Agent Tab shows the Log Space");
    off_ui(&mut app, vt::select(None, 2));
    // The Filter columns of the Agent Tab are worked out (the level column is known).
    app.wait(Duration::from_millis(500)).unwrap();

    // ----- 5.1 Search ---------------------------------------------------------
    ok(&mut app, agent, "search.find", json!({ "text": "payment" }));
    wait_seen(&mut app, agent, |s| !s.searching && s.matches == vec![0, 1, 3]);
    let out = ok(&mut app, agent, "search.set_regex", json!({ "on": true }));
    assert_eq!(out["on"], true, "{out}");
    assert!(seen(&mut app, agent).regex && !seen(&mut app, None).regex);
    assert!(err(&mut app, agent, "search.set_regex", Value::Null).contains("missing `on`"));
    ok(&mut app, agent, "search.set_regex", json!({ "on": false }));
    ok(&mut app, agent, "search.clear", Value::Null);
    let s = wait_seen(&mut app, agent, |s| s.query.is_empty() && s.matches.is_empty());
    assert!(!s.regex);
    assert_eq!(seen(&mut app, None).query, "", "the user's Search stays empty");

    // ----- 5.2 Filter ---------------------------------------------------------
    // The spec's scenario: level shows ERROR on the Agent Tab, the user's passes all.
    let out = ok(&mut app, agent, "filter.set", json!({ "column": "level", "show": ["ERROR"] }));
    assert_eq!(out["column"], "level", "{out}");
    assert!(out["show"][0].as_str().is_some_and(|v| v.eq_ignore_ascii_case("error")), "{out}");
    assert_eq!(out["conditions"], 1, "{out}");
    wait_seen(&mut app, agent, |s| s.passing == Some(vec![3, 5]));
    assert_eq!(level(&mut app, agent).map(|c| c.show), Some(vec!["error".to_string()]));
    assert!(off_ui(&mut app, vt::filter_columns(agent)).contains(&"level".to_string()), "the panel has its row");
    assert_eq!(level(&mut app, None), None, "the user's Filter stays");
    assert_eq!(seen(&mut app, None).passing, None);
    // By its name, any case; a column there is not, refused.
    ok(&mut app, agent, "filter.set", json!({ "column": "LEVEL", "hide": ["error"], "only": true }));
    wait_seen(&mut app, agent, |s| s.passing == Some(vec![0, 1, 2, 4]));
    assert!(err(&mut app, agent, "filter.set", json!({ "column": "nope", "show": ["x"] })).contains("no column"));
    assert!(err(&mut app, agent, "filter.set", json!({ "column": "level" })).contains("give values"));
    assert!(err(&mut app, agent, "filter.set", json!({ "column": "timestamp", "show": ["x"] })).contains("Time Range"));
    // A Custom Value shown: rows with "war" in their level, ERROR still hidden.
    ok(&mut app, agent, "filter.set_custom", json!({ "column": "level", "text": "war" }));
    wait_seen(&mut app, agent, |s| s.passing == Some(vec![1]));
    let c = level(&mut app, agent).unwrap();
    assert_eq!((c.custom, c.hide), (vec!["war".to_string()], vec!["error".to_string()]));
    ok(&mut app, agent, "filter.set_custom", json!({ "column": "level", "text": "WAR", "state": "hide" }));
    let c = level(&mut app, agent).unwrap();
    assert!(c.custom.is_empty() && c.hidden_custom == vec!["WAR".to_string()], "{c:?}");
    ok(&mut app, agent, "filter.set_custom", json!({ "column": "level", "text": "war", "state": "off" }));
    assert!(level(&mut app, agent).unwrap().hidden_custom.is_empty());
    // The Time Range, typed; a time that cannot be read is refused.
    let out = ok(&mut app, agent, "filter.set_time_range", json!({ "from": "10:00:02", "to": "10:00:04" }));
    assert_eq!((out["from"].as_str(), out["to"].as_str()), (Some("10:00:02"), Some("10:00:04")), "{out}");
    assert_eq!(off_ui(&mut app, vt::time_range(agent)), ("10:00:02".to_string(), "10:00:04".to_string()));
    assert_eq!(off_ui(&mut app, vt::time_range(None)), (String::new(), String::new()), "the user's Time Range stays");
    assert!(err(&mut app, agent, "filter.set_time_range", json!({ "from": "half past ten" })).contains("not a time"));
    assert!(err(&mut app, agent, "filter.set_time_range", json!({})).contains("give `from`"));
    ok(&mut app, agent, "filter.clear_time_range", Value::Null);
    assert_eq!(off_ui(&mut app, vt::time_range(agent)), (String::new(), String::new()));
    // Paused: every row passes, the conditions kept; then applied again.
    let out = ok(&mut app, agent, "filter.pause", json!({ "on": true }));
    assert_eq!(out["on"], true, "{out}");
    wait_seen(&mut app, agent, |s| s.passing.is_none());
    assert!(off_ui(&mut app, vt::filter_of(agent)).1 && level(&mut app, agent).is_some());
    let out = ok(&mut app, agent, "filter.pause", Value::Null);
    assert_eq!(out["on"], false, "{out}");
    wait_seen(&mut app, agent, |s| s.passing == Some(vec![0, 1, 2, 4]));
    // The column's ×, then Clear All.
    ok(&mut app, agent, "filter.clear_column", json!({ "column": "level" }));
    assert_eq!(level(&mut app, agent), None);
    assert!(!off_ui(&mut app, vt::filter_columns(agent)).contains(&"level".to_string()));
    ok(&mut app, agent, "filter.set", json!({ "column": "level", "show": ["WARN"] }));
    ok(&mut app, agent, "filter.set_time_range", json!({ "to": "10:00:05" }));
    let out = ok(&mut app, agent, "filter.clear_all", Value::Null);
    assert_eq!(out["conditions"], 0, "{out}");
    assert_eq!(level(&mut app, agent), None);
    assert_eq!(off_ui(&mut app, vt::time_range(agent)), (String::new(), String::new()));
    wait_seen(&mut app, agent, |s| s.passing.is_none());

    // On the user's tab: as the Filter panel does; Clear All with an Undo.
    ok(&mut app, None, "filter.set", json!({ "column": "level", "show": ["ERROR"] }));
    wait_seen(&mut app, None, |s| s.passing == Some(vec![3, 5]));
    ok(&mut app, None, "filter.clear_all", Value::Null);
    wait_seen(&mut app, None, |s| s.passing.is_none());
    off_ui(&mut app, vt::undo());
    wait_seen(&mut app, None, |s| s.passing == Some(vec![3, 5]));
    ok(&mut app, None, "filter.clear_all", Value::Null);
    assert_eq!(level(&mut app, agent), None, "the Agent Tab's Filter stays");

    // ----- 5.3 Columns --------------------------------------------------------
    let out = ok(&mut app, agent, "columns.hide", json!({ "column": "LEVEL" }));
    assert_eq!(out["hidden"], "LEVEL", "{out}");
    assert!(!out["columns"].as_array().unwrap().contains(&json!("level")), "{out}");
    assert!(!off_ui(&mut app, vt::col_on(agent, "level")) && off_ui(&mut app, vt::col_on(None, "level")));
    ok(&mut app, agent, "columns.show", json!({ "column": "level" }));
    assert!(off_ui(&mut app, vt::col_on(agent, "level")));
    ok(&mut app, agent, "columns.hide", json!({ "column": "level" }));
    let out = ok(&mut app, agent, "columns.show_all", Value::Null);
    assert_eq!(out["showed"], 1, "{out}");
    assert!(off_ui(&mut app, vt::col_on(agent, "level")));
    assert!(err(&mut app, agent, "columns.hide", json!({ "column": "message" })).contains("always show"));
    assert!(err(&mut app, agent, "columns.hide", json!({ "column": "nope" })).contains("no column"));
    // On the user's tab, with an Undo (as "Hide column" of its header).
    ok(&mut app, None, "columns.hide", json!({ "column": "level" }));
    assert!(!off_ui(&mut app, vt::col_on(None, "level")) && off_ui(&mut app, vt::col_on(agent, "level")));
    off_ui(&mut app, vt::undo());
    assert!(off_ui(&mut app, vt::col_on(None, "level")));

    // ----- 5.4 Rows -----------------------------------------------------------
    let out = ok(&mut app, agent, "navigate.go_to_row", json!({ "row": 4 }));
    assert_eq!(out["selected"], 4, "{out}");
    assert_eq!(seen(&mut app, agent).selected, Some(4));
    assert_eq!(seen(&mut app, None).selected, Some(2), "the user's line stays");
    assert!(err(&mut app, agent, "navigate.go_to_row", json!({ "row": 99 })).contains("not in this view"));
    assert!(err(&mut app, agent, "navigate.go_to_row", json!({ "row": -1 })).contains("not in this view"));
    // A Line Selection is the window's: on the Agent Tab only `from` is selected.
    let out = ok(&mut app, agent, "navigate.select_rows", json!({ "from": 1, "to": 3 }));
    assert_eq!((out["selected"].as_u64(), out["lines"].as_u64()), (Some(1), Some(0)), "{out}");
    assert_eq!(seen(&mut app, agent).selected, Some(1));
    assert!(off_ui(&mut app, vt::line_selection()).is_empty(), "the user's gutter stays");
    // A Level Marker: the next warning (row 1) from row 0.
    off_ui(&mut app, vt::select(agent, 0));
    ok(&mut app, agent, "navigate.next_warning", Value::Null);
    wait_seen(&mut app, agent, |s| s.selected == Some(1));
    // On the user's tab: the gutter's lines, as a Shift-click.
    let out = ok(&mut app, None, "navigate.select_rows", json!({ "from": 3, "to": 1 }));
    assert_eq!(out["lines"], 3, "{out}");
    assert_eq!(off_ui(&mut app, vt::line_selection()), vec![1, 2, 3]);
    assert_eq!(seen(&mut app, None).selected, Some(3));
    assert_eq!(seen(&mut app, agent).selected, Some(1), "the Agent Tab's line stays");
    ok(&mut app, None, "navigate.go_to_row", json!({ "row": 2 }));
    assert_eq!(seen(&mut app, None).selected, Some(2));

    // ----- 5.5 Bookmarks ------------------------------------------------------
    let out = ok(&mut app, agent, "bookmark.create", json!({ "rows": [4, 1, 2], "note": "payment trail" }));
    let ids: Vec<u64> = out["bookmarks"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
    assert_eq!(ids.len(), 2, "two runs of rows: {out}");
    let bms = off_ui(&mut app, vt::bookmarks());
    let made: Vec<_> = bms.iter().filter(|b| ids.contains(&b.id)).collect();
    assert_eq!(made.iter().map(|b| b.rows.clone()).collect::<Vec<_>>(), vec![vec![1, 2], vec![4]]);
    assert!(made.iter().all(|b| b.space == key && b.by.as_deref() == Some("test") && b.note == "payment trail" && b.list == 1), "{made:?}");
    assert!(off_ui(&mut app, vt::line_selection()) == vec![1, 2, 3], "the user's gutter stays");
    let out = ok(&mut app, agent, "bookmark.add_rows", json!({ "bookmark": ids[0], "rows": [3] }));
    assert_eq!(out["lines"], 3, "{out}");
    assert!(err(&mut app, agent, "bookmark.add_rows", json!({ "bookmark": 999, "rows": [3] })).contains("no Bookmark 999"));
    assert!(err(&mut app, agent, "bookmark.create", json!({ "rows": [] })).contains("no row"));
    assert!(err(&mut app, agent, "bookmark.create", json!({ "rows": [6] })).contains("not in this view"));
    assert!(err(&mut app, agent, "bookmark.create", json!({ "rows": [0], "list": 2 })).contains("no Bookmarks list 2"));
    assert!(err(&mut app, agent, "bookmark.close_list", json!({ "list": 1 })).contains("last Bookmarks list"));
    // A second list (the user's +), renamed, a Bookmark in it, the open one switched, then closed.
    ok(&mut app, None, "bottom_view.new_bookmarks", Value::Null);
    assert_eq!(off_ui(&mut app, vt::bookmark_lists()).0, vec![1, 2]);
    let out = ok(&mut app, agent, "bookmark.rename_list", json!({ "list": 2, "name": "  agent finds " }));
    assert_eq!(out["name"], "agent finds", "{out}");
    assert_eq!(off_ui(&mut app, vt::bookmark_lists()).2, vec![(2, "agent finds".to_string())]);
    ok(&mut app, agent, "bookmark.create", json!({ "rows": [0], "list": 2 }));
    let out = ok(&mut app, agent, "bookmark.switch_list", json!({ "list": 1 }));
    assert_eq!(out["name"], "Bookmarks", "{out}");
    assert_eq!(off_ui(&mut app, vt::bookmark_lists()).1, 1);
    let out = ok(&mut app, agent, "bookmark.close_list", json!({ "list": 2 }));
    assert_eq!((out["moved"].as_u64(), out["to"].as_u64()), (Some(1), Some(1)), "{out}");
    assert_eq!(off_ui(&mut app, vt::bookmark_lists()).0, vec![1]);
    assert!(off_ui(&mut app, vt::bookmarks()).iter().all(|b| b.list == 1));

    // ----- 5.6 Markers, Level Markers, Highlight Rules ------------------------
    let out = ok(&mut app, agent, "marker.paint", json!({ "row": 3, "text": "refused", "color": "Green" }));
    assert_eq!(out["color"], "Green", "{out}");
    let (from, to) = (out["from"].as_u64().unwrap() as usize, out["to"].as_u64().unwrap() as usize);
    assert_eq!(&LOG.lines().nth(3).unwrap()[from..to], "refused");
    assert_eq!(off_ui(&mut app, vt::markers(key, 3)), vec![(from..to, Some("test".to_string()))]);
    assert!(err(&mut app, agent, "marker.paint", json!({ "row": 3, "text": "nowhere" })).contains("has no"));
    ok(&mut app, agent, "marker.paint", json!({ "row": 3, "text": "billing" }));
    let out = ok(&mut app, agent, "marker.remove", json!({ "row": 3, "text": "refused" }));
    assert_eq!(out["removed"], 1, "{out}");
    assert_eq!(off_ui(&mut app, vt::markers(key, 3)).len(), 1, "the one on billing stays");
    let out = ok(&mut app, agent, "marker.remove", json!({ "row": 3 }));
    assert_eq!(out["removed"], 1, "{out}");
    assert!(off_ui(&mut app, vt::markers(key, 3)).is_empty());
    // Highlight Rules: the Agent Tab's own list, added, edited, switched off, removed.
    // The user's list is not touched, and a change inside an Agent Tab has no Undo.
    let user_rules = off_ui(&mut app, vt::rules_of(None));
    let out = ok(&mut app, agent, "highlight.add_rule", json!({ "rule": "LEVEL = ERROR", "color": "Blue" }));
    let id = out["id"].as_u64().expect("an id");
    assert_eq!((out["rule"].as_str(), out["color"].as_str(), out["on"].as_bool()), (Some("LEVEL = ERROR"), Some("Blue"), Some(true)), "{out}");
    assert!(err(&mut app, agent, "highlight.add_rule", json!({ "rule": "   " })).contains("Type a column value"));
    let out = ok(&mut app, agent, "highlight.edit_rule", json!({ "id": id, "rule": "timeout", "on": false }));
    assert_eq!((out["rule"].as_str(), out["on"].as_bool(), out["color"].as_str()), (Some("timeout"), Some(false), Some("Blue")), "{out}");
    assert_eq!(off_ui(&mut app, vt::rules_of(agent)).last(), Some(&(id, "timeout".to_string(), false)));
    assert_eq!(off_ui(&mut app, vt::rules_of(None)), user_rules, "the user's own list is not the Agent Tab's");
    assert!(err(&mut app, agent, "highlight.edit_rule", json!({ "id": id })).contains("give `rule`"));
    assert!(err(&mut app, agent, "highlight.edit_rule", json!({ "id": 999, "on": true })).contains("no Highlight Rule 999"));
    ok(&mut app, agent, "highlight.remove_rule", json!({ "id": id }));
    assert!(!off_ui(&mut app, vt::rules_of(agent)).iter().any(|r| r.0 == id));

    // ----- 5.7 Focus Tabs -----------------------------------------------------
    let out = ok(&mut app, agent, "focus_tab.open", json!({ "find": "timeout", "find_filter": true }));
    assert_eq!((out["tab"].as_u64(), out["open"].as_u64()), (Some(2), Some(2)), "{out}");
    let (tabs, at) = off_ui(&mut app, vt::focus_tabs(agent));
    assert_eq!((tabs, at), (vec![(1, String::new(), false), (2, "timeout".to_string(), true)], 1));
    let out = ok(&mut app, agent, "focus_pane.toggle_find_filter", json!({ "on": false }));
    assert_eq!(out["on"], false, "{out}");
    assert!(!off_ui(&mut app, vt::focus_tabs(agent)).0[1].2);
    ok(&mut app, agent, "focus_pane.find", json!({ "text": "cache" }));
    assert_eq!(off_ui(&mut app, vt::focus_tabs(agent)).0[1].1, "cache");
    let out = ok(&mut app, agent, "focus_tab.switch", json!({ "tab": 1 }));
    assert_eq!(out["open"], 1, "{out}");
    assert!(err(&mut app, agent, "focus_tab.switch", json!({ "tab": 7 })).contains("no Focus Tab 7"));
    let out = ok(&mut app, agent, "focus_tab.close", json!({ "tab": 2 }));
    assert_eq!((out["closed"].as_u64(), out["tabs"].clone()), (Some(2), json!([1])), "{out}");
    assert!(err(&mut app, agent, "focus_tab.close", Value::Null).contains("last Focus Tab"));
    assert_eq!(off_ui(&mut app, vt::focus_tabs(None)).0.len(), 1, "the user's Focus Tabs stay");
    // On the user's tab: + of the Bottom View.
    let out = ok(&mut app, None, "focus_tab.open", Value::Null);
    assert_eq!(out["tab"], 2, "{out}");
    assert_eq!(off_ui(&mut app, vt::focus_tabs(None)).0.len(), 2);
    ok(&mut app, None, "focus_tab.close", Value::Null);
    assert_eq!(off_ui(&mut app, vt::focus_tabs(None)).0.len(), 1);
    assert_eq!(off_ui(&mut app, vt::focus_tabs(agent)).0.len(), 1, "the Agent Tab's stay");

    // Nothing of it changed the tab shown or the tabs.
    assert_eq!(off_ui(&mut app, vt::shown_view()), 0, "the user's tab still shows");
    assert_eq!(off_ui(&mut app, vt::tabs()).len(), 2);

    // Every new Command that asks takes `args`; and those that need them are not in the palette's list.
    let bad = off_ui(&mut app, vt::asking_without_args());
    assert!(bad.iter().all(|id| !id.starts_with("filter.") && !id.starts_with("columns.") && !id.starts_with("focus_tab.")), "{bad:?}");
}
