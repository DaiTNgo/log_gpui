//! STUB of the MCP Server's status for the Settings › Agents page (task 6.1).
//! The real module (task 2.x) replaces this file; keep its interface:
//! [`Status`], [`status`] and [`connect_config`], and the `testing` fake.
//!
//! This stub has no server: with the MCP Server switch on it reports
//! `Failed`, unless a test set a [`testing::Fake`].

use crate::prefs;
use crate::state::Ws;

/// What the MCP Server is doing now.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Off,
    Running { port: u16 },
    Failed(String),
}

/// The MCP Server's status, read reactively on the UI thread (it follows
/// the MCP Server switch and Port).
pub(crate) fn status(w: Ws) -> Status {
    let (on, port) = w.set.prefs.with(|p| (p.switch(prefs::MCP_SERVER), p.mcp_port()));
    if !on {
        return Status::Off;
    }
    #[cfg(any(test, feature = "testing"))]
    if let Some(f) = testing::fake() {
        return match f {
            testing::Fake::Run => Status::Running { port },
            testing::Fake::Fail(why) => Status::Failed(why),
        };
    }
    let _ = port;
    Status::Failed("The MCP Server is not in this build yet.".to_string())
}

/// The MCP config an agent needs (address and `Authorization` header with
/// the token), as JSON; `None` unless the server is running.
pub(crate) fn connect_config(w: Ws) -> Option<String> {
    let Status::Running { port } = status(w) else { return None };
    let config = serde_json::json!({
        "mcpServers": {
            "log_nsh": {
                "type": "http",
                "url": format!("http://127.0.0.1:{port}/mcp"),
                "headers": { "Authorization": format!("Bearer {}", token()) },
            }
        }
    });
    serde_json::to_string_pretty(&config).ok()
}

fn token() -> String {
    "stub-token".to_string()
}

/// For tests: a pretend server. With a fake set, [`status`] still follows the
/// MCP Server switch (Off when off) and the Port, but reports `Run` as
/// `Running { port }` and `Fail(why)` as `Failed(why)`. A process-wide
/// `Mutex`, so it works whichever thread the headless engine runs on.
/// [`status`] reads it without tracking: flip the switch or the port (or
/// reopen the page) after setting it.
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
