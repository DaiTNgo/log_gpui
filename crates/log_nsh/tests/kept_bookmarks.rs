//! Bookmarks kept with their Log Space (headless, `nsh-testing`): those of
//! `bookmarks.tsv` (where an older app kept them by file) move once into the
//! Static Log Space of their files, each in its list, and the file becomes
//! `bookmarks.tsv.migrated`; a Bookmark made then is there again when the
//! Log Space's tab is closed and opened again. Its own test binary: the
//! config folder and the open path are per process. Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:02.000 WARN api slow request\n\
2026-12-08 10:00:03.000 ERROR api first failure\n";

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

fn start(log: &Path) -> Headless {
    log_nsh::set_open_path(Some(log.to_path_buf()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "3 lines"), "{:?}", texts(&app));
    app
}

/// Shows the Bookmarks list `list` (1: "Bookmarks") in the Bottom View.
fn bookmarks_list(app: &mut Headless, list: u32) {
    if !shows(app, "id:fp-bookmarks") {
        app.press_key("mod+shift+b").unwrap();
        settle(app, 200);
    }
    app.press(if list == 1 { "id:fp-bookmarks".to_string() } else { format!("id:fp-bookmarks-{list}") }.as_str()).unwrap();
    settle(app, 200);
}

fn card_with(app: &Headless, n: usize, text: &str) -> bool {
    shows(app, &format!("id:bm-card-{n}")) && texts(app).iter().any(|t| t.contains(text))
}

#[test]
fn bookmarks_tsv_moves_into_its_log_space_once_and_bookmarks_stay_with_it() {
    let root = std::env::temp_dir().join(format!("log_nsh_kept_bm_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let log = root.join("api.log");
    std::fs::write(&log, LOG).unwrap();
    let cfg = root.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    // As the app before kept them: line 1 in Bookmarks, line 3 in Bookmarks 2.
    let file = format!("file\t{}\n", log.display());
    let old = format!("bookmark\t1\t\n{file}line\t0\t0\nbookmark\t2\t\n{file}line\t0\t2\n");
    std::fs::write(cfg.join("bookmarks.tsv"), &old).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };

    let mut app = start(&log);
    // Both are in the Log Space of api.log, each in its list.
    bookmarks_list(&mut app, 1);
    assert!(card_with(&app, 1, "api starting") && !shows(&app, "id:bm-card-2"), "list 1: {:?}", texts(&app));
    bookmarks_list(&mut app, 2);
    assert!(card_with(&app, 1, "api first failure"), "list 2: {:?}", texts(&app));
    // Moved once: the file is renamed, not read again.
    assert!(!cfg.join("bookmarks.tsv").exists(), "bookmarks.tsv renamed");
    assert_eq!(std::fs::read_to_string(cfg.join("bookmarks.tsv.migrated")).unwrap_or_default(), old);

    // A new Bookmark in Bookmarks: line 2.
    bookmarks_list(&mut app, 1);
    app.press("id:gutter-2").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(card_with(&app, 2, "api slow request"), "{:?}", texts(&app));

    // A note typed on it (each letter is a change of the Bookmarks).
    app.type_text("id:bm-2-note", "slow on purpose").unwrap();
    settle(&mut app, 200);

    // The file written meanwhile (quit saves the same way, `save_now`) holds it with its note,
    // though the tab is still open: a Note letter writes no `w.spaces`, the save folds it in.
    settle(&mut app, 900);
    let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("spaces.json")).unwrap()).unwrap();
    let mut notes: Vec<(u64, String)> = written["spaces"][0]["bookmarks"].as_array().unwrap().iter().map(|b| (b["list"].as_u64().unwrap(), b["note"].as_str().unwrap().to_string())).collect();
    notes.sort();
    assert_eq!(notes, vec![(1, String::new()), (1, "slow on purpose".to_string()), (2, String::new())], "spaces.json: {written}");

    // The tab closed and the Log Space opened again from the sidebar: all three are there.
    app.press("id:close-tab-1").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:tab-1"), "{:?}", texts(&app));
    app.press("id:space-1").unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "3 lines"), "{:?}", texts(&app));
    bookmarks_list(&mut app, 1);
    assert!(card_with(&app, 1, "api starting") && card_with(&app, 2, "api slow request"), "list 1 again: {:?}", texts(&app));
    // The note went with it: the entry holds the Bookmarks as kept when the tab closed.
    assert_eq!(app.screen().input_text("id:bm-2-note").ok().flatten(), Some("slow on purpose"), "{:?}", texts(&app));
    bookmarks_list(&mut app, 2);
    assert!(card_with(&app, 1, "api first failure") && !shows(&app, "id:bm-card-2"), "list 2 again: {:?}", texts(&app));
    assert!(!cfg.join("bookmarks.tsv").exists(), "nothing writes bookmarks.tsv");

    let _ = std::fs::remove_dir_all(&root);
}
