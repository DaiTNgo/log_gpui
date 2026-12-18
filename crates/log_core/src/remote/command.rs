//! Remote Command: the text of a command run on a Server, the check that it
//! does not elevate, and the Command Presets that write the text for the
//! common log commands (journalctl, Docker, Kubernetes).

use crate::adb::advanced::{LogcatAdvanced, LogcatLayout, LogcatShape, LogcatTime};
use serde::{Deserialize, Serialize};

/// `'text'` with every quote inside made safe for a shell.
pub(crate) fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

// ---------------------------------------------------------------------------
// No elevation (L9)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Command Presets
// ---------------------------------------------------------------------------

/// The fields of a Command Preset. An empty text means the field is not set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresetFields {
    Journal { unit: String, lines: u32 },
    Docker { container: String, lines: u32 },
    Kube { pod: String, namespace: String, container: String, context: String, lines: u32 },
    /// An Android device's Logcat: the buffers (`main,system,crash`) and how
    /// many lines the first Run takes from the buffers (the Live Window).
    /// It reads the whole device with `-v uid`: which lines are an app's is
    /// worked out by the source (`adb::appset`), which also cuts the uid
    /// column out, so what is stored is the `-v threadtime` shape.
    /// `advanced`: what the user set under Advanced… (layout, time, filter on
    /// the device, extra arguments); all defaults: the plain command, and
    /// nothing is stored for it.
    Logcat {
        buffers: String,
        lines: u32,
        #[serde(default, skip_serializing_if = "LogcatAdvanced::is_default")]
        advanced: LogcatAdvanced,
    },
}

/// Where a Command Preset's output starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Start {
    /// From a time, in the notation of the tool (`@1760842923` for
    /// journalctl, the output's own `2026-10-19T03:02:03.123456789Z` for
    /// Docker and kubectl).
    Since(String),
}

impl PresetFields {
    /// The command that starts at `start`.
    pub(crate) fn render(&self, start: &Start) -> String {
        render(self, start)
    }

    /// The command of the first Run of a Logcat: the newest `lines` the
    /// buffers hold, then new lines. `None` for the other presets.
    pub fn first_command(&self) -> Option<String> {
        match self {
            PresetFields::Logcat { buffers, lines, advanced } => Some(logcat(buffers, &(*lines).max(1).to_string(), advanced)),
            _ => None,
        }
    }
}

/// `logcat` for the layout and time `advanced` asks (all defaults:
/// `-v threadtime -v year -v zone -v uid`), reading `buffers` from `since`
/// (`-T`: a count of lines, or `seconds.millis`), then the filter specs,
/// `--pid`, `-e` and the extra arguments of `advanced`.
///
/// Every word of the options is quoted for the device's shell when it holds
/// more than safe characters, so `;` or `&&` in them stays text. What the
/// checks of [`check_advanced`] refuse never gets into the command: a filter
/// word that is not `Tag:Level` is left out, and extra arguments with a
/// refused option are left out as a whole.
fn logcat(buffers: &str, since: &str, advanced: &LogcatAdvanced) -> String {
    let shape = LogcatShape::of(advanced);
    let mut command = format!("logcat -v {}", advanced.layout.word());
    if advanced.time == LogcatTime::SinceBoot {
        command.push_str(" -v monotonic");
    } else if shape.date {
        command.push_str(" -v year -v zone");
    }
    match advanced.time {
        LogcatTime::Us => command.push_str(" -v usec"),
        LogcatTime::Ns => command.push_str(" -v nsec"),
        LogcatTime::Ms | LogcatTime::SinceBoot => {}
    }
    // Which lines are an app's is worked out from the uid: every layout with
    // a pid carries it.
    if shape.pid {
        command.push_str(" -v uid");
    }
    let buffers: String = buffers.chars().filter(|c| c.is_ascii_lowercase() || *c == ',').collect();
    let buffers = buffers.trim_matches(',');
    if !buffers.is_empty() {
        command.push_str(&format!(" -b {buffers}"));
    }
    command.push_str(&format!(" -T {}", since_value(since)));
    if let Ok(words) = split(&advanced.device_filter) {
        for w in words.iter().filter(|w| is_filter_spec(w)) {
            command.push(' ');
            command.push_str(&word_arg(w));
        }
    }
    if let Some(pid) = advanced.pid {
        command.push_str(&format!(" --pid {pid}"));
    }
    let regex = advanced.regex.trim();
    if !regex.is_empty() {
        command.push_str(&format!(" -e {}", word_arg(regex)));
    }
    if let Ok(words) = split(&advanced.extra) {
        if scan(&words, false).is_empty() {
            for w in &words {
                command.push(' ');
                command.push_str(&word_arg(w));
            }
        }
    }
    command
}

