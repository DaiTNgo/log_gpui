//! URLs of a Browser Device's tabs (openspec browser-console, decision 5):
//! the `host/path` a source is named by, a URL Pattern matched on it, and
//! finding a tab again after a reconnect.
//!
//! The pure matching lives in `log_core::cdp::url` (the Browser Console
//! source finds its tab again with it, and `log_core` cannot depend on this
//! crate); this module re-exports it for the callers here.

pub use log_core::cdp::url::{UrlMatcher, host_path, pattern_text, pick_tab, url_matches};
