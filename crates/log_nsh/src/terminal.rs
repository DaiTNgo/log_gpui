//! The Terminal of a log tab (⌃`): a console in the manner of an agent CLI,
//! not a shell attached to the machine. It sits above the Focus Pane.
//!
//! A line starting with `/` runs a Terminal Command; typing `/` lists them,
//! kept by the letters typed in order (`/chk` finds `/checkout`), ↑↓ pick one,
//! Tab completes it, Enter runs it. Built in:
//! - `/launch <screen>` opens a screen of the app on the test device, with
//!   the project's `launch` command (below);
//! - `/bookmark [note]` keeps the lines the last command caused as a Bookmark;
//! - `/clear` empties the console, `/help` lists every command and key.
//!
//! A line starting with `!` runs a shell command on the Device the Live Log
//! Space shown follows (through `device::Remote::exec`); what it prints streams
//! into the console. After each command the console says how many new lines
//! it caused in the Log Space shown ("ran on prod-2 · 10:07:10 · 12 new
//! lines in api-prod"); those lines are in the view and the Focus Pane like
//! any other. ↑ / ↓ in an empty list go through the lines typed before.
//!
//! The Terminal is there only on a Live Log Space that follows a Device
//! ([`has_terminal`]): `!` runs on that Device and nowhere else, and the
//! prompt says its name ("prod-2 ›"). How many lines a command caused is
//! counted by the Live Log Space (`live::mark`, `live::lines_since`); a
//! press on "12 new lines in api-prod" shows the first of them still held.
//! Right-click a pinned command for Run, Edit… and Unpin; right-click the
//! console for Copy, Copy all and Clear. The lines typed (↑ ↓) are kept for
//! this run of the app only, never in a file: a shell command can hold a
//! password or a token.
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

use crate::device::{self, Device, ExecOut};
use crate::kit::*;
use crate::palette_ui::{self, Command, key_label};
use crate::picker::config_dir;
use crate::state::{SharedSpace, Ws};
use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// How long after a command ends its lines are counted (a Live space's
/// lines come a little after what caused them).
const SETTLE: Duration = Duration::from_millis(600);
/// How often the `commands.toml` files are looked at again.
const RELOAD: Duration = Duration::from_secs(2);
/// The most nested `/command` steps followed.
const DEPTH: usize = 4;

// ----- where the Terminal is -----------------------------------------------------

/// What the Terminal says where it cannot run anything.
pub const NO_DEVICE: &str = "This Log Space has no Device to run commands on";

/// The name of the Device the Log Space shown follows: a Live Log Space
/// reading Remote Files or a Remote Command on it (not this Mac).
pub fn device_name(w: Ws) -> Option<String> {
    let id = w.file.with(|f| f.as_ref().map(|f| f.id))?;
    crate::live::device_of(w, id).filter(|n| n != crate::live::THIS_MAC)
}

/// The Terminal is there (its tab, ⌃`, its commands in the Command Palette)
/// only on a Live Log Space that follows a Device.
pub fn has_terminal(w: Ws) -> bool {
    device_name(w).is_some()
}

/// The Command Palette's commands that need the Terminal: its own
/// (`terminal.…`, each Terminal Command) and "Move Terminal to…".
pub fn needs_terminal(id: &str) -> bool {
    id.starts_with("terminal.") || id.starts_with("bottom_view.terminal_")
}

/// The Device's name as the prompt says it: cut in the middle past 24 characters.
pub fn prompt_name(name: &str) -> String {
    const MAX: usize = 24;
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= MAX {
        return name.to_string();
    }
    let head = (MAX - 1) / 2;
    let tail = MAX - 1 - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// The connection to the Device is lost: its Live files are reconnecting, or its tab lost it.
fn offline(w: Ws, name: &str) -> bool {
    w.dev.rt_of(name).conn == crate::devices::Conn::Lost || crate::live::shown(w).is_some_and(|(_, _, i)| i.files.iter().any(|f| f.device == name && f.lost.is_some()))
}

/// "prod-2 ›", or "prod-2 (offline) ›" while the connection is lost.
fn prompt_text(w: Ws) -> (String, bool) {
    match device_name(w) {
        Some(n) => {
            let off = offline(w, &n);
            (format!("{}{} ›", prompt_name(&n), if off { " (offline)" } else { "" }), off)
        }
        None => ("›".to_string(), false),
    }
}

// ----- the commands ------------------------------------------------------------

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
    pub from: Source,
}

/// The built-in commands: their name, args, what they do, what the Settings page shows them running, shortcut.
const BUILT: [(&str, &str, &str, &str, &str); 4] = [
    ("launch", "<screen>", "Open a screen of the app on the test device", "/launch home", "ctrl+shift+l"),
    ("bookmark", "[note]", "Bookmark the lines the last command caused", "/bookmark payment timeout", ""),
    ("clear", "", "Clear the Terminal", "", "ctrl+l"),
    ("help", "", "List every command and key", "", ""),
];

