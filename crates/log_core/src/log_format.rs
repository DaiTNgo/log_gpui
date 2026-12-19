//! Log Formats: a named template that describes a whole line with Format
//! Tokens (`%{IP:client}`), compiled to a regex. The fields `timestamp`,
//! `level`, `module` and `message` fill the fixed columns; every other field
//! is a Field Column, in template order. A line the format does not match is
//! read by Auto-detect (rule 39). Log Formats are a library of the app, like
//! Servers; which one a Log Space or Source File uses belongs to the Project.

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

/// The fields that fill fixed columns rather than Field Columns.
pub const FIXED_FIELDS: [&str; 4] = ["timestamp", "level", "module", "message"];

/// The Format Tokens and the regex each stands for.
pub const TOKENS: [(&str, &str); 12] = [
    ("TIMESTAMP", TIMESTAMP_RE),
    ("LEVEL", r"(?i:trace|debug|info|notice|warn(?:ing)?|error|err|crit(?:ical)?|fatal|severe|[VDIWEF])"),
    ("WORD", r"\w+"),
    ("NOTSPACE", r"\S+"),
    ("INT", r"[+-]?\d+"),
    ("NUMBER", r"[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?"),
    ("IP", r"(?:\d{1,3}(?:\.\d{1,3}){3}|[0-9A-Fa-f]*:[0-9A-Fa-f:.]+)"),
    ("UUID", r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}"),
    ("HEX", r"(?:0[xX])?[0-9A-Fa-f]+"),
    ("QUOTED", r#""(?:[^"\\]|\\.)*""#),
    ("DATA", r".*?"),
    ("GREEDY", r".*"),
];

/// Every layout `read_timestamp` understands: ISO-like (with `.` or `,`
/// before the fraction), the time of nginx/Apache, logcat and syslog.
const TIMESTAMP_RE: &str = concat!(
    r"(?:\d{4}[-/]\d{2}[-/]\d{2}[T ]\d{2}:\d{2}:\d{2}(?:[.,]\d+)?(?:\s?(?:Z|[+-]\d{2}:?\d{2}))?",
    r"|\d{2}/[A-Z][a-z]{2}/\d{4}:\d{2}:\d{2}:\d{2}(?:\s[+-]\d{4})?",
    r"|\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+",
    r"|[A-Z][a-z]{2}\s+\d+\s+\d{2}:\d{2}:\d{2})"
);

// ─── The logcat layouts (openspec `logcat-advanced`) ─────────────────────────
//
// One built-in template per `adb logcat -v <layout>` (log_nsh `formats.rs`
// lists them with the ids of `adb::advanced::LogcatLayout::format_id`).
// Every template with a date reads the same date token, `LOGCAT_DATE`:
// `12-17 08:36:07.701`, with the year (`-v year`), with the zone (`-v zone`),
// with a fraction of 3, 6 or 9 digits (ms, `-v usec`, `-v nsec`), as seconds
// since 1970 (`-v epoch`, `1766000167.701`) or as seconds since boot
// (`-v monotonic`, ` 91234.701`: it is no date, so the line has no time of its
// own). `-v uid` puts one more word before the pid, read and left out. A
// short tag is padded with spaces before its colon or bracket (`W HWUI    :
// …`): MODULE is read without them.
//
// Consts are literals so they can be consts; `logcat_layout_tests` checks that
// each holds the shared pieces as written here.

/// What the `timestamp` field of a logcat template reads (see above).
pub const LOGCAT_DATE: &str = r"(?<timestamp>(?:\d{4}-)?\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+(?:\s+[+-]\d{4})?|\d{9,10}\.\d+|\d{1,8}\.\d+)";

/// The `uptime` column that takes the place of `LOGCAT_DATE` when the lines
/// are seconds since boot (`-v monotonic`): see `logcat_with_uptime`.
pub const LOGCAT_UPTIME: &str = r"(?<uptime>\d{1,8}\.\d+)";

/// The built-in "logcat" format (log_nsh `formats.rs`): `logcat -v
/// threadtime`, with or without `-v year -v zone`, the other time words and
/// `-v uid`. Columns: timestamp, pid, tid, level, module, message.
pub const LOGCAT_TEMPLATE: &str = r"(?<timestamp>(?:\d{4}-)?\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+(?:\s+[+-]\d{4})?|\d{9,10}\.\d+|\d{1,8}\.\d+) (?:%{WORD}\s+)?%{INT:pid} %{INT:tid} %{LEVEL:level} (?<module>[^:]*[^\s:])%{DATA}: %{GREEDY:message}";

/// `logcat -v time`: `12-17 08:36:07.701 D/Tag     ( 1234): msg`. Columns:
/// timestamp, level, module, pid, message.
pub const LOGCAT_TIME_TEMPLATE: &str = r"(?<timestamp>(?:\d{4}-)?\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+(?:\s+[+-]\d{4})?|\d{9,10}\.\d+|\d{1,8}\.\d+) (?<level>[VDIWEF])/(?<module>[^(]*[^\s(])(?:\s*)((?:\s*%{WORD}:)?(?:\s*)%{INT:pid}): %{GREEDY:message}";

/// `logcat -v brief`: `D/Tag     ( 1234): msg`. Columns: level, module, pid,
/// message. No date: the file carries "No timestamps".
pub const LOGCAT_BRIEF_TEMPLATE: &str = r"(?<level>[VDIWEF])/(?<module>[^(]*[^\s(])(?:\s*)((?:\s*%{WORD}:)?(?:\s*)%{INT:pid}): %{GREEDY:message}";

/// `logcat -v process`: `D( 1234) msg  (Tag)`. Columns: level, pid, message
/// (the tag in brackets at the end stays in the message).
pub const LOGCAT_PROCESS_TEMPLATE: &str = r"(?<level>[VDIWEF])((?:\s*%{WORD}:)?(?:\s*)%{INT:pid}) %{GREEDY:message}";

/// `logcat -v tag`: `D/Tag     : msg`. Columns: level, module, message.
pub const LOGCAT_TAG_TEMPLATE: &str = r"(?<level>[VDIWEF])/(?<module>[^:]*[^\s:])%{DATA}: %{GREEDY:message}";

/// `logcat -v thread`: `D( 1234: 5678) msg`. Columns: level, pid, tid, message.
pub const LOGCAT_THREAD_TEMPLATE: &str = r"(?<level>[VDIWEF])((?:\s*%{WORD}:)?(?:\s*)%{INT:pid}:(?:\s*)%{INT:tid}) %{GREEDY:message}";

/// `logcat -v long`, its header line `[ 12-17 08:36:07.701  1234: 5678 D/Tag ]`.
/// The message lines under it and the blank line that ends the record have no
/// time: they are its Continuation Lines, so the record is one block (its
/// Parent Line and the lines under it) that Filter, the Inspector and
/// Highlight Rules take as one. Columns: timestamp, pid, tid, level, module,
/// message (the header line itself: the message lines are the rows under it).
pub const LOGCAT_LONG_TEMPLATE: &str = r"[ (?<timestamp>(?:\d{4}-)?\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+(?:\s+[+-]\d{4})?|\d{9,10}\.\d+|\d{1,8}\.\d+) (?:\s*%{WORD}:)?(?:\s*)%{INT:pid}:(?:\s*)%{INT:tid} (?<level>[VDIWEF])/(?<module>[^\]]*[^\s\]])(?:\s*)](?:\s*)%{GREEDY:message}";

/// The text Android Studio's Logcat window copies, its Standard view (package
/// shown or hidden): `2026-12-17 08:36:07.701  1234-5678  Tag  com.example.app  D  msg`.
/// Columns: timestamp, pid, tid, module, package, level, message. Its Compact
/// view (no pid, tid or package) is not read.
pub const LOGCAT_STUDIO_TEMPLATE: &str = r"(?<timestamp>(?:\d{4}-)?\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+) %{INT:pid}-%{INT:tid} %{NOTSPACE:module} (?<package>\S{2,}|)(?:\s*)(?<level>[VDIWEF]) %{GREEDY:message}";

/// The built-in template of the Log Format of `layout` (`None` for `raw`,
/// whose lines are messages only, and which has no format).
pub fn logcat_template(layout: crate::adb::advanced::LogcatLayout) -> Option<&'static str> {
    layout.format_id().and_then(logcat_template_for_id)
}

