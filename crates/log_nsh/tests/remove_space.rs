//! Remove Log Space with Undo, File Views in tabs of their own, and the
//! sidebar's open and closed Log Spaces (headless, `nsh-testing`): a File
//! View opens its own tab, closing it keeps the Log Space's; a Log Space
//! without a tab is fainter; Remove asks nothing and ⌘Z puts the Log Space
//! back at its place with its tabs; a row dragged up moves its Log Space up;
//! a Remote Copy goes once the Undo is gone, unless another Log Space uses
//! it, and is still read when Undo comes first. Its own test binary: no
//! file comes from the command line. Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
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

fn until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..80 {
        if ok(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("{what} never happened: {:?}", texts(app));
}

fn top(app: &Headless, sel: &str) -> f32 {
    app.screen().layout(sel).unwrap().unwrap_or_else(|| panic!("{sel} not shown")).bounds.origin.y.0
}

fn open(app: &mut Headless, what: &str) {
    app.press("id:open-files").unwrap();
    settle(app, 200);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", what).unwrap();
    settle(app, 300);
    app.press("id:pk-open").unwrap();
    settle(app, 1500);
}

fn remove(app: &mut Headless, id: u64) {
    app.right_click(&format!("id:space-{id}")).unwrap();
    settle(app, 100);
    app.choose_menu_item("Remove Log Space").unwrap();
    settle(app, 300);
}

#[test]
fn remove_with_undo_file_view_tabs_and_the_sidebar() {
    let root = std::env::temp_dir().join(format!("log_nsh_remove_space_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("payments");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("api.log"), "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n").unwrap();
    std::fs::write(dir.join("worker.log"), "2026-12-08 10:00:03.000 WARN worker two\n").unwrap();
    // A Remote Copy: a file the app copied from web1 into its data folder.
    let cfg = root.join("cfg");
    let copy = cfg.join("device-copies/web1/app/checkout.log");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::write(&copy, "2026-12-08 11:00:00.000 INFO checkout a\n2026-12-08 11:00:01.000 INFO checkout b\n2026-12-08 11:00:02.000 INFO checkout c\n2026-12-08 11:00:03.000 INFO checkout d\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    // "payments" (two files), then the Remote Copy twice: "checkout.log" and "checkout 2.log".
    open(&mut app, &format!("{}/*.log", dir.display()));
    until(&mut app, "payments", |a| has(a, "3 lines") && shows(a, "id:tab-1"));
    open(&mut app, &copy.display().to_string());
    until(&mut app, "checkout", |a| has(a, "4 lines") && shows(a, "id:tab-2"));
    open(&mut app, &copy.display().to_string());
    // The same file again opens "checkout"; "Make a new one" makes the second.
    until(&mut app, "the existing one", |a| shows(a, "id:toast-action"));
    app.press("id:toast-action").unwrap();
    until(&mut app, "checkout 2", |a| has(a, "checkout 2.log") && shows(a, "id:tab-3"));

    // A file of "payments": a File View in a tab of its own, next to the Log Space's.
    app.press("id:space-1-file-0").unwrap();
    until(&mut app, "api.log alone", |a| shows(a, "id:tab-1-0") && has(a, "2 lines"));
    assert!(shows(&app, "id:tab-1"), "{:?}", texts(&app));
    // The Log Space's row shows its tab again; no new tab.
    app.press("id:space-1").unwrap();
    until(&mut app, "merged", |a| has(a, "3 lines"));
    assert!(shows(&app, "id:tab-1") && shows(&app, "id:tab-1-0") && !shows(&app, "id:tab-1-1"));
    // Closing the File View keeps the Log Space's tab, and its file.
    app.press("id:close-tab-1-0").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:tab-1-0") && shows(&app, "id:tab-1") && shows(&app, "id:space-1-file-0"), "{:?}", texts(&app));
    app.press("id:space-1-file-1").unwrap();
    until(&mut app, "worker.log alone", |a| shows(a, "id:tab-1-1") && (has(a, "1 line") || has(a, "1 lines")));

    // A Log Space without a tab is fainter.
    app.press("id:close-tab-3").unwrap();
    settle(&mut app, 300);
    let opacity = |app: &Headless, id: u64| app.screen().view_style(&format!("id:space-{id}")).unwrap().unwrap().opacity;
    assert!(opacity(&app, 3) < 1.0 && opacity(&app, 1) == 1.0 && opacity(&app, 2) == 1.0, "{:?}", texts(&app));

    // Remove asks nothing: "payments" and its two tabs go, the note offers Undo; its files stay.
    remove(&mut app, 1);
    assert!(!shows(&app, "id:space-ask"), "no question: {:?}", texts(&app));
    assert!(!shows(&app, "id:space-1") && !shows(&app, "id:tab-1") && !shows(&app, "id:tab-1-1"), "{:?}", texts(&app));
    assert!(has(&app, "Removed the Log Space payments — the files stay where they are") && shows(&app, "id:undo"), "{:?}", texts(&app));
    assert!(dir.join("api.log").exists() && dir.join("worker.log").exists());
    // Undo: back at the top of the sidebar, with its tab and File View.
    app.press("id:undo").unwrap();
    until(&mut app, "payments back", |a| shows(a, "id:space-1") && shows(a, "id:tab-1") && shows(a, "id:tab-1-1"));
    assert!(top(&app, "id:space-1") < top(&app, "id:space-2"), "at its place");

    // A row dragged up moves its Log Space up ("payments" shows two files: 78 points).
    app.drag("id:space-2", point(Points(0.0), Points(-60.0)), Default::default()).unwrap();
    settle(&mut app, 300);
    assert!(top(&app, "id:space-2") < top(&app, "id:space-1"), "checkout above payments now: {:?}", texts(&app));

    // "checkout 2" removed and its Undo gone: the copy stays, "checkout" uses it.
    remove(&mut app, 3);
    assert!(!shows(&app, "id:space-3"));
    settle(&mut app, 6500);
    assert!(copy.exists(), "shared with checkout");

    // "checkout" removed, then Undo before the note goes: still read from its copy.
    remove(&mut app, 2);
    assert!(!shows(&app, "id:space-2") && copy.exists());
    app.press("id:undo").unwrap();
    until(&mut app, "checkout back", |a| shows(a, "id:space-2") && shows(a, "id:tab-2"));
    app.press("id:close-tab-2").unwrap();
    settle(&mut app, 300);
    app.press("id:space-2").unwrap();
    until(&mut app, "read again", |a| has(a, "4 lines") && shows(a, "id:tab-2"));

    // Removed again, and its Undo gone: no Log Space uses the copy now, so it goes.
    remove(&mut app, 2);
    settle(&mut app, 6500);
    assert!(!shows(&app, "id:undo"), "{:?}", texts(&app));
    assert!(!copy.exists(), "the copy no Log Space uses is cleared");
    assert!(cfg.join("device-copies").exists(), "the copies folder stays");
    assert!(dir.join("api.log").exists(), "the files of payments are not touched");

    let _ = std::fs::remove_dir_all(&root);
}
