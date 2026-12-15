//! Browser Console in the app (headless, `nsh-testing`) against a real
//! Chromium browser: add a Device Browser, connect it, tick the tab of a
//! page, Follow it into a new Live Log Space and read the lines the page
//! prints (browser-console task 7.2, on whichever browser is at hand).
//!
//! Runs only when `BROWSER_CONSOLE_CHROME` holds the path of Chrome, Edge or
//! Brave; otherwise it passes without doing anything. Its own test binary:
//! the config folder is per process.
//!
//! ```text
//! BROWSER_CONSOLE_CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
//!   cargo test -p log_nsh --test browser_console_gui -- --nocapture
//! ```

use log_core::cdp::{BrowserHub, Endpoint, TabKind};
use log_nsh::device::{Device, Kind, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PAGE: &str = r#"<!doctype html><title>console page</title><body><script>
console.log("hello from the page");
console.error("an error from the page");
var n = 0;
setInterval(function () { n += 1; console.log("tick " + n); }, 500);
</script></body>"#;

/// Stops the browser when the test ends, however it ends.
struct Browser(Child);

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to `secs` for `f`; on failure says what the screen held.
fn until(app: &mut Headless, secs: u64, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..secs * 20 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:#?}", texts(app));
}

#[test]
fn a_tab_of_a_real_browser_is_followed_into_a_live_log_space() {
    let Ok(exe) = std::env::var("BROWSER_CONSOLE_CHROME") else {
        eprintln!("BROWSER_CONSOLE_CHROME is not set: skipped");
        return;
    };
    let root = std::env::temp_dir().join(format!("log_nsh_browser_console_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }

    // The browser, on a page that prints.
    let page = root.join("page.html");
    std::fs::write(&page, PAGE).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = Command::new(exe)
        .arg("--headless=new")
        .arg(format!("--remote-debugging-port={port}"))
        .arg(format!("--user-data-dir={}", root.join("profile").display()))
        .args(["--no-first-run", "--no-default-browser-check"])
        .arg(format!("file://{}", page.display()))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the browser starts");
    let _browser = Browser(child);

    // Its tab id, to press the row of that tab.
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    let target_id = rt.block_on(async {
        let hub = BrowserHub::spawn(rt.handle(), Endpoint::new("127.0.0.1", port));
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(t) = hub.state().tabs.iter().find(|t| t.kind == TabKind::Page && t.url.ends_with("page.html")) {
                break t.target_id.clone();
            }
            assert!(Instant::now() < deadline, "no tab for the page");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    });

    // The Device.
    let mut store = Store::load();
    let mut dev = Device::new("chrome-dev", Kind::Browser);
    dev.host = "127.0.0.1".into();
    dev.port = port;
    store.put("chrome-dev", &dev).unwrap();

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // A double click on the Device connects it.
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);
    app.press("id:dev-chrome-dev").unwrap();
    settle(&mut app, 300);
    app.press("id:dev-chrome-dev").unwrap();
    app.press("id:dev-chrome-dev").unwrap();
    until(&mut app, 20, "the tab list of the browser", |a| shows(a, "id:dev-browser-tabs") && shows(a, &format!("id:dev-tab-{target_id}")));
    assert!(texts(&app).iter().any(|t| t.contains("console page")), "the title of the tab: {:?}", texts(&app));
    assert!(!shows(&app, "id:dev-shell"), "a Browser has no Shell");

    // Tick the tab and Follow it into a new Live Log Space.
    app.press(&format!("id:dev-tab-{target_id}")).unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:dev-into-new"), "the Into chips");
    app.press("id:dev-browser-follow").unwrap();

    // The lines of the page are rows of the Space.
    until(&mut app, 20, "the lines of the page", |a| {
        let t = texts(a);
        t.iter().any(|x| x.contains("hello from the page")) && t.iter().any(|x| x.contains("an error from the page")) && t.iter().any(|x| x.contains("tick "))
    });
    let t = texts(&app);
    println!("--- on screen ---\n{t:#?}");
    assert!(t.iter().any(|x| x == "ERROR"), "the LEVEL column: {t:?}");
    assert!(t.iter().any(|x| x.ends_with("page.html:3")), "the MODULE column: {t:?}");

    // Lines keep coming while the tab is open.
    let ticks = |a: &Headless| texts(a).iter().filter(|x| x.starts_with("tick ")).count();
    let before = ticks(&app);
    until(&mut app, 10, "more ticks", |a| ticks(a) > before);
    let _ = std::fs::remove_dir_all(&root);
}