/// The built-in logcat template of the Log Format `id` (`builtin-logcat`,
/// `builtin-logcat-time`, … `builtin-logcat-studio`); `None` for any other id.
pub fn logcat_template_for_id(id: &str) -> Option<&'static str> {
    Some(match id {
        "builtin-logcat" => LOGCAT_TEMPLATE,
        "builtin-logcat-time" => LOGCAT_TIME_TEMPLATE,
        "builtin-logcat-brief" => LOGCAT_BRIEF_TEMPLATE,
        "builtin-logcat-process" => LOGCAT_PROCESS_TEMPLATE,
        "builtin-logcat-tag" => LOGCAT_TAG_TEMPLATE,
        "builtin-logcat-thread" => LOGCAT_THREAD_TEMPLATE,
        "builtin-logcat-long" => LOGCAT_LONG_TEMPLATE,
        id if id == crate::adb::advanced::STUDIO_FORMAT_ID => LOGCAT_STUDIO_TEMPLATE,
        _ => return None,
    })
}

/// `template` for lines of seconds since boot (`-v monotonic`): the date is
/// read into an `uptime` column instead of `timestamp`, so the line is given
/// no time of its own. The built-in templates read such a number into
/// `timestamp` as text (no time); a live Logcat that asked for `monotonic`
/// can use this to have the `uptime` column the spec names.
pub fn logcat_with_uptime(template: &str) -> String {
    template.replacen(LOGCAT_DATE, LOGCAT_UPTIME, 1)
}

/// Most memory a compiled template may take.
const SIZE_LIMIT: usize = 2 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "LogFormatOnDisk")]
pub struct LogFormat {
    pub id: String,
    pub name: String,
    pub template: String,
    /// File name globs (`access*.log`) the format applies to on its own.
    #[serde(default)]
    pub globs: Vec<String>,
    /// What reads its lines as telemetry (spans, log records), if anything
    /// (ADR-0037): the OTLP reader built in, or a Reader Plugin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader: Option<ReaderRef>,
    /// It had a Telemetry Mapping in the `log_formats.json` of an older
    /// version. The mapping is dropped on read; this stays (and is written)
    /// until the format is saved from the Log Format editor, which says once
    /// that Telemetry Mapping is gone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mapping_gone: bool,
}

/// What reads a Log Format's lines as telemetry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReaderRef {
    /// The OTLP JSON Lines reader built in.
    Otlp,
    /// A Reader Plugin the user installed.
    Plugin(PluginRef),
}

/// The Reader Plugin a Log Format names, and the values it gives the plugin's
/// settings (`[config]` of its manifest; a key not set takes the default).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PluginRef {
    pub name: String,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub settings: serde_json::Map<String, serde_json::Value>,
}

// JSON values of settings are never NaN, so equality is total.
impl Eq for PluginRef {}

