//! Spike of the Browser Console (openspec change `browser-console`, task 2.1).
//!
//! Connects to a Chromium browser, attaches to its first page tab, turns on
//! `Runtime` and `Log`, and prints every console event with a sequence number
//! and the milliseconds since the start. It answers three questions of
//! design.md:
//!
//! 1. Does `Runtime.enable` (and `Log.enable`) send the messages the page
//!    printed before we attached? Each console event is marked `old` (its
//!    timestamp is from before we attached) or `new`, and a summary line
//!    after the first second says how many old ones came, and whether they
//!    came before the answer of the command or after it.
//! 2. In which order do `Runtime.executionContextsCleared` and
//!    `Target.targetInfoChanged` come when the tab reloads, and when it goes
//!    to another page? A line `ORDER: ...` is printed for each pair.
//! 3. Do the events of iframes and dedicated workers come through
//!    `Target.setAutoAttach`? They are printed with the session they come
//!    from (`tab`, `iframe ...`, `worker ...`).
//!
//! Start the browser with its own profile (Chrome 136 and later ignore the
//! flag with the default one):
//!
//!   chrome --remote-debugging-port=9222 --user-data-dir=/tmp/cdp-spike
//!
//! Open a page that has already run `console.log` (so the replay shows),
//! then run, from the repository root:
//!
//!   cargo run -p log_core --example cdp_spike -- 127.0.0.1:9222
//!
//! and in the tab: reload it, go to another URL, `history.pushState`, add an
//! iframe, start a `new Worker(...)` that logs. Stop with Ctrl-C.
//!
//! Only the commands of `cdp::ALLOWED_METHODS` are sent: nothing is run in
//! the page.

use log_core::cdp::{
    CdpConnection, CdpError, CdpEvent, EVENT_CONSOLE_API, EVENT_CONTEXTS_CLEARED, EVENT_EXCEPTION, EVENT_LOG_ENTRY,
    Endpoint,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long after `Runtime.enable` and `Log.enable` the replay is counted.
const SETTLE: Duration = Duration::from_millis(1500);
/// Two events this close are one navigation.
const PAIR_WITHIN: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq)]
enum Navigation {
    ContextsCleared,
    InfoChanged,
}

struct Spike {
    started: Instant,
    seq: u32,
    tab_target: String,
    /// What each session is, for the lines.
    sessions: HashMap<String, String>,
    attached_ms: f64,
    /// Counting the replay: (old console calls, old exceptions, old log entries).
    old: (u32, u32, u32),
    new: (u32, u32, u32),
    /// The first of a pair of events of one navigation, waiting for the other.
    pending: Option<(Navigation, Instant)>,
}

#[tokio::main]
async fn main() {
    let address = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1:9222".to_string());
    let Some((host, port)) = address
        .rsplit_once(':')
        .and_then(|(h, p)| Some((h.to_string(), p.parse::<u16>().ok()?)))
    else {
        eprintln!("usage: cdp_spike host:port");
        std::process::exit(2);
    };
    if let Err(e) = run(Endpoint::new(host, port)).await {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

async fn run(endpoint: Endpoint) -> Result<(), CdpError> {
    let opened = CdpConnection::connect(&endpoint).await?;
    let (conn, mut events) = (opened.connection, opened.events);
    println!("Browser: {}", opened.version.browser);
    println!("Protocol: {}", opened.version.protocol_version);
    println!("User-Agent: {}", opened.version.user_agent);

    conn.call(None, "Target.setDiscoverTargets", json!({ "discover": true }))
        .await?;
    let list = conn.call(None, "Target.getTargets", json!({})).await?;
    let infos = list["targetInfos"].as_array().cloned().unwrap_or_default();
    println!("Targets ({}):", infos.len());
    for info in &infos {
        println!(
            "  {:14} {} {}",
            text(info, "type"),
            text(info, "targetId"),
            text(info, "url")
        );
    }
    let Some(tab) = infos
        .iter()
        .find(|i| text(i, "type") == "page" && !text(i, "url").starts_with("devtools://"))
    else {
        println!("No page tab: open one, then run again.");
        return Ok(());
    };
    let target_id = text(tab, "targetId");
    println!("\nAttaching to {} ({})\n", target_id, text(tab, "url"));

    let attached = conn
        .call(
            None,
            "Target.attachToTarget",
            json!({ "targetId": target_id, "flatten": true }),
        )
        .await?;
    let session = attached["sessionId"].as_str().unwrap_or_default().to_string();
    let mut spike = Spike {
        started: Instant::now(),
        seq: 0,
        tab_target: target_id,
        sessions: HashMap::from([(session.clone(), "tab".to_string())]),
        attached_ms: now_ms(),
        old: (0, 0, 0),
        new: (0, 0, 0),
        pending: None,
    };

    conn.call(
        Some(&session),
        "Target.setAutoAttach",
        json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true }),
    )
    .await?;

    // Events that arrive before the answer of `Runtime.enable` are its replay.
    conn.call(Some(&session), "Runtime.enable", json!({})).await?;
    let mut before_answer = 0;
    while let Some(event) = events.try_recv() {
        if is_console(&event) {
            before_answer += 1;
        }
        spike.handle(&conn, event, "replay").await?;
    }
    println!("-- Runtime.enable answered; {before_answer} console event(s) came before its answer");
    conn.call(Some(&session), "Log.enable", json!({})).await?;
    let mut log_before_answer = 0;
    while let Some(event) = events.try_recv() {
        if event.method == EVENT_LOG_ENTRY {
            log_before_answer += 1;
        }
        spike.handle(&conn, event, "replay").await?;
    }
    println!("-- Log.enable answered; {log_before_answer} Log.entryAdded came before its answer");

    // The rest of the settle time: a replay that comes after the answers.
    let settle_end = tokio::time::Instant::now() + SETTLE;
    while let Ok(Some(event)) = tokio::time::timeout_at(settle_end, events.recv()).await {
        spike.handle(&conn, event, "after enable").await?;
    }
    spike.summary(before_answer, log_before_answer);
    println!("\nNow reload the tab, go to another URL, pushState, add an iframe, start a worker. Ctrl-C to stop.\n");

    loop {
        match events.recv().await {
            Some(event) => {
                if spike.handle(&conn, event, "live").await? {
                    return Ok(());
                }
            }
            None => {
                println!("-- connection closed");
                return Ok(());
            }
        }
    }
}

