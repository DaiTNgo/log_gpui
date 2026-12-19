//! Write a Reader Plugin for the log viewer (contract `logapp:telemetry@0.1.0`,
//! `wit/logapp-telemetry-0.1.0.wit`).
//!
//! The app hands a plugin a file's lines in batches, as one block of bytes. This crate cuts
//! the block into lines, keeps the batch's string table, and turns what you give into the
//! contract's records, so a plugin reads like a loop over lines:
//!
//! ```ignore
//! use logapp_plugin_sdk::{Out, Reader, Settings, Span};
//!
//! struct MyReader { tag: String }
//!
//! impl Reader for MyReader {
//!     fn new(_file_name: &str, settings: &Settings) -> Self {
//!         MyReader { tag: settings.text("tag", "OTel") }
//!     }
//!     fn line(&mut self, n: u64, text: &str, out: &mut Out) {
//!         // read `text` (line `n` of the file, without its line ending)…
//!     }
//! }
//!
//! logapp_plugin_sdk::export_reader!(MyReader);
//! ```
//!
//! - The same `Reader` reads the whole file (`feed`, light records only) and reads one
//!   record again when the user chooses it (`reread`, [`Out::full`] is true): add the
//!   attributes, events and body only then, with [`Out::span_full`] / [`Out::log_full`].
//! - A record spread over lines (a Chunked Record) gives the lines it came from as
//!   [`Lines`]; [`chunks::Chunks`] joins Chunks that come one right after another.
//! - [`util`]: ids (hex, UUID, base64, decimal), times (epoch, RFC 3339), durations with
//!   units, `k=v` pairs, severities.
//!
//! Build for `wasm32-unknown-unknown`, then make a component with
//! `wasm-tools component new` (`plugins/build.sh` does both).

// The generated code names the runtime through this crate, so plugins need no
// `wit-bindgen` dependency of their own.
extern crate self as logapp_plugin_sdk;

pub mod chunks;
pub mod util;

#[doc(hidden)]
pub use wit_bindgen::rt as __rt;

/// The contract's generated bindings.
pub mod bindings {
    wit_bindgen::generate!({
        path: "../../wit/logapp-telemetry-0.1.0.wit",
        world: "reader-plugin",
        pub_export_macro: true,
        export_macro_name: "__export_bindings",
        default_bindings_module: "logapp_plugin_sdk::bindings",
        runtime_path: "logapp_plugin_sdk::__rt",
    });
}

use std::collections::HashMap;

use bindings::logapp::telemetry::types as wit;
pub use wit::{AttrValue, Batch, Event, Level, Lines, SpanKind, SpanPart, StatusCode};

/// A trace id: `(high, low)`, each the big-endian value of 8 of its 16 bytes.
pub type TraceId = (u64, u64);
/// Attributes, in the order given.
pub type Attrs = Vec<(String, AttrValue)>;

/// Reads one file's lines. One value lives for the whole file (it keeps Chunks waiting
/// for the next batch); reading records again makes a new one each time.
pub trait Reader: Sized + 'static {
    /// Opens on the file `file_name` (no folder; empty when reading again) with the Log
    /// Format's settings.
    fn new(file_name: &str, settings: &Settings) -> Self;

    /// Reads line `n` of the file, without its line ending. Bytes that are not UTF-8
    /// are replaced with U+FFFD.
    fn line(&mut self, n: u64, text: &str, out: &mut Out);

    /// The batch's lines are all read. `last` is true at the end of a file that is not
    /// live: drop what is still waiting, with a diagnostic. Otherwise call
    /// [`Out::hold`] with the first line still waiting.
    fn end_batch(&mut self, last: bool, out: &mut Out) {
        let _ = (last, out);
    }
}

/// The Log Format's values of the manifest's `[config]`, a JSON object.
#[derive(Debug, Clone, Default)]
pub struct Settings(serde_json::Map<String, serde_json::Value>);

impl Settings {
    /// Reads `settings`; anything but a JSON object is no settings.
    pub fn parse(settings: &str) -> Settings {
        match serde_json::from_str(settings) {
            Ok(serde_json::Value::Object(m)) => Settings(m),
            _ => Settings::default(),
        }
    }

    pub fn text(&self, key: &str, default: &str) -> String {
        self.0
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or(default)
            .to_string()
    }

