//! How many views a row is (headless, `nsh-testing`; openspec
//! `fewer-views-per-row`, spec view-memory "Hàng không có view thừa"): in the
//! Parsed View and in the Focus Tab, a plain row (no Marker, no Bookmark, no
//! Time Gap or Break, the pointer off the Gutter) has a Gutter of two views
//! (its frame and its number) and each of its five cells (TIMESTAMP, SOURCE,
//! LEVEL, MODULE, MESSAGE) is exactly one view, its text, with no view around
//! it; a row with a Marker (ERROR, WARN) has one more view in its Gutter; the
//! rule of TIMESTAMP is one view for the whole list (`col-rules`,
//! `col-rule-time`; the Gutter's edge is its own border), in the Main View's
//! `gridbox` and in the Focus Tab's `fp-hscroll`, not one per row.
//!
//! Views are counted by walking the mounted tree (`Screen::layout_nodes`:
//! every node has its `parent`; a span of text is not a node) from the
//! row's own test id. What this cannot see: a view's border (a right border
//! of TIMESTAMP on each row would be style, not a view), so "no row has its
//! own rule" is shown by the exact view count of each row and by the rules
//! existing once. Its own test binary (the open path and the config folder
//! are one per process). Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_core::{NodeId, ViewKind};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, LayoutNode};
use std::collections::HashMap;
use std::time::Duration;

// One Log Format for both files (its glob), so MODULE is a column. The merged
// order by time: 1 api1 INFO, 2 api2 INFO, 3 api1 ERROR (a Marker), 4 api2 INFO.
const API1: &str = "\
2026-12-08 10:00:01.000 INFO api order one
2026-12-08 10:00:03.000 ERROR api order boom
";

const API2: &str = "\
2026-12-08 10:00:02.000 INFO worker order two
2026-12-08 10:00:04.000 INFO worker order four
";

const FORMATS: &str = r#"{"formats":[
{"id":"fmt-rows","name":"rows","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{NOTSPACE:module} %{GREEDY:message}","globs":["api*.log"]}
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

fn wait_until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..80 {
        if ok(app) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{what}: {:?}", texts(app));
}

/// The mounted views, with their children (a view's index in `nodes`).
struct Tree {
    nodes: Vec<LayoutNode>,
    kids: HashMap<NodeId, Vec<usize>>,
    at: HashMap<NodeId, usize>,
}

impl Tree {
    fn of(app: &Headless) -> Tree {
        let nodes = app.screen().layout_nodes();
        let mut kids: HashMap<NodeId, Vec<usize>> = HashMap::new();
        let mut at = HashMap::new();
        for (i, n) in nodes.iter().enumerate() {
            kids.entry(n.parent).or_default().push(i);
            at.insert(n.id, i);
        }
        Tree { nodes, kids, at }
    }

    /// Every view with test id `id`.
    fn all(&self, id: &str) -> Vec<usize> {
        (0..self.nodes.len()).filter(|&i| self.nodes[i].test_id.as_deref() == Some(id)).collect()
    }

    fn find(&self, id: &str) -> Option<usize> {
        self.all(id).first().copied()
    }

    fn get(&self, id: &str) -> usize {
        self.find(id).unwrap_or_else(|| panic!("no view {id}"))
    }

    fn children(&self, i: usize) -> &[usize] {
        self.kids.get(&self.nodes[i].id).map_or(&[], |v| v.as_slice())
    }

    /// The view `i` and every view inside it.
    fn subtree(&self, i: usize) -> Vec<usize> {
        let mut out = vec![i];
        let mut next = 0;
        while next < out.len() {
            out.extend_from_slice(self.children(out[next]));
            next += 1;
        }
        out
    }

    fn parent(&self, i: usize) -> Option<usize> {
        self.at.get(&self.nodes[i].parent).copied()
    }

    /// Whether `i` is inside the view with test id `id` (at any depth).
    fn under(&self, i: usize, id: &str) -> bool {
        let mut at = self.parent(i);
        while let Some(p) = at {
            if self.nodes[p].test_id.as_deref() == Some(id) {
                return true;
            }
            at = self.parent(p);
        }
        false
    }

    /// The views with test id `id` that are inside the view `container`.
    fn all_in(&self, id: &str, container: &str) -> Vec<usize> {
        self.all(id).into_iter().filter(|&i| self.under(i, container)).collect()
    }
}

/// The ids of a row's parts in one of the two views, for line `line` (1-based).
struct Names {
    row: fn(usize) -> String,
    gutter: fn(usize) -> String,
    add: fn(usize) -> String,
    /// TIMESTAMP, SOURCE, LEVEL, MODULE, MESSAGE.
    cells: fn(usize) -> [String; 5],
}

const MAIN: Names = Names {
    row: |l| format!("row-{}", l - 1),
    gutter: |l| format!("gutter-{l}"),
    add: |l| format!("bm-add-{l}"),
    cells: |l| [format!("cell-time-{l}"), format!("cell-source-{l}"), format!("cell-level-{l}"), format!("cell-module-{l}"), format!("msg-{l}")],
};

const PANE: Names = Names {
    row: |l| format!("fp-row-{l}"),
    gutter: |l| format!("fp-gutter-{l}"),
    add: |l| format!("fp-add-{l}"),
    cells: |l| [format!("fp-time-{l}"), format!("fp-source-{l}"), format!("fp-level-{l}"), format!("fp-module-{l}"), format!("fp-msg-{l}")],
};

