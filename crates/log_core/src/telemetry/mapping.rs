//! The Telemetry Mapping of a Log Format: what kind of record a line is, and
//! where each OTel field of it comes from, through which converter. A pure
//! function of one line: joining lines is the Assembler's.

use super::convert::*;
use super::diag::DiagHit;
use super::model::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A Log Format's telemetry: the OTLP reader built in, a Reader Plugin
/// (ADR-0037), or a mapping of its columns (retired: removed in task group 12
/// of change `reader-plugins`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TelemetrySpec {
    Otlp,
    Plugin(PluginRef),
    Columns(ColumnsSpec),
}

/// The Reader Plugin a Log Format names, and the values it gives the plugin's
/// settings (`[config]` of its manifest; a key not set takes the default).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PluginRef {
    pub name: String,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub settings: serde_json::Map<String, Value>,
}

// JSON values of settings are never NaN, so equality is total.
impl Eq for PluginRef {}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ColumnsSpec {
    /// In order: the first whose condition holds says what the line is; none: Skip.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Where the fields of a span (whole, start or end part) come from.
    #[serde(default)]
    pub span: Vec<Binding>,
    /// Where the fields of a log record come from.
    #[serde(default)]
    pub log: Vec<Binding>,
    /// Words of the logs turned into the words the enum tables know (`fail` → `error`).
    #[serde(default)]
    pub enums: Vec<EnumOverride>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Span,
    SpanStart,
    SpanEnd,
    Log,
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// None: always holds.
    #[serde(default)]
    pub when: Option<Cond>,
    pub record: RecordKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cond {
    pub column: String,
    pub op: CondOp,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CondOp {
    Eq,
    Contains,
    /// `*` any text, `?` one character.
    Glob,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    TraceId,
    SpanId,
    ParentSpanId,
    Name,
    Kind,
    Start,
    End,
    Duration,
    StatusCode,
    StatusMessage,
    Service,
    Attributes,
    Time,
    Severity,
    Body,
}

impl Target {
    /// How the field is named in diagnostics and the editor.
    pub fn label(self) -> &'static str {
        match self {
            Target::TraceId => "trace id",
            Target::SpanId => "span id",
            Target::ParentSpanId => "parent span id",
            Target::Name => "name",
            Target::Kind => "kind",
            Target::Start => "start",
            Target::End => "end",
            Target::Duration => "duration",
            Target::StatusCode => "status",
            Target::StatusMessage => "status message",
            Target::Service => "service",
            Target::Attributes => "attributes",
            Target::Time => "time",
            Target::Severity => "severity",
            Target::Body => "body",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum Source {
    Column { name: String },
    /// A value inside the JSON text of a column: `path` is dot separated.
    Json { column: String, path: String },
    Const { value: String },
    SourceFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "as", rename_all = "snake_case")]
pub enum Convert {
    Id,
    Time {
        #[serde(default)]
        unit: Option<TimeUnit>,
    },
    Duration {
        #[serde(default)]
        unit: Option<TimeUnit>,
    },
    Enum,
    Kv,
    Json,
    Text,
    Number,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub target: Target,
    pub source: Source,
    pub convert: Convert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnumField {
    Kind,
    Status,
    Severity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumOverride {
    pub field: EnumField,
    pub from: String,
    pub to: String,
}

/// One line as the Log Format split it.
pub struct LineInput<'a> {
    /// (column, value) pairs.
    pub columns: &'a [(&'a str, &'a str)],
    /// The Continuation Lines after it: part of its record.
    pub continuation: &'a [&'a str],
    pub source_file: &'a str,
    pub src: Src,
}

impl LineInput<'_> {
    fn column(&self, name: &str) -> Option<&str> {
        self.columns.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
    }
}

/// What a line maps to: full records. The mapping goes in group 12 of
/// change `reader-plugins`; until then its records reach the Assembler as a
/// `ReadOut` like every reader's (`ReadOutBuilder::push_full`).
pub type MapOut = FullOut;

/// What kind of record the line is.
pub fn classify(spec: &ColumnsSpec, line: &LineInput) -> RecordKind {
    spec.rules
        .iter()
        .find(|r| match &r.when {
            None => true,
            Some(c) => line.column(&c.column).is_some_and(|v| match c.op {
                CondOp::Eq => v == c.value,
                CondOp::Contains => v.contains(&c.value),
                CondOp::Glob => glob_match(&c.value, v),
            }),
        })
        .map_or(RecordKind::Skip, |r| r.record)
}

/// `*` and `?` wildcards, the whole text.
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// The records of one line and what went wrong reading it.
pub fn map_line(spec: &ColumnsSpec, line: &LineInput) -> MapOut {
    match classify(spec, line) {
        RecordKind::Skip => MapOut::default(),
        RecordKind::Log => map_log(spec, line),
        k => map_span(spec, line, k),
    }
}

/// The text a source gives on this line; `Ok(None)` when it is absent or blank.
fn read_source(line: &LineInput, source: &Source) -> Result<Option<String>, Reason> {
    let text = match source {
        Source::Column { name } => line.column(name).map(str::to_string),
        Source::Json { column, path } => match line.column(column) {
            None => None,
            Some(raw) if raw.trim().is_empty() => None,
            Some(raw) => {
                let v: Value = serde_json::from_str(raw.trim()).map_err(|_| Reason::NotJson)?;
                path.split('.').try_fold(&v, |v, k| v.get(k)).and_then(|v| match v {
                    Value::Null => None,
                    Value::String(s) => Some(s.clone()),
                    other => Some(other.to_string()),
                })
            }
        },
        Source::Const { value } => Some(value.clone()),
        Source::SourceFile => Some(line.source_file.to_string()),
    };
    Ok(text.filter(|t| !t.trim().is_empty()))
}

/// Reads fields of one line, gathering diagnostics.
struct Reader<'a, 'l> {
    line: &'a LineInput<'l>,
    bindings: &'a [Binding],
    enums: &'a [EnumOverride],
    hits: Vec<DiagHit>,
}

impl<'a, 'l> Reader<'a, 'l> {
    fn binding(&self, t: Target) -> Option<&'a Binding> {
        self.bindings.iter().find(|b| b.target == t)
    }

