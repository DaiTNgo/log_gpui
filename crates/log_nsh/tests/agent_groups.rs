//! Agent Groups on the tab bar (openspec change `agent-group-mcp`, task
//! 3.7, spec `agent-group`), headless (`nsh-testing`): a group's chip after
//! the user's tabs, its busy mark and × on hover moving nothing, folding it,
//! Follow agent (off at first, on, turned off by the user), "Apply to my
//! view" and its Undo, the limits of 4 groups and 8 Agent Tabs, a Log Space
//! with Agent Tabs only opened from the sidebar, Close group, and no group
//! left once the app starts again. Its own test binary (the open path is one
//! per process). Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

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

fn count(app: &Headless, id: &str) -> usize {
    app.screen().count(&format!("id:{id}")).unwrap()
}

fn bounds(app: &Headless, id: &str) -> nsh_core::geometry::Bounds<Points> {
    app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("no {id}: {:?}", texts(app))).bounds
}

fn pause(app: &mut Headless) {
    app.wait(Duration::from_millis(250)).unwrap();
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

/// Waits until View `view` holds what `done` asks for, and gives it.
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
fn agent_groups_on_the_tab_bar() {
    let dir = std::env::temp_dir().join(format!("log_nsh_agent_groups_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("api.log");
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_cfg_agent_groups_{}", std::process::id()))) };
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

    // A group and its first Agent Tab: the chip and the tab after the
    // user's tab; the user's tab still shows.
    let (g, code) = off_ui(&mut app, vt::open_group(Some("Claude Code".to_string()))).unwrap();
    assert_eq!(code.len(), 32, "128 bits as hex");
    assert_eq!(off_ui(&mut app, vt::group_by_code(code.clone())), Ok(g));
    assert!(off_ui(&mut app, vt::group_by_code("0123".to_string())).unwrap_err().contains("closed"));
    let a = off_ui(&mut app, vt::open_group_tab(g, space)).unwrap();
    assert_eq!(off_ui(&mut app, vt::open_group_tab(g, space)), Ok(a), "one Agent Tab per Log Space in a group");
    assert_eq!(off_ui(&mut app, vt::tabs()), vec![(space, None), (space, Some(g))]);
    assert_eq!(off_ui(&mut app, vt::shown_view()), 0);
    pause(&mut app);
    assert!(has(&app, "Claude Code"), "{:?}", texts(&app));
    let (chip, tab) = (format!("group-{g}"), format!("tab-v{a}"));
    assert_eq!((count(&app, &chip), count(&app, &tab), count(&app, &format!("group-{g}-idle"))), (1, 1, 1));
    assert!(bounds(&app, &format!("tab-{space}")).origin.x.0 < bounds(&app, &chip).origin.x.0, "the user's tabs first");
    assert!(bounds(&app, &chip).origin.x.0 < bounds(&app, &tab).origin.x.0, "the chip before its Agent Tabs");

    // Busy while a call runs; nothing on the bar moves.
    let (chip_at, tab_at) = (bounds(&app, &chip), bounds(&app, &tab));
    off_ui(&mut app, vt::group_busy(g, true));
    pause(&mut app);
    assert_eq!(count(&app, &format!("group-{g}-busy")), 1);
    assert_eq!((bounds(&app, &chip), bounds(&app, &tab)), (chip_at, tab_at));
    off_ui(&mut app, vt::group_busy(g, false));
    pause(&mut app);
    assert_eq!(count(&app, &format!("group-{g}-idle")), 1);
    assert_eq!((bounds(&app, &chip), bounds(&app, &tab)), (chip_at, tab_at));

    // An Agent Tab's × only under the pointer, in room kept for it.
    assert_eq!(count(&app, &format!("close-tab-v{a}")), 0);
    app.hover(&format!("id:{tab}")).unwrap();
    pause(&mut app);
    assert_eq!(count(&app, &format!("close-tab-v{a}")), 1);
    assert_eq!(bounds(&app, &tab), tab_at);

    // Folded: the chip stays, its tab goes; the agent works on it still.
    app.press(&format!("id:{chip}")).unwrap();
    pause(&mut app);
    assert_eq!((count(&app, &chip), count(&app, &tab)), (1, 0));
    assert!(!off_ui(&mut app, vt::group(g)).unwrap().open);
    off_ui(&mut app, vt::set_search(Some(a), "billing", false));
    wait_seen(&mut app, Some(a), |s| !s.searching && s.matches == [3, 5]);
    app.press(&format!("id:{chip}")).unwrap();
    pause(&mut app);
    assert_eq!(count(&app, &tab), 1);

    // Follow agent off (at first): a change of the agent shows nothing.
    assert!(!off_ui(&mut app, vt::group(g)).unwrap().follow);
    off_ui(&mut app, vt::agent_touched(g, a));
    assert_eq!(off_ui(&mut app, vt::shown_view()), 0);
    // On: the Agent Tab it changed shows, with what the agent set.
    off_ui(&mut app, vt::set_follow(g, true));
    off_ui(&mut app, vt::agent_touched(g, a));
    pause(&mut app);
    assert_eq!(off_ui(&mut app, vt::shown_view()), a);
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("billing")), "{:?}", texts(&app));
    // The user goes to their tab: Follow agent turns off, and stays there.
    app.press(&format!("id:tab-{space}")).unwrap();
    pause(&mut app);
    assert!(!off_ui(&mut app, vt::group(g)).unwrap().follow);
    off_ui(&mut app, vt::agent_touched(g, a));
    assert_eq!(off_ui(&mut app, vt::shown_view()), 0);

    // Apply to my view: the user's tab takes the Agent Tab's Filter, Time
    // Range, Search and columns, and shows; the Agent Tab stays as it is.
    off_ui(&mut app, vt::set_search(None, "timeout", false));
    off_ui(&mut app, vt::show_only(None, "level", "info"));
    let user = wait_seen(&mut app, None, |s| !s.searching && s.passing.is_some() && s.matches == [1, 4]);
    assert_eq!(user.passing.as_deref(), Some([0, 2, 4].as_slice()));
    assert!(off_ui(&mut app, vt::col_on(None, "level")));
    off_ui(&mut app, vt::show_only(Some(a), "level", "error"));
    off_ui(&mut app, vt::flip_col(Some(a), "level"));
    off_ui(&mut app, vt::set_time_range(Some(a), "10:00", "11:00"));
    wait_seen(&mut app, Some(a), |s| !s.searching && s.passing.is_some());
    app.press(&format!("id:{tab}")).unwrap();
    pause(&mut app);
    app.press("id:apply-to-my-view").unwrap();
    pause(&mut app);
    assert_eq!(off_ui(&mut app, vt::shown_view()), 0, "the user's tab shows");
    assert_eq!(off_ui(&mut app, vt::shown_space()), Some(space));
    assert!(texts(&app).iter().any(|t| t.starts_with("Applied the Agent Tab's")), "{:?}", texts(&app));
    let user = wait_seen(&mut app, None, |s| !s.searching && s.query == "billing" && s.passing.as_deref() == Some([3, 5].as_slice()));
    assert_eq!(user.matches, [3, 5]);
    assert!(!off_ui(&mut app, vt::col_on(None, "level")));
    assert_eq!(off_ui(&mut app, vt::time_range(None)), ("10:00".to_string(), "11:00".to_string()));
    let mine = seen(&mut app, Some(a));
    assert_eq!((mine.query.as_str(), mine.passing.as_deref()), ("billing", Some([3, 5].as_slice())));
    // Undo: the user's tab as it was before.
    off_ui(&mut app, vt::undo());
    let user = wait_seen(&mut app, None, |s| !s.searching && s.query == "timeout" && s.passing.as_deref() == Some([0, 2, 4].as_slice()));
    assert_eq!(user.matches, [1, 4]);
    assert!(off_ui(&mut app, vt::col_on(None, "level")));
    assert_eq!(off_ui(&mut app, vt::time_range(None)), (String::new(), String::new()));
    assert_eq!(seen(&mut app, Some(a)).query, "billing", "Undo leaves the Agent Tab");

    // At most 8 Agent Tabs in a group: the ninth is refused, nothing opens.
    for n in 0..8 {
        let p = dir.join(format!("more-{n}.log"));
        std::fs::write(&p, LOG).unwrap();
        off_ui(&mut app, vt::open_new_space(p));
    }
    for _ in 0..80 {
        if off_ui(&mut app, vt::space_ids()).len() == 9 {
            break;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    let ids = off_ui(&mut app, vt::space_ids());
    assert_eq!(ids.len(), 9, "eight more Log Spaces");
    let others: Vec<u64> = ids.iter().copied().filter(|id| *id != space).collect();
    for id in &others[..7] {
        off_ui(&mut app, vt::open_group_tab(g, *id)).unwrap();
    }
    let err = off_ui(&mut app, vt::open_group_tab(g, others[7])).unwrap_err();
    assert!(err.contains("8 Agent Tabs"), "{err}");
    assert_eq!(off_ui(&mut app, vt::group(g)).unwrap().tabs.len(), 8);

    // At most 4 groups, each its own colour: the fifth is refused.
    let mut colors = vec![off_ui(&mut app, vt::group(g)).unwrap().color];
    let mut others_groups = Vec::new();
    for n in 2..=4 {
        let (k, _) = off_ui(&mut app, vt::open_group(Some(format!("Agent {n}")))).unwrap();
        colors.push(off_ui(&mut app, vt::group(k)).unwrap().color);
        others_groups.push(k);
    }
    colors.sort();
    colors.dedup();
    assert_eq!(colors.len(), 4, "four groups, four colours");
    assert!(off_ui(&mut app, vt::open_group(None)).unwrap_err().contains("4 Agent Groups"));

    // A Log Space with Agent Tabs only: a press in the sidebar opens the user's tab of it.
    off_ui(&mut app, vt::close_user_tab(space));
    pause(&mut app);
    assert!(!off_ui(&mut app, vt::tabs()).contains(&(space, None)));
    app.press(&format!("id:space-{space}")).unwrap();
    pause(&mut app);
    let tabs = off_ui(&mut app, vt::tabs());
    assert!(tabs.contains(&(space, None)) && tabs.contains(&(space, Some(g))), "{tabs:?}");
    assert_eq!((off_ui(&mut app, vt::shown_view()), off_ui(&mut app, vt::shown_space())), (0, Some(space)));

    // Close group, one of its tabs showing (shown as a press on it does: the
    // bar is full now): its tabs go, the user's tab shows again, and its
    // code names nothing any more.
    off_ui(&mut app, vt::show_view(a));
    pause(&mut app);
    assert_eq!(off_ui(&mut app, vt::shown_view()), a);
    off_ui(&mut app, vt::close_group(g));
    pause(&mut app);
    assert_eq!(off_ui(&mut app, vt::group(g)), None);
    assert!(off_ui(&mut app, vt::group_by_code(code.clone())).unwrap_err().contains("closed"));
    assert!(off_ui(&mut app, vt::tabs()).iter().all(|(_, k)| *k != Some(g)));
    assert_eq!((off_ui(&mut app, vt::shown_view()), off_ui(&mut app, vt::shown_space())), (0, Some(space)));
    assert_eq!(count(&app, &chip), 0);

    // The app started again: the user's tabs only.
    off_ui(&mut app, vt::open_group_tab(others_groups[0], space)).unwrap();
    assert!(off_ui(&mut app, vt::tabs()).iter().any(|(_, k)| k.is_some()));
    assert!(off_ui(&mut app, vt::tabs_after_restart()).iter().all(|(_, k)| k.is_none()));

    let _ = std::fs::remove_dir_all(&dir);
}
