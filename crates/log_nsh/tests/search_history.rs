//! Search History (headless, `nsh-testing`): the history of the view bar's
//! Search field and, apart, of Focus Find. Read from `history.tsv` at start
//! and written back; an entry on Enter or the focus leaving, never while
//! typing, never a wrong expression; the clock opens the list (a press in the
//! field does not), ↑↓ / Enter pick and use an entry while it is open and
//! move between the Matches while it is closed; using an entry sets the
//! Regex switch and leaves the Find Filter; × and "Clear history"; shared by
//! two Log Spaces. Its own test binary: no file comes from the command line.
//! Needs the `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

const PAYMENT: &str = "\
2026-12-08 10:00:01.000 INFO api payment started user=7
2026-12-08 10:00:02.000 WARN api payment timeout user=42
2026-12-08 10:00:03.000 INFO api checkout ok user=42
2026-12-08 10:00:04.000 ERROR billing payment refused user=9
2026-12-08 10:00:05.000 INFO api timeout talking to cache
2026-12-08 10:00:06.000 ERROR billing payment timed out user=42
";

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

fn wait_until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if ok(app) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{what}: {:?}", texts(app));
}

/// The open list of `id` (`search-history`, `fp-find-history`) holds
/// exactly `want`, newest first.
fn list_is(app: &Headless, id: &str, want: &[&str]) -> bool {
    let n = (1..=21).take_while(|i| shows(app, &format!("id:{id}-item-{i}"))).count();
    n == want.len() && want.iter().enumerate().all(|(i, t)| shows(app, &format!("id:{id}-item-{} >> text:{t}", i + 1)))
}