/// A Log Format as `log_formats.json` holds it, from this version or an older
/// one: `telemetry` is the field before ADR-0037 (`{"kind":"otlp"}`, a Reader
/// Plugin, or a Telemetry Mapping `{"kind":"columns",…}`). A reader that does
/// not read (a kind of a newer version) is left out rather than failing the
/// whole library.
#[derive(Deserialize)]
struct LogFormatOnDisk {
    id: String,
    name: String,
    template: String,
    #[serde(default)]
    globs: Vec<String>,
    #[serde(default)]
    reader: Option<serde_json::Value>,
    #[serde(default)]
    telemetry: Option<serde_json::Value>,
    #[serde(default)]
    mapping_gone: bool,
}

impl From<LogFormatOnDisk> for LogFormat {
    fn from(d: LogFormatOnDisk) -> Self {
        let mut reader = d.reader.and_then(|v| serde_json::from_value::<ReaderRef>(v).ok());
        let mut mapping_gone = d.mapping_gone;
        if let Some(t) = d.telemetry {
            match t.get("kind").and_then(serde_json::Value::as_str) {
                Some("columns") => mapping_gone = true,
                _ if reader.is_none() => reader = serde_json::from_value::<ReaderRef>(t).ok(),
                _ => {}
            }
        }
        LogFormat { id: d.id, name: d.name, template: d.template, globs: d.globs, reader, mapping_gone }
    }
}

/// Why a template cannot be used, and which part of it is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError {
    /// One sentence saying how to fix it.
    pub message: String,
    /// The wrong part, in bytes of the template.
    pub span: Range<usize>,
}

/// A template compiled to a regex, with its fields in template order.
#[derive(Debug, Clone)]
pub struct CompiledFormat {
    pub(crate) regex: Regex,
    /// Every field the template names, in order.
    pub fields: Vec<String>,
    /// Each field's interned name and capture group, worked out once so a
    /// line is read without looking groups up by name.
    groups: Vec<(&'static str, usize)>,
}

impl CompiledFormat {
    fn new(regex: Regex, fields: Vec<String>) -> Self {
        let groups = fields
            .iter()
            .filter_map(|f| {
                let group = regex.capture_names().position(|n| n == Some(f.as_str()))?;
                Some((crate::model::intern(f), group))
            })
            .collect();
        Self { regex, fields, groups }
    }

    /// Where each field is in `line`, or `None` when the format does not
    /// match it. The template matches the line from its first character that
    /// is not whitespace to its end.
    pub fn read(&self, line: &str) -> Option<HashMap<String, Range<usize>>> {
        let mut spans = HashMap::new();
        self.read_each(line, |name, range| {
            spans.insert(name.to_string(), range);
        })?;
        Some(spans)
    }

