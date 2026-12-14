//! Save Diagnostics… (openspec-less ticket `perf-diagnostics/03`): a plain
//! text file a user reads, then attaches to a bug report. Nothing leaves the
//! machine on its own.
//!
//! It holds: the app, the OS, the renderer, the display's refresh rate, the
//! window; each open tab (kind, size, rows, Log Format, Live); the settings
//! that differ from their defaults; the latest `nsh::fps` lines of the
//! performance monitor (a line saying it was off, and how to turn it on,
//! when there are none); and the warnings and errors of the app's own log.
//!
//! It never holds a line of any log the user opened, Search text, Highlight
//! Rule patterns, passwords, tokens or the host names of Devices (they are
//! counted). Paths show as file names unless "Include full paths" is ticked
//! (Settings, Appearance; off at every start). The report is built by the
//! pure [`report`] from a [`Facts`] that [`gather`] reads off the window, so
//! what goes in is testable without one. Free text (the app log's lines) is
//! also scrubbed: the words in [`Facts::redact`] (Device hosts and users,
//! the Search, Highlight Rule patterns) become `<redacted>`, and, without
//! full paths, every path becomes its file name.

use crate::activity::Crumb;
use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::Ctx;
use crate::kit::*;
use crate::mcp::logbuf;
use crate::saved::SpaceKind;
use crate::state::Ws;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many warnings and errors of the app's log the file holds.
pub const LOG_LINES: usize = 50;
/// How many `nsh::fps` lines (one a second) the file holds.
pub const FPS_LINES: usize = 30;

/// A frame (or gap) of at least this many milliseconds is slow.
pub const SLOW_MS: f64 = 100.0;
/// How far before a slow frame's line the breadcrumbs listed go.
pub const SLOW_LOOKBACK_MS: u64 = 3000;

/// The legend of an `nsh::fps` line, from nsh's own documentation
/// (nsh-platform-macos, `fps.rs`).
pub const FPS_LEGEND: [&str; 5] = [
    "Legend, one line a second: `fps A/B` = frames shown in that second / the display's refresh rate. Idle (nothing changes) reads low: not slowness.",
    "`frame`, `gap`, `tick`, `drain`, `canvas`, `js`, `core` are each four numbers in ms: mean/p50/p95/max. `frame` = main-thread time per shown frame; `gap` = time between shown frames;",
    "`tick` = display-link work (animations, batches that waited for the frame); `drain` = batches applied as they arrived; `canvas` = canvas drawing; `js`/`core` = per commit, the app's code / the core's work.",
    "`over N%` = share of frames over one refresh; `commits` = commits that second; `items` = mount items per commit; `engine` = engine-thread busy share; `cpu`/`gpu` = share of one core / GPU; `mem` = footprint; `gc n/ms` = idle collections in 10 s / the longest.",
    "`gap` and `over` are cumulative maxima, not that second's alone: an old spike can repeat on later lines. Lines with `fps 0` or `commits 0` are an idle app, not a stall. (Other platforms' lines differ: `fps N active a/b gap ... tick ... paint ...`.)",
];

/// What the file says when the monitor left no line in the app's log.
pub const MONITOR_OFF: &str = "The performance monitor was off, so there are no frame numbers. Turn it on in Settings › Appearance › Performance Monitor, use the app for a while, then save diagnostics again.";

/// "Include full paths" (Settings, Appearance): for this run only.
static FULL_PATHS: AtomicBool = AtomicBool::new(false);

pub fn include_full_paths() -> bool {
    FULL_PATHS.load(Ordering::Relaxed)
}

pub fn set_include_full_paths(on: bool) {
    FULL_PATHS.store(on, Ordering::Relaxed);
}

/// A file of a tab: its name, and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    pub name: String,
    pub path: String,
}

/// One open tab: never its lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabInfo {
    /// `file`, `Log Space` (several files) or `Live`.
    pub kind: &'static str,
    pub files: Vec<FileRef>,
    pub rows: Option<usize>,
    pub bytes: Option<u64>,
    /// Its lines are read (a tab not shown yet this run has none: unknown rows).
    pub loaded: bool,
    /// The tab showing now.
    pub active: bool,
    /// The Log Format's name ("Auto-detect" when none applies).
    pub format: String,
    pub live: bool,
}