pub fn builtins() -> Vec<TermCmd> {
    BUILT.iter().map(|(n, a, about, runs, k)| TermCmd { name: n.to_string(), args: a.to_string(), about: about.to_string(), run: vec![runs.to_string()], key: k.to_string(), from: Source::Built }).collect()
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
    stamp: Vec<Option<SystemTime>>,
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
        out.push(TermCmd { name, args: c.args, about: c.about, run, key: to_stroke(&c.key), from: from.clone() });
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
fn set_files() -> Vec<PathBuf> {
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

fn stamp(f: &Path) -> Option<SystemTime> {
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

// ----- the state ---------------------------------------------------------------

/// A line of the console.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
    /// A command's result line: the part of `text` saying "12 new lines in
    /// api-prod" (when more than 0), and the lines it means.
    pub link: Option<(std::ops::Range<usize>, Caused)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The first line: where `!` runs.
    Head,
    /// What was typed.
    You,
    Out,
    Err,
    /// The app's own words (`runs …`, `▸ Opened …`).
    Note,
    /// How many lines a command caused.
    Caused,
}

/// The lines a command caused in the Live Log Space `id` (file `part`
/// alone, or merged; `space` is the key of that view): each one's file and
/// place among every line it held, so they are found while rows move.
#[derive(Clone, PartialEq, Debug)]
pub struct Caused {
    pub space: u64,
    pub id: u64,
    pub part: Option<usize>,
    pub lines: Vec<(usize, i64)>,
    pub what: String,
}

impl Caused {
    /// The rows of those still held, sorted.
    pub fn rows(&self) -> Vec<usize> {
        crate::live::rows_held(self.id, self.part, &self.lines)
    }
}

/// The Terminal's signals: one field of `Ws`.
#[derive(Clone, Copy)]
pub struct Term {
    pub open: Signal<bool>,
    /// What is typed.
    pub q: Signal<String>,
    /// The picked row of the `/` list.
    pub sel: Signal<usize>,
    pub lines: Signal<Vec<Line>>,
    pub loaded: Signal<Loaded>,
    pub caused: Signal<Option<Caused>>,
    /// Lines typed before (oldest first), and where ↑ is among them: in
    /// memory for this run of the app only, never written to a file.
    pub history: Signal<Vec<String>>,
    pub hist_at: Signal<Option<usize>>,
    /// A command is running: what is typed waits.
    pub busy: Signal<bool>,
    pub focused: Signal<bool>,
    /// The console's text selected now (empty: none).
    pub selected: Signal<String>,
    pub field: ElementRef,
    pub scroller: ElementRef,
}

impl Term {
    pub fn new() -> Self {
        Term {
            open: signal(false),
            q: signal(String::new()),
            sel: signal(0),
            lines: signal(Vec::new()),
            loaded: signal(Loaded::default()),
            caused: signal(None),
            history: signal(Vec::new()),
            hist_at: signal(None),
            busy: signal(false),
            focused: signal(false),
            selected: signal(String::new()),
            field: element_ref(),
            scroller: element_ref(),
        }
    }
}

impl Default for Term {
    fn default() -> Self {
        Self::new()
    }
}

/// Every command: the built-ins, then the project's and the user's.
pub fn all(w: Ws) -> Vec<TermCmd> {
    let mut v = builtins();
    v.extend(w.term.loaded.with(|l| l.cmds.clone()));
    v
}

/// The project's `commands.toml` for the shown Log Space: the one of its first
/// file's folder. A Live Log Space's files are on its Device, so it takes the
/// project of the first Log Space open from this Mac, else of the folder the
/// app was started in. With it, this Project's folder: where `.logviewer/`
/// is, else the folder looked from.
fn project_of(w: Ws) -> (Option<PathBuf>, Option<PathBuf>) {
    fn local_dir(s: &SharedSpace) -> Option<PathBuf> {
        let d = s.space.files.first()?.path.parent()?.to_path_buf();
        (d.is_absolute() && d.is_dir()).then_some(d)
    }
    let shown = w.file.with(|f| f.as_ref().map(|f| (f.id, local_dir(f))));
    let dir = match &shown {
        Some((_, Some(d))) => Some(d.clone()),
        _ => w.loaded().iter().filter(|s| shown.as_ref().map(|x| x.0) != Some(s.id)).find_map(local_dir).or_else(|| std::env::current_dir().ok()),
    };
    let Some(dir) = dir else { return (None, None) };
    let file = project_file(&dir);
    let root = file.as_ref().and_then(|f| f.parent()?.parent().map(Path::to_path_buf)).unwrap_or(dir);
    (Some(root), file)
}

/// This Project's name: its folder's.
pub fn project_name(w: Ws) -> String {
    w.term.loaded.with(|l| l.root.as_ref().and_then(|r| r.file_name()).map(|n| n.to_string_lossy().to_string())).unwrap_or_else(|| "this Project".to_string())
}

/// Reads the files again when they changed (or the shown space's project did);
/// the shortcuts are bound again.
pub fn reload(w: Ws) {
    let (root, project) = project_of(w);
    let user = user_file();
    let mut stamps = vec![project.as_deref().and_then(stamp), stamp(&user)];
    stamps.extend(set_files().iter().map(|f| stamp(f)));
    let fresh = w.term.loaded.with(|l| l.project == project && l.root == root && l.user == user && l.stamp == stamps);
    if fresh && w.term.loaded.with(|l| !l.stamp.is_empty()) {
        return;
    }
    w.term.loaded.set(load(root, project));
    register(w);
}

/// Reads the files again now (after the app wrote one).
pub fn reload_now(w: Ws) {
    w.term.loaded.update(|l| l.stamp.clear());
    reload(w);
}

// ----- shortcuts, through the Command Palette's registry -------------------------

static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);

/// A `&'static str` for `s`, made once per text (the registry's ids are static).
fn intern(s: String) -> &'static str {
    let mut g = NAMES.lock().unwrap();
    let set = g.get_or_insert_with(HashSet::new);
    if let Some(&k) = set.get(s.as_str()) {
        return k;
    }
    let k: &'static str = Box::leak(s.into_boxed_str());
    set.insert(k);
    k
}

const PREFIX: &str = "terminal./";

/// Puts every Terminal Command into the palette's registry (with its shortcut),
/// and takes out those no longer in a file.
fn register(w: Ws) {
    let cmds = all(w);
    let ids: Vec<&'static str> = cmds.iter().map(|c| intern(format!("{PREFIX}{}", c.name))).collect();
    w.palette.commands.update(|v| v.retain(|c| !c.id.starts_with(PREFIX) || ids.contains(&c.id)));
    for (c, id) in cmds.into_iter().zip(ids) {
        w.palette.add(Command {
            id,
            group: "Terminal",
            title: intern(format!("/{}", c.name)),
            key: intern(c.key.clone()),
            keymap: None,
            log_only: true,
            on: None,
            run: run_bound,
        });
    }
}

/// A Terminal Command's shortcut (or its row in the palette): one without
/// args runs at once; one that takes args opens the Terminal with its name
/// typed. Where no Terminal is, it runs in its Commands tab, as a double
/// click in the Commands dock does.
fn run_bound(w: Ws) {
    let Some(name) = palette_ui::running().strip_prefix(PREFIX) else { return };
    let Some(c) = all(w).into_iter().find(|c| c.name == name) else { return };
    if !has_terminal(w) {
        return crate::commands::run_in_tab(w, &c);
    }
    show(w);
    if c.args.starts_with('<') {
        w.term.q.set(format!("/{} ", c.name));
        focus(w);
    } else {
        run_line(w, format!("/{}", c.name));
    }
}

/// Binds ⌃` and the commands' shortcuts, and reads the `commands.toml` files
/// now, whenever the shown space changes, and every few seconds.
pub fn install(w: Ws) {
    // ⌃` (terminal.toggle) is registered by `bottom::install`, which also hides it.
    reload(w);
    effect(move || {
        w.file.with(|_| ());
        untracked(|| reload(w));
    });
    fn tick(w: Ws) {
        set_timeout(RELOAD, move || {
            reload(w);
            tick(w);
        });
    }
    tick(w);
}

