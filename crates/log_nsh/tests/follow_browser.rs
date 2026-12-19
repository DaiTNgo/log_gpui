//! "Follow a browser…" from the Open picker (change `this-computer`, task 6,
//! headless `nsh-testing`): the card (URL, the URL Pattern that follows it until
//! it is typed in, Follow that does nothing without a URL), and Follow itself
//! against a fake debugging port at `127.0.0.1:9222`: the Device Browser "Browser
//! on This Mac" is saved, a tab is asked for at the URL, and a new Live Log
//! Space named after the host and port follows the URL Pattern. The browser is
//! never started (the fake answers like one that is running). Its own test
//! binary: the config folder is per process. When something already answers on
//! port 9222 the Follow part is skipped, so a browser of the user is never
//! driven by a test.

use log_nsh::picker::Platform;
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..100 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

fn press(app: &mut Headless, id: &str) {
    app.press(&format!("id:{id}")).unwrap();
    settle(app, 150);
}

/// A browser's debugging port: says it is Chrome, lists no tab, opens the tab asked for.
/// The request lines it got are in the returned list.
fn fake_browser(listener: TcpListener) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap_or(0);
            let first = String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string();
            let body = if first.contains("/json/version") {
                r#"{"Browser":"Chrome/131.0.0.0"}"#
            } else if first.contains("/json/list") {
                "[]"
            } else {
                "{}"
            };
            log.lock().unwrap().push(first);
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
        }
    });
    seen
}

fn this_computer() -> &'static str {
    match Platform::current() {
        Platform::MacOs => "This Mac",
        Platform::Windows => "This PC",
        Platform::Linux => "This Computer",
    }
}

#[test]
fn follow_a_browser_from_the_picker() {
    let root = std::env::temp_dir().join(format!("log_nsh_follow_browser_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let seen = TcpListener::bind((Ipv4Addr::LOCALHOST, 9222)).ok().map(fake_browser);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- The entry is in the this-computer section of the picker, and opens the card.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:pk-follow-browser") && !shows(&app, "id:pk-follow-program") && !shows(&app, "id:pk-home"), "{:?}", texts(&app));
    press(&mut app, "pk-follow-browser");
    assert!(shows(&app, "id:fb-dialog") && !shows(&app, "id:picker"), "{:?}", texts(&app));
    assert!(shows(&app, "id:fb-url") && shows(&app, "id:fb-pattern") && shows(&app, "id:fb-into-new"));

    // ---- Follow with no URL does nothing.
    press(&mut app, "fb-follow");
    assert!(shows(&app, "id:fb-dialog"), "{:?}", texts(&app));

    // ---- The pattern follows the URL; once typed in, it stays.
    app.type_text("id:fb-url", "127.0.0.1:8080/app").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Reads every tab whose URL matches 127.0.0.1:8080/*, also tabs opened later"), "the pattern follows the URL: {:?}", texts(&app));
    assert!(has(&app, "A new Live Log Space “127.0.0.1:8080”"), "{:?}", texts(&app));
    app.clear("id:fb-pattern").unwrap();
    app.type_text("id:fb-pattern", "127.0.0.1:8080/app/*").unwrap();
    settle(&mut app, 150);
    app.clear("id:fb-url").unwrap();
    app.type_text("id:fb-url", "127.0.0.1:8080/other").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Reads every tab whose URL matches 127.0.0.1:8080/app/*, also tabs opened later"), "the pattern typed stays: {:?}", texts(&app));
    assert!(has(&app, "A new Live Log Space “127.0.0.1:8080”"), "{:?}", texts(&app));

    // ---- Esc closes the card and follows nothing.
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:fb-dialog"));

    let Some(seen) = seen else {
        eprintln!("port 9222 is in use: the Follow part is skipped");
        let _ = std::fs::remove_dir_all(&root);
        return;
    };

    // ---- Follow: a Device Browser is saved, the tab is asked for, a Live Log Space follows the pattern.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    press(&mut app, "pk-follow-browser");
    app.type_text("id:fb-url", "127.0.0.1:8080/app").unwrap();
    settle(&mut app, 150);
    press(&mut app, "fb-follow");
    until(&mut app, "the card closes", |a| !shows(a, "id:fb-dialog"));
    let requests = seen.lock().unwrap().clone();
    assert!(requests.iter().any(|r| r.starts_with("PUT /json/new?http://127.0.0.1:8080/app ")), "{requests:?}");
    until(&mut app, "the Live Log Space", |a| has(a, "127.0.0.1:8080"));
    let device = format!("Browser on {}", this_computer());
    let saved = std::fs::read_to_string(root.join("cfg/devices.json")).unwrap_or_default();
    assert!(saved.contains(&device), "the Device Browser is saved: {saved}");
    assert!(saved.contains("127.0.0.1") && saved.contains("9222"), "{saved}");

    let _ = std::fs::remove_dir_all(&root);
}