/// One kept record of the app's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub time_ms: u64,
    pub level: String,
    pub module: String,
    pub message: String,
}

/// A record of the app's log with the time it was logged (ms since the epoch, UTC).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timed {
    pub time_ms: u64,
    pub message: String,
}

/// Everything the report is made of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// When it was saved, as text.
    pub saved: String,
    pub app: String,
    pub os: String,
    pub renderer: String,
    /// The display's refresh rate, when the monitor's line gave it.
    pub refresh_hz: Option<u32>,
    pub window: String,
    pub tabs: Vec<TabInfo>,
    pub devices: usize,
    /// `(key, value)` of each setting that is not at its default.
    pub changed: Vec<(String, String)>,
    /// The latest `nsh::fps` records, oldest first.
    pub fps: Vec<Timed>,
    /// What the user did lately, oldest first.
    pub activity: Vec<Crumb>,
    /// The latest warnings and errors, oldest first.
    pub log: Vec<LogLine>,
    /// Words that must not appear in free text: Device hosts, users and
    /// names, the Search, Highlight Rule patterns.
    pub redact: Vec<String>,
}

/// The file's default name, dated: `log_nsh-diagnostics-2026-12-13.txt`.
pub fn default_file_name(date: chrono::NaiveDate) -> String {
    format!("log_nsh-diagnostics-{}.txt", date.format("%Y-%m-%d"))
}

/// The renderer, from the OS and what the app's log said: Windows logs
/// "drawing with WARP" when it finds no hardware Direct3D device.
pub fn renderer_of(os: &str, log: &[String]) -> String {
    if log.iter().any(|m| m.contains("drawing with WARP")) {
        return "software (WARP): no hardware Direct3D device was found".to_string();
    }
    let api = match os {
        "macos" => "Metal",
        "windows" => "Direct3D hardware",
        _ => "hardware",
    };
    format!("GPU ({api}; no software-rendering fallback was logged)")
}

/// The display's refresh rate from an `nsh::fps` message: `fps 120/120 ...`,
/// the number after the slash.
pub fn refresh_of(fps_line: &str) -> Option<u32> {
    let rest = fps_line.trim_start().strip_prefix("fps ")?;
    let (_, rate) = rest.split_whitespace().next()?.split_once('/')?;
    rate.parse::<f32>().ok().filter(|r| *r > 0.0).map(|r| r.round() as u32)
}

/// `bytes` as "1.5 MB".
fn size_text(bytes: u64) -> String {
    log_core::units::format_bytes(bytes)
}

/// The last component of a path written with `/` or `\`.
fn file_name_of(path: &str) -> &str {
    path.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(path)
}

/// A token of free text that is a path: `/var/log/a`, `~/a`, `C:\a`, `\\host\a`.
fn is_path(t: &str) -> bool {
    let b = t.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    drive || t.starts_with("\\\\") || t.starts_with("~/") || (t.starts_with('/') && t[1..].contains(['/', '.']))
}

/// Every path in `s` as its file name.
fn short_paths(s: &str) -> String {
    let delim = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '<' | '>' | ',' | ';' | '=' | '{' | '}');
    let mut out = String::with_capacity(s.len());
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        if token.is_empty() {
            return;
        }
        let body = token.trim_end_matches([':', '.']);
        let tail = &token[body.len()..];
        if is_path(body) {
            out.push_str(file_name_of(body));
            out.push_str(tail);
        } else {
            out.push_str(token);
        }
        token.clear();
    };
    for c in s.chars() {
        if delim(c) {
            flush(&mut token, &mut out);
            out.push(c);
        } else {
            token.push(c);
        }
    }
    flush(&mut token, &mut out);
    out
}

/// `text` with each word of `redact` (any case, three characters or more)
/// replaced by `<redacted>`.
fn redacted(text: &str, redact: &[String]) -> String {
    let mut s = text.to_string();
    for word in redact {
        let word = word.trim();
        if word.chars().count() < 3 {
            continue;
        }
        let (lower_word, mut out, mut from) = (word.to_ascii_lowercase(), String::new(), 0);
        let lower = s.to_ascii_lowercase();
        // ASCII lowercasing keeps every byte offset.
        while let Some(at) = lower[from..].find(&lower_word) {
            out.push_str(&s[from..from + at]);
            out.push_str("<redacted>");
            from += at + lower_word.len();
        }
        out.push_str(&s[from..]);
        s = out;
    }
    s
}