/// Shows the Terminal (with its first line, the first time).
pub fn show(w: Ws) {
    w.term.open.set(true);
    if w.term.lines.with(Vec::is_empty) {
        head(w);
    }
}

pub(crate) fn focus(w: Ws) {
    let f = w.term.field;
    set_timeout(Duration::from_millis(30), move || f.focus());
}

fn head(w: Ws) {
    let on = server(w).map_or("no Device yet".to_string(), |d| format!("! runs on {}", d.name));
    let text = format!("{} · {on} · / for commands", w.space_name());
    w.term.lines.set(vec![Line { kind: Kind::Head, text, link: None }]);
}

// ----- the / list ----------------------------------------------------------------

/// The commands the typed `/word` keeps: those it starts first, then those
/// with its letters in order. `None` while no `/` list shows.
pub fn listed(w: Ws) -> Option<Vec<TermCmd>> {
    let q = w.term.q.get();
    let word = q.strip_prefix('/')?;
    if word.contains(' ') {
        return None;
    }
    let word = word.to_lowercase();
    let mut first = Vec::new();
    let mut rest = Vec::new();
    for c in all(w) {
        if c.name.starts_with(&word) {
            first.push(c);
        } else if in_order(&word, &c.name) {
            rest.push(c);
        }
    }
    first.extend(rest);
    Some(first)
}

fn in_order(word: &str, name: &str) -> bool {
    let mut it = name.chars();
    word.chars().all(|ch| it.any(|n| n == ch))
}

fn arrow(w: Ws, down: bool) {
    let t = w.term;
    if let Some(v) = listed(w).filter(|v| !v.is_empty()) {
        let s = t.sel.get();
        t.sel.set(if down { (s + 1).min(v.len() - 1) } else { s.saturating_sub(1) });
        return;
    }
    // History: ↑ older, ↓ newer, past the newest an empty field.
    let h = t.history.get();
    if h.is_empty() {
        return;
    }
    let at = match (t.hist_at.get(), down) {
        (None, false) => Some(h.len() - 1),
        (None, true) => None,
        (Some(i), false) => Some(i.saturating_sub(1)),
        (Some(i), true) if i + 1 < h.len() => Some(i + 1),
        (Some(_), true) => None,
    };
    t.hist_at.set(at);
    t.q.set(at.map(|i| h[i].clone()).unwrap_or_default());
}

/// Tab: the picked command's name, then a space for its args.
fn complete(w: Ws) {
    if let Some(c) = listed(w).and_then(|v| v.get(w.term.sel.get()).cloned()) {
        w.term.q.set(format!("/{} ", c.name));
        w.term.sel.set(0);
    }
}

/// Enter: the picked command of the list (completed when it takes args), else the line typed.
fn submit(w: Ws) {
    let t = w.term;
    if let Some(c) = listed(w).and_then(|v| v.get(t.sel.get()).cloned()) {
        if c.args.starts_with('<') {
            complete(w);
            return;
        }
        t.q.set(format!("/{}", c.name));
    }
    let line = t.q.get().trim().to_string();
    if line.is_empty() || t.busy.get() {
        return;
    }
    t.q.set(String::new());
    t.sel.set(0);
    t.hist_at.set(None);
    t.history.update(|h| {
        h.retain(|x| x != &line);
        h.push(line.clone());
    });
    run_line(w, line);
}

// ----- running -------------------------------------------------------------------

fn say(w: Ws, kind: Kind, text: impl Into<String>) {
    let text = text.into();
    w.term.lines.update(|v| v.push(Line { kind, text, link: None }));
    let s = w.term.scroller;
    set_timeout(Duration::from_millis(20), move || s.scroll_to_end(false));
}

/// A step of a command: a built-in, or a shell command on the Device.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Built(String, String),
    Shell(String),
    Note(String),
}

/// The names of what a command takes: `<service> [note]` -> `service`, `note`.
pub fn arg_names(spec: &str) -> Vec<String> {
    spec.split_whitespace().map(|w| w.trim_matches(|c| c == '<' || c == '>' || c == '[' || c == ']').to_string()).filter(|w| !w.is_empty()).collect()
}

/// The words after a command's name put into a step: `{args}` all of them,
/// `{1}` … `{9}` one each, and `{service}` the word typed for `<service>`.
fn fill(step: &str, spec: &str, args: &str) -> String {
    let words: Vec<&str> = args.split_whitespace().collect();
    let mut s = step.replace("{args}", args);
    for (i, n) in arg_names(spec).iter().enumerate() {
        s = s.replace(&format!("{{{n}}}"), words.get(i).copied().unwrap_or(""));
    }
    for i in 1..=9 {
        s = s.replace(&format!("{{{i}}}"), words.get(i - 1).copied().unwrap_or(""));
    }
    s
}

/// `{device}` and `{user}` of the Device a step runs on.
fn fill_device(step: &str, dev: Option<&Device>) -> String {
    match dev {
        Some(d) => step.replace("{device}", &d.name).replace("{user}", &d.user),
        None => step.to_string(),
    }
}

/// What `/name args` (or `!cmd`) runs in the Terminal, on its Device.
fn steps_of(w: Ws, line: &str, depth: usize) -> Result<Vec<Step>, String> {
    steps_on(w, line, server(w).as_ref(), depth)
}