// ---------------------------------------------------------------------------
// The words of the Advanced options
// ---------------------------------------------------------------------------

/// `word` as one word of the command: as is when it is made of safe
/// characters, quoted otherwise (`'*:S'`, `';'`, `''`).
fn word_arg(word: &str) -> String {
    let safe = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '=' | ',' | '+' | '@' | '%'));
    if safe { word.to_string() } else { shell_quote(word) }
}

const UNCLOSED_QUOTE: &str = "a quote is not closed";
const TRAILING_BACKSLASH: &str = "ends with a backslash";

/// The words of `text` as a shell reads them: split at blanks; single quotes
/// keep everything inside as text; in double quotes a backslash only
/// protects `"`, `\`, `$` and `` ` ``; outside quotes a backslash protects the
/// next character. Nothing is run or expanded: `;`, `&&` and `$(…)` are
/// words or parts of words. `Err` names what is wrong.
pub fn split_args(text: &str) -> Result<Vec<String>, String> {
    split(text).map_err(str::to_string)
}

fn split(text: &str) -> Result<Vec<String>, &'static str> {
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => cur.push(c),
                        None => return Err(UNCLOSED_QUOTE),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c @ ('"' | '\\' | '$' | '`')) => cur.push(c),
                            Some(c) => {
                                cur.push('\\');
                                cur.push(c);
                            }
                            None => return Err(UNCLOSED_QUOTE),
                        },
                        Some(c) => cur.push(c),
                        None => return Err(UNCLOSED_QUOTE),
                    }
                }
            }
            '\\' => {
                in_word = true;
                match chars.next() {
                    Some(c) => cur.push(c),
                    None => return Err(TRAILING_BACKSLASH),
                }
            }
            c => {
                in_word = true;
                cur.push(c);
            }
        }
    }
    if in_word {
        words.push(cur);
    }
    Ok(words)
}

/// `Tag:Level`: a tag (any text without a colon, `*` for every tag) and a
/// level, one of `V D I W E F S` or `*`.
fn is_filter_spec(word: &str) -> bool {
    match word.split_once(':') {
        Some((tag, level)) => !tag.is_empty() && !tag.contains(':') && matches!(level, "V" | "D" | "I" | "W" | "E" | "F" | "S" | "*"),
        None => false,
    }
}

// ---------------------------------------------------------------------------
// Options refused in Advanced
// ---------------------------------------------------------------------------

const REASON_FILE: &str = "writes to a file on the device: nothing would come here";
const REASON_BUFFERS: &str = "changes or reports on the buffers and ends: use /logcat-clear or /logcat-stats";
const REASON_ONCE: &str = "reads once and ends: use Open last boot's log, or a Logcat reads the newest lines itself";
const REASON_COLOR: &str = "adds colour codes to the text";
const REASON_BINARY: &str = "binary lines cannot be read as text";
const REASON_FIELDS: &str = "set by the fields above";
const REASON_NOT_SPEC: &str = "is not a filter spec: write Tag:Level, Level one of V D I W E F S or *";

