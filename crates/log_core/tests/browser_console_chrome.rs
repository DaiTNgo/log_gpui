//! Browser Console against a real Chrome (browser-console task 7.1).
//!
//! Runs only when `BROWSER_CONSOLE_CHROME` holds the path of a Chromium
//! browser (Chrome, Edge, Brave); otherwise it passes without doing anything.
//! It starts that browser headless, with a profile of its own in a temp
//! folder and a free debugging port, on a page that calls `console.log`,
//! `console.error` and throws an error nobody catches, then reads the page
//! through a `BrowserHub` and checks the lines.
//!
//! ```text
//! BROWSER_CONSOLE_CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
//!   cargo test -p log_core --test browser_console_chrome
//! ```

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use log_core::browser_console::line_from_event;
use log_core::cdp::{BrowserHub, Endpoint, HubStatus, TabEvent, TabKind};

const PAGE: &str = r#"<!doctype html><title>console page</title><body><script>
console.log("hello %s, n=%d", "world", 42, {a: 1});
console.error("bad thing", new Error("boom"));
setTimeout(function () { throw new Error("uncaught boom"); }, 100);
</script></body>"#;

/// Stops the browser when the test ends, however it ends.
struct Browser(Child);

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

#[test]
fn a_page_of_a_real_browser_gives_its_console_lines() {
    let Ok(exe) = std::env::var("BROWSER_CONSOLE_CHROME") else {
        eprintln!("BROWSER_CONSOLE_CHROME is not set: skipped");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let page = dir.path().join("page.html");
    std::fs::write(&page, PAGE).unwrap();
    let port = free_port();
    let child = Command::new(exe)
        .arg("--headless=new")
        .arg(format!("--remote-debugging-port={port}"))
        .arg(format!("--user-data-dir={}", dir.path().join("profile").display()))
        .args(["--no-first-run", "--no-default-browser-check"])
        .arg(format!("file://{}", page.display()))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the browser starts");
    let _browser = Browser(child);

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let hub = BrowserHub::spawn(rt.handle(), Endpoint::new("127.0.0.1", port));
        let deadline = Instant::now() + Duration::from_secs(30);

        // The tab of the page, once the browser is up.
        let tab = loop {
            let state = hub.state();
            if let HubStatus::Failed { error } = &state.status {
                panic!("the hub failed: {error}");
            }
            if let Some(t) = state.tabs.iter().find(|t| t.kind == TabKind::Page && t.url.ends_with("page.html")) {
                break t.clone();
            }
            assert!(Instant::now() < deadline, "no tab for the page");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };

        // The page has printed by now or will: the browser sends what it
        // already had when the console is enabled.
        let stream = hub.open_tab(&tab.target_id);
        let mut lines = Vec::new();
        while lines.len() < 3 {
            let left = deadline.saturating_duration_since(Instant::now());
            let event = tokio::time::timeout(left, stream.recv()).await.expect("3 console lines in time").expect("the stream stays open");
            if let TabEvent::Console(c) = event {
                if let Some(line) = line_from_event(&c.method, &c.params) {
                    lines.push(line);
                }
            }
        }

        let log = lines.iter().find(|l| l.message.starts_with("hello")).expect("the console.log line");
        assert_eq!(log.level.as_str(), "INFO");
        assert_eq!(log.message, "hello world, n=42 Object", "the placeholders are filled and the object is a preview");
        assert!(log.module.ends_with("page.html:2"), "module {}", log.module);

        let error = lines.iter().find(|l| l.message.starts_with("bad thing")).expect("the console.error line");
        assert_eq!(error.level.as_str(), "ERROR");
        assert!(error.message.contains("Error: boom"), "message {}", error.message);
        assert!(error.module.ends_with("page.html:3"), "module {}", error.module);
        assert!(error.continuation.iter().any(|l| l.contains("page.html:3")), "a stack of Continuation Lines: {:?}", error.continuation);

        let uncaught = lines.iter().find(|l| l.message.contains("uncaught boom")).expect("the uncaught error");
        assert_eq!(uncaught.level.as_str(), "ERROR");
        assert!(uncaught.module.ends_with("page.html:4"), "module {}", uncaught.module);
        assert!(!uncaught.continuation.is_empty(), "the stack of an uncaught error");

        // Every line is `<time>\t<LEVEL>\t<module>\t<message>`.
        for l in &lines {
            assert_eq!(l.text.split('\t').count(), 4, "{:?}", l.text);
        }
    });
}
