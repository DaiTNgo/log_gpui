//! Agent Tabs' Views (openspec change `agent-group-mcp`, task 2.8), headless
//! (`nsh-testing`): an Agent Tab and the user's tab on one Log Space, each
//! with its own Search and Filter, and what each found; a Search on each at
//! once, both done; the Agent Tab shown and left again; the user's tab
//! closed while the Agent Tab keeps the Log Space read. Its own test binary
//! (the open path is one per process). Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use log_nsh::view_testing::{self as vt, Seen};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting payment service\n\
2026-12-08 10:00:02.000 WARN api payment timeout on gateway\n\
2026-12-08 10:00:03.000 INFO api checkout ok\n\
2026-12-08 10:00:04.000 ERROR billing payment refused\n\
2026-12-08 10:00:05.000 INFO api timeout talking to cache\n\
2026-12-08 10:00:06.000 ERROR billing code 503 from upstream\n";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

/// Runs `f` on a tokio runtime in its own thread while the test thread keeps
/// the headless app going (as the MCP Server's handlers run).
fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl Future<Output = R> + Send + 'static) -> R {
    let t = std::thread::spawn(move || tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f));
    while !t.is_finished() {
        app.wait(Duration::from_millis(20)).unwrap();
    }
    t.join().unwrap()
}

fn seen(app: &mut Headless, view: Option<u32>) -> Seen {
    off_ui(app, vt::seen(view))
}

/// Waits until View `view` holds what `done` asks for (Search and Filter
/// are worked out off the UI thread), and gives it.
fn wait_seen(app: &mut Headless, view: Option<u32>, done: impl Fn(&Seen) -> bool) -> Seen {
    let mut last = seen(app, view);
    for _ in 0..80 {
        if done(&last) {
            return last;
        }
        app.wait(Duration::from_millis(50)).unwrap();
        last = seen(app, view);
    }
    panic!("View {view:?} never got there: {last:?}");
}

#[test]
fn an_agent_tab_has_its_own_view_on_the_users_log_space() {
    let path = std::env::temp_dir().join(format!("log_nsh_agent_views_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_cfg_agent_views_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    vt::enable();
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    assert!(has(&app, "6 lines"), "{:?}", texts(&app));
    let space = off_ui(&mut app, vt::shown_space()).expect("a log tab shows");

    // An Agent Tab on the user's Log Space: one more tab, the user's still shows.
    let agent = off_ui(&mut app, vt::open_agent_tab(1, space)).expect("an Agent Tab");
    assert_eq!(off_ui(&mut app, vt::open_agent_tab(1, space)), Some(agent), "one per group");
    assert_eq!(off_ui(&mut app, vt::tabs()), vec![(space, None), (space, Some(1))]);
    assert_eq!(off_ui(&mut app, vt::shown_space()), Some(space));
    let a = Some(agent);
    wait_seen(&mut app, a, |s| s.space == Some(space));

    // Two Filters and two Searches on one Log Space, each its own.
    off_ui(&mut app, vt::show_only(None, "level", "info"));
    off_ui(&mut app, vt::set_search(None, "timeout", false));
    off_ui(&mut app, vt::show_only(a, "level", "error"));
    off_ui(&mut app, vt::set_search(a, "payment", false));
    let user = wait_seen(&mut app, None, |s| !s.searching && s.passing.is_some() && s.listed == [4]);
    assert_eq!((user.matches.as_slice(), user.passing.as_deref()), ([1, 4].as_slice(), Some([0, 2, 4].as_slice())));
    let mine = wait_seen(&mut app, a, |s| !s.searching && s.passing.is_some() && s.listed == [3]);
    assert_eq!((mine.matches.as_slice(), mine.passing.as_deref()), ([0, 1, 3].as_slice(), Some([3, 5].as_slice())));
    // The window still shows the user's Search.
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("timeout")), "{:?}", texts(&app));

    // A Search on each at once: neither stops the other.
    off_ui(&mut app, vt::set_search(None, "refused || timeout", false));
    off_ui(&mut app, vt::set_search(a, "billing", false));
    let user = wait_seen(&mut app, None, |s| !s.searching && s.matches == [1, 3, 4]);
    assert_eq!(user.query, "refused || timeout");
    let mine = wait_seen(&mut app, a, |s| !s.searching && s.matches == [3, 5]);
    assert_eq!(mine.listed, [3, 5]);
    // A line selected in the Agent Tab is its own.
    off_ui(&mut app, vt::select(a, 5));
    assert_eq!(seen(&mut app, None).selected, None);
    assert_eq!(seen(&mut app, a).selected, Some(5));

    // The Agent Tab shown: the window shows its Search; back on the user's
    // tab, the user's view is as it was, and the Agent Tab's too.
    app.press(&format!("id:tab-v{agent}")).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("billing")), "{:?}", texts(&app));
    app.press(&format!("id:tab-{space}")).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("refused || timeout")), "{:?}", texts(&app));
    let user = wait_seen(&mut app, None, |s| !s.searching && s.matches == [1, 3, 4] && s.listed == [4]);
    assert_eq!(user.passing.as_deref(), Some([0, 2, 4].as_slice()));
    let mine = seen(&mut app, a);
    assert_eq!((mine.query.as_str(), mine.matches.as_slice(), mine.selected), ("billing", [3, 5].as_slice(), Some(5)));

    // The user's tab closed: the Agent Tab keeps the Log Space read, and searches on.
    off_ui(&mut app, vt::close_user_tab(space));
    app.wait(Duration::from_millis(200)).unwrap();
    assert_eq!(off_ui(&mut app, vt::tabs()), vec![(space, Some(1))]);
    assert!(off_ui(&mut app, vt::is_loaded(space)), "an Agent Tab keeps its Log Space read");
    off_ui(&mut app, vt::set_search(a, "cache", false));
    let mine = wait_seen(&mut app, a, |s| !s.searching && s.matches == [4]);
    assert_eq!(mine.space, Some(space));

    let _ = std::fs::remove_file(&path);
}
