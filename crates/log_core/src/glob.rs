//! The one glob matcher: Log Format globs, the Remote browse filter, glob
//! plans and the glob watcher of Remote Files, `Include` and `Host` patterns
//! of `~/.ssh/config`, the Open picker. Built on `globset`, which compiles a
//! pattern to an automaton: no pattern backtracks, however many `*` it has.
//!
//! A pattern has `*` (any run), `?` (one character) and `[abc]`, `[a-z]`,
//! `[!a-z]` (one character of, or not of, a set). Nothing else is special:
//! `{a,b}` and `\` are plain text, and `*` never crosses a `/`. A pattern
//! that does not compile (an unclosed `[`) has its `[` and `]` taken as
//! plain text.

use globset::{GlobBuilder, GlobMatcher};

/// Whether the text has glob characters (`*`, `?` or `[`).
pub fn is_glob(text: &str) -> bool {
    text.contains(['*', '?', '['])
}

/// A compiled pattern; build it once to match many names.
#[derive(Debug, Clone)]
pub struct Glob {
    matcher: GlobMatcher,
    /// Case is ignored: the pattern was lowercased, names are too (globset's
    /// own case folding is ASCII only).
    lower: bool,
}

impl Glob {
    /// The pattern, matched with case.
    pub fn new(pattern: &str) -> Self {
        Self::build(pattern, false, false)
    }

    /// The pattern, case ignored (Unicode lowercase of both sides).
    pub fn ignore_case(pattern: &str) -> Self {
        Self::build(&pattern.to_lowercase(), true, false)
    }

    /// An ssh `Host` pattern: only `*` and `?` are special (no `[..]`), as
    /// in ssh. Case is matched as given; the caller lowercases both sides.
    pub(crate) fn ssh_host(pattern: &str) -> Self {
        Self::build(pattern, false, true)
    }

    fn build(pattern: &str, case_insensitive: bool, no_classes: bool) -> Self {
        let compile = |escape_classes: bool| {
            GlobBuilder::new(&escape(pattern, escape_classes))
                .literal_separator(true)
                .backslash_escape(false)
                .case_insensitive(case_insensitive)
                .build()
                .map(|g| g.compile_matcher())
        };
        let matcher = compile(no_classes)
            .or_else(|_| compile(true))
            .expect("a glob of only `*`, `?` and escaped characters compiles");
        Glob { matcher, lower: case_insensitive }
    }

    pub fn is_match(&self, name: &str) -> bool {
        if self.lower && !name.is_ascii() {
            return self.matcher.is_match(name.to_lowercase());
        }
        self.matcher.is_match(name)
    }
}

/// Whether `name` matches `pattern` (with case).
pub(crate) fn matches(pattern: &str, name: &str) -> bool {
    Glob::new(pattern).is_match(name)
}

/// The pattern in globset's syntax with our meaning: `{`, `}` outside a
/// class (and `[`, `]` when `plain_brackets` is set) become one-character
/// classes, so they match themselves; runs of `*` become one `*` (globset
/// gives `**` its own, path-wide meaning).
fn escape(pattern: &str, plain_brackets: bool) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '*' if i > 0 && chars[i - 1] == '*' => {}
            '{' => out.push_str("[{]"),
            '}' => out.push_str("[}]"),
            '[' if plain_brackets => out.push_str("[[]"),
            ']' if plain_brackets => out.push_str("[]]"),
            '[' => {
                // Copy a class as is (a `]` first in it is a member); an
                // unclosed one fails to compile and is retried as plain text.
                let mut j = i + 1;
                if matches!(chars.get(j), Some('!' | '^')) {
                    j += 1;
                }
                if chars.get(j) == Some(&']') {
                    j += 1;
                }
                let end = chars[j.min(chars.len())..].iter().position(|&c| c == ']').map(|k| j + k);
                let end = end.unwrap_or(chars.len() - 1);
                out.extend(&chars[i..=end]);
                i = end;
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn stars_questions_and_classes() {
        assert!(matches("*.log", "app.log"));
        assert!(!matches("*.log", "app.txt"));
        assert!(matches("app?.log", "app1.log"));
        assert!(!matches("app?.log", "app.log"));
        assert!(matches("app[0-9].log", "app7.log"));
        assert!(!matches("app[!0-9].log", "app7.log"));
        assert!(matches("app[!0-9].log", "appx.log"));
        assert!(matches("app[^0-9].log", "appx.log"));
        assert!(matches("a**b", "axyb"));
        assert!(matches("", ""));
        assert!(!matches("", "a"));
    }

    #[test]
    fn braces_backslash_and_unclosed_brackets_are_plain_text() {
        assert!(matches("{a,b}.log", "{a,b}.log"));
        assert!(!matches("{a,b}.log", "a.log"));
        assert!(matches("a\\b*", "a\\bc"));
        assert!(matches("app[.log", "app[.log"));
        assert!(matches("*[", "x["));
        assert!(matches("[{}]x", "{x"));
        assert!(matches("[]a]", "]"));
    }

    #[test]
    fn star_does_not_cross_a_slash() {
        assert!(!matches("*.log", "dir/app.log"));
    }

    #[test]
    fn case() {
        assert!(!matches("*.LOG", "app.log"));
        assert!(Glob::ignore_case("*.LOG").is_match("app.log"));
        assert!(Glob::ignore_case("ÄPP*").is_match("äpp.log"));
    }

    #[test]
    fn ssh_host_has_no_classes() {
        assert!(Glob::ssh_host("web-?.example.*").is_match("web-1.example.com"));
        assert!(Glob::ssh_host("web[1]").is_match("web[1]"));
        assert!(!Glob::ssh_host("web[1]").is_match("web1"));
    }

    #[test]
    fn pathological_pattern_is_fast() {
        let name = "a".repeat(60);
        let start = Instant::now();
        assert!(!matches("*a*a*a*a*a*a*a*a*b", &name));
        assert!(Glob::ignore_case("*a*a*a*a*a*a*a*a*").is_match(&name));
        assert!(start.elapsed() < Duration::from_secs(1), "took {:?}", start.elapsed());
    }
}