/// What `/name args` (or `!cmd`) runs on `dev`, step by step; `Err` says why not.
pub(crate) fn steps_on(w: Ws, line: &str, dev: Option<&Device>, depth: usize) -> Result<Vec<Step>, String> {
    if let Some(cmd) = line.strip_prefix('!') {
        let cmd = cmd.trim();
        return if cmd.is_empty() { Err("Type a shell command after !".into()) } else { Ok(vec![Step::Shell(cmd.to_string())]) };
    }
    let Some(rest) = line.strip_prefix('/') else {
        return Err("Type / for a command, or ! to run a shell command".into());
    };
    let (name, args) = rest.split_once(' ').map_or((rest, ""), |(n, a)| (n, a.trim()));
    if name == "launch" {
        if args.is_empty() {
            return Err("Which screen? /launch <screen>".into());
        }
        let Some(tpl) = w.term.loaded.with(|l| l.launch.clone()) else {
            return Err("No launch command: add launch = \"…{screen}…\" to .logviewer/commands.toml".into());
        };
        return Ok(vec![Step::Shell(fill_device(&tpl.replace("{screen}", args), dev)), Step::Note(format!("▸ Opened {args} on the test device"))]);
    }
    if BUILT.iter().any(|b| b.0 == name) {
        return Ok(vec![Step::Built(name.to_string(), args.to_string())]);
    }
    let Some(c) = w.term.loaded.with(|l| l.cmds.iter().find(|c| c.name == name).cloned()) else {
        return Err(format!("No command /{name} · /help lists them"));
    };
    if depth >= DEPTH {
        return Err(format!("/{name} runs commands too deep"));
    }
    // A Set chosen for some Devices runs only there.
    if let Some(set) = w.term.loaded.with(|l| l.set_of(&c.from).cloned()) {
        if !set.runs_on(dev) {
            return Err(format!("{} runs only on {}: not on {}", set.label(), set.scope(), dev.map_or("this Device".to_string(), |d| d.name.clone())));
        }
    }
    let mut out = Vec::new();
    for step in &c.run {
        let s = fill_device(&fill(step, &c.args, args), dev);
        if s.starts_with('/') {
            out.extend(steps_on(w, &s, dev, depth + 1)?);
        } else {
            let cmd = s.strip_prefix('!').unwrap_or(&s).trim().to_string();
            out.push(Step::Note(format!("runs {cmd}")));
            out.push(Step::Shell(cmd));
        }
    }
    Ok(out)
}

/// Runs a line typed in the Terminal (or a command's shortcut).
pub fn run_line(w: Ws, line: String) {
    say(w, Kind::You, line.clone());
    let steps = match steps_of(w, &line, 0) {
        Ok(s) => s,
        Err(e) => return say(w, Kind::Err, e),
    };
    // Commands that only change the Terminal cause no lines: no count after them.
    if let [Step::Built(name, args)] = steps.as_slice() {
        return builtin(w, name, args);
    }
    // Each file's place before it runs: the lines after it are the ones it caused.
    let at = w.file.get().and_then(|sp| crate::live::mark(sp.id).map(|m| (sp.key(), sp.id, sp.part, m)));
    let t = w.term;
    t.busy.set(true);
    let dev = server(w);
    w.root.run(|| {
        spawn(async move {
            let (ok, on) = run_steps(steps, dev, Rc::new(TermSink(w))).await;
            if ok || on.is_some() {
                set_timeout(SETTLE, move || {
                    let c = at.map(|(space, id, part, m)| Caused { space, id, part, lines: crate::live::lines_since(id, part, &m), what: line });
                    caused(w, c, on);
                    t.busy.set(false);
                });
            } else {
                t.busy.set(false);
            }
        })
    });
}

/// Where the steps of a command say what they do and print: the Terminal's
/// console, or the result view of a Commands tab.
pub(crate) trait Sink {
    fn say(&self, kind: Kind, text: String);
    /// A built-in step (`/bookmark`, `/clear`, `/help`).
    fn built(&self, name: &str, args: &str);
    /// Still wanted: after a Stop, what comes is dropped and no step follows.
    fn live(&self) -> bool {
        true
    }
}

/// The Terminal's console.
struct TermSink(Ws);

impl Sink for TermSink {
    fn say(&self, kind: Kind, text: String) {
        say(self.0, kind, text);
    }
    fn built(&self, name: &str, args: &str) {
        builtin(self.0, name, args);
    }
}

/// Runs `steps` in order on `dev`, saying each into `sink`; a step that
/// fails stops the rest. Whether all ended well, and the Device a shell
/// step ran on.
pub(crate) async fn run_steps(steps: Vec<Step>, dev: Option<Device>, sink: Rc<dyn Sink>) -> (bool, Option<String>) {
    let mut on: Option<String> = None;
    for step in steps {
        if !sink.live() {
            return (false, on);
        }
        match step {
            Step::Note(n) => sink.say(Kind::Note, n),
            Step::Built(name, args) => sink.built(&name, &args),
            Step::Shell(cmd) => {
                let Some(d) = dev.clone() else {
                    sink.say(Kind::Err, "No Device to run on: follow files on a Device first".into());
                    return (false, on);
                };
                on = Some(d.name.clone());
                if !shell(sink.clone(), d, cmd).await {
                    return (false, on);
                }
            }
        }
    }
    (true, on)
}

/// Says how many lines the command caused (a press on the count shows the
/// first), and keeps them for `/bookmark`.
fn caused(w: Ws, c: Option<Caused>, on: Option<String>) {
    let n = c.as_ref().map_or(0, |c| c.lines.len());
    let at = chrono::Local::now().format("%H:%M:%S");
    let mut text = match on {
        Some(d) => format!("ran on {d} · {at}"),
        None => format!("ran · {at}"),
    };
    text.push_str(" · ");
    let from = text.len();
    text.push_str(&format!("{n} new line{} in {}", if n == 1 { "" } else { "s" }, w.space_name()));
    let link = c.clone().filter(|_| n > 0).map(|c| (from..text.len(), c));
    if n > 0 {
        text.push_str(" · /bookmark keeps them");
    }
    w.term.lines.update(|v| v.push(Line { kind: Kind::Caused, text, link }));
    let s = w.term.scroller;
    set_timeout(Duration::from_millis(20), move || s.scroll_to_end(false));
    w.term.caused.set(c);
}

/// A press on "12 new lines in api-prod": the Main View shows the first of
/// them still held (its Log Space first, when another shows), as the current line.
pub fn show_caused(w: Ws, c: &Caused) {
    let Some(&first) = c.rows().first() else {
        return w.say("Those lines are no longer held".to_string());
    };
    if w.file.with_untracked(|f| f.as_ref().map(|f| f.key())) != Some(c.space) {
        w.open_entry(c.id, c.part);
    }
    w.show_line(first);
}

