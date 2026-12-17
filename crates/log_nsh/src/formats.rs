//! The Log Format library of the app: the built-in formats, and the user's
//! (new ones, and built-ins they edited) kept in `log_formats.json` under the
//! config folder (`log_core`'s `LogFormatStore`). A file uses the first
//! format whose glob matches its name (`log_core::log_format::resolve`), and
//! is indexed with it: lines it does not match are read by Auto-detect. No
//! nsh in here.

use crate::picker::config_dir;
use log_core::browser_console;
use log_core::index::indexing::IndexOptions;
use log_core::log_format::{FormatChoice, FormatChoices, LogFormat, LogFormatStore, compile_template, resolve};
use log_core::space_view::ParsedFile;
use log_core::telemetry::TelemetrySpec;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The built-in formats: (id, name, template, globs).
pub const BUILT_IN: [(&str, &str, &str, &str); 7] = [
    (
        "builtin-spring-boot",
        "Spring Boot",
        "%{TIMESTAMP:timestamp} %{LEVEL:level} %{INT:pid} --- [%{DATA:thread}] %{NOTSPACE:module} : %{GREEDY:message}",
        "app*.log",
    ),
    ("builtin-logcat", "logcat", "%{TIMESTAMP:timestamp} %{INT:pid} %{INT:tid} %{LEVEL:level} %{DATA:module}: %{GREEDY:message}", "logcat*"),
    ("builtin-syslog", "syslog", "%{TIMESTAMP:timestamp} %{NOTSPACE:host} %{DATA:module}[%{INT:pid}]: %{GREEDY:message}", "syslog*, messages*"),
    (
        "builtin-nginx-access",
        "nginx access",
        r#"%{IP:client} - %{NOTSPACE:user} [%{TIMESTAMP:timestamp}] "%{DATA:request}" %{INT:status} %{INT:bytes} %{QUOTED:referrer} %{QUOTED:agent}"#,
        "access*.log",
    ),
    ("builtin-json-lines", "JSON lines", r#"{"time":"%{TIMESTAMP:timestamp}","level":"%{LEVEL:level}","msg":"%{DATA:message}"%{GREEDY}"#, "*.jsonl"),
    // The lines of a Browser Console (`log_core::browser_console`): no file name to match, a live source reads with it by id.
    (browser_console::FORMAT_ID, browser_console::FORMAT_NAME, browser_console::FORMAT_TEMPLATE, ""),
    // OTLP JSON Lines, read as telemetry by the built-in reader (`log_core::telemetry::otlp`). No glob: a
    // file whose first line is OTLP is read as such whatever its format.
    (OTLP_FORMAT_ID, "OTLP JSON Lines", "%{GREEDY:message}", ""),
];

/// The id of the built-in "OTLP JSON Lines" format.
pub const OTLP_FORMAT_ID: &str = "builtin-otlp-json";

/// The telemetry of a built-in format as it ships (only OTLP JSON Lines has one).
fn built_in_telemetry(id: &str) -> Option<TelemetrySpec> {
    (id == OTLP_FORMAT_ID).then_some(TelemetrySpec::Otlp)
}

pub fn is_built_in(id: &str) -> bool {
    BUILT_IN.iter().any(|b| b.0 == id)
}

/// The built-in format of `id` as it ships (what Revert of an edited built-in could go back to).
pub fn built_in(id: &str) -> Option<LogFormat> {
    BUILT_IN.iter().find(|b| b.0 == id).map(|b| LogFormat { id: b.0.into(), name: b.1.into(), template: b.2.into(), globs: globs_of(b.3), telemetry: built_in_telemetry(b.0) })
}

/// `"a*.log, b*.log"` -> `["a*.log", "b*.log"]`.
pub fn globs_of(text: &str) -> Vec<String> {
    log_core::log_format::glob_list(text)
}

pub fn store_path() -> PathBuf {
    config_dir().join("log_formats.json")
}

/// The library as last read or saved; read again when the config folder changes.
static LIB: Mutex<Option<(PathBuf, Vec<LogFormat>)>> = Mutex::new(None);

/// Every Log Format: the built-ins (as the user edited them), then the user's own.
pub fn library() -> Vec<LogFormat> {
    let path = store_path();
    let mut lib = LIB.lock().unwrap();
    if let Some((p, v)) = lib.as_ref() {
        if *p == path {
            return v.clone();
        }
    }
    let v = merge(&LogFormatStore::load(&path));
    *lib = Some((path, v.clone()));
    v
}

fn merge(store: &LogFormatStore) -> Vec<LogFormat> {
    let mut out: Vec<LogFormat> = BUILT_IN
        .iter()
        .map(|b| {
            let mut f = store.get(b.0).cloned().unwrap_or_else(|| built_in(b.0).unwrap());
            // The OTLP reader of OTLP JSON Lines is not the user's to change.
            if b.0 == OTLP_FORMAT_ID {
                f.telemetry = built_in_telemetry(b.0);
            }
            f
        })
        .collect();
    out.extend(store.formats.iter().filter(|f| !is_built_in(&f.id)).cloned());
    out
}

/// Saves `f` (a new one when its id is empty); returns its id.
pub fn save(f: LogFormat) -> std::io::Result<String> {
    let path = store_path();
    let mut store = LogFormatStore::load(&path);
    let globs = f.globs.clone();
    let id = if f.id.is_empty() {
        store.add(&f.name, &f.template, globs)
    } else if store.get(&f.id).is_some() {
        store.update(&f.id, &f.name, &f.template, globs);
        f.id.clone()
    } else {
        store.formats.push(LogFormat { name: f.name.trim().to_string(), ..f.clone() });
        f.id.clone()
    };
    // Its Telemetry Mapping is kept with it (`add` and `update` leave it out).
    if let Some(kept) = store.formats.iter_mut().find(|x| x.id == id) {
        kept.telemetry = f.telemetry.clone();
    }
    store.save_to(&path).inspect_err(|e| {
        log::warn!("save log formats failed: {} ({}): {}", log_core::fail::file_name(&path), path.display(), log_core::fail::describe(e));
    })?;
    *LIB.lock().unwrap() = Some((path, merge(&store)));
    Ok(id)
}

/// The format the file at `path` uses, if any (else Auto-detect): the one
/// chosen for it from a Log Space's menu, else the first whose glob matches its name.
pub fn format_for(lib: &[LogFormat], path: &Path) -> Option<LogFormat> {
    format_with(lib, &file_choices(), path)
}

fn format_with(lib: &[LogFormat], choices: &FormatChoices, path: &Path) -> Option<LogFormat> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let key = path.to_string_lossy();
    match choices.files.get(key.as_ref()) {
        // A chosen format that no longer exists: the file reads as if none was chosen.
        Some(FormatChoice::Format(id)) if !lib.iter().any(|f| f.id == *id) => resolve(lib, &FormatChoices::default(), "", "", &name).cloned(),
        _ => resolve(lib, choices, "", &key, &name).cloned(),
    }
}

