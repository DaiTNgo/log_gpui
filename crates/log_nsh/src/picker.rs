//! What the Open picker (⌘O) needs that is not UI: what a typed path means,
//! the files of a folder on this machine, and the Recent list, kept between
//! runs. No nsh in here.

use log_core::glob::Glob;
use std::path::{Path, PathBuf};

/// One row of a folder: a folder to go into, or a file to tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

/// The user's home folder: log_core's `home_dir` (`$HOME`, or
/// `%USERPROFILE%` on Windows), else `/`.
pub fn home() -> PathBuf {
    log_core::fs_util::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Where files the user downloads or exports go: `$LOG_NSH_DOWNLOAD_DIR`,
/// else Settings › Download folder, else `~/Downloads`.
pub fn downloads_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("LOG_NSH_DOWNLOAD_DIR") {
        return PathBuf::from(d);
    }
    // Settings › Download folder, when one was picked.
    let picked = crate::prefs::Prefs::load().choice(crate::prefs::DOWNLOAD_DIR);
    if !picked.trim().is_empty() {
        return expand(picked.trim());
    }
    home().join("Downloads")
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

/// A glob (see `log_core::glob`) with case ignored; a pattern with no glob
/// characters matches as a prefix.
pub fn matches(pattern: &str, name: &str) -> bool {
    if !is_glob(pattern) {
        return name.to_lowercase().starts_with(&pattern.to_lowercase());
    }
    Glob::ignore_case(pattern).is_match(name)
}

/// Whether `pattern` picks several files at once (`*.log`).
pub use log_core::glob::is_glob;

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

    /// The last part of its glob (`*.log`), if it has one.
    pub fn glob_name(&self) -> Option<&str> {
        self.glob_name_on(Platform::current())
    }

    /// [`Self::glob_name`] for a given platform: a Device's glob splits on
    /// `/`; one of this computer's splits by its rules, so on Windows `\`
    /// separates too (`C:\logs\*.log`).
    fn glob_name_on(&self, platform: Platform) -> Option<&str> {
        let g = self.glob.as_deref()?;
        let backslash = self.device.is_none() && platform == Platform::Windows;
        Some(g.rsplit(|c: char| c == '/' || (backslash && c == '\\')).next().unwrap_or(g))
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

/// The platform the app runs on: its folders, words and mouse conventions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
    Linux,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Platform::MacOs
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    /// Whether a click with these modifiers adds a row to the selection (or
    /// takes it out): ⌘ on macOS, Ctrl or Cmd elsewhere. On macOS ⌃-click is
    /// the secondary click (a context menu), so it never adds.
    pub fn adds_to_selection(self, cmd: bool, ctrl: bool) -> bool {
        match self {
            Platform::MacOs => cmd,
            Platform::Windows | Platform::Linux => cmd || ctrl,
        }
    }

    /// Whether a press with these modifiers is the platform's secondary
    /// click: ⌃-click without ⌘ on macOS, never elsewhere.
    pub fn is_secondary_click(self, cmd: bool, ctrl: bool) -> bool {
        self == Platform::MacOs && ctrl && !cmd
    }
}

/// What the choice of the app's folders reads from the environment.
#[derive(Clone, Debug, Default)]
pub struct DirEnv {
    /// `$LOG_NSH_CONFIG_DIR`
    pub config: Option<PathBuf>,
    /// `$LOG_NSH_CACHE_DIR`
    pub cache: Option<PathBuf>,
    pub home: PathBuf,
    /// `%APPDATA%` (the roaming profile)
    pub appdata: Option<PathBuf>,
    /// `%LOCALAPPDATA%`
    pub local_appdata: Option<PathBuf>,
    /// `$XDG_CONFIG_HOME`
    pub xdg_config_home: Option<PathBuf>,
}

impl DirEnv {
    pub fn read() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        DirEnv { config: var("LOG_NSH_CONFIG_DIR"), cache: var("LOG_NSH_CACHE_DIR"), home: home(), appdata: var("APPDATA"), local_appdata: var("LOCALAPPDATA"), xdg_config_home: var("XDG_CONFIG_HOME") }
    }
}

