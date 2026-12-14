//! The Terminal's "Ask before running" question and its Stop (headless,
//! `nsh-testing`) over a `FakeRemote`, on a Live Log Space of prod-2
//! (commands-review 10 and 13):
//! - a Shortcut of a command that asks puts the question in place of the
//!   prompt, saying why it asks and what runs; Enter and Esc pressed while
//!   the focus is elsewhere (the Search field, then nowhere: the log's keys)
//!   do not answer it, it waits; its Run runs it. A command whose step runs
//!   one that asks says which; Enter answers it while its Run has the focus.
//! - `!tail -f <file>` never ends: Stop ends it on the Device (the fake
//!   notes the exec cancelled), says "Stopped", and the prompt takes the next
//!   command at once; ⌃C from the field does the same.
//!
//! Its own test binary: the config folder, the fake and the open path are
//! per process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:03.000 ERROR api first failure\n";

const PROJECT: &str = r#"
[[command]]
name = "restart"
about = "Restart the api"
run = "systemctl restart api"
ask = true
key = "ctrl+3"

[[command]]
name = "deploy"
about = "Deploy, then restart"
run = ["echo deploying", "/restart"]
"#;

const API: &str = "/var/log/api/api.log";
const FOLLOW: &str = "tail -f /var/log/api/api.log";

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

fn run(app: &mut Headless, q: &str) {
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", q).unwrap();
    settle(app, 150);
    app.submit("id:term-input").unwrap();
    settle(app, 100);
}

fn ran(fake: &FakeRemote) -> Vec<String> {
    fake.ran.lock().unwrap().clone()
}

fn count(v: &[String], c: &str) -> usize {
    v.iter().filter(|x| *x == c).count()
}

/// prod-2, an SSH Device (its Server saved as the Devices dock reads it), and a small Live Window.
fn seed(cfg: &Path) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(cfg).unwrap();
    servers.save_to(&cfg.join("servers.json")).unwrap();
    assert!(Store::load().devices().iter().any(|d| d.name == "prod-2"));
    std::fs::write(cfg.join("settings.tsv"), "liveWindow\t20\n").unwrap();
}