pub fn choices_path() -> PathBuf {
    config_dir().join("log_format_choices.json")
}

/// The Log Formats chosen for files, by path, as last read or saved.
static CHOICES: Mutex<Option<(PathBuf, FormatChoices)>> = Mutex::new(None);

fn file_choices() -> FormatChoices {
    let path = choices_path();
    let mut c = CHOICES.lock().unwrap();
    if let Some((p, v)) = c.as_ref() {
        if *p == path {
            return v.clone();
        }
    }
    let v: FormatChoices = log_core::fail::read_json(&path, "log format choices");
    *c = Some((path, v.clone()));
    v
}

/// What was chosen for the file at `path` (None: nothing, its name decides).
pub fn chosen_for(path: &Path) -> Option<FormatChoice> {
    file_choices().files.get(path.to_string_lossy().as_ref()).cloned()
}

/// The file at `path` reads with `choice` from now on, wherever it is
/// opened on its own (a Log Space of several files reads it with its own).
pub fn choose_for(path: &Path, choice: FormatChoice) -> std::io::Result<()> {
    let at = choices_path();
    let mut v = file_choices();
    v.files.insert(path.to_string_lossy().into_owned(), choice);
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&at, serde_json::to_string_pretty(&v).map_err(std::io::Error::other)?).inspect_err(|e| {
        log::warn!("save log format choices failed: {} ({}): {}", log_core::fail::file_name(&at), at.display(), log_core::fail::describe(e));
    })?;
    *CHOICES.lock().unwrap() = Some((at, v));
    Ok(())
}

