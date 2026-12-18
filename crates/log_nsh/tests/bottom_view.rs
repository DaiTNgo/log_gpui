//! The Bottom View (headless, `nsh-testing`): ⌘J and the status bar's button
//! show and hide it, keeping its tabs and split; its four groups (Focus
//! Tabs, Bookmarks, Inspector here; no Terminal on a static file) and the
//! button set of the open group; New Bookmarks and the × rules; the place
//! icon and a right click (Split Left, Split Right, Move to, a window of its
//! own and its chip; no Float); several columns at once (ADR-0034); quick
//! click vs drag by a tab, a long press holding a group up (its name at the
//! pointer, the edge bands), the preview while dragging (boxes sliding along the tab
//! row, the "Split right" overlay, the join frame and its insertion line, the dead zone), reorder,
//! join, split and Escape cancellation; an older layout file read as
//! columns; the Inspector tab following the selection; the palette's Move and Reset commands; the
//! layout kept after a restart with the same config folder, the Bottom View
//! hidden again. Its own test binary: the config folder and the open path
//! are per process.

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

/// The middle of the view `sel` in the window.
fn middle(app: &Headless, sel: &str) -> (f32, f32) {
    let b = app.screen().layout(sel).unwrap().unwrap_or_else(|| panic!("{sel} not on screen")).bounds;
    (b.origin.x.0 + b.size.width.0 / 2.0, b.origin.y.0 + b.size.height.0 / 2.0)
}

/// The width of the view `sel`.
fn width(app: &Headless, sel: &str) -> f32 {
    app.screen().layout(sel).unwrap().unwrap_or_else(|| panic!("{sel} not on screen")).bounds.size.width.0
}

/// The height of the Bottom View.
fn bottom_h(app: &Headless) -> f32 {
    app.screen().layout("id:focus").unwrap().expect("the Bottom View").bounds.size.height.0
}

/// The menu item that has its check mark.
fn checked(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().filter(|e| e.checked == Some(true)).map(|e| e.label).collect()
}

/// The menu items that cannot be chosen.
fn disabled(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().filter(|e| e.disabled).map(|e| e.label).collect()
}

/// Held past a tab's long-press delay (350 ms) before moving: its group is held up.
fn lift_hold() -> DragOptions {
    let mut opts = DragOptions::default();
    opts.hold = Some(Duration::from_millis(450));
    opts
}