fn scrub(text: &str, f: &Facts, full_paths: bool) -> String {
    let s = redacted(text, &f.redact);
    if full_paths { s } else { short_paths(&s) }
}

fn clock_of(ms: u64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms as i64).map(|t| t.format("%H:%M:%S%.3f UTC").to_string()).unwrap_or_default()
}

/// The number after `key` in an `nsh::fps` message.
fn num_after(msg: &str, key: &str) -> Option<f64> {
    let mut it = msg.split_whitespace();
    it.find(|t| *t == key)?;
    it.next()?.trim_end_matches('%').split('/').next()?.parse().ok()
}

/// The max (fourth number) of the `a/b/c/d` after `key`.
fn max_after(msg: &str, key: &str) -> Option<f64> {
    let mut it = msg.split_whitespace();
    it.find(|t| *t == key)?;
    it.next()?.split('/').nth(3)?.parse().ok()
}

/// One slow stretch found in the monitor's lines.
#[derive(Clone, Debug, PartialEq)]
pub struct SlowFrame {
    pub time_ms: u64,
    /// What was slow, as text: `frame max 602.2 ms, drain max 602.2 ms`.
    pub what: String,
    /// The breadcrumbs from `SLOW_LOOKBACK_MS` before the line up to it.
    pub before: Vec<Crumb>,
}

/// The lines of `fps` (oldest first) whose frame max or drain max is over
/// `threshold_ms`, or whose gap max is over it and has grown since the line
/// before (it is a cumulative maximum, so a repeat is not new). A line with
/// no frames or no commits is an idle app and is not flagged. Each comes with
/// the `crumbs` within `SLOW_LOOKBACK_MS` before its time.
pub fn slow_frames(fps: &[Timed], crumbs: &[Crumb], threshold_ms: f64) -> Vec<SlowFrame> {
    let mut out = Vec::new();
    let mut prev_gap = 0.0_f64;
    for l in fps {
        let m = &l.message;
        let gap = max_after(m, "gap").unwrap_or(0.0);
        let grew = gap > prev_gap;
        prev_gap = prev_gap.max(gap);
        let active = num_after(m, "fps").is_some_and(|n| n > 0.0) && num_after(m, "commits").is_none_or(|n| n > 0.0);
        if !active {
            continue;
        }
        let mut what = Vec::new();
        for (key, name) in [("frame", "frame max"), ("drain", "drain max"), ("tick", "tick max")] {
            if let Some(v) = max_after(m, key).filter(|v| *v > threshold_ms) {
                what.push(format!("{name} {v:.1} ms"));
            }
        }
        if grew && gap > threshold_ms {
            what.push(format!("gap max {gap:.1} ms (new)"));
        }
        if what.is_empty() {
            continue;
        }
        let from = l.time_ms.saturating_sub(SLOW_LOOKBACK_MS);
        let before = crumbs.iter().filter(|c| c.time_ms >= from && c.time_ms <= l.time_ms).cloned().collect();
        out.push(SlowFrame { time_ms: l.time_ms, what: what.join(", "), before });
    }
    out
}

