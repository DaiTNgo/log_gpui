//! Terminal Commands: their files, read and parsed. A Command Set is one
//! `commands.toml`; the Terminal and the Commands dock both read [`Loaded`].
//!
//! # `commands.toml`
//!
//! The project's commands are in `.logviewer/commands.toml`, in the folder of
//! the shown Log Space's first file or the nearest folder above it that has
//! one; the user's own are in `commands.toml` of the app's config folder. A
//! Live Log Space's files are on its Device, so it looks from the first Log
//! Space open from this Mac instead, else from the folder the app started in.
//! Named Command Sets are in `command-sets/<name>.toml` of the config folder,
//! each used in the Projects (folders) its `projects = [...]` lists and run
//! on the Devices its `devices = [...]` lists (none: every Device); the
//! Commands dock (`commands`) makes and edits them. A name taken twice is the
//! Project's first, then a Set's, then the user's (the others are hidden).
//! All are read again when they change. The format:
//!
//! ```toml
//! # What /launch <screen> runs on the Device; {screen} is the screen typed.
//! launch = "adb shell am start -W -d 'myapp://{screen}'"
//!
//! [[command]]
//! name = "checkout"                     # typed as /checkout
//! args = "<order>"                      # what it takes (shown in the list)
//! about = "Place a test order on staging"
//! run = "curl -s -X POST https://stg-api.internal/checkout -d order={1}"
//! key = "ctrl+1"                        # its shortcut, as nsh writes keys
//! types = ["ssh"]                       # the Connection Types it runs on (none: every type)
//! ask = true                            # asks "Run /checkout on prod-2?" before it runs
//!
//! [[command]]
//! name = "smoke"
//! about = "Open home, then check the api"
//! run = ["/launch home", "!systemctl is-active api"]
//! ```
//!
//! `run` is one step or a list of steps run in order: a step starting with
//! `/` is another Terminal Command, any other is a shell command on the
//! Device (a leading `!` is allowed). `{args}` is all that was typed after
//! the name, `{1}` … `{9}` its words. A shortcut is bound through the Command
//! Palette's registry (id `terminal./<name>`), so the Keymap lists it; a
//! command that takes args opens the Terminal with its name typed instead of
//! running.
//!
//! `types` names the Connection Types a command runs on (`ssh`, `adb`,
//! `serial`, `telnet`, `browser`; none: `ssh` and `adb`, the only types that
//! run commands): it is not offered on a Device of another type, and does not
//! run there. Serial, Telnet and Browser never run a command. `ask` makes
//! it ask before it runs, wherever it is run from; an agent (MCP) cannot
//! answer that question, so it never runs one that asks.

use crate::device::{Device, Kind};
use crate::picker::config_dir;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Where a Terminal Command comes from.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    Built,
    Project(PathBuf),
    /// "My commands": the user's own file, in every Project.
    User(PathBuf),
    /// A named Command Set (`command-sets/<name>.toml` in the config folder).
    Set(PathBuf),
}

impl Source {
    /// The file it comes from (none for a built-in).
    pub fn file(&self) -> Option<&Path> {
        match self {
            Source::Built => None,
            Source::Project(f) | Source::User(f) | Source::Set(f) => Some(f),
        }
    }
}

/// What a Command Set is: one `commands.toml`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SetKind {
    /// `.logviewer/commands.toml` of the Project: in this Project only.
    Project,
    /// The user's `commands.toml`: in every Project.
    Mine,
    /// A named Set: in the Projects it lists.
    Named,
}

/// A Command Set: a named file of commands, used in the Projects chosen for
/// it, run on the Devices chosen for it (none: every Device).
#[derive(Clone, PartialEq, Debug)]
pub struct CmdSet {
    pub name: String,
    pub file: PathBuf,
    pub kind: SetKind,
    /// The Projects (their folders) it is used in; Mine and the Project's own say nothing.
    pub projects: Vec<PathBuf>,
    /// Device names, or `#tag`s; empty: every Device.
    pub devices: Vec<String>,
    /// Used in this Project.
    pub here: bool,
    pub cmds: Vec<TermCmd>,
}

