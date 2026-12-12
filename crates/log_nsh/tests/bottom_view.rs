//! The Bottom View (headless, `nsh-testing`): ⌘J and the status bar's button
//! show and hide it, keeping its tabs and split; its four groups (Focus
//! Tabs, Bookmarks, Inspector here; no Terminal on a static file) and the
//! button set of the open group; New Bookmarks and the × rules; a part split
//! to the right and back; the dock menu and a right click (Float, a window
//! of its own, its chip); the Inspector tab following the selection; the
//! palette's Move and Reset commands; the layout kept after a restart with
//! the same config folder. Its own test binary: the config folder and the
//! open path are per process. Needs the `[patch]` of `.cargo/config.toml`:
//! run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Point, Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::{DragOptions, Headless};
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

/// Runs the palette command `id` (its row: `pal-` and the id with `-` for `.`).
fn palette(app: &mut Headless, q: &str, id: &str) {
    app.press_key("mod+k").unwrap();
    settle(app, 200);
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", q).unwrap();
    settle(app, 150);
    let row = format!("id:pal-{}", id.replace('.', "-"));
    assert!(shows(app, &row), "{q}: {:?}", texts(app));
    app.press(&row).unwrap();
    settle(app, 250);
}

fn kept(cfg: &Path) -> String {
    std::fs::read_to_string(cfg.join("bottom_view.tsv")).unwrap_or_default()
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).collect()
}

