//! The Command Palette (headless, `nsh-testing`): ⌘K and the title bar's
//! button open it, Esc and the backdrop close it, typing keeps the commands
//! with every word, Enter runs the first, Recently used remembers it, a
//! setting's name opens Settings, and in Settings the log's commands hide.
//! Its own test binary (one open path per process).

use nsh_core::element::Root;
use nsh_core::geometry::{Point, Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:03.000 ERROR api first failure\n\
2026-12-08 10:00:05.000 WARN cache miss\n\
2026-12-08 10:00:09.000 ERROR billing charge failed\n";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().matches(sel).unwrap_or(false)
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn typed(app: &mut Headless, q: &str) {
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", q).unwrap();
    settle(app, 150);
}

#[test]
fn opens_filters_runs_remembers_and_closes() {
    let root = std::env::temp_dir().join(format!("log_nsh_palette_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("api.log");
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "4 lines"), "{:?}", texts(&app));

    // ⌘K opens it, empty, with every command and no Recently used yet.
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:palette"), "opened: {:?}", texts(&app));
    assert_eq!(app.screen().input_text("id:pal-input"), Ok(Some("")));
    assert!(has(&app, "ALL COMMANDS") && !has(&app, "RECENTLY USED"), "{:?}", texts(&app));
    assert!(shows(&app, "id:pal-workspace-open") && shows(&app, "id:pal-inspector-toggle"));
    // The list has height: a row is inside the box, not clipped to nothing.
    let layout = |id: &str| app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds;
    let (b, row) = (layout("palette"), layout("pal-workspace-open"));
    assert!(b.size.height.0 > 200.0 && row.size.height.0 > 10.0 && row.origin.y.0 + row.size.height.0 <= b.origin.y.0 + b.size.height.0, "palette {b:?}, row {row:?}");
    assert!(has(&app, "in api.log"), "scope: {:?}", texts(&app));

    // "err" keeps the error commands only.
    typed(&mut app, "err");
    assert!(shows(&app, "id:pal-navigate-next_error") && shows(&app, "id:pal-navigate-prev_error"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:pal-workspace-open"), "{:?}", texts(&app));
    assert!(has(&app, "2 commands"), "{:?}", texts(&app));
    // Letters picked one by one do not match.
    typed(&mut app, "wrap");
    assert!(!shows(&app, "id:pal-workspace-open"));

    // Esc closes it, and the next open starts empty.
    typed(&mut app, "err");
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:palette"), "closed: {:?}", texts(&app));

    // The title bar's ⌘K opens it too; Enter runs the first match: the Bottom View opens on the Inspector.
    assert!(!shows(&app, "id:inspector"));
    app.press("id:palette-button").unwrap();
    settle(&mut app, 200);
    assert_eq!(app.screen().input_text("id:pal-input"), Ok(Some("")), "the field starts empty");
    typed(&mut app, "inspector");
    app.submit("id:pal-input").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:palette"), "running closes it");
    assert!(shows(&app, "id:inspector"), "the Inspector shows");

    // Next Error from a row: line 2 is selected.
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "RECENTLY USED"), "{:?}", texts(&app));
    typed(&mut app, "next error");
    app.press("id:pal-navigate-next_error").unwrap();
    settle(&mut app, 400);
    assert!(has(&app, "2 of 4"), "next error: {:?}", texts(&app));

    // Reopened: Next Error is the newest of Recently used, picked, so Enter runs it again.
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    app.submit("id:pal-input").unwrap();
    settle(&mut app, 400);
    assert!(has(&app, "4 of 4"), "again: {:?}", texts(&app));
    let kept = std::fs::read_to_string(root.join("cfg/palette_recent")).unwrap();
    assert_eq!(kept.lines().collect::<Vec<_>>(), vec!["navigate.next_error", "inspector.toggle"]);

    // The shortcuts the tooltips promise: ⌘J hides the Bottom View, ⌘I shows it on the Inspector, ⌘⌥2 the Columns panel.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:inspector"), "⌘J");
    app.press_key("mod+i").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:inspector"), "⌘I");
    app.press_key("mod+alt+2").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Columns"), "⌘⌥2: {:?}", texts(&app));

    // "density" is no command, but a setting: it opens Settings.
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    typed(&mut app, "density");
    assert!(has(&app, "0 commands · 1 setting"), "{:?}", texts(&app));
    assert!(shows(&app, "id:pal-setting-density") && shows(&app, "id:pal-search-settings"));
    app.press("id:pal-setting-density").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:palette") && shows(&app, "id:page"), "Settings: {:?}", texts(&app));

    // In Settings: the log's commands hide, the others stay.
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "in Settings"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:pal-navigate-next_error") && !shows(&app, "id:pal-inspector-toggle"));
    assert!(shows(&app, "id:pal-workspace-open"));
    assert!(texts(&app).iter().any(|t| t.ends_with("log commands hidden here")), "{:?}", texts(&app));

    // The backdrop closes it.
    app.press_at("id:palette-backdrop", Point { x: Points(5.0), y: Points(5.0) }).unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:palette"));
    let _ = std::fs::remove_dir_all(&root);
}
