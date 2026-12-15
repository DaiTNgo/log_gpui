//! The Chrome DevTools Protocol (CDP), to read the console of a Chromium
//! browser (Chrome, Edge, Brave) that runs with a remote debugging port.
//!
//! - `version`: the one plain HTTP request (`GET /json/version`), and the
//!   check that the browser is Chromium.
//! - `connection`: one WebSocket to the browser endpoint; commands with an
//!   `id` whose result is awaited, events with the `sessionId` they come
//!   from. Only the methods of `ALLOWED_METHODS` can be sent.
//! - `hub`: `BrowserHub`, the one connection of a Device Browser, its live
//!   tab list, and a console event stream per tab being read.
//!
//! The app only reads. It never sends `Runtime.evaluate`, or any command
//! that runs script in or changes a page: the open port is full control of
//! the browser, so what may be sent is one list, checked in one place
//! (`CdpConnection::call`).

mod connection;
mod hub;
mod version;

#[cfg(test)]
mod fake;

pub use connection::{CdpConnection, CdpEvent, CdpEvents, Opened};
pub use hub::{
    BrowserHub, ConsoleEvent, EventSource, HubConfig, HubState, HubStatus, TabEvent, TabInfo, TabKind, TabStream,
};
pub use version::{BrowserVersion, Endpoint, fetch_version, is_chromium, probe};

use std::fmt;

/// The CDP methods the app may send. Nothing here runs script in a page,
/// navigates it, or changes it: they list tabs, attach to them, and turn on
/// the console events of the tabs being read.
pub const ALLOWED_METHODS: &[&str] = &[
    "Target.setDiscoverTargets",
    "Target.getTargets",
    "Target.attachToTarget",
    "Target.detachFromTarget",
    "Target.setAutoAttach",
    "Runtime.enable",
    "Runtime.disable",
    "Log.enable",
    "Log.disable",
];

/// Whether `method` may be sent (see `ALLOWED_METHODS`).
pub fn is_allowed(method: &str) -> bool {
    ALLOWED_METHODS.contains(&method)
}

/// `Runtime.consoleAPICalled`: a `console.*` call.
pub const EVENT_CONSOLE_API: &str = "Runtime.consoleAPICalled";
/// `Runtime.exceptionThrown`: an uncaught error or an unhandled rejection.
pub const EVENT_EXCEPTION: &str = "Runtime.exceptionThrown";
/// `Log.entryAdded`: a message of the browser itself (network, CSP, ...).
pub const EVENT_LOG_ENTRY: &str = "Log.entryAdded";
/// `Runtime.executionContextsCleared`: a reload or a move to another page.
pub const EVENT_CONTEXTS_CLEARED: &str = "Runtime.executionContextsCleared";

/// The events a `TabStream` passes on as `TabEvent::Console`.
pub const CONSOLE_EVENTS: &[&str] = &[
    EVENT_CONSOLE_API,
    EVENT_EXCEPTION,
    EVENT_LOG_ENTRY,
    EVENT_CONTEXTS_CLEARED,
];

/// Why a CDP request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CdpError {
    /// The port cannot be reached, or the connection broke.
    Network(String),
    /// The port answered, but the browser is not Chromium.
    NotChromium,
    /// The port answered something that is not the DevTools endpoint.
    BadResponse(String),
    /// The browser answered a command with an error.
    Remote { code: i64, message: String },
    /// The method is not in `ALLOWED_METHODS`; nothing was sent.
    NotAllowed(String),
    /// The connection is closed.
    Closed,
    /// No answer in time.
    Timeout,
}

impl CdpError {
    /// The connection is (or is taken to be) lost: reconnecting may help.
    pub fn is_connection_loss(&self) -> bool {
        matches!(self, CdpError::Network(_) | CdpError::Closed | CdpError::Timeout)
    }

    /// Trying again cannot help: the user must change something.
    pub fn needs_user(&self) -> bool {
        matches!(self, CdpError::NotChromium | CdpError::BadResponse(_))
    }
}

impl fmt::Display for CdpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CdpError::Network(e) => write!(f, "{e}"),
            CdpError::NotChromium => write!(f, "Only Chromium browsers (Chrome, Edge, Brave) are supported"),
            CdpError::BadResponse(e) => write!(f, "Not a browser debugging port: {e}"),
            CdpError::Remote { code, message } => write!(f, "{message} ({code})"),
            CdpError::NotAllowed(m) => write!(f, "CDP method not allowed: {m}"),
            CdpError::Closed => write!(f, "Connection to the browser closed"),
            CdpError::Timeout => write!(f, "The browser did not answer in time"),
        }
    }
}

impl std::error::Error for CdpError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_methods_cannot_run_or_change_a_page() {
        for method in ALLOWED_METHODS {
            let (domain, _) = method.split_once('.').expect("Domain.method");
            assert!(matches!(domain, "Target" | "Runtime" | "Log"), "{method}");
            for banned in [
                "evaluate",
                "callFunction",
                "compile",
                "navigate",
                "dispatch",
                "emulate",
                "create",
                "close",
            ] {
                assert!(!method.contains(banned), "{method}");
            }
        }
        assert!(!is_allowed("Runtime.evaluate"));
        assert!(!is_allowed("Runtime.callFunctionOn"));
        assert!(!is_allowed("Page.navigate"));
        assert!(!is_allowed("Target.closeTarget"));
        assert!(!is_allowed("Target.createTarget"));
        assert!(is_allowed("Runtime.enable"));
    }

    #[test]
    fn errors_say_what_to_do() {
        assert_eq!(
            CdpError::NotChromium.to_string(),
            "Only Chromium browsers (Chrome, Edge, Brave) are supported"
        );
        assert!(CdpError::NotChromium.needs_user());
        assert!(!CdpError::Network("refused".into()).needs_user());
        assert!(CdpError::Closed.is_connection_loss());
        assert!(
            !CdpError::Remote {
                code: 1,
                message: "x".into()
            }
            .is_connection_loss()
        );
    }
}