/// The text of the file. Pure: what goes in is `f`, with paths as file
/// names unless `full_paths`.
pub fn report(f: &Facts, full_paths: bool) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "log_nsh diagnostics");
    let _ = writeln!(o, "Saved: {}", f.saved);
    let _ = writeln!(o, "Times in this file are UTC (the Saved line shows this computer's offset).");
    let _ = writeln!(o, "This file holds no line of any log you opened, no Search text, no Highlight Rule patterns,");
    let _ = writeln!(o, "no passwords or tokens, and no Device host names. Read it before you send it anywhere.");
    let _ = writeln!(o);
    let _ = writeln!(o, "== App ==");
    let _ = writeln!(o, "Version: {}", f.app);
    let _ = writeln!(o, "OS: {}", f.os);
    let _ = writeln!(o, "Renderer: {}", f.renderer);
    match f.refresh_hz {
        Some(hz) => {
            let _ = writeln!(o, "Display refresh rate: {hz} Hz");
        }
        None => {
            let _ = writeln!(o, "Display refresh rate: unknown (the performance monitor tells it while it is on)");
        }
    }
    let _ = writeln!(o, "Window: {}", f.window);
    let _ = writeln!(o, "Paths: {}", if full_paths { "full paths (you ticked Include full paths)" } else { "file names only" });
    let _ = writeln!(o);
    let _ = writeln!(o, "== Tabs ({}) ==", f.tabs.len());
    for (i, t) in f.tabs.iter().enumerate() {
        let names: Vec<String> = t.files.iter().map(|x| if full_paths && !t.live { x.path.clone() } else { x.name.clone() }).map(|n| scrub(&n, f, full_paths)).collect();
        let rows = match (t.rows, t.live, t.loaded) {
            (Some(n), _, _) => format!("{n} rows"),
            (None, true, false) => "rows unknown (Live tab not connected yet: it reads when shown)".to_string(),
            (None, true, true) => "rows unknown (Live tab: nothing read yet)".to_string(),
            (None, false, false) => "rows unknown (not loaded yet: a tab is read when first shown)".to_string(),
            (None, false, true) => "rows unknown".to_string(),
        };
        let bytes = match (t.bytes, t.live) {
            (Some(n), _) => size_text(n),
            (None, true) => "size unknown (Live: lines come from a Device, there is no file size)".to_string(),
            (None, false) => "size unknown (a file could not be read on disk: moved, or inside an Archive)".to_string(),
        };
        let mark = if t.active { "* " } else { "" };
        let _ = writeln!(o, "{mark}{}. {} · {} · {rows} · {bytes} · Log Format: {} · Live: {}{}", i + 1, t.kind, names.join(", "), scrub(&t.format, f, full_paths), if t.live { "yes" } else { "no" }, if t.active { " · ACTIVE" } else { "" });
    }
    if !f.tabs.iter().any(|t| t.active) {
        let _ = writeln!(o, "Active tab: none (no tab showing)");
    }
    let _ = writeln!(o, "Devices: {} (names and hosts left out)", f.devices);
    let _ = writeln!(o);
    let _ = writeln!(o, "== Settings that differ from their defaults ==");
    if f.changed.is_empty() {
        let _ = writeln!(o, "none");
    }
    for (k, v) in &f.changed {
        let _ = writeln!(o, "{k} = {}", scrub(v, f, full_paths));
    }
    let _ = writeln!(o);
    let _ = writeln!(o, "== Performance monitor (latest nsh::fps lines) ==");
    if f.fps.is_empty() {
        let _ = writeln!(o, "{MONITOR_OFF}");
    }
    if !f.fps.is_empty() {
        for l in FPS_LEGEND {
            let _ = writeln!(o, "{l}");
        }
    }
    for l in &f.fps {
        let _ = writeln!(o, "{} {}", clock_of(l.time_ms), l.message);
    }
    let _ = writeln!(o);
    let slow = slow_frames(&f.fps, &f.activity, SLOW_MS);
    let _ = writeln!(o, "== Slow frames (frame, drain or tick max over {SLOW_MS:.0} ms; idle lines left out) ==");
    if slow.is_empty() {
        let _ = writeln!(o, "{}", if f.fps.is_empty() { "no monitor lines to judge" } else { "none in the lines above" });
    }
    for s in &slow {
        let _ = writeln!(o, "{} {}", clock_of(s.time_ms), s.what);
        if s.before.is_empty() {
            let _ = writeln!(o, "    no activity noted in the {} s before", SLOW_LOOKBACK_MS / 1000);
        }
        for c in &s.before {
            let _ = writeln!(o, "    {} {} {}", clock_of(c.time_ms), c.kind, scrub(&c.detail, f, full_paths));
        }
    }
    let _ = writeln!(o);
    let _ = writeln!(o, "== Recent activity (last {} breadcrumbs: names and counts only) ==", crate::activity::CAPACITY);
    if f.activity.is_empty() {
        let _ = writeln!(o, "none noted since launch");
    }
    for c in &f.activity {
        let _ = writeln!(o, "{} {} {}", clock_of(c.time_ms), c.kind, scrub(&c.detail, f, full_paths));
    }
    let _ = writeln!(o);
    let _ = writeln!(o, "== App log: warnings and errors since launch (last {LOG_LINES}) ==");
    if f.log.is_empty() {
        let _ = writeln!(o, "none{}", if slow.is_empty() { "" } else { " (a slow frame is not logged as a warning: see Slow frames above)" });
    }
    for l in &f.log {
        let _ = writeln!(o, "{} {} {}: {}", clock_of(l.time_ms), l.level, l.module, scrub(&l.message, f, full_paths));
    }
    o
}