impl CmdSet {
    /// "My commands", or the Set's name.
    pub fn label(&self) -> String {
        match self.kind {
            SetKind::Mine => "My commands".to_string(),
            SetKind::Project => "Project".to_string(),
            SetKind::Named => self.name.clone(),
        }
    }
    /// Whether it runs on `d` (a Device, or none yet).
    pub fn runs_on(&self, d: Option<&Device>) -> bool {
        self.devices.is_empty() || d.is_some_and(|d| self.devices.iter().any(|x| match x.strip_prefix('#') {
            Some(tag) => d.tags.iter().any(|t| t.trim_start_matches('#') == tag),
            None => *x == d.name,
        }))
    }
    /// `every Device`, or the names and tags ticked.
    pub fn scope(&self) -> String {
        if self.devices.is_empty() { "every Device".to_string() } else { self.devices.join(", ") }
    }
}

/// A Terminal Command: `/name args`.
#[derive(Clone, PartialEq, Debug)]
pub struct TermCmd {
    /// Without the `/`.
    pub name: String,
    pub args: String,
    pub about: String,
    /// The steps it runs (empty for a built-in).
    pub run: Vec<String>,
    /// Its shortcut as nsh writes keys, or "".
    pub key: String,
    /// The Connection Types it runs on; empty: `[Ssh, Adb]`, the types that run commands.
    pub types: Vec<Kind>,
    /// It asks "Run /name on <device>?" before it runs.
    pub ask: bool,
    pub from: Source,
}

impl TermCmd {
    /// Whether it runs on a Device of type `k`: only SSH and ADB run commands,
    /// so Serial, Telnet and Browser never do, whatever `types` says. No type
    /// written is `[Ssh, Adb]`.
    pub fn runs_on_kind(&self, k: Kind) -> bool {
        k.runs_commands() && (self.types.is_empty() || self.types.contains(&k))
    }
    /// "SSH", "SSH or ADB": the types it runs on, as the Devices dock names them
    /// (none written: the ones that run commands).
    pub fn types_text(&self) -> String {
        let kinds = if self.types.is_empty() { Kind::command_kinds() } else { self.types.clone() };
        kinds.iter().map(|k| k.label()).collect::<Vec<_>>().join(" or ")
    }
    /// Its types (a hand-written `types = ["adb"]`) name only types that
    /// cannot run commands: it runs nowhere. None named is every type that can.
    pub fn runs_nowhere(&self) -> bool {
        nowhere_text(&self.types).is_some()
    }
    /// Why it does not run, when it runs nowhere: "/adbonly runs nowhere: its
    /// Connection Types (ADB) cannot run commands", as the Commands tab says it
    /// ([`nowhere_text`]).
    pub fn nowhere_error(&self) -> Option<String> {
        self.runs_nowhere().then(|| format!("/{} runs nowhere: its Connection Types ({}) cannot run commands", self.name, types_list(&self.types)))
    }
}

/// What the Commands tab says in place of a command's Connection Types when
/// they name only types that cannot run commands: "Its Connection Types
/// (ADB) cannot run commands: it runs nowhere". `None` when it runs somewhere
/// (none named: every type that can).
pub fn nowhere_text(types: &[Kind]) -> Option<String> {
    (!types.is_empty() && !types.iter().any(|k| k.runs_commands())).then(|| format!("Its Connection Types ({}) cannot run commands: it runs nowhere", types_list(types)))
}

/// "ADB", "ADB, Serial": types in a list.
fn types_list(types: &[Kind]) -> String {
    types.iter().map(|k| k.label()).collect::<Vec<_>>().join(", ")
}

/// A Connection Type as `commands.toml` writes it (`ssh`).
pub fn kind_of_word(word: &str) -> Option<Kind> {
    let word = word.trim().to_lowercase();
    Kind::ALL.into_iter().find(|k| k.word() == word)
}

/// The built-in commands: their name, args, what they do, what the Settings page shows them running, shortcut.
pub(crate) const BUILT: [(&str, &str, &str, &str, &str); 4] = [
    ("launch", "<screen>", "Open a screen of the app on the test device", "/launch home", "ctrl+shift+l"),
    ("bookmark", "[note]", "Bookmark the lines the last command caused", "/bookmark payment timeout", ""),
    ("clear", "", "Clear the Terminal", "", "ctrl+l"),
    ("help", "", "List every command and key", "", ""),
];

