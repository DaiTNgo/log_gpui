//! Browser Console: the Chrome DevTools Protocol events of a tab turned into
//! log lines. Pure: the input is the method name and the `params` of an
//! event, the output the text of the line, its Continuation Lines, its time
//! and its level; no WebSocket, no hub, no I/O.
//!
//! A line is stored as text separated by tabs,
//! `<ISO time>\t<LEVEL>\t<url:line>\t<message>`, which the built-in Log
//! Format "Browser Console" ([`FORMAT_TEMPLATE`]) cuts by tab, so the Parsed
//! View shows exactly the stored text (ADR-0007). The time is UTC, written
//! like `2026-12-15T10:05:12.481Z`. A Continuation Line is a line of its own
//! that starts with spaces (`    at fn (url:line:col)`), so it has no time
//! and continues the line above it, as the stack of any log does.
//!
//! The text of a line has no line break and no tab inside it: a line break
//! of the message is written `\n`, a tab is one space.
//!
//! The events read (design decision 3):
//! - `Runtime.consoleAPICalled`: `console.*` calls.
//! - `Runtime.exceptionThrown`: uncaught errors and rejected promises
//!   nobody handled.
//! - `Log.entryAdded`: the browser's own messages (network, security,
//!   deprecation, intervention…).

use chrono::{DateTime, Utc};
use serde_json::Value;

/// Id of the built-in Log Format that reads the lines of this module.
pub const FORMAT_ID: &str = "builtin-browser-console";

/// Name of that Log Format.
pub const FORMAT_NAME: &str = "Browser Console";

/// Its template: the four fixed columns, cut by tab. The module is anything
/// but a tab (a line always has one: `-` when the event has none); the
/// message is the rest of the line.
pub const FORMAT_TEMPLATE: &str = "%{TIMESTAMP:timestamp}\t%{LEVEL:level}\t(?<module>[^\\t]+)\t%{GREEDY:message}";

/// What the MODULE column holds when the event says nowhere.
const NO_MODULE: &str = "-";

/// What the MESSAGE column holds when the event has no text at all (a
/// message cell cannot be empty: the Log Format would read the whole line
/// as the message).
const NO_MESSAGE: &str = "(empty)";

/// The indent of a Continuation Line.
const INDENT: &str = "    ";

/// The level of a line, as the LEVEL column writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConsoleLevel {
    Debug,
    Info,
    Warn,
    Error,
}

impl ConsoleLevel {
    /// `DEBUG`, `INFO`, `WARN` or `ERROR`, as written in the line.
    pub fn as_str(self) -> &'static str {
        match self {
            ConsoleLevel::Debug => "DEBUG",
            ConsoleLevel::Info => "INFO",
            ConsoleLevel::Warn => "WARN",
            ConsoleLevel::Error => "ERROR",
        }
    }
}

/// One event as lines: the line, then its Continuation Lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsoleLine {
    /// When the browser noted it, in milliseconds since 1970 (CDP's own
    /// `timestamp`).
    pub timestamp_ms: f64,
    pub level: ConsoleLevel,
    /// `url:line` of the first frame of the stack, or `-`.
    pub module: String,
    /// The arguments joined on one line.
    pub message: String,
    /// The stored text of the line:
    /// `<ISO time>\t<LEVEL>\t<module>\t<message>`.
    pub text: String,
    /// The rest of the stack, one line each, to be stored right after
    /// `text`. Each starts with spaces.
    pub continuation: Vec<String>,
}

impl ConsoleLine {
    /// Every line to store, in order: `text`, then the Continuation Lines.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.text.as_str()).chain(self.continuation.iter().map(String::as_str))
    }
}

/// The line of one CDP event: `method` is its name (`Runtime.consoleAPICalled`,
/// `Runtime.exceptionThrown`, `Log.entryAdded`) and `params` its parameters.
/// `None` for an event that is not a line: another method, a `console.clear`
/// or `console.groupEnd`, a `params` without what the event needs.
///
/// When the event has no `timestamp` (CDP always sends one), the time now
/// stands in for it.
pub fn line_from_event(method: &str, params: &Value) -> Option<ConsoleLine> {
    match method {
        "Runtime.consoleAPICalled" => console_api_called(params),
        "Runtime.exceptionThrown" => exception_thrown(params),
        "Log.entryAdded" => log_entry_added(params),
        _ => None,
    }
}

// ─── The three events ────────────────────────────────────────────────────────

/// The types of `console.*` whose stack is kept as Continuation Lines: the
/// ones read to find where something went wrong. The other calls (`log`,
/// `info`, `warn`…) are one line, however deep the call is.
fn keeps_stack(ty: &str) -> bool {
    matches!(ty, "error" | "assert" | "trace")
}

fn console_api_called(p: &Value) -> Option<ConsoleLine> {
    let ty = text_of(p, "type");
    let ty = if ty.is_empty() { "log" } else { ty };
    let level = match ty {
        "debug" | "trace" => ConsoleLevel::Debug,
        "warning" => ConsoleLevel::Warn,
        "error" | "assert" => ConsoleLevel::Error,
        // No line: they say nothing to read.
        "clear" | "endGroup" | "profile" | "profileEnd" => return None,
        // log, info, dir, dirxml, table, count, timeEnd, startGroup…
        _ => ConsoleLevel::Info,
    };
    let args = array_of(p, "args");
    let mut message = join_args(args);
    match ty {
        "assert" => {
            message = if message.is_empty() { "Assertion failed".to_string() } else { format!("Assertion failed: {message}") };
        }
        "trace" if message.is_empty() => message = "console.trace".to_string(),
        _ => {}
    }
    let stack = p.get("stackTrace");
    let module = stack.and_then(first_frame).map_or_else(|| NO_MODULE.to_string(), frame_location);
    let continuation = if keeps_stack(ty) {
        // An Error passed in carries the stack of where it was made, which
        // says more than where it was logged.
        error_arg_stack(args).unwrap_or_else(|| stack_lines(stack, true))
    } else {
        Vec::new()
    };
    Some(build(event_ms(p), level, module, &message, continuation))
}

