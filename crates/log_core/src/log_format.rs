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

/// The built-in "logcat" format (log_nsh `formats.rs`): `logcat -v
/// threadtime`, with or without `-v year -v zone`. A short tag is padded with
/// spaces before its colon (`W HWUI    : …`): MODULE is read without them.
pub const LOGCAT_TEMPLATE: &str =
    r"%{TIMESTAMP:timestamp} %{INT:pid} %{INT:tid} %{LEVEL:level} (?<module>[^:]*[^\s:])%{DATA}: %{GREEDY:message}";

/// Most memory a compiled template may take.
const SIZE_LIMIT: usize = 2 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogFormat {
    pub id: String,
    pub name: String,
    pub template: String,
    /// File name globs (`access*.log`) the format applies to on its own.
    #[serde(default)]
    pub globs: Vec<String>,
    /// How its lines are read as telemetry (spans, log records), if at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telemetry: Option<crate::telemetry::TelemetrySpec>,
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

/// Compile a template. `%{TOKEN}` matches without reading, `%{TOKEN:field}`
/// reads a field, a named group `(?<field>…)` is raw regex read as a field,
/// a run of whitespace matches one or more whitespace characters, and every
/// other character matches itself.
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
        self.formats.push(LogFormat { id: id.clone(), name: name.trim().to_string(), template: template.to_string(), globs, telemetry: None });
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
        let f = |id: &str| LogFormat { id: id.into(), name: id.into(), template: "%{TIMESTAMP:timestamp} %{GREEDY:message}".into(), globs: vec![format!("{id}*.log")], telemetry: None };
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