/// Runs `cmd` on `d`, its output streamed into `sink`. `true` when it ended well.
async fn shell(sink: Rc<dyn Sink>, d: Device, cmd: String) -> bool {
    enum Ev {
        Out(ExecOut),
        End(Result<Option<u32>, String>),
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Ev>();
    std::thread::spawn(move || {
        let r = device::remote();
        let tx2 = tx.clone();
        let end = r.exec(&d, &cmd, &mut |o| {
            let _ = tx2.send(Ev::Out(o));
        });
        let _ = tx.send(Ev::End(end));
    });
    // Output comes in pieces: a line shows once it ends (or the command does).
    let mut part = [String::new(), String::new()];
    // A color a line leaves on goes on to the next lines of the same stream.
    let mut carry = [crate::ansi::Carry::default(), crate::ansi::Carry::default()];
    let flush = |part: &mut String, carry: &mut crate::ansi::Carry, kind: Kind, all: bool| {
        while let Some(i) = part.find('\n') {
            let l: String = part.drain(..=i).collect();
            sink.say(kind, carry.carry(l.trim_end_matches(['\n', '\r'])));
        }
        if all && !part.is_empty() {
            sink.say(kind, carry.carry(&std::mem::take(part)));
        }
    };
    while let Some(ev) = rx.recv().await {
        if !sink.live() {
            return false;
        }
        match ev {
            Ev::Out(ExecOut::Stdout(b)) => {
                part[0].push_str(&String::from_utf8_lossy(&b));
                flush(&mut part[0], &mut carry[0], Kind::Out, false);
            }
            Ev::Out(ExecOut::Stderr(b)) => {
                part[1].push_str(&String::from_utf8_lossy(&b));
                flush(&mut part[1], &mut carry[1], Kind::Err, false);
            }
            Ev::End(end) => {
                flush(&mut part[0], &mut carry[0], Kind::Out, true);
                flush(&mut part[1], &mut carry[1], Kind::Err, true);
                return match end {
                    Ok(Some(0)) => true,
                    Ok(Some(code)) => {
                        sink.say(Kind::Err, format!("exit {code}"));
                        false
                    }
                    Ok(None) => {
                        sink.say(Kind::Err, "ended without an exit status".into());
                        false
                    }
                    Err(e) => {
                        sink.say(Kind::Err, e);
                        false
                    }
                };
            }
        }
    }
    false
}

/// The Device `!` runs on: the one the Live Log Space shown follows (a Live
/// Log Space reads from one Device only); none elsewhere.
pub fn server(w: Ws) -> Option<Device> {
    device_name(w).and_then(|n| w.dev.get(&n))
}

fn builtin(w: Ws, name: &str, args: &str) {
    let t = w.term;
    match name {
        "clear" => t.lines.set(Vec::new()),
        "help" => {
            for c in all(w) {
                let key = if c.key.is_empty() { String::new() } else { format!("  {}", key_label(&c.key)) };
                let args = if c.args.is_empty() { String::new() } else { format!(" {}", c.args) };
                say(w, Kind::Out, format!("/{}{args} — {}{key}", c.name, c.about));
            }
            say(w, Kind::Out, "!<command> — run a shell command on the Device of this Live Log Space");
        }
        "bookmark" => bookmark(w, args),
        _ => {}
    }
}

/// `/bookmark`: the lines the last command caused become one Bookmark.
fn bookmark(w: Ws, note: &str) {
    let Some(c) = w.term.caused.get().filter(|c| !c.lines.is_empty()) else {
        return say(w, Kind::Note, "The last command caused no new lines: nothing to bookmark");
    };
    if w.file.with(|f| f.as_ref().map(|f| f.key())) != Some(c.space) {
        return say(w, Kind::Note, "Those lines are in another Log Space: show it to bookmark them");
    }
    let rows = c.rows();
    if rows.is_empty() {
        return say(w, Kind::Note, "Those lines are no longer held");
    }
    let n = rows.len();
    let note = if note.is_empty() { c.what.clone() } else { note.to_string() };
    let list = w.bottom.list.get_untracked();
    w.change_kept("Bookmarked", |k| {
        let id = k.next_id;
        k.next_id += 1;
        k.bookmarks.push(crate::marks::Bookmark { id, space: c.space, rows: rows.clone(), note, list, gone: Vec::new() });
        k.last = Some(id);
    });
    say(w, Kind::Note, format!("▸ Bookmarked {n} line{}", if n == 1 { "" } else { "s" }));
}

// ----- the panel -----------------------------------------------------------------

/// A command's name (`/bookmark`, a pinned chip): it can be pressed.
/// The prompt while the line starts with `!`: a shell command, not one of the app's.

/// A line typed with `!` offers "Save as command"; while saving, the name field and Save under it.
fn line_with_save(w: Ws, i: usize, l: &Line) -> View {
    let row = line_view(w, i, l);
    if l.kind != Kind::You || !l.text.starts_with('!') || l.text.trim() == "!" {
        return row;
    }
    let cs = w.cmds;
    let saving = cs.saving.with(|s| s.as_ref().filter(|(at, _)| *at == i).map(|(_, n)| n.clone()));
    let text = l.text.clone();
    let row = row.child(
        ui("Save as command")
            .ml(px(10.0))
            .text_size(px(11.0))
            .text_color(rgb(pal::ACCENT.get()))
            .cursor_pointer()
            .tooltip(crate::start::tip("Save this line as a command"))
            .test_id(&format!("term-save-{i}"))
            .on_press(move || cs.saving.set(Some((i, crate::commands::name_for(&text))))),
    );
    let Some(name) = saving else { return row };
    let typed = signal(name);
    let (line, line2) = (l.text.clone(), l.text.clone());
    let form = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .ml(px(16.0))
        .mt(px(4.0))
        .mb(px(2.0))
        .px(px(8.0))
        .py(px(5.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(pal::ACCENT_WASH_EDGE.get()))
        .bg(rgb(pal::ACCENT_WASH.get()))
        .test_id("term-save-form")
        .child(ui("Save as").text_size(px(12.0)).text_color(rgb(pal::MUTED.get())))
        .child(
            input()
                .w(px(130.0))
                .h(px(24.0))
                .font_family(MONO)
                .text_size(px(12.0))
                .label("Command name")
                .value(typed)
                .on_change(move |s: &str| typed.set(s.to_string()))
                .submit_behavior(nsh_core::SubmitBehavior::Submit)
                .on_submit(move |_: &str| crate::commands::save_line(w, &line, &typed.get_untracked()))
                .test_id("term-save-name"),
        )
        .child(ui("My commands, every Project").flex_1().min_w(px(0.0)).truncate().text_size(px(12.0)).text_color(rgb(pal::MUTED.get())))
        .child(
            view()
                .h(px(24.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(rgb(pal::ACCENT.get()))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .test_id("term-save-do")
                .on_press(move || crate::commands::save_line(w, &line2, &typed.get_untracked()))
                .child(ui("Save").text_size(px(12.0)).font_weight(FontWeight(500)).text_color(rgb(pal::BG.get()))),
        )
        .child(ui("×").text_size(px(14.0)).text_color(rgb(pal::HINT.get())).cursor_pointer().label("Cancel").test_id("term-save-x").on_press(move || cs.saving.set(None)));
    view().child(row).child(form)
}

fn line_view(w: Ws, i: usize, l: &Line) -> View {
    // What the command printed reads darkest; what the app says about it is quieter.
    let (pre, color, weight) = match l.kind {
        Kind::Head => ("", pal::HINT.get(), 400),
        Kind::You => ("› ", pal::FG.get(), 600),
        Kind::Out => ("  ", pal::FG.get(), 400),
        Kind::Err => ("  ", pal::ERROR.get(), 400),
        Kind::Note => ("  ", pal::MUTED.get(), 400),
        Kind::Caused => ("  ", pal::MUTED.get(), 400),
    };
    let mut row = view().flex_row().mt(px(if l.kind == Kind::You { 8.0 } else { 0.0 }));
    if !pre.is_empty() {
        row = row.child(mono(pre).text_color(rgb(if l.kind == Kind::You { pal::ACCENT.get() } else { pal::GHOST.get() })).font_weight(FontWeight(600)));
    }
    let Some((r, c)) = l.link.clone() else {
        return row.child(ansi_text(&l.text, color).whitespace_normal().flex_1().min_w(px(0.0)).font_weight(FontWeight(weight)));
    };
    // "12 new lines in api-prod" is a link to the first of them.
    let piece = |s: &str| mono(s.to_string()).text_color(rgb(color));
    let parts = view()
        .flex_row()
        .flex_wrap()
        .flex_1()
        .min_w(px(0.0))
        .child(piece(&l.text[..r.start]))
        .child(
            mono(l.text[r.clone()].to_string())
                .text_color(rgb(pal::ACCENT.get()))
                .underline()
                .cursor_pointer()
                .label("Show the first of these lines in the view")
                .tooltip(crate::start::tip("Show the first of these lines in the view"))
                .test_id(&format!("term-caused-{i}"))
                .on_press(move || show_caused(w, &c)),
        )
        .child(piece(&l.text[r.end..]));
    row.child(parts)
}

/// The console's text as it shows: what was typed after "› ", every line in order.
pub fn console_text(w: Ws) -> String {
    w.term.lines.with_untracked(|v| v.iter().map(|l| if l.kind == Kind::You { format!("› {}", l.text) } else { crate::ansi::strip(&l.text) }).collect::<Vec<_>>().join("\n"))
}

/// A line as a command printed it: its ANSI colors in the palette's
/// (`crate::ansi`), the rest in `color`, no escape shown.
pub(crate) fn ansi_text(raw: &str, color: u32) -> Text {
    let (plain, spans) = crate::ansi::parse(raw, color);
    if spans.is_empty() {
        return mono(plain).text_color(rgb(color));
    }
    let mut out = mono("").text_color(rgb(color));
    let mut at = 0;
    for (r, look) in spans {
        if r.start > at {
            out = out.child(SharedString::from(plain[at..r.start].to_string()));
        }
        let mut t = text(SharedString::from(plain[r.clone()].to_string())).text_color(rgb(look.fg));
        if let Some(bg) = look.bg {
            t = t.bg(rgb(bg));
        }
        if look.bold {
            t = t.font_weight(FontWeight(700));
        }
        if look.italic {
            t = t.italic();
        }
        if look.underline {
            t = t.underline();
        }
        out = out.child(t);
        at = r.end;
    }
    if at < plain.len() {
        out = out.child(SharedString::from(plain[at..].to_string()));
    }
    out
}

/// A right click in the console: Copy (while text is selected), Copy all, Clear.
fn console_menu(w: Ws, at: Point<Points>) {
    let sel = w.term.selected.get_untracked();
    let mut items = Vec::new();
    if !sel.is_empty() {
        items.push(MenuItem::new("Copy").on_select(move || {
            let _ = set_clipboard(sel.clone());
        }));
    }
    items.push(MenuItem::new("Copy all").on_select(move || {
        let _ = set_clipboard(console_text(w));
    }));
    items.push(MenuItem::new("Clear").on_select(move || builtin(w, "clear", "")));
    let _ = popup_menu_at(items, at);
}

/// Runs a pinned command (one that takes `<args>` is typed in the prompt instead).
fn run_pinned(w: Ws, c: &TermCmd) {
    if c.args.starts_with('<') {
        w.term.q.set(format!("/{} ", c.name));
        focus(w);
    } else {
        run_line(w, format!("/{}", c.name));
    }
}

/// A right click on a pinned command: Run, Edit… (not a built-in), Unpin.
fn pin_menu(w: Ws, c: TermCmd, at: Point<Points>) {
    let (run_c, edit_c, name) = (c.clone(), c.clone(), c.name.clone());
    let items = vec![
        MenuItem::new("Run").on_select(move || run_pinned(w, &run_c)),
        MenuItem::new("Edit…").disabled(c.from == Source::Built).on_select(move || {
            crate::commands::show_dock(w);
            crate::commands::edit(w, &edit_c);
        }),
        MenuItem::new("Unpin").on_select(move || crate::commands::toggle_pin(w, &name)),
    ];
    let _ = popup_menu_at(items, at);
}

fn slash_list(w: Ws, v: Vec<TermCmd>) -> View {
    let sel = w.term.sel.get().min(v.len().saturating_sub(1));
    let mut list = view().p(px(4.0));
    // Built in, the Project's, each Set's, then My commands.
    let mut groups: Vec<(String, Source)> = vec![("Built in".into(), Source::Built)];
    for c in &v {
        if !groups.iter().any(|(_, f)| *f == c.from) {
            let title = match &c.from {
                Source::Built => continue,
                Source::Project(_) => "Project · .logviewer/commands.toml".to_string(),
                Source::User(_) => "My commands".to_string(),
                Source::Set(f) => format!("Set · {}", set_name(f)),
            };
            groups.push((title, c.from.clone()));
        }
    }
    groups.sort_by_key(|(_, f)| match f {
        Source::Built => 0,
        Source::Project(_) => 1,
        Source::Set(_) => 2,
        Source::User(_) => 3,
    });
    for (title, from) in groups {
        let items: Vec<&TermCmd> = v.iter().filter(|c| c.from == from).collect();
        if items.is_empty() {
            continue;
        }
        list = list.child(ui(title).pt(px(6.0)).pb(px(3.0)).px(px(8.0)).text_size(px(11.0)).text_color(rgb(pal::FAINT.get())));
        for c in items {
            let i = v.iter().position(|x| x == c).unwrap_or(0);
            let on = i == sel;
            let name = c.name.clone();
            let pin_name = c.name.clone();
            let pin_on = crate::commands::pinned(w, &c.name);
            list = list.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .bg(rgb(if on { pal::SELECTED.get() } else { pal::BG.get() }))
                    .hover(|s| s.bg(rgb(pal::HOVER.get())))
                    .test_id(&format!("term-cmd-{}", c.name))
                    .on_press(move || {
                        w.term.q.set(format!("/{name}"));
                        w.term.sel.set(0);
                        submit(w);
                        focus(w);
                    })
                    .child(mono(format!("/{}", c.name)).text_color(rgb(pal::ACCENT_TEXT.get())).font_weight(FontWeight(600)))
                    .child(mono(c.args.clone()).text_size(px(11.5)).text_color(rgb(pal::FAINT.get())))
                    .child(ui(c.about.clone()).flex_1().min_w(px(0.0)).truncate().text_color(rgb(pal::MUTED.get())))
                    .child(
                        view()
                            .w(px(20.0))
                            .h(px(20.0))
                            .rounded(px(4.0))
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(pal::HOVER.get())))
                            .label(if pin_on { "Unpin from above the prompt" } else { "Pin above the prompt" })
                            .tooltip(crate::start::tip(if pin_on { "Unpin from above the prompt" } else { "Pin above the prompt" }))
                            .test_id(&format!("term-pin-{}", c.name))
                            .on_press(move || crate::commands::toggle_pin(w, &pin_name))
                            .child(icon(ic::PIN, 12.0).text_color(rgb(if pin_on { pal::ACCENT_TEXT.get() } else { pal::GHOST.get() }))),
                    )
                    .child(mono(if c.key.is_empty() { String::new() } else { key_label(&c.key) }).text_size(px(11.5)).text_color(rgb(pal::MUTED.get()))),
            );
        }
    }
    if v.is_empty() {
        list = list.child(ui("No command matches · /help lists them").p(px(8.0)).text_color(rgb(pal::FAINT.get())));
    }
    let hint = |s: &'static str| ui(s).text_size(px(11.0)).text_color(rgb(pal::FAINT.get()));
    // A popup over the console, from just above the field.
    view()
        .absolute()
        .left(px(8.0))
        .bottom(px(38.0))
        .w(px(560.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("term-slash")
        .child(scroll().max_h(px(300.0)).child(list))
        .child(
        view()
            .flex_row()
            .gap(px(12.0))
            .px(px(8.0))
            .pt(px(6.0))
            .pb(px(3.0))
            .mt(px(4.0))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE_SOFT.get()))
            .child(hint("↑↓ choose"))
            .child(hint("Tab complete"))
            .child(hint("Enter run"))
            .child(spacer())
            .child(ui(format!("Pin to keep a command above the prompt · runs on {}", server(w).map_or("no Device".to_string(), |d| d.name))).text_size(px(11.0)).text_color(rgb(pal::FAINT.get())))
            .child(ui("Manage commands…").text_size(px(11.0)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().test_id("term-manage").on_press(move || crate::commands::show_dock(w))),
        )
}

/// The pinned commands, above the prompt: a click runs one (one that takes
/// `<args>` is typed in the prompt instead); a right click opens Run, Edit…, Unpin.
fn pins_row(w: Ws) -> View {
    let pins = crate::commands::pins(w);
    let dn = server(w).map_or("this Device".to_string(), |d| d.name);
    let mut row = view().flex_row().flex_wrap().items_center().gap(px(6.0)).pt(px(6.0)).pl(px(14.0)).pr(px(10.0)).label("Pinned commands").test_id("term-pins");
    for c in &pins {
        let key = if c.key.is_empty() { String::new() } else { format!("  {}", key_label(&c.key)) };
        let tip_text = if c.args.starts_with('<') { format!("Fill /{} in the prompt: it needs {}{key} · right-click for more", c.name, c.args) } else { format!("Run /{} on {dn}{key} · right-click for more", c.name) };
        let (run_c, menu_c) = (c.clone(), c.clone());
        let mut chip = view()
            .h(px(22.0))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .px(px(8.0))
            .rounded(px(11.0))
            .border_1()
            .border_color(rgb(pal::LINE.get()))
            .bg(rgb(pal::DOCK.get()))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER.get())))
            .tooltip(crate::start::tip(tip_text))
            .test_id(&format!("term-pinned-{}", c.name))
            .on_press(move || run_pinned(w, &run_c))
            .on_context_menu(move |e: &ContextMenuEvent| pin_menu(w, menu_c.clone(), e.page_position))
            .child(mono(format!("/{}", c.name)).text_size(px(11.5)).font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT_TEXT.get())));
        if !c.args.is_empty() {
            chip = chip.child(mono(c.args.clone()).text_size(px(11.5)).text_color(rgb(pal::FAINT.get())));
        }
        if !c.key.is_empty() {
            chip = chip.child(mono(key_label(&c.key)).text_size(px(10.5)).text_color(rgb(pal::MUTED.get())));
        }
        row = row.child(chip);
    }
    if pins.len() < 3 {
        row = row.child(ui("Type / and pin a command").text_size(px(11.0)).text_color(rgb(pal::FAINT.get())));
    }
    row.child(spacer()).child(
        view()
            .w(px(22.0))
            .h(px(22.0))
            .rounded(px(5.0))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER.get())))
            .label("Commands dock")
            .tooltip(crate::start::tip("Commands dock"))
            .test_id("term-cmds-dock")
            .on_press(move || crate::commands::show_dock(w))
            .child(icon(ic::COMMANDS, 12.0).text_color(rgb(pal::MUTED.get()))),
    )
}

