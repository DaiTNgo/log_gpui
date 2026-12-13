//! What another line chosen draws again (headless, `nsh-testing`): only the
//! row left and the row chosen, in the Main View and in the Focus Pane; and
//! the rows on screen drawn again read nothing and work out no Syntax Color
//! again (`log_nsh::probe`). Its own
//! test binary (one test: `LOG_NSH_CONFIG_DIR` is the process's). Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::collections::BTreeSet;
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
    for _ in 0..60 {
        if ok(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("{what}: {:?}", texts(app));
}

fn set(v: &[usize]) -> BTreeSet<usize> {
    v.iter().copied().collect()
}

#[test]
fn another_line_chosen_draws_two_rows_and_reads_nothing() {
    let root = std::env::temp_dir().join(format!("log_nsh_row_redraws_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("rows.log");
    let log: String = (0..80).map(|i| format!("2026-12-08 10:{:02}:{:02}.000 INFO api line {i}\n", i / 60, i % 60)).collect();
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

    // The Focus Pane lists every line (Search "line" passes them all); it
    // stays at its end, the Main View at its start: lines 54 to 73 are in both.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    app.clear("id:search").unwrap();
    app.type_text("id:search", "line").unwrap();
    wait_until(&mut app, "Focus Pane lists", |a| shows(a, "fp-row-56") && shows(a, "fp-row-70"));

    // A line chosen in the Main View.
    app.press("id:row-55").unwrap();
    settle(&mut app, 300);
    log_nsh::probe::take();

    // Another one: the row left and the row chosen are built again, and
    // nothing is read. (The Focus Pane scrolls to the line chosen in the
    // view, so it builds the rows that come in sight: not counted here.)
    app.press("id:row-60").unwrap();
    settle(&mut app, 300);
    let c = log_nsh::probe::take();
    assert_eq!(set(&c.main_rows), set(&[55, 60]), "Main View rows built: {:?}", c.main_rows);
    assert_eq!(c.parsed, 0, "rows read");
    assert_eq!(c.row_syntax, 0, "rows tokenized again");

    // In the Focus Pane, a line chosen there, then another (lines 66 and 67:
    // rows 65, 66). The pane stays where it is; the view goes to the line,
    // so it is not counted here.
    assert!(shows(&app, "fp-row-66") && shows(&app, "fp-row-67"));
    app.press("id:fp-row-66").unwrap();
    settle(&mut app, 300);
    log_nsh::probe::take();
    app.press("id:fp-row-67").unwrap();
    settle(&mut app, 300);
    let c = log_nsh::probe::take();
    assert_eq!(set(&c.focus_rows), set(&[65, 66]), "Focus Pane rows built: {:?}", c.focus_rows);
    assert_eq!(c.row_syntax, 0, "rows tokenized again");

    // Every row on screen drawn again (Search's paint changes, its lines
    // stay): nothing is read.
    app.type_text("id:search", " ").unwrap();
    settle(&mut app, 600);
    let c = log_nsh::probe::take();
    assert!(c.main_rows.len() >= 20, "Main View drawn again: {:?}", c.main_rows);
    assert!(c.focus_rows.len() >= 5, "Focus Pane drawn again: {:?}", c.focus_rows);
    assert_eq!(c.parsed, 0, "rows read for a redraw");
    assert_eq!(c.row_syntax, 0, "rows tokenized again for a redraw");

    // A Bookmark's note typed: no row of the Main View or the Focus Pane is
    // built again (the rows read the Bookmarks through memos the note is not in).
    app.press("id:gutter-5").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    app.press_key("mod+shift+b").unwrap();
    wait_until(&mut app, "the card", |a| shows(a, "bm-1-note"));
    settle(&mut app, 300);
    log_nsh::probe::take();
    app.type_text("id:bm-1-note", "why").unwrap();
    settle(&mut app, 300);
    let c = log_nsh::probe::take();
    assert!(c.main_rows.is_empty(), "Main View rows built for a note: {:?}", c.main_rows);
    assert!(c.focus_rows.is_empty(), "Focus Pane rows built for a note: {:?}", c.focus_rows);
    // The note is kept, and ⌘Z… is not needed: the card still shows it after a redraw.
    assert!(shows(&app, "bm-card-1"));
    let _ = std::fs::remove_dir_all(&root);
}