fn exception_thrown(p: &Value) -> Option<ConsoleLine> {
    let details = p.get("exceptionDetails")?;
    let exception = details.get("exception");
    let text = text_of(details, "text");
    let rejection = text.contains("in promise");
    let body = exception.map(format_arg).filter(|b| !b.trim().is_empty());
    let message = match body {
        // `text` says "Uncaught" and, for a rejection, "(in promise)".
        Some(b) if rejection => format!("Uncaught (in promise) {b}"),
        Some(b) => b,
        None => text.to_string(),
    };
    let stack = details.get("stackTrace");
    let module = match text_of(details, "url") {
        "" => stack.and_then(first_frame).map_or_else(|| NO_MODULE.to_string(), frame_location),
        url => location(url, number_of(details, "lineNumber")),
    };
    let from_description = exception.map(|e| description_rest(text_of(e, "description"))).unwrap_or_default();
    let continuation = if from_description.is_empty() {
        // The first frame is the MODULE already.
        let first_is_module = stack.and_then(first_frame).is_some_and(|f| frame_location(f) == module);
        stack_lines(stack, first_is_module)
    } else {
        from_description
    };
    Some(build(event_ms(p), ConsoleLevel::Error, module, &message, continuation))
}

fn log_entry_added(p: &Value) -> Option<ConsoleLine> {
    let entry = p.get("entry")?;
    let level = match text_of(entry, "level") {
        "verbose" => ConsoleLevel::Debug,
        "warning" => ConsoleLevel::Warn,
        "error" => ConsoleLevel::Error,
        _ => ConsoleLevel::Info,
    };
    let (text, source) = (text_of(entry, "text"), text_of(entry, "source"));
    // A `console.*` call of a worker comes twice: from the worker's own
    // session as `Runtime.consoleAPICalled` and here with the source `worker`
    // (seen with Chrome 159, task 2.1). It is read from the first.
    if source == "worker" {
        return None;
    }
    let message = if source.is_empty() { text.to_string() } else { format!("[{source}] {text}") };
    let stack = entry.get("stackTrace");
    let (module, from_stack) = match text_of(entry, "url") {
        "" => match stack.and_then(first_frame) {
            Some(f) => (frame_location(f), true),
            None => (NO_MODULE.to_string(), false),
        },
        url => (location(url, number_of(entry, "lineNumber")), false),
    };
    // The module is where the stack begins when it came from it; else the
    // whole stack is more to read.
    let continuation = stack_lines(stack, from_stack);
    Some(build(event_ms(entry), level, module, &message, continuation))
}

fn build(timestamp_ms: f64, level: ConsoleLevel, module: String, message: &str, continuation: Vec<String>) -> ConsoleLine {
    let module = one_line(&module).replace(' ', "%20");
    let module = if module.is_empty() { NO_MODULE.to_string() } else { module };
    let message = one_line(message).trim().to_string();
    let message = if message.is_empty() { NO_MESSAGE.to_string() } else { message };
    let text = format!("{}\t{}\t{}\t{}", iso_time(timestamp_ms), level.as_str(), module, message);
    ConsoleLine { timestamp_ms, level, module, message, text, continuation }
}

// ─── Time, places and stacks ─────────────────────────────────────────────────

fn text_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn array_of<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    match v.get(key).and_then(Value::as_array) {
        Some(a) => a.as_slice(),
        None => &[],
    }
}

fn number_of(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

/// The `timestamp` of an event (milliseconds since 1970), else now.
fn event_ms(v: &Value) -> f64 {
    number_of(v, "timestamp").filter(|t| t.is_finite() && *t > 0.0).unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64() * 1000.0)
    })
}

/// `2026-12-15T10:05:12.481Z`.
fn iso_time(ms: f64) -> String {
    DateTime::<Utc>::from_timestamp_micros((ms * 1000.0).round() as i64)
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH)
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

/// `url:line` with the line as DevTools counts it, from 1 (CDP's `lineNumber`
/// counts from 0); only the url when there is no line.
fn location(url: &str, line0: Option<f64>) -> String {
    let url = if url.is_empty() { "<anonymous>" } else { url };
    match line0 {
        Some(l) if l >= 0.0 => format!("{url}:{}", l as u64 + 1),
        _ => url.to_string(),
    }
}

fn frame_location(frame: &Value) -> String {
    location(text_of(frame, "url"), number_of(frame, "lineNumber"))
}

fn first_frame(stack: &Value) -> Option<&Value> {
    stack.get("callFrames")?.as_array()?.first()
}

/// A frame as V8 writes it in a stack: `    at fn (url:line:col)`, or
/// `    at url:line:col` for an anonymous function.
fn frame_line(frame: &Value, is_async: bool) -> String {
    let url = match text_of(frame, "url") {
        "" => "<anonymous>",
        u => u,
    };
    let line = number_of(frame, "lineNumber").unwrap_or(0.0) as u64 + 1;
    let column = number_of(frame, "columnNumber").unwrap_or(0.0) as u64 + 1;
    let place = format!("{url}:{line}:{column}");
    let asynchronous = if is_async { "async " } else { "" };
    match text_of(frame, "functionName") {
        "" => format!("{INDENT}at {asynchronous}{place}"),
        name => format!("{INDENT}at {asynchronous}{name} ({place})"),
    }
}

