//! The Terminal of a log tab (⌃`): a console in the manner of an agent CLI,
//! not a shell attached to the machine. It sits above the Focus Pane.
//!
//! A line starting with `/` runs a Terminal Command; typing `/` lists them,
//! kept by the letters typed in order (`/chk` finds `/checkout`), ↑↓ pick one,
//! Tab completes it, Enter runs it. Built in:
//! - `/launch <screen>` opens a screen of the app on the test device, with
//!   the project's `launch` command (below);
//! - `/bookmark [note]` keeps the lines the last command caused as a Bookmark;
//! - `/server [name]` picks the Device `!` runs on (alone, lists them);
//! - `/clear` empties the console, `/help` lists every command and key.
//!
//! A line starting with `!` runs a shell command on the chosen Device (the
//! Devices dock's, through `device::Remote::exec`); what it prints streams
//! into the console. After each command the console says how many new lines
//! it caused in the Log Space shown ("ran on prod-2 · 10:07:10 · 12 new
//! lines in api-prod"); those lines are in the view and the Focus Pane like
//! any other. ↑ / ↓ in an empty list go through the lines typed before.
//!
//! How many lines a command caused comes from [`Growth`]: a Static Log Space
//! never grows (always 0). A Live Log Space gives its own with [`set_growth`].
//!
//! # `commands.toml`
//!
//! The project's commands are in `.logviewer/commands.toml`, in the folder of
//! the shown Log Space's first file or the nearest folder above it that has
//! one; the user's own are in `commands.toml` of the app's config folder.
//! Both are read again when they change. The format:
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
use crate::space::Space;
use crate::state::{SharedSpace, Ws};
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// How long after a command ends its lines are counted (a Live space's
/// lines come a little after what caused them).
const SETTLE: Duration = Duration::from_millis(600);
/// How often the `commands.toml` files are looked at again.
const RELOAD: Duration = Duration::from_secs(2);
/// The most nested `/command` steps followed.
const DEPTH: usize = 4;

// ----- how many lines a command caused --------------------------------------

/// What a Log Space tells the Terminal about the lines a command caused.
pub trait Growth {
    /// A mark taken before the command runs.
    fn mark(&self) -> usize;
    /// Rows of the space's view added since `mark` (sorted).
    fn since(&self, mark: usize) -> Vec<usize>;
}

/// A Static Log Space never grows.
impl Growth for Space {
    fn mark(&self) -> usize {
        self.len()
    }
    fn since(&self, _mark: usize) -> Vec<usize> {
        Vec::new()
    }
}

/// Gives the [`Growth`] of a shown space, or `None` for the Static one.
pub type GrowthOf = fn(&SharedSpace) -> Option<Box<dyn Growth>>;

static GROWTH_OF: Mutex<Option<GrowthOf>> = Mutex::new(None);

/// The hook for Live Log Spaces: how a space counts the lines added.
#[allow(dead_code)] // Filled in by the Live Log Space.
pub fn set_growth(f: GrowthOf) {
    *GROWTH_OF.lock().unwrap() = Some(f);
}

fn growth(sp: &SharedSpace) -> Box<dyn Growth> {
    let hook = *GROWTH_OF.lock().unwrap();
    hook.and_then(|f| f(sp)).unwrap_or_else(|| Box::new(StaticOf(sp.space.clone())))
}

struct StaticOf(std::sync::Arc<Space>);
impl Growth for StaticOf {
    fn mark(&self) -> usize {
        self.0.mark()
    }
    fn since(&self, mark: usize) -> Vec<usize> {
        self.0.since(mark)
    }
}

// ----- the commands ------------------------------------------------------------

/// Where a Terminal Command comes from.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    Built,
    Project(PathBuf),
    User(PathBuf),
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
const BUILT: [(&str, &str, &str, &str, &str); 5] = [
    ("launch", "<screen>", "Open a screen of the app on the test device", "/launch home", "ctrl+shift+l"),
    ("bookmark", "[note]", "Bookmark the lines the last command caused", "/bookmark payment timeout", ""),
    ("server", "<name>", "Choose which Device ! runs on", "/server prod-2", ""),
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
    pub user: PathBuf,
    pub cmds: Vec<TermCmd>,
    /// The project's (else the user's) `launch`.
    pub launch: Option<String>,
    /// Why a file could not be read.
    pub errors: Vec<String>,
    /// When each file was last changed (to read again only on a change).
    stamp: Vec<Option<SystemTime>>,
}

