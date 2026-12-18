//! The Advanced options of a Logcat (openspec `logcat-advanced`): what the
//! user chose beyond buffers and apps, and what each line then carries.
//!
//! The command built from these is in `remote::command` (`PresetFields::Logcat`
//! holds a `LogcatAdvanced`); the built-in Log Format of a layout is named by
//! `LogcatLayout::format_id` and defined in `log_format.rs` / log_nsh
//! `formats.rs`.

use serde::{Deserialize, Serialize};

/// Time precision of the date on each line (`-v usec`, `-v nsec`), or seconds
/// since boot (`-v monotonic`) instead of a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogcatTime {
    /// Milliseconds (logcat's default).
    #[default]
    Ms,
    /// Microseconds, `-v usec`.
    Us,
    /// Nanoseconds, `-v nsec`.
    Ns,
    /// Seconds since boot instead of a date, `-v monotonic`.
    SinceBoot,
}

/// The line layout, `-v <word>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogcatLayout {
    #[default]
    Threadtime,
    Time,
    Brief,
    Process,
    Tag,
    Thread,
    Raw,
    Long,
}

impl LogcatLayout {
    pub const ALL: [LogcatLayout; 8] = [
        LogcatLayout::Threadtime,
        LogcatLayout::Time,
        LogcatLayout::Brief,
        LogcatLayout::Process,
        LogcatLayout::Tag,
        LogcatLayout::Thread,
        LogcatLayout::Raw,
        LogcatLayout::Long,
    ];

    /// The word of `-v <word>`, also the name shown in the fields.
    pub fn word(self) -> &'static str {
        match self {
            LogcatLayout::Threadtime => "threadtime",
            LogcatLayout::Time => "time",
            LogcatLayout::Brief => "brief",
            LogcatLayout::Process => "process",
            LogcatLayout::Tag => "tag",
            LogcatLayout::Thread => "thread",
            LogcatLayout::Raw => "raw",
            LogcatLayout::Long => "long",
        }
    }

    /// The id of the built-in Log Format that reads this layout (log_nsh
    /// `formats.rs`); `None` for `raw`, whose lines are messages only.
    pub fn format_id(self) -> Option<&'static str> {
        match self {
            LogcatLayout::Threadtime => Some("builtin-logcat"),
            LogcatLayout::Time => Some("builtin-logcat-time"),
            LogcatLayout::Brief => Some("builtin-logcat-brief"),
            LogcatLayout::Process => Some("builtin-logcat-process"),
            LogcatLayout::Tag => Some("builtin-logcat-tag"),
            LogcatLayout::Thread => Some("builtin-logcat-thread"),
            LogcatLayout::Raw => None,
            LogcatLayout::Long => Some("builtin-logcat-long"),
        }
    }
}

/// The id of the built-in format for the text Android Studio copies.
pub const STUDIO_FORMAT_ID: &str = "builtin-logcat-studio";

/// What the user set under "Advanced…". All defaults: the Logcat runs as one
/// without Advanced (`is_default`). Stored with `serde(default)`: older data
/// reads as all defaults.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LogcatAdvanced {
    /// Filter specs, words of `Tag:Level` (`OkHttp:D *:S`); empty: none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub device_filter: String,
    /// `--pid <n>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// `-e <regex>`; empty: none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub regex: String,
    pub time: LogcatTime,
    pub layout: LogcatLayout,
    /// Free text added at the end of the command, split as a shell would.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub extra: String,
}

impl LogcatAdvanced {
    /// No Advanced option set: the Logcat runs as one without the part.
    pub fn is_default(&self) -> bool {
        *self == LogcatAdvanced::default()
    }

    /// Whether lines are left out on the device (a filter spec, `--pid`, `-e`).
    /// `extra` is not looked into: it may hold filter specs too, so any
    /// non-empty `extra` counts.
    pub fn filters_on_device(&self) -> bool {
        !self.device_filter.trim().is_empty() || self.pid.is_some() || !self.regex.trim().is_empty() || !self.extra.trim().is_empty()
    }

