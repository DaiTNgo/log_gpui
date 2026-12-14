//! No layout shift in the Bottom View (headless, `nsh-testing`; tickets 12,
//! 13, 19): a box keeps its bounds when the state beside it changes. The
//! Bookmarks list filling (Copy and ⋯ always there), "+ Add lines" on and off
//! (the "Adding to" strip lies over the rows; the button keeps its width), a
//! list renamed (the field over its name), a second Focus Tab (the first keeps
//! its number and its × slot), the Find count ticking (the arrows before it),
//! and the Inspector's "file · line" growing (Pretty holds still). Its own
//! test binary (the open path is one per process). Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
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

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// The bounds of the first view with test id `id` in the window (a Bookmark card is one view per row
/// of its list, each `bm-card-{k}`; its first is the card's head): x, y, width, height.
fn first_bx(app: &Headless, id: &str) -> (f32, f32, f32, f32) {
    let nodes = app.screen().layout_nodes();
    let b = nodes
        .iter()
        .filter(|n| n.test_id.as_deref() == Some(id))
        .map(|n| n.bounds)
        .min_by(|a, b| a.origin.y.0.total_cmp(&b.origin.y.0))
        .unwrap_or_else(|| panic!("{id} not on screen: {:?}", texts(app)));
    (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
}

/// The bounds of view `id` in the window: x, y, width, height.
fn bx(app: &Headless, id: &str) -> (f32, f32, f32, f32) {
    let b = app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} not on screen: {:?}", texts(app))).bounds;
    (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
}

#[test]
fn the_bottom_view_holds_still() {
    let root = std::env::temp_dir().join(format!("log_nsh_no_shift_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut log = String::new();
    for i in 1..=12 {
        log.push_str(&format!("2026-12-08 10:00:{i:02}.000 INFO api step {i}\n"));
    }
    let path = root.join("api.log");
    std::fs::write(&path, log).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "12 lines"), "{:?}", texts(&app));

    // ---- 12 row 2: the Bookmarks list going from empty to not: Copy and ⋯
    // are there all along, so the Inspector's box after them holds still.
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "bm-empty") && shows(&app, "bm-copy") && shows(&app, "bm-more"), "{:?}", texts(&app));
    let insp = bx(&app, "bv-group-insp");
    app.press("id:gutter-2").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "bm-card-1"), "{:?}", texts(&app));
    assert_eq!(bx(&app, "bv-group-insp"), insp, "a bookmark made: the row holds still");

    // ---- 13 rows 1 and 3: "+ Add lines" on and off. The strip lies over the
    // rows: the card, its button and the Column Header stay where they are.
    let (card, target, header) = (first_bx(&app, "bm-card-1"), bx(&app, "bm-1-target"), bx(&app, "columns"));
    app.press("id:bm-1-target").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "target-strip") && shows(&app, "fp-target-strip") && has(&app, "Adding here"), "{:?}", texts(&app));
    assert_eq!(first_bx(&app, "bm-card-1"), card, "the card holds still");
    assert_eq!(bx(&app, "bm-1-target"), target, "\"Adding here\" is as wide as \"+ Add lines\"");
    assert_eq!(bx(&app, "columns"), header, "the Main View's rows hold still");
    app.press_key("escape").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "target-strip"), "Esc ends it: {:?}", texts(&app));
    assert_eq!(first_bx(&app, "bm-card-1"), card);

    // ---- 12 row 7: a list renamed: the field lies over its name.
    app.press("id:new-bookmarks").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Bookmarks 2"), "{:?}", texts(&app));
    let (tab2, insp) = (bx(&app, "fp-bookmarks-2"), bx(&app, "bv-group-insp"));
    app.press("id:fp-bookmarks-2").unwrap();
    app.press("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "fp-bookmarks-2-rename"), "double click: {:?}", texts(&app));
    assert_eq!(bx(&app, "fp-bookmarks-2"), tab2, "renaming never widens the tab");
    assert_eq!(bx(&app, "bv-group-insp"), insp);
    app.press_key("escape").unwrap();
    settle(&mut app, 150);

    // ---- 12 row 6: a second Focus Tab: the first keeps its name and its × room.
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Focus Tab 1"), "numbered alone: {:?}", texts(&app));
    let first = bx(&app, "focus-tab-1");
    app.press("id:new-focus-tab").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "focus-tab-2"), "{:?}", texts(&app));
    assert_eq!(bx(&app, "focus-tab-1").2, first.2, "the first tab keeps its width");
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 200);

    // ---- 19 row 3: the Find count ticks after the arrows, not before them.
    app.clear("id:fp-find").unwrap();
    app.type_text("id:fp-find", "step").unwrap();
    settle(&mut app, 300);
    let (prev, next) = (bx(&app, "fp-find-prev"), bx(&app, "fp-find-next"));
    for _ in 0..10 {
        app.press("id:fp-find-next").unwrap();
        settle(&mut app, 60);
        assert_eq!((bx(&app, "fp-find-prev"), bx(&app, "fp-find-next")), (prev, next), "the arrows stay under the pointer");
    }

    // ---- 12 row 3: the Inspector's "file · line" grows a digit: Pretty holds still.
    app.press_key("mod+i").unwrap();
    settle(&mut app, 150);
    app.press("id:msg-1").unwrap();
    settle(&mut app, 200);
    assert!(texts(&app).iter().any(|t| t.ends_with(" · line 1")), "{:?}", texts(&app));
    let pretty = bx(&app, "inspector-pretty");
    app.press("id:msg-12").unwrap();
    settle(&mut app, 200);
    assert!(texts(&app).iter().any(|t| t.ends_with(" · line 12")), "{:?}", texts(&app));
    assert_eq!(bx(&app, "inspector-pretty"), pretty, "Pretty holds still");

    let _ = std::fs::remove_dir_all(&root);
}