fn is_console(event: &CdpEvent) -> bool {
    event.method == EVENT_CONSOLE_API || event.method == EVENT_EXCEPTION
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn short(s: &str, max: usize) -> String {
    let one_line: String = s.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    if one_line.chars().count() <= max {
        one_line
    } else {
        let cut: String = one_line.chars().take(max).collect();
        format!("{cut}...")
    }
}

/// An argument of `console.*` the way DevTools would show it, roughly.
fn arg_text(arg: &Value) -> String {
    if let Some(value) = arg.get("value") {
        return match value {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
    }
    if let Some(preview) = arg.get("preview") {
        return format!("{} {}", text(arg, "description"), short(&preview.to_string(), 120));
    }
    for key in ["description", "unserializableValue"] {
        if let Some(s) = arg.get(key).and_then(Value::as_str) {
            return s.to_string();
        }
    }
    text(arg, "type")
}

/// `url:line` of the first stack frame, or of the exception.
fn place(frames: Option<&Value>) -> String {
    match frames.and_then(|f| f.get(0)) {
        Some(frame) => format!(
            "{}:{}",
            text(frame, "url"),
            frame["lineNumber"].as_i64().unwrap_or(0) + 1
        ),
        None => "-".to_string(),
    }
}

impl Spike {
    /// Print one event. `true` when the tab was closed.
    async fn handle(&mut self, conn: &CdpConnection, event: CdpEvent, phase: &str) -> Result<bool, CdpError> {
        self.seq += 1;
        let ms = self.started.elapsed().as_millis();
        let from = match &event.session_id {
            Some(s) => self.sessions.get(s).cloned().unwrap_or_else(|| format!("session {s}")),
            None => "browser".to_string(),
        };
        let head = format!(
            "#{:<3} +{:>6}ms [{:<5}] {:<28} ({from})",
            self.seq, ms, phase, event.method
        );
        let p = &event.params;
        match event.method.as_str() {
            EVENT_CONSOLE_API => {
                let args: Vec<String> = p["args"]
                    .as_array()
                    .map(|a| a.iter().map(arg_text).collect())
                    .unwrap_or_default();
                let age = self.age(p["timestamp"].as_f64(), 0);
                println!(
                    "{head} {age} {} {} | {}",
                    text(p, "type"),
                    place(p["stackTrace"].get("callFrames")),
                    short(&args.join(" "), 160)
                );
            }
            EVENT_EXCEPTION => {
                let details = &p["exceptionDetails"];
                let age = self.age(p["timestamp"].as_f64(), 1);
                let description = details["exception"]["description"]
                    .as_str()
                    .or(details["text"].as_str())
                    .unwrap_or("");
                println!(
                    "{head} {age} {}:{} | {}",
                    text(details, "url"),
                    details["lineNumber"].as_i64().unwrap_or(0) + 1,
                    short(description, 160)
                );
            }
            EVENT_LOG_ENTRY => {
                let entry = &p["entry"];
                let age = self.age(entry["timestamp"].as_f64(), 2);
                println!(
                    "{head} {age} {} {} {} | {}",
                    text(entry, "level"),
                    text(entry, "source"),
                    text(entry, "url"),
                    short(&text(entry, "text"), 160)
                );
            }
            EVENT_CONTEXTS_CLEARED => {
                println!("{head}");
                self.pair(Navigation::ContextsCleared, &from);
            }
            "Runtime.executionContextCreated" => {
                let c = &p["context"];
                println!(
                    "{head} id={} origin={} name={:?} default={}",
                    c["id"],
                    text(c, "origin"),
                    text(c, "name"),
                    c["auxData"]["isDefault"]
                );
            }
            "Target.targetInfoChanged" => {
                let info = &p["targetInfo"];
                if text(info, "targetId") == self.tab_target {
                    println!("{head} url={} title={:?}", text(info, "url"), text(info, "title"));
                    self.pair(Navigation::InfoChanged, &from);
                } else {
                    println!("{head} {} {}", text(info, "type"), text(info, "url"));
                }
            }
            "Target.targetDestroyed" if text(p, "targetId") == self.tab_target => {
                println!("{head} (our tab was closed)");
                return Ok(true);
            }
            // In a session: a frame or a worker of the tab. (Ours, on the browser
            // endpoint, is only printed.)
            "Target.attachedToTarget" if event.session_id.is_some() => {
                let child = text(p, "sessionId");
                let info = &p["targetInfo"];
                let label = format!("{} {}", text(info, "type"), text(info, "url"));
                println!("{head} {label}");
                self.sessions.insert(child.clone(), label);
                // Read it too: that is what the app would do.
                for method in ["Runtime.enable", "Log.enable"] {
                    if let Err(e) = conn.call(Some(&child), method, json!({})).await {
                        println!("      {method} on the child failed: {e}");
                    }
                }
                let auto = json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true });
                if let Err(e) = conn.call(Some(&child), "Target.setAutoAttach", auto).await {
                    println!("      setAutoAttach on the child failed: {e}");
                }
            }
            "Target.detachedFromTarget" => {
                println!("{head} {}", text(p, "sessionId"));
            }
            // Target.targetCreated of other tabs and other chatter: the name only.
            _ => println!("{head}"),
        }
        Ok(false)
    }

    /// `old` when the message is from before we attached, else `new`; counted.
    fn age(&mut self, timestamp_ms: Option<f64>, which: usize) -> &'static str {
        let old = timestamp_ms.is_some_and(|t| t < self.attached_ms);
        let counts = if old { &mut self.old } else { &mut self.new };
        match which {
            0 => counts.0 += 1,
            1 => counts.1 += 1,
            _ => counts.2 += 1,
        }
        if old { "old" } else { "new" }
    }

    /// The two events of one navigation, whichever comes first.
    fn pair(&mut self, kind: Navigation, from: &str) {
        // The iframes clear their own contexts: only the tab counts.
        if kind == Navigation::ContextsCleared && from != "tab" {
            return;
        }
        match self.pending.take() {
            Some((first, at)) if first != kind && at.elapsed() < PAIR_WITHIN => {
                let (a, b) = match first {
                    Navigation::ContextsCleared => ("Runtime.executionContextsCleared", "Target.targetInfoChanged"),
                    Navigation::InfoChanged => ("Target.targetInfoChanged", "Runtime.executionContextsCleared"),
                };
                println!("      ORDER: {a} came BEFORE {b}");
            }
            _ => self.pending = Some((kind, Instant::now())),
        }
    }

    fn summary(&self, console_before_answer: u32, log_before_answer: u32) {
        println!("\n== Replay of what the page printed before we attached ==");
        println!("   old console.* calls : {}", self.old.0);
        println!("   old exceptions      : {}", self.old.1);
        println!("   old Log entries     : {}", self.old.2);
        println!(
            "   (new ones during the first second: {}/{}/{})",
            self.new.0, self.new.1, self.new.2
        );
        println!("   console events before the answer of Runtime.enable: {console_before_answer}");
        println!("   Log.entryAdded before the answer of Log.enable    : {log_before_answer}");
        if self.old.0 + self.old.1 + self.old.2 > 0 {
            println!("   => Runtime.enable / Log.enable DO replay old messages (dedupe by timestamp is needed).");
        } else {
            println!("   => nothing old came (print something in the page before running, to be sure).");
        }
    }
}