/// An option of Extra arguments or Filter on device that cannot serve a
/// followed read, with its reason. Shown in the field, and Save stays off
/// while one is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The option as written (`-f`, `--id`, `-v color`), or the word of
    /// Filter on device that is not a spec.
    pub option: String,
    /// Why, as the field says it after the option.
    pub reason: &'static str,
    /// Whether it was found in Filter on device (otherwise in Extra arguments).
    pub in_filter: bool,
}

impl std::fmt::Display for Refused {
    /// `-f writes to a file on the device: nothing would come here`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.option, self.reason)
    }
}

fn refused(option: String, reason: &'static str, in_filter: bool) -> Refused {
    Refused { option, reason, in_filter }
}

/// What each of the options of Advanced that cannot serve a followed read
/// says: `-f`, `-r`, `-n`: files; `-c -g -G -S -p -P`: the buffers;
/// `-L -d -t`: reads once; `-B`: binary; `-b -T`: the fields.
fn short_reason(c: char) -> Option<&'static str> {
    match c {
        'f' | 'r' | 'n' => Some(REASON_FILE),
        'c' | 'g' | 'G' | 'S' | 'p' | 'P' => Some(REASON_BUFFERS),
        'L' | 'd' | 't' => Some(REASON_ONCE),
        'B' => Some(REASON_BINARY),
        'b' | 'T' => Some(REASON_FIELDS),
        _ => None,
    }
}

/// The long names of the same options (`--file`, `--clear`, `--dump`…).
fn long_reason(name: &str) -> Option<&'static str> {
    match name {
        "file" | "rotate-kbytes" | "rotate-count" | "id" => Some(REASON_FILE),
        "clear" | "buffer-size" | "statistics" | "prune" => Some(REASON_BUFFERS),
        "last" | "dump" | "tail" => Some(REASON_ONCE),
        "binary" => Some(REASON_BINARY),
        "buffer" | "since" | "uid" => Some(REASON_FIELDS),
        _ => None,
    }
}

/// Whether `--name` takes its value as the next word (`--file x`).
fn long_takes_value(name: &str) -> bool {
    matches!(name, "file" | "rotate-kbytes" | "rotate-count" | "id" | "buffer-size" | "tail" | "buffer" | "since" | "uid" | "pid" | "regex" | "max-count")
}

/// The words of `-v` (or `--format`) that the fields own: the layouts and the
/// time words (and `uid`, which the app adds itself).
fn is_field_word(word: &str) -> bool {
    LogcatLayout::ALL.iter().any(|l| l.word() == word) || matches!(word, "usec" | "nsec" | "monotonic" | "epoch" | "year" | "zone" | "UTC" | "uid")
}

fn check_format_value(value: &str, in_filter: bool, out: &mut Vec<Refused>) {
    for word in value.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        if word == "color" {
            out.push(refused("-v color".to_string(), REASON_COLOR, in_filter));
        } else if is_field_word(word) {
            out.push(refused(format!("-v {word}"), REASON_FIELDS, in_filter));
        }
    }
}

/// The value of an option: the attached text (`--pid=12`, `-vtime`) or the
/// next word. Empty when there is none.
fn take_value(words: &[String], i: &mut usize, attached: Option<&str>) -> String {
    match attached {
        Some(v) => v.to_string(),
        None => match words.get(*i) {
            Some(v) => {
                *i += 1;
                v.clone()
            }
            None => String::new(),
        },
    }
}