pub fn builtins() -> Vec<TermCmd> {
    BUILT.iter().map(|(n, a, about, runs, k)| TermCmd { name: n.to_string(), args: a.to_string(), about: about.to_string(), run: vec![runs.to_string()], key: k.to_string(), types: Vec::new(), ask: false, from: Source::Built }).collect()
}

/// One `commands.toml`.
#[derive(Deserialize, Default, Debug)]
#[serde(deny_unknown_fields)]
struct FileDef {
    launch: Option<String>,
    /// A named Set's Projects (their folders) and Devices.
    #[serde(default)]
    projects: Vec<String>,
    #[serde(default)]
    devices: Vec<String>,
    #[serde(default)]
    command: Vec<CmdDef>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct CmdDef {
    name: String,
    #[serde(default)]
    args: String,
    #[serde(default, alias = "description")]
    about: String,
    run: Steps,
    #[serde(default)]
    key: String,
    /// The Connection Types it runs on (`ssh`, `adb`, `serial`, `telnet`).
    #[serde(default)]
    types: Vec<String>,
    /// Ask before running.
    #[serde(default)]
    ask: bool,
}

#[derive(Deserialize, Debug)]
#[serde(untagged)]
enum Steps {
    One(String),
    Many(Vec<String>),
}

/// What the `commands.toml` files hold now.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Loaded {
    /// The project's file, when there is one.
    pub project: Option<PathBuf>,
    /// This Project's folder (where `.logviewer/` is, or would be).
    pub root: Option<PathBuf>,
    pub user: PathBuf,
    /// The commands usable here: the Project's, then the Sets' used here, then
    /// Mine's; a name already taken is hidden by the first one.
    pub cmds: Vec<TermCmd>,
    /// Every Command Set: the Project's, Mine, then the named ones (by name).
    pub sets: Vec<CmdSet>,
    /// The project's (else the user's) `launch`.
    pub launch: Option<String>,
    /// Why a file could not be read.
    pub errors: Vec<String>,
    /// When each file was last changed (to read again only on a change).
    pub(crate) stamp: Vec<Option<SystemTime>>,
}

/// Parses one `commands.toml`.
pub fn parse(text: &str, from: Source) -> Result<(Vec<TermCmd>, Option<String>), String> {
    parse_set(text, from).map(|(c, l, _, _)| (c, l))
}

/// Parses one `commands.toml`, with a named Set's Projects and Devices.
fn parse_set(text: &str, from: Source) -> Result<(Vec<TermCmd>, Option<String>, Vec<String>, Vec<String>), String> {
    let def: FileDef = toml::from_str(text).map_err(|e| e.message().to_string())?;
    let (projects, devices) = (def.projects.clone(), def.devices.clone());
    let mut out = Vec::new();
    for c in def.command {
        let name = c.name.trim().trim_start_matches('/').to_string();
        if name.is_empty() || !name.chars().all(|ch| ch.is_alphanumeric() || ch == '-' || ch == '_') {
            return Err(format!("“{}” is not a command name: letters, digits, - and _", c.name));
        }
        let run = match c.run {
            Steps::One(s) => vec![s],
            Steps::Many(v) => v,
        };
        let mut types = Vec::new();
        for t in &c.types {
            let Some(k) = kind_of_word(t) else {
                return Err(format!("/{name}: “{t}” is not a Connection Type: {}", Kind::ALL.map(|k| k.word()).join(", ")));
            };
            if !types.contains(&k) {
                types.push(k);
            }
        }
        out.push(TermCmd { name, args: c.args, about: c.about, run, key: to_stroke(&c.key), types, ask: c.ask, from: from.clone() });
    }
    Ok((out, def.launch, projects, devices))
}

