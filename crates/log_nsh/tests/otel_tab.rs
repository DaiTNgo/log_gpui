//! The OpenTelemetry group of the Bottom View and its Traces tab (headless,
//! `nsh-testing`; change `otel-viewer-tab`, spec `otel-viewer`): the group is
//! there on a Log Space of OTLP lines; the trace list sorts by duration and
//! filters by a trace id's start; a trace chosen shows its spans in the
//! waterfall, an error span and a log record's dot on its bar; a span chosen
//! shows its details (attributes read again from its line); a row folds; a
//! line of a log record chosen in the Main View shows its span.
//! Its own test binary (one test: `LOG_NSH_CONFIG_DIR` is the process's).

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

/// Two traces: `5b8e…` (POST /orders, 412 ms, an error, a child `charge`
/// and a log record of it) and `1111…` (GET /health, 5 ms, later).
const OTLP: &str = r#"{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"checkout"}}]},"scopeSpans":[{"scope":{"name":"http"},"spans":[{"traceId":"5b8efff798038103d269b633813fc60c","spanId":"eee19b7ec3c1b174","parentSpanId":"","name":"POST /orders","kind":2,"startTimeUnixNano":"1765900000000000000","endTimeUnixNano":"1765900000412000000","attributes":[{"key":"http.route","value":{"stringValue":"/orders"}}],"status":{"code":2,"message":"payment timeout"}},{"traceId":"5b8efff798038103d269b633813fc60c","spanId":"aaa19b7ec3c1b174","parentSpanId":"eee19b7ec3c1b174","name":"charge","kind":3,"startTimeUnixNano":"1765900000100000000","endTimeUnixNano":"1765900000400000000"}]}]}]}
{"resourceLogs":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"checkout"}}]},"scopeLogs":[{"logRecords":[{"timeUnixNano":"1765900000200000000","severityNumber":17,"body":{"stringValue":"payment slow"},"traceId":"5b8efff798038103d269b633813fc60c","spanId":"aaa19b7ec3c1b174"}]}]}]}
{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"health"}}]},"scopeSpans":[{"scope":{"name":"http"},"spans":[{"traceId":"11111111111111111111111111111111","spanId":"2222222222222222","parentSpanId":"","name":"GET /health","kind":2,"startTimeUnixNano":"1765900001000000000","endTimeUnixNano":"1765900001005000000"}]}]}]}
"#;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn has_part(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.contains(t))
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
    config.viewport = Size { width: Points(1600.0), height: Points(1100.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    app
}

#[test]
fn the_traces_tab_lists_draws_and_links_the_traces_of_a_log_space() {
    let root = std::env::temp_dir().join(format!("log_nsh_otel_tab_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    let log = root.join("otel.jsonl");
    std::fs::write(&log, OTLP).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    log_nsh::set_open_path(Some(log.clone()));
    let mut app = start();
    wait_until(&mut app, "read", |a| has(a, "3 lines"));

    // "Log Space có span": the group is there, a tab beside the others.
    app.press("id:bottom-view").unwrap();
    wait_until(&mut app, "the group", |a| shows(a, "bv-tab-otel"));
    assert!(shows(&app, "bv-tab-insp"), "{:?}", texts(&app));
    app.press("id:bv-tab-otel").unwrap();
    wait_until(&mut app, "the traces", |a| shows(a, "otel-trace-1"));
    assert!(has(&app, "2 traces"), "{:?}", texts(&app));
    // By start: POST /orders first; it has an error.
    assert!(shows(&app, "otel-trace-error"), "{:?}", texts(&app));

    // "Sắp theo duration": the slowest first.
    app.press("id:otel-sort-duration").unwrap();
    settle(&mut app, 150);
    app.press("id:otel-trace-0").unwrap();
    wait_until(&mut app, "its spans", |a| shows(a, "otel-span-1"));
    assert!(has(&app, "POST /orders") && has(&app, "charge"), "{:?}", texts(&app));
    // "Span lỗi" and "Log trên thanh": the error bar, and the log record's dot on charge.
    assert!(shows(&app, "otel-bar-0") && shows(&app, "otel-log-1-0"), "{:?}", texts(&app));

    // "Lọc theo trace id".
    app.type_text("id:otel-filter", "5b8e").unwrap();
    wait_until(&mut app, "filtered", |a| has(a, "1 trace shown"));
    app.press("id:otel-filter-clear").unwrap();
    wait_until(&mut app, "cleared", |a| has(a, "2 traces"));
    app.type_text("id:otel-filter", "nothing-like-it").unwrap();
    wait_until(&mut app, "no match", |a| shows(a, "otel-no-match"));
    app.press("id:otel-no-match-clear").unwrap();
    wait_until(&mut app, "cleared again", |a| has(a, "2 traces"));

    // "Xem attribute": the root span's details, its attributes read again from its line.
    app.press("id:otel-span-0").unwrap();
    wait_until(&mut app, "details", |a| shows(a, "otel-detail"));
    assert!(has(&app, "http.route") && has(&app, "/orders"), "{:?}", texts(&app));
    assert!(has(&app, "ERROR · payment timeout") && has_part(&app, "100% of the trace"), "{:?}", texts(&app));
    assert!(shows(&app, "otel-open-line"), "{:?}", texts(&app));

    // A row folds: its child goes out of sight.
    app.press("id:otel-fold-0").unwrap();
    wait_until(&mut app, "folded", |a| !shows(a, "otel-span-1"));

    // "Từ dòng log tới span": the log record's line chosen in the Main View
    // shows its span, unfolded to.
    app.press("id:msg-2").unwrap();
    wait_until(&mut app, "the log's span", |a| shows(a, "otel-span-1") && has(a, "aaa19b7ec3c1b174"));
    assert!(has_part(&app, "payment slow"), "its log in the details: {:?}", texts(&app));
}