    pub fn number(&self, key: &str, default: f64) -> f64 {
        self.0
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(default)
    }

    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.0
            .get(key)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(default)
    }

    /// The raw value, for settings of other shapes.
    pub fn get(&self, key: &str) -> Option<&serde_json::Value> {
        self.0.get(key)
    }
}

/// A span's light part, with its texts as `&str`: [`Out`] puts them in the string table.
#[derive(Debug, Clone)]
pub struct Span<'a> {
    pub lines: Lines,
    pub part: SpanPart,
    pub trace_id: TraceId,
    pub span_id: u64,
    pub parent: Option<u64>,
    pub name: &'a str,
    pub service: &'a str,
    pub kind: SpanKind,
    pub status: StatusCode,
    pub start_ns: Option<u64>,
    pub end_ns: Option<u64>,
}

/// What only reading a span again gives.
#[derive(Debug, Clone, Default)]
pub struct SpanDetail {
    pub status_message: String,
    pub attrs: Attrs,
    pub resource: Attrs,
    pub events: Vec<Event>,
}

/// A Log Record's light part.
#[derive(Debug, Clone)]
pub struct Log<'a> {
    pub lines: Lines,
    pub time_ns: u64,
    /// OTel severity number (1–24, 0 unset); see [`util::severity`].
    pub severity: u8,
    pub trace_id: Option<TraceId>,
    pub span_id: Option<u64>,
    pub service: &'a str,
}

/// What one batch (or reading again) gives.
#[derive(Debug, Default)]
pub struct Out {
    full: bool,
    spans: Vec<wit::LightSpan>,
    logs: Vec<wit::LightLog>,
    full_spans: Vec<wit::FullSpan>,
    full_logs: Vec<wit::FullLog>,
    strings: Vec<String>,
    index: HashMap<String, u32>,
    diags: Vec<wit::Diag>,
    held_from: Option<u64>,
}

/// The lines `first ..= first + count - 1`.
pub fn lines(first: u64, count: u32) -> Lines {
    Lines { first, count }
}

impl Out {
    fn new(full: bool) -> Out {
        Out {
            full,
            ..Out::default()
        }
    }

    /// Whether the record is being read again: the time to add attributes, events and body.
    pub fn full(&self) -> bool {
        self.full
    }

    /// Index of `s` in the batch's string table.
    pub fn intern(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.index.get(s) {
            return i;
        }
        let i = self.strings.len() as u32;
        self.strings.push(s.to_string());
        self.index.insert(s.to_string(), i);
        i
    }

    fn light_span(&mut self, s: &Span<'_>) -> wit::LightSpan {
        wit::LightSpan {
            lines: s.lines,
            part: s.part,
            trace_id: s.trace_id,
            span_id: s.span_id,
            parent: s.parent,
            name: self.intern(s.name),
            service: self.intern(s.service),
            kind: s.kind,
            status: s.status,
            start_ns: s.start_ns,
            end_ns: s.end_ns,
        }
    }

    fn light_log(&mut self, l: &Log<'_>) -> wit::LightLog {
        wit::LightLog {
            lines: l.lines,
            time_ns: l.time_ns,
            severity: l.severity,
            trace_id: l.trace_id,
            span_id: l.span_id,
            service: self.intern(l.service),
        }
    }

    /// Adds a span (its light part).
    pub fn span(&mut self, s: Span<'_>) {
        self.span_full(s, SpanDetail::default());
    }

    /// Adds a span with what reading it again gives; `detail` is dropped unless
    /// [`Out::full`] (build it only then).
    pub fn span_full(&mut self, s: Span<'_>, detail: SpanDetail) {
        let light = self.light_span(&s);
        if self.full {
            let SpanDetail {
                status_message,
                attrs,
                resource,
                events,
            } = detail;
            self.full_spans.push(wit::FullSpan {
                light,
                status_message,
                attrs,
                resource,
                events,
            });
        } else {
            self.spans.push(light);
        }
    }

    /// Adds a Log Record (its light part).
    pub fn log(&mut self, l: Log<'_>) {
        self.log_full(l, String::new(), Vec::new());
    }

    /// Adds a Log Record with its body and attributes; they are dropped unless [`Out::full`].
    pub fn log_full(&mut self, l: Log<'_>, body: String, attrs: Attrs) {
        let light = self.light_log(&l);
        if self.full {
            self.full_logs.push(wit::FullLog { light, body, attrs });
        } else {
            self.logs.push(light);
        }
    }

