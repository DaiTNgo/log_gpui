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

use crate::kit::*;
use crate::mcp::logbuf;
use crate::saved::SpaceKind;
use crate::state::Ws;
use nsh_core::prelude::*;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

/// How many warnings and errors of the app's log the file holds.
pub const LOG_LINES: usize = 50;
/// How many `nsh::fps` lines (one a second) the file holds.
pub const FPS_LINES: usize = 30;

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
    /// The latest `nsh::fps` messages, oldest first.
    pub fps: Vec<String>,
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

/// The text of the file. Pure: what goes in is `f`, with paths as file
/// names unless `full_paths`.
pub fn report(f: &Facts, full_paths: bool) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "log_nsh diagnostics");
    let _ = writeln!(o, "Saved: {}", f.saved);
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
        let rows = t.rows.map_or("rows unknown".to_string(), |n| format!("{n} rows"));
        let bytes = t.bytes.map_or("size unknown".to_string(), size_text);
        let _ = writeln!(o, "{}. {} · {} · {rows} · {bytes} · Log Format: {} · Live: {}", i + 1, t.kind, names.join(", "), scrub(&t.format, f, full_paths), if t.live { "yes" } else { "no" });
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
    for l in &f.fps {
        let _ = writeln!(o, "{l}");
    }
    let _ = writeln!(o);
    let _ = writeln!(o, "== App log: warnings and errors since launch (last {LOG_LINES}) ==");
    if f.log.is_empty() {
        let _ = writeln!(o, "none");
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
    let fps: Vec<String> = logbuf::query(log::Level::Info, Some("nsh::fps"), None, FPS_LINES).into_iter().map(|e| e.message).collect();
    let refresh_hz = fps.iter().rev().find_map(|l| refresh_of(l));
    let log: Vec<LogLine> = logbuf::query(log::Level::Warn, None, None, LOG_LINES)
        .into_iter()
        .map(|e| LogLine { time_ms: e.time_ms, level: e.level.as_str().to_string(), module: e.module, message: e.message })
        .collect();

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
        tabs.push(TabInfo { kind, files, rows: space.map(|sp| sp.len()), bytes, format, live });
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
        log,
        redact,
    }
}

/// Save Diagnostics…: asks where (a dated name), writes the file off the UI
/// thread and shows it in Finder / Explorer.
pub fn save(w: Ws) {
    w.root.run(|| {
        spawn(async move {
            let dialog = nsh_core::file_dialog::SaveDialog::new().file_name(default_file_name(chrono::Local::now().date_naive())).title("Save Diagnostics");
            let Ok(Some(path)) = nsh_core::element::pick_save_path(dialog).await else { return };
            let full = include_full_paths();
            let text = report(&gather(w), full);
            let to = path.clone();
            match crate::marks::write_off_ui(move || std::fs::write(&to, text)).await {
                Ok(()) => match nsh_core::element::reveal_path(path.clone()).await {
                    Ok(()) => w.say(format!("Saved diagnostics to {}", path.display())),
                    Err(e) => w.say(format!("Saved diagnostics to {}, but could not show it: {e}", path.display())),
                },
                Err(e) => w.say(format!("Could not save diagnostics: {e}")),
            }
        })
    });
}

/// The Palette's command.
pub fn command() -> crate::palette_ui::Command {
    crate::palette_ui::Command::new("diagnostics.save", "Diagnostics", "Save Diagnostics…", save)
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
            tabs: vec![TabInfo { kind: "file", files: vec![FileRef { name: "api.log".into(), path: "/Users/ann/work/api.log".into() }], rows: Some(7), bytes: Some(512), format: "Auto-detect".into(), live: false }],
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
        f.fps = vec!["fps 120/120 frame 1.21/1.10/2.40/3.90".into()];
        f.refresh_hz = refresh_of(&f.fps[0]);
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

    #[test]
    fn the_refresh_rate_comes_from_the_fps_line() {
        assert_eq!(refresh_of("fps 59/60 frame 1.0/1.0"), Some(60));
        assert_eq!(refresh_of("no numbers"), None);
    }
}
