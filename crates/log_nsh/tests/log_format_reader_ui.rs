//! The Telemetry section of the Log Format editor (headless, `nsh-testing`;
//! change `reader-plugins`, group 10; spec `log-format-editor`, "Phần
//! Telemetry" and "Preview của Telemetry"): a format whose Telemetry Mapping
//! an older version kept says once that it is gone, "Telemetry: none"; "Read
//! with" picks OTLP JSON Lines, the heading says so and the Preview counts
//! what the OTLP reader makes of the lines; Save writes the reader, no
//! mapping, and the notice is not shown again; OTLP JSON Lines' is read-only.
//! Its own test binary (one test: `LOG_NSH_CONFIG_DIR` is the process's).

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

/// "traces", with a Telemetry Mapping as the version before Reader Plugins wrote it.
const FORMATS: &str = r#"{"formats":[
{"id":"fmt-traces","name":"traces","template":"%{GREEDY:message}","globs":["traces*.log"],
 "telemetry":{"kind":"columns",
  "rules":[{"when":{"column":"message","op":"contains","value":"resourceSpans"},"record":"span"}],
  "span":[{"target":"name","source":{"from":"column","name":"message"},"convert":{"as":"text"}}],
  "log":[]}}
]}"#;

/// Two OTLP lines: a request of two spans, a request of one log record.
const LINES: &str = r#"{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"checkout"}}]},"scopeSpans":[{"spans":[{"traceId":"5b8efff798038103d269b633813fc60c","spanId":"eee19b7ec3c1b174","name":"POST /orders","kind":2,"startTimeUnixNano":"1765900000000000000","endTimeUnixNano":"1765900000412000000"},{"traceId":"5b8efff798038103d269b633813fc60c","spanId":"aaa19b7ec3c1b174","parentSpanId":"eee19b7ec3c1b174","name":"charge","kind":3,"startTimeUnixNano":"1765900000100000000","endTimeUnixNano":"1765900000400000000"}]}]}]}
{"resourceLogs":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"checkout"}}]},"scopeLogs":[{"logRecords":[{"timeUnixNano":"1765900000200000000","severityNumber":17,"body":{"stringValue":"payment slow"}}]}]}]}
"#;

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

/// "traces" as `log_formats.json` holds it.
fn kept(cfg: &std::path::Path) -> serde_json::Value {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("log_formats.json")).unwrap()).unwrap();
    v["formats"].as_array().unwrap().iter().find(|f| f["id"] == "fmt-traces").unwrap().clone()
}

#[test]
fn a_format_that_had_a_mapping_picks_a_reader_and_says_it_once() {
    let root = std::env::temp_dir().join(format!("log_nsh_format_reader_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::create_dir_all(root.join("logs")).unwrap();
    std::fs::write(cfg.join("log_formats.json"), FORMATS).unwrap();
    let log = root.join("logs/traces.log");
    std::fs::write(&log, LINES).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    log_nsh::set_open_path(Some(log.clone()));
    let mut app = start();
    wait_until(&mut app, "read", |a| has(a, "2 lines"));

    // The editor of "traces", from the status bar.
    app.press("id:log-format").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Log Format settings…").unwrap();
    wait_until(&mut app, "editor", |a| shows(a, "format-telemetry-head"));

    // "Mapping cũ": no reader, and a line says the mapping is gone, folded or not.
    assert!(has(&app, "Telemetry: none"), "{:?}", texts(&app));
    assert!(shows(&app, "format-telemetry-mapping-gone"), "{:?}", texts(&app));
    assert!(!shows(&app, "format-tel-read-with"), "folded at first");
    assert!(!shows(&app, "format-tel-count"), "no reader: nothing to count");

    // Open, and read with OTLP JSON Lines.
    app.press("id:format-telemetry-head").unwrap();
    wait_until(&mut app, "open", |a| shows(a, "format-tel-read-with"));
    assert!(has(&app, "None"), "{:?}", texts(&app));
    app.press("id:format-tel-read-with").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("OTLP JSON Lines").unwrap();
    wait_until(&mut app, "OTLP picked", |a| has(a, "Telemetry: OTLP (built-in)"));
    // The Preview reads its lines with it.
    wait_until(&mut app, "counted", |a| has(a, "2 spans · 1 log · 0 skipped · 0 errors"));
    assert!(has(&app, "Save · re-reads 1 file"), "a change to save: {:?}", texts(&app));

    // Save: the reader is written, the mapping is not, and the notice goes.
    app.press("id:format-save").unwrap();
    wait_until(&mut app, "saved", |a| has(a, "Saved · used by 1 open file"));
    let f = kept(&cfg);
    assert_eq!(f["reader"]["kind"], "otlp", "{f}");
    assert!(f.get("telemetry").is_none() && f.get("mapping_gone").is_none(), "{f}");
    wait_until(&mut app, "the notice gone", |a| !shows(a, "format-telemetry-mapping-gone"));

    // Back to None: nothing reads the lines, nothing is counted.
    app.press("id:format-tel-read-with").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("None").unwrap();
    wait_until(&mut app, "none", |a| has(a, "Telemetry: none") && !shows(a, "format-tel-count"));

    // OTLP JSON Lines: the built-in reader, not editable.
    app.press("id:crumb-formats").unwrap();
    wait_until(&mut app, "Log Formats", |a| shows(a, "format-edit-builtin-otlp-json"));
    app.press("id:format-edit-builtin-otlp-json").unwrap();
    wait_until(&mut app, "OTLP editor", |a| has(a, "Telemetry: OTLP (built-in)"));
    assert!(app.press("id:format-telemetry-head").is_err(), "the OTLP head cannot be pressed");
    settle(&mut app, 200);
    assert!(!shows(&app, "format-tel-read-with"), "it does not open: {:?}", texts(&app));
}