/// The config folder on `platform` with the environment `env`.
pub fn config_dir_for(platform: Platform, env: &DirEnv) -> PathBuf {
    if let Some(d) = &env.config {
        return d.clone();
    }
    match platform {
        Platform::MacOs => env.home.join("Library/Application Support/log_nsh"),
        Platform::Windows => env.appdata.clone().unwrap_or_else(|| env.home.clone()).join("log_nsh"),
        Platform::Linux => env.xdg_config_home.clone().unwrap_or_else(|| env.home.join(".config")).join("log_nsh"),
    }
}

/// The cache folder on `platform` with the environment `env`:
/// `$LOG_NSH_CACHE_DIR`, else `$LOG_NSH_CONFIG_DIR` (one variable moves
/// both), else `%LOCALAPPDATA%\log_nsh` on Windows, so it does not travel
/// with a roaming profile. Everywhere else, and on Windows without
/// `%LOCALAPPDATA%`, it is the config folder.
pub fn cache_dir_for(platform: Platform, env: &DirEnv) -> PathBuf {
    if let Some(d) = &env.cache {
        return d.clone();
    }
    match (platform, &env.config, &env.local_appdata) {
        (Platform::Windows, None, Some(local)) => local.join("log_nsh"),
        _ => config_dir_for(platform, env),
    }
}

/// Where the app keeps its settings and saved Log Spaces:
/// `$LOG_NSH_CONFIG_DIR`, else the platform's config folder. This is
/// log_nsh's own folder, apart from the `log_gpui` one log_core's
/// `app_data_dir` gives (used by log_gpui only).
pub fn config_dir() -> PathBuf {
    config_dir_for(Platform::current(), &DirEnv::read())
}

/// Where the app keeps what can be large and made again (the archive cache,
/// the Device copies): see [`cache_dir_for`].
pub fn cache_dir() -> PathBuf {
    cache_dir_for(Platform::current(), &DirEnv::read())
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
    let Some(text) = crate::config_file::read("recent.tsv") else { return Vec::new() };
    text.lines().filter_map(read_line).take(RECENT_MAX).collect()
}