    /// The text of the field: its binding, else the column `default` names.
    fn text(&mut self, t: Target, default: Option<&str>) -> Option<(String, Convert)> {
        let read = match self.binding(t) {
            Some(b) => read_source(self.line, &b.source).map(|o| o.map(|s| (s, b.convert))),
            None => Ok(default.and_then(|c| self.line.column(c)).filter(|s| !s.trim().is_empty()).map(|s| (s.to_string(), Convert::Text))),
        };
        match read {
            Ok(v) => v,
            Err(r) => {
                self.hits.push(DiagHit::error(t.label(), r, self.line.src));
                None
            }
        }
    }

    fn error(&mut self, t: Target, r: Reason) {
        self.hits.push(DiagHit::error(t.label(), r, self.line.src));
    }

    fn overrides(&self, f: EnumField) -> Vec<(String, String)> {
        self.enums.iter().filter(|e| e.field == f).map(|e| (e.from.clone(), e.to.clone())).collect()
    }

    /// An id field; `Err(())` when there was text but it was no id (already reported).
    fn id(&mut self, t: Target, len: usize) -> Result<Option<Vec<u8>>, ()> {
        let Some((text, _)) = self.text(t, None) else { return Ok(None) };
        match parse_id(&text, len) {
            Ok(Some(id)) => {
                if id.base64 {
                    self.hits.push(DiagHit::warning(t.label(), Reason::Base64Id, self.line.src));
                }
                Ok(Some(id.bytes))
            }
            Ok(None) => Ok(None),
            Err(r) => {
                self.error(t, r);
                Err(())
            }
        }
    }

    fn time(&mut self, t: Target, default: Option<&str>) -> Result<Option<u64>, ()> {
        let Some((text, conv)) = self.text(t, default) else { return Ok(None) };
        let parsed = match conv {
            Convert::Duration { unit } => parse_duration(&text, unit),
            Convert::Time { unit } => parse_time(&text, unit),
            _ if t == Target::Duration => parse_duration(&text, None),
            _ => parse_time(&text, None),
        };
        parsed.map(Some).map_err(|r| self.error(t, r))
    }

