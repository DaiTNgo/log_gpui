//! The values of a Filter column (headless, `nsh-testing`): a checkbox and
//! text each, no count, the most frequent first, the same list and order
//! whatever another column's condition; a column with more than 1000 values
//! is listed dimmed with "too many values" and cannot be added. Its own test
//! binary (the open path is one per process). Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::fmt::Write as _;
use std::time::Duration;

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

/// The texts that are only a number, sorted.
fn numbers(app: &Headless) -> Vec<String> {
    let mut v: Vec<String> = texts(app).into_iter().filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == ' ')).collect();
    v.sort();
    v
}

fn y(app: &Headless, id: &str) -> f32 {
    app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} not shown")).bounds.origin.y.0
}

/// The values of MODULE, top to bottom.
fn module_order(app: &Headless) -> Vec<&'static str> {
    let mut v: Vec<(&'static str, f32)> = ["api", "db", "auth"].into_iter().filter(|m| shows(app, &format!("fval-module-{m}"))).map(|m| (m, y(app, &format!("fval-module-{m}")))).collect();
    v.sort_by(|a, b| a.1.total_cmp(&b.1));
    v.into_iter().map(|(m, _)| m).collect()
}

/// 1 200 lines: MODULE api (700), db (400), auth (100, every ERROR); each line its own `req`.
fn log() -> String {
    let mut s = String::new();
    for i in 0..1200 {
        let (module, level) = match i % 12 {
            0 => ("auth", "ERROR"),
            1..=4 => ("db", "INFO"),
            _ => ("api", "INFO"),
        };
        let (m, sec) = (i / 60, i % 60);
        writeln!(s, r#"{{"time":"2026-12-08T10:{m:02}:{sec:02}.000Z","level":"{level}","logger":"{module}","msg":"call {i}","req":"r{i:05}"}}"#).unwrap();
    }
    s
}

#[test]
fn values_have_no_count_keep_their_order_and_a_big_column_cannot_be_added() {
    let root = std::env::temp_dir().join(format!("log_nsh_filter_values_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("calls.log");
    std::fs::write(&path, log()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    wait_until(&mut app, "read", |a| shows(a, "fcol-module") && shows(a, "fcol-level"));

    // MODULE: most frequent first, a checkbox and text each, no number.
    let before = numbers(&app);
    app.press("id:fcol-module").unwrap();
    wait_until(&mut app, "MODULE values", |a| shows(a, "fval-module-auth"));
    println!("MODULE {:?}", texts(&app));
    assert_eq!(module_order(&app), vec!["api", "db", "auth"]);
    assert_eq!(numbers(&app), before, "no count by a value: {:?}", texts(&app));
    for n in ["700", "400", "3 values"] {
        assert!(!has(&app, n), "no count {n:?}: {:?}", texts(&app));
    }

    // LEVEL = ERROR (only auth lines): MODULE still lists the same values in the same order.
    app.press("id:fcol-level").unwrap();
    wait_until(&mut app, "LEVEL values", |a| shows(a, "fval-level-error"));
    app.press("id:fval-level-error").unwrap();
    wait_until(&mut app, "Filter on", |a| shows(a, "filter-clear-all"));
    settle(&mut app, 300);
    assert_eq!(module_order(&app), vec!["api", "db", "auth"], "{:?}", texts(&app));
    for n in ["1 100", "1 condition on", "3 values"] {
        assert!(!has(&app, n), "no count {n:?}: {:?}", texts(&app));
    }

    // + Filter by column: names only; REQ has more than 1000 values: dimmed, "too many values", not added.
    app.press("id:filter-by-column").unwrap();
    wait_until(&mut app, "column picker", |a| shows(a, "fpick-req"));
    println!("PICK {:?}", texts(&app));
    assert!(has(&app, "too many values"), "{:?}", texts(&app));
    assert!(!texts(&app).iter().any(|t| t.ends_with(" values") && t != "too many values" || t.ends_with(" value")), "{:?}", texts(&app));
    app.press("id:fpick-req").unwrap();
    wait_until(&mut app, "says why", |a| has(a, "Too many values to filter (at most 1000). Search for it instead."));
    assert!(!shows(&app, "fcol-req"), "not added: {:?}", texts(&app));
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
