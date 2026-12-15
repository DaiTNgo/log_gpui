//! Column Resize (headless, `nsh-testing`; openspec `column-resize`): every
//! Column Header of the Main View and of the Bottom View has a Column Resize
//! Handle (`<id>-resize-<key>`: `columns-resize-module`,
//! `fp-columns-resize-module`), but MESSAGE. Dragging it moves a guide line
//! only: the header and the rows stay where they are; on release the column
//! has its new width, once, in both views. Esc during the drag cancels, and
//! the width stops at the floor (40 px). A double click on the handle, the
//! palette's "Columns: Auto-fit All" and the header menu's "Auto-fit all
//! columns" put columns back to Auto-fit. A width set by hand is kept while
//! the column is switched off, is the Log Space's own, and ⌘Z does not undo
//! it. In a Live Log Space an Auto column grows with a longer value and does
//! not shrink after Clear; a column set by hand stays as it is. (A width
//! kept over a restart: `log_space_persistence.rs`; what a release draws
//! again: `column_resize_redraws.rs`.) The Live part runs over a
//! `FakeRemote`: no network. Its own test binary (one test: the config
//! folder, the open path and the fake are the process's).

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Point, Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::{DragOptions, Headless};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// The narrowest a column goes (px), by hand.
const FLOOR: f32 = 40.0;

// The MODULE of line 1 is long, so that MODULE can be made narrower by 60 px
// and still be wider than the floor.
const CR1: &str = "\
2026-12-08 10:00:01.000 INFO com.example.payments.gateway msg one
2026-12-08 10:00:02.000 WARN api msg two
2026-12-08 10:00:03.000 ERROR db msg three
2026-12-08 10:00:04.000 INFO api msg four
";

// The same, and one line more (so that "5 lines" tells the two Log Spaces apart).
const CR2: &str = "\
2026-12-08 10:00:01.000 INFO com.example.payments.gateway msg one
2026-12-08 10:00:02.000 WARN api msg two
2026-12-08 10:00:03.000 ERROR db msg three
2026-12-08 10:00:04.000 INFO api msg four
2026-12-08 10:00:05.000 INFO api msg five
";

const FORMATS: &str = r#"{"formats":[
{"id":"fmt-cr","name":"cr","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{NOTSPACE:module} %{GREEDY:message}","globs":["*.log"]}
]}"#;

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

/// Waits up to 3 s for `f`.
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).collect()
}

/// Where `id` is: left edge, top edge, width, height.
fn rect(app: &Headless, id: &str) -> (f32, f32, f32, f32) {
    let b = app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds;
    (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
}

fn width(app: &Headless, id: &str) -> f32 {
    rect(app, id).2
}

fn left(app: &Headless, id: &str) -> f32 {
    rect(app, id).0
}

fn near(a: f32, b: f32, tol: f32, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} vs {b}");
}

/// One of the two views: the ids of its header, handle and cells.
struct Side {
    name: &'static str,
    head: fn(&str) -> String,
    handle: fn(&str) -> String,
    /// The cell of column `key` on line `line` (1-based).
    cell: fn(&str, usize) -> String,
}

const MAIN: Side = Side {
    name: "Main View",
    head: |k| format!("columns-head-{k}"),
    handle: |k| format!("columns-resize-{k}"),
    cell: |k, l| if k == "message" { format!("msg-{l}") } else { format!("cell-{k}-{l}") },
};

const PANE: Side = Side {
    name: "Bottom View",
    head: |k| format!("fp-columns-head-{k}"),
    handle: |k| format!("fp-columns-resize-{k}"),
    cell: |k, l| if k == "message" { format!("fp-msg-{l}") } else { format!("fp-{k}-{l}") },
};

/// Column `key` is `expect` wide (within `tol`) in the header and in the
/// first cell of both views: one width for both.
fn is_wide(app: &Headless, key: &str, expect: f32, tol: f32, what: &str) {
    for side in [&MAIN, &PANE] {
        near(width(app, &(side.head)(key)), expect, tol, &format!("{what}: {} header {key}", side.name));
        near(width(app, &(side.cell)(key, 1)), expect, tol, &format!("{what}: {} cell {key}", side.name));
    }
}

