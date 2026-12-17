//! The Bottom View (headless, `nsh-testing`): ⌘J and the status bar's button
//! show and hide it, keeping its tabs and split; its four groups (Focus
//! Tabs, Bookmarks, Inspector here; no Terminal on a static file) and the
//! button set of the open group; New Bookmarks and the × rules; the place
//! icon and a right click (Left, Right, a window of its own and its chip,
//! Back to tab; no Float); several parts on the sides at once, reordered by
//! dropping their place icons; quick click vs drag, the preview while
//! dragging (boxes sliding along the tab row, the "Move here" overlay, the
//! dead zone), tab-row reorder, detach/merge, tab anchor invariant, and
//! Escape cancellation; the Inspector
//! tab following the selection; the palette's Move and Reset commands; the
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
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:terminal") && has(&app, "This Log Space has no Device to run commands on"), "{:?}", texts(&app));
    // Nor are the Terminal's commands in the Command Palette (the Inspector's are).
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pal-input", "move inspector").unwrap();
    settle(&mut app, 150);
    // Four for the Inspector: to a Tab, the Left, the Right (the old Split Right's id), a New Window; no Floating.
    for id in ["inspector_tab", "inspector_left", "inspector_split", "inspector_window"] {
        assert!(shows(&app, &format!("id:pal-bottom_view-{id}")), "{id}: {:?}", texts(&app));
    }
    assert!(has(&app, "Bottom View: Move Inspector to the Left") && has(&app, "Bottom View: Move Inspector to the Right") && has(&app, "4 commands"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:pal-bottom_view-inspector_float") && !texts(&app).iter().any(|t| t.contains("Floating") || t.contains("Split Right")), "{:?}", texts(&app));
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", "move").unwrap();
    settle(&mut app, 150);
    for id in ["terminal_tab", "terminal_left", "terminal_split", "terminal_window", "terminal_float"] {
        assert!(!shows(&app, &format!("id:pal-bottom_view-{id}")), "{id}: {:?}", texts(&app));
    }
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", "terminal").unwrap();
    settle(&mut app, 150);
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
    assert!(!shows(&app, "id:bv-tabs >> id:bottom-view") && !shows(&app, "id:bv-hide"));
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

    // The place icon: Left, Right, Open in new window; no Back to tab (it is a tab), nothing checked, no Float.
    app.press("id:insp-place").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Left", "Right", "Open in new window"]);
    assert!(checked(&app).is_empty(), "{:?}", checked(&app));
    // Closed with nothing picked: nothing moved.
    let before = kept(&cfg);
    app.close_menu().unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-tab-insp") && shows(&app, "id:inspector") && !shows(&app, "id:split-insp"), "{:?}", texts(&app));
    assert_eq!(kept(&cfg), before);
    // Right: the Inspector leaves the row for the right, with its bar; the Focus Tab opens.
    app.press("id:insp-place").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Right").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:split-insp") && shows(&app, "id:right-insp") && shows(&app, "id:inspector") && !shows(&app, "id:bv-tab-insp"), "{:?}", texts(&app));
    assert!(shows(&app, "id:fp-find"), "{:?}", texts(&app));
    assert!(kept(&cfg).contains("place.inspector\tright"), "{}", kept(&cfg));
    assert!(middle(&app, "id:split-insp").0 > middle(&app, "id:fp-find").0, "the Inspector on the right of the Focus Tab");
    // Its splitter dragged far: it stops where the tab row keeps its room (the Focus Tab's),
    // and dragged back it follows the pointer at once.
    app.drag("id:split-splitter-insp", Point { x: Points(-3000.0), y: Points(0.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    let (wide, all) = (width(&app, "id:split-insp"), width(&app, "id:focus"));
    assert!(wide > 400.0 && wide <= all - 359.0 && shows(&app, "id:fp-find"), "{wide} of {all}");
    app.drag("id:split-splitter-insp", Point { x: Points(100.0), y: Points(0.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    let back = width(&app, "id:split-insp");
    assert!((wide - back - 100.0).abs() < 2.0, "follows the pointer back: {wide} → {back}");
    // Its bar's place icon: ✓ on Right, and Back to tab.
    app.press("id:split-insp >> id:insp-place").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Left", "Right", "Open in new window", "Back to tab"]);
    assert_eq!(checked(&app), vec!["Right"]);
    app.close_menu().unwrap();
    // Bookmarks to the Left (a right click on its tab): the Inspector stays on the Right.
    app.right_click("id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Rename…", "Left", "Right", "Open in new window", "Close list"]);
    app.choose_menu_item("Left").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:split-bm") && shows(&app, "id:left-bm") && shows(&app, "id:right-insp") && !shows(&app, "id:bv-tab-insp"), "{:?}", texts(&app));
    assert!(shows(&app, "id:bookmarks") && shows(&app, "id:fp-find"), "Bookmarks left, the Focus Tab beside: {:?}", texts(&app));
    assert!(middle(&app, "id:split-bm").0 < middle(&app, "id:fp-find").0, "Bookmarks on the left of the Focus Tab");
    // One part is lit, the one last pressed in: the Inspector, then Bookmarks; the Focus Tab not.
    app.press("id:insp-name").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:insp-name-lit") && !shows(&app, "id:fp-bookmarks-lit") && !shows(&app, "id:focus-tab-1-lit"), "{:?}", texts(&app));
    app.press("id:split-bm >> id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:fp-bookmarks-lit") && !shows(&app, "id:insp-name-lit") && !shows(&app, "id:focus-tab-1-lit"), "{:?}", texts(&app));
    // A press on the tab row's tab lights the Focus Tab.
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:focus-tab-1-lit") && !shows(&app, "id:fp-bookmarks-lit"), "{:?}", texts(&app));
    // Each side part is full height: its bar is level with the tab row.
    assert!((middle(&app, "id:left-bm").1 - middle(&app, "id:bv-tabs").1).abs() < 6.0, "Bookmarks' bar beside the tab row");
    // The Focus Tab to the Left too: three parts side by side, no tab row left, the last one fills the rest.
    app.right_click("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Left").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:left-fp") && shows(&app, "id:left-bm") && shows(&app, "id:right-insp") && !shows(&app, "id:bv-tabs"), "{:?}", texts(&app));
    let (f, b, i) = (middle(&app, "id:split-fp").0, middle(&app, "id:split-bm").0, middle(&app, "id:split-insp").0);
    assert!(f < b && b < i, "Focus Tab, Bookmarks, Inspector from left to right: {f} {b} {i}");
    assert!(kept(&cfg).contains("place.focus\tleft") && kept(&cfg).contains("place.bookmarks\tleft") && kept(&cfg).contains("place.inspector\tright"), "{}", kept(&cfg));
    // Bookmarks' place icon dropped left of Focus Tab puts Bookmarks first.
    app.press("id:split-bm >> id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    let (gx, gy) = middle(&app, "id:split-bm >> id:bm-place");
    let (fx, fy) = middle(&app, "id:split-fp");
    app.drag_and_hold("id:split-bm >> id:bm-place", Point { x: Points(fx - 40.0 - gx), y: Points(fy - gy) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    app.drop_held().unwrap();
    settle(&mut app, 250);
    let (f, b, i) = (middle(&app, "id:split-fp").0, middle(&app, "id:split-bm").0, middle(&app, "id:split-insp").0);
    assert!(b < f && f < i, "Bookmarks, Focus Tab, Inspector from left to right: {b} {f} {i}");
    assert!(kept(&cfg).contains("order\tbookmarks focus"), "{}", kept(&cfg));
    // Inspector's place icon dropped onto the right half of Bookmarks moves it from Right to Left, between them.
    app.press("id:split-insp >> id:insp-name").unwrap();
    settle(&mut app, 100);
    let (gx, gy) = middle(&app, "id:split-insp >> id:insp-place");
    let (bx, by) = middle(&app, "id:split-bm");
    app.drag_and_hold("id:split-insp >> id:insp-place", Point { x: Points(bx + 40.0 - gx), y: Points(by - gy) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    app.drop_held().unwrap();
    settle(&mut app, 250);
    assert!(shows(&app, "id:left-insp") && !shows(&app, "id:right-insp"), "{:?}", texts(&app));
    let (f, b, i) = (middle(&app, "id:split-fp").0, middle(&app, "id:split-bm").0, middle(&app, "id:split-insp").0);
    assert!(b < i && i < f, "Bookmarks, Inspector, Focus Tab from left to right: {b} {i} {f}");
    palette(&mut app, "move inspector to the right", "bottom_view.inspector_split");
    assert!(shows(&app, "id:right-insp"), "{:?}", texts(&app));
    // Only the active island shows its action buttons.
    assert!(shows(&app, "id:split-insp >> id:insp-place") && !shows(&app, "id:split-fp >> id:fp-place"));
    app.press("id:split-fp >> id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:split-fp >> id:fp-place") && !shows(&app, "id:split-insp >> id:insp-place"));
    app.press("id:split-fp >> id:fp-place").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Back to tab").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-tabs") && !shows(&app, "id:split-fp") && shows(&app, "id:fp-find"), "{:?}", texts(&app));
    // ⌘J hides it all and brings it back with the same split.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:focus") && !shows(&app, "id:split-bm"));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:left-bm"), "kept the split: {:?}", texts(&app));
    // Back to tab from its bar's place icon (focus Bookmarks first so its action buttons show).
    app.press("id:split-bm >> id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    app.press("id:split-bm >> id:bm-place").unwrap();
    settle(&mut app, 100);
    assert_eq!(checked(&app), vec!["Left"]);
    app.choose_menu_item("Back to tab").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:split-bm") && shows(&app, "id:fp-bookmarks") && shows(&app, "id:bookmarks"));

    // The palette's Right, Tab, Left, then Tab.
    palette(&mut app, "move inspector to the right", "bottom_view.inspector_split");
    assert!(shows(&app, "id:right-insp"), "{:?}", texts(&app));
    palette(&mut app, "move inspector to a tab", "bottom_view.inspector_tab");
    assert!(shows(&app, "id:bv-tab-insp") && !shows(&app, "id:split-insp"));
    palette(&mut app, "move inspector to the left", "bottom_view.inspector_left");
    assert!(shows(&app, "id:left-insp"), "{:?}", texts(&app));
    palette(&mut app, "move inspector to a tab", "bottom_view.inspector_tab");

    // Open in new window (a right click on its tab): a window of its own, a chip in the row.
    app.right_click("id:bv-tab-insp").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Left", "Right", "Open in new window"]);
    app.choose_menu_item("Open in new window").unwrap();
    settle(&mut app, 250);
    assert!(app.window_ids().unwrap().iter().any(|id| id == "bottom-inspector"), "{:?}", app.window_ids());
    assert!(shows(&app, "id:bv-chip-insp") && !shows(&app, "id:bv-tab-insp"));
    // Hidden (the status bar's button: the new window has the keys), the Bottom View leaves the window open.
    app.press("id:bottom-view").unwrap();
    settle(&mut app, 150);
    assert!(app.window_ids().unwrap().iter().any(|id| id == "bottom-inspector"), "{:?}", app.window_ids());
    assert!(!shows(&app, "id:focus"), "{:?}", texts(&app));
    app.press("id:bottom-view").unwrap();
    settle(&mut app, 150);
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

    // Kept for a restart: a second Bookmarks list, the Bookmarks on the
    // Right, the Inspector tab open; not the second Focus Tab, nor that the
    // Bottom View showed.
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
    app.choose_menu_item("Right").unwrap();
    settle(&mut app, 200);
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 200);
    drop(app);
    let mut app = start(&log);
    assert!(!shows(&app, "id:focus"), "hidden after a restart: {:?}", texts(&app));
    assert!(!kept(&cfg).contains("shown"), "{}", kept(&cfg));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:focus") && shows(&app, "id:right-bm") && shows(&app, "id:inspector"), "restart: {:?}", texts(&app));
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
    app.hover("id:fp-bookmarks").unwrap();
    app.hover("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:split-bm") && shows(&app, "id:split-bm >> id:bm-list-2-close") && shows(&app, "id:inspector"), "{:?}", texts(&app));

    // Reset Panel Layout: every part a tab again, first sizes.
    palette(&mut app, "reset panel layout", "bottom_view.reset");
    assert!(!shows(&app, "id:split-bm") && shows(&app, "id:fp-bookmarks"), "{:?}", texts(&app));
    assert!(kept(&cfg).contains("place.bookmarks\ttab") && kept(&cfg).contains("bottom_h\t300"), "{}", kept(&cfg));

    // Holding or dragging a tab or the `+` button NEVER enters drag mode;
    // ONLY holding/dragging the place icon (`{id}-place`) enters drag mode.
    assert!(middle(&app, "id:bv-group-fp").0 < middle(&app, "id:bv-group-bm").0);
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bookmarks") && shows(&app, "id:bm-place") && shows(&app, "id:new-bookmarks"), "{:?}", texts(&app));
    assert!(middle(&app, "id:bv-group-fp").0 < middle(&app, "id:bv-group-bm").0, "no reorder on quick click");
    app.drag_and_hold("id:fp-bookmarks", Point { x: Points(-120.0), y: Points(0.0) }, hold_drag()).unwrap();
    settle(&mut app, 100);
    assert!(middle(&app, "id:bv-group-fp").0 < middle(&app, "id:bv-group-bm").0, "tab drag must NOT reorder");
    app.drop_held().unwrap();
    settle(&mut app, 100);

    app.drag_and_hold("id:new-bookmarks", Point { x: Points(-120.0), y: Points(0.0) }, hold_drag()).unwrap();
    settle(&mut app, 100);
    assert!(middle(&app, "id:bv-group-fp").0 < middle(&app, "id:bv-group-bm").0, "+ button drag must NOT reorder");
    app.drop_held().unwrap();
    settle(&mut app, 100);

    // Held left of Focus, Bookmarks' place icon slides the boxes to the new
    // order (no overlay) and changes nothing yet; the drop commits it.
    let (bx, by) = middle(&app, "id:bm-place");
    let (fx, fy) = middle(&app, "id:bv-group-fp");
    app.drag_and_hold("id:bm-place", Point { x: Points(fx - 20.0 - bx), y: Points(fy - by) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(middle(&app, "id:bv-group-bm").0 < middle(&app, "id:bv-group-fp").0, "the boxes slid while held");
    assert!(!shows(&app, "id:bv-drop-zone"), "no overlay along the tab row");
    assert!(!kept(&cfg).contains("order\tbookmarks focus"), "nothing changed before the drop: {}", kept(&cfg));
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(middle(&app, "id:bv-group-bm").0 < middle(&app, "id:bv-group-fp").0);
    assert!(kept(&cfg).contains("order\tbookmarks focus"), "{}", kept(&cfg));

    // Dropping Inspector's place icon in the right body detaches it to Right.
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 100);
    let (ix, _iy) = middle(&app, "id:insp-place");
    let fb = app.screen().layout("id:focus").unwrap().unwrap().bounds;
    let right_x = fb.origin.x.0 + fb.size.width.0 - 40.0;
    // Held in the middle of the body: a dead zone, no overlay, and the drop changes nothing.
    let mid_x = fb.origin.x.0 + fb.size.width.0 / 2.0;
    app.drag_and_hold("id:insp-place", Point { x: Points(mid_x - ix), y: Points(80.0) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:bv-drop-zone"), "no overlay in the dead zone: {:?}", texts(&app));
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-tab-insp") && !shows(&app, "id:right-insp"), "a drop in the dead zone changes nothing: {:?}", texts(&app));
    // Held in the right band (the path crossed the tab row and the body on
    // the way, and the drag went on): the overlay with "Move here" shows where
    // it would go, the Inspector still a tab; the drop moves it there.
    let (ix, _iy) = middle(&app, "id:insp-place");
    app.drag_and_hold("id:insp-place", Point { x: Points(right_x - ix), y: Points(80.0) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-drop-zone") && has(&app, "Move here"), "overlay in the right band: {:?}", texts(&app));
    assert!(middle(&app, "id:bv-drop-zone").0 > fb.origin.x.0 + fb.size.width.0 / 2.0, "over the right half");
    assert!(shows(&app, "id:bv-tab-insp") && !shows(&app, "id:right-insp"), "nothing moved before the drop");
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:bv-drop-zone"), "the overlay goes with the drop");
    assert!(shows(&app, "id:right-insp") && kept(&cfg).contains("place.inspector\tright"), "{}", kept(&cfg));
    // A normal quick click on insp-place afterwards still opens the places menu.
    app.press("id:split-insp >> id:insp-place").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Left", "Right", "Open in new window", "Back to tab"]);
    app.close_menu().unwrap();
    settle(&mut app, 100);

    // Dropping Inspector's place icon in the tab row merges it back.
    let (sx, sy) = middle(&app, "id:split-insp >> id:insp-place");
    let (tx, ty) = middle(&app, "id:bv-tabs");
    app.drag_and_hold("id:split-insp >> id:insp-place", Point { x: Points(tx - sx), y: Points(ty - sy) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-tab-insp") && !shows(&app, "id:right-insp"));

    // Tab anchor invariant: only Focus in Tab, Inspector in Right; dragging Focus's place icon past Inspector's midpoint
    // flips Inspector to Left while Focus remains in Tab.
    palette(&mut app, "reset panel layout", "bottom_view.reset");
    palette(&mut app, "move inspector to the right", "bottom_view.inspector_split");
    app.right_click("id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Open in new window").unwrap();
    settle(&mut app, 200);
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:bv-tabs >> id:focus-tab-1") && shows(&app, "id:fp-place") && shows(&app, "id:right-insp"));
    let (fx, fy) = middle(&app, "id:fp-place");
    let (ix, iy) = middle(&app, "id:split-insp");
    app.drag_and_hold("id:fp-place", Point { x: Points(ix + 30.0 - fx), y: Points(iy - fy) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:left-insp") && !shows(&app, "id:right-insp"), "Inspector flipped to Left: {:?}", texts(&app));
    assert!(shows(&app, "id:bv-tabs >> id:focus-tab-1"), "Focus remains in Tab: {:?}", texts(&app));

    // Merge two split islands: Focus in Tab, Inspector in Right; dragging Focus's place icon onto Inspector's tab bar
    // merges both into a single unified Tab region.
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    palette(&mut app, "reset panel layout", "bottom_view.reset");
    palette(&mut app, "move inspector to the right", "bottom_view.inspector_split");
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:right-insp") && shows(&app, "id:fp-place"));
    let (fx, fy) = middle(&app, "id:fp-place");
    let (ix, iy) = middle(&app, "id:split-insp >> id:insp-name");
    app.drag_and_hold("id:fp-place", Point { x: Points(ix - fx), y: Points(iy - fy) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-tab-insp") && !shows(&app, "id:right-insp"), "merged two islands via tab bar: {:?}", texts(&app));

    // Also when no Tab column exists (Inspector in Left, Bookmarks in Right, Focus in Right):
    // dragging Focus's place icon onto Inspector's tab (insp-name) merges both into Tab.
    palette(&mut app, "reset panel layout", "bottom_view.reset");
    palette(&mut app, "move inspector to the left", "bottom_view.inspector_left");
    app.right_click("id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Right").unwrap();
    settle(&mut app, 150);
    app.right_click("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Right").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:left-insp") && shows(&app, "id:right-fp") && !shows(&app, "id:bv-tabs"));
    let (fx, fy) = middle(&app, "id:split-fp >> id:fp-place");
    let (ix, iy) = middle(&app, "id:split-insp >> id:insp-name");
    app.drag_and_hold("id:split-fp >> id:fp-place", Point { x: Points(ix - fx), y: Points(iy - fy) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-tab-insp") && shows(&app, "id:bv-tabs >> id:focus-tab-1") && !shows(&app, "id:left-insp"), "merged Focus and Inspector into Tab: {:?}", texts(&app));

    // Also drag Bookmarks (still on Right) via its place icon onto Focus (now in Tab) to merge Bookmarks in with Focus.
    assert!(shows(&app, "id:right-bm") && shows(&app, "id:bv-tabs >> id:focus-tab-1"));
    app.press("id:split-bm >> id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    let (bx, by) = middle(&app, "id:split-bm >> id:bm-place");
    let (fx, fy) = middle(&app, "id:focus-tab-1");
    app.drag_and_hold("id:split-bm >> id:bm-place", Point { x: Points(fx - bx), y: Points(fy - by) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    app.drop_held().unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bv-tabs >> id:fp-bookmarks") && !shows(&app, "id:right-bm"), "merged Bookmarks with Focus: {:?}", texts(&app));

    // Escape cancels a native drag before its drop handler changes the layout.
    app.press("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    palette(&mut app, "reset panel layout", "bottom_view.reset");
    app.press("id:bv-tab-insp").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:bv-tab-insp") && shows(&app, "id:insp-place") && !shows(&app, "id:right-insp"));
    let (ix, _iy) = middle(&app, "id:insp-place");
    let fb = app.screen().layout("id:focus").unwrap().unwrap().bounds;
    let right_x = fb.origin.x.0 + fb.size.width.0 - 40.0;
    app.drag_and_hold("id:insp-place", Point { x: Points(right_x - ix), y: Points(80.0) }, hold_drag()).unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-drop-zone"), "overlay before Escape: {:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:bv-drop-zone"), "Escape takes the overlay away");
    assert!(shows(&app, "id:bv-tab-insp") && !shows(&app, "id:right-insp"), "Escape leaves the un-dropped Inspector in its Tab: {:?}", texts(&app));
    app.drop_held().unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bv-tab-insp") && !shows(&app, "id:right-insp"));

    let _ = std::fs::remove_dir_all(&root);
}