/// `path` indexed with its Log Format (blocking).
pub fn parsed(path: &Path) -> std::io::Result<ParsedFile> {
    parsed_with(&library(), path)
}

fn parsed_with(lib: &[LogFormat], path: &Path) -> std::io::Result<ParsedFile> {
    parsed_as(path, format_for(lib, path).as_ref())
}

/// `path` indexed with `format` (None: Auto-detect), whatever its own is:
/// a file of a Log Space of several files is read with the Log Space's (blocking).
pub fn parsed_as(path: &Path, format: Option<&LogFormat>) -> std::io::Result<ParsedFile> {
    parsed_along(path, format, &[])
}

/// `parsed_as`, through the Index Cache (`index_cache`); `along` are the
/// other files of the Log Space it is read for, whose caches stay.
pub fn parsed_along(path: &Path, format: Option<&LogFormat>, along: &[PathBuf]) -> std::io::Result<ParsedFile> {
    parsed_along_with_progress(path, format, along, None)
}

/// [`parsed_along`], reporting indexed byte count into `progress` when provided.
pub fn parsed_along_with_progress(
    path: &Path,
    format: Option<&LogFormat>,
    along: &[PathBuf],
    progress: Option<Arc<std::sync::atomic::AtomicU64>>,
) -> std::io::Result<ParsedFile> {
    let mut opts = options_of(format);
    opts.progress = progress;
    let file = crate::index_cache::indexed(path, opts, along)?;
    Ok(ParsedFile::from_indexed(file))
}

/// How lines are indexed with `format` (None: Auto-detect).
pub fn options_of(format: Option<&LogFormat>) -> IndexOptions {
    IndexOptions { format: format.and_then(|f| compile_template(&f.template).ok()).map(Arc::new), ..IndexOptions::default() }
}

/// The columns of `format` as the views show them, by field name in its
/// order (`timestamp`, `pid`, `level`, …); Auto-detect's (None) are
/// TIMESTAMP, LEVEL, MODULE, MESSAGE. A format that cannot be compiled
/// reads by Auto-detect, so it has Auto-detect's.
pub fn fields_of(format: Option<&LogFormat>) -> Vec<String> {
    match format.and_then(|f| compile_template(&f.template).ok()) {
        Some(c) => c.fields,
        None => ["timestamp", "level", "module", "message"].iter().map(|s| s.to_string()).collect(),
    }
}

