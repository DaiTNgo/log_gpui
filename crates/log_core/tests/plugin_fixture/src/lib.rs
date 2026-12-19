//! The Reader Plugin of `tests/reader_plugin.rs`. Lines:
//!
//! ```text
//! span <trace 32 hex> <span 16 hex> <name>
//! chunk <span 16 hex> [i/n] <piece of the name>     (trace 1, joined across batches)
//! log <trace 32 hex> <text>
//! ```
//!
//! Setting `mode`: `loop` runs forever, `memory` asks for 200 MB, `panic` panics,
//! `bad-lines` gives spans on lines far after the batch.

use logapp_plugin_sdk::chunks::{Chunks, mark};
use logapp_plugin_sdk::util::{hex_span_id, hex_trace_id};
use logapp_plugin_sdk::{
    AttrValue, Lines, Log, Out, Reader, Settings, Span, SpanDetail, SpanKind, SpanPart, StatusCode,
};

pub struct Fixture {
    mode: String,
    chunks: Chunks,
}

logapp_plugin_sdk::export_reader!(Fixture);

fn span<'a>(lines: Lines, trace_id: (u64, u64), span_id: u64, name: &'a str) -> Span<'a> {
    Span {
        lines,
        part: SpanPart::Whole,
        trace_id,
        span_id,
        parent: None,
        name,
        service: "fixture",
        kind: SpanKind::Internal,
        status: StatusCode::Ok,
        start_ns: Some(1_000),
        end_ns: Some(2_000),
    }
}

impl Reader for Fixture {
    fn new(_file_name: &str, settings: &Settings) -> Self {
        Fixture {
            mode: settings.text("mode", ""),
            chunks: Chunks::new(),
        }
    }

    fn line(&mut self, n: u64, text: &str, out: &mut Out) {
        match self.mode.as_str() {
            "loop" => loop {
                std::hint::spin_loop();
            },
            "memory" => {
                let big = vec![1u8; 200 << 20];
                std::hint::black_box(&big);
            }
            "panic" => panic!("fixture panics"),
            _ => {}
        }
        let mut words = text.splitn(4, ' ');
        match words.next() {
            Some("span") => {
                let (Some(t), Some(s)) = (
                    words.next().and_then(hex_trace_id),
                    words.next().and_then(hex_span_id),
                ) else {
                    return out.error("span", "bad ids", n);
                };
                let name = words.next().unwrap_or("");
                let first = if self.mode == "bad-lines" {
                    n + 100_000
                } else {
                    n
                };
                let sp = span(Lines { first, count: 1 }, t, s, name);
                if out.full() {
                    let detail = SpanDetail {
                        attrs: vec![("line".into(), AttrValue::Int(n as i64))],
                        ..SpanDetail::default()
                    };
                    out.span_full(sp, detail);
                } else {
                    out.span(sp);
                }
            }
            Some("chunk") => {
                let Some(s) = words.next().and_then(hex_span_id) else {
                    return out.error("chunk", "bad id", n);
                };
                let Some((i, total)) = words.next().and_then(mark) else {
                    return out.error("chunk", "no [i/n]", n);
                };
                let piece = words.next().unwrap_or("");
                if let Some(whole) = self.chunks.push(s, n, i, total, piece, out) {
                    let (lines, name) = (whole.lines, whole.text.to_string());
                    out.span(span(lines, (0, 1), s, &name));
                }
            }
            Some("log") => {
                let Some(t) = words.next().and_then(hex_trace_id) else {
                    return out.error("log", "bad id", n);
                };
                let body: Vec<&str> = words.collect();
                let log = Log {
                    lines: Lines { first: n, count: 1 },
                    time_ns: 5,
                    severity: 9,
                    trace_id: Some(t),
                    span_id: None,
                    service: "fixture",
                };
                if out.full() {
                    out.log_full(log, body.join(" "), Vec::new());
                } else {
                    out.log(log);
                }
            }
            _ => {}
        }
    }

    fn end_batch(&mut self, last: bool, out: &mut Out) {
        self.chunks.end_batch(last, out);
    }
}
