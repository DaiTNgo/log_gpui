//! What the logcat Reader Plugin does, with no WIT types: shared by the WASM
//! plugin and the native baseline of the spike, so both run the same code.
//!
//! Lines are logcat `threadtime`:
//! `12-18 10:00:01.123  1234  1250 I OTel    : span <span id> [i/n] <piece>`
//! `12-18 10:00:01.130  1234  1250 W OTel    : log <span id> <trace id> <text>`
//! A span's JSON is cut into Chunks that always come one right after another.

use serde::Deserialize;
use std::collections::HashMap;

pub const PART_WHOLE: u8 = 0;

#[derive(Debug, Clone, PartialEq)]
pub struct LightSpan {
    pub first: u64,
    pub count: u32,
    pub part: u8,
    pub trace: (u64, u64),
    pub span: u64,
    pub parent: Option<u64>,
    pub name: u32,
    pub service: u32,
    /// 0 unspecified, 1 internal, 2 server, 3 client, 4 producer, 5 consumer.
    pub kind: u8,
    /// 0 unset, 1 ok, 2 error.
    pub status: u8,
    pub start_ns: Option<u64>,
    pub end_ns: Option<u64>,
    /// Only when read again whole.
    pub attrs: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LightLog {
    pub first: u64,
    pub count: u32,
    pub time_ns: u64,
    pub severity: u8,
    pub trace: Option<(u64, u64)>,
    pub span: Option<u64>,
    pub service: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diag {
    pub field: u32,
    pub reason: u32,
    pub error: bool,
    pub line: u64,
}

#[derive(Default)]
pub struct Out {
    pub spans: Vec<LightSpan>,
    pub logs: Vec<LightLog>,
    pub strings: Vec<String>,
    index: HashMap<String, u32>,
    pub diags: Vec<Diag>,
    pub held_from: Option<u64>,
}

impl Out {
    fn intern(&mut self, s: &str) -> u32 {
        if let Some(&n) = self.index.get(s) {
            return n;
        }
        let n = self.strings.len() as u32;
        self.strings.push(s.to_string());
        self.index.insert(s.to_string(), n);
        n
    }

    fn diag(&mut self, field: &str, reason: &str, line: u64) {
        let (field, reason) = (self.intern(field), self.intern(reason));
        self.diags.push(Diag { field, reason, error: true, line });
    }
}

struct Pending {
    span: u64,
    n: u32,
    next: u32,
    first: u64,
    last_line: u64,
}

pub struct Reader {
    tag: String,
    service: String,
    /// Read attributes too (reading a record again).
    full: bool,
    pending: Option<Pending>,
    buf: String,
}

#[derive(Deserialize)]
struct SpanJson<'a> {
    #[serde(borrow)]
    trace: &'a str,
    #[serde(default, borrow)]
    parent: Option<&'a str>,
    #[serde(borrow)]
    name: std::borrow::Cow<'a, str>,
    #[serde(default, borrow)]
    service: Option<&'a str>,
    #[serde(default, borrow)]
    kind: Option<&'a str>,
    #[serde(default, borrow)]
    status: Option<&'a str>,
    start: u64,
    #[serde(borrow)]
    dur: &'a str,
    #[serde(default)]
    attrs: serde::de::IgnoredAny,
}

impl Reader {
    pub fn new(settings: &str, full: bool) -> Self {
        // settings: `tag=<Tag>` (the spike does not need JSON settings)
        let tag = settings.strip_prefix("tag=").unwrap_or("OTel").to_string();
        Reader { service: "android".into(), tag, full, pending: None, buf: String::new() }
    }

    pub fn feed_bytes(&mut self, first_line: u64, bytes: &[u8], lens: &[u32], last: bool) -> Out {
        let mut out = Out::default();
        let mut at = 0usize;
        for (i, &len) in lens.iter().enumerate() {
            let Some(raw) = bytes.get(at..at + len as usize) else { break };
            at += len as usize;
            let text = trim_eol(raw);
            if let Ok(s) = std::str::from_utf8(text) {
                self.line(first_line + i as u64, s, &mut out);
            }
        }
        self.finish(last, &mut out);
        out
    }