    /// The options one per line, for a tooltip (`layout: time`,
    /// `filter on device: OkHttp:D *:S`, …); empty for all defaults.
    pub fn summary(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        if self.layout != LogcatLayout::default() {
            out.push(format!("layout: {}", self.layout.word()));
        }
        match self.time {
            LogcatTime::Ms => {}
            LogcatTime::Us => out.push("time: µs".into()),
            LogcatTime::Ns => out.push("time: ns".into()),
            LogcatTime::SinceBoot => out.push("time: since boot".into()),
        }
        if !self.device_filter.trim().is_empty() {
            out.push(format!("filter on device: {}", self.device_filter.trim()));
        }
        if let Some(p) = self.pid {
            out.push(format!("pid: {p}"));
        }
        if !self.regex.trim().is_empty() {
            out.push(format!("regex: {}", self.regex.trim()));
        }
        if !self.extra.trim().is_empty() {
            out.push(format!("extra: {}", self.extra.trim()));
        }
        out.join("\n")
    }
}

/// What a line of a Logcat carries, from its options (design decision 3).
/// Features ask this, not the layout name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogcatShape {
    /// A date (not "since boot", not layouts brief/tag/process/thread/raw).
    pub date: bool,
    pub pid: bool,
    pub tid: bool,
    pub tag: bool,
    /// Seconds since boot in an `uptime` column (`-v monotonic`).
    pub uptime: bool,
}

impl LogcatShape {
    pub fn of(a: &LogcatAdvanced) -> LogcatShape {
        use LogcatLayout::*;
        let layout_has_date = matches!(a.layout, Threadtime | Time | Long);
        let since_boot = a.time == LogcatTime::SinceBoot;
        LogcatShape {
            date: layout_has_date && !since_boot,
            pid: !matches!(a.layout, Tag | Raw),
            tid: matches!(a.layout, Threadtime | Thread | Long),
            tag: !matches!(a.layout, Process | Thread | Raw),
            uptime: since_boot && layout_has_date,
        }
    }

    /// The tooltip of a greyed feature, or `None` when the feature works.
    pub fn why_no_pid(a: &LogcatAdvanced) -> Option<String> {
        (!Self::of(a).pid).then(|| format!("the app filter needs a pid on each line: layout {} has none", a.layout.word()))
    }

    pub fn why_no_tag(a: &LogcatAdvanced) -> Option<String> {
        (!Self::of(a).tag).then(|| format!("this Logcat's lines have no tag column (layout {})", a.layout.word()))
    }

    pub fn why_no_date_to_resume(a: &LogcatAdvanced) -> Option<String> {
        (!Self::of(a).date).then(|| "on reconnect this Logcat reads from then on: lines in between may be missing".to_string())
    }
}

/// The first Android release (major number) that takes each option the
/// fields can add: from AOSP history, NOT verified on emulators (task 1.1 of
/// `logcat-advanced`); see design.md, Risks. A word that is not here is taken
/// by every release the app reads.
const FIRST_RELEASE: [(&str, u32); 5] = [("-v usec", 5), ("-v nsec", 7), ("-v monotonic", 7), ("--pid", 7), ("-e", 7)];

/// The major number of `ro.build.version.release` (`7`, `7.1.2`, `14`); `None`
/// when it has none (empty, or a codename of a preview release).
fn release_major(release: &str) -> Option<u32> {
    let digits: String = release.trim().chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// The `-v` words and options of `a` that Android `android_release` (what
/// `ro.build.version.release` gives: `"7"`, `"7.1.2"`, `"14"`, or `""`) does
/// not take, in the words of the command (`-v usec`, `-v nsec`,
/// `-v monotonic`, `--pid`, `-e`). An empty or unknown release takes all.
/// Only the fields are looked at, not Extra arguments.
pub fn unsupported_words(android_release: &str, a: &LogcatAdvanced) -> Vec<&'static str> {
    let Some(major) = release_major(android_release) else {
        return Vec::new();
    };
    let mut used: Vec<&'static str> = Vec::new();
    match a.time {
        LogcatTime::Ms => {}
        LogcatTime::Us => used.push("-v usec"),
        LogcatTime::Ns => used.push("-v nsec"),
        LogcatTime::SinceBoot => used.push("-v monotonic"),
    }
    if a.pid.is_some() {
        used.push("--pid");
    }
    if !a.regex.trim().is_empty() {
        used.push("-e");
    }
    used.retain(|w| FIRST_RELEASE.iter().any(|(name, first)| name == w && major < *first));
    used
}