    /// The same, each field handed to `each` (in template order) with no map
    /// built; `None` when the format does not match.
    pub(crate) fn read_each(&self, line: &str, mut each: impl FnMut(&'static str, Range<usize>)) -> Option<()> {
        let lead = line.len() - line.trim_start().len();
        let caps = self.regex.captures(&line[lead..])?;
        for &(name, group) in &self.groups {
            if let Some(m) = caps.get(group) {
                each(name, m.start() + lead..m.end() + lead);
            }
        }
        Some(())
    }
}

fn is_field_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The end (exclusive) of the group that opens at `start`, skipping escapes
/// and character classes.
fn group_end(t: &str, start: usize) -> Option<usize> {
    let b = t.as_bytes();
    let (mut depth, mut i, mut class) = (0usize, start, false);
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'[' if !class => class = true,
            b']' if class => class = false,
            b'(' if !class => depth += 1,
            b')' if !class => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// `body`, the inside of a raw `(?:…)` group of a template, with each
/// `%{TOKEN}` in it replaced by the regex it stands for (in a group of its
/// own, so a `|` in one stays inside it). `offset` is where `body` starts in
/// the template, for the error's span.
fn expand_tokens(body: &str, offset: usize) -> Result<String, TemplateError> {
    let mut out = String::new();
    let (mut rest, mut at) = (body, offset);
    while let Some(open) = rest.find("%{") {
        out.push_str(&rest[..open]);
        let after = &rest[open + 2..];
        let Some(close) = after.find('}') else {
            return Err(TemplateError { message: "This Format Token is not closed — add }".into(), span: at + open..at + rest.len() });
        };
        let token = &after[..close];
        let span = at + open + 2..at + open + 2 + close;
        if token.contains(':') {
            return Err(TemplateError { message: "A field cannot be read inside a (?:…) group — name it outside, with %{TOKEN:field} or (?<field>…)".into(), span });
        }
        let Some((_, re)) = TOKENS.iter().find(|(t, _)| *t == token) else {
            let names: Vec<&str> = TOKENS.iter().map(|(t, _)| *t).collect();
            return Err(TemplateError { message: format!("{token} is not a Format Token — use one of {}", names.join(", ")), span });
        };
        out.push_str(&format!("(?:{re})"));
        at += open + 2 + close + 1;
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Compile a template. `%{TOKEN}` matches without reading, `%{TOKEN:field}`
/// reads a field, a named group `(?<field>…)` is raw regex read as a field,
/// a raw group `(?:…)` is regex that reads nothing (`%{TOKEN}`s allowed in
/// it, a `?`, `*` or `+` may follow), a run of whitespace matches one or
/// more whitespace characters, and every other character matches itself.
pub fn compile_template(template: &str) -> Result<CompiledFormat, TemplateError> {
    if template.trim().is_empty() {
        return Err(TemplateError { message: "Type a template, like %{TIMESTAMP:timestamp} %{GREEDY:message}".into(), span: 0..0 });
    }
    let mut regex = String::from("^");
    let mut fields: Vec<String> = Vec::new();
    let add_field = |name: &str, span: Range<usize>, fields: &mut Vec<String>| -> Result<(), TemplateError> {
        if !is_field_name(name) {
            return Err(TemplateError {
                message: format!("\"{name}\" is not a field name — use letters, digits and _"),
                span,
            });
        }
        if fields.iter().any(|f| f == name) {
            return Err(TemplateError { message: format!("The field \"{name}\" is read twice — rename one"), span });
        }
        fields.push(name.to_string());
        Ok(())
    };
    let mut i = 0;
    while i < template.len() {
        let rest = &template[i..];
        if rest.starts_with("%{") {
            let Some(close) = rest.find('}') else {
                return Err(TemplateError {
                    message: "This Format Token is not closed — add }".into(),
                    span: i..template.len(),
                });
            };
            let inner = &rest[2..close];
            let (token, field) = match inner.split_once(':') {
                Some((t, f)) => (t, Some(f)),
                None => (inner, None),
            };
            let Some((_, re)) = TOKENS.iter().find(|(t, _)| *t == token) else {
                let names: Vec<&str> = TOKENS.iter().map(|(t, _)| *t).collect();
                return Err(TemplateError {
                    message: format!("{token} is not a Format Token — use one of {}", names.join(", ")),
                    span: i + 2..i + 2 + token.len(),
                });
            };
            match field {
                Some(f) => {
                    add_field(f, i + 3 + token.len()..i + close, &mut fields)?;
                    regex.push_str(&format!("(?P<{f}>{re})"));
                }
                None => regex.push_str(&format!("(?:{re})")),
            }
            i += close + 1;
        } else if rest.starts_with("(?<") || rest.starts_with("(?P<") {
            let Some(end) = group_end(template, i) else {
                return Err(TemplateError { message: "This group is not closed — add )".into(), span: i..template.len() });
            };
            let name_start = i + if rest.starts_with("(?P<") { 4 } else { 3 };
            let Some(name_len) = template[name_start..end].find('>') else {
                return Err(TemplateError { message: "Name the group: (?<field>…)".into(), span: i..end });
            };
            let name = &template[name_start..name_start + name_len];
            add_field(name, name_start..name_start + name_len, &mut fields)?;
            let body = &template[name_start + name_len + 1..end - 1];
            if let Err(e) = Regex::new(body) {
                let last = e.to_string().lines().filter(|l| !l.trim().is_empty()).next_back().unwrap_or("").trim().to_string();
                return Err(TemplateError {
                    message: format!("Not a valid pattern: {}", last.trim_start_matches("error: ")),
                    span: i..end,
                });
            }
            regex.push_str(&format!("(?P<{name}>{body})"));
            i = end;
        } else if rest.starts_with("(?:") {
            // A raw group `(?:…)`, with `%{TOKEN}`s in it and a `?`, `*` or `+`
            // after it: for what the line may or may not have (`(?:%{WORD}\s+)?`).
            let Some(end) = group_end(template, i) else {
                return Err(TemplateError { message: "This group is not closed — add )".into(), span: i..template.len() });
            };
            let body = expand_tokens(&template[i + 3..end - 1], i + 3)?;
            regex.push_str(&format!("(?:{body})"));
            i = end;
            if let Some(q) = template[i..].chars().next().filter(|c| matches!(c, '?' | '*' | '+')) {
                regex.push(q);
                i += 1;
            }
        } else {
            let ch = rest.chars().next().unwrap();
            if ch.is_whitespace() {
                let run = rest.find(|c: char| !c.is_whitespace()).unwrap_or(rest.len());
                regex.push_str(r"\s+");
                i += run;
            } else {
                regex.push_str(&regex::escape(&ch.to_string()));
                i += ch.len_utf8();
            }
        }
    }
    regex.push_str(r"\s*$");
    let regex = RegexBuilder::new(&regex).size_limit(SIZE_LIMIT).build().map_err(|e| TemplateError {
        message: match e {
            regex::Error::CompiledTooBig(_) => "The template is too large — make it shorter".into(),
            other => format!("Not a valid template: {other}"),
        },
        span: 0..template.len(),
    })?;
    Ok(CompiledFormat::new(regex, fields))
}

// ─── Built-in templates ──────────────────────────────────────────────────────

/// Templates to copy into the editor and adjust: (name, template, globs).
pub const BUILT_IN: [(&str, &str, &str); 4] = [
    (
        "nginx / Apache combined",
        r#"%{IP:client} - %{NOTSPACE:user} [%{TIMESTAMP:timestamp}] "%{DATA:request}" %{INT:status} %{INT:bytes} %{QUOTED:referrer} %{QUOTED:agent}"#,
        "access*.log",
    ),
    ("Python logging (default)", "%{LEVEL:level}:%{DATA:module}:%{GREEDY:message}", ""),
    (
        "Python logging (asctime)",
        "%{TIMESTAMP:timestamp} - %{DATA:module} - %{LEVEL:level} - %{GREEDY:message}",
        "",
    ),
    (
        "log4j PatternLayout (TTCC)",
        "%{INT:elapsed} [%{DATA:thread}] %{LEVEL:level} %{NOTSPACE:module} %{DATA:ndc}- %{GREEDY:message}",
        "",
    ),
];

// ─── Which format a file uses ────────────────────────────────────────────────

/// A choice made by hand for a Log Space or a Source File.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormatChoice {
    /// Read as if there were no Log Format.
    AutoDetect,
    /// The Log Format of this id.
    Format(String),
}

/// The Log Format choices of a Project, by Log Space and by Source File.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatChoices {
    #[serde(default)]
    spaces: HashMap<String, FormatChoice>,
    #[serde(default)]
    pub files: HashMap<String, FormatChoice>,
}

/// The file name globs of a Log Format typed separated by commas:
/// `"a*.log, b*.log"` -> `["a*.log", "b*.log"]`.
pub fn glob_list(text: &str) -> Vec<String> {
    text.split(',').map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect()
}

/// Whether `name` matches the glob `glob` (see `crate::glob`).
pub fn glob_matches(glob: &str, name: &str) -> bool {
    crate::glob::matches(glob, name)
}

/// The Log Format of a Source File: chosen for the file, else for its Log
/// Space, else the first in `library` with a glob matching the file's name
/// (never its path), else none (Auto-detect).
pub fn resolve<'a>(
    library: &'a [LogFormat],
    choices: &FormatChoices,
    space_id: &str,
    file_id: &str,
    file_name: &str,
) -> Option<&'a LogFormat> {
    let by_id = |id: &str| library.iter().find(|f| f.id == id);
    match choices.files.get(file_id).or_else(|| choices.spaces.get(space_id)) {
        Some(FormatChoice::Format(id)) => return by_id(id),
        Some(FormatChoice::AutoDetect) => return None,
        None => {}
    }
    let name = Path::new(file_name).file_name().and_then(|n| n.to_str()).unwrap_or(file_name);
    library.iter().find(|f| f.globs.iter().any(|g| glob_matches(g.trim(), name)))
}

impl FormatChoice {
    /// The choice that reads like `format` (None: Auto-detect).
    pub fn of(format: Option<&LogFormat>) -> Self {
        match format {
            Some(f) => FormatChoice::Format(f.id.clone()),
            None => FormatChoice::AutoDetect,
        }
    }