    fn attrs(&mut self) -> Attrs {
        let mut out = Attrs::new();
        for b in self.bindings.iter().filter(|b| b.target == Target::Attributes) {
            let text = match read_source(self.line, &b.source) {
                Ok(Some(t)) => t,
                Ok(None) => continue,
                Err(r) => {
                    self.error(Target::Attributes, r);
                    continue;
                }
            };
            let parsed = match b.convert {
                Convert::Json => parse_json_attrs(&text),
                Convert::Kv => parse_kv(&text),
                // A single value: named after its source.
                Convert::Number => parse_number(&text).map(|v| vec![(source_name(&b.source), v)]),
                _ => Ok(vec![(source_name(&b.source), AttrValue::Str(text))]),
            };
            match parsed {
                Ok(a) => out.extend(a),
                Err(r) => self.error(Target::Attributes, r),
            }
        }
        out
    }
}

fn source_name(s: &Source) -> String {
    match s {
        Source::Column { name } => name.clone(),
        Source::Json { path, .. } => path.clone(),
        Source::Const { .. } => "value".into(),
        Source::SourceFile => "source.file".into(),
    }
}

fn map_span(spec: &ColumnsSpec, line: &LineInput, kind: RecordKind) -> MapOut {
    let mut r = Reader { line, bindings: &spec.span, enums: &spec.enums, hits: Vec::new() };
    let mut ok = true;
    let mut rec = SpanRec { src: line.src, ..Default::default() };

    match r.id(Target::TraceId, 16) {
        Ok(Some(b)) => rec.trace_id = TraceId::from_slice(&b),
        Ok(None) => {
            r.error(Target::TraceId, Reason::Missing);
            ok = false;
        }
        Err(()) => ok = false,
    }
    match r.id(Target::SpanId, 8) {
        Ok(Some(b)) => rec.span_id = SpanId::from_slice(&b),
        Ok(None) => {
            r.error(Target::SpanId, Reason::Missing);
            ok = false;
        }
        Err(()) => ok = false,
    }
    if let Ok(Some(b)) = r.id(Target::ParentSpanId, 8) {
        rec.parent = SpanId::from_slice(&b);
    }
    match r.text(Target::Name, None) {
        Some((n, _)) => rec.name = n,
        None if kind == RecordKind::Span => {
            r.error(Target::Name, Reason::Missing);
            ok = false;
        }
        None => {}
    }
    if let Some((k, _)) = r.text(Target::Kind, None) {
        let ov = r.overrides(EnumField::Kind);
        match parse_kind(&k, &ov) {
            Ok(v) => rec.kind = v,
            Err(e) => r.error(Target::Kind, e),
        }
    }
    if let Some((s, _)) = r.text(Target::StatusCode, None) {
        let ov = r.overrides(EnumField::Status);
        match parse_status(&s, &ov) {
            Ok(v) => rec.status = v,
            Err(e) => r.error(Target::StatusCode, e),
        }
    }
    rec.status_message = r.text(Target::StatusMessage, None).map(|t| t.0).unwrap_or_default();
    rec.service = r.text(Target::Service, None).map(|t| t.0).unwrap_or_else(|| UNKNOWN_SERVICE.into());
    rec.attrs = r.attrs();

    // Times: any two of start, end and duration give the third.
    let start = r.time(Target::Start, None);
    let end = r.time(Target::End, None);
    let dur = r.time(Target::Duration, None);
    let (start, end, dur) = (start.ok().flatten(), end.ok().flatten(), dur.ok().flatten());
    let (start, end) = match (start, end, dur) {
        (Some(s), Some(e), Some(d)) => {
            if e.abs_diff(s).abs_diff(d) > 1_000_000 {
                r.hits.push(DiagHit::warning(Target::Duration.label(), Reason::DurationMismatch, line.src));
            }
            (Some(s), Some(e))
        }
        (Some(s), None, Some(d)) => (Some(s), Some(s + d)),
        (None, Some(e), Some(d)) => (Some(e.saturating_sub(d)), Some(e)),
        (s, e, _) => (s, e),
    };
    let need_start = matches!(kind, RecordKind::Span | RecordKind::SpanStart);
    let need_end = matches!(kind, RecordKind::Span | RecordKind::SpanEnd);
    if need_start && start.is_none() {
        r.error(Target::Start, Reason::Missing);
        ok = false;
    }
    if need_end && end.is_none() {
        r.error(Target::End, Reason::Missing);
        ok = false;
    }
    if let (Some(s), Some(e)) = (start, end) {
        if e < s {
            r.hits.push(DiagHit::warning(Target::End.label(), Reason::EndBeforeStart, line.src));
        }
    }
    rec.start_ns = start;
    rec.end_ns = end;

    let mut out = MapOut { records: Vec::new(), hits: r.hits };
    if ok {
        out.records.push(match kind {
            RecordKind::SpanStart => Record::SpanStart(rec),
            RecordKind::SpanEnd => Record::SpanEnd(rec),
            _ => Record::Span(rec),
        });
    }
    out
}

fn map_log(spec: &ColumnsSpec, line: &LineInput) -> MapOut {
    let mut r = Reader { line, bindings: &spec.log, enums: &spec.enums, hits: Vec::new() };
    let mut ok = true;
    let mut rec = LogRec { src: line.src, ..Default::default() };

    match r.time(Target::Time, Some("timestamp")) {
        Ok(Some(t)) => rec.time_ns = t,
        Ok(None) => {
            r.error(Target::Time, Reason::Missing);
            ok = false;
        }
        Err(()) => ok = false,
    }
    match r.text(Target::Body, Some("message")) {
        Some((b, _)) => {
            rec.body = b;
            for c in line.continuation {
                rec.body.push('\n');
                rec.body.push_str(c);
            }
        }
        None => {
            r.error(Target::Body, Reason::Missing);
            ok = false;
        }
    }
    if let Some((s, _)) = r.text(Target::Severity, Some("level")) {
        let ov = r.overrides(EnumField::Severity);
        match parse_severity(&s, &ov) {
            Ok(v) => rec.severity = v,
            Err(e) => r.error(Target::Severity, e),
        }
        rec.severity_text = s;
    }
    if let Ok(Some(b)) = r.id(Target::TraceId, 16) {
        rec.trace_id = TraceId::from_slice(&b);
    }
    if let Ok(Some(b)) = r.id(Target::SpanId, 8) {
        rec.span_id = SpanId::from_slice(&b);
    }
    rec.service = r.text(Target::Service, None).map(|t| t.0).unwrap_or_else(|| UNKNOWN_SERVICE.into());
    rec.attrs = r.attrs();

    let mut out = MapOut { records: Vec::new(), hits: r.hits };
    if ok {
        out.records.push(Record::Log(rec));
    }
    out
}