/// The options of `words` that Advanced refuses. With `in_filter` (Filter on
/// device) a word that is not an option must be a `Tag:Level` spec too.
fn scan(words: &[String], in_filter: bool) -> Vec<Refused> {
    let mut out: Vec<Refused> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let word = words[i].as_str();
        i += 1;
        if word == "--" {
            continue;
        }
        if let Some(long) = word.strip_prefix("--") {
            let (name, attached) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (long, None),
            };
            if name == "format" {
                let value = take_value(words, &mut i, attached);
                check_format_value(&value, in_filter, &mut out);
                continue;
            }
            if let Some(reason) = long_reason(name) {
                out.push(refused(format!("--{name}"), reason, in_filter));
            }
            if attached.is_none() && long_takes_value(name) {
                take_value(words, &mut i, None);
            }
        } else if let Some(rest) = word.strip_prefix('-').filter(|r| !r.is_empty()) {
            let chars: Vec<char> = rest.chars().collect();
            let mut k = 0;
            while k < chars.len() {
                let c = chars[k];
                k += 1;
                if let Some(reason) = short_reason(c) {
                    out.push(refused(format!("-{c}"), reason, in_filter));
                }
                // These take a value: the rest of the word, or the next word.
                if matches!(c, 'f' | 'r' | 'n' | 'v' | 'b' | 'T' | 't' | 'e' | 'm' | 'G' | 'P') {
                    let attached: String = chars[k..].iter().collect();
                    let value = take_value(words, &mut i, (!attached.is_empty()).then_some(attached.as_str()));
                    if c == 'v' {
                        check_format_value(&value, in_filter, &mut out);
                    }
                    break;
                }
            }
        } else if in_filter && !is_filter_spec(word) {
            out.push(refused(word.to_string(), REASON_NOT_SPEC, true));
        }
    }
    out
}

/// How a field says that its text does not split (`split`'s `Err`).
fn open_reason(why: &'static str) -> &'static str {
    if why == UNCLOSED_QUOTE { "has a quote that is not closed" } else { TRAILING_BACKSLASH }
}

/// The options of `advanced` that cannot serve a followed read, in Filter on
/// device and in Extra arguments (`-f`, `-c`, `-d`, `-v color`, `-B`, the
/// options the fields own, a filter word that is not `Tag:Level`…), each with
/// its reason. Empty: the command can be saved and run.
pub fn check_advanced(a: &LogcatAdvanced) -> Vec<Refused> {
    let mut out: Vec<Refused> = Vec::new();
    match split(&a.device_filter) {
        Ok(words) => out.extend(scan(&words, true)),
        Err(why) => out.push(refused("text in Filter on device".to_string(), open_reason(why), true)),
    }
    match split(&a.extra) {
        Ok(words) => out.extend(scan(&words, false)),
        Err(why) => out.push(refused("text in Extra arguments".to_string(), open_reason(why), false)),
    }
    out
}

/// The command a Command Preset writes.
pub(crate) fn render(fields: &PresetFields, start: &Start) -> String {
    let mut command = String::new();
    match fields {
        PresetFields::Journal { unit, .. } => {
            command.push_str("journalctl --no-pager -o short-iso-precise -f");
            match start {
                Start::Since(ts) => command.push_str(&format!(" --since {}", since_value(ts))),
            }
            if !unit.is_empty() {
                command.push_str(&format!(" -u {}", shell_quote(unit)));
            }
        }
        PresetFields::Docker { container, .. } => {
            command.push_str("docker logs -f --timestamps");
            match start {
                Start::Since(ts) => command.push_str(&format!(" --since {}", since_value(ts))),
            }
            command.push(' ');
            command.push_str(&shell_quote(container));
        }
        PresetFields::Kube { pod, namespace, container, context, .. } => {
            command.push_str("kubectl logs -f --timestamps");
            match start {
                Start::Since(ts) => command.push_str(&format!(" --since-time={}", since_value(ts))),
            }
            if !context.is_empty() {
                command.push_str(&format!(" --context {}", shell_quote(context)));
            }
            if !namespace.is_empty() {
                command.push_str(&format!(" -n {}", shell_quote(namespace)));
            }
            if !container.is_empty() {
                command.push_str(&format!(" -c {}", shell_quote(container)));
            }
            command.push(' ');
            command.push_str(&shell_quote(pod));
        }
        PresetFields::Logcat { buffers, advanced, .. } => {
            let Start::Since(ts) = start;
            command = logcat(buffers, ts, advanced);
        }
    }
    command
}

/// A time as the flag takes it: as is when it is made of safe characters
/// (always, for what comes from output), quoted otherwise.
fn since_value(ts: &str) -> String {
    let safe = !ts.is_empty()
        && ts.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '.' | '+' | '-' | '@' | '_'));
    if safe { ts.to_string() } else { shell_quote(ts) }
}