/// The frames of a CDP `StackTrace` as lines, the frames of the stack that
/// started it after them (`async`). `skip_first` leaves out the first frame
/// (the one the MODULE column already says).
fn stack_lines(stack: Option<&Value>, skip_first: bool) -> Vec<String> {
    let (mut out, mut skip, mut is_async) = (Vec::new(), skip_first, false);
    let mut current = stack;
    while let Some(trace) = current {
        for frame in trace.get("callFrames").and_then(Value::as_array).into_iter().flatten() {
            if std::mem::take(&mut skip) {
                continue;
            }
            out.push(frame_line(frame, is_async));
        }
        current = trace.get("parent");
        is_async = true;
    }
    out
}

/// The lines of a description after its first one (the stack of an Error),
/// each as a Continuation Line.
fn description_rest(description: &str) -> Vec<String> {
    description.lines().skip(1).map(str::trim).filter(|l| !l.is_empty()).map(|l| format!("{INDENT}{l}")).collect()
}

/// The stack inside the first Error among `args`, when it has one.
fn error_arg_stack(args: &[Value]) -> Option<Vec<String>> {
    args.iter()
        .find(|a| text_of(a, "subtype") == "error")
        .map(|a| description_rest(text_of(a, "description")))
        .filter(|lines| !lines.is_empty())
}

/// `s` on one line, with no tab: a line break is written `\n`, a tab is one
/// space.
fn one_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\\n");
            }
            '\n' => out.push_str("\\n"),
            '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

// ─── The arguments of console.* ──────────────────────────────────────────────

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("")
}

/// The arguments of a call on one line, separated by a space. When the first
/// is a string with `%` in it and others follow, it is a format string:
/// `%s %d %i %f %o %O %c` take the next argument and `%%` is a `%`, as in
/// DevTools; the arguments left follow.
fn join_args(args: &[Value]) -> String {
    let Some(first) = args.first() else { return String::new() };
    let mut used = 1;
    let mut out = if args.len() > 1 && text_of(first, "type") == "string" && text_of(first, "value").contains('%') {
        let (text, taken) = substitute(text_of(first, "value"), &args[1..]);
        used += taken;
        text
    } else {
        format_arg(first)
    };
    for arg in &args[used..] {
        out.push(' ');
        out.push_str(&format_arg(arg));
    }
    out
}

/// `format` with its placeholders replaced by `rest`; how many of `rest`
/// were taken. A placeholder with no argument left stays as it is.
fn substitute(format: &str, rest: &[Value]) -> (String, usize) {
    let mut out = String::with_capacity(format.len());
    let mut taken = 0;
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('%') => {
                chars.next();
                out.push('%');
            }
            Some(kind @ ('s' | 'd' | 'i' | 'f' | 'o' | 'O' | 'c')) => match rest.get(taken) {
                Some(arg) => {
                    chars.next();
                    taken += 1;
                    match kind {
                        's' => out.push_str(&plain_text(arg)),
                        'd' | 'i' => out.push_str(&js_number(as_number(arg, false).trunc_if_finite())),
                        'f' => out.push_str(&js_number(as_number(arg, true))),
                        'o' | 'O' => out.push_str(&format_arg(arg)),
                        // 'c' is CSS for the text after it: nothing to write.
                        _ => {}
                    }
                }
                None => out.push('%'),
            },
            _ => out.push('%'),
        }
    }
    (out, taken)
}

trait TruncIfFinite {
    fn trunc_if_finite(self) -> f64;
}

impl TruncIfFinite for f64 {
    fn trunc_if_finite(self) -> f64 {
        if self.is_finite() { self.trunc() } else { self }
    }
}

/// What `%s` writes: the text of a string, the description of an object.
fn plain_text(arg: &Value) -> String {
    match text_of(arg, "type") {
        "object" | "function" => match first_line(text_of(arg, "description")) {
            "" => format_arg(arg),
            d => d.to_string(),
        },
        _ => format_arg(arg),
    }
}

/// What `%d`, `%i` and `%f` read: a number as it is, a string by its first
/// digits (`parseInt`, `parseFloat`), anything else NaN.
fn as_number(arg: &Value, float: bool) -> f64 {
    match text_of(arg, "type") {
        "number" => match arg.get("unserializableValue").and_then(Value::as_str) {
            Some(u) => special_number(u),
            None => arg.get("value").and_then(Value::as_f64).unwrap_or(f64::NAN),
        },
        "string" => leading_number(text_of(arg, "value"), float),
        _ => f64::NAN,
    }
}

fn special_number(u: &str) -> f64 {
    match u {
        "Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        "-0" => -0.0,
        _ => f64::NAN,
    }
}

/// The number a text starts with, else NaN.
fn leading_number(text: &str, float: bool) -> f64 {
    let t = text.trim_start();
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i > start;
    if float && i < b.len() && b[i] == b'.' {
        let mut j = i + 1;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        digits |= j > i + 1;
        i = j;
    }
    if !digits {
        return f64::NAN;
    }
    t[..i].parse().unwrap_or(f64::NAN)
}

