//! Search Expression: text-only search over a whole raw line.
//!
//! Grammar:
//! ```text
//! expr   := and ( "||" and )*
//! and    := atom ( "&&" atom )*
//! atom   := phrase | "(" expr ")"
//! phrase := word+            (words typed next to each other)
//! ```
//! A word is a run of characters without whitespace or `& | ( ) "`. Text in
//! double quotes is split on whitespace into words and may contain any of the
//! special characters. `and` / `or` are ordinary words.

use crate::unicode_text::Needle;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchError {
    UnexpectedToken { expected: String, found: String, span: Range<usize> },
    UnclosedParen { span: Range<usize> },
    UnclosedQuote { span: Range<usize> },
    MissingOperand { span: Range<usize> },
    EmptyPhrase { span: Range<usize> },
}

impl SearchError {
    pub fn message(&self) -> String {
        match self {
            SearchError::UnexpectedToken { expected, found, .. } => {
                format!("expected {}, found '{}'", expected, found)
            }
            SearchError::UnclosedParen { .. } => "unclosed parenthesis".to_string(),
            SearchError::UnclosedQuote { .. } => "unclosed quote".to_string(),
            SearchError::MissingOperand { .. } => "missing term".to_string(),
            SearchError::EmptyPhrase { .. } => "empty quotes".to_string(),
        }
    }