#[cfg(test)]
mod logcat_tests {
    use super::*;

    fn plain(buffers: &str, lines: u32) -> PresetFields {
        PresetFields::Logcat { buffers: buffers.into(), lines, advanced: LogcatAdvanced::default() }
    }

    fn with(advanced: LogcatAdvanced) -> PresetFields {
        PresetFields::Logcat { buffers: "main,system,crash".into(), lines: 500, advanced }
    }

    fn adv(f: impl FnOnce(&mut LogcatAdvanced)) -> LogcatAdvanced {
        let mut a = LogcatAdvanced::default();
        f(&mut a);
        a
    }

    #[test]
    fn logcat_commands() {
        let p = plain("main,system,crash", 5000);
        assert_eq!(
            p.first_command().unwrap(),
            "logcat -v threadtime -v year -v zone -v uid -b main,system,crash -T 5000"
        );
        assert_eq!(
            p.render(&Start::Since("1797471367.198".into())),
            "logcat -v threadtime -v year -v zone -v uid -b main,system,crash -T 1797471367.198"
        );
        // Nothing but buffer names gets into the command.
        let odd = plain("main;rm -rf /,events", 0);
        assert_eq!(odd.first_command().unwrap(), "logcat -v threadtime -v year -v zone -v uid -b mainrmrf,events -T 1");
        assert_eq!(PresetFields::Journal { unit: String::new(), lines: 1 }.first_command(), None);
    }