/// A row of `line`: its Gutter is two views (three with a Marker), each cell
/// is one view of text, and nothing else is in the row.
fn check_row(t: &Tree, names: &Names, line: usize, marker: bool) {
    let what = |part: &str| format!("line {line} {part} ({})", (names.row)(line));
    let row = t.get(&(names.row)(line));
    let gutter = t.get(&(names.gutter)(line));
    assert_eq!(t.parent(gutter), Some(row), "{}", what("gutter is a child of its row"));
    assert_eq!(t.nodes[gutter].kind, ViewKind::View, "{}", what("gutter frame is a View"));

    // Gutter: its frame and its number; one more for the Marker's triangle.
    let in_gutter = t.subtree(gutter);
    let want = if marker { 3 } else { 2 };
    assert_eq!(in_gutter.len(), want, "{}: {:?}", what("Gutter views"), in_gutter.iter().map(|&i| (t.nodes[i].kind, t.nodes[i].test_id.clone())).collect::<Vec<_>>());
    assert!(in_gutter[1..].iter().all(|&i| t.nodes[i].kind == ViewKind::Text), "{}", what("the Gutter holds only text under its frame"));
    // The pointer is not over the Gutter, and nothing is in a Bookmark: no "+".
    assert!(t.find(&(names.add)(line)).is_none(), "{}", what("no + on a row the pointer is not over"));

    // Each of the five cells is one view: its text, a child of the row, with nothing inside.
    let cells = (names.cells)(line);
    for id in &cells {
        let c = t.get(id);
        assert_eq!(t.nodes[c].kind, ViewKind::Text, "cell {id} is the text view itself");
        assert_eq!(t.subtree(c).len(), 1, "cell {id} has no view inside it");
        assert_eq!(t.parent(c), Some(row), "cell {id} is a child of its row, no view around it");
    }

    // The row is its Gutter and its five cells: nothing else (no Time Gap, no Break, no per-row rule).
    let parts: Vec<usize> = t.children(row).to_vec();
    assert_eq!(parts.len(), 1 + cells.len(), "{}: {:?}", what("children of the row"), parts.iter().map(|&i| t.nodes[i].test_id.clone()).collect::<Vec<_>>());
    assert_eq!(t.subtree(row).len(), 1 + want + cells.len(), "{}", what("views of the row"));
}

/// The rules of a view (`container` is its horizontal scroll's content): one
/// overlay with one view, TIMESTAMP's rule (the Gutter's edge is its border).
fn check_rules(t: &Tree, container: &str) {
    let overlay = t.all_in("col-rules", container);
    assert_eq!(overlay.len(), 1, "one `col-rules` overlay in {container}");
    for id in ["col-rule-time"] {
        let rule = t.all_in(id, container);
        assert_eq!(rule.len(), 1, "one `{id}` for the whole list in {container}, not one per row");
        assert!(t.under(rule[0], "col-rules"), "`{id}` is part of the overlay");
        assert!(t.nodes[rule[0]].bounds.size.height.0 > 0.0, "`{id}` has a height");
    }
}

#[test]
fn a_row_is_a_gutter_of_two_views_and_one_view_per_cell() {
    let root = std::env::temp_dir().join(format!("log_nsh_row_views_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("logs");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    std::fs::write(root.join("cfg/log_formats.json"), FORMATS).unwrap();
    let (api1, api2) = (dir.join("api1.log"), dir.join("api2.log"));
    std::fs::write(&api1, API1).unwrap();
    std::fs::write(&api2, API2).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(api1));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1500.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    wait_until(&mut app, "read", |a| has(a, "2 lines"));

    // The second file joins the Log Space: SOURCE shows, so there are five columns.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Add files…").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &api2.display().to_string()).unwrap();
    settle(&mut app, 300);
    app.submit("id:pk-input").unwrap();
    wait_until(&mut app, "two files", |a| has(a, "4 lines") && shows(a, "columns-head-source") && shows(a, "cell-module-4"));
    for k in ["time", "source", "level", "module", "message"] {
        assert!(shows(&app, &format!("columns-head-{k}")), "column {k}: {:?}", texts(&app));
    }
    settle(&mut app, 200);

    // ---- The Parsed View: three plain rows, one with a Marker (line 3, ERROR).
    let t = Tree::of(&app);
    for (line, marker) in [(1, false), (2, false), (3, true), (4, false)] {
        check_row(&t, &MAIN, line, marker);
    }
    // The rules: once for the Main View's rows, none yet in the Focus Tab.
    check_rules(&t, "gridbox");
    assert_eq!(t.all("col-rule-time").len(), 1, "TIMESTAMP's rule is one view for all four rows");
    assert_eq!(t.all("col-rule-gutter").len(), 0, "the Gutter's edge is not an overlay view");
    assert_eq!(t.all("col-rules").len(), 1);

    // ---- The Focus Tab: the same four lines through a Search that all of them pass.
    app.press_key("mod+j").unwrap();
    wait_until(&mut app, "the Focus Tab", |a| has(a, "Focus Tab 1"));
    app.type_text("id:search", "order").unwrap();
    wait_until(&mut app, "the Focus Tab lists", |a| has(a, "4 lines") && shows(a, "fp-msg-4") && shows(a, "fp-module-4"));
    settle(&mut app, 200);
    let t = Tree::of(&app);
    for (line, marker) in [(1, false), (2, false), (3, true), (4, false)] {
        check_row(&t, &PANE, line, marker);
    }
    // Both views have their own rules, once each; the rows of the Main View are as before.
    check_rules(&t, "fp-hscroll");
    check_rules(&t, "gridbox");
    assert_eq!(t.all("col-rule-time").len(), 2, "one for the Main View, one for the Focus Tab");
    assert_eq!(t.all("col-rules").len(), 2);
    for (line, marker) in [(1, false), (2, false), (3, true), (4, false)] {
        check_row(&t, &MAIN, line, marker);
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
