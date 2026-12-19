//! A plugin's records as the Telemetry Model takes them (task group 7): the light
//! records of a batch become a [`ReadOut`] for the Assembler, the records read again
//! whole become the model's [`Record`]s.

use super::{AttrValue as PAttr, FullOut as PFull, Level as PLevel, PluginDiag, PluginLog, PluginOut, PluginSpan};
use super::{SpanKind as PKind, SpanPart as PPart, StatusCode as PStatus};
use crate::telemetry::convert::Reason;
use crate::telemetry::diag::{DiagHit, Level, field_label};
use crate::telemetry::model::{
    AttrValue, Attrs, Event, FullOut, LightLog, LightSpan, Lines, LogRec, ReadDiag, ReadOut, Record, Severity, SpanId, SpanKind,
    SpanPart, SpanRec, Src, StatusCode, TraceId,
};

fn lines(l: super::Lines) -> Lines {
    Lines { first: l.first, count: l.count }
}

fn kind(k: PKind) -> SpanKind {
    match k {
        PKind::Unspecified => SpanKind::Unspecified,
        PKind::Internal => SpanKind::Internal,
        PKind::Server => SpanKind::Server,
        PKind::Client => SpanKind::Client,
        PKind::Producer => SpanKind::Producer,
        PKind::Consumer => SpanKind::Consumer,
    }
}

fn status(s: PStatus) -> StatusCode {
    match s {
        PStatus::Unset => StatusCode::Unset,
        PStatus::Ok => StatusCode::Ok,
        PStatus::Error => StatusCode::Error,
    }
}

fn part(p: PPart) -> SpanPart {
    match p {
        PPart::Whole => SpanPart::Whole,
        PPart::Start => SpanPart::Start,
        PPart::End => SpanPart::End,
    }
}

fn level(l: PLevel) -> Level {
    match l {
        PLevel::Error => Level::Error,
        PLevel::Warning => Level::Warning,
    }
}

fn light_span(s: &PluginSpan) -> LightSpan {
    LightSpan {
        lines: lines(s.lines),
        part: part(s.part),
        trace_id: TraceId(s.trace_id),
        span_id: SpanId(s.span_id),
        parent: s.parent.map(SpanId),
        name: s.name,
        service: s.service,
        kind: kind(s.kind),
        status: status(s.status),
        start_ns: s.start_ns,
        end_ns: s.end_ns,
    }
}

fn light_log(l: &PluginLog) -> LightLog {
    LightLog {
        lines: lines(l.lines),
        time_ns: l.time_ns,
        severity: Severity(l.severity),
        trace_id: l.trace_id.map(TraceId),
        span_id: l.span_id.map(SpanId),
        service: l.service,
    }
}

/// A plugin's diagnostic: its field as diagnostics keep field names, its reason as the
/// plugin wrote it.
fn diag(d: &PluginDiag, text: impl Fn(u32) -> String) -> ReadDiag {
    ReadDiag { field: field_label(&text(d.field)), reason: Reason::Said(text(d.reason)), level: level(d.level), line: d.line }
}

/// The batch as the Assembler takes it (the string table stays the plugin's: the
/// records' numbers index it unchanged).
pub fn read_out(out: PluginOut) -> ReadOut {
    let diags = out.diags.iter().map(|d| diag(d, |i| out.string(i).to_string())).collect();
    ReadOut {
        spans: out.spans.iter().map(light_span).collect(),
        logs: out.logs.iter().map(light_log).collect(),
        diags,
        held_from: out.held_from,
        strings: out.strings,
    }
}

fn attr(v: PAttr) -> AttrValue {
    match v {
        PAttr::Str(s) => AttrValue::Str(s),
        PAttr::Int(n) => AttrValue::Int(n),
        PAttr::Float(f) => AttrValue::Double(f),
        PAttr::Bool(b) => AttrValue::Bool(b),
    }
}

fn attrs(a: super::Attrs) -> Attrs {
    a.into_iter().map(|(k, v)| (k, attr(v))).collect()
}

/// Records read again whole, as the model's records of file `file`. A span's `src` is
/// its first line.
pub fn full_out(out: PFull, file: u32) -> FullOut {
    let text = |i: u32| out.string(i).to_string();
    let mut records = Vec::new();
    for s in &out.spans {
        let l = &s.light;
        let rec = SpanRec {
            trace_id: Some(TraceId(l.trace_id)),
            span_id: Some(SpanId(l.span_id)),
            parent: l.parent.map(SpanId),
            name: text(l.name),
            kind: kind(l.kind),
            start_ns: l.start_ns,
            end_ns: l.end_ns,
            status: status(l.status),
            status_message: s.status_message.clone(),
            service: text(l.service),
            scope: String::new(),
            attrs: attrs(s.attrs.clone()),
            resource: attrs(s.resource.clone()),
            events: s.events.iter().map(|e| Event { time_ns: e.time_ns, name: e.name.clone(), attrs: attrs(e.attrs.clone()) }).collect(),
            links: Vec::new(),
            src: Src { file, line: l.lines.first },
        };
        records.push(match l.part {
            PPart::Whole => Record::Span(rec),
            PPart::Start => Record::SpanStart(rec),
            PPart::End => Record::SpanEnd(rec),
        });
    }
    for g in &out.logs {
        let l = &g.light;
        records.push(Record::Log(LogRec {
            time_ns: l.time_ns,
            severity: Severity(l.severity),
            severity_text: String::new(),
            body: g.body.clone(),
            trace_id: l.trace_id.map(TraceId),
            span_id: l.span_id.map(SpanId),
            service: text(l.service),
            attrs: attrs(g.attrs.clone()),
            resource: Vec::new(),
            src: Src { file, line: l.lines.first },
        }));
    }
    let hits = out.diags.iter().map(|d| diag(d, text).hit(file)).collect::<Vec<DiagHit>>();
    FullOut { records, hits }
}
