//! The logcat Reader Plugin of the spike, as a WASM component.

wit_bindgen::generate!({ path: "../wit", world: "reader-plugin" });

mod logic;

use exports::logapp::telemetry::reader::{Guest, GuestSession};
use logapp::telemetry::types::{
    Attr, Batch, BatchOut, Diag, FullOut, FullSpan, Level, LightLog, LightSpan, Line, Lines, SpanKind, SpanPart, StatusCode,
};
use std::cell::RefCell;

struct Plugin;

struct Session(RefCell<logic::Reader>);

impl GuestSession for Session {
    fn new(_file_name: String, settings: String) -> Self {
        Session(RefCell::new(logic::Reader::new(&settings, false)))
    }

    fn feed(&self, batch: Batch, last: bool) -> BatchOut {
        let out = self.0.borrow_mut().feed_bytes(batch.first_line, &batch.bytes, &batch.lens, last);
        batch_out(out)
    }

    fn feed_lines(&self, lines: Vec<Line>, last: bool) -> BatchOut {
        let out = self.0.borrow_mut().feed_lines(lines.iter().map(|l| (l.line, l.text.as_str())), last);
        batch_out(out)
    }
}

impl Guest for Plugin {
    type Session = Session;

    fn reread(batch: Batch, settings: String) -> FullOut {
        let out = logic::Reader::new(&settings, true).feed_bytes(batch.first_line, &batch.bytes, &batch.lens, true);
        FullOut {
            spans: out
                .spans
                .into_iter()
                .map(|s| {
                    let attrs = s.attrs.iter().map(|(k, v)| Attr { key: k.clone(), value: v.clone() }).collect();
                    FullSpan { light: light_span(s), attrs }
                })
                .collect(),
            logs: out.logs.into_iter().map(light_log).collect(),
            strings: out.strings,
            diags: out.diags.into_iter().map(diag).collect(),
        }
    }
}

fn batch_out(out: logic::Out) -> BatchOut {
    BatchOut {
        spans: out.spans.into_iter().map(light_span).collect(),
        logs: out.logs.into_iter().map(light_log).collect(),
        strings: out.strings,
        diags: out.diags.into_iter().map(diag).collect(),
        held_from: out.held_from,
    }
}

fn light_span(s: logic::LightSpan) -> LightSpan {
    LightSpan {
        lines: Lines { first: s.first, count: s.count },
        part: SpanPart::Whole,
        trace_id: s.trace,
        span_id: s.span,
        parent: s.parent,
        name: s.name,
        service: s.service,
        kind: match s.kind {
            2 => SpanKind::Server,
            3 => SpanKind::Client,
            1 => SpanKind::Internal,
            _ => SpanKind::Unspecified,
        },
        status: match s.status {
            2 => StatusCode::Error,
            1 => StatusCode::Ok,
            _ => StatusCode::Unset,
        },
        start_ns: s.start_ns,
        end_ns: s.end_ns,
    }
}

fn light_log(l: logic::LightLog) -> LightLog {
    LightLog {
        lines: Lines { first: l.first, count: l.count },
        time_ns: l.time_ns,
        severity: l.severity,
        trace_id: l.trace,
        span_id: l.span,
        service: l.service,
    }
}

fn diag(d: logic::Diag) -> Diag {
    Diag { field: d.field, reason: d.reason, level: if d.error { Level::Error } else { Level::Warning }, line: d.line }
}

export!(Plugin);
