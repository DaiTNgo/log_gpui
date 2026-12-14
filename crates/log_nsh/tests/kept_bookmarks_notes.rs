//! A Bookmark's Note and the Log Space it is kept in (headless,
//! `nsh-testing`): a Note typed twice in a row with the Log Space read again
//! between (files added) keeps both, in the Bookmark and in `spaces.json`
//! (written with the tab still open); Remove Log Space then Undo brings the
//! Bookmark back with its Note. Its own test binary: the config folder and
//! the open path are per process. Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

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

fn open(app: &mut Headless, what: &str) {
    app.press("id:open-files").unwrap();
    settle(app, 200);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", what).unwrap();
    settle(app, 300);
    app.press("id:pk-open").unwrap();
    settle(app, 1500);
}

/// "Add files…" on the row of Log Space 1.
fn add_file(app: &mut Headless, file: &Path) {
    app.right_click("id:space-1").unwrap();
    settle(app, 100);
    app.choose_menu_item("Add files…").unwrap();
    settle(app, 200);
    app.type_text("id:pk-input", &file.display().to_string()).unwrap();
    settle(app, 300);
    app.submit("id:pk-input").unwrap();
    settle(app, 1500);
}

fn note(app: &Headless) -> Option<String> {
    app.screen().input_text("id:bm-1-note").ok().flatten().map(str::to_string)
}

/// The Bookmarks of the first Log Space in `spaces.json`, as (list, note).
fn written(cfg: &Path) -> Vec<(u64, String)> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("spaces.json")).unwrap()).unwrap();
    v["spaces"][0]["bookmarks"].as_array().unwrap().iter().map(|b| (b["list"].as_u64().unwrap(), b["note"].as_str().unwrap().to_string())).collect()
}

fn lines(n: usize, word: &str) -> String {
    (0..n).map(|i| format!("2026-12-08 10:00:{:02}.000 INFO {word} line {i}\n", i + 1)).collect()
}

#[test]
fn a_note_typed_twice_across_a_reread_and_remove_with_undo_keep_the_bookmark_and_its_note() {
    let root = std::env::temp_dir().join(format!("log_nsh_kept_notes_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("pay")).unwrap();
    std::fs::create_dir_all(root.join("more")).unwrap();
    std::fs::write(root.join("pay/api.log"), lines(2, "api")).unwrap();
    std::fs::write(root.join("pay/worker.log"), "2026-12-08 10:00:05.000 WARN worker late\n").unwrap();
    std::fs::write(root.join("more/extra.log"), lines(2, "extra")).unwrap();
    std::fs::write(root.join("more/extra2.log"), lines(1, "extra2")).unwrap();
    let cfg = root.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    // "pay" (two files, 3 lines) with a Bookmark on its second row and a first Note.
    open(&mut app, &format!("{}/*.log", root.join("pay").display()));
    until(&mut app, "pay", |a| has(a, "3 lines") && shows(a, "id:tab-1"));
    if !shows(&app, "id:fp-bookmarks") {
        app.press_key("mod+shift+b").unwrap();
        settle(&mut app, 200);
    }
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 200);
    app.press("id:gutter-2").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1"), "{:?}", texts(&app));
    app.type_text("id:bm-1-note", "first").unwrap();
    settle(&mut app, 200);

    // (c) The Log Space is read again with a file added: the Note comes back; typed on, read again, typed on.
    add_file(&mut app, &root.join("more/extra.log"));
    until(&mut app, "5 lines", |a| has(a, "5 lines"));
    assert!(shows(&app, "id:bm-card-1"), "{:?}", texts(&app));
    assert_eq!(note(&app).as_deref(), Some("first"), "after the first reread: {:?}", texts(&app));
    app.type_text("id:bm-1-note", " second").unwrap();
    settle(&mut app, 200);
    add_file(&mut app, &root.join("more/extra2.log"));
    until(&mut app, "6 lines", |a| has(a, "6 lines"));
    assert_eq!(note(&app).as_deref(), Some("first second"), "after the second reread: {:?}", texts(&app));
    app.type_text("id:bm-1-note", " third").unwrap();
    settle(&mut app, 200);

    // (a) Written with the tab still open: the Bookmark has the whole Note.
    settle(&mut app, 900);
    assert_eq!(written(&cfg), vec![(1, "first second third".to_string())]);

    // (b) Remove Log Space, then Undo: the Bookmark is back with its Note.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Remove Log Space").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:space-1") && shows(&app, "id:undo"), "{:?}", texts(&app));
    app.press("id:undo").unwrap();
    until(&mut app, "pay back", |a| shows(a, "id:space-1") && shows(a, "id:tab-1"));
    settle(&mut app, 500);
    if !shows(&app, "id:fp-bookmarks") {
        app.press_key("mod+shift+b").unwrap();
        settle(&mut app, 300);
    }
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:bm-card-1") && !shows(&app, "id:bm-card-2"), "{:?}", texts(&app));
    assert_eq!(note(&app).as_deref(), Some("first second third"), "after Undo: {:?}", texts(&app));
    // And it is kept again from there: the file written after Undo holds it.
    settle(&mut app, 900);
    assert_eq!(written(&cfg), vec![(1, "first second third".to_string())]);

    let _ = std::fs::remove_dir_all(&root);
}