/// Parses one `commands.toml`.
pub fn parse(text: &str, from: Source) -> Result<(Vec<TermCmd>, Option<String>), String> {
    let def: FileDef = toml::from_str(text).map_err(|e| e.message().to_string())?;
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
    Ok((out, def.launch))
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

fn user_file() -> PathBuf {
    config_dir().join("commands.toml")
}

fn stamp(f: &Path) -> Option<SystemTime> {
    std::fs::metadata(f).and_then(|m| m.modified()).ok()
}

/// Reads the project's and the user's files (blocking, small files).
pub fn load(project: Option<PathBuf>) -> Loaded {
    let user = user_file();
    let mut out = Loaded { project: project.clone(), user: user.clone(), stamp: vec![project.as_deref().and_then(stamp), stamp(&user)], ..Loaded::default() };
    let mut user_launch = None;
    for (f, from) in [(project.clone(), project.clone().map(Source::Project)), (Some(user.clone()), Some(Source::User(user.clone())))] {
        let (Some(f), Some(from)) = (f, from) else { continue };
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        match parse(&text, from.clone()) {
            Ok((cmds, launch)) => {
                for c in cmds {
                    // A name already taken (built in, or the project's) stays the first one's.
                    if BUILT.iter().any(|b| b.0 == c.name) || out.cmds.iter().any(|x| x.name == c.name) {
                        out.errors.push(format!("{}: /{} is already a command", f.display(), c.name));
                        continue;
                    }
                    out.cmds.push(c);
                }
                if matches!(from, Source::User(_)) {
                    user_launch = launch;
                } else {
                    out.launch = launch;
                }
            }
            Err(e) => out.errors.push(format!("{}: {e}", f.display())),
        }
    }
    out.launch = out.launch.or(user_launch);
    out
}

// ----- the state ---------------------------------------------------------------

/// A line of the console.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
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

/// The lines the last command caused: rows of the space with key `space`.
#[derive(Clone, PartialEq, Debug)]
pub struct Caused {
    pub space: u64,
    pub rows: Vec<usize>,
    pub what: String,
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
    /// The Device `!` runs on, as picked with `/server`.
    pub server: Signal<Option<String>>,
    pub loaded: Signal<Loaded>,
    pub caused: Signal<Option<Caused>>,
    /// Lines typed before (oldest first), and where ↑ is among them.
    pub history: Signal<Vec<String>>,
    pub hist_at: Signal<Option<usize>>,
    /// A command is running: what is typed waits.
    pub busy: Signal<bool>,
    pub focused: Signal<bool>,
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
            server: signal(None),
            loaded: signal(Loaded::default()),
            caused: signal(None),
            history: signal(Vec::new()),
            hist_at: signal(None),
            busy: signal(false),
            focused: signal(false),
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

/// The project's `commands.toml` for the shown Log Space.
fn project_of(w: Ws) -> Option<PathBuf> {
    let dir = w.file.with(|f| f.as_ref().and_then(|f| f.space.files.first().and_then(|sf| sf.path.parent().map(Path::to_path_buf))))?;
    project_file(&dir)
}

/// Reads the files again when they changed (or the shown space's project did);
/// the shortcuts are bound again.
pub fn reload(w: Ws) {
    let project = project_of(w);
    let user = user_file();
    let fresh = w.term.loaded.with(|l| l.project == project && l.user == user && l.stamp == vec![project.as_deref().and_then(stamp), stamp(&user)]);
    if fresh && w.term.loaded.with(|l| !l.stamp.is_empty()) {
        return;
    }
    w.term.loaded.set(load(project));
    register(w);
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
/// args runs at once; one that takes args opens the Terminal with its name typed.
fn run_bound(w: Ws) {
    let Some(name) = palette_ui::running().strip_prefix(PREFIX) else { return };
    let Some(c) = all(w).into_iter().find(|c| c.name == name) else { return };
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
    w.palette.add(Command {
        id: "terminal.toggle",
        group: "Terminal",
        title: "Show / Hide",
        key: "ctrl+`",
        keymap: None,
        log_only: true,
        on: Some(|w| w.term.open.get()),
        run: |w| if w.term.open.get() { w.term.open.set(false) } else { show(w); focus(w) },
    });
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

fn focus(w: Ws) {
    let f = w.term.field;
    set_timeout(Duration::from_millis(30), move || f.focus());
}

fn head(w: Ws) {
    let on = server(w).map_or("no Device yet".to_string(), |d| format!("! runs on {}", d.name));
    let text = format!("{} · {on} · / for commands", w.space_name());
    w.term.lines.set(vec![Line { kind: Kind::Head, text }]);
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
    w.term.lines.update(|v| v.push(Line { kind, text }));
    let s = w.term.scroller;
    set_timeout(Duration::from_millis(20), move || s.scroll_to_end(false));
}

/// A step of a command: a built-in, or a shell command on the Device.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    Built(String, String),
    Shell(String),
    Note(String),
}

/// The words after a command's name put into a step.
fn fill(step: &str, args: &str) -> String {
    let words: Vec<&str> = args.split_whitespace().collect();
    let mut s = step.replace("{args}", args);
    for i in 1..=9 {
        s = s.replace(&format!("{{{i}}}"), words.get(i - 1).copied().unwrap_or(""));
    }
    s
}

/// What `/name args` (or `!cmd`) runs, step by step; `Err` says why not.
fn steps_of(w: Ws, line: &str, depth: usize) -> Result<Vec<Step>, String> {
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
        return Ok(vec![Step::Shell(tpl.replace("{screen}", args)), Step::Note(format!("▸ Opened {args} on the test device"))]);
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
    let mut out = Vec::new();
    for step in &c.run {
        let s = fill(step, args);
        if s.starts_with('/') {
            out.extend(steps_of(w, &s, depth + 1)?);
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
    let sp = w.file.get();
    let g = sp.as_ref().map(growth);
    let mark = g.as_ref().map(|g| g.mark());
    let t = w.term;
    t.busy.set(true);
    w.root.run(|| {
        spawn(async move {
            let mut on: Option<String> = None;
            let mut ok = true;
            for step in steps {
                match step {
                    Step::Note(n) => say(w, Kind::Note, n),
                    Step::Built(name, args) => builtin(w, &name, &args),
                    Step::Shell(cmd) => {
                        let Some(d) = server(w) else {
                            say(w, Kind::Err, "No Device to run on: add one in Devices, then /server <name>");
                            ok = false;
                            break;
                        };
                        on = Some(d.name.clone());
                        if !shell(w, d, cmd).await {
                            ok = false;
                            break;
                        }
                    }
                }
            }
            if ok || on.is_some() {
                set_timeout(SETTLE, move || {
                    let rows = match (&g, mark) {
                        (Some(g), Some(m)) => g.since(m),
                        _ => Vec::new(),
                    };
                    caused(w, sp.as_ref(), rows, on, line);
                    t.busy.set(false);
                });
            } else {
                t.busy.set(false);
            }
        })
    });
}

/// Says how many lines the command caused, and keeps them for `/bookmark`.
fn caused(w: Ws, sp: Option<&SharedSpace>, rows: Vec<usize>, on: Option<String>, what: String) {
    let n = rows.len();
    let at = chrono::Local::now().format("%H:%M:%S");
    let mut text = match on {
        Some(d) => format!("ran on {d} · {at}"),
        None => format!("ran · {at}"),
    };
    let space = w.space_name();
    text.push_str(&format!(" · {n} new line{} in {space}", if n == 1 { "" } else { "s" }));
    if n > 0 {
        text.push_str(" · /bookmark keeps them");
    }
    say(w, Kind::Caused, text);
    w.term.caused.set(sp.map(|sp| Caused { space: sp.key(), rows, what }));
}

/// Runs `cmd` on `d`, its output streamed into the console. `true` when it ended well.
async fn shell(w: Ws, d: Device, cmd: String) -> bool {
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
    let flush = |part: &mut String, kind: Kind, all: bool| {
        while let Some(i) = part.find('\n') {
            let l: String = part.drain(..=i).collect();
            say(w, kind, l.trim_end_matches(['\n', '\r']).to_string());
        }
        if all && !part.is_empty() {
            say(w, kind, std::mem::take(part));
        }
    };
    while let Some(ev) = rx.recv().await {
        match ev {
            Ev::Out(ExecOut::Stdout(b)) => {
                part[0].push_str(&String::from_utf8_lossy(&b));
                flush(&mut part[0], Kind::Out, false);
            }
            Ev::Out(ExecOut::Stderr(b)) => {
                part[1].push_str(&String::from_utf8_lossy(&b));
                flush(&mut part[1], Kind::Err, false);
            }
            Ev::End(end) => {
                flush(&mut part[0], Kind::Out, true);
                flush(&mut part[1], Kind::Err, true);
                return match end {
                    Ok(Some(0)) => true,
                    Ok(Some(code)) => {
                        say(w, Kind::Err, format!("exit {code}"));
                        false
                    }
                    Ok(None) => {
                        say(w, Kind::Err, "ended without an exit status");
                        false
                    }
                    Err(e) => {
                        say(w, Kind::Err, e);
                        false
                    }
                };
            }
        }
    }
    false
}

/// The Device `!` runs on: the one picked with `/server`, else the first
/// connected, else the first that can connect.
pub fn server(w: Ws) -> Option<Device> {
    if let Some(n) = w.term.server.get() {
        return w.dev.get(&n);
    }
    let list = w.dev.list.get();
    list.iter().find(|d| w.dev.rt_of(&d.name).conn == crate::devices::Conn::On).or_else(|| list.iter().find(|d| d.supported())).cloned()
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
            say(w, Kind::Out, "!<command> — run a shell command on the chosen Device");
        }
        "server" => {
            if args.is_empty() {
                let now = server(w).map(|d| d.name);
                let names: Vec<String> = w.dev.list.with(|l| l.iter().map(|d| d.name.clone()).collect());
                if names.is_empty() {
                    say(w, Kind::Note, "No Devices yet: add one in the Devices dock");
                }
                for n in names {
                    let mark = if now.as_ref() == Some(&n) { "▸ " } else { "  " };
                    say(w, Kind::Out, format!("{mark}{n}"));
                }
            } else if w.dev.get(args).is_some() {
                t.server.set(Some(args.to_string()));
                say(w, Kind::Note, format!("! runs on {args} now"));
            } else {
                say(w, Kind::Err, format!("No Device {args} · /server lists them"));
            }
        }
        "bookmark" => bookmark(w, args),
        _ => {}
    }
}

/// `/bookmark`: the lines the last command caused become one Bookmark.
fn bookmark(w: Ws, note: &str) {
    let Some(c) = w.term.caused.get().filter(|c| !c.rows.is_empty()) else {
        return say(w, Kind::Note, "The last command caused no new lines: nothing to bookmark");
    };
    if w.file.with(|f| f.as_ref().map(|f| f.key())) != Some(c.space) {
        return say(w, Kind::Note, "Those lines are in another Log Space: show it to bookmark them");
    }
    let n = c.rows.len();
    let note = if note.is_empty() { c.what.clone() } else { note.to_string() };
    w.change_kept("Bookmarked", |k| {
        let id = k.next_id;
        k.next_id += 1;
        k.bookmarks.push(crate::marks::Bookmark { id, space: c.space, rows: c.rows.clone(), note });
        k.last = Some(id);
    });
    say(w, Kind::Note, format!("▸ Bookmarked {n} line{}", if n == 1 { "" } else { "s" }));
}

// ----- the panel -----------------------------------------------------------------

const PROMPT: u32 = 0x1D5BD6;
const SHELL: u32 = 0x1F7A4D;

fn line_view(l: &Line) -> View {
    let (pre, color, weight) = match l.kind {
        Kind::Head => ("", pal::FAINT, 400),
        Kind::You => ("› ", if l.text.starts_with('!') { SHELL } else { PROMPT }, 600),
        Kind::Out => ("  ", pal::FG2, 400),
        Kind::Err => ("  ", pal::ERROR, 400),
        Kind::Note => ("  ", pal::FG, 400),
        Kind::Caused => ("  ", pal::FAINT, 400),
    };
    let mut row = view().flex_row().mt(px(if l.kind == Kind::You { 8.0 } else { 0.0 }));
    if !pre.is_empty() {
        row = row.child(mono(pre).text_color(rgb(pal::FAINT)).font_weight(FontWeight(600)));
    }
    row.child(mono(l.text.clone()).whitespace_normal().flex_1().min_w(px(0.0)).text_color(rgb(color)).font_weight(FontWeight(weight)))
}

fn slash_list(w: Ws, v: Vec<TermCmd>) -> View {
    let sel = w.term.sel.get().min(v.len().saturating_sub(1));
    let mut list = view().p(px(4.0));
    let groups: [(&str, fn(&Source) -> bool); 3] = [
        ("Commands", |f| *f == Source::Built),
        ("This Project · .logviewer/commands.toml", |f| matches!(f, Source::Project(_))),
        ("Yours · commands.toml", |f| matches!(f, Source::User(_))),
    ];
    for (title, of) in groups {
        let items: Vec<&TermCmd> = v.iter().filter(|c| of(&c.from)).collect();
        if items.is_empty() {
            continue;
        }
        list = list.child(ui(title).pt(px(6.0)).pb(px(3.0)).px(px(8.0)).text_size(px(11.0)).text_color(rgb(pal::FAINT)));
        for c in items {
            let i = v.iter().position(|x| x == c).unwrap_or(0);
            let on = i == sel;
            let name = c.name.clone();
            list = list.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .bg(rgb(if on { pal::SELECTED } else { pal::BG }))
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .test_id(&format!("term-cmd-{}", c.name))
                    .on_press(move || {
                        w.term.q.set(format!("/{name}"));
                        w.term.sel.set(0);
                        submit(w);
                        focus(w);
                    })
                    .child(mono(format!("/{}", c.name)).text_color(rgb(PROMPT)).font_weight(FontWeight(600)))
                    .child(mono(c.args.clone()).text_size(px(11.5)).text_color(rgb(pal::FAINT)))
                    .child(ui(c.about.clone()).flex_1().min_w(px(0.0)).truncate().text_color(rgb(pal::MUTED)))
                    .child(mono(if c.key.is_empty() { String::new() } else { key_label(&c.key) }).text_size(px(11.5)).text_color(rgb(pal::MUTED))),
            );
        }
    }
    if v.is_empty() {
        list = list.child(ui("No command matches · /help lists them").p(px(8.0)).text_color(rgb(pal::FAINT)));
    }
    let hint = |s: &'static str| ui(s).text_size(px(11.0)).text_color(rgb(pal::FAINT));
    // A popup over the console, from just above the field.
    view()
        .absolute()
        .left(px(8.0))
        .bottom(px(38.0))
        .w(px(560.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(pal::LINE))
        .bg(rgb(pal::BG))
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
            .border_color(rgb(pal::LINE_SOFT))
            .child(hint("↑↓ choose"))
            .child(hint("Tab complete"))
            .child(hint("Enter run"))
            .child(spacer())
            .child(hint("Add your own in .logviewer/commands.toml")),
        )
}

/// The Terminal panel of a log tab, while it is open.
pub fn panel(w: Ws) -> impl IntoElement {
    let t = w.term;
    when(move || t.open.get(), move || {
        let head = view()
            .h(px(32.0))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .pl(px(4.0))
            .pr(px(6.0))
            .bg(rgb(pal::CHROME))
            .border_b(px(1.0))
            .border_color(rgb(pal::LINE))
            // Moving the Terminal (drag, beside the Focus Pane, floating) is not built yet: the grip does nothing.
            .child(view().w(px(16.0)).h(px(24.0)).items_center().justify_center().label("Move the Terminal (not yet)").test_id("term-grip").child(icon(ic::GRIP, 13.0).text_color(rgb(pal::GHOST))))
            .child(icon(TERM_ICON, 13.0).text_color(rgb(pal::MUTED)))
            .child(ui("Terminal").text_color(rgb(pal::FG)).font_weight(FontWeight(500)))
            .child(mono(move || SharedString::from(server(w).map_or("no Device".to_string(), |d| format!("! on {}", d.name)))).text_size(px(11.5)).text_color(rgb(pal::FAINT)).test_id("term-server"))
            .child(spacer())
            .child(ui(move || SharedString::from(format!("Lines it causes in {} show in the view above", w.space_name()))).text_size(px(11.5)).text_color(rgb(pal::MUTED)).mr(px(8.0)))
            .child(icon_btn(ic::DOCK, "Move the Terminal (not yet)", "term-layout", || false, || {}))
            .child(icon_btn(ic::CLOSE, "Close Terminal  ⌃`", "term-close", || false, move || t.open.set(false)));
        let body = scroll().flex_1().min_h(px(0.0)).bg(rgb(0xFCFCFD)).element_ref(&t.scroller).child(dynamic(move || {
            let mut v = view().px(px(14.0)).pt(px(8.0)).pb(px(4.0)).test_id("term-lines");
            for l in t.lines.get().iter() {
                v = v.child(line_view(l));
            }
            v
        }));
        let field = view()
            .flex_none()
            .relative()
            .border_t(px(1.0))
            .border_color(rgb(pal::CELL_LINE))
            .bg(rgb(pal::BG))
            .child(
                view()
                    .h(px(34.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .pl(px(14.0))
                    .pr(px(10.0))
                    .child(mono("›").font_weight(FontWeight(700)).text_color(move || rgb(if t.q.with(|q| q.starts_with('!')) { SHELL } else { PROMPT })))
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
                        .text_color(rgb(pal::FAINT)),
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
        view().flex_none().h(px(240.0)).border_t(px(1.0)).border_color(rgb(pal::LINE)).bg(rgb(pal::BG)).test_id("terminal").child(keys).child(head).child(body).child(field)
    })
}

const TERM_ICON: &str = "M3 4.5l3 3.5-3 3.5 M8 11.5h5";

// ----- Settings › Terminal commands -----------------------------------------------

/// The Settings page: the built-ins, the project's and the user's commands,
/// from the same list the Terminal runs.
pub fn settings_page(w: Ws) -> View {
    let l = w.term.loaded.get();
    let row = |c: &TermCmd| {
        let runs = match &c.from {
            Source::Built => c.run.first().cloned().unwrap_or_default(),
            _ => c.run.join("  ·  "),
        };
        let key = if c.key.is_empty() { "none".to_string() } else { key_label(&c.key) };
        view()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .py(px(9.0))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE_SOFT))
            .test_id(&format!("set-term-{}", c.name))
            .child(mono(format!("/{}", c.name)).w(px(140.0)).text_size(px(12.5)).text_color(rgb(0x1D4FB0)))
            .child(view().flex_1().min_w(px(0.0)).child(ui(c.about.clone()).text_size(px(12.0)).text_color(rgb(pal::FG2))).child(mono(runs).text_size(px(11.0)).text_color(rgb(pal::FAINT)).truncate()))
            .child(mono(key).w(px(90.0)).text_color(rgb(if c.key.is_empty() { pal::GHOST } else { pal::FG2 })))
    };
    let mut out = view().child(cap("Built in").pt(px(18.0)).pb(px(6.0)));
    for c in builtins() {
        out = out.child(row(&c));
    }
    let project: Vec<&TermCmd> = l.cmds.iter().filter(|c| matches!(c.from, Source::Project(_))).collect();
    let mut head = view().flex_row().items_center().pt(px(18.0)).pb(px(6.0)).child(cap("This Project · .logviewer/commands.toml")).child(spacer());
    if let Some(p) = l.project.clone() {
        head = head.child(ui("Open .logviewer/commands.toml").text_size(px(12.0)).text_color(rgb(pal::ACCENT)).cursor_pointer().test_id("set-term-open").on_press(move || open_file(&p)));
    }
    out = out.child(head);
    match &l.project {
        None => out = out.child(ui("No .logviewer/commands.toml in the folder of the shown Log Space's files or above.").whitespace_normal().text_size(px(11.5)).text_color(rgb(pal::FAINT))),
        Some(p) if project.is_empty() => out = out.child(ui(format!("{} declares no command.", p.display())).whitespace_normal().text_size(px(11.5)).text_color(rgb(pal::FAINT))),
        Some(_) => {
            for c in project {
                out = out.child(row(c));
            }
        }
    }
    let user: Vec<&TermCmd> = l.cmds.iter().filter(|c| matches!(c.from, Source::User(_))).collect();
    if !user.is_empty() {
        out = out.child(cap(format!("Yours · {}", l.user.display())).pt(px(18.0)).pb(px(6.0)));
        for c in user {
            out = out.child(row(c));
        }
    }
    for e in &l.errors {
        out = out.child(ui(e.clone()).whitespace_normal().mt(px(6.0)).text_size(px(11.5)).text_color(rgb(pal::ERROR)));
    }
    out.child(
        ui("Built-in commands cannot be removed. Project commands come from .logviewer/commands.toml in the Project and change when that file changes. Shortcuts are changed on the Keymap page. !cmd runs a shell command on the chosen Device.")
            .whitespace_normal()
            .mt(px(10.0))
            .text_size(px(11.5))
            .text_color(rgb(pal::FAINT)),
    )
}

/// Opens a file in the app the system gives it.
fn open_file(p: &Path) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(opener).arg(p).spawn();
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
        assert_eq!(fill("curl -d order={1} {2}", "8816 eu"), "curl -d order=8816 eu");
        assert_eq!(fill("say {args}", "a b"), "say a b");
        assert!(in_order("chk", "checkout"));
        assert!(!in_order("kc", "checkout"));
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