/// Reads the window and the app's log for the report. On the UI thread.
pub fn gather(w: Ws) -> Facts {
    let os = nsh_core::element::os();
    let (major, minor) = nsh_core::element::os_version();
    let os = format!("{} {major}.{minor}", os.name());
    let info = nsh_core::element::app_info();
    let version = info.as_ref().and_then(|i| i.version.clone()).unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    let dev = info.as_ref().map_or(cfg!(debug_assertions), |i| i.development);
    let app = match info.as_ref().and_then(|i| i.build) {
        Some(b) => format!("{version} (build {b}), {}", if dev { "dev" } else { "release" }),
        None => format!("{version}, {}", if dev { "dev" } else { "release" }),
    };
    let size = untracked(nsh_core::element::window);
    let window = format!("{} x {} pt, pixel ratio {}", size.width.0.round(), size.height.0.round(), untracked(nsh_core::element::pixel_ratio));

    let info_log = logbuf::query(log::Level::Info, None, None, logbuf::MAX_LIMIT);
    let messages: Vec<String> = info_log.iter().map(|e| e.message.clone()).collect();
    let renderer = renderer_of(os.split(' ').next().unwrap_or(""), &messages);
    let fps: Vec<Timed> = logbuf::query(log::Level::Info, Some("nsh::fps"), None, FPS_LINES).into_iter().map(|e| Timed { time_ms: e.time_ms, message: e.message }).collect();
    let refresh_hz = fps.iter().rev().find_map(|l| refresh_of(&l.message));
    let log: Vec<LogLine> = logbuf::query(log::Level::Warn, None, None, LOG_LINES)
        .into_iter()
        .map(|e| LogLine { time_ms: e.time_ms, level: e.level.as_str().to_string(), module: e.module, message: e.message })
        .collect();

    let shown = w.file.with_untracked(|f| f.as_ref().map(|f| (f.id, f.part)));
    let mut tabs = Vec::new();
    for t in w.tabs.get_untracked() {
        let Some(e) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == t.space).cloned()) else { continue };
        let live = e.kind == SpaceKind::Live;
        let names: Vec<String> = (0..e.sources.len()).map(|i| e.names.get(i).cloned().unwrap_or_default()).collect();
        let loaded = e.loaded.clone();
        // A File View is the one file; a Log Space, every file.
        let picked: Vec<usize> = match t.part {
            Some(i) => vec![i],
            None => (0..e.sources.len()).collect(),
        };
        let files: Vec<FileRef> = picked
            .iter()
            .map(|&i| {
                let path = loaded.as_ref().and_then(|sp| sp.files.get(i)).map(|f| f.path.display().to_string()).unwrap_or_else(|| e.sources.get(i).map(|s| s.label()).unwrap_or_default());
                let name = loaded.as_ref().and_then(|sp| sp.files.get(i)).map(|f| f.name.clone()).or_else(|| names.get(i).cloned()).filter(|n| !n.is_empty()).unwrap_or_else(|| file_name_of(&path).to_string());
                FileRef { name, path }
            })
            .collect();
        let space = match (t.part, loaded.as_ref()) {
            (Some(i), Some(sp)) => sp.alone(i),
            (None, Some(sp)) => Some(sp.clone()),
            _ => None,
        };
        let bytes = if live { None } else { files.iter().map(|f| std::fs::metadata(&f.path).ok().map(|m| m.len())).sum::<Option<u64>>() };
        let format = space.as_ref().and_then(|sp| sp.reading.format.as_ref().map(|f| f.name.clone())).unwrap_or_else(|| "Auto-detect".to_string());
        let kind = if live { "Live" } else if files.len() > 1 { "Log Space" } else { "file" };
        let active = shown == Some((t.space, t.part));
        tabs.push(TabInfo { kind, files, rows: space.as_ref().map(|sp| sp.len()), bytes, loaded: space.is_some(), active, format, live });
    }

    let devices = crate::device::Store::load().devices();
    let mut redact: Vec<String> = Vec::new();
    for d in &devices {
        redact.extend([d.host.clone(), d.user.clone(), d.name.clone(), d.adb_serial.clone(), d.serial_port.clone()]);
    }
    redact.push(w.query.get_untracked());
    w.fh.rules.with_untracked(|v| redact.extend(v.iter().map(|r| r.text.clone())));

    Facts {
        saved: chrono::Local::now().format("%Y-%m-%d %H:%M:%S %:z").to_string(),
        app,
        os,
        renderer,
        refresh_hz,
        window,
        tabs,
        devices: devices.len(),
        changed: w.set.prefs.with_untracked(|p| p.changed()),
        fps,
        activity: crate::activity::snapshot(),
        log,
        redact,
    }
}

