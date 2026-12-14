//! A Live batch does not make the Terminal again (headless, `nsh-testing`,
//! over a `FakeRemote`): with the Terminal as the open tab, its body, a
//! pinned command's chip and the `/` list keep their nodes while lines
//! arrive; with the Terminal on the Right, the Focus Pane's Find field
//! keeps its node too (the whole Bottom View is not made again). Its own
//! test binary: the config folder and the fake are per process. Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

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

const MINE: &str = r#"
[[command]]
name = "hello"
about = "Say hello"
run = "!echo hello"
"#;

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

/// The node of the view with test id `id`.
fn node(app: &Headless, id: &str) -> u32 {
    app.screen().layout_nodes().into_iter().find(|n| n.test_id.as_deref() == Some(id)).map(|n| n.id).unwrap_or_else(|| panic!("no {id}: {:?}", texts(app)))
}

fn line(i: usize) -> String {
    format!("2026-12-08 10:{:02}:{:02}.000 INFO api line {i}\n", i / 60, i % 60)
}

fn seed(cfg: &Path) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(cfg).unwrap();
    servers.save_to(&cfg.join("servers.json")).unwrap();
    assert!(Store::load().devices().iter().any(|d| d.name == "prod-2"));
    std::fs::write(cfg.join("commands.toml"), MINE).unwrap();
    std::fs::write(cfg.join("pinned-commands.txt"), "hello\n").unwrap();
}

#[test]
fn a_live_batch_keeps_the_terminal() {
    let root = std::env::temp_dir().join(format!("log_nsh_term_batch_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg);
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&cfg);
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    fake.put(APP, &(0..10).map(line).collect::<String>());
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{APP}")).unwrap();
    until(&mut app, "typed file", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "10 lines"));

    // The Terminal as the open tab, its pinned command above the prompt.
    app.press_key("ctrl+`").unwrap();
    until(&mut app, "the Terminal", |a| shows(a, "id:terminal") && shows(a, "id:term-pinned-hello"));
    let mut next = 10;
    let mut batch = |app: &mut Headless| {
        fake.grow(APP, &(next..next + 3).map(line).collect::<String>());
        next += 3;
        let total = format!("{next} lines");
        until(app, "the batch shown", |a| has(a, &total));
        settle(app, 300);
    };

    // 01: a batch keeps the Terminal's body and the chip.
    let (body, chip) = (node(&app, "terminal"), node(&app, "term-pinned-hello"));
    batch(&mut app);
    assert_eq!(node(&app, "terminal"), body, "the Terminal was made again");
    assert_eq!(node(&app, "term-pinned-hello"), chip, "the pinned chip was made again");

    // 01: the same with the `/` list open.
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", "/").unwrap();
    until(&mut app, "the / list", |a| shows(a, "id:term-slash"));
    let list = node(&app, "term-slash");
    batch(&mut app);
    assert!(shows(&app, "id:term-slash"), "the / list closed");
    assert_eq!(node(&app, "term-slash"), list, "the / list was made again");
    app.clear("id:term-input").unwrap();
    settle(&mut app, 150);

    // 02: the Terminal on the Right; the Focus tab open with its Find field.
    app.press("id:term-place").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Right").unwrap();
    until(&mut app, "on the right", |a| shows(a, "id:split-term") && shows(a, "id:fp-find"));
    let (find, body) = (node(&app, "fp-find"), node(&app, "terminal"));
    batch(&mut app);
    assert_eq!(node(&app, "fp-find"), find, "the Find field was made again");
    assert_eq!(node(&app, "terminal"), body, "the Terminal on the Right was made again");

    let _ = std::fs::remove_dir_all(&root);
}