/// How many of the first lines of `file` that are not empty and do not
/// start with whitespace (a stack trace's) `format` does not match, and how
/// many were looked at (blocking: they are read).
pub fn mismatches(file: &ParsedFile, format: &LogFormat) -> (usize, usize) {
    const LOOK: usize = 2000;
    let Ok(c) = compile_template(&format.template) else { return (0, 0) };
    let (mut miss, mut seen) = (0, 0);
    for i in 0..file.len().min(LOOK) {
        let Some(t) = file.line(i) else { continue };
        let line = t.to_string();
        if line.trim().is_empty() || line.starts_with([' ', '\t']) {
            continue;
        }
        seen += 1;
        if c.read(&line).is_none() {
            miss += 1;
        }
    }
    (miss, seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_compiles_and_reads_its_sample() {
        let samples = [
            "2026-12-07 10:05:12.481  INFO 4121 --- [nio-8080-exec-3] c.s.api.CheckoutController : POST /checkout took 182ms",
            "12-07 10:05:12.481  1234  1250 I ActivityManager: Start proc",
            "Dec  7 10:05:12 web-1 sshd[812]: Accepted publickey",
            r#"10.20.8.4 - - [07/Dec/2026:10:05:12 +0000] "GET /health HTTP/1.1" 200 3 "-" "curl/8""#,
            r#"{"time":"2026-12-07T10:05:12Z","level":"INFO","msg":"ready","pid":1}"#,
            "2026-12-07T10:05:12.481Z\tWARN\thttp://localhost:3000/app.js:42\tcart {id: 7, items: Array(2)}",
            r#"{"resourceSpans":[]}"#,
        ];
        assert_eq!(samples.len(), BUILT_IN.len());
        for (b, s) in BUILT_IN.iter().zip(samples) {
            let c = compile_template(b.2).unwrap_or_else(|e| panic!("{}: {}", b.1, e.message));
            assert!(c.read(s).is_some(), "{} reads {s}", b.1);
        }
    }

    #[test]
    fn otlp_json_lines_reads_as_telemetry_and_keeps_it() {
        assert_eq!(built_in(OTLP_FORMAT_ID).unwrap().telemetry, Some(TelemetrySpec::Otlp));
        assert_eq!(built_in("builtin-syslog").unwrap().telemetry, None);
        // An edited copy saved without it still reads as OTLP.
        let mut edited = built_in(OTLP_FORMAT_ID).unwrap();
        edited.telemetry = None;
        let lib = merge(&LogFormatStore { formats: vec![edited] });
        assert_eq!(lib.iter().find(|f| f.id == OTLP_FORMAT_ID).unwrap().telemetry, Some(TelemetrySpec::Otlp));
    }

    #[test]
    fn a_file_uses_the_format_its_name_matches() {
        let lib: Vec<LogFormat> = BUILT_IN.iter().map(|b| built_in(b.0).unwrap()).collect();
        assert_eq!(format_for(&lib, Path::new("/x/app-1.log")).map(|f| f.name), Some("Spring Boot".into()));
        assert_eq!(format_for(&lib, Path::new("/x/gateway.log")), None);
    }

    #[test]
    fn a_format_chosen_for_a_file_wins_over_its_name() {
        let lib: Vec<LogFormat> = BUILT_IN.iter().map(|b| built_in(b.0).unwrap()).collect();
        let mut c = FormatChoices::default();
        c.files.insert("/x/gateway.log".into(), FormatChoice::Format("builtin-syslog".into()));
        c.files.insert("/x/app-1.log".into(), FormatChoice::AutoDetect);
        c.files.insert("/x/app-2.log".into(), FormatChoice::Format("gone".into()));
        assert_eq!(format_with(&lib, &c, Path::new("/x/gateway.log")).map(|f| f.name), Some("syslog".into()));
        assert_eq!(format_with(&lib, &c, Path::new("/x/app-1.log")), None);
        // A chosen format no longer there: its name decides again.
        assert_eq!(format_with(&lib, &c, Path::new("/x/app-2.log")).map(|f| f.name), Some("Spring Boot".into()));
    }

    #[test]
    fn a_file_is_read_with_its_format() {
        let d = std::env::temp_dir().join(format!("log_nsh_formats_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("app.log");
        std::fs::write(&path, "2026-12-07 10:05:12.481  INFO 4121 --- [main] c.s.api.HealthCheck : ok\n").unwrap();
        let lib: Vec<LogFormat> = BUILT_IN.iter().map(|b| built_in(b.0).unwrap()).collect();
        let e = parsed_with(&lib, &path).unwrap().entry(0).unwrap();
        assert_eq!((e.tag(), e.payload()), ("c.s.api.HealthCheck", "ok"));
        // A format of the user's that reads the module from elsewhere wins once saved in its place.
        let mut mine = lib.clone();
        mine[0].template = "%{TIMESTAMP:timestamp} %{LEVEL:level} %{INT:module} %{GREEDY:message}".into();
        let e = parsed_with(&mine, &path).unwrap().entry(0).unwrap();
        assert_eq!(e.tag(), "4121");
        let _ = std::fs::remove_dir_all(&d);
    }
}
