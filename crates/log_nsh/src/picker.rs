//! What the Open picker (⌘O) needs that is not UI: what a typed path means,
//! the files of a folder on this machine, and the Recent list, kept between
//! runs. No nsh in here.

use std::path::{Path, PathBuf};

/// One row of a folder: a folder to go into, or a file to tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

/// The user's home folder.
pub fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// `~/x` -> `/Users/me/x`.
pub fn expand(q: &str) -> PathBuf {
    match q.strip_prefix('~') {
        Some(rest) => home().join(rest.trim_start_matches(['/', '\\'])),
        None => PathBuf::from(q),
    }
}

/// `/Users/me/x` -> `~/x`.
pub fn tilde(p: &Path) -> String {
    let h = home();
    match p.strip_prefix(&h) {
        Ok(rest) if rest.as_os_str().is_empty() => "~/".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => p.display().to_string(),
    }
}

/// Whether the text typed in the picker is a path on this machine (as opposed
/// to nothing yet, or a server, which comes later).
pub fn is_local(q: &str) -> bool {
    q.starts_with('/') || q.starts_with('~') || q.starts_with("./") || (q.len() > 1 && q.as_bytes()[1] == b':')
}

/// The folder a typed path lists and the pattern its last part filters by:
/// `~/logs/` -> (`~/logs`, ``), `~/logs/app` -> (`~/logs`, `app`),
/// `~/logs/*.log` -> (`~/logs`, `*.log`).
pub fn split_query(q: &str) -> (PathBuf, String) {
    let p = expand(q);
    if q.ends_with('/') || q.ends_with('\\') || q == "~" {
        return (p, String::new());
    }
    match (p.parent(), p.file_name()) {
        (Some(dir), Some(last)) => (dir.to_path_buf(), last.to_string_lossy().into_owned()),
        _ => (p, String::new()),
    }
}

/// `*` and `?` match, nothing else is special; no `*` or `?` matches a prefix.
/// Case is ignored.
pub fn matches(pattern: &str, name: &str) -> bool {
    let (p, n) = (pattern.to_lowercase(), name.to_lowercase());
    if !p.contains(['*', '?']) {
        return n.starts_with(&p);
    }
    fn go(p: &[char], n: &[char]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some('*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some('?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) if a == b => go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    let (p, n): (Vec<char>, Vec<char>) = (p.chars().collect(), n.chars().collect());
    go(&p, &n)
}

/// Whether `pattern` picks several files at once (`*.log`).
pub fn is_glob(pattern: &str) -> bool {
    pattern.contains(['*', '?'])
}

/// The folders, then the files, of `dir` whose names `pattern` matches;
/// hidden ones (`.x`) are left out unless the pattern starts with a dot.
pub fn list(dir: &Path, pattern: &str) -> std::io::Result<Vec<Entry>> {
    let mut out: Vec<Entry> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && !pattern.starts_with('.') {
                return None;
            }
            if !matches(pattern, &name) {
                return None;
            }
            let meta = std::fs::metadata(e.path()).ok()?;
            Some(Entry { name, path: e.path(), is_dir: meta.is_dir(), size: if meta.is_dir() { 0 } else { meta.len() } })
        })
        .collect();
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

/// `1536` -> `1.5 KB`.
pub fn fmt_size(n: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut v = n as f64 / 1024.0;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if v >= 10.0 { format!("{v:.0} {}", UNITS[u]) } else { format!("{v:.1} {}", UNITS[u]) }
}

/// How a Recent entry was opened, and so how one click opens it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Verb {
    /// As they are: a Static Log Space.
    #[default]
    Open,
    /// As they grow: a Live Log Space.
    Follow,
    /// Copied whole from a Device once: a Static Log Space.
    Copy,
}

impl Verb {
    pub fn label(self) -> &'static str {
        match self {
            Verb::Open => "Open",
            Verb::Follow => "Follow",
            Verb::Copy => "Copy",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Verb::Open => "open",
            Verb::Follow => "follow",
            Verb::Copy => "copy",
        }
    }

    fn from_key(k: &str) -> Self {
        match k {
            "follow" => Verb::Follow,
            "copy" => Verb::Copy,
            _ => Verb::Open,
        }
    }
}