/// The Terminal's lines and its field. It sits where `panels` puts it (a tab
/// of the Bottom View by default); as a tab it has no head of its own.
pub fn body(w: Ws) -> View {
    let t = w.term;
    let body = scroll()
        .flex_1()
        .min_h(px(0.0))
        .bg(rgb(pal::CONSOLE.get()))
        .element_ref(&t.scroller)
        .selectable(true)
        .on_text_selection_change(move |e: &TextSelectionEvent| t.selected.set(e.text.to_string()))
        .on_context_menu(move |e: &ContextMenuEvent| console_menu(w, e.page_position))
        .label("Terminal — right-click: Copy all, Clear")
        .test_id("term-console")
        .child(dynamic(move || {
            let mut v = view().px(px(14.0)).pt(px(8.0)).pb(px(4.0)).test_id("term-lines");
            for (i, l) in t.lines.get().iter().enumerate() {
                v = v.child(line_with_save(w, i, l));
            }
            v
        }));
    let field = view()
        .flex_none()
        .relative()
        .border_t(px(1.0))
        .border_color(rgb(pal::CELL_LINE.get()))
        .bg(rgb(pal::BG.get()))
        .child(dynamic(move || pins_row(w)))
        .child(
            view()
                .h(px(34.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pl(px(14.0))
                .pr(px(10.0))
                // The Device `!` runs on, then the prompt: "prod-2 ›" (faint and "(offline)" while lost).
                .child(
                    mono(move || SharedString::from(prompt_text(w).0))
                        .flex_none()
                        .font_weight(FontWeight(700))
                        .text_color(move || rgb(if prompt_text(w).1 { pal::FAINT.get() } else if t.q.with(|q| q.starts_with('!')) { pal::OK_TEXT.get() } else { pal::ACCENT_TEXT.get() }))
                        .test_id("term-prompt"),
                )
                .child(
                    input()
                        .flex_1()
                        .font_family(MONO)
                        .text_size(px(12.5))
                        .placeholder("Type / for a command, or ! to run a shell command")
                        .label("Terminal")
                        .value(t.q)
                        .on_change(move |s: &str| {
                            t.q.set(s.to_string());
                            t.sel.set(0);
                        })
                        .submit_behavior(nsh_core::SubmitBehavior::Submit)
                        .on_submit(move |_: &str| submit(w))
                        .on_focus(move || t.focused.set(true))
                        .on_blur(move || t.focused.set(false))
                        .element_ref(&t.field)
                        .test_id("term-input"),
                )
                .child(
                    ui(move || {
                        let q = t.q.get();
                        SharedString::from(if t.busy.get() {
                            "running…".to_string()
                        } else if q.starts_with('!') {
                            format!("shell on {} · Enter", server(w).map_or("no Device".to_string(), |d| d.name))
                        } else if q.starts_with('/') {
                            "Tab to complete".to_string()
                        } else {
                            "/ commands  ·  ! shell  ·  ↑ history".to_string()
                        })
                    })
                    .text_size(px(11.0))
                    .text_color(rgb(pal::FAINT.get())),
                ),
        )
        .child(dynamic(move || match listed(w) {
            Some(v) => slash_list(w, v),
            None => view(),
        }));
    // ↑↓ and Tab, only while the field has the focus (a key has one
    // binding at a time: Search's ↑↓ come back on blur); Enter is the field's submit.
    let keys = when(move || t.focused.get(), move || {
        let keys = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("down", keys, move |_| arrow(w, true));
        on_key_with("up", keys, move |_| arrow(w, false));
        on_key_with("tab", keys, move |_| complete(w));
        view()
    });
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG.get())).test_id("terminal").child(keys).child(body).child(field)
}