/// What a drag must not move: the headers, the first rows and their cells of both views.
fn still(app: &Headless) -> Vec<(String, (f32, f32, f32, f32))> {
    let mut ids: Vec<String> = vec!["row-0".into(), "row-1".into(), "fp-row-1".into(), "fp-row-2".into()];
    for side in [&MAIN, &PANE] {
        for k in ["time", "level", "module", "message"] {
            ids.push((side.head)(k));
            for l in 1..=4 {
                ids.push((side.cell)(k, l));
            }
        }
    }
    ids.into_iter().map(|id| (id.clone(), rect(app, &id))).collect()
}

fn pointer(dx: f32) -> Point<Points> {
    Point { x: Points(dx), y: Points(0.0) }
}

/// The pointer goes down on the handle `id` and moves by `dx`, and stays down.
fn hold(app: &mut Headless, id: &str, dx: f32) {
    app.drag_and_hold(&format!("id:{id}"), pointer(dx), DragOptions::default()).unwrap();
    settle(app, 150);
}

/// The pointer held down lets go.
fn release(app: &mut Headless) {
    app.drop_held().unwrap();
    settle(app, 300);
}

/// A drag of the handle `id` by `dx`, let go.
fn resize(app: &mut Headless, id: &str, dx: f32) {
    hold(app, id, dx);
    release(app);
}

/// A double click on the handle `id`.
fn double_click(app: &mut Headless, id: &str) {
    app.press(&format!("id:{id}")).unwrap();
    app.press(&format!("id:{id}")).unwrap();
    settle(app, 300);
}

/// Runs a command of the palette by its name.
fn palette(app: &mut Headless, name: &str) {
    app.press_key("mod+k").unwrap();
    settle(app, 200);
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", name).unwrap();
    settle(app, 150);
    app.submit("id:pal-input").unwrap();
    settle(app, 300);
}

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    assert!(Store::load().devices().iter().any(|d| d.name == "prod-2"));
}

/// A line of the Live file with the MODULE `module`.
fn live_line(i: usize, module: &str) -> String {
    format!("2026-12-08 10:{:02}:{:02}.000 INFO {module} msg {i}\n", i / 60, i % 60)
}