    /// The Log Format it names in `library` (None: Auto-detect, or a format
    /// no longer there).
    pub fn format<'a>(&self, library: &'a [LogFormat]) -> Option<&'a LogFormat> {
        match self {
            FormatChoice::Format(id) => library.iter().find(|f| &f.id == id),
            FormatChoice::AutoDetect => None,
        }
    }
}

/// The Log Format a Log Space reads its lines with (ADR-0022), from each
/// file's own (`own`, in the Log Space's order: chosen, by glob or none) and
/// the Log Space's own kept so far (`kept`). A Log Space of one file reads
/// it with that file's own format. A Log Space of two files or more reads
/// every line of every file with the Log Space's format, never a file's own;
/// when it has none yet (made from several files, or kept by an older
/// version), it takes the first file's. Returns the format applied and the
/// Log Space's format to keep: it is kept as it was while the Log Space has
/// one file, so it is used again if the Log Space has two files again.
pub fn space_format<'a>(library: &'a [LogFormat], kept: Option<&FormatChoice>, own: &[Option<&'a LogFormat>]) -> (Option<&'a LogFormat>, Option<FormatChoice>) {
    match own {
        [] => (None, kept.cloned()),
        [one] => (*one, kept.cloned()),
        [first, ..] => {
            let choice = kept.cloned().unwrap_or_else(|| FormatChoice::of(*first));
            (choice.format(library), Some(choice))
        }
    }
}

/// The Log Format a Source File Shown Alone reads its lines with: the one
/// chosen for the Source File (`source`) when it has a choice, Auto-detect
/// included, else its own (`own`: chosen by glob or none), never the Log
/// Space's. A choice naming a format no longer in `library` falls back to
/// the file's own.
pub fn alone_format<'a>(library: &'a [LogFormat], source: Option<&FormatChoice>, own: Option<&'a LogFormat>) -> Option<&'a LogFormat> {
    match source {
        Some(FormatChoice::AutoDetect) => None,
        Some(choice) => choice.format(library).or(own),
        None => own,
    }
}

// ─── The library ─────────────────────────────────────────────────────────────

/// The Log Formats of the app, saved beside the Servers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogFormatStore {
    #[serde(default)]
    pub formats: Vec<LogFormat>,
}

impl LogFormatStore {
    /// The library at `path`; empty when there is none yet or it cannot be read.
    pub fn load(path: &Path) -> Self {
        crate::fail::read_json(path, "log formats")
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::fs_util::write_atomic(path, serde_json::to_string_pretty(self).map_err(std::io::Error::other)?.as_bytes())
    }

    pub fn get(&self, id: &str) -> Option<&LogFormat> {
        self.formats.iter().find(|f| f.id == id)
    }

    fn fresh_id(&self) -> String {
        let n = (1..).find(|n| self.get(&format!("fmt-{n}")).is_none()).unwrap_or(1);
        format!("fmt-{n}")
    }

    /// Add a format; returns its id.
    pub fn add(&mut self, name: &str, template: &str, globs: Vec<String>) -> String {
        let id = self.fresh_id();
        self.formats.push(LogFormat { id: id.clone(), name: name.trim().to_string(), template: template.to_string(), globs, reader: None, mapping_gone: false });
        id
    }

    pub fn update(&mut self, id: &str, name: &str, template: &str, globs: Vec<String>) {
        if let Some(f) = self.formats.iter_mut().find(|f| f.id == id) {
            f.name = name.trim().to_string();
            f.template = template.to_string();
            f.globs = globs;
        }
    }
}

// ─── Preview ─────────────────────────────────────────────────────────────────

/// A line of the editor's preview.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatPreviewLine {
    /// Position of the line among the view's entries.
    entry: usize,
    text: String,
    /// Each field read, with the position of its name among the template's
    /// fields (which picks its color).
    pub fields: Vec<(Range<usize>, usize)>,
    pub matched: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FormatPreview {
    pub lines: Vec<FormatPreviewLine>,
    /// Field names, in template order (their colors follow it).
    field_names: Vec<String>,
    /// The first line of the view the template does not match.
    first_unmatched: Option<usize>,
}

impl FormatPreview {
    pub fn matched(&self) -> usize {
        self.lines.iter().filter(|l| l.matched).count()
    }

    /// "17 of 20 lines match (85%)".
    pub fn summary(&self) -> String {
        let (m, t) = (self.matched(), self.lines.len());
        let pct = if t == 0 { 0 } else { m * 100 / t };
        format!("{m} of {t} lines match ({pct}%)")
    }
}

