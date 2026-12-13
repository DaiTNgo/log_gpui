//! Whether the MCP Server runs, for the Settings page (Agents): its port, or
//! why it could not start, and the config an MCP client takes.
//!
//! Kept per window (by the window's owner, `Ws::root`) on the UI thread: a
//! signal made by [`super::install`], so the page follows it.

use crate::state::Ws;
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

/// The MCP Server of a window.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// The setting is off (the default).
    Off,
    /// Listening on `127.0.0.1:<port>`.
    Running { port: u16 },
    /// The setting is on but the server could not start, and why
    /// ("Port 47821 is in use").
    Failed(String),
}

struct Entry {
    status: Signal<Status>,
    /// The token the running server checks (never shown, never logged).
    token: Option<String>,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<Owner, Entry>> = RefCell::new(HashMap::new());
}

/// Makes the window's status (Off), under its owner. Called by `install`.
pub(super) fn init(w: Ws) {
    let status = w.root.run(|| signal(Status::Off));
    WINDOWS.with(|m| {
        let mut m = m.borrow_mut();
        m.retain(|o, _| o.is_live());
        m.insert(w.root, Entry { status, token: None });
    });
}

/// The window went: forget it.
pub(super) fn forget(w: Ws) {
    WINDOWS.with(|m| m.borrow_mut().remove(&w.root));
}

pub(super) fn set(w: Ws, s: Status, token: Option<String>) {
    let status = WINDOWS.with(|m| {
        let mut m = m.borrow_mut();
        let e = m.get_mut(&w.root)?;
        e.token = token;
        Some(e.status)
    });
    if let Some(sig) = status {
        if sig.with_untracked(|v| *v != s) {
            sig.set(s);
        }
    }
}

/// The window's MCP Server status; tracked (a view or effect reading it runs
/// again when it changes). Off before the server's `install`.
pub(crate) fn status(w: Ws) -> Status {
    match WINDOWS.with(|m| m.borrow().get(&w.root).map(|e| e.status)) {
        Some(sig) => sig.get(),
        None => Status::Off,
    }
}

/// What an MCP client's config takes to connect (address and header with
/// the token), as JSON; None unless the server runs. Tracked as [`status`].
pub(crate) fn connect_config(w: Ws) -> Option<String> {
    let Status::Running { port } = status(w) else { return None };
    let token = WINDOWS.with(|m| m.borrow().get(&w.root).and_then(|e| e.token.clone()))?;
    Some(config_json(port, &token))
}

/// The client config for `port` and `token`.
pub fn config_json(port: u16, token: &str) -> String {
    let v = serde_json::json!({
        "mcpServers": {
            "log_nsh": {
                "type": "http",
                "url": format!("http://127.0.0.1:{port}/mcp"),
                "headers": { "Authorization": format!("Bearer {token}") }
            }
        }
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

/// For tests: a pretend server. With a fake set, `install` binds no port:
/// the status follows the MCP Server switch (Off when off) and the Port,
/// `Run` as `Running { port }` (token "test-token") and `Fail(why)` as
/// `Failed(why)`. Set it before flipping the switch. A process-wide `Mutex`,
/// so it works whichever thread the headless engine runs on.
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use std::sync::Mutex;

    #[derive(Clone, Debug, PartialEq)]
    pub enum Fake {
        Run,
        Fail(String),
    }

    static FAKE: Mutex<Option<Fake>> = Mutex::new(None);

    /// Sets (or with `None` clears) the pretend server.
    pub fn set_fake(f: Option<Fake>) {
        *FAKE.lock().unwrap_or_else(|e| e.into_inner()) = f;
    }

    pub(crate) fn fake() -> Option<Fake> {
        FAKE.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}
