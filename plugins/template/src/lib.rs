//! A Reader Plugin template: spans written as one line each,
//! `… span trace=<hex> span=<hex> [parent=<hex>] name="<text>" start=<time> dur=<12ms>`.
//! See README.md for building and installing.

use logapp_plugin_sdk::util::{duration_ns, hex_span_id, hex_trace_id, kv_pairs, time_ns};
use logapp_plugin_sdk::{
    AttrValue, Lines, Out, Reader, Settings, Span, SpanDetail, SpanKind, SpanPart, StatusCode,
};

pub struct MyReader {
    /// The word that starts span lines (setting `marker`).
    marker: String,
    service: String,
}

logapp_plugin_sdk::export_reader!(MyReader);

impl Reader for MyReader {
    fn new(_file_name: &str, settings: &Settings) -> Self {
        MyReader {
            marker: settings.text("marker", "span"),
            service: settings.text("service", "my-service"),
        }
    }

    fn line(&mut self, n: u64, text: &str, out: &mut Out) {
        // Find ` <marker> ` and read the `k=v` pairs after it.
        let needle = format!(" {} ", self.marker);
        let Some(at) = text.find(&needle) else { return };
        let rest = &text[at + needle.len()..];

        let (mut trace, mut span, mut parent, mut name, mut start, mut dur) =
            (None, None, None, String::new(), None, None);
        let mut others = Vec::new();
        for (k, v) in kv_pairs(rest) {
            match k {
                "trace" => trace = Some(hex_trace_id(&v).ok_or("not 32 hex digits")),
                "span" => span = Some(hex_span_id(&v).ok_or("not 16 hex digits")),
                "parent" => parent = hex_span_id(&v),
                "name" => name = v.into_owned(),
                "start" => start = Some(time_ns(&v).ok_or("not a time")),
                "dur" => dur = Some(duration_ns(&v).ok_or("not a duration like 12ms")),
                _ => others.push((k.to_string(), AttrValue::Str(v.into_owned()))),
            }
        }
        // A missing or unreadable field drops the span, with a diagnostic.
        let (Some(trace_id), Some(span_id), Some(start_ns), Some(dur)) = (
            field(trace, "trace", n, out),
            field(span, "span", n, out),
            field(start, "start", n, out),
            field(dur, "dur", n, out),
        ) else {
            return;
        };

        let s = Span {
            lines: Lines { first: n, count: 1 },
            part: SpanPart::Whole,
            trace_id,
            span_id,
            parent,
            name: &name,
            service: &self.service,
            kind: SpanKind::Internal,
            status: StatusCode::Unset,
            start_ns: Some(start_ns),
            end_ns: Some(start_ns + dur),
        };
        if out.full() {
            // Only when the user chose this span: the other pairs as attributes.
            out.span_full(
                s,
                SpanDetail {
                    attrs: others,
                    ..SpanDetail::default()
                },
            );
        } else {
            out.span(s);
        }
    }
}

/// The value of a field, or a diagnostic saying why there is none.
fn field<T>(v: Option<Result<T, &str>>, name: &str, n: u64, out: &mut Out) -> Option<T> {
    match v {
        Some(Ok(v)) => Some(v),
        Some(Err(reason)) => {
            out.error(name, reason, n);
            None
        }
        None => {
            out.error(name, "missing", n);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use logapp_plugin_sdk::testing::{feed, open};

    #[test]
    fn reads_a_span() {
        let line = r#"2026-12-19T10:00:00Z span trace=0af7651916cd43dd8448eb211c80319c span=b7ad6b7169203331 name="GET /orders" start=2026-12-19T10:00:00Z dur=12ms user=ann"#;
        let out = feed(
            &mut open::<MyReader>("{}"),
            0,
            &format!("{line}\nnoise\n"),
            true,
        );
        assert!(out.diag_texts().is_empty(), "{:?}", out.diag_texts());
        assert_eq!(out.spans().len(), 1);
        assert_eq!(out.string(out.spans()[0].name), "GET /orders");
    }

    #[test]
    fn says_what_is_missing() {
        let line = "x span trace=0af7651916cd43dd8448eb211c80319c span=zz name=a start=0 dur=1s";
        let out = feed(&mut open::<MyReader>("{}"), 4, &format!("{line}\n"), true);
        assert!(out.spans().is_empty());
        assert_eq!(out.diag_texts(), [("span", "not 16 hex digits", 4)]);
    }
}