/// Puts `r` first (dropping an older entry of the same files, on the same
/// Device, opened the same way) and saves the list.
pub fn remember(list: &mut Vec<Recent>, r: Recent) {
    list.retain(|x| !(x.paths == r.paths && x.device == r.device && x.verb == r.verb));
    list.insert(0, r);
    list.truncate(RECENT_MAX);
    let text: String = list.iter().map(write_line).collect();
    crate::config_file::write("recent.tsv", &text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_to_selection_follows_each_platform() {
        let mac = Platform::MacOs;
        assert!(mac.adds_to_selection(true, false));
        assert!(mac.adds_to_selection(true, true));
        assert!(!mac.adds_to_selection(false, true), "⌃-click is the secondary click on a Mac");
        assert!(!mac.adds_to_selection(false, false));
        assert!(mac.is_secondary_click(false, true));
        assert!(!mac.is_secondary_click(true, true));
        assert!(!mac.is_secondary_click(false, false));
        for p in [Platform::Windows, Platform::Linux] {
            assert!(p.adds_to_selection(false, true));
            assert!(p.adds_to_selection(true, false));
            assert!(!p.adds_to_selection(false, false));
            assert!(!p.is_secondary_click(false, true));
        }
    }

    fn env() -> DirEnv {
        DirEnv { home: "/home/u".into(), appdata: Some("/u/AppData/Roaming".into()), local_appdata: Some("/u/AppData/Local".into()), xdg_config_home: Some("/xdg".into()), ..Default::default() }
    }

    #[test]
    fn on_windows_the_cache_folder_is_local_and_the_config_folder_roams() {
        let e = env();
        assert_eq!(config_dir_for(Platform::Windows, &e), PathBuf::from("/u/AppData/Roaming/log_nsh"));
        assert_eq!(cache_dir_for(Platform::Windows, &e), PathBuf::from("/u/AppData/Local/log_nsh"));
        // No %LOCALAPPDATA%: the cache stays with the config.
        let e = DirEnv { local_appdata: None, ..env() };
        assert_eq!(cache_dir_for(Platform::Windows, &e), PathBuf::from("/u/AppData/Roaming/log_nsh"));
        // Neither: the home folder, as before.
        let e = DirEnv { appdata: None, local_appdata: None, ..env() };
        assert_eq!(config_dir_for(Platform::Windows, &e), PathBuf::from("/home/u/log_nsh"));
        assert_eq!(cache_dir_for(Platform::Windows, &e), PathBuf::from("/home/u/log_nsh"));
    }

    #[test]
    fn on_macos_and_linux_the_cache_folder_is_the_config_folder() {
        let e = env();
        assert_eq!(config_dir_for(Platform::MacOs, &e), PathBuf::from("/home/u/Library/Application Support/log_nsh"));
        assert_eq!(cache_dir_for(Platform::MacOs, &e), config_dir_for(Platform::MacOs, &e));
        assert_eq!(config_dir_for(Platform::Linux, &e), PathBuf::from("/xdg/log_nsh"));
        assert_eq!(cache_dir_for(Platform::Linux, &e), PathBuf::from("/xdg/log_nsh"));
        let e = DirEnv { xdg_config_home: None, ..env() };
        assert_eq!(cache_dir_for(Platform::Linux, &e), PathBuf::from("/home/u/.config/log_nsh"));
    }

    #[test]
    fn the_config_variable_alone_moves_both_folders_and_the_cache_one_only_the_cache() {
        for p in [Platform::MacOs, Platform::Windows, Platform::Linux] {
            let e = DirEnv { config: Some("/t/cfg".into()), ..env() };
            assert_eq!(config_dir_for(p, &e), PathBuf::from("/t/cfg"), "{p:?}");
            assert_eq!(cache_dir_for(p, &e), PathBuf::from("/t/cfg"), "{p:?}");
            let e = DirEnv { config: Some("/t/cfg".into()), cache: Some("/t/cache".into()), ..env() };
            assert_eq!(config_dir_for(p, &e), PathBuf::from("/t/cfg"), "{p:?}");
            assert_eq!(cache_dir_for(p, &e), PathBuf::from("/t/cache"), "{p:?}");
            let e = DirEnv { cache: Some("/t/cache".into()), ..env() };
            assert_eq!(cache_dir_for(p, &e), PathBuf::from("/t/cache"), "{p:?}");
            assert_ne!(config_dir_for(p, &e), PathBuf::from("/t/cache"), "{p:?}");
        }
    }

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
        assert!(matches("APP[0-9].log", "app7.log") && is_glob("app[0-9]"));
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

    #[test]
    fn a_glob_is_named_by_its_last_part_by_the_rules_of_where_it_is() {
        let local = Recent { glob: Some(r"C:\logs\*.log".into()), ..Default::default() };
        assert_eq!(local.glob_name_on(Platform::Windows), Some("*.log"));
        assert_eq!(Recent { glob: Some("C:/logs/*.log".into()), ..Default::default() }.glob_name_on(Platform::Windows), Some("*.log"));
        assert_eq!(Recent { glob: Some("/var/log/*.log".into()), ..Default::default() }.glob_name_on(Platform::MacOs), Some("*.log"));
        // A Device's paths use `/` whatever this computer is; `\` is part of a name there.
        let remote = Recent { glob: Some("/var/log/api/*.log".into()), device: Some("prod-2".into()), ..Default::default() };
        assert_eq!(remote.glob_name_on(Platform::Windows), Some("*.log"));
        let odd = Recent { glob: Some(r"/var/log/a\b*.log".into()), device: Some("prod-2".into()), ..Default::default() };
        assert_eq!(odd.glob_name_on(Platform::Windows), Some(r"a\b*.log"));
        assert_eq!(Recent::default().glob_name_on(Platform::Windows), None);
    }
}
