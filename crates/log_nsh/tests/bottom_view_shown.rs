//! Whether the Bottom View shows (headless, `nsh-testing`; spec
//! `bottom-view-layout`): hidden when a Log Space opens; shown by itself
//! once, on the first Filter condition or the first Search, and not again
//! once hidden by hand; ⌘J any time, even with no Search and no Filter; kept
//! per Log Space while switching tabs; hidden again when a Log Space is
//! opened again, its Filter put back not counting; ⌘I opens it on the
//! Inspector. Its own test binary: the config folder and the open path are
//! per process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 3 s for `f`.
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

/// The Bottom View shows.
fn bottom(app: &Headless) -> bool {
    shows(app, "id:focus")
}

fn search(app: &mut Headless, q: &str) {
    app.clear("id:search").unwrap();
    app.type_text("id:search", q).unwrap();
    settle(app, 400);
}

fn open(app: &mut Headless, path: &Path) {
    app.press("id:open-files").unwrap();
    settle(app, 200);
    app.type_text("id:pk-input", &path.display().to_string()).unwrap();
    settle(app, 200);
    app.submit("id:pk-input").unwrap();
    settle(app, 1500);
}

#[test]
fn the_bottom_view_shows_when_it_is_needed() {
    let root = std::env::temp_dir().join(format!("log_nsh_bottom_shown_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let payment = root.join("payment.log");
    let auth = root.join("auth.log");
    std::fs::write(
        &payment,
        "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:03.000 INFO api ready\n\
2026-12-08 10:00:05.000 WARN cache miss\n\
2026-12-08 10:00:09.000 ERROR billing charge failed\n\
2026-12-08 10:20:00.000 ERROR billing retry failed\n",
    )
    .unwrap();
    std::fs::write(&auth, "2026-12-08 11:00:01.000 INFO auth login\n2026-12-08 11:00:02.000 INFO auth token\n2026-12-08 11:00:03.000 WARN auth slow\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(payment.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    until(&mut app, "payment read", |a| has(a, "5 lines"));

    // Opened: the Main View has the whole middle; the status bar's button is there.
    assert!(!bottom(&app) && shows(&app, "id:bottom-view"), "{:?}", texts(&app));

    // The first Filter condition shows it, on the Focus Tab.
    app.press("id:fcol-level").unwrap();
    until(&mut app, "LEVEL values", |a| shows(a, "id:fval-level-error"));
    app.press("id:fval-level-error").unwrap();
    until(&mut app, "shown by the Filter", bottom);
    assert!(shows(&app, "id:fp-find"), "on the Focus Tab: {:?}", texts(&app));
    // Hidden with ⌘J, it stays hidden: a Search now does not show it again.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(!bottom(&app));
    search(&mut app, "billing");
    assert!(!bottom(&app), "stays hidden: {:?}", texts(&app));

    // A second Log Space opens hidden; ⌘J shows it with no Search and no Filter.
    open(&mut app, &auth);
    until(&mut app, "auth read", |a| has(a, "3 lines"));
    assert!(!bottom(&app), "{:?}", texts(&app));
    assert!(has(&app, "No conditions — every line shows") && app.screen().input_text("id:search") == Ok(Some("")), "{:?}", texts(&app));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(bottom(&app), "⌘J with nothing set: {:?}", texts(&app));

    // Each Log Space keeps whether it shows while switching tabs.
    app.press("id:tab-1").unwrap();
    until(&mut app, "payment again", |a| has(a, "2 of 5") || has(a, "5 lines") || app_search_is(a, "billing"));
    settle(&mut app, 200);
    assert!(!bottom(&app), "payment's is hidden: {:?}", texts(&app));
    app.press("id:tab-2").unwrap();
    until(&mut app, "auth again", |a| has(a, "3 lines"));
    assert!(bottom(&app), "auth's still shows: {:?}", texts(&app));

    // ⌘I opens the hidden Bottom View on the Inspector.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(!bottom(&app));
    app.press_key("mod+i").unwrap();
    settle(&mut app, 200);
    assert!(bottom(&app) && shows(&app, "id:inspector"), "⌘I: {:?}", texts(&app));

    // Payment opened again: hidden, its Filter put back does not show it;
    // the first Search does, on the Focus Tab.
    app.press("id:close-tab-1").unwrap();
    settle(&mut app, 200);
    app.press("id:space-1").unwrap();
    until(&mut app, "payment opened again", |a| has(a, "5 lines") && shows(a, "id:filter-clear-all"));
    settle(&mut app, 500);
    assert!(!bottom(&app), "the Filter put back: {:?}", texts(&app));
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("")), "Search is not kept");
    search(&mut app, "charge");
    until(&mut app, "shown by the Search", bottom);
    assert!(shows(&app, "id:fp-find"), "on the Focus Tab: {:?}", texts(&app));
    // Once only: hidden by hand, another Search leaves it hidden.
    app.press("id:bottom-view").unwrap();
    settle(&mut app, 150);
    assert!(!bottom(&app));
    search(&mut app, "");
    search(&mut app, "retry");
    assert!(!bottom(&app), "{:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}

fn app_search_is(app: &Headless, q: &str) -> bool {
    app.screen().input_text("id:search") == Ok(Some(q))
}
