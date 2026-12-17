//! The Telemetry section of the Log Format editor and what the Preview says
//! of it (headless, `nsh-testing`; spec `log-format-editor`, "Phần
//! Telemetry" and "Preview của Telemetry"): folded at first, with what the
//! format has in its heading; the Preview counts spans, logs, skipped lines
//! and errors and labels each line, a line with an error says why on hover;
//! a required field with no source is marked; Revert drops the edits, Save
//! keeps the mapping in `log_formats.json`; OTLP JSON Lines' is read-only.
//! Its own test binary (one test: `LOG_NSH_CONFIG_DIR` is the process's).

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

/// "traces": a Span when WHAT is `span`, a Log when it is `log`.
const FORMATS: &str = r#"{"formats":[
{"id":"fmt-traces","name":"traces","template":"%{TIMESTAMP:timestamp} %{WORD:what} %{NOTSPACE:trace} %{NOTSPACE:span} %{GREEDY:message}","globs":["traces*.log"],
 "telemetry":{"kind":"columns",
  "rules":[
   {"when":{"column":"what","op":"eq","value":"span"},"record":"span"},
   {"when":{"column":"what","op":"eq","value":"log"},"record":"log"}],
  "span":[
   {"target":"trace_id","source":{"from":"column","name":"trace"},"convert":{"as":"id"}},
   {"target":"span_id","source":{"from":"column","name":"span"},"convert":{"as":"id"}},
   {"target":"name","source":{"from":"column","name":"message"},"convert":{"as":"text"}},
   {"target":"start","source":{"from":"column","name":"timestamp"},"convert":{"as":"time"}},
   {"target":"duration","source":{"from":"const","value":"5ms"},"convert":{"as":"duration"}}],
  "log":[]}}
]}"#;

/// 20 lines: 8 spans, 11 log records, and a span whose span id is all zeros (none).
fn lines() -> String {
    let mut s = String::new();
    for i in 0..8 {
        s += &format!("2026-12-07 10:00:0{i}.000 span 0af7651916cd43dd8448eb211c80319c b7ad6b716920333{i} checkout\n");
    }
    for i in 0..11 {
        s += &format!("2026-12-07 10:00:1{}.000 log - - order {i} placed\n", i % 10);
    }
    s += "2026-12-07 10:00:30.000 span 0af7651916cd43dd8448eb211c80319c 0000000000000000 pay\n";
    s
}

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn wait_until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..80 {
        if ok(app) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{what}: {:?}", texts(app));
}

fn start() -> Headless {
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1500.0), height: Points(1100.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    app
}

/// The rules kept for "traces" in `log_formats.json`.
fn kept_rules(cfg: &std::path::Path) -> usize {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("log_formats.json")).unwrap()).unwrap();
    let f = v["formats"].as_array().unwrap().iter().find(|f| f["id"] == "fmt-traces").unwrap();
    assert_eq!(f["telemetry"]["kind"], "columns", "{f}");
    f["telemetry"]["rules"].as_array().unwrap().len()
}

#[test]
fn the_telemetry_section_edits_the_mapping_and_the_preview_counts_its_records() {
    let root = std::env::temp_dir().join(format!("log_nsh_format_telemetry_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::create_dir_all(root.join("logs")).unwrap();
    std::fs::write(cfg.join("log_formats.json"), FORMATS).unwrap();
    let log = root.join("logs/traces.log");
    std::fs::write(&log, lines()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    log_nsh::set_open_path(Some(log.clone()));
    let mut app = start();
    wait_until(&mut app, "read", |a| has(a, "20 lines"));

    // The editor of "traces", from the status bar.
    app.press("id:log-format").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Log Format settings…").unwrap();
    wait_until(&mut app, "editor", |a| shows(a, "format-telemetry-head"));

    // Folded at first; its heading says what the format has.
    assert!(has(&app, "Telemetry: 2 rules · span, log"), "{:?}", texts(&app));
    assert!(!shows(&app, "format-tel-rule-0"), "folded at first");

    // "Đếm trên Preview": the counts, a label on each line, the error's field and reason on hover.
    assert!(has(&app, "8 spans · 11 logs · 0 skipped · 1 error"), "{:?}", texts(&app));
    assert!(has(&app, "span") && has(&app, "log") && has(&app, "span · error"), "{:?}", texts(&app));
    assert!(shows(&app, "format-tel-error-20") && !shows(&app, "format-tel-error-1"));
    app.hover("id:format-tel-error-20").unwrap();
    wait_until(&mut app, "the error's tooltip", |a| has(a, "span id: missing"));

    // Open: the rules, and the fields of a span and of a log record.
    app.press("id:format-telemetry-head").unwrap();
    wait_until(&mut app, "open", |a| shows(a, "format-tel-rule-0") && shows(a, "format-tel-rule-1"));
    assert!(shows(&app, "format-tel-span-fields") && shows(&app, "format-tel-log-fields"), "{:?}", texts(&app));
    assert!(!shows(&app, "format-tel-span-span-id-missing"), "span id has a source");
    assert!(has(&app, "Saved · used by 1 open file"), "{:?}", texts(&app));

    // "Field bắt buộc chưa gán": span id with no source is marked; it is a change to save.
    app.press("id:format-tel-span-span-id-source").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("None").unwrap();
    wait_until(&mut app, "span id marked", |a| shows(a, "format-tel-span-span-id-missing"));
    assert!(has(&app, "required · not set"), "{:?}", texts(&app));
    assert!(has(&app, "Save · re-reads 1 file"), "{:?}", texts(&app));
    // Every span lacks its span id now.
    assert!(has(&app, "0 spans · 11 logs · 0 skipped · 9 errors"), "{:?}", texts(&app));

    // Revert drops the edit.
    app.press("id:format-revert").unwrap();
    wait_until(&mut app, "reverted", |a| !shows(a, "format-tel-span-span-id-missing"));
    assert!(has(&app, "8 spans · 11 logs · 0 skipped · 1 error"), "{:?}", texts(&app));

    // Remove the Log rule and Save: the mapping is kept with the format.
    app.press("id:format-tel-rule-1-remove").unwrap();
    wait_until(&mut app, "one rule", |a| !shows(a, "format-tel-rule-1") && !shows(a, "format-tel-log-fields"));
    assert!(has(&app, "Telemetry: 1 rule · span"), "{:?}", texts(&app));
    assert!(has(&app, "8 spans · 0 logs · 11 skipped · 1 error"), "{:?}", texts(&app));
    app.press("id:format-save").unwrap();
    wait_until(&mut app, "saved", |a| has(a, "Saved · used by 1 open file"));
    assert_eq!(kept_rules(&cfg), 1);

    // OTLP JSON Lines: the built-in reader, not editable.
    app.press("id:crumb-formats").unwrap();
    wait_until(&mut app, "Log Formats", |a| shows(a, "format-edit-builtin-otlp-json"));
    app.press("id:format-edit-builtin-otlp-json").unwrap();
    wait_until(&mut app, "OTLP editor", |a| has(a, "Telemetry: OTLP (built-in)"));
    // Its head is plain text, not a fold: there is nothing to press and no rules show.
    assert!(shows(&app, "format-telemetry-head"), "{:?}", texts(&app));
    assert!(app.press("id:format-telemetry-head").is_err(), "the OTLP head cannot be pressed");
    settle(&mut app, 200);
    assert!(!shows(&app, "format-tel-add-rule"), "it does not open: {:?}", texts(&app));
}