#[test]
fn a_column_is_resized_by_its_handle_and_auto_fit_puts_it_back() {
    let root = std::env::temp_dir().join(format!("log_nsh_column_resize_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("logs")).unwrap();
    let (cr1, cr2) = (root.join("logs/cr1.log"), root.join("logs/cr2.log"));
    std::fs::write(&cr1, CR1).unwrap();
    std::fs::write(&cr2, CR2).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    std::fs::write(root.join("cfg/log_formats.json"), FORMATS).unwrap();
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    fake.put(APP, &(0..6).map(|i| live_line(i, "api")).collect::<String>());
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(Some(cr1.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    until(&mut app, "read", |a| has(a, "4 lines") && shows(a, "columns-head-module") && shows(a, "cell-module-4"));

    // The Bottom View lists every line (Search "msg").
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    app.type_text("id:search", "msg").unwrap();
    until(&mut app, "the Bottom View lists", |a| shows(a, "fp-row-4") && shows(a, "fp-module-4") && shows(a, "fp-columns-head-module"));
    settle(&mut app, 200);

    // ---- A handle on every column but MESSAGE, in both views.
    for side in [&MAIN, &PANE] {
        for k in ["time", "level", "module"] {
            assert!(shows(&app, &(side.handle)(k)), "{}: a handle on {k}: {:?}", side.name, texts(&app));
        }
        assert!(!shows(&app, &(side.handle)("message")), "{}: no handle on MESSAGE", side.name);
        assert!(app.press(&format!("id:{}", (side.handle)("message"))).is_err(), "{}: nothing to press on MESSAGE", side.name);
    }
    let (time0, level0, module0) = (width(&app, "columns-head-time"), width(&app, "columns-head-level"), width(&app, "columns-head-module"));
    assert!(module0 > 150.0, "MODULE is as wide as its longest value: {module0}");
    for (k, w) in [("time", time0), ("level", level0), ("module", module0)] {
        is_wide(&app, k, w, 1.0, "Auto-fit to begin with");
    }
    // MESSAGE is as wide as it was; it starts where MODULE ends.
    let msg0 = left(&app, "msg-1");

    // ---- 6.1: the pointer down on MODULE's handle and moved 60 px to the left: a guide line only, nothing else moves.
    let before = still(&app);
    hold(&mut app, "columns-resize-module", -60.0);
    let during = still(&app);
    for ((id, was), (_, now)) in before.iter().zip(during.iter()) {
        near(was.0, now.0, 0.01, &format!("{id} left, during the drag"));
        near(was.1, now.1, 0.01, &format!("{id} top, during the drag"));
        near(was.2, now.2, 0.01, &format!("{id} width, during the drag"));
        near(was.3, now.3, 0.01, &format!("{id} height, during the drag"));
    }
    // Let go: MODULE is 60 px narrower in both views, and MESSAGE starts 60 px to the left.
    release(&mut app);
    is_wide(&app, "module", module0 - 60.0, 2.0, "MODULE let go 60 px to the left");
    near(left(&app, "msg-1"), msg0 - 60.0, 2.0, "MESSAGE follows MODULE");
    near(left(&app, "fp-msg-1"), msg0 - 60.0, 2.0, "MESSAGE follows MODULE in the Bottom View");
    // The others are as they were.
    is_wide(&app, "time", time0, 1.0, "TIMESTAMP is as it was");
    is_wide(&app, "level", level0, 1.0, "LEVEL is as it was");
    let module1 = module0 - 60.0;

    // ---- 6.1: the Bottom View's handle sets the width of both views.
    resize(&mut app, "fp-columns-resize-level", 30.0);
    is_wide(&app, "level", level0 + 30.0, 2.0, "LEVEL let go in the Bottom View");
    let level1 = level0 + 30.0;

    // ---- 6.4: ⌘Z does not undo a width.
    // (The keyboard goes to the Main View first, out of the Search field, whose own ⌘Z edits its text.)
    app.press("id:row-1").unwrap();
    settle(&mut app, 100);
    app.press_key("mod+z").unwrap();
    settle(&mut app, 300);
    is_wide(&app, "module", module1, 2.0, "⌘Z leaves MODULE");
    is_wide(&app, "level", level1, 2.0, "⌘Z leaves LEVEL");

    // ---- 6.2: Esc during a drag cancels it: the guide goes, the width stays.
    hold(&mut app, "columns-resize-module", -40.0);
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    release(&mut app);
    is_wide(&app, "module", module1, 1.0, "Esc cancels the drag");
    // The same in the Bottom View.
    hold(&mut app, "fp-columns-resize-module", 50.0);
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    release(&mut app);
    is_wide(&app, "module", module1, 1.0, "Esc cancels the drag in the Bottom View");

    // ---- 6.2: dragged far past the left edge of the column, the width stops at the floor.
    hold(&mut app, "columns-resize-level", -3000.0);
    // Still nothing moved while the pointer is far away.
    near(width(&app, "columns-head-level"), level1, 1.0, "LEVEL does not move during the drag");
    release(&mut app);
    is_wide(&app, "level", FLOOR, 1.0, "LEVEL at the floor");
    assert!(shows(&app, "columns-resize-level") && shows(&app, "fp-columns-resize-level"), "the handle of a column at the floor is still there");
    // Its handle still drags: wider again.
    resize(&mut app, "columns-resize-level", 25.0);
    is_wide(&app, "level", FLOOR + 25.0, 2.0, "LEVEL widened from the floor");

    // ---- 6.3: a double click on a handle puts the column back to Auto-fit.
    double_click(&mut app, "columns-resize-module");
    is_wide(&app, "module", module0, 1.0, "double click on MODULE's handle");
    // The other columns are still as set by hand.
    is_wide(&app, "level", FLOOR + 25.0, 2.0, "LEVEL is kept by MODULE's Auto-fit");
    // The Bottom View's handle does the same.
    double_click(&mut app, "fp-columns-resize-level");
    is_wide(&app, "level", level0, 1.0, "double click on LEVEL's handle in the Bottom View");

    // ---- 6.3: "Columns: Auto-fit All" puts every column back.
    resize(&mut app, "columns-resize-module", -50.0);
    resize(&mut app, "columns-resize-time", -20.0);
    is_wide(&app, "module", module0 - 50.0, 2.0, "MODULE set again");
    is_wide(&app, "time", time0 - 20.0, 2.0, "TIMESTAMP set");
    palette(&mut app, "auto-fit all");
    assert!(!shows(&app, "palette"), "running a command closes the palette: {:?}", texts(&app));
    is_wide(&app, "module", module0, 1.0, "Auto-fit All, MODULE");
    is_wide(&app, "time", time0, 1.0, "Auto-fit All, TIMESTAMP");
    is_wide(&app, "level", level0, 1.0, "Auto-fit All, LEVEL");

    // ---- 6.3: "Auto-fit all columns" in the menu of a Column Header, in either view.
    resize(&mut app, "columns-resize-module", -50.0);
    app.right_click("id:columns-head-time").unwrap();
    settle(&mut app, 100);
    assert!(menu(&app).iter().any(|l| l == "Auto-fit all columns"), "the menu of TIMESTAMP's header: {:?}", menu(&app));
    app.choose_menu_item("Auto-fit all columns").unwrap();
    settle(&mut app, 300);
    is_wide(&app, "module", module0, 1.0, "the header menu's Auto-fit all columns");
    resize(&mut app, "columns-resize-module", -50.0);
    app.right_click("id:fp-columns-head-level").unwrap();
    settle(&mut app, 100);
    assert!(menu(&app).iter().any(|l| l == "Auto-fit all columns"), "the menu of LEVEL's header in the Bottom View: {:?}", menu(&app));
    app.choose_menu_item("Auto-fit all columns").unwrap();
    settle(&mut app, 300);
    is_wide(&app, "module", module0, 1.0, "the Bottom View header menu's Auto-fit all columns");
    assert!(menu(&app).is_empty(), "the menu closed: {:?}", menu(&app));

    // ---- 6.4: a width set by hand stays while the column is switched off.
    resize(&mut app, "columns-resize-module", -60.0);
    is_wide(&app, "module", module1, 2.0, "MODULE set to keep");
    let kept = width(&app, "columns-head-module");
    app.press("id:panel-columns").unwrap();
    until(&mut app, "Columns", |a| shows(a, "col-module"));
    app.press("id:col-module").unwrap();
    until(&mut app, "MODULE off", |a| !shows(a, "columns-head-module") && !shows(a, "fp-columns-head-module"));
    app.press("id:col-module").unwrap();
    until(&mut app, "MODULE on", |a| shows(a, "columns-head-module") && shows(a, "fp-columns-head-module") && shows(a, "cell-module-1"));
    settle(&mut app, 300);
    is_wide(&app, "module", kept, 1.0, "MODULE switched off and on");

    // ---- 6.4: another Log Space has its own widths (every column Auto), the first keeps its own.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &cr2.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.submit("id:pk-input").unwrap();
    until(&mut app, "the second Log Space", |a| has(a, "5 lines") && shows(a, "columns-head-module") && shows(a, "cell-module-5"));
    settle(&mut app, 300);
    near(width(&app, "columns-head-module"), module0, 1.0, "the second Log Space: MODULE is Auto");
    near(width(&app, "cell-module-1"), module0, 1.0, "the second Log Space: its cells too");
    app.press("id:tab-1").unwrap();
    until(&mut app, "the first Log Space", |a| has(a, "4 lines") && shows(a, "columns-head-module"));
    settle(&mut app, 300);
    near(width(&app, "columns-head-module"), kept, 1.0, "the first Log Space keeps what was set");
    near(width(&app, "cell-module-1"), kept, 1.0, "the first Log Space: its cells too");
    // A width set in the first does not reach the second, and the other way round.
    app.press("id:tab-2").unwrap();
    until(&mut app, "the second Log Space again", |a| has(a, "5 lines") && shows(a, "columns-head-module"));
    settle(&mut app, 300);
    resize(&mut app, "columns-resize-module", -30.0);
    near(width(&app, "columns-head-module"), module0 - 30.0, 2.0, "the second Log Space: MODULE set");
    app.press("id:tab-1").unwrap();
    until(&mut app, "the first Log Space once more", |a| has(a, "4 lines") && shows(a, "columns-head-module"));
    settle(&mut app, 300);
    near(width(&app, "columns-head-module"), kept, 1.0, "the first Log Space is as it was");

    // ---- 6.6: a Live Log Space. An Auto column grows with a longer value, does not shrink after Clear;
    // a column set by hand stays as it is.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{APP}")).unwrap();
    until(&mut app, "typed file", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "6 lines") && shows(a, "row-5") && shows(a, "columns-head-module"));
    // Auto-detect does not take a MODULE out of these lines: the Log Format "cr" does.
    let tab = (0..64).rev().find(|n| shows(&app, &format!("tab-{n}"))).unwrap();
    app.right_click(&format!("id:space-{tab}")).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Log Format > cr").unwrap();
    until(&mut app, "the Log Format cr on the Live Log Space", |a| has(a, "msg 5"));
    settle(&mut app, 300);
    let live0 = width(&app, "columns-head-module");
    near(width(&app, "cell-module-1"), live0, 1.0, "Live: the cells are as wide as the header");
    assert!(live0 < 100.0, "Live: MODULE starts as wide as 'api' needs: {live0}");
    // A longer MODULE: the column grows to hold it.
    fake.grow(APP, &live_line(6, "checkout.payments.gateway"));
    until(&mut app, "a longer MODULE", |a| has(a, "7 lines") && shows(a, "cell-module-7"));
    settle(&mut app, 400);
    let live1 = width(&app, "columns-head-module");
    assert!(live1 > live0 + 80.0, "Live: MODULE grew: {live0} → {live1}");
    near(width(&app, "cell-module-7"), live1, 1.0, "Live: the new cell is as wide as the header");
    near(width(&app, "cell-module-1"), live1, 1.0, "Live: the cells of the other lines too");
    // Clear: the column does not shrink.
    app.press("id:live-clear").unwrap();
    until(&mut app, "cleared", |a| has(a, "0 lines"));
    settle(&mut app, 300);
    near(width(&app, "columns-head-module"), live1, 1.0, "Live: MODULE after Clear");
    fake.grow(APP, &live_line(7, "api"));
    until(&mut app, "a short MODULE after Clear", |a| has(a, "1 lines") && shows(a, "cell-module-1"));
    settle(&mut app, 400);
    near(width(&app, "columns-head-module"), live1, 1.0, "Live: MODULE after Clear and a short value");
    near(width(&app, "cell-module-1"), live1, 1.0, "Live: the cell after Clear");
    // Set by hand: a longer MODULE does not change it.
    resize(&mut app, "columns-resize-module", -50.0);
    let by_hand = width(&app, "columns-head-module");
    near(by_hand, live1 - 50.0, 2.0, "Live: MODULE set by hand");
    fake.grow(APP, &live_line(8, "checkout.payments.gateway.timeout-handler"));
    until(&mut app, "the longest MODULE", |a| has(a, "2 lines") && shows(a, "cell-module-2"));
    settle(&mut app, 600);
    near(width(&app, "columns-head-module"), by_hand, 1.0, "Live: MODULE set by hand stays");
    near(width(&app, "cell-module-2"), by_hand, 1.0, "Live: the cell of the longest value is as wide as the header");
    // Auto-fit takes the longest value seen.
    double_click(&mut app, "columns-resize-module");
    assert!(width(&app, "columns-head-module") > live1 + 50.0, "Live: Auto-fit holds the longest MODULE: {}", width(&app, "columns-head-module"));
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