#[test]
fn the_question_answers_only_on_purpose_and_stop_ends_a_step() {
    let root = std::env::temp_dir().join(format!("log_nsh_terminal_ask_stop_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let proj = root.join("shop");
    std::fs::create_dir_all(proj.join("logs")).unwrap();
    std::fs::create_dir_all(proj.join(".logviewer")).unwrap();
    std::fs::write(proj.join(".logviewer/commands.toml"), PROJECT).unwrap();
    let log = proj.join("logs/api.log");
    std::fs::write(&log, LOG).unwrap();
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    seed(&cfg);
    let fake = FakeRemote::new();
    fake.put(API, LOG);
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(Some(log.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "2 lines"), "{:?}", texts(&app));

    // Follow api.log on prod-2 (a Live Log Space), and open its Terminal.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{API}")).unwrap();
    settle(&mut app, 250);
    app.press("id:pk-follow").unwrap();
    until(&mut app, "live", |a| has(a, "2 lines") && has(a, "Live · prod-2"));
    app.press_key("ctrl+`").unwrap();
    until(&mut app, "the Terminal", |a| shows(a, "id:terminal") && has(a, "prod-2 ›"));

    // ---- 10: a Shortcut of a command that asks, pressed while the focus is in the Search field.
    app.clear("id:search").unwrap();
    settle(&mut app, 100);
    let before = ran(&fake).len();
    app.press_key("ctrl+3").unwrap();
    until(&mut app, "asked", |a| shows(a, "id:term-confirm") && has(a, "on prod-2?"));
    // It says why it asks and what runs.
    assert!(has(&app, "/restart asks before running · runs: systemctl restart api"), "{:?}", texts(&app));
    // Its Run takes the focus: then Enter and Esc would answer it.
    until(&mut app, "the question has the focus", |a| has(a, "Enter runs · Esc cancels"));
    assert_eq!(ran(&fake).len(), before);
    // The focus moves on (Tab): the question stays and says it waits. (A test's
    // `clear` of a field moves only an input's focus, not a button's keyboard focus.)
    app.press_key("tab").unwrap();
    until(&mut app, "waiting", |a| has(a, "Waiting for an answer"));
    // Enter there is the field's; Esc leaves it; Enter then (the log's keys): none answers it.
    app.press_key("enter").unwrap();
    settle(&mut app, 200);
    app.press_key("escape").unwrap();
    settle(&mut app, 200);
    app.press_key("enter").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:term-confirm") && has(&app, "Waiting for an answer"), "{:?}", texts(&app));
    assert!(!has(&app, "Did not run /restart"), "{:?}", texts(&app));
    assert_eq!(ran(&fake).len(), before, "nothing ran: {:?}", ran(&fake));
    // Its Run runs it.
    app.press("id:term-confirm-run").unwrap();
    until(&mut app, "restart ran", |a| has(a, "ran: systemctl restart api"));
    assert!(!shows(&app, "id:term-confirm") && shows(&app, "id:term-input"), "{:?}", texts(&app));
    assert_eq!(count(&ran(&fake), "systemctl restart api"), 1);
    until(&mut app, "restart counted", |a| !has(a, "running…"));

    // A command that asks because a step runs one that does says which; typed
    // in the field, Enter answers it once its Run has the focus.
    run(&mut app, "/deploy");
    until(&mut app, "deploy asked", |a| shows(a, "id:term-confirm"));
    assert!(has(&app, "/deploy asks before running (via /restart) · runs: echo deploying …"), "{:?}", texts(&app));
    until(&mut app, "the question has the focus", |a| has(a, "Enter runs · Esc cancels"));
    app.press_key("enter").unwrap();
    until(&mut app, "deploy ran", |a| has(a, "deploying") && count(&ran(&fake), "systemctl restart api") == 2);
    assert!(!shows(&app, "id:term-confirm"));
    until(&mut app, "deploy counted", |a| !has(a, "running…"));

    // ---- 13: a step that never ends. Stop ends it on the Device; the prompt comes back at once.
    let cancelled = || fake.cancelled.lock().unwrap().iter().filter(|c| *c == FOLLOW).count();
    assert!(!shows(&app, "id:term-stop"), "no Stop while nothing runs");
    run(&mut app, &format!("!{FOLLOW}"));
    until(&mut app, "following", |a| has(a, &format!("following {API}")) && has(a, "running…") && shows(a, "id:term-stop"));
    settle(&mut app, 300);
    assert_eq!(cancelled(), 0, "still running on the Device");
    app.press("id:term-stop").unwrap();
    until(&mut app, "stopped", |a| has(a, "Stopped") && !has(a, "running…") && !shows(a, "id:term-stop"));
    until(&mut app, "the fake saw the exec cancelled", |_| cancelled() == 1);
    // The next command runs.
    run(&mut app, "!echo after stop");
    until(&mut app, "after stop", |a| has(a, "after stop"));
    until(&mut app, "counted", |a| !has(a, "running…"));

    // ⌃C, with the focus in the field, stops it too.
    run(&mut app, &format!("!{FOLLOW}"));
    until(&mut app, "following again", |a| count(&ran(&fake), FOLLOW) == 2 && shows(a, "id:term-stop"));
    settle(&mut app, 200);
    app.press_key("ctrl+c").unwrap();
    until(&mut app, "the fake saw the exec cancelled again", |_| cancelled() == 2);
    until(&mut app, "the prompt is back", |a| !shows(a, "id:term-stop") && !has(a, "running…"));
    run(&mut app, "!echo after ctrl-c");
    until(&mut app, "after ctrl-c", |a| has(a, "after ctrl-c"));

    let _ = std::fs::remove_dir_all(&root);
}
