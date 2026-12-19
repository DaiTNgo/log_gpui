//! The Ruler Lens (headless, `nsh-testing`, over a `FakeRemote`): the pointer
//! on the overview ruler shows the picture, the band over the ruler, the time
//! at the pointer and the time of the first error of the window; off the ruler
//! they are gone (spec `ruler-lens`, "Hiện khi rê, ẩn khi rời"). Its own test
//! binary: the config folder and the fake are per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

/// Whether the status bar says `n` lines (it groups the thousands with a space of its own).
fn lines_shown(app: &Headless, n: usize) -> bool {
    let want = n.to_string();
    texts(app).iter().any(|t| t.strip_suffix(" lines").is_some_and(|d| d.chars().filter(|c| c.is_ascii_digit()).collect::<String>() == want && !d.is_empty()))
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

/// Rows in the file, many to a stretch of the ruler (it has one per 2 px).
const ROWS: usize = 2400;

/// Line `i`: the first an error, the rest INFO. However the file grows, the
/// first stretch holds the error and no other stretch holds one.
fn line(i: usize) -> String {
    // Two errors in the middle (the window of a pointer there holds both); the first is the one the lens says.
    let level = if i == ROWS / 2 || i == ROWS / 2 + 5 { "ERROR" } else { "INFO" };
    format!("2026-12-08 10:{:02}:{:02}.000 {level} api line {i}\n", i / 60 % 60, i % 60)
}

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    assert!(Store::load().devices().iter().any(|d| d.name == "prod-2"));
}

#[test]
fn the_lens_shows_while_the_pointer_is_on_the_ruler_and_goes_when_it_leaves() {
    let root = std::env::temp_dir().join(format!("log_nsh_lens_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    fake.put(APP, &(0..ROWS).map(line).collect::<String>());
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
    until(&mut app, "following", |a| lines_shown(a, ROWS) && shows(a, &format!("row-{}", ROWS - 1)));
    settle(&mut app, 400);

    assert!(!shows(&app, "ruler-lens"), "no lens until the pointer is on the ruler");
    app.hover("id:ruler").unwrap();
    until(&mut app, "the lens", |a| shows(a, "ruler-lens"));
    assert!(shows(&app, "ruler-lens-wide") && !shows(&app, "ruler-lens-narrow"), "more than 300 rows: the ruler's lanes, larger");
    assert!(shows(&app, "ruler-lens-band"), "the rows it draws, over the ruler");
    assert!(shows(&app, "ruler-lens-at"), "where the pointer is, in the picture");
    // The one text is the time at the pointer (these rows have times).
    let label = texts(&app).into_iter().find(|t| t.len() == 8 && t.as_bytes()[2] == b':' && t.as_bytes()[5] == b':');
    assert!(label.is_some(), "a time at the pointer: {:?}", texts(&app).iter().filter(|t| t.contains(':')).collect::<Vec<_>>());
    // No numbers and no legend: no text of the picture but the one label.
    assert_eq!(app.screen().count("id:ruler-lens-label").unwrap(), 1);
    // The window holds errors: the time of the first, once, with the Error's dot and no count.
    assert_eq!(app.screen().count("id:ruler-lens-error").unwrap(), 1, "one line for the first error, not one per error");
    assert!(shows(&app, "ruler-lens-error-dot"));
    let first = format!("10:{:02}:{:02}", ROWS / 2 / 60 % 60, ROWS / 2 % 60);
    assert!(texts(&app).iter().any(|t| *t == first), "the first error's time {first}: {:?}", texts(&app).iter().filter(|t| t.contains(':')).collect::<Vec<_>>());

    app.hover("id:columns").unwrap();
    until(&mut app, "the lens gone", |a| !shows(a, "ruler-lens"));
    assert!(!shows(&app, "ruler-lens-band"), "the band goes with it");
    let _ = std::fs::remove_dir_all(&root);
}