/// What Save Diagnostics… takes instead of the save dialog.
const SAVE_ARGS: &[Arg] = &[Arg::required("path", ArgKind::Path, "The text file to write (made, or replaced). It holds no line of the logs, no Search or Highlight text, no passwords and no Device hosts.")];

/// Save Diagnostics…: asks where (a dated name) and saves there; the
/// button of Settings › Appearance too.
pub fn save(w: Ws) {
    let _ = save_cmd(&Ctx::shown(w));
}

/// Save Diagnostics… with `path`: writes the file off the UI thread and
/// shows it in Finder / Explorer (not for an agent). Without, the save
/// dialog asks where; it calls this again with the place picked. The
/// app's, not a View's: whatever the View.
fn save_cmd(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    let Some(typed) = cx.text("path") else {
        crate::activity::record("save-diagnostics", "asked".to_string());
        let cx = cx.clone();
        w.root.run(|| {
            spawn(async move {
                let dialog = nsh_core::file_dialog::SaveDialog::new().file_name(default_file_name(chrono::Local::now().date_naive())).title("Save Diagnostics");
                let Ok(Some(path)) = nsh_core::element::pick_save_path(dialog).await else { return };
                let _ = save_cmd(&cx.with_args(json!({ "path": path.to_string_lossy().into_owned() })));
            })
        });
        return Ok(Value::Null);
    };
    let path = crate::picker::expand(typed.trim());
    if path.is_dir() {
        return Err(format!("{} is a folder: give the file's path", path.display()));
    }
    let full = include_full_paths();
    let text = report(&gather(w), full);
    let reveal = cx.actor.is_none();
    let out = json!({ "path": path.to_string_lossy().into_owned() });
    w.root.run(|| {
        spawn(async move {
            let to = path.clone();
            match crate::marks::write_off_ui(move || std::fs::write(&to, text)).await {
                Ok(()) if !reveal => w.say(format!("Saved diagnostics to {}", path.display())),
                Ok(()) => match nsh_core::element::reveal_path(path.clone()).await {
                    Ok(()) => w.say(format!("Saved diagnostics to {}", path.display())),
                    Err(e) => w.say(format!("Saved diagnostics to {}, but could not show it: {e}", path.display())),
                },
                Err(e) => w.say(format!("Could not save diagnostics: {e}")),
            }
        })
    });
    Ok(out)
}

/// The Palette's command.
pub fn command() -> crate::palette_ui::Command {
    crate::palette_ui::Command { asks: true, args: SAVE_ARGS, ..crate::palette_ui::Command::view("diagnostics.save", "Diagnostics", "Save Diagnostics…", save_cmd) }
}

