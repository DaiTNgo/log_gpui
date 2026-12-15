//! URLs of a Browser Device's tabs (openspec browser-console, decision 5):
//! the `host/path` a source is named by, a URL Pattern matched on it, and
//! finding a tab again after a reconnect.
//!
//! Pure functions: the tab list comes from the CDP hub (`BrowserHub`), the
//! sources from the app's saved `BrowserTab` and `UrlPattern` sources. They
//! live here, in `log_core`, because `BrowserConsoleSource` finds its tab
//! again with them; the app's `device::browser_url` re-exports them.

use globset::{GlobBuilder, GlobMatcher};

/// The scheme prefix of `s` (`http://`, `chrome-extension://`, `*://`), its
/// length; None when `s` has none. Only letters, digits, `+`, `-`, `.` and
/// `*` (a pattern's wildcard scheme) may come before the `://`.
fn scheme_len(s: &str) -> Option<usize> {
    let i = s.find("://")?;
    let scheme = &s[..i];
    (!scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.' | '*'))).then_some(i + 3)
}

/// `http://user@localhost:3000/cart?x=1#top` -> `localhost:3000/cart`: the
/// URL without its scheme, user info, query and fragment, as a source is
/// named and a URL Pattern is matched. The path `/` alone is left out
/// (`http://localhost:3000/` -> `localhost:3000`). A URL with no `://`
/// (`about:blank`) stays as it is, less its fragment and query.
pub fn host_path(url: &str) -> String {
    let u = url.trim();
    let u = u.split('#').next().unwrap_or(u);
    let u = u.split('?').next().unwrap_or(u);
    let u = match scheme_len(u) {
        Some(n) => &u[n..],
        None => return u.to_string(),
    };
    // User info is part of the authority, which ends at the first `/`.
    let (authority, path) = match u.find('/') {
        Some(i) => u.split_at(i),
        None => (u, ""),
    };
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let path = if path == "/" { "" } else { path };
    format!("{host}{path}")
}

/// A URL Pattern as it is kept and shown: without a scheme (`http://localhost:3000/*`
/// -> `localhost:3000/*`), and trimmed. The rest is the user's.
pub fn pattern_text(pattern: &str) -> String {
    let p = pattern.trim();
    match scheme_len(p) {
        Some(n) => p[n..].to_string(),
        None => p.to_string(),
    }
}

/// A URL Pattern compiled: a glob on `host/path` where `*` is any run of
/// characters (`/` too, so `localhost:3000/*` takes `/a/b`), `?` one
/// character and `[abc]` a set. Case is ignored. Build it once to match
/// many URLs.
#[derive(Clone, Debug)]
pub struct UrlMatcher {
    matcher: GlobMatcher,
}

impl UrlMatcher {
    /// Err (what to tell the user): the pattern is empty or does not compile.
    pub fn new(pattern: &str) -> Result<Self, String> {
        let text = pattern_text(pattern);
        if text.is_empty() {
            return Err("the URL Pattern is empty".to_string());
        }
        let glob = GlobBuilder::new(&text)
            .literal_separator(false)
            .backslash_escape(false)
            .case_insensitive(true)
            .build()
            .map_err(|e| format!("the URL Pattern “{text}” is not valid: {}", e.kind()))?;
        Ok(UrlMatcher { matcher: glob.compile_matcher() })
    }

    /// Whether the URL `url` of a tab matches, on its `host/path` (no scheme,
    /// query or fragment). The root of a site (`localhost:3000`) also matches
    /// as `localhost:3000/`, so `localhost:3000/*` takes it.
    pub fn is_match(&self, url: &str) -> bool {
        let hp = host_path(url);
        if self.matcher.is_match(&hp) {
            return true;
        }
        !hp.contains('/') && self.matcher.is_match(format!("{hp}/"))
    }
}

/// Whether `url` matches the URL Pattern `pattern` (false for one that does
/// not compile; [`UrlMatcher::new`] says why).
pub fn url_matches(pattern: &str, url: &str) -> bool {
    UrlMatcher::new(pattern).is_ok_and(|m| m.is_match(url))
}

/// `url` without its fragment: a tab whose `#` changed is the same page.
fn without_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

/// After a reconnect, the tab a source that follows one tab (`BrowserTab`)
/// finds again: the first of `tabs` (`(id, url)`, in the browser's order)
/// whose URL is `last_url` (fragment aside) that no other source has taken
/// (`claimed(id)`). Returns its id. None: no such tab yet, so the source
/// waits and keeps its lines.
pub fn pick_tab<'a>(last_url: &str, tabs: impl IntoIterator<Item = (&'a str, &'a str)>, claimed: impl Fn(&str) -> bool) -> Option<&'a str> {
    let want = without_fragment(last_url);
    tabs.into_iter().find(|(id, url)| without_fragment(url) == want && !claimed(id)).map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn host_path_drops_scheme_query_fragment_and_user_info() {
        assert_eq!(host_path("http://localhost:3000/cart"), "localhost:3000/cart");
        assert_eq!(host_path("https://example.com/a/b?x=1&y=2#top"), "example.com/a/b");
        assert_eq!(host_path("https://user:pw@example.com/a"), "example.com/a");
        assert_eq!(host_path("  http://localhost:3000/cart  "), "localhost:3000/cart");
        assert_eq!(host_path("chrome-extension://abcdef/popup.html"), "abcdef/popup.html");
        assert_eq!(host_path("file:///C:/x/index.html"), "/C:/x/index.html");
    }

    #[test]
    fn the_root_path_alone_is_left_out_and_a_url_with_no_authority_stays() {
        assert_eq!(host_path("http://localhost:3000/"), "localhost:3000");
        assert_eq!(host_path("http://localhost:3000"), "localhost:3000");
        assert_eq!(host_path("http://localhost:3000/cart/"), "localhost:3000/cart/");
        assert_eq!(host_path("about:blank"), "about:blank");
        assert_eq!(host_path("about:blank#x"), "about:blank");
        assert_eq!(host_path(""), "");
    }

    #[test]
    fn pattern_text_drops_only_the_scheme() {
        assert_eq!(pattern_text("http://localhost:3000/*"), "localhost:3000/*");
        assert_eq!(pattern_text("*://localhost:3000/*"), "localhost:3000/*");
        assert_eq!(pattern_text(" localhost:3000/* "), "localhost:3000/*");
        // A `?` is a wildcard here, not a query.
        assert_eq!(pattern_text("localhost:300?/*"), "localhost:300?/*");
    }

    #[test]
    fn a_star_crosses_slashes_and_the_scheme_is_not_matched() {
        let m = UrlMatcher::new("localhost:3000/*").unwrap();
        assert!(m.is_match("http://localhost:3000/cart"));
        assert!(m.is_match("https://localhost:3000/a/b/c?x=1#top"));
        assert!(m.is_match("http://localhost:3000/"), "the root of the site");
        assert!(m.is_match("http://localhost:3000"));
        assert!(!m.is_match("http://localhost:3001/cart"));
        assert!(!m.is_match("http://example.com/localhost:3000/cart"));
        // Written with a scheme, it is the same pattern.
        assert!(UrlMatcher::new("http://localhost:3000/*").unwrap().is_match("https://localhost:3000/cart"));
    }

    #[test]
    fn a_pattern_may_name_a_host_only_a_path_or_a_set() {
        assert!(url_matches("*.example.com/*", "https://app.example.com/home"));
        assert!(!url_matches("*.example.com/*", "https://example.org/home"));
        assert!(url_matches("localhost:3000/cart", "http://localhost:3000/cart?x=1"));
        assert!(!url_matches("localhost:3000/cart", "http://localhost:3000/cart/2"));
        assert!(url_matches("localhost:300[01]/*", "http://localhost:3001/x"));
        assert!(url_matches("localhost:300?/*", "http://localhost:3002/x"));
        // Case is ignored.
        assert!(url_matches("LOCALHOST:3000/*", "http://localhost:3000/Cart"));
        // The query is not matched: only host/path.
        assert!(!url_matches("*x=1*", "http://localhost:3000/cart?x=1"));
    }

    #[test]
    fn a_pattern_that_is_empty_or_does_not_compile_matches_nothing() {
        assert!(UrlMatcher::new("").is_err());
        assert!(UrlMatcher::new("  ").is_err());
        assert!(UrlMatcher::new("http://").is_err());
        assert!(UrlMatcher::new("localhost:[3000/*").is_err());
        assert!(!url_matches("localhost:[3000/*", "http://localhost:3000/x"));
        assert!(!url_matches("", "http://localhost:3000/x"));
    }

    fn tabs() -> Vec<(&'static str, &'static str)> {
        vec![
            ("t1", "http://localhost:3000/cart"),
            ("t2", "http://localhost:3000/cart#reviews"),
            ("t3", "http://localhost:3000/checkout"),
            ("t4", "http://localhost:3000/cart"),
        ]
    }

    #[test]
    fn pick_tab_takes_the_first_tab_at_the_url() {
        assert_eq!(pick_tab("http://localhost:3000/checkout", tabs(), |_| false), Some("t3"));
        assert_eq!(pick_tab("http://localhost:3000/cart", tabs(), |_| false), Some("t1"));
    }

    #[test]
    fn pick_tab_skips_a_tab_another_source_has() {
        let taken: HashSet<&str> = ["t1"].into();
        assert_eq!(pick_tab("http://localhost:3000/cart", tabs(), |id| taken.contains(id)), Some("t2"));
        let taken: HashSet<&str> = ["t1", "t2", "t4"].into();
        assert_eq!(pick_tab("http://localhost:3000/cart", tabs(), |id| taken.contains(id)), None);
    }

    #[test]
    fn pick_tab_ignores_the_fragment_and_says_none_when_no_tab_is_there() {
        assert_eq!(pick_tab("http://localhost:3000/checkout#pay", tabs(), |_| false), Some("t3"));
        assert_eq!(pick_tab("http://localhost:3000/gone", tabs(), |_| false), None);
        assert_eq!(pick_tab("http://localhost:3000/cart", std::iter::empty(), |_| false), None);
        // A different query is another page: the source waits.
        assert_eq!(pick_tab("http://localhost:3000/cart?x=1", tabs(), |_| false), None);
    }
}