    pub fn span(&self) -> Range<usize> {
        match self {
            SearchError::UnexpectedToken { span, .. }
            | SearchError::UnclosedParen { span }
            | SearchError::UnclosedQuote { span }
            | SearchError::MissingOperand { span }
            | SearchError::EmptyPhrase { span } => span.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchExpr {
    Phrase(Vec<String>),
    And(Vec<SearchExpr>),
    Or(Vec<SearchExpr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Word(String),
    And,
    Or,
    LParen,
    RParen,
}

#[derive(Debug, Clone)]
struct Token {
    tok: Tok,
    span: Range<usize>,
}

fn is_special(c: char) -> bool {
    matches!(c, '&' | '|' | '(' | ')' | '"')
}

fn tokenize(input: &str) -> Result<Vec<Token>, SearchError> {
    let mut tokens = Vec::new();
    let mut chars = input.char_indices().peekable();
    while let Some(&(i, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '(' || c == ')' {
            chars.next();
            let tok = if c == '(' { Tok::LParen } else { Tok::RParen };
            tokens.push(Token { tok, span: i..i + 1 });
        } else if c == '&' || c == '|' {
            chars.next();
            if chars.peek().map(|&(_, n)| n) == Some(c) {
                chars.next();
                let tok = if c == '&' { Tok::And } else { Tok::Or };
                tokens.push(Token { tok, span: i..i + 2 });
            } else {
                return Err(SearchError::UnexpectedToken {
                    expected: if c == '&' { "&&" } else { "||" }.to_string(),
                    found: c.to_string(),
                    span: i..i + 1,
                });
            }
        } else if c == '"' {
            chars.next();
            let start = i;
            let body_start = i + 1;
            let mut closed = None;
            for (j, n) in chars.by_ref() {
                if n == '"' {
                    closed = Some(j);
                    break;
                }
            }
            let Some(close) = closed else {
                return Err(SearchError::UnclosedQuote { span: start..input.len() });
            };
            let words: Vec<&str> = input[body_start..close].split_whitespace().collect();
            if words.is_empty() {
                return Err(SearchError::EmptyPhrase { span: start..close + 1 });
            }
            for w in words {
                tokens.push(Token { tok: Tok::Word(w.to_string()), span: start..close + 1 });
            }
        } else {
            let start = i;
            let mut end = i;
            while let Some(&(j, n)) = chars.peek() {
                if n.is_whitespace() || is_special(n) {
                    break;
                }
                end = j + n.len_utf8();
                chars.next();
            }
            tokens.push(Token { tok: Tok::Word(input[start..end].to_string()), span: start..end });
        }
    }
    Ok(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    len: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn end_span(&self) -> Range<usize> {
        self.len..self.len
    }

    fn describe(tok: &Tok) -> String {
        match tok {
            Tok::Word(w) => w.clone(),
            Tok::And => "&&".to_string(),
            Tok::Or => "||".to_string(),
            Tok::LParen => "(".to_string(),
            Tok::RParen => ")".to_string(),
        }
    }

    fn parse_or(&mut self) -> Result<SearchExpr, SearchError> {
        let mut parts = vec![self.parse_and()?];
        while matches!(self.peek().map(|t| &t.tok), Some(Tok::Or)) {
            self.pos += 1;
            parts.push(self.parse_and()?);
        }
        Ok(if parts.len() == 1 { parts.remove(0) } else { SearchExpr::Or(parts) })
    }

    fn parse_and(&mut self) -> Result<SearchExpr, SearchError> {
        let mut parts = vec![self.parse_atom()?];
        loop {
            match self.peek().map(|t| &t.tok) {
                Some(Tok::And) => {
                    self.pos += 1;
                    parts.push(self.parse_atom()?);
                }
                Some(Tok::Or) | Some(Tok::RParen) | None => break,
                Some(_) => {
                    let t = self.peek().unwrap();
                    return Err(SearchError::UnexpectedToken {
                        expected: "&& or ||".to_string(),
                        found: Self::describe(&t.tok),
                        span: t.span.clone(),
                    });
                }
            }
        }
        Ok(if parts.len() == 1 { parts.remove(0) } else { SearchExpr::And(parts) })
    }

    fn parse_atom(&mut self) -> Result<SearchExpr, SearchError> {
        let Some(t) = self.peek() else {
            return Err(SearchError::MissingOperand { span: self.end_span() });
        };
        match &t.tok {
            Tok::LParen => {
                let open = t.span.clone();
                self.pos += 1;
                let inner = self.parse_or()?;
                match self.peek().map(|t| &t.tok) {
                    Some(Tok::RParen) => {
                        self.pos += 1;
                        Ok(inner)
                    }
                    Some(_) => {
                        let t = self.peek().unwrap();
                        Err(SearchError::UnexpectedToken {
                            expected: ")".to_string(),
                            found: Self::describe(&t.tok),
                            span: t.span.clone(),
                        })
                    }
                    None => Err(SearchError::UnclosedParen { span: open }),
                }
            }
            Tok::Word(_) => {
                let mut words = Vec::new();
                while let Some(Token { tok: Tok::Word(w), .. }) = self.peek() {
                    words.push(w.clone());
                    self.pos += 1;
                }
                Ok(SearchExpr::Phrase(words))
            }
            _ => Err(SearchError::MissingOperand { span: t.span.clone() }),
        }
    }
}

/// The Phrases of `input` with the byte range each occupies in it, in order
/// of appearance, each tagged with its case-folded key. Words next to each
/// other form one Phrase, as in `parse`. Empty when `input` does not tokenize.
pub fn phrase_spans(input: &str) -> Vec<(Range<usize>, String)> {
    let Ok(tokens) = tokenize(input) else {
        return Vec::new();
    };
    let mut spans = Vec::new();
    let mut run: Vec<&Token> = Vec::new();
    let mut flush = |run: &mut Vec<&Token>| {
        if let (Some(first), Some(last)) = (run.first(), run.last()) {
            let words: Vec<&str> = run
                .iter()
                .filter_map(|t| match &t.tok {
                    Tok::Word(w) => Some(w.as_str()),
                    _ => None,
                })
                .collect();
            spans.push((first.span.start..last.span.end, crate::unicode_text::fold(&words.join(" "))));
        }
        run.clear();
    };
    for t in &tokens {
        if matches!(t.tok, Tok::Word(_)) {
            run.push(t);
        } else {
            flush(&mut run);
        }
    }
    flush(&mut run);
    spans
}

/// Parse a Search Expression. Empty or whitespace-only input is `Ok(None)`.
pub fn parse(input: &str) -> Result<Option<SearchExpr>, SearchError> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return Ok(None);
    }
    let mut parser = Parser { tokens: &tokens, pos: 0, len: input.len() };
    let expr = parser.parse_or()?;
    if let Some(t) = parser.peek() {
        return Err(match t.tok {
            Tok::RParen => SearchError::UnexpectedToken {
                expected: "end of input".to_string(),
                found: ")".to_string(),
                span: t.span.clone(),
            },
            _ => SearchError::UnexpectedToken {
                expected: "end of input".to_string(),
                found: Parser::describe(&t.tok),
                span: t.span.clone(),
            },
        });
    }
    Ok(Some(expr))
}

#[derive(Debug, Clone)]
enum Node {
    /// A Phrase and its index among the distinct Phrases of the expression.
    Phrase(usize, Vec<Needle>),
    And(Vec<Node>),
    Or(Vec<Node>),
}

/// A Search Expression compiled once and run on many lines.
#[derive(Debug, Clone)]
pub struct Matcher {
    root: Node,
    /// The distinct Phrases, case-folded, in order of first appearance. Each
    /// is painted in a color of its own, generated from this key.
    keys: Vec<String>,
}

/// A byte range of a line that holds an occurrence of Phrase `phrase` (an
/// index into `Matcher::phrase_keys`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhraseRange {
    pub start: usize,
    pub end: usize,
    pub phrase: usize,
}

impl Matcher {
    pub fn compile(expr: &SearchExpr) -> Self {
        fn build(expr: &SearchExpr, keys: &mut Vec<String>) -> Node {
            match expr {
                SearchExpr::Phrase(words) => {
                    let key = crate::unicode_text::fold(&words.join(" "));
                    let id = keys.iter().position(|k| *k == key).unwrap_or_else(|| {
                        keys.push(key);
                        keys.len() - 1
                    });
                    Node::Phrase(id, words.iter().map(|w| Needle::new(w)).collect())
                }
                SearchExpr::And(parts) => Node::And(parts.iter().map(|p| build(p, keys)).collect()),
                SearchExpr::Or(parts) => Node::Or(parts.iter().map(|p| build(p, keys)).collect()),
            }
        }
        let mut keys = Vec::new();
        let root = build(expr, &mut keys);
        Self { root, keys }
    }

    /// The distinct Phrases, case-folded, in order of first appearance.
    /// `||`, `&&` and parentheses do not matter: `a && b || c` has three. A
    /// Phrase's color is generated from its key.
    pub fn phrase_keys(&self) -> Vec<&str> {
        self.keys.iter().map(String::as_str).collect()
    }

    /// Whether `line` satisfies the expression.
    pub fn is_match(&self, line: &str) -> bool {
        eval(&self.root, line)
    }

    /// Byte ranges of every Phrase occurrence in `line`, each tagged with its
    /// Phrase: sorted and not overlapping. Where occurrences of different
    /// Phrases overlap the longer Phrase owns the shared bytes (a tie goes to
    /// the earlier Phrase). The union of the ranges is `find_ranges`.
    pub fn find_phrase_ranges(&self, line: &str) -> Vec<PhraseRange> {
        let mut out = Vec::new();
        self.find_phrase_ranges_into(line, &mut out);
        out
    }

    /// `find_phrase_ranges`, appended to `out`: a caller that keeps `out`
    /// (and clears it between lines) allocates nothing once it has grown.
    pub fn find_phrase_ranges_into(&self, line: &str, out: &mut Vec<PhraseRange>) {
        let base = out.len();
        // The raw occurrences go to the end of `out` first.
        collect(&self.root, line, out);
        let raw = out.len() - base;
        if raw == 0 {
            return;
        }
        // One Phrase only (the common case): its occurrences come from one
        // left-to-right scan each, so sorting and merging the touching ones
        // resolves them, with no ownership to work out.
        let first = out[base].phrase;
        if out[base..].iter().all(|r| r.phrase == first) {
            let occ = &mut out[base..];
            occ.sort_unstable_by_key(|r| (r.start, r.end));
            let mut w = base;
            for i in base + 1..out.len() {
                let r = out[i];
                if r.start <= out[w].end {
                    out[w].end = out[w].end.max(r.end);
                } else {
                    w += 1;
                    out[w] = r;
                }
            }
            out.truncate(w + 1);
            return;
        }
        // Several Phrases: cut the line at every start and end and give each
        // piece to the longest occurrence over it (a tie to the earlier
        // Phrase). The pieces are appended after the raw occurrences, which
        // are dropped at the end; the cut points are found by walking the
        // occurrences again rather than collected, so nothing is allocated
        // beyond `out` itself.
        let resolved = base + raw;
        let next_point = |out: &[PhraseRange], after: usize| {
            out[base..resolved]
                .iter()
                .flat_map(|r| [r.start, r.end])
                .filter(|&p| p > after)
                .min()
        };
        let mut start = out[base..resolved].iter().map(|r| r.start).min().unwrap_or(0);
        while let Some(end) = next_point(out, start) {
            let owner = out[base..resolved]
                .iter()
                .filter(|r| r.start <= start && end <= r.end)
                .min_by_key(|r| (std::cmp::Reverse(r.end - r.start), r.phrase))
                .map(|r| r.phrase);
            if let Some(phrase) = owner {
                let grown = out.len() > resolved;
                match out.last_mut() {
                    Some(last) if grown && last.phrase == phrase && last.end == start => last.end = end,
                    _ => out.push(PhraseRange { start, end, phrase }),
                }
            }
            start = end;
        }
        out.drain(base..base + raw);
    }
}

fn eval(node: &Node, line: &str) -> bool {
    match node {
        Node::Phrase(_, words) => first_phrase_occurrence(words, line, 0).is_some(),
        Node::And(parts) => parts.iter().all(|p| eval(p, line)),
        Node::Or(parts) => parts.iter().any(|p| eval(p, line)),
    }
}

/// Every Phrase occurrence of `node` in `line`, appended to `out` unresolved
/// (occurrences of different Phrases may overlap).
fn collect(node: &Node, line: &str, out: &mut Vec<PhraseRange>) {
    match node {
        Node::Phrase(id, words) => {
            let mut from = 0;
            while let Some((start, end)) = first_phrase_occurrence(words, line, from) {
                out.push(PhraseRange { start, end, phrase: *id });
                from = end;
            }
        }
        Node::And(parts) | Node::Or(parts) => {
            for p in parts {
                collect(p, line, out);
            }
        }
    }
}

/// The first occurrence of a phrase at or after byte `from`: words in order,
/// with any run of whitespace between two words. Allocates nothing.
fn first_phrase_occurrence(words: &[Needle], line: &str, mut from: usize) -> Option<(usize, usize)> {
    let head = words.first()?;
    while let Some((start, head_end)) = head.find_from(line, from) {
        match match_rest(&words[1..], line, head_end) {
            Some(end) => return Some((start, end)),
            // Retry one character after this start so overlapping heads count.
            None => from = start + line[start..].chars().next().map_or(1, char::len_utf8),
        }
    }
    None
}

fn match_rest(rest: &[Needle], line: &str, mut pos: usize) -> Option<usize> {
    for word in rest {
        let mut after = pos;
        for c in line[pos..].chars() {
            if c.is_whitespace() {
                after += c.len_utf8();
            } else {
                break;
            }
        }
        if after == pos {
            return None;
        }
        pos = word.match_at(line, after)?;
    }
    Some(pos)
}

#[cfg(test)]
mod phrase_spans_tests {
    use super::phrase_spans;

    #[test]
    fn spans_follow_the_typed_text() {
        let spans = phrase_spans("backend && Blue || \"a b\"");
        let got: Vec<_> = spans.iter().map(|(r, k)| (r.clone(), k.as_str())).collect();
        assert_eq!(got, vec![(0..7, "backend"), (11..15, "blue"), (19..24, "a b")]);
    }
}

#[cfg(test)]
mod matcher_tests {
    use super::{Matcher, PhraseRange, collect, parse};

    fn m(q: &str) -> Matcher {
        Matcher::compile(&parse(q).unwrap().unwrap())
    }

    /// `find_phrase_ranges` as it was: every cut point collected, each piece
    /// given to the longest occurrence over it.
    fn reference_ranges(matcher: &Matcher, line: &str) -> Vec<PhraseRange> {
        let mut occ = Vec::new();
        collect(&matcher.root, line, &mut occ);
        let mut points: Vec<usize> = occ.iter().flat_map(|r| [r.start, r.end]).collect();
        points.sort_unstable();
        points.dedup();
        let mut out: Vec<PhraseRange> = Vec::new();
        for w in points.windows(2) {
            let (start, end) = (w[0], w[1]);
            let owner = occ
                .iter()
                .filter(|r| r.start <= start && end <= r.end)
                .min_by_key(|r| (std::cmp::Reverse(r.end - r.start), r.phrase))
                .map(|r| r.phrase);
            let Some(phrase) = owner else { continue };
            match out.last_mut() {
                Some(last) if last.phrase == phrase && last.end == start => last.end = end,
                _ => out.push(PhraseRange { start, end, phrase }),
            }
        }
        out
    }

    #[test]
    fn boolean_matching_is_case_insensitive_and_unicode_aware() {
        assert!(m("payment && (timeout || refused)").is_match("PAYMENT Refused"));
        assert!(!m("payment && (timeout || refused)").is_match("payment ok"));
        assert!(m("user=u42 || ERROR worker-7").is_match("x ERROR   worker-7 y"));
        assert!(!m("ERROR worker-7").is_match("ERRORworker-7"));
        assert!(m("café").is_match("CAFE\u{301}"));
        assert!(!m("cafe").is_match("cafe\u{301}"));
        assert!(m("ok").is_match("O\u{212A}"));
    }

    #[test]
    fn multi_phrase_ranges_match_the_reference() {
        let queries = [
            "error",
            "error || err",
            "\"a b\" || b c",
            "aa || a",
            "user=u42 || ERROR worker-7",
            "café || fé",
            "x && x",
            "ok || \u{212A}",
        ];
        let lines = [
            "ERROR worker-7 err error user=u42 ERRORerror",
            "a b c a  b  c b c",
            "aaaaa a",
            "CAFE\u{301} café cafe\u{301}\u{316} fé",
            "xx x",
            "o\u{212A} OK k",
            "",
        ];
        let mut buf = vec![PhraseRange { start: 99, end: 100, phrase: 9 }];
        for q in queries {
            let matcher = m(q);
            for l in lines {
                let want = reference_ranges(&matcher, l);
                assert_eq!(matcher.find_phrase_ranges(l), want, "{q:?} on {l:?}");
                buf.truncate(1);
                matcher.find_phrase_ranges_into(l, &mut buf);
                assert_eq!(buf[0], PhraseRange { start: 99, end: 100, phrase: 9 }, "kept what was there");
                assert_eq!(&buf[1..], &want[..], "{q:?} on {l:?}, into a buffer");
            }
        }
    }

    #[test]
    fn longer_phrase_owns_shared_bytes() {
        let r = m("a || \"a b\"").find_phrase_ranges("a b");
        assert_eq!(r, vec![PhraseRange { start: 0, end: 3, phrase: 1 }]);
    }
}

#[cfg(test)]
mod bench {
    //! Not a gate: prints what Search costs over a generated 1M-line file.
    //! `cargo test --release -p log_core --lib search_expr::bench -- --ignored --nocapture`
    use super::{Matcher, parse};
    use std::time::{Duration, Instant};

    const ROWS: usize = 1_000_000;

    /// A log file of `ROWS` lines, mostly ASCII, one line in 50 with
    /// non-ASCII text, written to disk and read back.
    fn generated_file() -> String {
        let levels = ["INFO", "DEBUG", "WARN", "ERROR"];
        let mut text = String::new();
        for i in 0..ROWS {
            use std::fmt::Write;
            let extra = if i % 50 == 0 { " client=Café Größe naïve" } else { "" };
            writeln!(
                text,
                "2024-05-01 10:22:{:02}.{:03} {} [worker-{}] com.acme.payment.Gateway: charged user=u{} order={} took={}ms{}",
                i % 60,
                i % 1000,
                levels[i % 4],
                i % 16,
                i % 997,
                i,
                i % 113,
                extra
            )
            .unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.log");
        std::fs::write(&path, &text).unwrap();
        std::fs::read_to_string(&path).unwrap()
    }

    fn best<T>(runs: usize, mut f: impl FnMut() -> T) -> (Duration, T) {
        let mut out = None;
        let mut best = Duration::MAX;
        for _ in 0..runs {
            let t = Instant::now();
            let r = f();
            best = best.min(t.elapsed());
            out = Some(r);
        }
        (best, out.unwrap())
    }

    #[test]
    #[ignore]
    fn search_1m_lines_probe() {
        let content = generated_file();
        let lines: Vec<&str> = content.lines().collect();
        let mb = content.len() as f64 / (1 << 20) as f64;
        for q in [
            "error",
            "kubernetes",
            "Gateway: charged",
            "user=u42 || ERROR worker-7",
            "payment && (timeout || refused)",
            "café",
        ] {
            let m = Matcher::compile(&parse(q).unwrap().unwrap());
            let (t, n) = best(5, || lines.iter().filter(|l| m.is_match(l)).count());
            let (tp, np) = best(5, || crate::par::filter_range(0..lines.len(), |r| m.is_match(lines[r])).len());
            assert_eq!(n, np);
            println!(
                "{q:<34} 1 thread {t:>10.2?} ({:>7.0} MB/s)   par {tp:>9.2?}   [{n} rows]",
                mb / t.as_secs_f64()
            );
        }
        let m = Matcher::compile(&parse("user=u42 || ERROR worker-7").unwrap().unwrap());
        let (t, n) = best(5, || lines.iter().map(|l| m.find_phrase_ranges(l).len()).sum::<usize>());
        println!("find_phrase_ranges (2 phrases)     1 thread {t:>10.2?}   [{n} ranges]");
    }
}