/// A set of files opened together: one click in Recent opens them again.
/// On this Mac `paths` are its files; on a Device (`device`) they are paths
/// on it, and `glob` is the pattern typed when the files came from one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Recent {
    pub name: String,
    pub paths: Vec<PathBuf>,
    pub device: Option<String>,
    pub verb: Verb,
    pub glob: Option<String>,
    /// When it was opened, in seconds since the epoch (0: not known).
    pub at: u64,
}

impl Recent {
    /// Files of this Mac opened as they are.
    pub fn local(name: impl Into<String>, paths: Vec<PathBuf>) -> Self {
        Recent { name: name.into(), paths, at: now(), ..Default::default() }
    }

    /// Where its files are: `~/Downloads`, `3 files`, `prod-2:/var/log/api`.
    pub fn place(&self) -> String {
        match (&self.device, self.paths.as_slice()) {
            (Some(d), [one, ..]) => {
                let p = one.to_string_lossy();
                let dir = p.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                format!("{d}:{}", if dir.is_empty() { "/" } else { dir })
            }
            (Some(d), []) => d.clone(),
            (None, [one]) => one.parent().map(tilde).unwrap_or_default(),
            (None, many) => format!("{} files", many.len()),
        }
    }
}

/// Seconds since the epoch.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// How long ago `at` was, as the Recent list says it: `5 min`, `2 h`, `3 d`.
pub fn ago(at: u64, now: u64) -> String {
    if at == 0 || at > now {
        return String::new();
    }
    let s = now - at;
    match s {
        0..=59 => "now".into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86_399 => format!("{} h", s / 3600),
        _ => format!("{} d", s / 86_400),
    }
}

/// The most Recent entries kept.
pub const RECENT_MAX: usize = 8;

/// Where the app keeps its own files: `$LOG_NSH_CONFIG_DIR`, else the
/// platform's config folder.
pub fn config_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("LOG_NSH_CONFIG_DIR") {
        return PathBuf::from(d);
    }
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/log_nsh")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(home).join("log_nsh")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config")).join("log_nsh")
    }
}

fn recent_file() -> PathBuf {
    config_dir().join("recent.tsv")
}

/// One line of `recent.tsv`: the name, then `@key=value` fields (Device,
/// verb, glob, time), then the paths, tab-separated. Older lines have no
/// `@` fields: files of this Mac, opened as they are.
fn read_line(l: &str) -> Option<Recent> {
    let mut parts = l.split('\t');
    let mut r = Recent { name: parts.next()?.to_string(), ..Default::default() };
    for p in parts.filter(|p| !p.is_empty()) {
        match p.strip_prefix('@').and_then(|kv| kv.split_once('=')) {
            Some(("dev", v)) => r.device = Some(v.to_string()),
            Some(("verb", v)) => r.verb = Verb::from_key(v),
            Some(("glob", v)) => r.glob = Some(v.to_string()),
            Some(("t", v)) => r.at = v.parse().unwrap_or(0),
            Some(_) => {}
            None => r.paths.push(PathBuf::from(p)),
        }
    }
    (!r.paths.is_empty()).then_some(r)
}

fn write_line(r: &Recent) -> String {
    let mut f = vec![r.name.replace('\t', " ")];
    if let Some(d) = &r.device {
        f.push(format!("@dev={d}"));
    }
    if r.verb != Verb::Open {
        f.push(format!("@verb={}", r.verb.key()));
    }
    if let Some(g) = &r.glob {
        f.push(format!("@glob={g}"));
    }
    if r.at != 0 {
        f.push(format!("@t={}", r.at));
    }
    f.extend(r.paths.iter().map(|p| p.display().to_string()));
    format!("{}\n", f.join("\t"))
}