/// What a Logcat that ended on a word its device does not take says:
/// `pixel-7 (Android 6) does not take -v usec`.
pub fn unsupported_message(device: &str, android_release: &str, word: &str) -> String {
    format!("{device} (Android {}) does not take {word}", android_release.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_androids_lack_the_newer_words() {
        let a = LogcatAdvanced { time: LogcatTime::Us, pid: Some(1), regex: "x".into(), ..Default::default() };
        assert_eq!(unsupported_words("4.4.4", &a), vec!["-v usec", "--pid", "-e"]);
        assert_eq!(unsupported_words("6.0.1", &a), vec!["--pid", "-e"]);
        assert!(unsupported_words("7", &a).is_empty());
        assert!(unsupported_words("7.1.2", &a).is_empty());
        assert!(unsupported_words("14", &a).is_empty());
        let ns = LogcatAdvanced { time: LogcatTime::Ns, ..Default::default() };
        assert_eq!(unsupported_words("6", &ns), vec!["-v nsec"]);
        let boot = LogcatAdvanced { time: LogcatTime::SinceBoot, ..Default::default() };
        assert_eq!(unsupported_words("6", &boot), vec!["-v monotonic"]);
    }

    #[test]
    fn an_unknown_release_or_default_options_lack_nothing() {
        let a = LogcatAdvanced { time: LogcatTime::Ns, pid: Some(1), regex: "x".into(), ..Default::default() };
        for r in ["", "  ", "S", "Tiramisu"] {
            assert!(unsupported_words(r, &a).is_empty(), "{r:?}");
        }
        assert!(unsupported_words("4", &LogcatAdvanced::default()).is_empty());
        // A blank regex is no option.
        assert!(unsupported_words("4", &LogcatAdvanced { regex: "  ".into(), ..Default::default() }).is_empty());
    }

    #[test]
    fn the_message_names_device_release_and_word() {
        assert_eq!(unsupported_message("pixel-7", "6", "-v usec"), "pixel-7 (Android 6) does not take -v usec");
        assert_eq!(unsupported_message("pixel-7", " 6.0.1 ", "--pid"), "pixel-7 (Android 6.0.1) does not take --pid");
    }

    #[test]
    fn defaults_are_the_plain_logcat() {
        let a = LogcatAdvanced::default();
        assert!(a.is_default());
        assert_eq!(a.summary(), "");
        let s = LogcatShape::of(&a);
        assert!(s.date && s.pid && s.tid && s.tag && !s.uptime);
        assert_eq!(serde_json::to_string(&a).unwrap(), r#"{"time":"ms","layout":"threadtime"}"#);
        assert_eq!(serde_json::from_str::<LogcatAdvanced>("{}").unwrap(), a);
    }

    #[test]
    fn shape_follows_the_layout() {
        let of = |layout, time| LogcatShape::of(&LogcatAdvanced { layout, time, ..Default::default() });
        assert!(!of(LogcatLayout::Tag, LogcatTime::Ms).pid);
        assert!(!of(LogcatLayout::Raw, LogcatTime::Ms).tag);
        assert!(!of(LogcatLayout::Process, LogcatTime::Ms).tag);
        assert!(!of(LogcatLayout::Brief, LogcatTime::Ms).date);
        assert!(of(LogcatLayout::Time, LogcatTime::Us).date);
        let boot = of(LogcatLayout::Threadtime, LogcatTime::SinceBoot);
        assert!(!boot.date && boot.uptime);
    }
}