fn assert_list(app: &mut Headless, id: &str, want: &[&str]) {
    for _ in 0..20 {
        if list_is(app, id, want) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    let n = (1..=21).take_while(|i| shows(app, &format!("id:{id}-item-{i}"))).count();
    panic!("{id}: want {want:?}, {n} items; {:?}", texts(app));
}

fn open_list(app: &mut Headless, id: &str) {
    app.press(&format!("id:{id}-button")).unwrap();
    wait_until(app, "list opens", |a| shows(a, &format!("id:{id}")));
}

fn close_list(app: &mut Headless, id: &str) {
    app.press_key("escape").unwrap();
    wait_until(app, "list closes", |a| !shows(a, &format!("id:{id}")));
}

fn search(app: &mut Headless, q: &str) {
    app.clear("id:search").unwrap();
    if !q.is_empty() {
        app.type_text("id:search", q).unwrap();
    }
    settle(app, 400);
}

fn open(app: &mut Headless, path: &std::path::Path) {
    app.press("id:open-files").unwrap();
    settle(app, 200);
    app.type_text("id:pk-input", &path.display().to_string()).unwrap();
    settle(app, 200);
    app.submit("id:pk-input").unwrap();
    settle(app, 1500);
}

#[test]
fn search_and_find_keep_their_histories() {
    let root = std::env::temp_dir().join(format!("log_nsh_search_history_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    let payment = root.join("payment.log");
    let auth = root.join("auth.log");
    std::fs::write(&payment, PAYMENT).unwrap();
    std::fs::write(&auth, "2026-12-08 11:00:01.000 INFO auth login user=42\n2026-12-08 11:00:02.000 WARN auth timeout\n").unwrap();
    // What an earlier run kept (a broken line among them is passed over).
    std::fs::write(cfg.join("history.tsv"), "search\t0\tseeded\nnot a line\nfind\t0\tseed-find\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);
    open(&mut app, &payment);
    wait_until(&mut app, "payment.log", |a| has(a, "6 lines"));

    let sh = "search-history";
    // The field taking the focus does not open the list.
    app.type_text("id:search", "").unwrap();
    settle(&mut app, 100);
    assert!(!shows(&app, &format!("id:{sh}")), "the focus in the field opens nothing");
    // The clock opens it, with what the last run kept (the field is empty).
    open_list(&mut app, sh);
    assert_list(&mut app, sh, &["seeded"]);
    close_list(&mut app, sh);
    // The Command Palette's "Search: Show History" opens it too.
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pal-input", "show history").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:pal-focus_find-show_history"), "Focus Find's command: {:?}", texts(&app));
    app.press("id:pal-search-show_history").unwrap();
    wait_until(&mut app, "the palette opens the list", |a| shows(a, &format!("id:{sh}")));
    close_list(&mut app, sh);

    // Typing writes nothing.
    search(&mut app, "tim");
    open_list(&mut app, sh);
    assert_list(&mut app, sh, &["seeded"]);
    close_list(&mut app, sh);

    // Enter writes the Search on top.
    search(&mut app, "timeout && payment");
    app.press_key("enter").unwrap();
    settle(&mut app, 100);
    open_list(&mut app, sh);
    assert_list(&mut app, sh, &["timeout && payment", "seeded"]);
    close_list(&mut app, sh);

    // A wrong expression is not written, even on Enter.
    search(&mut app, "timeout &&");
    app.press_key("enter").unwrap();
    settle(&mut app, 100);
    open_list(&mut app, sh);
    assert_list(&mut app, sh, &["timeout && payment", "seeded"]);
    close_list(&mut app, sh);

    // The focus leaving the field writes it.
    search(&mut app, "refused");
    app.type_text("id:go-to-time-input", "").unwrap();
    settle(&mut app, 100);
    open_list(&mut app, sh);
    assert_list(&mut app, sh, &["refused", "timeout && payment", "seeded"]);
    close_list(&mut app, sh);

    // Used again: up to the top, not twice.
    search(&mut app, "timeout && payment");
    app.press_key("enter").unwrap();
    settle(&mut app, 100);
    open_list(&mut app, sh);
    assert_list(&mut app, sh, &["timeout && payment", "refused", "seeded"]);
    close_list(&mut app, sh);

    // With Regex on: its own entry, marked `.*`.
    app.press("id:regex").unwrap();
    search(&mut app, "time(out|d)");
    app.press_key("enter").unwrap();
    settle(&mut app, 100);
    open_list(&mut app, sh);
    assert_list(&mut app, sh, &["time(out|d)", "timeout && payment", "refused", "seeded"]);
    assert!(shows(&app, &format!("id:{sh}-regex-1")) && !shows(&app, &format!("id:{sh}-regex-2")), "only the regex entry has .*");
    close_list(&mut app, sh);
    let regex_on = app.screen().view_style("id:regex").unwrap();
    app.press("id:regex").unwrap();
    settle(&mut app, 100);
    let regex_off = app.screen().view_style("id:regex").unwrap();
    assert_ne!(regex_on, regex_off);

    // ↓ while the list is closed: the next Match, as before.
    search(&mut app, "timeout");
    wait_until(&mut app, "2 matches", |a| texts(a).iter().any(|t| t == "2 matches" || t.ends_with(" of 2")));
    app.type_text("id:search", "").unwrap();
    app.press_key("down").unwrap();
    wait_until(&mut app, "on a match", |a| has(a, "1 of 2") || has(a, "2 of 2"));
    let next = if has(&app, "1 of 2") { "2 of 2" } else { "1 of 2" };
    app.press_key("down").unwrap();
    wait_until(&mut app, "↓ to the next match", |a| has(a, next));
    assert!(!shows(&app, &format!("id:{sh}")));

    // Using an entry: the field gets its text and Regex, Search runs, the list closes.
    search(&mut app, "");
    open_list(&mut app, sh);
    app.press(&format!("id:{sh}-item-1")).unwrap();
    settle(&mut app, 400);
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("time(out|d)")));
    assert_eq!(app.screen().view_style("id:regex").unwrap(), regex_on, "the Regex switch is on again");
    assert!(!shows(&app, &format!("id:{sh}")), "the list closed");
    wait_until(&mut app, "the regex runs", |a| texts(a).iter().any(|t| t == "3 matches" || t.ends_with(" of 3")));

    // ↓ and Enter while it is open: pick and use an entry (the third: "refused", Regex off).
    open_list(&mut app, sh);
    app.press_key("down").unwrap();
    app.press_key("down").unwrap();
    app.press_key("enter").unwrap();
    settle(&mut app, 400);
    assert!(!shows(&app, &format!("id:{sh}")), "Enter closed the list");
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("refused")));
    assert_eq!(app.screen().view_style("id:regex").unwrap(), regex_off, "Regex off, as the entry");
    wait_until(&mut app, "refused runs", |a| texts(a).iter().any(|t| t == "1 match" || t == "1 of 1"));
    open_list(&mut app, sh);
    assert_list(&mut app, sh, &["refused", "time(out|d)", "timeout && payment", "seeded"]);

    // × on an entry: gone, the list stays open.
    app.hover(&format!("id:{sh}-item-4")).unwrap();
    wait_until(&mut app, "× shows", |a| shows(a, &format!("id:{sh}-remove-4")));
    app.press(&format!("id:{sh}-remove-4")).unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, &format!("id:{sh}")), "still open");
    assert_list(&mut app, sh, &["refused", "time(out|d)", "timeout && payment"]);
    close_list(&mut app, sh);

    // Focus Find: its own history.
    let fh = "fp-find-history";
    search(&mut app, "payment || user");
    // The first Search already showed the Bottom View (bottom-view-placement).
    if !shows(&app, "id:fp-find") {
        app.press_key("mod+j").unwrap();
    }
    wait_until(&mut app, "the Focus Tab", |a| shows(a, "id:fp-find"));
    open_list(&mut app, fh);
    assert_list(&mut app, fh, &["seed-find"]);
    close_list(&mut app, fh);
    app.type_text("id:fp-find", "user=42").unwrap();
    settle(&mut app, 100);
    app.press_key("enter").unwrap();
    settle(&mut app, 100);
    app.clear("id:fp-find").unwrap();
    app.type_text("id:fp-find", "checkout").unwrap();
    app.type_text("id:go-to-time-input", "").unwrap();
    settle(&mut app, 100);
    open_list(&mut app, fh);
    assert_list(&mut app, fh, &["checkout", "user=42", "seed-find"]);
    close_list(&mut app, fh);
    // Search's history has none of Find's.
    open_list(&mut app, sh);
    assert!(!shows(&app, &format!("id:{sh}-item-1 >> text:user=42")) && !shows(&app, &format!("id:{sh}-item-1 >> text:checkout")));
    close_list(&mut app, sh);

    // Using a Find entry with the Find Filter on: it stays on, and lists only that Find's lines.
    app.clear("id:fp-find").unwrap();
    app.press("id:fp-find-filter").unwrap();
    open_list(&mut app, fh);
    app.press(&format!("id:{fh}-item-2")).unwrap();
    settle(&mut app, 300);
    assert_eq!(app.screen().input_text("id:fp-find"), Ok(Some("user=42")));
    let rows = |a: &Headless| (1..=6).filter(|n| shows(a, &format!("id:fp-row-{n}"))).collect::<Vec<_>>();
    wait_until(&mut app, "the Find Filter keeps user=42's lines", |a| rows(a) == vec![2, 3, 6]);

    // Clear history empties Search's only.
    open_list(&mut app, sh);
    app.press(&format!("id:{sh}-clear")).unwrap();
    wait_until(&mut app, "No history yet", |a| shows(a, &format!("id:{sh}-empty")) && has(a, "No history yet"));
    close_list(&mut app, sh);
    open_list(&mut app, fh);
    assert_list(&mut app, fh, &["user=42", "checkout", "seed-find"]);
    close_list(&mut app, fh);

    // Shared by every Log Space: an entry made here shows in "auth.log".
    search(&mut app, "timeout");
    app.press_key("enter").unwrap();
    settle(&mut app, 100);
    open(&mut app, &auth);
    wait_until(&mut app, "auth.log", |a| has(a, "2 lines"));
    open_list(&mut app, sh);
    assert_list(&mut app, sh, &["timeout"]);
    close_list(&mut app, sh);

    // A narrow window: the field keeps its least width, the clock inside it, and room to type.
    app.set_viewport(Size { width: Points(700.0), height: Points(900.0) }).unwrap();
    settle(&mut app, 200);
    let bounds = |a: &Headless, id: &str| a.screen().layout(&format!("id:{id}")).unwrap().unwrap().bounds;
    let (field, input, clock) = (bounds(&app, "search-field"), bounds(&app, "search"), bounds(&app, "search-history-button"));
    assert!(input.size.width.0 >= 150.0, "room to type: {input:?}");
    assert!(clock.origin.x.0 >= field.origin.x.0 && clock.origin.x.0 + clock.size.width.0 <= field.origin.x.0 + field.size.width.0, "the clock is in the field: {clock:?} {field:?}");

    // What the next run reads.
    let kept = std::fs::read_to_string(cfg.join("history.tsv")).unwrap();
    assert_eq!(kept, "search\t0\ttimeout\nfind\t0\tuser=42\nfind\t0\tcheckout\nfind\t0\tseed-find\n", "history.tsv");

    let _ = std::fs::remove_dir_all(&root);
}