/// The Recent list, newest first.
pub fn load_recent() -> Vec<Recent> {
    let Ok(text) = std::fs::read_to_string(recent_file()) else { return Vec::new() };
    text.lines().filter_map(read_line).take(RECENT_MAX).collect()
}

/// Puts `r` first (dropping an older entry of the same files, on the same
/// Device, opened the same way) and saves the list.
pub fn remember(list: &mut Vec<Recent>, r: Recent) {
    list.retain(|x| !(x.paths == r.paths && x.device == r.device && x.verb == r.verb));
    list.insert(0, r);
    list.truncate(RECENT_MAX);
    let text: String = list.iter().map(write_line).collect();
    let _ = std::fs::create_dir_all(config_dir());
    let _ = std::fs::write(recent_file(), text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_typed_path() {
        assert_eq!(split_query("/var/log/"), (PathBuf::from("/var/log/"), String::new()));
        assert_eq!(split_query("/var/log/app"), (PathBuf::from("/var/log"), "app".to_string()));
        assert_eq!(split_query("/var/log/*.log"), (PathBuf::from("/var/log"), "*.log".to_string()));
        assert_eq!(split_query("~/"), (home(), String::new()));
        assert!(is_local("~/x") && is_local("/x") && !is_local("prod-2:/var/log") && !is_local(""));
    }

    #[test]
    fn matches_globs_and_prefixes() {
        assert!(matches("*.log", "app.log"));
        assert!(!matches("*.log", "app.log.1"));
        assert!(matches("app*", "App.log"));
        assert!(matches("ap", "app.log"));
        assert!(matches("a?p.log", "app.log"));
        assert!(matches("", "anything"));
        assert!(is_glob("*.log") && !is_glob("app"));
    }

    #[test]
    fn lists_folders_first_and_keeps_recent() {
        let d = std::env::temp_dir().join(format!("log_nsh_picker_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("old")).unwrap();
        std::fs::write(d.join("b.log"), "x").unwrap();
        std::fs::write(d.join("a.log"), "xy").unwrap();
        std::fs::write(d.join(".hidden"), "").unwrap();
        let names: Vec<_> = list(&d, "").unwrap().into_iter().map(|e| (e.name, e.is_dir, e.size)).collect();
        assert_eq!(names, vec![("old".into(), true, 0), ("a.log".into(), false, 2), ("b.log".into(), false, 1)]);
        assert_eq!(list(&d, "*.log").unwrap().len(), 2);
        assert_eq!(fmt_size(1536), "1.5 KB");

        // SAFETY of the env: this test alone sets it, in its own process run.
        unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", d.join("cfg")) };
        let mut r = load_recent();
        assert!(r.is_empty());
        remember(&mut r, Recent::local("one", vec![d.join("a.log")]));
        remember(&mut r, Recent::local("two", vec![d.join("a.log"), d.join("b.log")]));
        remember(&mut r, Recent::local("one again", vec![d.join("a.log")]));
        let back = load_recent();
        assert_eq!(back.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), vec!["one again", "two"]);
        // A Device's Follow is kept with its Device, verb and glob; an old line still reads.
        let mut f = Recent { name: "api".into(), paths: vec![PathBuf::from("/var/log/api/app.log")], device: Some("prod-2".into()), verb: Verb::Follow, glob: Some("/var/log/api/*.log".into()), at: 100 };
        remember(&mut r, f.clone());
        assert_eq!(load_recent()[0], f);
        assert_eq!(f.place(), "prod-2:/var/log/api");
        f.verb = Verb::Copy;
        remember(&mut r, f);
        assert_eq!(load_recent().len(), 4, "Follow and Copy of the same files are two entries");
        assert_eq!(read_line("old\t/tmp/a.log").unwrap(), Recent { name: "old".into(), paths: vec![PathBuf::from("/tmp/a.log")], ..Default::default() });
        assert_eq!(ago(0, 10), "");
        assert_eq!(ago(100, 100 + 7200), "2 h");
        let _ = std::fs::remove_dir_all(&d);
    }
}