    /// Something could not be read: `field: reason` at `line`. The record is dropped.
    pub fn error(&mut self, field: &str, reason: &str, line: u64) {
        self.diag(field, reason, Level::Error, line);
    }

    /// Something was read with a guess or a default.
    pub fn warning(&mut self, field: &str, reason: &str, line: u64) {
        self.diag(field, reason, Level::Warning, line);
    }

    fn diag(&mut self, field: &str, reason: &str, level: Level, line: u64) {
        let (field, reason) = (self.intern(field), self.intern(reason));
        self.diags.push(wit::Diag {
            field,
            reason,
            level,
            line,
        });
    }

    /// The plugin still holds lines from `line` on, waiting for more.
    pub fn hold(&mut self, line: u64) {
        self.held_from = Some(self.held_from.map_or(line, |h| h.min(line)));
    }

    // ----- reading what was given (tests) -----

    pub fn string(&self, i: u32) -> &str {
        self.strings.get(i as usize).map_or("", String::as_str)
    }

    pub fn spans(&self) -> &[wit::LightSpan] {
        &self.spans
    }

    pub fn logs(&self) -> &[wit::LightLog] {
        &self.logs
    }

    pub fn full_spans(&self) -> &[wit::FullSpan] {
        &self.full_spans
    }

    pub fn full_logs(&self) -> &[wit::FullLog] {
        &self.full_logs
    }

    pub fn held_from(&self) -> Option<u64> {
        self.held_from
    }

    /// Every diagnostic as `(field, reason, line)`.
    pub fn diag_texts(&self) -> Vec<(&str, &str, u64)> {
        self.diags
            .iter()
            .map(|d| (self.string(d.field), self.string(d.reason), d.line))
            .collect()
    }

    fn into_batch_out(self) -> wit::BatchOut {
        wit::BatchOut {
            spans: self.spans,
            logs: self.logs,
            strings: self.strings,
            diags: self.diags,
            held_from: self.held_from,
        }
    }

    fn into_full_out(self) -> wit::FullOut {
        wit::FullOut {
            spans: self.full_spans,
            logs: self.full_logs,
            strings: self.strings,
            diags: self.diags,
        }
    }
}

/// `raw` without its `\n` or `\r\n`.
pub fn trim_eol(raw: &[u8]) -> &[u8] {
    let raw = raw.strip_suffix(b"\n").unwrap_or(raw);
    raw.strip_suffix(b"\r").unwrap_or(raw)
}

