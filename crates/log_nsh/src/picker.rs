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

/// A set of files opened together: one click in Recent opens them again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    pub name: String,
    pub paths: Vec<PathBuf>,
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

/// The Recent list, newest first: one line each, the name then its paths, tab-separated.
pub fn load_recent() -> Vec<Recent> {
    let Ok(text) = std::fs::read_to_string(recent_file()) else { return Vec::new() };
    text.lines()
        .filter_map(|l| {
            let mut parts = l.split('\t');
            let name = parts.next()?.to_string();
            let paths: Vec<PathBuf> = parts.filter(|p| !p.is_empty()).map(PathBuf::from).collect();
            (!paths.is_empty()).then_some(Recent { name, paths })
        })
        .take(RECENT_MAX)
        .collect()
}

/// Puts `r` first (dropping an older entry of the same files) and saves the list.
pub fn remember(list: &mut Vec<Recent>, r: Recent) {
    list.retain(|x| x.paths != r.paths);
    list.insert(0, r);
    list.truncate(RECENT_MAX);
    let text: String = list
        .iter()
        .map(|r| {
            let paths: Vec<String> = r.paths.iter().map(|p| p.display().to_string()).collect();
            format!("{}\t{}\n", r.name.replace('\t', " "), paths.join("\t"))
        })
        .collect();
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
        remember(&mut r, Recent { name: "one".into(), paths: vec![d.join("a.log")] });
        remember(&mut r, Recent { name: "two".into(), paths: vec![d.join("a.log"), d.join("b.log")] });
        remember(&mut r, Recent { name: "one again".into(), paths: vec![d.join("a.log")] });
        let back = load_recent();
        assert_eq!(back.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), vec!["one again", "two"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
