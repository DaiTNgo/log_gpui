//! Save output as .log… of a Remote Command (headless, `nsh-testing`, over a
//! `FakeRemote` that prints what the test says): the menu of its Live Log
//! Space's row writes what the command printed, held now, to
//! `<name>.log` in the downloads folder; saved again later, the file holds
//! what came since too, and past the Live Window only the lines held, copied
//! from its Remote Cache on disk. Its own test binary: the config folder and the fake
//! are per process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::sync::Arc;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn has_start(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.starts_with(t))
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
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

/// The sidebar row of the Log Space opened last.
fn newest_row(app: &Headless) -> String {
    (0..64).rev().map(|n| format!("id:space-{n}")).find(|r| shows(app, r)).unwrap()
}

const COMMAND: &str = "kubectl logs -f worker";

fn line(i: usize) -> String {
    format!("2026-12-08 10:00:{i:02}.000 INFO worker line {i}\n")
}

#[test]
fn save_output_writes_what_the_command_printed() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_save_output_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();
    // A Live Window of 20 lines, so the oldest leave with few.
    std::fs::write(root.join("cfg/settings.tsv"), "liveWindow\t20\n").unwrap();

    let fake = FakeRemote::new();
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- A Remote Command followed in a Live Log Space; it prints two lines.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2$ {COMMAND}")).unwrap();
    until(&mut app, "the command typed", |a| has(a, COMMAND) && !has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "the command's space", |a| has(a, "Live · prod-2") && has(a, "0 lines"));
    let printed = format!("{}{}", line(1), line(2));
    fake.grow(COMMAND, &printed);
    until(&mut app, "its output", |a| has(a, "2 lines") && has(a, "worker line 2"));

    // ---- Its row's menu: Save output as .log… (not Download: a command is not a file).
    let row = newest_row(&app);
    app.right_click(&row).unwrap();
    settle(&mut app, 100);
    let items = menu(&app);
    assert!(items.iter().any(|x| x == "Save output as .log…"), "{items:?}");
    assert!(!items.iter().any(|x| x == "Download"), "{items:?}");
    app.choose_menu_item("Save output as .log…").unwrap();
    let saved = root.join("downloads/worker.log");
    until(&mut app, "saved", |_| std::fs::read_to_string(&saved).is_ok_and(|s| s == printed));
    until(&mut app, "the note", |a| has_start(a, "Saved the output of worker to "));

    // ---- More output, saved again: the file holds all of it.
    fake.grow(COMMAND, &line(3));
    until(&mut app, "more output", |a| has(a, "3 lines") && has(a, "worker line 3"));
    app.right_click(&row).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Save output as .log…").unwrap();
    let all = format!("{printed}{}", line(3));
    until(&mut app, "saved again", |_| std::fs::read_to_string(&saved).is_ok_and(|s| s == all));

    // ---- Past the Live Window: the lines held now, copied from the Remote Cache on disk.
    fake.grow(COMMAND, &(4..40).map(line).collect::<String>());
    until(&mut app, "the window cut", |a| has(a, "20 lines") && has(a, "worker line 39"));
    let row = newest_row(&app);
    app.right_click(&row).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Save output as .log…").unwrap();
    let held: String = (20..40).map(line).collect();
    until(&mut app, "saved after the cut", |_| std::fs::read_to_string(&saved).is_ok_and(|s| s == held));

    let _ = std::fs::remove_dir_all(&root);
}