/// `⌃⇧1` or `ctrl+shift+1` -> `ctrl+shift+1`.
fn to_stroke(k: &str) -> String {
    let k = k.trim();
    if k.is_empty() || k.contains('+') {
        return k.to_lowercase();
    }
    let mut parts = Vec::new();
    let mut key = String::new();
    for ch in k.chars() {
        match ch {
            '⌃' => parts.push("ctrl".to_string()),
            '⇧' => parts.push("shift".to_string()),
            '⌥' => parts.push("alt".to_string()),
            '⌘' => parts.push("cmd".to_string()),
            c => key.push(c),
        }
    }
    parts.push(key.to_lowercase());
    parts.join("+")
}

/// The project's `commands.toml` for files in `dir`: in it or the nearest folder above.
pub fn project_file(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().map(|d| d.join(".logviewer").join("commands.toml")).find(|f| f.is_file())
}

pub fn user_file() -> PathBuf {
    config_dir().join("commands.toml")
}

/// The folder of the named Command Sets.
pub fn sets_dir() -> PathBuf {
    config_dir().join("command-sets")
}

/// The named Sets' files, by name.
pub(crate) fn set_files() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(sets_dir()).map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect()).unwrap_or_default();
    v.sort();
    v
}

/// A Set's name: its file's.
pub fn set_name(f: &Path) -> String {
    f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// Whether `projects` (as a Set lists them) has the Project at `root`.
fn lists(projects: &[PathBuf], root: Option<&Path>) -> bool {
    root.is_some_and(|r| projects.iter().any(|p| p == r))
}

pub(crate) fn stamp(f: &Path) -> Option<SystemTime> {
    std::fs::metadata(f).and_then(|m| m.modified()).ok()
}

/// Reads the project's file, the named Sets and the user's file (blocking, small files).
pub fn load(root: Option<PathBuf>, project: Option<PathBuf>) -> Loaded {
    let user = user_file();
    let named = set_files();
    let mut stamps = vec![project.as_deref().and_then(stamp), stamp(&user)];
    stamps.extend(named.iter().map(|f| stamp(f)));
    let mut out = Loaded { project: project.clone(), root: root.clone(), user: user.clone(), stamp: stamps, ..Loaded::default() };
    let mut user_launch = None;
    let mut files: Vec<(PathBuf, Source, SetKind)> = Vec::new();
    // The Project's own Set shows even before its file is made.
    let pf = project.clone().or_else(|| root.as_ref().map(|r| r.join(".logviewer").join("commands.toml")));
    if let Some(f) = pf {
        files.push((f.clone(), Source::Project(f), SetKind::Project));
    }
    for f in named {
        files.push((f.clone(), Source::Set(f), SetKind::Named));
    }
    files.push((user.clone(), Source::User(user.clone()), SetKind::Mine));
    for (f, from, kind) in files {
        let text = std::fs::read_to_string(&f).unwrap_or_default();
        let name = match kind {
            SetKind::Project => root.as_ref().and_then(|r| r.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Project".into()),
            SetKind::Mine => "Mine".to_string(),
            SetKind::Named => set_name(&f),
        };
        let mut set = CmdSet { name, file: f.clone(), kind, projects: Vec::new(), devices: Vec::new(), here: kind != SetKind::Named, cmds: Vec::new() };
        match parse_set(&text, from.clone()) {
            Ok((cmds, launch, projects, devices)) => {
                set.projects = projects.into_iter().map(PathBuf::from).collect();
                set.devices = devices;
                if kind == SetKind::Named {
                    set.here = lists(&set.projects, root.as_deref());
                }
                for c in &cmds {
                    if BUILT.iter().any(|b| b.0 == c.name) {
                        out.errors.push(format!("{}: /{} is already a command", f.display(), c.name));
                        continue;
                    }
                    // A name already taken here stays the first one's (the other is hidden).
                    if set.here && !out.cmds.iter().any(|x| x.name == c.name) {
                        out.cmds.push(c.clone());
                    }
                }
                set.cmds = cmds.into_iter().filter(|c| !BUILT.iter().any(|b| b.0 == c.name)).collect();
                match kind {
                    SetKind::Mine => user_launch = launch,
                    SetKind::Project => out.launch = launch,
                    SetKind::Named => {}
                }
            }
            Err(e) => out.errors.push(format!("{}: {e}", f.display())),
        }
        out.sets.push(set);
    }
    out.launch = out.launch.or(user_launch);
    out
}

impl Loaded {
    /// What the Commands dock shows: the commands without their steps, and
    /// without the files' stamps. A keystroke in a Script changes only those,
    /// so a memo of this stays equal and the dock's rows are not made again.
    pub fn without_steps(&self) -> Loaded {
        let mut l = self.clone();
        l.stamp.clear();
        for c in l.cmds.iter_mut().chain(l.sets.iter_mut().flat_map(|s| s.cmds.iter_mut())) {
            c.run.clear();
        }
        l
    }
    /// Whether `/name` asks before it runs: it, or a command its steps run.
    pub fn asks(&self, name: &str) -> bool {
        self.asker(name).is_some()
    }
    /// The command that makes `/name` ask before it runs: itself, else the
    /// first command its steps run (followed in order, nested too) that asks.
    /// `None`: it does not ask.
    pub fn asker(&self, name: &str) -> Option<String> {
        fn go(l: &Loaded, name: &str, depth: usize) -> Option<String> {
            // As deep as the steps are followed when it runs (`engine`).
            if depth > 4 {
                return None;
            }
            let c = l.cmds.iter().find(|c| c.name == name)?;
            if c.ask {
                return Some(c.name.clone());
            }
            c.run.iter().filter_map(|s| s.trim().strip_prefix('/')).find_map(|s| go(l, s.split_whitespace().next().unwrap_or(""), depth + 1))
        }
        go(self, name, 0)
    }
    /// The Set a command comes from.
    pub fn set_of(&self, from: &Source) -> Option<&CmdSet> {
        let f = from.file()?;
        self.sets.iter().find(|s| s.file == f)
    }
    /// The command `c` of a Set used here is hidden by: the label of the Set whose `/name` is used instead.
    pub fn hidden_by(&self, c: &TermCmd) -> Option<String> {
        let first = self.cmds.iter().find(|x| x.name == c.name)?;
        (first.from != c.from).then(|| self.set_of(&first.from).map(|s| s.label()).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commands_and_launch() {
        let text = r#"
launch = "am start {screen}"
[[command]]
name = "checkout"
args = "<order>"
about = "Place a test order"
run = "curl -d order={1}"
key = "⌃1"
[[command]]
name = "smoke"
run = ["/launch home", "!systemctl is-active api"]
"#;
        let (cmds, launch) = parse(text, Source::User(PathBuf::from("x"))).unwrap();
        assert_eq!(launch.as_deref(), Some("am start {screen}"));
        assert_eq!(cmds.len(), 2);
        assert_eq!(cmds[0].key, "ctrl+1");
        assert_eq!(cmds[1].run, vec!["/launch home", "!systemctl is-active api"]);
        assert!(parse("[[command]]\nname = \"a b\"\nrun = \"x\"", Source::Built).is_err());
        assert!(parse("[[command]]\nname = \"a\"\nrun = \"x\"\nwat = 1", Source::Built).is_err());
    }

    #[test]
    fn parses_types_and_ask() {
        let text = r#"
[[command]]
name = "restart"
run = "sudo systemctl restart api"
types = ["ssh", "SSH", "adb"]
ask = true
[[command]]
name = "safe"
run = ["/restart", "df -h"]
[[command]]
name = "plain"
run = "df -h"
"#;
        let (cmds, _) = parse(text, Source::User(PathBuf::from("x"))).unwrap();
        assert_eq!(cmds[0].types, vec![Kind::Ssh, Kind::Adb]);
        assert!(cmds[0].ask);
        assert_eq!(cmds[0].types_text(), "SSH or ADB");
        assert!(cmds[0].runs_on_kind(Kind::Adb) && !cmds[0].runs_on_kind(Kind::Serial));
        // No type written is SSH and ADB: Serial, Telnet and Browser never run it.
        assert!(cmds[2].types.is_empty() && !cmds[2].ask);
        assert!(cmds[2].runs_on_kind(Kind::Ssh) && cmds[2].runs_on_kind(Kind::Adb));
        assert!(!cmds[2].runs_on_kind(Kind::Serial) && !cmds[2].runs_on_kind(Kind::Telnet) && !cmds[2].runs_on_kind(Kind::Browser));
        assert_eq!(cmds[2].types_text(), "SSH or ADB");
        // SSH and ADB can run commands: neither runs nowhere.
        assert!(!cmds[0].runs_nowhere() && !cmds[2].runs_nowhere() && cmds[0].nowhere_error().is_none());
        let e = parse("[[command]]\nname = \"a\"\nrun = \"x\"\ntypes = [\"usb\"]", Source::Built).unwrap_err();
        assert!(e.contains("usb") && e.contains("ssh, adb, serial, telnet, browser"), "{e}");
        assert!(parse("[[command]]\nname = \"a\"\nrun = \"x\"\nask = \"yes\"", Source::Built).is_err());
        // A command that runs one that asks asks too.
        let l = Loaded { cmds, ..Loaded::default() };
        assert!(l.asks("restart") && l.asks("safe") && !l.asks("plain") && !l.asks("nope"));
        // Which one asks: itself, or the one its steps run.
        assert_eq!(l.asker("restart").as_deref(), Some("restart"));
        assert_eq!(l.asker("safe").as_deref(), Some("restart"));
        assert_eq!(l.asker("plain"), None);
    }

    #[test]
    fn types_that_cannot_run_commands_run_nowhere() {
        let text = "[[command]]\nname = \"portonly\"\nrun = \"echo port\"\ntypes = [\"serial\", \"telnet\", \"browser\"]\n";
        let (cmds, _) = parse(text, Source::User(PathBuf::from("x"))).unwrap();
        assert!(cmds[0].runs_nowhere());
        assert_eq!(nowhere_text(&cmds[0].types).as_deref(), Some("Its Connection Types (Serial, Telnet, Browser) cannot run commands: it runs nowhere"));
        assert_eq!(cmds[0].nowhere_error().as_deref(), Some("/portonly runs nowhere: its Connection Types (Serial, Telnet, Browser) cannot run commands"));
        // ADB can: a command for ADB and Serial runs somewhere.
        assert_eq!(nowhere_text(&[Kind::Adb, Kind::Serial]), None);
    }

    /// The "Run on" list offers only Devices of a type that runs commands.
    #[test]
    fn run_on_lists_only_ssh_and_adb_devices() {
        let cmd = |types: Vec<Kind>| TermCmd { name: "tail".into(), args: String::new(), about: String::new(), run: vec!["tail -f x".into()], key: String::new(), types, ask: false, from: Source::Built };
        let devices: Vec<Device> = [("prod-2", Kind::Ssh), ("tv-box", Kind::Adb), ("board-01", Kind::Serial), ("router-old", Kind::Telnet), ("chrome-dev", Kind::Browser)].iter().map(|(n, k)| Device::new(n, *k)).collect();
        let run_on = |c: &TermCmd| -> Vec<&str> { devices.iter().filter(|d| c.runs_on_kind(d.kind)).map(|d| d.name.as_str()).collect() };
        // No Connection Type written: SSH and ADB, never the others.
        assert_eq!(run_on(&cmd(Vec::new())), vec!["prod-2", "tv-box"]);
        // Written ones narrow it; the types that never run commands add nothing.
        assert_eq!(run_on(&cmd(vec![Kind::Ssh])), vec!["prod-2"]);
        assert_eq!(run_on(&cmd(vec![Kind::Adb, Kind::Telnet])), vec!["tv-box"]);
        assert!(run_on(&cmd(vec![Kind::Serial, Kind::Telnet, Kind::Browser])).is_empty());
    }

    #[test]
    fn finds_the_project_file_up_the_tree() {
        let root = std::env::temp_dir().join(format!("log_nsh_term_up_{}", std::process::id()));
        let deep = root.join("a/b/c");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(root.join(".logviewer")).unwrap();
        std::fs::write(root.join(".logviewer/commands.toml"), "").unwrap();
        assert_eq!(project_file(&deep), Some(root.join(".logviewer/commands.toml")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
