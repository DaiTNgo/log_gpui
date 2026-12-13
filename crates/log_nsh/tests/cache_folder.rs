//! The cache folder apart from the config folder (headless, `nsh-testing`):
//! a Remote Copy made while both were one folder is moved to the cache
//! folder at the next start, its Static Log Space opens and reads it there,
//! `spaces.json` stays in the config folder with the new path, a file of
//! the Device copies folder in the cache folder is a Remote Copy, and
//! removing the Log Space clears its copy in the cache folder. Its own test
//! binary (one test: the two variables are the process's). Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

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

fn until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..80 {
        if ok(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("{what} never happened: {:?}", texts(app));
}

fn start() -> Headless {
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);
    app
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

fn saved(cfg: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(cfg.join("spaces.json")).unwrap()).unwrap()
}

#[test]
fn an_old_remote_copy_moves_to_the_cache_folder_and_its_log_space_still_opens() {
    let root = std::env::temp_dir().join(format!("log_nsh_cache_folder_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let root = { std::fs::create_dir_all(&root).unwrap(); std::fs::canonicalize(&root).unwrap() };
    let (cfg, cache) = (root.join("cfg"), root.join("cache"));
    // Before the change: one folder, the copy of web1's file in it.
    let old = cfg.join("device-copies/web1/app/checkout.log");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, "2026-12-08 11:00:00.000 INFO checkout a\n2026-12-08 11:00:01.000 INFO checkout b\n2026-12-08 11:00:02.000 INFO checkout c\n2026-12-08 11:00:03.000 INFO checkout d\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    unsafe { std::env::remove_var("LOG_NSH_CACHE_DIR") };

    let mut app = start();
    open(&mut app, &old.display().to_string());
    until(&mut app, "checkout", |a| has(a, "4 lines") && shows(a, "id:tab-1"));
    settle(&mut app, 900);
    // With the config variable alone, both folders are it: nothing moved.
    assert!(old.exists() && !cache.exists());
    let v = saved(&cfg);
    assert_eq!(v["spaces"][0]["sources"][0]["RemoteCopy"]["data_path"], old.display().to_string(), "{v}");
    drop(app);

    // After it: the cache folder is another one.
    // SAFETY: no engine runs now; the only test of this binary.
    unsafe { std::env::set_var("LOG_NSH_CACHE_DIR", &cache) };
    let new = cache.join("device-copies/web1/app/checkout.log");
    let mut app = start();
    until(&mut app, "checkout read again", |a| has(a, "4 lines") && shows(a, "id:space-1") && shows(a, "id:tab-1"));
    assert!(new.exists() && !old.exists() && !cfg.join("device-copies").exists(), "the copy moved");
    assert!(cfg.join("spaces.json").exists() && !cache.join("spaces.json").exists(), "the saved Log Spaces stay in the config folder");

    // A file of the Device copies folder, now in the cache folder, is a Remote Copy.
    let other = cache.join("device-copies/web2/var/jobs.log");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, "2026-12-08 12:00:00.000 INFO jobs a\n2026-12-08 12:00:01.000 INFO jobs b\n").unwrap();
    open(&mut app, &other.display().to_string());
    until(&mut app, "jobs", |a| has(a, "2 lines") && shows(a, "id:tab-2"));
    settle(&mut app, 900);
    let v = saved(&cfg);
    assert_eq!(v["spaces"][0]["sources"][0]["RemoteCopy"]["data_path"], new.display().to_string(), "the saved path followed: {v}");
    assert_eq!(v["spaces"][1]["sources"][0]["RemoteCopy"]["device"], "web2", "{v}");
    assert_eq!(v["spaces"][1]["sources"][0]["RemoteCopy"]["path"], "/var/jobs.log", "{v}");

    // "checkout" removed and its Undo gone: its copy in the cache folder goes, the other stays.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Remove Log Space").unwrap();
    settle(&mut app, 6800);
    assert!(!shows(&app, "id:undo"), "{:?}", texts(&app));
    assert!(!new.exists(), "the copy no Log Space uses is cleared");
    assert!(other.exists() && cache.join("device-copies").exists());
    assert!(cfg.join("spaces.json").exists() && !cfg.join("device-copies").exists() && !cfg.join("archive-cache").exists());

    let _ = std::fs::remove_dir_all(&root);
}
