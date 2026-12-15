//! Exports off the UI thread, and a large Bookmark virtualized (headless,
//! `nsh-testing`): a Focus Tab's Export lines… and the Bookmarks' Export…
//! (one name: its Markdown) write their files from a thread of the
//! blocking pool, not the UI thread (`log_nsh::probe::take_exports`); "Bookmark
//! all lines" of 300 lines makes a card whose lines out of sight are not
//! built. Its own test binary (one test: `LOG_NSH_CONFIG_DIR` is the
//! process's).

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

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn wait_until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..100 {
        if ok(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("{what}: {:?}", texts(app));
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

#[test]
fn exports_are_written_off_the_ui_thread_and_a_large_bookmark_is_virtualized() {
    let root = std::env::temp_dir().join(format!("log_nsh_exports_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("big.log");
    let log: String = (0..300).map(|i| format!("2026-12-08 10:{:02}:{:02}.000 INFO api line {i}\n", i / 60, i % 60)).collect();
    std::fs::write(&path, log).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    wait_until(&mut app, "rows", |a| shows(a, "row-0"));

    // A Focus Tab of every line ("line" matches them all).
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    app.clear("id:search").unwrap();
    app.type_text("id:search", "line").unwrap();
    wait_until(&mut app, "Focus Pane lists", |a| shows(a, "focus-tab-1"));
    settle(&mut app, 300);
    log_nsh::probe::take_exports();

    // Export lines… of the tab: the file has its 300 lines, written off the UI thread.
    let focus = root.join("focus.log");
    app.on_pick_save_path(Some(focus.clone())).unwrap();
    app.right_click("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Export lines…").unwrap();
    wait_until(&mut app, "the tab's lines saved", |_| read(&focus).lines().count() == 300);
    assert!(read(&focus).starts_with("2026-12-08 10:00:00.000 INFO api line 0\n"));
    assert_eq!(log_nsh::probe::take_exports(), vec![true], "written off the UI thread");

    // Bookmark all lines: one card of 300 lines; only those in sight are built.
    app.right_click("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Bookmark all lines").unwrap();
    settle(&mut app, 200);
    app.press_key("mod+shift+b").unwrap();
    wait_until(&mut app, "the card", |a| shows(a, "bm-1-line-1"));
    settle(&mut app, 300);
    assert!(shows(&app, "bm-card-1") && !shows(&app, "bm-1-line-300"), "the last line is out of sight: {:?}", texts(&app));

    // The Bookmarks' Export…: one name; its Markdown has a step and the 300
    // lines whole, written off the UI thread.
    let picked = root.join("bookmarks");
    let md = root.join("bookmarks.md");
    app.on_pick_save_path(Some(picked)).unwrap();
    app.press("id:bm-more").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Export…").unwrap();
    wait_until(&mut app, "the Markdown saved", |_| read(&md).contains("api line 299\n```"));
    assert!(read(&md).contains("## Step 1 · big.log : 1–300"), "{}", read(&md));
    assert_eq!(log_nsh::probe::take_exports(), vec![true], "written off the UI thread");
    // The headless engine draws no image: the Markdown is written all the same, with no link to
    // a picture that is not there, and the status bar says so.
    assert!(!read(&md).contains("!["), "{}", read(&md));
    assert!(!root.join("bookmarks-1.png").exists());
    wait_until(&mut app, "the status says no picture", |a| texts(a).iter().any(|t| t.contains("no picture could be drawn")));

    // A name typed with .md keeps that name: no `.md.md`, and no lines alone.
    let typed = root.join("typed.md");
    app.on_pick_save_path(Some(typed.clone())).unwrap();
    app.press("id:bm-more").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Export…").unwrap();
    wait_until(&mut app, "the typed name saved", |_| read(&typed).contains("api line 299\n```"));
    assert!(!root.join("typed.md.md").exists());
    assert_eq!(log_nsh::probe::take_exports(), vec![true]);
    let _ = std::fs::remove_dir_all(&root);
}
