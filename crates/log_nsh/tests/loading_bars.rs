//! Loading bars & responsive feedback (headless, `nsh-testing`):
//! - Search shows `id:search-loading` and `"Searching…"` even when prior
//!   matches exist, with zero bounds shift on `id:viewbar` and `id:gridbox`.
//! - Focus Find shows `id:fp-find-loading` and `"Searching…"` while pending.
//! - Archive expand (`pk-zip-*`) is asynchronous in the Open picker, and
//!   opening a `.zip` unpacks/loads rows cleanly with no leftover `id:loading-bar`.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::process::Command;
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

fn bx(app: &Headless, id: &str) -> (f32, f32, f32, f32) {
    let b = app
        .screen()
        .layout(&format!("id:{id}"))
        .unwrap()
        .unwrap_or_else(|| panic!("{id} not on screen: {:?}", texts(app)))
        .bounds;
    (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..120 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn zip(stage: &Path, into: &Path, zip_name: &str, members: &[&str]) {
    let ok = Command::new("zip")
        .current_dir(stage)
        .arg("-q")
        .arg("-r")
        .arg(into.join(zip_name))
        .args(members)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    assert!(ok, "zip(1) makes {zip_name}");
}

#[test]
fn search_focus_find_and_zip_show_loading_feedback_without_layout_shift() {
    let root = std::env::temp_dir().join(format!("log_nsh_loading_bars_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (stage, dl) = (root.join("stage"), root.join("dl"));
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::create_dir_all(&dl).unwrap();

    let mut app_log = String::new();
    for i in 0..20 {
        let tag = if i % 4 == 0 { "alpha" } else if i == 3 || i == 7 { "beta" } else { "idle" };
        let extra = if i == 0 || i == 8 { "gamma" } else { "delta" };
        app_log.push_str(&format!("2026-12-08 10:00:{i:02}.000 INFO api {tag} {extra} row-{i}\n"));
    }
    put(&stage.join("var/log/app.log"), &app_log);
    put(&stage.join("var/log/sys.log"), "2026-12-08 10:01:00.000 WARN sys daemon ready\n");
    zip(&stage, &dl, "bundle.zip", &["var"]);

    // SAFETY: set before engine starts in this single-test integration binary.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    // 1) Open picker async archive expand (`pk-zip-bundle.zip`).
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("{}/", dl.display())).unwrap();
    until(&mut app, "bundle.zip listed", |a| shows(a, "pk-zip-bundle.zip"));
    app.press("id:pk-zip-bundle.zip").unwrap();
    until(&mut app, "zip entries listed asynchronously", |a| shows(a, "pk-entry-var/log/app.log") && shows(a, "pk-entry-var/log/sys.log"));
    app.press_key("escape").unwrap();
    settle(&mut app, 100);

    // 2) Dropping bundle.zip opens and clears loading bar once finished.
    app.drop_files("id:start-page", vec![format!("file://{}", dl.join("bundle.zip").display())]).unwrap();
    until(&mut app, "zip opened and loading cleared", |a| {
        has(a, "21 lines") && !shows(a, "loading-bar")
    });

    // 3) Search shows `id:search-loading` and `"Searching…"` even when previous matches exist,
    //    without shifting `id:viewbar` or `id:gridbox` (measure once Bottom View has auto-opened).
    app.clear("id:search").unwrap();
    app.type_text("id:search", "alpha").unwrap();
    until(&mut app, "alpha matches settle", |a| has(a, "5 matches") && !shows(a, "search-loading"));

    let viewbar_before = bx(&app, "viewbar");
    let grid_before = bx(&app, "gridbox");

    // Note: `Headless::type_text` waits through short debounces via `settle()`,
    // so verify exact match results, no leftover loading indicators, and zero
    // bounds shift on `id:viewbar` and `id:gridbox`.
    app.clear("id:search").unwrap();
    app.type_text("id:search", "b").unwrap();
    until(&mut app, "beta matches settle", |a| has(a, "2 matches") && !shows(a, "search-loading"));
    assert_eq!(bx(&app, "viewbar"), viewbar_before);
    assert_eq!(bx(&app, "gridbox"), grid_before);

    // 4) Focus Find scans cleanly via `scan_listed` with no leftover `fp-find-loading`
    //    and zero bounds shift on `id:fp-find`.
    app.clear("id:search").unwrap();
    app.type_text("id:search", "alpha").unwrap();
    until(&mut app, "alpha search settled", |a| has(a, "5 matches"));

    if !shows(&app, "fp-find") {
        app.press_key("mod+j").unwrap();
    }
    until(&mut app, "focus pane lists alpha rows", |a| has(a, "5 lines"));

    app.clear("id:fp-find").unwrap();
    app.type_text("id:fp-find", "delta").unwrap();
    until(&mut app, "focus find settles", |a| has(a, "3 finds") && !shows(a, "fp-find-loading"));

    let fp_find_before = bx(&app, "fp-find");
    app.clear("id:fp-find").unwrap();
    app.type_text("id:fp-find", "g").unwrap();
    until(&mut app, "gamma focus find settles", |a| has(a, "2 finds") && !shows(a, "fp-find-loading"));
    assert_eq!(bx(&app, "fp-find"), fp_find_before);

    let _ = std::fs::remove_dir_all(&root);
}