fn hold_drag() -> DragOptions {
    let mut opts = DragOptions::default();
    opts.hold = Some(Duration::from_millis(250));
    opts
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
    assert!(!shows(&app, "id:bv-tab-otel"), "no OpenTelemetry group on a file with no telemetry");
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:terminal") && has(&app, "This Log Space has no Device to run commands on"), "{:?}", texts(&app));
    // Nor are the Terminal's commands in the Command Palette (the Inspector's are).
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pal-input", "inspector").unwrap();
    settle(&mut app, 150);
    // Four for the Inspector, with the ids of those they replace: Split Left, Split Right (the old Split Right's id),
    // the First Column (the old Tab's), a New Window; no Floating.
    for id in ["inspector_tab", "inspector_left", "inspector_split", "inspector_window"] {
        assert!(shows(&app, &format!("id:pal-bottom_view-{id}")), "{id}: {:?}", texts(&app));
    }
    assert!(has(&app, "Bottom View: Split Inspector Left") && has(&app, "Bottom View: Split Inspector Right") && has(&app, "Bottom View: Move Inspector to the First Column"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:pal-bottom_view-inspector_float") && !texts(&app).iter().any(|t| t.contains("Floating") || t.contains("to the Left")), "{:?}", texts(&app));
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", "terminal").unwrap();
    settle(&mut app, 150);
    for id in ["terminal_tab", "terminal_left", "terminal_split", "terminal_window", "terminal_float"] {
        assert!(!shows(&app, &format!("id:pal-bottom_view-{id}")), "{id}: {:?}", texts(&app));
    }
    assert!(!shows(&app, "id:pal-terminal-toggle"), "{:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    // Names only: one Focus Tab has no number.
    assert!(has(&app, "Focus Tab 1") && has(&app, "Bookmarks") && has(&app, "Inspector"), "{:?}", texts(&app));
    // The open group's buttons: + place copy, no ⋯ (its actions are in the
    // tab's menu), no Split right, no Dock; one Focus Tab: no ×, not even on hover.
    for id in ["new-focus-tab", "fp-place", "fp-copy"] {
        assert!(shows(&app, &format!("id:{id}")), "{id}: {:?}", texts(&app));
    }
    assert!(!shows(&app, "id:fp-more") && !shows(&app, "id:fp-split") && !shows(&app, "id:fp-dock"));
    // Each group is a box of its own; only the open group's has its
    // buttons, and the pointer on another box shows none (no shift).
    assert!(shows(&app, "id:bv-group-fp >> id:fp-copy") && shows(&app, "id:bv-group-bm"), "{:?}", texts(&app));
    let row = middle(&app, "id:fp-bookmarks");
    app.hover("id:bv-group-bm").unwrap();
    settle(&mut app, 100);
    assert!(!shows(&app, "id:new-bookmarks") && !shows(&app, "id:bm-place"), "another group's buttons only while it is open");
    assert_eq!(middle(&app, "id:fp-bookmarks"), row, "the row does not shift on hover");
    // No hide button in the tab row: the status bar's button hides it.
    assert!(!shows(&app, "id:bv-tabs-0 >> id:bottom-view") && !shows(&app, "id:bv-hide"));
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
    // × on a list's tab shows while the pointer is on it.
    assert!(!shows(&app, "id:bm-list-2-close"), "× only on hover");
    app.hover("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:bm-list-2-close") && !shows(&app, "id:bm-list-1-close"));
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
    app.hover("id:fp-bookmarks").unwrap();
    app.hover("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 100);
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
    assert!(has(&app, "Focus Tab 1") && !has(&app, "Focus Tab 2"), "alone: numbered too: {:?}", texts(&app));

    // The Inspector tab: no × of its own; it follows the selection and shows Pretty icon (no file name).
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:inspector") && !shows(&app, "id:inspector-close"));
    app.press("id:msg-2").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:insp-where") && shows(&app, "id:bv-group-insp >> id:inspector-pretty") && !has(&app, &log.display().to_string()), "path: {:?}", texts(&app));
    assert!(texts(&app).iter().any(|t| t.contains("slow request")), "{:?}", texts(&app));

    // The place icon: Split Left, Split Right, Open in new window; no Move to (one column), nothing checked, no Float.
    app.press("id:insp-place").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Split Left", "Split Right", "Open in new window"]);
    assert!(checked(&app).is_empty() && !disabled(&app).iter().any(|l| l.starts_with("Split")), "{:?}", checked(&app));
    // Closed with nothing picked: nothing moved.
    let before = kept(&cfg);
    app.close_menu().unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-tab-insp") && shows(&app, "id:inspector") && !shows(&app, "id:bv-col-1"), "{:?}", texts(&app));
    assert_eq!(kept(&cfg), before);
    // Split Right: the Inspector in a column of its own on the right; the first column shows the Focus Tab.
    app.press("id:insp-place").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Split Right").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-col-1 >> id:inspector") && shows(&app, "id:bv-col-0 >> id:fp-find") && !shows(&app, "id:bv-col-0 >> id:bv-tab-insp"), "{:?}", texts(&app));
    assert!(kept(&cfg).contains("col.inspector\t1") && kept(&cfg).contains("col.bookmarks\t0"), "{}", kept(&cfg));
    assert!(middle(&app, "id:bv-col-1").0 > middle(&app, "id:bv-col-0").0, "the Inspector's column on the right");
    // The first column's splitter dragged far: it stops where the last column keeps its room (the Inspector's),
    // and dragged back it follows the pointer at once.
    app.drag("id:col-splitter-0", Point { x: Points(3000.0), y: Points(0.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    let (wide, rest) = (width(&app, "id:bv-col-0"), width(&app, "id:bv-col-1"));
    assert!(wide > 400.0 && rest >= 219.0, "{wide} beside {rest}");
    app.drag("id:col-splitter-0", Point { x: Points(-100.0), y: Points(0.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    let back = width(&app, "id:bv-col-0");
    assert!((wide - back - 100.0).abs() < 2.0, "follows the pointer back: {wide} → {back}");
    // Alone in its column: Split dimmed, Move to the other column.
    app.press("id:bv-col-1 >> id:insp-place").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Split Left", "Split Right", "Move to > Focus Tab · Bookmarks", "Open in new window"]);
    assert_eq!(disabled(&app), vec!["Split Left", "Split Right"]);
    app.close_menu().unwrap();
    settle(&mut app, 100);
    // Bookmarks Split Left (a right click on its tab): [Bookmarks] [Focus Tab] [Inspector].
    app.right_click("id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Rename…", "Split Left", "Split Right", "Move to > Inspector", "Open in new window", "Close list"]);
    app.choose_menu_item("Split Left").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-col-0 >> id:bookmarks") && shows(&app, "id:bv-col-1 >> id:fp-find") && shows(&app, "id:bv-col-2 >> id:inspector"), "{:?}", texts(&app));
    let (b, f, i) = (middle(&app, "id:bv-col-0").0, middle(&app, "id:bv-col-1").0, middle(&app, "id:bv-col-2").0);
    assert!(b < f && f < i, "Bookmarks, Focus Tab, Inspector from left to right: {b} {f} {i}");
    // Every column is full height: the tab rows are level.
    assert!((middle(&app, "id:bv-tabs-0").1 - middle(&app, "id:bv-tabs-2").1).abs() < 2.0);
    // One column is lit, the one last pressed in.
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:bv-tab-insp-lit") && !shows(&app, "id:fp-bookmarks-lit") && !shows(&app, "id:focus-tab-1-lit"), "{:?}", texts(&app));
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:fp-bookmarks-lit") && !shows(&app, "id:bv-tab-insp-lit") && !shows(&app, "id:focus-tab-1-lit"), "{:?}", texts(&app));
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:focus-tab-1-lit") && !shows(&app, "id:fp-bookmarks-lit"), "{:?}", texts(&app));
    // Move to: the Inspector joins Bookmarks' column; its own goes.
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 100);
    app.press("id:insp-place").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Move to > Bookmarks").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-col-0 >> id:bv-tab-insp") && shows(&app, "id:bv-col-0 >> id:inspector") && !shows(&app, "id:bv-col-2"), "{:?}", texts(&app));
    assert!(kept(&cfg).contains("col.inspector\t0"), "{}", kept(&cfg));

    // Open in new window (a right click on its tab): a window of its own, a chip in the first column's row.
    app.right_click("id:bv-tab-insp").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Open in new window").unwrap();
    settle(&mut app, 250);
    assert!(app.window_ids().unwrap().iter().any(|id| id == "bottom-inspector"), "{:?}", app.window_ids());
    assert!(shows(&app, "id:bv-col-0 >> id:bv-chip-insp") && !shows(&app, "id:bv-tab-insp"));
    // Hidden (the status bar's button: the new window has the keys), the Bottom View leaves the window open.
    app.press("id:bottom-view").unwrap();
    settle(&mut app, 150);
    assert!(app.window_ids().unwrap().iter().any(|id| id == "bottom-inspector"), "{:?}", app.window_ids());
    assert!(!shows(&app, "id:focus"), "{:?}", texts(&app));
    app.press("id:bottom-view").unwrap();
    settle(&mut app, 150);
    // ⌘J-like toggling kept the columns.
    assert!(shows(&app, "id:bv-col-1 >> id:fp-find"), "kept the columns: {:?}", texts(&app));
    app.press("id:bv-chip-insp").unwrap();
    settle(&mut app, 250);
    assert!(shows(&app, "id:bv-col-0 >> id:bv-tab-insp") && shows(&app, "id:inspector"));
    assert!(!app.window_ids().unwrap().iter().any(|id| id == "bottom-inspector"));
    // Closing its window brings it back too.
    palette(&mut app, "move inspector to a new window", "bottom_view.inspector_window");
    app.press_window_close("bottom-inspector").unwrap();
    settle(&mut app, 250);
    assert!(shows(&app, "id:bv-tab-insp"), "{:?}", texts(&app));

    // The palette's Split Right, then back to the first column.
    palette(&mut app, "split inspector right", "bottom_view.inspector_split");
    assert!(shows(&app, "id:bv-col-1 >> id:inspector") && shows(&app, "id:bv-col-2 >> id:fp-find"), "{:?}", texts(&app));
    palette(&mut app, "move inspector to the first column", "bottom_view.inspector_tab");
    assert!(shows(&app, "id:bv-col-0 >> id:bv-tab-insp") && !shows(&app, "id:bv-col-2"), "{:?}", texts(&app));

    // The splitter makes it taller.
    app.drag("id:bv-splitter", Point { x: Points(0.0), y: Points(-100.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    let h: f32 = kept(&cfg).lines().find_map(|l| l.strip_prefix("bottom_h\t")).unwrap().parse().unwrap();
    assert!(h > 350.0, "taller: {h}");
    // Not past the window: the log view keeps its room; dragged back it follows at once.
    app.drag("id:bv-splitter", Point { x: Points(0.0), y: Points(-3000.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    let tall = bottom_h(&app);
    assert!(tall <= 900.0 - 28.0 - 220.0 + 1.0, "at most the window allows: {tall}");
    app.drag("id:bv-splitter", Point { x: Points(0.0), y: Points(100.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    assert!((tall - bottom_h(&app) - 100.0).abs() < 2.0, "follows the pointer back: {tall} → {}", bottom_h(&app));
    let h: f32 = kept(&cfg).lines().find_map(|l| l.strip_prefix("bottom_h\t")).unwrap().parse().unwrap();
    // The docks' splitters make them wider, kept once let go.
    let kept_w = |key: &str| -> f32 { kept(&cfg).lines().find_map(|l| l.strip_prefix(key)).unwrap().parse().unwrap() };
    assert!(shows(&app, "id:left-dock-splitter") && shows(&app, "id:right-dock-splitter"), "{:?}", texts(&app));
    app.drag("id:left-dock-splitter", Point { x: Points(80.0), y: Points(0.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    app.drag("id:right-dock-splitter", Point { x: Points(-80.0), y: Points(0.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    let (lw, rw) = (kept_w("left_w\t"), kept_w("right_w\t"));
    assert!(lw > 300.0 && rw > 370.0, "wider: {lw} {rw}");

    // Kept for a restart: a second Bookmarks list, the Bookmarks in a column
    // on the right, the Inspector open in the first; not the second Focus
    // Tab, nor that the Bottom View showed. (Now `[Bookmarks, Inspector] [Focus Tab]`.)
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
    app.press("id:bm-place").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Split Right").unwrap();
    settle(&mut app, 200);
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 200);
    drop(app);
    let mut app = start(&log);
    assert!(!shows(&app, "id:focus"), "hidden after a restart: {:?}", texts(&app));
    assert!(!kept(&cfg).contains("shown"), "{}", kept(&cfg));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-col-1 >> id:bookmarks") && shows(&app, "id:bv-col-0 >> id:inspector"), "restart: {:?}", texts(&app));
    assert!(kept(&cfg).contains(&format!("bottom_h\t{h}")), "{}", kept(&cfg));
    assert!(shows(&app, "id:fp-bookmarks-2"), "lists kept: {:?}", texts(&app));
    assert!(shows(&app, "id:focus-tab-1") && !shows(&app, "id:focus-tab-2"), "one Focus Tab again: {:?}", texts(&app));
    let kept_tabs = std::fs::read_to_string(cfg.join("bottom_tabs.tsv")).unwrap_or_default();
    assert!(!kept_tabs.contains("tab\t") && kept_tabs.contains("lists\t"), "{kept_tabs}");
    // A group moves whole: both Bookmarks lists are tabs of its column, none
    // is left in the first; one pressed there opens there.
    assert!(shows(&app, "id:bv-col-1 >> id:fp-bookmarks") && shows(&app, "id:bv-col-1 >> id:fp-bookmarks-2"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:bv-col-0 >> id:fp-bookmarks") && !shows(&app, "id:bv-col-0 >> id:fp-bookmarks-2"));
    app.press("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 150);
    app.hover("id:fp-bookmarks").unwrap();
    app.hover("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:bv-col-1 >> id:bm-list-2-close") && shows(&app, "id:inspector"), "{:?}", texts(&app));

    // Reset Panel Layout: every group in one column again, first sizes.
    palette(&mut app, "reset panel layout", "bottom_view.reset");
    assert!(!shows(&app, "id:bv-col-1") && shows(&app, "id:fp-bookmarks"), "{:?}", texts(&app));
    assert!(kept(&cfg).contains("col.bookmarks\t0") && kept(&cfg).contains("bottom_h\t300"), "{}", kept(&cfg));

    // Every tab of a group is a grip of the whole group; a quick click on
    // one still opens it, and nothing moves.
    assert!(middle(&app, "id:bv-group-fp").0 < middle(&app, "id:bv-group-bm").0);
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bookmarks") && shows(&app, "id:bm-place") && shows(&app, "id:new-bookmarks"), "{:?}", texts(&app));
    assert!(middle(&app, "id:bv-group-fp").0 < middle(&app, "id:bv-group-bm").0, "no reorder on quick click");
    assert!(!shows(&app, "id:bv-lift-proxy") && !shows(&app, "id:bv-drop-zone"));
    // The place icon and the `+` button drag nothing.
    for id in ["id:bm-place", "id:new-bookmarks"] {
        app.drag_and_hold(id, Point { x: Points(-120.0), y: Points(0.0) }, hold_drag()).unwrap();
        settle(&mut app, 100);
        assert!(middle(&app, "id:bv-group-fp").0 < middle(&app, "id:bv-group-bm").0, "{id} drag must NOT reorder");
        assert!(!shows(&app, "id:bv-grabbing") && !shows(&app, "id:bv-edge-0-left"), "{id} is no grip");
        app.drop_held().unwrap();
        settle(&mut app, 100);
        app.close_menu().ok();
    }

    // A long press on a tab holds its group up at once, before the pointer
    // moves: its name at the pointer, the edge bands faint, nothing moved.
    // Let go there: it all goes, the tab does not open, nothing changes.
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    app.drag_and_hold("id:fp-bookmarks", Point { x: Points(1.0), y: Points(0.0) }, lift_hold()).unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:bv-lift-proxy") && has(&app, "Bookmarks"), "the held group's name at the pointer: {:?}", texts(&app));
    assert!(shows(&app, "id:bv-edge-0-left") && shows(&app, "id:bv-edge-0-right"), "the edge bands while held");
    assert!(!shows(&app, "id:bv-drop-zone") && !shows(&app, "id:bookmarks"), "nothing done yet");
    app.drop_held().unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:bv-lift-proxy") && !shows(&app, "id:bv-edge-0-left"), "let go: the preview goes");
    assert!(!shows(&app, "id:bookmarks"), "a long press is no click: the tab does not open");
    assert!(middle(&app, "id:bv-group-fp").0 < middle(&app, "id:bv-group-bm").0);

    // Bookmarks' tab held left of Focus slides the boxes to the new order
    // (no overlay) and changes nothing yet; the drop commits it.
    let (bx, by) = middle(&app, "id:fp-bookmarks");
    let (fx, fy) = middle(&app, "id:bv-group-fp");
    app.drag_and_hold("id:fp-bookmarks", Point { x: Points(fx - 20.0 - bx), y: Points(fy - by) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(middle(&app, "id:bv-group-bm").0 < middle(&app, "id:bv-group-fp").0, "the boxes slid while held");
    assert!(!shows(&app, "id:bv-drop-zone"), "no overlay along the tab row");
    assert!(shows(&app, "id:bv-grabbing") && !shows(&app, "id:bv-lift-proxy"), "the closed hand, Native Shell's preview only");
    assert!(shows(&app, "id:bv-edge-0-left"), "the edge bands while dragged");
    assert!(!kept(&cfg).contains("order\tbookmarks focus"), "nothing changed before the drop: {}", kept(&cfg));
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(middle(&app, "id:bv-group-bm").0 < middle(&app, "id:bv-group-fp").0);
    assert!(kept(&cfg).contains("order\tbookmarks focus"), "{}", kept(&cfg));
    assert!(!shows(&app, "id:bv-grabbing") && !shows(&app, "id:bv-edge-0-left"), "all gone with the drop");

    // The Inspector's tab in the body of the one column.
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 100);
    let fb = app.screen().layout("id:focus").unwrap().unwrap().bounds;
    let right_x = fb.origin.x.0 + fb.size.width.0 - 40.0;
    // Held in the middle of the body: a dead zone, no overlay, and the drop changes nothing.
    let mid_x = fb.origin.x.0 + fb.size.width.0 / 2.0;
    let (ix, _iy) = middle(&app, "id:bv-tab-insp");
    app.drag_and_hold("id:bv-tab-insp", Point { x: Points(mid_x - ix), y: Points(80.0) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:bv-drop-zone"), "no overlay in the dead zone: {:?}", texts(&app));
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-tab-insp") && !shows(&app, "id:bv-col-1"), "a drop in the dead zone changes nothing: {:?}", texts(&app));
    // Held in the right band (the path crossed the tab row and the body on
    // the way, and the drag went on): "Split right" over the right half, the
    // Inspector still in its column; the drop makes it a column of its own.
    let (ix, _iy) = middle(&app, "id:bv-tab-insp");
    app.drag_and_hold("id:bv-tab-insp", Point { x: Points(right_x - ix), y: Points(80.0) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-drop-zone") && has(&app, "Split right") && !shows(&app, "id:bv-drop-line"), "overlay in the right band: {:?}", texts(&app));
    assert!(middle(&app, "id:bv-drop-zone").0 > fb.origin.x.0 + fb.size.width.0 / 2.0, "over the right half");
    assert!(!shows(&app, "id:bv-col-1"), "nothing moved before the drop");
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:bv-drop-zone"), "the overlay goes with the drop");
    assert!(shows(&app, "id:bv-col-1 >> id:inspector") && kept(&cfg).contains("col.inspector\t1"), "{}", kept(&cfg));
    // A quick click on its place icon still opens the places menu.
    app.press("id:bv-col-1 >> id:insp-place").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Split Left", "Split Right", "Move to > Bookmarks · Focus Tab", "Open in new window"]);
    app.close_menu().unwrap();
    settle(&mut app, 100);

    // Bookmarks' tab on the Inspector column's tab row, after its box:
    // the frame over that column with an insertion line, and no word and no
    // edge band on top of it; the drop puts
    // Bookmarks there, the first column keeps the Focus Tab.
    let (bx, by) = middle(&app, "id:fp-bookmarks");
    let ib = app.screen().layout("id:bv-group-insp").unwrap().unwrap().bounds;
    let (tx, ty) = (ib.origin.x.0 + ib.size.width.0 + 30.0, ib.origin.y.0 + ib.size.height.0 / 2.0);
    app.drag_and_hold("id:fp-bookmarks", Point { x: Points(tx - bx), y: Points(ty - by) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-drop-zone") && shows(&app, "id:bv-drop-line"), "join preview: {:?}", texts(&app));
    assert!(!has(&app, "Join tabs") && !shows(&app, "id:bv-drop-label"), "a join has no label: {:?}", texts(&app));
    assert!(!shows(&app, "id:bv-edge-0-left") && !shows(&app, "id:bv-edge-1-right"), "no edge band over a join");
    assert!(!shows(&app, "id:bv-col-1 >> id:fp-bookmarks"), "nothing moved before the drop");
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-col-1 >> id:fp-bookmarks") && shows(&app, "id:bv-col-0 >> id:focus-tab-1") && !shows(&app, "id:bv-col-0 >> id:fp-bookmarks"), "{:?}", texts(&app));
    assert!(middle(&app, "id:bv-group-insp").0 < middle(&app, "id:bv-group-bm").0, "after the Inspector");
    assert!(kept(&cfg).contains("col.bookmarks\t1"), "{}", kept(&cfg));

    // The user works in the Focus column (its box has its `+` button). A group
    // of the other column held up there does not take that from under the drag:
    // the Focus box keeps its width, so the insertion line sits right after it.
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 150);
    let (bx, by) = middle(&app, "id:fp-bookmarks");
    let fb = app.screen().layout("id:bv-group-fp").unwrap().unwrap().bounds;
    let (tx, ty) = (fb.origin.x.0 + fb.size.width.0 + 30.0, fb.origin.y.0 + fb.size.height.0 / 2.0);
    app.drag_and_hold("id:fp-bookmarks", Point { x: Points(tx - bx), y: Points(ty - by) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    let line = app.screen().layout("id:bv-drop-line").unwrap().unwrap().bounds;
    let gap = line.origin.x.0 - (fb.origin.x.0 + fb.size.width.0);
    assert!((-2.0..16.0).contains(&gap), "the insertion line sits right after the Focus box as it is now, {gap} pt off");
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(middle(&app, "id:bv-group-fp").0 < middle(&app, "id:bv-group-bm").0, "after the Focus box");
    // Back where it was for what follows: Bookmarks in the second column.
    let (bx, by) = middle(&app, "id:fp-bookmarks");
    let ib = app.screen().layout("id:bv-group-insp").unwrap().unwrap().bounds;
    app.drag_and_hold("id:fp-bookmarks", Point { x: Points(ib.origin.x.0 + ib.size.width.0 + 30.0 - bx), y: Points(ib.origin.y.0 + ib.size.height.0 / 2.0 - by) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-col-1 >> id:fp-bookmarks"), "{:?}", texts(&app));

    // The Focus Tab, alone in its column, held in the left band of the next
    // column: that would leave the columns as they are, so nothing shows and
    // the drop changes nothing.
    let (fx, fy) = middle(&app, "id:focus-tab-1");
    let c1 = app.screen().layout("id:bv-col-1").unwrap().unwrap().bounds;
    app.drag_and_hold("id:focus-tab-1", Point { x: Points(c1.origin.x.0 + 20.0 - fx), y: Points(c1.origin.y.0 + 120.0 - fy) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:bv-drop-zone"), "{:?}", texts(&app));
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-col-0 >> id:focus-tab-1") && shows(&app, "id:bv-col-1 >> id:bv-tab-insp"), "{:?}", texts(&app));

    // Escape cancels a native drag before its drop handler changes the layout.
    let (ix, _iy) = middle(&app, "id:bv-tab-insp");
    app.drag_and_hold("id:bv-tab-insp", Point { x: Points(right_x - ix), y: Points(80.0) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-drop-zone") && has(&app, "Split right"), "overlay before Escape: {:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:bv-drop-zone") && !shows(&app, "id:bv-edge-0-left") && !shows(&app, "id:bv-grabbing"), "Escape takes the preview away");
    assert!(shows(&app, "id:bv-col-1 >> id:bv-tab-insp") && !shows(&app, "id:bv-col-2"), "Escape leaves the Inspector where it was: {:?}", texts(&app));
    app.drop_held().unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-col-1 >> id:bv-tab-insp") && !shows(&app, "id:bv-col-2"));

    // A second Focus Tab's tab drags the whole group: both Focus Tabs go to
    // the new column right of the Inspector's.
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    app.press("id:new-focus-tab").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:focus-tab-2"), "{:?}", texts(&app));
    // Its × drags nothing (and closes nothing).
    app.hover("id:focus-tab-2").unwrap();
    settle(&mut app, 100);
    let (cx, cy) = middle(&app, "id:focus-tab-2-close");
    app.drag_and_hold("id:focus-tab-2-close", Point { x: Points(right_x - cx), y: Points(fb.origin.y.0 + 120.0 - cy) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:bv-drop-zone") && !shows(&app, "id:bv-grabbing"), "× is no grip: {:?}", texts(&app));
    app.drop_held().unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:focus-tab-2") && shows(&app, "id:bv-col-0 >> id:focus-tab-2"), "× neither closed nor moved it: {:?}", texts(&app));
    let (fx, _fy) = middle(&app, "id:focus-tab-2");
    app.drag_and_hold("id:focus-tab-2", Point { x: Points(right_x - fx), y: Points(80.0) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-drop-zone") && has(&app, "Split right"), "{:?}", texts(&app));
    app.drop_held().unwrap();
    settle(&mut app, 200);
    // (Column 0 keeps the Terminal, absent on a static file, so it is not drawn.)
    assert!(shows(&app, "id:bv-col-1 >> id:bv-tab-insp") && shows(&app, "id:bv-col-2 >> id:focus-tab-1") && shows(&app, "id:bv-col-2 >> id:focus-tab-2"), "the whole group moved: {:?} {}", texts(&app), kept(&cfg));

    // A file of the older version (Tab, Left, Right) is read as columns:
    // Left parts first, then the Tab parts together, then Right parts.
    drop(app);
    std::fs::write(cfg.join("bottom_view.tsv"), "place.focus\ttab\nplace.bookmarks\tleft\nplace.terminal\ttab\nplace.inspector\tright\nopen\tfocus\nbottom_h\t300\norder\tfocus bookmarks terminal inspector\n").unwrap();
    let mut app = start(&log);
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-col-0 >> id:bookmarks") && shows(&app, "id:bv-col-1 >> id:fp-find") && shows(&app, "id:bv-col-2 >> id:inspector"), "older file: {:?}", texts(&app));
    assert!(kept(&cfg).contains("col.bookmarks\t0") && !kept(&cfg).contains("place."), "{}", kept(&cfg));
    drop(app);

    let _ = std::fs::remove_dir_all(&root);
}