/// The batch's lines: `(line number, bytes without the line ending)`. Stops where `lens`
/// runs past `bytes`.
pub fn batch_lines<'a>(
    first_line: u64,
    bytes: &'a [u8],
    lens: &'a [u32],
) -> impl Iterator<Item = (u64, &'a [u8])> + 'a {
    let mut at = 0usize;
    lens.iter().enumerate().map_while(move |(i, &len)| {
        let raw = bytes.get(at..at.checked_add(len as usize)?)?;
        at += len as usize;
        Some((first_line + i as u64, trim_eol(raw)))
    })
}

/// Feeds lines `first_line ..` to `reader` into `out`, then ends the batch.
pub fn read_lines<R: Reader>(
    reader: &mut R,
    first_line: u64,
    bytes: &[u8],
    lens: &[u32],
    last: bool,
    out: &mut Out,
) {
    for (n, raw) in batch_lines(first_line, bytes, lens) {
        match std::str::from_utf8(raw) {
            Ok(text) => reader.line(n, text, out),
            Err(_) => reader.line(n, &String::from_utf8_lossy(raw), out),
        }
    }
    reader.end_batch(last, out);
}

// ----- what `export_reader!` calls -----

#[doc(hidden)]
pub fn __open<R: Reader>(file_name: &str, settings: &str) -> R {
    R::new(file_name, &Settings::parse(settings))
}

#[doc(hidden)]
pub fn __feed<R: Reader>(reader: &mut R, batch: &Batch, last: bool) -> wit::BatchOut {
    let mut out = Out::new(false);
    read_lines(
        reader,
        batch.first_line,
        &batch.bytes,
        &batch.lens,
        last,
        &mut out,
    );
    out.into_batch_out()
}

#[doc(hidden)]
pub fn __reread<R: Reader>(batch: &Batch, settings: &str) -> wit::FullOut {
    let mut reader = R::new("", &Settings::parse(settings));
    let mut out = Out::new(true);
    read_lines(
        &mut reader,
        batch.first_line,
        &batch.bytes,
        &batch.lens,
        true,
        &mut out,
    );
    out.into_full_out()
}

/// Exports `$reader` (a type implementing [`Reader`]) as the plugin's
/// `logapp:telemetry/reader`. Once per plugin crate.
#[macro_export]
macro_rules! export_reader {
    ($reader:ty) => {
        const _: () = {
            struct __Plugin;
            struct __Session(::core::cell::RefCell<$reader>);

            impl $crate::bindings::exports::logapp::telemetry::reader::GuestSession for __Session {
                fn new(file_name: ::std::string::String, settings: ::std::string::String) -> Self {
                    __Session(::core::cell::RefCell::new($crate::__open::<$reader>(
                        &file_name, &settings,
                    )))
                }

                fn feed(
                    &self,
                    batch: $crate::Batch,
                    last: bool,
                ) -> $crate::bindings::logapp::telemetry::types::BatchOut {
                    $crate::__feed(&mut *self.0.borrow_mut(), &batch, last)
                }
            }

            impl $crate::bindings::exports::logapp::telemetry::reader::Guest for __Plugin {
                type Session = __Session;

                fn reread(
                    batch: $crate::Batch,
                    settings: ::std::string::String,
                ) -> $crate::bindings::logapp::telemetry::types::FullOut {
                    $crate::__reread::<$reader>(&batch, &settings)
                }
    }

            $crate::bindings::__export_bindings!(__Plugin with_types_in $crate::bindings);
        };
    };
}

/// Running a [`Reader`] natively, for a plugin's own tests (`cargo test`).
pub mod testing {
    use super::{Out, Reader, Settings, read_lines};

    /// `text`'s lines as a batch: bytes and each line's length with its `\n`.
    pub fn batch_of(text: &str) -> (Vec<u8>, Vec<u32>) {
        let mut lens = Vec::new();
        let mut at = 0;
        let bytes = text.as_bytes();
        while at < bytes.len() {
            let end = bytes[at..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(bytes.len(), |p| at + p + 1);
            lens.push((end - at) as u32);
            at = end;
        }
        (bytes.to_vec(), lens)
    }

    /// Opens a reader as the app does for a file.
    pub fn open<R: Reader>(settings: &str) -> R {
        R::new("test.log", &Settings::parse(settings))
    }

    /// Feeds `text` as lines `first_line ..` (one batch).
    pub fn feed<R: Reader>(reader: &mut R, first_line: u64, text: &str, last: bool) -> Out {
        let (bytes, lens) = batch_of(text);
        let mut out = Out::new(false);
        read_lines(reader, first_line, &bytes, &lens, last, &mut out);
        out
    }

    /// Reads `text` (lines `first_line ..`) again whole, as when a record is chosen.
    pub fn reread<R: Reader>(settings: &str, first_line: u64, text: &str) -> Out {
        let (bytes, lens) = batch_of(text);
        let mut reader = R::new("", &Settings::parse(settings));
        let mut out = Out::new(true);
        read_lines(&mut reader, first_line, &bytes, &lens, true, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_lines() {
        let bytes = b"a\r\nbb\n\nccc";
        let got: Vec<(u64, &[u8])> = batch_lines(10, bytes, &[3, 3, 1, 3]).collect();
        assert_eq!(
            got,
            [
                (10, &b"a"[..]),
                (11, &b"bb"[..]),
                (12, &b""[..]),
                (13, &b"ccc"[..])
            ]
        );
        // Lengths past the bytes stop the lines.
        assert_eq!(batch_lines(0, b"ab\n", &[3, 5]).count(), 1);
    }

    #[test]
    fn interns_once() {
        let mut out = Out::default();
        assert_eq!(out.intern("GET"), 0);
        assert_eq!(out.intern("POST"), 1);
        assert_eq!(out.intern("GET"), 0);
        out.error("trace id", "not hex", 4);
        assert_eq!(out.diag_texts(), [("trace id", "not hex", 4)]);
    }
}