#[test]
fn the_bottom_view() {
    let root = std::env::temp_dir().join(format!("log_nsh_bottom_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let log = root.join("api.log");
    std::fs::write(&log, LOG).unwrap();
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    let mut app = start(&log);

    // Hidden at first; the status bar's button (and ⌘J) shows it.
    assert!(!shows(&app, "id:focus") && shows(&app, "id:bottom-view"));
    app.press("id:bottom-view").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:focus"), "{:?}", texts(&app));

    // The groups: Focus Tabs, Bookmarks, Inspector; a static file has no Terminal.
    assert!(shows(&app, "id:focus-tab-1") && shows(&app, "id:fp-bookmarks") && shows(&app, "id:bv-tab-insp"));
    assert!(!shows(&app, "id:bv-tab-term"), "no Terminal on a static file");
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:terminal") && has(&app, "This Log Space has no Device to run commands on"), "{:?}", texts(&app));
    // Nor are the Terminal's commands in the Command Palette (the Inspector's are).
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pal-input", "move").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:pal-bottom_view-inspector_split"), "{:?}", texts(&app));
    for id in ["terminal_tab", "terminal_split", "terminal_float", "terminal_window"] {
        assert!(!shows(&app, &format!("id:pal-bottom_view-{id}")), "{id}: {:?}", texts(&app));
    }
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", "terminal").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:pal-terminal-toggle"), "{:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    // Names only: one Focus Tab has no number.
    assert!(has(&app, "Focus Tab") && has(&app, "Bookmarks") && has(&app, "Inspector"), "{:?}", texts(&app));
    // The open group's buttons: + split dock copy, no ⋯ (its actions are in
    // the tab's menu); one Focus Tab: no ×, not even on hover.
    for id in ["new-focus-tab", "fp-split", "fp-dock", "fp-copy"] {
        assert!(shows(&app, &format!("id:{id}")), "{id}: {:?}", texts(&app));
    }
    assert!(!shows(&app, "id:fp-more"), "no ⋯ on a Focus Tab");
    app.hover("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    assert!(!shows(&app, "id:focus-tab-1-close"));
    // Its menu has Export lines… and no Open in new tab.
    app.right_click("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    let m = menu(&app);
    assert!(m.iter().any(|l| l == "Export lines…") && !m.iter().any(|l| l == "Open in new tab"), "{m:?}");
    app.press_key("escape").unwrap();
    settle(&mut app, 100);

    // New Bookmarks: a second, empty list at the end of its group, opened; × on it now.
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:new-bookmarks") && !shows(&app, "id:bm-list-1-close"));
    app.press("id:new-bookmarks").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:fp-bookmarks-2") && has(&app, "Bookmarks 2") && shows(&app, "id:bm-empty"), "{:?}", texts(&app));
    assert!(shows(&app, "id:bm-list-2-close"));
    // A Bookmark made now goes into list 2 only.
    app.press("id:gutter-1").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1"), "{:?}", texts(&app));
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bm-empty") && !shows(&app, "id:bm-card-1"), "list 1 is empty");
    // × closes list 2 (its Bookmark moves to list 1); one list again, no ×.
    app.press("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 150);
    app.press("id:bm-list-2-close").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:fp-bookmarks-2") && !shows(&app, "id:bm-list-1-close"));
    // Two Focus Tabs: × on the one hovered (open or not), none on the other.
    app.press("id:focus-tab-1").unwrap();
    app.press("id:new-focus-tab").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:focus-tab-2") && !shows(&app, "id:focus-tab-2-close"), "× only on hover");
    assert!(has(&app, "Focus Tab 1") && has(&app, "Focus Tab 2"), "numbered: {:?}", texts(&app));
    app.hover("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:focus-tab-1-close") && !shows(&app, "id:focus-tab-2-close"));
    app.hover("id:focus-tab-2").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:focus-tab-2-close") && !shows(&app, "id:focus-tab-1-close"));
    app.press("id:focus-tab-2-close").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:focus-tab-2"));
    assert!(has(&app, "Focus Tab") && !has(&app, "Focus Tab 1"), "alone: no number: {:?}", texts(&app));

    // The Inspector tab: no × of its own; it follows the selection and says the file and line.
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:inspector") && !shows(&app, "id:inspector-close"));
    app.press("id:msg-2").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "api.log · line 2"), "{:?}", texts(&app));
    // ...and the file's whole path.
    assert!(has(&app, &log.display().to_string()), "path: {:?}", texts(&app));
    assert!(texts(&app).iter().any(|t| t.contains("slow request")), "{:?}", texts(&app));

    // Split right: the Inspector leaves the row for the right, with its split bar; the Focus Tab opens.
    app.press("id:insp-split").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:split-insp") && shows(&app, "id:inspector") && !shows(&app, "id:bv-tab-insp"), "{:?}", texts(&app));
    assert!(has(&app, "split") && shows(&app, "id:fp-find"), "{:?}", texts(&app));
    // Bookmarks split instead: the Inspector goes back to its tab.
    app.right_click("id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Rename…", "Split right", "Float", "Open in new window", "Close list"]);
    app.choose_menu_item("Split right").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:split-bm") && !shows(&app, "id:split-insp") && shows(&app, "id:bv-tab-insp"), "{:?}", texts(&app));
    // ⌘J hides it all and brings it back with the same split.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:focus") && !shows(&app, "id:split-bm"));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:split-bm"), "kept the split: {:?}", texts(&app));
    // Back to a tab from the split bar.
    app.press("id:bm-unsplit").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:split-bm") && shows(&app, "id:fp-bookmarks") && shows(&app, "id:bookmarks"));

    // The Inspector's dock button: every place, then Hide Inspector. The Inspector floats.
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 150);
    app.press("id:insp-dock").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Tab in the Bottom View", "Split right in the Bottom View", "Floating", "Open in new window", "Hide Inspector"]);
    app.choose_menu_item("Floating").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:float-insp") && shows(&app, "id:inspector") && !shows(&app, "id:bv-tab-insp"), "{:?}", texts(&app));
    // ⌘J leaves it floating.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:float-insp"));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    // Its ⋮⋮ dragged onto the Bottom View's split place: the places light up, then it is split there.
    app.drag_and_hold("id:insp-grip", Point { x: Points(500.0), y: Points(450.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:panel-drop-tab") && shows(&app, "id:panel-drop-split"), "drop places: {:?}", texts(&app));
    app.drop_held().unwrap();
    settle(&mut app, 250);
    assert!(!shows(&app, "id:panel-drop"));
    assert!(!shows(&app, "id:float-insp"), "docked again: {:?}", texts(&app));

    // Open in new window (a right click on its tab): a window of its own, a chip in the row.
    palette(&mut app, "move inspector to a tab", "bottom_view.inspector_tab");
    app.right_click("id:bv-tab-insp").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Split right", "Float", "Open in new window"]);
    app.choose_menu_item("Open in new window").unwrap();
    settle(&mut app, 250);
    assert!(app.window_ids().unwrap().iter().any(|id| id == "bottom-inspector"), "{:?}", app.window_ids());
    assert!(shows(&app, "id:bv-chip-insp") && !shows(&app, "id:bv-tab-insp"));
    app.press("id:bv-chip-insp").unwrap();
    settle(&mut app, 250);
    assert!(shows(&app, "id:bv-tab-insp") && shows(&app, "id:inspector"));
    assert!(!app.window_ids().unwrap().iter().any(|id| id == "bottom-inspector"));
    // Closing its window brings it back too.
    palette(&mut app, "move inspector to a new window", "bottom_view.inspector_window");
    app.press_window_close("bottom-inspector").unwrap();
    settle(&mut app, 250);
    assert!(shows(&app, "id:bv-tab-insp"), "{:?}", texts(&app));

    // The splitter makes it taller.
    app.drag("id:bv-splitter", Point { x: Points(0.0), y: Points(-100.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    let h: f32 = kept(&cfg).lines().find_map(|l| l.strip_prefix("bottom_h\t")).unwrap().parse().unwrap();
    assert!(h > 350.0, "taller: {h}");

    // Kept for a restart: a second Bookmarks list, the Bookmarks split, the
    // Inspector tab open, shown; not the second Focus Tab.
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 150);
    app.press("id:new-focus-tab").unwrap();
    settle(&mut app, 200);
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 150);
    app.press("id:new-bookmarks").unwrap();
    settle(&mut app, 200);
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 150);
    app.press("id:bm-split").unwrap();
    settle(&mut app, 200);
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 200);
    drop(app);
    let mut app = start(&log);
    assert!(shows(&app, "id:focus") && shows(&app, "id:split-bm") && shows(&app, "id:inspector"), "restart: {:?}", texts(&app));
    assert!(kept(&cfg).contains(&format!("bottom_h\t{h}")), "{}", kept(&cfg));
    assert!(shows(&app, "id:fp-bookmarks-2"), "lists kept: {:?}", texts(&app));
    assert!(shows(&app, "id:focus-tab-1") && !shows(&app, "id:focus-tab-2"), "one Focus Tab again: {:?}", texts(&app));
    let kept_tabs = std::fs::read_to_string(cfg.join("bottom_tabs.tsv")).unwrap_or_default();
    assert!(!kept_tabs.contains("tab\t") && kept_tabs.contains("lists\t"), "{kept_tabs}");
    // A split takes its whole group: both Bookmarks lists are tabs of the
    // split part, none is left in the tab row; one pressed there opens there.
    assert!(shows(&app, "id:split-bm >> id:fp-bookmarks") && shows(&app, "id:split-bm >> id:fp-bookmarks-2"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:bv-tabs >> id:fp-bookmarks") && !shows(&app, "id:bv-tabs >> id:fp-bookmarks-2"));
    app.press("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:split-bm") && shows(&app, "id:split-bm >> id:bm-list-2-close") && shows(&app, "id:inspector"), "{:?}", texts(&app));

    // Reset Panel Layout: every part a tab again, first sizes.
    palette(&mut app, "reset panel layout", "bottom_view.reset");
    assert!(!shows(&app, "id:split-bm") && shows(&app, "id:fp-bookmarks"), "{:?}", texts(&app));
    assert!(kept(&cfg).contains("place.bookmarks\ttab") && kept(&cfg).contains("bottom_h\t300"), "{}", kept(&cfg));

    let _ = std::fs::remove_dir_all(&root);
}