/// Under the rows of Appearance: the button, its tick, and what the file holds.
pub fn settings_block(w: Ws) -> View {
    let full = signal(include_full_paths());
    view()
        .pt(px(sp::XL))
        .gap(px(sp::SM))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .test_id("diagnostics")
        .child(ui("Diagnostics").text_size(px(font::LG)).font_weight(weight::medium()))
        .child(
            ui("Save a text file with the app's version, OS, renderer, the tabs' sizes, the settings you changed, the monitor's latest numbers and the app's warnings. It holds no line of your logs, no Search or Highlight text, no passwords and no Device hosts. Read it, then attach it to a report; nothing is sent by the app.")
                .whitespace_normal()
                .text_size(px(font::SM))
                .text_color(rgb(pal::HINT.get())),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::XL))
                .child(action_btn("Save Diagnostics…", "diagnostics-save", false, move || save(w)))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(sp::SM))
                        .cursor_pointer()
                        .label("Include full paths")
                        .test_id("diagnostics-full-paths")
                        .on_press(move || {
                            let on = !full.get_untracked();
                            set_include_full_paths(on);
                            full.set(on);
                        })
                        .child(dynamic(move || switch(full.get()).w(px(28.0)).h(px(16.0))))
                        .child(ui("Include full paths (file names only otherwise)").text_size(px(font::SM)).text_color(rgb(pal::FG2.get()))),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            saved: "2026-12-13 10:00:00 +00:00".into(),
            app: "0.1.0, dev".into(),
            os: "macos 26.2".into(),
            renderer: "GPU".into(),
            window: "1440 x 900 pt, pixel ratio 2".into(),
            tabs: vec![TabInfo { kind: "file", files: vec![FileRef { name: "api.log".into(), path: "/Users/ann/work/api.log".into() }], rows: Some(7), bytes: Some(512), loaded: true, active: true, format: "Auto-detect".into(), live: false }],
            devices: 2,
            ..Facts::default()
        }
    }

    #[test]
    fn paths_show_as_file_names_unless_full_paths() {
        let f = facts();
        let short = report(&f, false);
        assert!(short.contains("api.log") && !short.contains("/Users/ann"), "{short}");
        let full = report(&f, true);
        assert!(full.contains("/Users/ann/work/api.log"), "{full}");
    }

    #[test]
    fn the_monitor_off_says_how_to_turn_it_on() {
        let r = report(&facts(), false);
        assert!(r.contains("Settings › Appearance › Performance Monitor") && r.contains("was off"), "{r}");
        let mut f = facts();
        f.fps = vec![Timed { time_ms: 0, message: "fps 120/120 frame 1.21/1.10/2.40/3.90".into() }];
        f.refresh_hz = refresh_of(&f.fps[0].message);
        let r = report(&f, false);
        assert!(r.contains("fps 120/120") && !r.contains("was off") && r.contains("120 Hz"), "{r}");
    }

    #[test]
    fn free_text_loses_hosts_search_and_paths() {
        let mut f = facts();
        f.redact = vec!["prod-db.corp.example".into(), "hunter2-needle".into()];
        f.log = vec![
            LogLine { time_ms: 0, level: "WARN".into(), module: "log_nsh::live".into(), message: "Device prod-db.corp.example failed: /var/log/secret dir/app.log, C:\\Users\\ann\\x.log and ~/a/b.log; Hunter2-NEEDLE".into() },
        ];
        let r = report(&f, false);
        for gone in ["prod-db.corp.example", "hunter2-needle", "/var/log", "C:\\Users", "~/a"] {
            assert!(!r.to_lowercase().contains(&gone.to_lowercase()), "{gone} in {r}");
        }
        assert!(r.contains("<redacted>") && r.contains("x.log") && r.contains("b.log"), "{r}");
        // Full paths keep paths, never the redacted words.
        let r = report(&f, true);
        assert!(r.contains("/var/log/secret") && !r.contains("prod-db.corp.example"), "{r}");
    }

    #[test]
    fn devices_are_counted_and_the_name_is_dated() {
        assert!(report(&facts(), false).contains("Devices: 2"));
        assert_eq!(default_file_name(chrono::NaiveDate::from_ymd_opt(2026, 12, 13).unwrap()), "log_nsh-diagnostics-2026-12-13.txt");
    }

    #[test]
    fn the_renderer_says_warp_when_the_app_log_does() {
        assert!(renderer_of("windows", &["no hardware Direct3D device (x); drawing with WARP".into()]).starts_with("software (WARP)"));
        assert!(renderer_of("macos", &[]).starts_with("GPU (Metal"));
    }

    fn fps_at(time_ms: u64, message: &str) -> Timed {
        Timed { time_ms, message: message.into() }
    }

    fn crumb(time_ms: u64, kind: &str, detail: &str) -> Crumb {
        Crumb { time_ms, kind: kind.into(), detail: detail.into() }
    }

    const CALM: &str = "fps 118/120 frame 1.21/1.10/2.40/3.90 gap 8.33/8.33/8.40/9.00 over 2% tick 0.4/0.4/0.5/0.9 drain 0.3/0.3/0.4/0.8 canvas 0.2/0.2/0.3/0.4 commits 20";
    const STALL: &str = "fps 30/120 frame 20.0/1.10/2.40/602.23 gap 8.33/8.33/8.40/9.00 over 2% tick 0.4/0.4/0.5/0.9 drain 20.0/0.3/0.4/602.22 canvas 0.2/0.2/0.3/0.4 commits 12";

    #[test]
    fn a_stall_is_found_with_what_came_before_it() {
        let fps = [fps_at(10_000, CALM), fps_at(11_000, STALL), fps_at(12_000, CALM)];
        let crumbs = [crumb(7_000, "open-file", "old"), crumb(8_500, "switch-tab", "tab 2 of 3"), crumb(10_900, "search-run", "5 matches"), crumb(11_500, "close-tab", "later")];
        let slow = slow_frames(&fps, &crumbs, SLOW_MS);
        assert_eq!(slow.len(), 1, "{slow:?}");
        assert_eq!(slow[0].time_ms, 11_000);
        assert!(slow[0].what.contains("frame max 602.2") && slow[0].what.contains("drain max 602.2"), "{}", slow[0].what);
        let kinds: Vec<&str> = slow[0].before.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(kinds, ["switch-tab", "search-run"]);
    }

    #[test]
    fn idle_lines_and_repeated_gap_maxima_are_not_stalls() {
        let idle = "fps 0/120 frame 0.00/0.00/0.00/0.00 gap 0.0/0.0/0.0/450.0 over 0% commits 0";
        let a = "fps 60/120 frame 1.0/1.0/1.0/2.0 gap 8.0/8.0/8.0/300.0 over 1% commits 5";
        let b = "fps 60/120 frame 1.0/1.0/1.0/2.0 gap 8.0/8.0/8.0/300.0 over 1% commits 5";
        let slow = slow_frames(&[fps_at(1, idle), fps_at(2, a), fps_at(3, b)], &[], SLOW_MS);
        // The idle line is skipped; its gap max of 450 is not new for the lines after it.
        assert!(slow.is_empty(), "{slow:?}");
        let grew = slow_frames(&[fps_at(1, CALM), fps_at(2, a), fps_at(3, b)], &[], SLOW_MS);
        assert_eq!(grew.len(), 1, "a gap max seen once: {grew:?}");
        assert_eq!(grew[0].time_ms, 2);
    }

    #[test]
    fn the_report_ties_the_stall_to_the_active_tab_and_breadcrumbs() {
        let mut f = facts();
        f.tabs.push(TabInfo { kind: "Live", files: vec![FileRef { name: "svc".into(), path: "svc".into() }], rows: None, bytes: None, loaded: false, active: false, format: "Auto-detect".into(), live: true });
        f.fps = vec![fps_at(11_000, STALL)];
        f.activity = vec![crumb(10_000, "open-file", "1 file(s)")];
        let r = report(&f, false);
        assert!(r.contains("* 1.") && r.contains("ACTIVE") && r.contains("rows unknown (Live tab not connected") && r.contains("size unknown (Live"), "{r}");
        assert!(r.contains("Legend") && r.contains("cumulative maxima") && r.contains("== Slow frames") && r.contains("== Recent activity"), "{r}");
        assert!(r.contains("00:00:11.000 UTC fps 30/120") && r.contains("open-file"), "{r}");
        assert!(r.contains("not logged as a warning"), "{r}");
    }

    #[test]
    fn breadcrumbs_are_scrubbed_like_other_free_text() {
        let mut f = facts();
        f.redact = vec!["prod-db.corp.example".into()];
        f.activity = vec![crumb(1, "live-connect", "to prod-db.corp.example from /Users/ann/x.log")];
        let r = report(&f, false);
        assert!(!r.contains("prod-db.corp.example") && !r.contains("/Users/ann") && r.contains("<redacted>"), "{r}");
    }

    #[test]
    fn the_refresh_rate_comes_from_the_fps_line() {
        assert_eq!(refresh_of("fps 59/60 frame 1.0/1.0"), Some(60));
        assert_eq!(refresh_of("no numbers"), None);
    }
}