/// A number as JavaScript writes it.
fn js_number(x: f64) -> String {
    if x.is_nan() {
        "NaN".to_string()
    } else if x.is_infinite() {
        (if x > 0.0 { "Infinity" } else { "-Infinity" }).to_string()
    } else if x == x.trunc() && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

/// A CDP `RemoteObject` as DevTools previews it on one line: a string as it
/// is, a number or boolean by its value, an object by its `preview`
/// (`{id: 7, items: Array(2)}`, `(3) [1, 2, 3]`), anything else by its
/// `description`.
fn format_arg(arg: &Value) -> String {
    match text_of(arg, "type") {
        "string" => text_of(arg, "value").to_string(),
        "undefined" => "undefined".to_string(),
        "boolean" => arg.get("value").and_then(Value::as_bool).map_or_else(|| text_of(arg, "description").to_string(), |b| b.to_string()),
        "number" => match arg.get("unserializableValue").and_then(Value::as_str) {
            Some(u) => u.to_string(),
            None => match text_of(arg, "description") {
                "" => arg.get("value").and_then(Value::as_f64).map_or_else(String::new, js_number),
                d => d.to_string(),
            },
        },
        "bigint" => match arg.get("unserializableValue").and_then(Value::as_str) {
            Some(u) => u.to_string(),
            None => text_of(arg, "description").to_string(),
        },
        "function" => function_label(text_of(arg, "description")),
        "object" => object_text(arg),
        _ => match text_of(arg, "description") {
            "" => arg.get("value").map_or_else(String::new, |v| v.to_string()),
            d => d.to_string(),
        },
    }
}

/// `ƒ name()` for a function whose source is `source`, `class Name` for a class.
fn function_label(source: &str) -> String {
    let first = first_line(source).trim();
    if first.is_empty() {
        return "ƒ ()".to_string();
    }
    if first.starts_with("class ") {
        return first.split('{').next().unwrap_or(first).trim().to_string();
    }
    let head = first.trim_start_matches("async ").trim_start_matches("function").trim_start_matches('*').trim();
    match head.find('(') {
        Some(i) => format!("ƒ {}()", head[..i].trim()),
        None => first.to_string(),
    }
}

fn object_text(arg: &Value) -> String {
    let description = text_of(arg, "description");
    match text_of(arg, "subtype") {
        "null" => return "null".to_string(),
        // An Error is its first line; the rest is its stack.
        "error" => return first_line(description).to_string(),
        _ => {}
    }
    if let Some(text) = arg.get("preview").and_then(|p| preview_text(p, description)) {
        return text;
    }
    match first_line(description) {
        "" => match text_of(arg, "className") {
            "" => "Object".to_string(),
            c => c.to_string(),
        },
        d => d.to_string(),
    }
}

/// An `ObjectPreview` of an object, array, typed array, Map or Set the way
/// DevTools writes it; `None` for the other kinds (Date, RegExp, Node,
/// Promise…), which their description says better.
fn preview_text(preview: &Value, outer_description: &str) -> Option<String> {
    let description = match text_of(preview, "description") {
        "" => outer_description,
        d => d,
    };
    let overflow = preview.get("overflow").and_then(Value::as_bool).unwrap_or(false);
    let props = array_of(preview, "properties");
    let entries = array_of(preview, "entries");
    let mut items: Vec<String>;
    let (prefix, open, close) = match text_of(preview, "subtype") {
        "array" | "typedarray" => {
            items = props.iter().filter(|p| text_of(p, "name") != "length").map(property_value).collect();
            let prefix = if description.starts_with("Array(") {
                match array_length(description) {
                    Some(n) if n > 1 => format!("({n}) "),
                    _ => String::new(),
                }
            } else if description.is_empty() {
                String::new()
            } else {
                format!("{description} ")
            };
            (prefix, '[', ']')
        }
        "map" | "weakmap" => {
            items = entries
                .iter()
                .map(|e| format!("{} => {}", e.get("key").map_or_else(String::new, leaf_text), e.get("value").map_or_else(String::new, leaf_text)))
                .collect();
            (format!("{description} "), '{', '}')
        }
        "set" | "weakset" => {
            items = entries.iter().map(|e| e.get("value").map_or_else(String::new, leaf_text)).collect();
            (format!("{description} "), '{', '}')
        }
        "" => {
            items = props.iter().map(|p| format!("{}: {}", text_of(p, "name"), property_value(p))).collect();
            let class = if description.is_empty() || description == "Object" { String::new() } else { format!("{description} ") };
            (class, '{', '}')
        }
        _ => return None,
    };
    if overflow {
        items.push("…".to_string());
    }
    Some(format!("{prefix}{open}{}{close}", items.join(", ")))
}

/// `3` of `Array(3)`.
fn array_length(description: &str) -> Option<usize> {
    description.strip_prefix("Array(")?.strip_suffix(')')?.parse().ok()
}

/// The value of a property of an `ObjectPreview`: a string quoted, an
/// object by its description (`Array(2)`, `{…}` for a plain one).
fn property_value(prop: &Value) -> String {
    let value = text_of(prop, "value");
    match text_of(prop, "type") {
        "string" => quoted(value),
        "object" => match (text_of(prop, "subtype"), value) {
            ("null", _) => "null".to_string(),
            (_, "Object") | (_, "") => "{…}".to_string(),
            _ => value.to_string(),
        },
        "function" => function_label(value),
        _ => value.to_string(),
    }
}

/// An entry of a Map or Set, which is an `ObjectPreview` itself.
fn leaf_text(preview: &Value) -> String {
    let description = text_of(preview, "description");
    match text_of(preview, "type") {
        "string" => quoted(description),
        "object" => match (text_of(preview, "subtype"), description) {
            ("null", _) => "null".to_string(),
            (_, "Object") | (_, "") => "{…}".to_string(),
            _ => description.to_string(),
        },
        "function" => function_label(description),
        _ => description.to_string(),
    }
}

fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\n', "\\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log_format::compile_template;
    use crate::parser::LineParser;
    use serde_json::json;
    use std::sync::Arc;

    /// 2026-12-15T10:05:12.481Z.
    const T: f64 = 1_797_329_112_481.0;
    const PREFIX: &str = "2026-12-15T10:05:12.481Z";
    const APP: &str = "http://localhost:3000/app.js";

    fn string(s: &str) -> Value {
        json!({"type": "string", "value": s})
    }

    fn number(n: f64) -> Value {
        json!({"type": "number", "value": n, "description": js_number(n)})
    }

    fn frame(function: &str, url: &str, line0: u32, column0: u32) -> Value {
        json!({"functionName": function, "scriptId": "12", "url": url, "lineNumber": line0, "columnNumber": column0})
    }

    fn console_call(ty: &str, args: Value, frames: Vec<Value>) -> Value {
        json!({
            "type": ty,
            "args": args,
            "executionContextId": 1,
            "timestamp": T,
            "stackTrace": {"callFrames": frames}
        })
    }

    fn convert(method: &str, params: &Value) -> ConsoleLine {
        line_from_event(method, params).unwrap_or_else(|| panic!("{method} is a line"))
    }

    fn console(ty: &str, args: Value, frames: Vec<Value>) -> ConsoleLine {
        convert("Runtime.consoleAPICalled", &console_call(ty, args, frames))
    }

    fn cart_object() -> Value {
        json!({
            "type": "object", "className": "Object", "description": "Object", "objectId": "-1.2.3",
            "preview": {
                "type": "object", "description": "Object", "overflow": false,
                "properties": [
                    {"name": "id", "type": "number", "value": "7"},
                    {"name": "items", "type": "object", "subtype": "array", "value": "Array(2)"}
                ]
            }
        })
    }

    #[test]
    fn console_log_joins_its_arguments() {
        let line = console("log", json!([string("hello"), number(42.0), json!({"type": "boolean", "value": true})]), vec![frame("", APP, 41, 8)]);
        assert_eq!(line.text, format!("{PREFIX}\tINFO\t{APP}:42\thello 42 true"));
        assert_eq!(line.level, ConsoleLevel::Info);
        assert_eq!(line.module, format!("{APP}:42"));
        assert_eq!(line.message, "hello 42 true");
        assert_eq!(line.timestamp_ms, T);
        assert!(line.continuation.is_empty());
    }

    #[test]
    fn the_level_follows_the_type() {
        for (ty, want) in [
            ("debug", "DEBUG"),
            ("log", "INFO"),
            ("info", "INFO"),
            ("warning", "WARN"),
            ("error", "ERROR"),
            ("assert", "ERROR"),
            ("dir", "INFO"),
            ("table", "INFO"),
            ("count", "INFO"),
            ("startGroup", "INFO"),
            ("trace", "DEBUG"),
        ] {
            let line = console(ty, json!([string("x")]), vec![frame("f", APP, 0, 0)]);
            assert_eq!(line.level.as_str(), want, "{ty}");
            assert!(line.text.contains(&format!("\t{want}\t")), "{ty}");
        }
    }

    #[test]
    fn calls_that_say_nothing_are_no_line() {
        for ty in ["clear", "endGroup", "profile", "profileEnd"] {
            assert_eq!(line_from_event("Runtime.consoleAPICalled", &console_call(ty, json!([]), vec![])), None, "{ty}");
        }
        assert_eq!(line_from_event("Runtime.executionContextCreated", &json!({})), None);
        assert_eq!(line_from_event("Network.requestWillBeSent", &json!({"timestamp": T})), None);
        assert_eq!(line_from_event("Runtime.exceptionThrown", &json!({})), None);
        assert_eq!(line_from_event("Log.entryAdded", &json!({})), None);
    }

    #[test]
    fn console_warn_with_an_object() {
        let line = console("warning", json!([string("cart"), cart_object()]), vec![frame("addToCart", APP, 41, 10)]);
        assert_eq!(line.text, format!("{PREFIX}\tWARN\t{APP}:42\tcart {{id: 7, items: Array(2)}}"));
        assert!(line.continuation.is_empty(), "a warning is one line");
    }

    #[test]
    fn the_module_is_the_first_frame_and_a_call_without_one_has_a_dash() {
        let line = console("log", json!([string("a")]), vec![frame("inner", APP, 9, 0), frame("outer", APP, 99, 0)]);
        assert_eq!(line.module, format!("{APP}:10"));
        assert!(line.continuation.is_empty(), "log keeps no stack");
        let none = convert("Runtime.consoleAPICalled", &json!({"type": "log", "args": [string("a")], "timestamp": T}));
        assert_eq!(none.module, "-");
        assert_eq!(none.text, format!("{PREFIX}\tINFO\t-\ta"));
        let eval = console("log", json!([string("a")]), vec![frame("", "", 0, 0)]);
        assert_eq!(eval.module, "<anonymous>:1");
    }

    #[test]
    fn format_placeholders_take_the_next_argument() {
        let line = console(
            "log",
            json!([string("%s has %d items (%f) %o"), string("cart"), number(3.0), number(1.5), cart_object()]),
            vec![frame("f", APP, 0, 0)],
        );
        assert_eq!(line.message, "cart has 3 items (1.5) {id: 7, items: Array(2)}");
        // %i and %d cut a fraction off; a string is read by its first digits; the rest follows.
        let line = console("log", json!([string("%i|%d|%d|%f"), number(3.9), string("42px"), json!({"type": "object", "description": "Object"}), string("1.5kg"), string("left over")]), vec![]);
        assert_eq!(line.message, "3|42|NaN|1.5 left over");
        // %c styles what follows and writes nothing; %% is a %.
        let line = console("log", json!([string("%cbold%c 100%%"), string("font-weight: bold"), string("")]), vec![]);
        assert_eq!(line.message, "bold 100%");
        // A placeholder with no argument left stays as it is.
        let line = console("log", json!([string("%s and %s"), string("a")]), vec![]);
        assert_eq!(line.message, "a and %s");
        // With one argument nothing is replaced.
        let line = console("log", json!([string("50% done %s")]), vec![]);
        assert_eq!(line.message, "50% done %s");
        // %s of an object is its description.
        let line = console("log", json!([string("got %s"), cart_object()]), vec![]);
        assert_eq!(line.message, "got Object");
    }

    #[test]
    fn previews_of_arrays_maps_and_sets() {
        let array = |n: usize, items: &[&str], overflow: bool| {
            let props: Vec<Value> = items.iter().enumerate().map(|(i, v)| json!({"name": i.to_string(), "type": "number", "value": v})).collect();
            json!({"type": "object", "subtype": "array", "className": "Array", "description": format!("Array({n})"),
                "preview": {"type": "object", "subtype": "array", "description": format!("Array({n})"), "overflow": overflow, "properties": props}})
        };
        let line = console("log", json!([array(3, &["1", "2", "3"], false), array(1, &["9"], false), array(0, &[], false), array(120, &["1", "2"], true)]), vec![]);
        assert_eq!(line.message, "(3) [1, 2, 3] [9] [] (120) [1, 2, …]");

        let map = json!({"type": "object", "subtype": "map", "className": "Map", "description": "Map(2)",
            "preview": {"type": "object", "subtype": "map", "description": "Map(2)", "overflow": false, "properties": [],
                "entries": [
                    {"key": {"type": "string", "description": "a"}, "value": {"type": "number", "description": "1"}},
                    {"key": {"type": "string", "description": "b"}, "value": {"type": "object", "description": "Object"}}
                ]}});
        let set = json!({"type": "object", "subtype": "set", "className": "Set", "description": "Set(2)",
            "preview": {"type": "object", "subtype": "set", "description": "Set(2)", "overflow": false, "properties": [],
                "entries": [{"value": {"type": "number", "description": "1"}}, {"value": {"type": "string", "description": "two"}}]}});
        let line = console("log", json!([map, set]), vec![]);
        assert_eq!(line.message, "Map(2) {'a' => 1, 'b' => {…}} Set(2) {1, 'two'}");
    }

    #[test]
    fn previews_of_class_instances_strings_and_other_values() {
        let user = json!({"type": "object", "className": "User", "description": "User",
            "preview": {"type": "object", "description": "User", "overflow": true, "properties": [
                {"name": "name", "type": "string", "value": "Ada"},
                {"name": "parent", "type": "object", "subtype": "null", "value": "null"},
                {"name": "child", "type": "object", "value": "Object"},
                {"name": "greet", "type": "function", "value": ""}
            ]}});
        let date = json!({"type": "object", "subtype": "date", "className": "Date", "description": "Tue Dec 15 2026 10:05:12 GMT+0000 (Coordinated Universal Time)"});
        let null_arg = json!({"type": "object", "subtype": "null", "value": null});
        let function = json!({"type": "function", "className": "Function", "description": "function save(order) {\n  post(order);\n}"});
        let arrow = json!({"type": "function", "description": "() => 1"});
        let symbol = json!({"type": "symbol", "description": "Symbol(id)"});
        let big = json!({"type": "bigint", "unserializableValue": "10n", "description": "10n"});
        let nan = json!({"type": "number", "unserializableValue": "NaN", "description": "NaN"});
        let line = console("log", json!([user, date, null_arg, json!({"type": "undefined"}), function, arrow, symbol, big, nan]), vec![]);
        assert_eq!(
            line.message,
            "User {name: 'Ada', parent: null, child: {…}, greet: ƒ (), …} Tue Dec 15 2026 10:05:12 GMT+0000 (Coordinated Universal Time) null undefined ƒ save() ƒ () Symbol(id) 10n NaN"
        );
    }

    #[test]
    fn a_message_is_one_line_with_no_tab() {
        let line = console("log", json!([string("a\nb\r\nc\td"), string("  x  ")]), vec![frame("f", APP, 0, 0)]);
        assert_eq!(line.message, "a\\nb\\nc d   x");
        assert_eq!(line.text.matches('\t').count(), 3);
        assert!(!line.text.contains('\n'));
    }

    #[test]
    fn a_call_without_arguments_has_a_message() {
        let line = console("log", json!([]), vec![frame("f", APP, 0, 0)]);
        assert_eq!(line.message, "(empty)");
        let log = line.lines().next().unwrap();
        assert!(log.ends_with("\t(empty)"));
    }

    #[test]
    fn console_error_keeps_the_rest_of_the_stack() {
        let line = console(
            "error",
            json!([string("Checkout failed")]),
            vec![frame("onSubmit", APP, 119, 14), frame("", "http://localhost:3000/vendor.js", 3, 0), frame("dispatch", APP, 7, 2)],
        );
        assert_eq!(line.text, format!("{PREFIX}\tERROR\t{APP}:120\tCheckout failed"));
        assert_eq!(
            line.continuation,
            vec!["    at http://localhost:3000/vendor.js:4:1".to_string(), format!("    at dispatch ({APP}:8:3)")]
        );
    }

    #[test]
    fn the_async_parent_of_a_stack_is_written_async() {
        let mut params = console_call("error", json!([string("late")]), vec![frame("a", APP, 0, 0), frame("b", APP, 1, 0)]);
        params["stackTrace"]["parent"] = json!({"description": "await", "callFrames": [frame("load", APP, 20, 4)]});
        let line = convert("Runtime.consoleAPICalled", &params);
        assert_eq!(line.continuation, vec![format!("    at b ({APP}:2:1)"), format!("    at async load ({APP}:21:5)")]);
    }

    #[test]
    fn console_error_with_an_error_object_takes_its_stack() {
        let error = json!({
            "type": "object", "subtype": "error", "className": "TypeError",
            "description": format!("TypeError: cart is null\n    at total ({APP}:30:11)\n    at render ({APP}:55:3)")
        });
        let line = console("error", json!([string("Failed:"), error]), vec![frame("onError", APP, 80, 2), frame("later", APP, 90, 2)]);
        assert_eq!(line.text, format!("{PREFIX}\tERROR\t{APP}:81\tFailed: TypeError: cart is null"));
        assert_eq!(line.continuation, vec![format!("    at total ({APP}:30:11)"), format!("    at render ({APP}:55:3)")]);
        // console.log of the same Error is a line, with no stack.
        let log = console("log", json!([error]), vec![frame("f", APP, 0, 0)]);
        assert_eq!(log.message, "TypeError: cart is null");
        assert!(log.continuation.is_empty());
    }

    #[test]
    fn assert_and_trace_say_what_they_are() {
        let a = console("assert", json!([string("total is negative")]), vec![frame("check", APP, 4, 0), frame("run", APP, 8, 0)]);
        assert_eq!(a.message, "Assertion failed: total is negative");
        assert_eq!(a.level, ConsoleLevel::Error);
        assert_eq!(a.continuation, vec![format!("    at run ({APP}:9:1)")]);
        let bare = console("assert", json!([]), vec![frame("check", APP, 4, 0)]);
        assert_eq!(bare.message, "Assertion failed");
        let t = console("trace", json!([]), vec![frame("a", APP, 0, 0), frame("b", APP, 1, 0)]);
        assert_eq!(t.message, "console.trace");
        assert_eq!(t.level, ConsoleLevel::Debug);
        assert_eq!(t.continuation.len(), 1);
    }

    fn uncaught_type_error() -> Value {
        json!({
            "timestamp": T,
            "exceptionDetails": {
                "exceptionId": 1,
                "text": "Uncaught",
                "lineNumber": 29,
                "columnNumber": 14,
                "scriptId": "12",
                "url": APP,
                "stackTrace": {"callFrames": [frame("total", APP, 29, 14), frame("render", APP, 54, 2)]},
                "exception": {
                    "type": "object", "subtype": "error", "className": "TypeError",
                    "description": format!("TypeError: x is undefined\n    at total ({APP}:30:15)\n    at render ({APP}:55:3)"),
                    "objectId": "-3.4.5"
                },
                "executionContextId": 1
            }
        })
    }

    #[test]
    fn an_uncaught_error_is_an_error_line_with_its_stack() {
        let line = convert("Runtime.exceptionThrown", &uncaught_type_error());
        assert_eq!(line.text, format!("{PREFIX}\tERROR\t{APP}:30\tTypeError: x is undefined"));
        assert_eq!(line.level, ConsoleLevel::Error);
        assert_eq!(line.continuation, vec![format!("    at total ({APP}:30:15)"), format!("    at render ({APP}:55:3)")]);
    }

    #[test]
    fn an_error_without_a_description_takes_its_frames_after_the_first() {
        let mut params = uncaught_type_error();
        params["exceptionDetails"]["exception"] = json!({"type": "object", "className": "Error", "description": "Error: boom"});
        let line = convert("Runtime.exceptionThrown", &params);
        assert_eq!(line.message, "Error: boom");
        assert_eq!(line.continuation, vec![format!("    at render ({APP}:55:3)")]);
        // No exception object at all: the text of the details.
        let mut bare = uncaught_type_error();
        bare["exceptionDetails"]["exception"] = Value::Null;
        bare["exceptionDetails"]["text"] = json!("Uncaught SyntaxError: Unexpected token '<'");
        assert_eq!(convert("Runtime.exceptionThrown", &bare).message, "Uncaught SyntaxError: Unexpected token '<'");
    }

    #[test]
    fn a_rejection_nobody_handled_says_so() {
        let rejected = json!({
            "timestamp": T,
            "exceptionDetails": {
                "exceptionId": 2,
                "text": "Uncaught (in promise)",
                "lineNumber": 0,
                "columnNumber": 0,
                "scriptId": "12",
                "url": "",
                "stackTrace": {"callFrames": [frame("fetchCart", APP, 61, 8)]},
                "exception": {
                    "type": "object", "subtype": "error", "className": "Error",
                    "description": format!("Error: cart service is down\n    at fetchCart ({APP}:62:9)")
                }
            }
        });
        let line = convert("Runtime.exceptionThrown", &rejected);
        // The details have no url: the first frame of the stack is the place.
        assert_eq!(line.text, format!("{PREFIX}\tERROR\t{APP}:62\tUncaught (in promise) Error: cart service is down"));
        assert_eq!(line.continuation, vec![format!("    at fetchCart ({APP}:62:9)")]);
        // A rejection with a plain value.
        let mut value = rejected.clone();
        value["exceptionDetails"]["exception"] = json!({"type": "string", "value": "nope"});
        value["exceptionDetails"]["stackTrace"] = Value::Null;
        let line = convert("Runtime.exceptionThrown", &value);
        assert_eq!(line.message, "Uncaught (in promise) nope");
        assert_eq!(line.module, "-");
        assert!(line.continuation.is_empty());
    }

    #[test]
    fn a_message_of_the_browser_has_its_source() {
        let network = json!({"entry": {
            "source": "network", "level": "error",
            "text": "Failed to load resource: the server responded with a status of 404 ()",
            "timestamp": T, "url": "http://localhost:3000/api/cart", "networkRequestId": "55.1"
        }});
        let line = convert("Log.entryAdded", &network);
        assert_eq!(
            line.text,
            format!("{PREFIX}\tERROR\thttp://localhost:3000/api/cart\t[network] Failed to load resource: the server responded with a status of 404 ()")
        );
        assert!(line.continuation.is_empty());

        let deprecation = json!({"entry": {
            "source": "deprecation", "level": "warning",
            "text": "Synchronous XMLHttpRequest on the main thread is deprecated",
            "timestamp": T, "url": APP, "lineNumber": 11,
            "stackTrace": {"callFrames": [frame("load", APP, 11, 4), frame("init", APP, 2, 0)]}
        }});
        let line = convert("Log.entryAdded", &deprecation);
        assert_eq!(line.level, ConsoleLevel::Warn);
        assert_eq!(line.module, format!("{APP}:12"));
        assert_eq!(line.message, "[deprecation] Synchronous XMLHttpRequest on the main thread is deprecated");
        // The url came from the entry, so every frame is more to read.
        assert_eq!(line.continuation, vec![format!("    at load ({APP}:12:5)"), format!("    at init ({APP}:3:1)")]);

        let verbose = json!({"entry": {"source": "other", "level": "verbose", "text": "hi", "timestamp": T}});
        let line = convert("Log.entryAdded", &verbose);
        assert_eq!(line.text, format!("{PREFIX}\tDEBUG\t-\t[other] hi"));
        let info = json!({"entry": {"source": "", "level": "info", "text": "plain", "timestamp": T}});
        assert_eq!(convert("Log.entryAdded", &info).message, "plain");
    }

    #[test]
    fn a_worker_console_call_is_not_read_twice() {
        // Chrome reports it as `Runtime.consoleAPICalled` of the worker and as
        // this entry of the tab.
        let entry = json!({"entry": {"source": "worker", "level": "info", "text": "from worker", "url": "blob:null/1bb5", "timestamp": T}});
        assert_eq!(line_from_event("Log.entryAdded", &entry), None);
    }

    #[test]
    fn the_time_is_the_events_own_in_utc_with_milliseconds() {
        let mut params = console_call("log", json!([string("a")]), vec![]);
        params["timestamp"] = json!(1_797_329_112_007.5);
        let line = convert("Runtime.consoleAPICalled", &params);
        assert!(line.text.starts_with("2026-12-15T10:05:12.007Z\t"), "{}", line.text);
        // No time in the event: the time now, still a time.
        params.as_object_mut().unwrap().remove("timestamp");
        let line = convert("Runtime.consoleAPICalled", &params);
        assert!(line.timestamp_ms > 1.0e12);
        assert!(crate::parser::read_timestamp(line.text.split('\t').next().unwrap()).is_some());
    }

    // ─── The Log Format "Browser Console" ───────────────────────────────────

    fn parse_all(lines: &[&str]) -> Vec<crate::model::LogEntry> {
        let mut parser = LineParser::new();
        parser.set_format(Some(Arc::new(compile_template(FORMAT_TEMPLATE).expect("the template compiles"))));
        lines.iter().enumerate().map(|(i, l)| parser.parse(i + 1, l)).collect()
    }

    #[test]
    fn the_log_format_reads_the_four_columns_of_every_kind_of_line() {
        let events = [
            console("log", json!([string("hello"), number(42.0)]), vec![frame("", APP, 41, 8)]),
            console("warning", json!([string("cart"), cart_object()]), vec![frame("addToCart", APP, 41, 10)]),
            console("error", json!([string("Checkout failed")]), vec![frame("onSubmit", APP, 119, 14), frame("dispatch", APP, 7, 2)]),
            convert("Runtime.exceptionThrown", &uncaught_type_error()),
            convert(
                "Log.entryAdded",
                &json!({"entry": {"source": "network", "level": "error", "text": "Failed to load resource: the server responded with a status of 404 ()", "timestamp": T, "url": "http://localhost:3000/api/cart"}}),
            ),
            convert("Log.entryAdded", &json!({"entry": {"source": "security", "level": "info", "text": "mixed content", "timestamp": T}})),
            console("log", json!([]), vec![]),
        ];
        for event in &events {
            let stored: Vec<&str> = event.lines().collect();
            let entries = parse_all(&stored);
            let e = &entries[0];
            assert_eq!(e.time_str(), PREFIX, "{}", event.text);
            assert_eq!(e.level_text(), event.level.as_str(), "{}", event.text);
            assert_eq!(e.tag(), event.module, "{}", event.text);
            assert_eq!(e.payload(), event.message, "{}", event.text);
            assert!(e.has_time, "{}", event.text);
            assert!(!e.is_continuation());
            // Its stack follows as Continuation Lines of it, each a whole line of message.
            for (i, c) in entries.iter().enumerate().skip(1) {
                assert!(c.is_continuation(), "{}", stored[i]);
                assert_eq!(c.parent, Some(1));
                assert_eq!(c.payload(), stored[i]);
            }
        }
    }

    #[test]
    fn the_log_format_reads_every_level_and_a_module_of_a_url() {
        let lines = [
            format!("{PREFIX}\tDEBUG\thttp://localhost:3000/app.js:3\ta b"),
            format!("{PREFIX}\tWARN\t-\twith\tinner tab"),
        ];
        let stored: Vec<&str> = lines.iter().map(String::as_str).collect();
        let entries = parse_all(&stored);
        assert_eq!((entries[0].level_text(), entries[0].tag(), entries[0].payload()), ("DEBUG", "http://localhost:3000/app.js:3", "a b"));
        assert_eq!((entries[1].level_text(), entries[1].tag(), entries[1].payload()), ("WARN", "-", "with\tinner tab"));
    }
}