    #[test]
    fn all_defaults_give_todays_command_and_store_nothing() {
        let p = with(LogcatAdvanced::default());
        assert_eq!(p.first_command().unwrap(), "logcat -v threadtime -v year -v zone -v uid -b main,system,crash -T 500");
        assert_eq!(serde_json::to_string(&p).unwrap(), r#"{"Logcat":{"buffers":"main,system,crash","lines":500}}"#);
        // Stored before the options existed: reads as all defaults.
        let old: PresetFields = serde_json::from_str(r#"{"Logcat":{"buffers":"main","lines":10}}"#).unwrap();
        assert_eq!(old, plain("main", 10));
        // Set options are stored and read back.
        let set = with(adv(|a| a.layout = LogcatLayout::Brief));
        assert_eq!(serde_json::from_str::<PresetFields>(&serde_json::to_string(&set).unwrap()).unwrap(), set);
    }

    #[test]
    fn layout_time_and_filter_make_the_command() {
        let p = with(adv(|a| {
            a.layout = LogcatLayout::Time;
            a.time = LogcatTime::Us;
            a.device_filter = "OkHttp:D *:S".into();
        }));
        assert_eq!(p.first_command().unwrap(), "logcat -v time -v year -v zone -v usec -v uid -b main,system,crash -T 500 OkHttp:D '*:S'");
        // The same from a later Run, which reads from a time.
        assert_eq!(
            p.render(&Start::Since("1797471367.198".into())),
            "logcat -v time -v year -v zone -v usec -v uid -b main,system,crash -T 1797471367.198 OkHttp:D '*:S'"
        );
        let ns = with(adv(|a| a.time = LogcatTime::Ns));
        assert_eq!(ns.first_command().unwrap(), "logcat -v threadtime -v year -v zone -v nsec -v uid -b main,system,crash -T 500");
        let boot = with(adv(|a| a.time = LogcatTime::SinceBoot));
        assert_eq!(boot.first_command().unwrap(), "logcat -v threadtime -v monotonic -v uid -b main,system,crash -T 500");
        let all = with(adv(|a| {
            a.pid = Some(4242);
            a.regex = "time out|refused".into();
            a.extra = "-s".into();
        }));
        assert_eq!(all.first_command().unwrap(), "logcat -v threadtime -v year -v zone -v uid -b main,system,crash -T 500 --pid 4242 -e 'time out|refused' -s");
    }

    #[test]
    fn year_and_zone_only_for_layouts_with_a_date_and_uid_only_with_a_pid() {
        let cmd = |layout| with(adv(|a| a.layout = layout)).first_command().unwrap();
        assert_eq!(cmd(LogcatLayout::Long), "logcat -v long -v year -v zone -v uid -b main,system,crash -T 500");
        assert_eq!(cmd(LogcatLayout::Brief), "logcat -v brief -v uid -b main,system,crash -T 500");
        assert_eq!(cmd(LogcatLayout::Process), "logcat -v process -v uid -b main,system,crash -T 500");
        assert_eq!(cmd(LogcatLayout::Thread), "logcat -v thread -v uid -b main,system,crash -T 500");
        // No pid on a line: no uid either.
        assert_eq!(cmd(LogcatLayout::Tag), "logcat -v tag -b main,system,crash -T 500");
        assert_eq!(cmd(LogcatLayout::Raw), "logcat -v raw -b main,system,crash -T 500");
    }

    #[test]
    fn extra_arguments_go_last_each_quoted_and_a_semicolon_stays_text() {
        let p = with(adv(|a| a.extra = r#"-s "my tag" ; && 'a b' x\ y"#.into()));
        let cmd = p.first_command().unwrap();
        assert!(cmd.ends_with(" -T 500 -s 'my tag' ';' '&&' 'a b' 'x y'"), "{cmd}");
        let injected = with(adv(|a| a.regex = "x'; rm -rf /; echo '".into()));
        assert!(injected.first_command().unwrap().ends_with(r#" -e 'x'\''; rm -rf /; echo '\'''"#), "{}", injected.first_command().unwrap());
    }

    #[test]
    fn what_is_refused_never_gets_into_the_command() {
        let plain_cmd = "logcat -v threadtime -v year -v zone -v uid -b main,system,crash -T 500";
        let a = with(adv(|a| a.extra = "-f /sdcard/log.txt".into()));
        assert_eq!(a.first_command().unwrap(), plain_cmd);
        let b = with(adv(|a| a.device_filter = "OkHttp:D -c oops *:Q".into()));
        assert_eq!(b.first_command().unwrap(), format!("{plain_cmd} OkHttp:D"));
        let c = with(adv(|a| a.extra = "-s 'unclosed".into()));
        assert_eq!(c.first_command().unwrap(), plain_cmd);
    }

    fn refused_by(extra: &str) -> Vec<(String, &'static str)> {
        check_advanced(&adv(|a| a.extra = extra.into())).into_iter().map(|r| (r.option, r.reason)).collect()
    }

    #[test]
    fn every_refused_option_says_why() {
        const FILE: &str = "writes to a file on the device: nothing would come here";
        const BUFFERS: &str = "changes or reports on the buffers and ends: use /logcat-clear or /logcat-stats";
        const ONCE: &str = "reads once and ends: use Open last boot's log, or a Logcat reads the newest lines itself";
        const FIELDS: &str = "set by the fields above";
        for opt in ["-f", "-r", "-n", "--id"] {
            assert_eq!(refused_by(&format!("{opt} 5")), vec![(opt.to_string(), FILE)], "{opt}");
        }
        for opt in ["-c", "-g", "-G", "-S", "-p", "-P"] {
            assert_eq!(refused_by(opt), vec![(opt.to_string(), BUFFERS)], "{opt}");
        }
        for opt in ["-L", "-d", "-t"] {
            assert_eq!(refused_by(opt), vec![(opt.to_string(), ONCE)], "{opt}");
        }
        assert_eq!(refused_by("-v color"), vec![("-v color".to_string(), "adds colour codes to the text")]);
        assert_eq!(refused_by("-B"), vec![("-B".to_string(), "binary lines cannot be read as text")]);
        assert_eq!(refused_by("--binary"), vec![("--binary".to_string(), "binary lines cannot be read as text")]);
        for opt in ["-b", "-T", "--uid"] {
            assert_eq!(refused_by(&format!("{opt} 1")), vec![(opt.to_string(), FIELDS)], "{opt}");
        }
        assert_eq!(refused_by("-v time"), vec![("-v time".to_string(), FIELDS)]);
        assert_eq!(refused_by("-vusec"), vec![("-v usec".to_string(), FIELDS)]);
        assert_eq!(refused_by("-v printable,epoch"), vec![("-v epoch".to_string(), FIELDS)]);
        assert_eq!(refused_by("--format=threadtime"), vec![("-v threadtime".to_string(), FIELDS)]);
        // A cluster, and the long names.
        assert_eq!(refused_by("-df"), vec![("-d".to_string(), ONCE), ("-f".to_string(), FILE)]);
        assert_eq!(refused_by("--file=/x --dump"), vec![("--file".to_string(), FILE), ("--dump".to_string(), ONCE)]);
        // These are fine, with their values.
        assert!(refused_by("-s -v printable -e 'a b' -m 5 --pid 3 --regex=x -v descriptive").is_empty());
        assert!(refused_by("").is_empty());
    }

    #[test]
    fn the_message_is_the_option_and_its_reason() {
        let r = check_advanced(&adv(|a| a.extra = "-f /sdcard/log.txt".into()));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].to_string(), "-f writes to a file on the device: nothing would come here");
        assert!(!r[0].in_filter);
    }

    #[test]
    fn filter_on_device_takes_only_tag_level_words() {
        let ok = adv(|a| a.device_filter = "OkHttp:D *:S  MyTag:*".into());
        assert!(check_advanced(&ok).is_empty());
        let bad = check_advanced(&adv(|a| a.device_filter = "OkHttp:Q OkHttp ;rm -f x".into()));
        let words: Vec<&str> = bad.iter().map(|r| r.option.as_str()).collect();
        assert_eq!(words, vec!["OkHttp:Q", "OkHttp", ";rm", "-f"]);
        assert!(bad.iter().all(|r| r.in_filter));
        assert!(bad[0].to_string().starts_with("OkHttp:Q is not a filter spec"));
        // A refused option in the filter is the same as in Extra, flagged as the filter's.
        let f = check_advanced(&adv(|a| a.device_filter = "-c".into()));
        assert_eq!(f.len(), 1);
        assert!(f[0].in_filter && f[0].option == "-c");
        // A quote left open is said, not guessed at.
        let q = check_advanced(&adv(|a| a.extra = "-s 'x".into()));
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].to_string(), "text in Extra arguments has a quote that is not closed");
    }

    #[test]
    fn split_args_reads_quotes_and_backslashes_like_a_shell() {
        let s = |t: &str| split_args(t).unwrap();
        assert_eq!(s("  a  b\tc\n"), vec!["a", "b", "c"]);
        assert_eq!(s(r#"a "b c" 'd e' f\ g"#), vec!["a", "b c", "d e", "f g"]);
        assert_eq!(s(r#""a\"b" 'c\d' "e\f" x"y"z"#), vec![r#"a"b"#, r"c\d", r"e\f", "xyz"]);
        assert_eq!(s("a ; b && c $(x)"), vec!["a", ";", "b", "&&", "c", "$(x)"]);
        assert_eq!(s("'' a"), vec!["", "a"]);
        assert!(s("").is_empty());
        assert_eq!(split_args("a 'b"), Err("a quote is not closed".to_string()));
        assert_eq!(split_args("a \"b"), Err("a quote is not closed".to_string()));
        assert_eq!(split_args("a\\"), Err("ends with a backslash".to_string()));
    }
}