/// The preview of `format` on `shown` (entry position, line), and the first
/// of `all` (entry position, line) it does not match.
pub fn preview_format<S: AsRef<str>>(
    format: &CompiledFormat,
    shown: &[(usize, &str)],
    all: impl IntoIterator<Item = (usize, S)>,
) -> FormatPreview {
    let lines = shown
        .iter()
        .map(|&(entry, line)| {
            let spans = format.read(line);
            let mut fields: Vec<(Range<usize>, usize)> = spans
                .iter()
                .flatten()
                .filter(|(_, r)| r.start < r.end)
                .filter_map(|(name, r)| Some((r.clone(), format.fields.iter().position(|f| f == name)?)))
                .collect();
            fields.sort_by_key(|(r, _)| r.start);
            FormatPreviewLine { entry, text: line.to_string(), fields, matched: spans.is_some() }
        })
        .collect();
    let first_unmatched = all.into_iter().find(|(_, l)| format.read(l.as_ref()).is_none()).map(|(e, _)| e);
    FormatPreview { lines, field_names: format.fields.clone(), first_unmatched }
}

#[cfg(test)]
mod alone_format_tests {
    use super::*;

    fn lib() -> Vec<LogFormat> {
        let f = |id: &str| LogFormat { id: id.into(), name: id.into(), template: "%{TIMESTAMP:timestamp} %{GREEDY:message}".into(), globs: vec![format!("{id}*.log")], reader: None, mapping_gone: false };
        vec![f("api"), f("worker")]
    }

    fn name(f: Option<&LogFormat>) -> Option<&str> {
        f.map(|f| f.name.as_str())
    }

    #[test]
    fn source_file_format_wins_over_its_own() {
        let lib = lib();
        let source = FormatChoice::Format("worker".into());
        assert_eq!(name(alone_format(&lib, Some(&source), Some(&lib[0]))), Some("worker"));
        assert_eq!(name(alone_format(&lib, Some(&source), None)), Some("worker"));
    }

    #[test]
    fn source_file_auto_detect_is_none_even_with_own() {
        let lib = lib();
        assert_eq!(alone_format(&lib, Some(&FormatChoice::AutoDetect), Some(&lib[0])), None);
    }

    #[test]
    fn no_source_choice_uses_own() {
        let lib = lib();
        assert_eq!(name(alone_format(&lib, None, Some(&lib[1]))), Some("worker"));
        assert_eq!(alone_format(&lib, None, None), None);
    }

    #[test]
    fn deleted_source_format_falls_back_to_own() {
        let lib = lib();
        let gone = FormatChoice::Format("gone".into());
        assert_eq!(name(alone_format(&lib, Some(&gone), Some(&lib[0]))), Some("api"));
        assert_eq!(alone_format(&lib, Some(&gone), None), None);
    }
}

#[cfg(test)]
mod logcat_template_tests {
    use super::*;

    /// The built-in logcat format reads lines recorded on an Android 16
    /// emulator (`logcat -v threadtime -v year -v zone`), and the old form.
    #[test]
    fn logcat_template_reads_device_lines() {
        let f = compile_template(LOGCAT_TEMPLATE).unwrap();
        let field = |line: &str, name: &str| f.read(line).map(|m| line[m[name].clone()].to_string());
        let sample = include_str!("parser/testdata/logcat_year_zone.txt");
        let mut read = 0;
        for line in sample.lines() {
            if line.starts_with("---------") {
                assert!(f.read(line).is_none(), "{line}");
                continue;
            }
            let m = f.read(line).unwrap_or_else(|| panic!("not read: {line}"));
            let module = &line[m["module"].clone()];
            assert_eq!(module, module.trim(), "{line}");
            read += 1;
        }
        assert!(read > 30);
        let hwui = "2026-12-17 08:36:07.717 +0700  1231  1273 W HWUI    : Image decoding logging dropped!";
        assert_eq!(field(hwui, "timestamp").unwrap(), "2026-12-17 08:36:07.717 +0700");
        assert_eq!(field(hwui, "pid").unwrap(), "1231");
        assert_eq!(field(hwui, "tid").unwrap(), "1273");
        assert_eq!(field(hwui, "level").unwrap(), "W");
        assert_eq!(field(hwui, "module").unwrap(), "HWUI");
        assert_eq!(field(hwui, "message").unwrap(), "Image decoding logging dropped!");
        let colon = "2026-12-17 08:36:07.891 +0700   626  2107 I Telecom : PhoneAccountRegistrar: Modify account";
        assert_eq!(field(colon, "module").unwrap(), "Telecom");
        assert_eq!(field(colon, "message").unwrap(), "PhoneAccountRegistrar: Modify account");
        let old = "09-05 12:34:56.789  1234  5678 E AndroidRuntime: FATAL EXCEPTION: main";
        assert_eq!(field(old, "module").unwrap(), "AndroidRuntime");
        assert_eq!(field(old, "message").unwrap(), "FATAL EXCEPTION: main");
    }
}

/// The templates of the logcat layouts read the samples of
/// `adb/testdata/logcat_*.txt` (written from the documented output of each
/// `-v` word, not captured on a device: see that folder's README).
#[cfg(test)]
mod logcat_layout_tests {
    use super::*;
    use crate::adb::advanced::{LogcatLayout, STUDIO_FORMAT_ID};

    const START: &str = "Start proc 5019:com.example.app/u0a145 for service {com.example.app/com.example.app.SyncService}";

    /// Every field the format read from `line`, empty ones too, as text.
    fn read(f: &CompiledFormat, line: &str) -> HashMap<String, String> {
        f.read(line).unwrap_or_else(|| panic!("not read: {line:?}")).into_iter().map(|(k, r)| (k, line[r].to_string())).collect()
    }