// ----- Settings › Terminal commands -----------------------------------------------

/// The Settings page: Terminal Commands have their own dock (run, pin, share
/// them there; ✎ edits one in a tab); their shortcuts are in Keymap. Files
/// that could not be read are said here too.
pub fn settings_page(w: Ws) -> View {
    let l = w.term.loaded.get();
    let mut out = view().child(
        view()
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .p(px(16.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(rgb(pal::CELL_LINE.get()))
            .bg(rgb(pal::DOCK.get()))
            .test_id("set-term-card")
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(ui("Terminal Commands have their own dock").text_size(px(13.0)).font_weight(FontWeight(500)))
                    .child(ui("Run, pin and share them from the Commands dock; ✎ on a command edits it in a tab. Their shortcuts are in Keymap.").whitespace_normal().mt(px(3.0)).text_size(px(11.5)).text_color(rgb(pal::FAINT.get()))),
            )
            .child(
                view()
                    .h(px(28.0))
                    .px(px(12.0))
                    .rounded(px(5.0))
                    .bg(rgb(pal::ACCENT.get()))
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .test_id("set-term-open-dock")
                    .on_press(move || crate::commands::show_dock(w))
                    .child(ui("Open the Commands dock").font_weight(FontWeight(500)).text_color(rgb(pal::BG.get()))),
            ),
    );
    if let Some(p) = l.project.clone() {
        out = out.child(ui("Open .logviewer/commands.toml").mt(px(10.0)).text_size(px(12.0)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().test_id("set-term-open").on_press(move || open_file(w, p.clone())));
    }
    for e in &l.errors {
        out = out.child(ui(e.clone()).whitespace_normal().mt(px(6.0)).text_size(px(11.5)).text_color(rgb(pal::ERROR.get())));
    }
    out
}

/// Opens a file in the app the system gives it; says so when it could not.
fn open_file(w: Ws, p: PathBuf) {
    w.root.run(|| {
        spawn(async move {
            if let Err(e) = nsh_core::element::open_path(p.clone()).await {
                w.say(format!("Could not open {}: {e}", p.display()));
            }
        })
    });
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
    fn fills_args_and_matches_letters_in_order() {
        assert_eq!(fill("curl -d order={1} {2}", "", "8816 eu"), "curl -d order=8816 eu");
        assert_eq!(fill("say {args}", "", "a b"), "say a b");
        assert_eq!(fill("systemctl restart {service} {n}", "<service> [n]", "api 5"), "systemctl restart api 5");
        assert!(in_order("chk", "checkout"));
        assert!(!in_order("kc", "checkout"));
    }

    #[test]
    fn a_long_device_name_is_cut_in_the_middle() {
        assert_eq!(prompt_name("prod-2"), "prod-2");
        assert_eq!(prompt_name("a".repeat(24).as_str()), "a".repeat(24));
        let cut = prompt_name("payments-eu-west-1-primary-replica-07");
        assert_eq!(cut.chars().count(), 24);
        assert_eq!(cut, "payments-eu…y-replica-07");
        assert!(needs_terminal("terminal.toggle") && needs_terminal("terminal./smoke") && needs_terminal("bottom_view.terminal_split"));
        assert!(!needs_terminal("bottom_view.inspector_split") && !needs_terminal("inspector.toggle"));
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