    pub fn feed_lines<'a>(&mut self, lines: impl Iterator<Item = (u64, &'a str)>, last: bool) -> Out {
        let mut out = Out::default();
        for (n, s) in lines {
            self.line(n, s, &mut out);
        }
        self.finish(last, &mut out);
        out
    }

    fn finish(&mut self, last: bool, out: &mut Out) {
        if let Some(p) = &self.pending {
            if last {
                let first = p.first;
                self.pending = None;
                out.diag("chunk", "file ended before last chunk", first);
            } else {
                out.held_from = Some(p.first);
            }
        }
    }

    fn line(&mut self, n: u64, s: &str, out: &mut Out) {
        let Some(h) = header(s) else { return };
        if h.tag != self.tag {
            return;
        }
        if let Some(rest) = h.msg.strip_prefix("span ") {
            self.span_chunk(n, rest, out);
        } else if let Some(rest) = h.msg.strip_prefix("log ") {
            let mut it = rest.splitn(3, ' ');
            let span = it.next().and_then(hex64);
            let trace = it.next().and_then(hex128);
            let service = out.intern(&self.service);
            out.logs.push(LightLog { first: n, count: 1, time_ns: h.time_ns, severity: severity(h.level), trace, span, service });
        }
    }

    fn span_chunk(&mut self, n: u64, rest: &str, out: &mut Out) {
        // `<span id> [i/n] <piece>`
        let Some((sid, rest)) = rest.split_once(' ') else { return out.diag("span id", "missing", n) };
        let Some(span) = hex64(sid) else { return out.diag("span id", "not hex", n) };
        let Some((mark, piece)) = rest.split_once(' ') else { return out.diag("chunk", "no [i/n]", n) };
        let Some((i, total)) = mark.strip_prefix('[').and_then(|m| m.strip_suffix(']')).and_then(|m| m.split_once('/')) else {
            return out.diag("chunk", "no [i/n]", n);
        };
        let (Ok(i), Ok(total)) = (i.parse::<u32>(), total.parse::<u32>()) else { return out.diag("chunk", "no [i/n]", n) };
        if i == 1 {
            if let Some(p) = self.pending.take() {
                out.diag("chunk", "missing", p.first);
            }
            self.buf.clear();
            self.pending = Some(Pending { span, n: total, next: 1, first: n, last_line: n });
        }
        let ok = match &self.pending {
            Some(p) => p.span == span && p.next == i && (i == 1 || p.last_line + 1 == n),
            None => false,
        };
        if !ok {
            if let Some(p) = self.pending.take() {
                out.diag("chunk", "out of order", p.first);
            } else {
                out.diag("chunk", "out of order", n);
            }
            return;
        }
        self.buf.push_str(piece);
        let p = self.pending.as_mut().expect("pending");
        p.next += 1;
        p.last_line = n;
        if i == p.n {
            let p = self.pending.take().expect("pending");
            self.complete(p, out);
        }
    }

    fn complete(&mut self, p: Pending, out: &mut Out) {
        let count = (p.last_line - p.first + 1) as u32;
        let j: SpanJson = match serde_json::from_str(&self.buf) {
            Ok(j) => j,
            Err(_) => return out.diag("payload", "not JSON", p.first),
        };
        let Some(trace) = hex128(j.trace) else { return out.diag("trace id", "not hex", p.first) };
        let start = j.start * 1_000_000;
        let Some(dur) = duration_ns(j.dur) else { return out.diag("duration", "not a duration", p.first) };
        let name = out.intern(&j.name);
        let service = out.intern(j.service.unwrap_or(&self.service));
        let attrs = if self.full { attrs_of(&self.buf) } else { Vec::new() };
        out.spans.push(LightSpan {
            first: p.first,
            count,
            part: PART_WHOLE,
            trace,
            span: p.span,
            parent: j.parent.and_then(hex64),
            name,
            service,
            kind: match j.kind {
                Some("server") => 2,
                Some("client") => 3,
                _ => 1,
            },
            status: match j.status {
                Some("error") => 2,
                Some("ok") => 1,
                _ => 0,
            },
            start_ns: Some(start),
            end_ns: Some(start + dur),
            attrs,
        });
    }
}

fn attrs_of(json: &str) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let Some(m) = v.get("attrs").and_then(|a| a.as_object()) else { return Vec::new() };
    m.iter().map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_string))).collect()
}

struct Header<'a> {
    time_ns: u64,
    level: u8,
    tag: &'a str,
    msg: &'a str,
}

/// `MM-DD HH:MM:SS.mmm  pid  tid L tag : msg`
fn header(s: &str) -> Option<Header<'_>> {
    let b = s.as_bytes();
    if b.len() < 33 || b[2] != b'-' || b[5] != b' ' || b[8] != b':' || b[14] != b'.' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<u64>().ok();
    let (mo, d, h, mi, se, ms) = (num(0..2)?, num(3..5)?, num(6..8)?, num(9..11)?, num(12..14)?, num(15..18)?);
    const DAYS: [u64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let day = DAYS.get(mo.checked_sub(1)? as usize)? + d - 1;
    // 2026-01-01T00:00:00Z
    let secs = 1_767_225_600 + day * 86_400 + h * 3_600 + mi * 60 + se;
    let time_ns = (secs * 1_000 + ms) * 1_000_000;
    // pid, tid, level
    let mut pos = 18;
    let mut token = || -> Option<&str> {
        while b.get(pos) == Some(&b' ') {
            pos += 1;
        }
        let start = pos;
        while pos < b.len() && b[pos] != b' ' {
            pos += 1;
        }
        (pos > start).then(|| &s[start..pos])
    };
    let _pid = token()?;
    let _tid = token()?;
    let level = token()?.as_bytes()[0];
    let rest = &s[pos..];
    let colon = rest.find(": ")?;
    Some(Header { time_ns, level, tag: rest[..colon].trim(), msg: &rest[colon + 2..] })
}

fn severity(level: u8) -> u8 {
    match level {
        b'V' => 1,
        b'D' => 5,
        b'I' => 9,
        b'W' => 13,
        b'E' => 17,
        b'F' => 21,
        _ => 0,
    }
}

fn trim_eol(b: &[u8]) -> &[u8] {
    let b = b.strip_suffix(b"\n").unwrap_or(b);
    b.strip_suffix(b"\r").unwrap_or(b)
}

fn hex64(s: &str) -> Option<u64> {
    (s.len() == 16).then(|| u64::from_str_radix(s, 16).ok()).flatten()
}

fn hex128(s: &str) -> Option<(u64, u64)> {
    (s.len() == 32).then(|| Some((u64::from_str_radix(&s[..16], 16).ok()?, u64::from_str_radix(&s[16..], 16).ok()?))).flatten()
}

fn duration_ns(s: &str) -> Option<u64> {
    let split = s.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
    let (n, unit) = s.split_at(split);
    let n: f64 = n.parse().ok()?;
    let per = match unit {
        "ns" => 1.0,
        "us" => 1e3,
        "ms" => 1e6,
        "s" => 1e9,
        _ => return None,
    };
    Some((n * per) as u64)
}