    fn compiled(id: &str) -> CompiledFormat {
        compile_template(logcat_template_for_id(id).unwrap()).unwrap_or_else(|e| panic!("{id}: {}", e.message))
    }

    /// The first sample line is `I ActivityManager`, pid 626, tid 658; the
    /// third is `W HWUI` (a short tag padded by logcat), pid 5019, tid 5033.
    /// Every line is read. `timestamp` is what the first line's `timestamp`
    /// field holds (`None`: the layout has none).
    fn check(text: &str, id: &str, timestamp: Option<&str>, message_of_first: Option<&str>) {
        let f = compiled(id);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.len() >= 6, "{id}: the sample has lines");
        for l in &lines {
            assert!(f.read(l).is_some(), "{id} reads {l:?}");
        }
        let (first, third) = (read(&f, lines[0]), read(&f, lines[2]));
        assert_eq!(first.get("timestamp").map(String::as_str), timestamp, "{id}: timestamp of {:?}", lines[0]);
        assert_eq!(first["level"], "I", "{id}");
        assert_eq!(third["level"], "W", "{id}");
        if f.fields.iter().any(|x| x == "pid") {
            assert_eq!((first["pid"].as_str(), third["pid"].as_str()), ("626", "5019"), "{id}: a uid is not the pid");
        }
        if f.fields.iter().any(|x| x == "tid") {
            assert_eq!((first["tid"].as_str(), third["tid"].as_str()), ("658", "5033"), "{id}");
        }
        if f.fields.iter().any(|x| x == "module") {
            assert_eq!((first["module"].as_str(), third["module"].as_str()), ("ActivityManager", "HWUI"), "{id}: tag without its padding");
        }
        if let Some(m) = message_of_first {
            assert_eq!(first["message"], m, "{id}");
        }
    }

    #[test]
    fn each_layout_has_the_columns_of_the_spec() {
        let want: [(&str, &[&str]); 8] = [
            ("builtin-logcat", &["timestamp", "pid", "tid", "level", "module", "message"]),
            ("builtin-logcat-time", &["timestamp", "level", "module", "pid", "message"]),
            ("builtin-logcat-brief", &["level", "module", "pid", "message"]),
            ("builtin-logcat-process", &["level", "pid", "message"]),
            ("builtin-logcat-tag", &["level", "module", "message"]),
            ("builtin-logcat-thread", &["level", "pid", "tid", "message"]),
            ("builtin-logcat-long", &["timestamp", "pid", "tid", "level", "module", "message"]),
            (STUDIO_FORMAT_ID, &["timestamp", "pid", "tid", "module", "package", "level", "message"]),
        ];
        for (id, cols) in want {
            let got = compiled(id).fields;
            let got: Vec<&str> = got.iter().map(String::as_str).collect();
            assert_eq!(got, cols, "{id}");
        }
    }

    #[test]
    fn the_ids_of_the_layouts_name_a_template_and_raw_has_none() {
        for layout in LogcatLayout::ALL {
            match layout.format_id() {
                Some(id) => assert_eq!(logcat_template(layout), logcat_template_for_id(id), "{id}"),
                None => assert_eq!((layout, logcat_template(layout)), (LogcatLayout::Raw, None)),
            }
        }
        assert_eq!(logcat_template_for_id("builtin-logcat"), Some(LOGCAT_TEMPLATE));
        assert_eq!(logcat_template_for_id("builtin-syslog"), None);
        // The date token is the same piece of text in every template that has a date.
        for t in [LOGCAT_TEMPLATE, LOGCAT_TIME_TEMPLATE, LOGCAT_LONG_TEMPLATE] {
            assert!(t.contains(LOGCAT_DATE), "{t}");
        }
    }

    #[test]
    fn threadtime_reads_every_option_of_it() {
        check(include_str!("adb/testdata/logcat_threadtime.txt"), "builtin-logcat", Some("12-17 08:36:07.701"), Some(START));
        check(include_str!("adb/testdata/logcat_threadtime_usec.txt"), "builtin-logcat", Some("2026-12-17 08:36:07.701234"), Some(START));
        check(include_str!("adb/testdata/logcat_threadtime_nsec_zone_uid.txt"), "builtin-logcat", Some("2026-12-17 08:36:07.701234567 +0700"), Some(START));
        check(include_str!("adb/testdata/logcat_threadtime_epoch.txt"), "builtin-logcat", Some("1766000167.701"), Some(START));
        check(include_str!("adb/testdata/logcat_threadtime_monotonic.txt"), "builtin-logcat", Some("91234.701"), Some(START));
        // A short tag is read without its padding and its colon.
        let tag = include_str!("adb/testdata/logcat_threadtime.txt").lines().nth(2).unwrap();
        assert_eq!(read(&compiled("builtin-logcat"), tag)["message"], "Image decoding logging dropped!");
    }

    #[test]
    fn time_reads_every_option_of_it() {
        check(include_str!("adb/testdata/logcat_time.txt"), "builtin-logcat-time", Some("12-17 08:36:07.701"), Some(START));
        check(include_str!("adb/testdata/logcat_time_year_zone_usec.txt"), "builtin-logcat-time", Some("2026-12-17 08:36:07.701234 +0700"), Some(START));
        check(include_str!("adb/testdata/logcat_time_uid.txt"), "builtin-logcat-time", Some("12-17 08:36:07.701"), Some(START));
        check(include_str!("adb/testdata/logcat_time_epoch.txt"), "builtin-logcat-time", Some("1766000167.701"), Some(START));
        check(include_str!("adb/testdata/logcat_time_monotonic.txt"), "builtin-logcat-time", Some("91234.701"), Some(START));
        let line = "12-17 08:36:07.701 D/Tag( 1234): msg";
        assert_eq!(read(&compiled("builtin-logcat-time"), line)["pid"], "1234");
        let five = "12-17 08:36:07.701 D/Tag(12345): msg";
        assert_eq!(read(&compiled("builtin-logcat-time"), five)["pid"], "12345");
    }

    #[test]
    fn the_layouts_without_a_date_read_their_columns() {
        check(include_str!("adb/testdata/logcat_brief.txt"), "builtin-logcat-brief", None, Some(START));
        check(include_str!("adb/testdata/logcat_brief_uid.txt"), "builtin-logcat-brief", None, Some(START));
        check(include_str!("adb/testdata/logcat_tag.txt"), "builtin-logcat-tag", None, Some(START));
        check(include_str!("adb/testdata/logcat_thread.txt"), "builtin-logcat-thread", None, Some(START));
        check(include_str!("adb/testdata/logcat_thread_uid.txt"), "builtin-logcat-thread", None, Some(START));
        // The tag in brackets at the end of a process line stays in its message.
        let with_tag = format!("{START}  (ActivityManager)");
        check(include_str!("adb/testdata/logcat_process.txt"), "builtin-logcat-process", None, Some(with_tag.as_str()));
        check(include_str!("adb/testdata/logcat_process_uid.txt"), "builtin-logcat-process", None, Some(with_tag.as_str()));
    }

    #[test]
    fn raw_has_no_format_and_android_studio_has_a_package() {
        let f = compiled(STUDIO_FORMAT_ID);
        let shown = include_str!("adb/testdata/logcat_studio.txt");
        check(shown, STUDIO_FORMAT_ID, Some("2026-12-17 08:36:07.701"), Some(START));
        let first = read(&f, shown.lines().next().unwrap());
        assert_eq!((first["package"].as_str(), first["pid"].as_str(), first["tid"].as_str()), ("system_process", "626", "658"));
        let hidden = include_str!("adb/testdata/logcat_studio_no_package.txt");
        check(hidden, STUDIO_FORMAT_ID, Some("2026-12-17 08:36:07.701"), Some(START));
        let first = read(&f, hidden.lines().next().unwrap());
        assert_eq!(first["package"], "", "no package column in the copy");
        // A message that starts like a level is still the message.
        let line = "2026-12-17 08:36:07.701   5019-5019   Tag   com.example.app   D  E boom";
        let m = read(&f, line);
        assert_eq!((m["level"].as_str(), m["message"].as_str(), m["package"].as_str()), ("D", "E boom", "com.example.app"));
        let m = read(&f, "2026-12-17 08:36:07.701   5019-5019   Tag   D  E boom");
        assert_eq!((m["level"].as_str(), m["message"].as_str(), m["package"].as_str()), ("D", "E boom", ""));
    }

    #[test]
    fn long_reads_its_header_lines_only() {
        for (text, ts) in [
            (include_str!("adb/testdata/logcat_long.txt"), "12-17 08:36:07.701"),
            (include_str!("adb/testdata/logcat_long_year_zone_usec.txt"), "2026-12-17 08:36:07.701234 +0700"),
            (include_str!("adb/testdata/logcat_long_uid.txt"), "12-17 08:36:07.701"),
        ] {
            let f = compiled("builtin-logcat-long");
            let lines: Vec<&str> = text.lines().collect();
            let m = read(&f, lines[0]);
            assert_eq!(
                (m["timestamp"].as_str(), m["pid"].as_str(), m["tid"].as_str(), m["level"].as_str(), m["module"].as_str()),
                (ts, "626", "658", "I", "ActivityManager"),
                "{:?}",
                lines[0]
            );
            let headers = lines.iter().filter(|l| f.read(l).is_some()).count();
            assert_eq!(headers, 6, "one header per record; the message lines and blank lines under it are not read");
            assert!(f.read(START).is_none() && f.read("").is_none());
            // The header of the next record.
            assert_eq!(read(&f, lines[3])["module"], "nativeloader");
        }
    }

    #[test]
    fn since_boot_lines_go_to_an_uptime_column() {
        let t = logcat_with_uptime(LOGCAT_TEMPLATE);
        let f = compile_template(&t).unwrap();
        assert_eq!(f.fields, ["uptime", "pid", "tid", "level", "module", "message"]);
        let line = include_str!("adb/testdata/logcat_threadtime_monotonic.txt").lines().next().unwrap();
        let m = read(&f, line);
        assert_eq!((m["uptime"].as_str(), m["pid"].as_str(), m["message"].as_str()), ("91234.701", "626", START));
        assert!(f.read(include_str!("adb/testdata/logcat_threadtime.txt").lines().next().unwrap()).is_none(), "a date is not an uptime");
        // The `time` and `long` layouts have the same swap.
        for t in [LOGCAT_TIME_TEMPLATE, LOGCAT_LONG_TEMPLATE] {
            assert!(compile_template(&logcat_with_uptime(t)).unwrap().fields.iter().any(|x| x == "uptime"));
        }
    }

    #[test]
    fn a_raw_group_reads_nothing_and_may_be_optional() {
        let f = compile_template("%{WORD:a} (?:%{INT}-)?%{WORD:b}").unwrap();
        assert_eq!(f.fields, ["a", "b"]);
        let m = |l: &str| f.read(l).map(|m| (l[m["a"].clone()].to_string(), l[m["b"].clone()].to_string()));
        assert_eq!(m("x 12-y"), Some(("x".into(), "y".into())));
        assert_eq!(m("x y"), Some(("x".into(), "y".into())));
        // A literal bracket is still a literal one.
        assert!(compile_template("(%{WORD:a})").unwrap().read("(x)").is_some());
        assert!(compile_template("(?:%{WORD:a})").is_err(), "a field inside a raw group");
        assert!(compile_template("(?:%{NOPE})").is_err());
        assert!(compile_template("%{WORD:a} (?:x").is_err());
    }
}
