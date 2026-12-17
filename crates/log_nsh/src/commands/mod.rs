//! Terminal Commands managed by hand: the Commands dock (the third panel of
//! the left dock), the Commands tab that edits one command and shows what it
//! printed when run from here ([`run`]), and what the Terminal shows of them
//! (pins above the prompt, Save as command).
//!
//! A Command Set is one `commands.toml` (`model::CmdSet`): the Project's
//! own (`.logviewer/commands.toml`), "My commands" (the user's file, in every
//! Project), and named Sets in `command-sets/` of the config folder, each used
//! in the Projects it lists and run on the Devices it lists. Every change is
//! written to its file at once ([`store`]) and taken back with ⌘Z (the files
//! as they were, [`restore`]). The Terminal reads the files again.

pub mod android;
pub mod dock;
pub mod engine;
pub mod model;
pub mod run;
pub mod store;
pub mod tab;

use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::Ctx;
use crate::palette_ui::Command;
use crate::state::{Page, Undo, Ws};
use crate::terminal;
use model::{CmdSet, SetKind, Source, TermCmd};
use nsh_core::prelude::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
pub use run::{Run, run_in_tab};
use serde_json::{Value, json};
use store::CmdText;

/// The banner over the dock's list: what was just added, with Undo and OK.
#[derive(Clone, PartialEq, Debug)]
pub struct Banner {
    pub text: String,
    pub warn: String,
    pub undo: Vec<(PathBuf, Option<String>)>,
    pub undo_note: String,
    /// The Commands tab Undo closes (a new command's).
    pub close: Option<String>,
}

/// What a Commands tab shows: the form that edits the command, or what it
/// printed when it ran from here.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CmdView {
    #[default]
    Edit,
    Result,
}

/// What a Commands tab is editing: the command's file and saved name, and the
/// fields as typed (a name not yet usable stays in the field, not the file).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Draft {
    pub file: Option<PathBuf>,
    pub name: String,
    pub name_q: String,
    pub about: String,
    pub script: String,
    pub args: String,
    pub key: String,
    /// The Connection Types it runs on (none ticked: every type).
    pub types: Vec<crate::device::Kind>,
    /// "Ask before running" is ticked.
    pub ask: bool,
    /// The Set menu shows.
    pub set_open: bool,
    /// Why the typed name is not saved.
    pub bad: String,
    pub view: CmdView,
    /// The Device it runs on from this tab, once chosen (for this run of the app).
    pub dev: Option<String>,
    /// "Run on" lists the Devices to choose from; `true`: the one chosen runs it.
    pub picking: Option<bool>,
    /// The values it takes are asked: what is typed so far.
    pub asking: Option<String>,
    /// "Run /name on <device>?" is asked: the values it runs with when the answer is Run.
    pub confirm: Option<String>,
    /// The values typed last: Run again uses them.
    pub last_args: String,
    /// The Devices this tab connected to run it: let go when it closes.
    pub opened: Vec<String>,
}

/// The Commands dock's state, one field of `Ws`.
#[derive(Clone, Copy)]
pub struct Cmds {
    pub q: Signal<String>,
    pub banner: Signal<Option<Banner>>,
    /// The Set whose menu shows (by file).
    pub set_menu: Signal<Option<PathBuf>>,
    /// + Add Set: open, the new Set's name, the Devices ticked, the command that goes in it.
    pub add_open: Signal<bool>,
    pub add_name: Signal<String>,
    pub add_devs: Signal<Vec<String>>,
    pub add_for: Signal<Option<String>>,
    /// The commands pinned above the Terminal's prompt, by name.
    pub pins: Signal<Vec<String>>,
    /// The Commands tabs, by the name in their page.
    pub drafts: Signal<BTreeMap<String, Draft>>,
    /// The Terminal line being saved as a command: its place and the name typed.
    pub saving: Signal<Option<(usize, String)>>,
    /// What each Commands tab printed when it last ran, by the name in its page.
    pub runs: Signal<BTreeMap<String, Run>>,
}

impl Cmds {
    pub fn new() -> Self {
        Cmds {
            q: signal(String::new()),
            banner: signal(None),
            set_menu: signal(None),
            add_open: signal(false),
            add_name: signal(String::new()),
            add_devs: signal(Vec::new()),
            add_for: signal(None),
            pins: signal(load_pins()),
            drafts: signal(BTreeMap::new()),
            saving: signal(None),
            runs: signal(BTreeMap::new()),
        }
    }
}

impl Default for Cmds {
    fn default() -> Self {
        Self::new()
    }
}

// ----- pins ------------------------------------------------------------------

fn pins_file() -> PathBuf {
    crate::config_file::path("pinned-commands.txt")
}

fn load_pins() -> Vec<String> {
    std::fs::read_to_string(pins_file()).map(|t| t.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

pub fn pinned(w: Ws, name: &str) -> bool {
    w.cmds.pins.with(|p| p.iter().any(|x| x == name))
}

/// Pins `name` above the Terminal's prompt, or unpins it; kept for a restart.
pub fn toggle_pin(w: Ws, name: &str) {
    let on = pinned(w, name);
    w.cmds.pins.update(|p| {
        p.retain(|x| x != name);
        if !on {
            p.push(name.to_string());
        }
    });
    let text: String = w.cmds.pins.get_untracked().iter().map(|n| format!("{n}\n")).collect();
    crate::config_file::write_to(&pins_file(), &text);
}

/// The pinned commands usable here, in the order pinned.
pub fn pins(w: Ws) -> Vec<TermCmd> {
    let all = terminal::all(w);
    w.cmds.pins.get().iter().filter_map(|n| all.iter().find(|c| &c.name == n).cloned()).collect()
}

// ----- undo ------------------------------------------------------------------

/// The files `fs` as they are now (to put back).
fn snapshot(fs: &[&Path]) -> Vec<(PathBuf, Option<String>)> {
    fs.iter().map(|f| (f.to_path_buf(), std::fs::read_to_string(f).ok())).collect()
}

/// Puts files back as they were (⌘Z, or the banner's Undo).
pub fn restore(w: Ws, files: Vec<(PathBuf, Option<String>)>) {
    for (f, text) in files {
        match text {
            Some(t) => crate::config_file::write_to(&f, &t),
            None => {
                if let Err(e) = std::fs::remove_file(&f) {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        log::warn!("undo commands change failed: remove ({}): {}", f.display(), log_core::fail::describe(&e));
                    }
                }
            }
        }
    }
    terminal::reload_now(w);
}

/// Runs `change` on files `fs`; then says `done` with Undo (⌘Z), or why it failed.
fn change(w: Ws, fs: &[&Path], done: String, change: impl FnOnce() -> Result<(), String>) -> bool {
    match try_change(w, fs, done, change) {
        Ok(()) => true,
        Err(e) => {
            w.say(e);
            false
        }
    }
}

/// [`change`] that gives back why it failed instead of saying it.
fn try_change(w: Ws, fs: &[&Path], done: String, change: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let before = snapshot(fs);
    match change() {
        Ok(()) => {
            terminal::reload_now(w);
            w.did(format!("{done} · Undo {}", crate::palette_ui::key_label("mod+z")), Undo::Files(before));
            Ok(())
        }
        Err(e) => {
            // The first line only: the message may quote a part of the file.
            log::warn!("change commands failed: {}", e.lines().next().unwrap_or("").chars().take(200).collect::<String>());
            restore(w, before);
            Err(e)
        }
    }
}

// ----- what the dock and the tab show -------------------------------------------

pub fn sets(w: Ws) -> Vec<CmdSet> {
    w.term.loaded.with(|l| l.sets.clone())
}

/// The Set file a new command goes in: "My commands".
pub fn mine(w: Ws) -> PathBuf {
    w.term.loaded.with(|l| l.user.clone())
}

/// Why `c` (of `set`) cannot run here, or `None` when it can. The Log
/// Space shown has no say: a command runs on a Device chosen for it.
pub fn why_not(w: Ws, set: Option<&CmdSet>, c: &TermCmd) -> Option<String> {
    if let Some(by) = w.term.loaded.with(|l| l.hidden_by(c)) {
        return Some(format!("Hidden here by the {by}'s /{}", c.name));
    }
    if let Some(s) = set {
        if !s.here {
            return Some(format!("{} is not in {}", s.label(), terminal::project_name(w)));
        }
    }
    None
}

// ----- the Commands tab -----------------------------------------------------------

/// Opens the Commands tab of `c` (a built-in opens to read).
pub fn edit(w: Ws, c: &TermCmd) {
    let d = Draft {
        file: c.from.file().map(Path::to_path_buf),
        name: c.name.clone(),
        name_q: c.name.clone(),
        about: c.about.clone(),
        script: c.run.join("\n"),
        args: c.args.clone(),
        key: c.key.clone(),
        types: c.types.clone(),
        ask: c.ask,
        ..Draft::default()
    };
    w.cmds.drafts.update(|m| {
        m.entry(c.name.clone()).or_insert(d);
    });
    w.show_page(Page::Command(c.name.clone()));
}

/// A name not taken by a built-in or another command of this Project.
fn free_name(w: Ws, base: &str) -> String {
    let taken: Vec<String> = terminal::all(w).into_iter().map(|c| c.name).chain(sets(w).into_iter().flat_map(|s| s.cmds.into_iter().map(|c| c.name))).collect();
    if !taken.iter().any(|t| t == base) {
        return base.to_string();
    }
    (2..).map(|i| format!("{base}-{i}")).find(|n| !taken.contains(n)).expect("a free name")
}

/// + New command: `/my-command` in My commands, opened in its tab; the banner says so.
pub fn new_command(w: Ws) {
    let f = mine(w);
    let name = free_name(w, "my-command");
    let before = snapshot(&[&f]);
    let c = CmdText { name: name.clone(), about: String::new(), run: vec![String::new()], ..CmdText::default() };
    match store::put(&f, None, &c) {
        Ok(()) => {
            terminal::reload_now(w);
            w.cmds.banner.set(Some(Banner { text: format!("Added /{name} to My commands, in every Project. Name it and type its script in its tab."), warn: String::new(), undo: before, undo_note: format!("Removed /{name}"), close: Some(name.clone()) }));
            let made = TermCmd { name, args: String::new(), about: String::new(), run: Vec::new(), key: String::new(), types: Vec::new(), ask: false, from: Source::User(f) };
            edit(w, &made);
        }
        Err(e) => w.say(e),
    }
}

/// Delete: the command leaves its file (⌘Z puts it back); its tab closes.
pub fn delete(w: Ws, c: &TermCmd) {
    let Some(f) = c.from.file().map(Path::to_path_buf) else { return };
    let name = c.name.clone();
    if change(w, &[&f], format!("Deleted /{name}"), || store::remove(&f, &name).map(|_| ())) {
        w.close_page(&Page::Command(name.clone()));
        w.cmds.drafts.update(|m| {
            m.remove(&name);
        });
        w.cmds.runs.update(|m| {
            m.remove(&name);
        });
    }
}

/// Moves `c` into the Set file `to`.
pub fn move_into(w: Ws, c: &TermCmd, to: &Path) {
    let Some(from) = c.from.file().map(Path::to_path_buf) else { return };
    if from == to {
        return;
    }
    let label = sets(w).into_iter().find(|s| s.file == to).map(|s| s.label()).unwrap_or_default();
    let text = CmdText { name: c.name.clone(), args: c.args.clone(), about: c.about.clone(), run: c.run.clone(), key: c.key.clone(), types: c.types.clone(), ask: c.ask };
    let name = c.name.clone();
    let to2 = to.to_path_buf();
    if change(w, &[&from, to], format!("/{name} moved to {label}"), || {
        store::put(&to2, None, &text)?;
        store::remove(&from, &name).map(|_| ())
    }) {
        w.cmds.drafts.update(|m| {
            if let Some(d) = m.get_mut(&name) {
                d.file = Some(to.to_path_buf());
                d.set_open = false;
            }
        });
    }
}

/// "Make a copy" of a command that cannot change (a built-in): into My commands.
pub fn copy(w: Ws, c: &TermCmd) {
    let f = mine(w);
    let name = free_name(w, &format!("{}-copy", c.name));
    let text = CmdText { name: name.clone(), args: c.args.clone(), about: c.about.clone(), run: c.run.clone(), key: String::new(), types: c.types.clone(), ask: c.ask };
    let f2 = f.clone();
    if change(w, &[&f], format!("Made /{name} in My commands: change it there"), || store::put(&f2, None, &text)) {
        edit(w, &TermCmd { name, args: c.args.clone(), about: c.about.clone(), run: c.run.clone(), key: String::new(), types: c.types.clone(), ask: c.ask, from: Source::User(f) });
    }
}

// ----- Sets --------------------------------------------------------------------

/// A Set's name that can be a file name.
pub fn set_name_ok(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' || c == '.') && !n.starts_with('.')
}

pub fn set_taken(w: Ws, name: &str) -> bool {
    let n = name.trim();
    n.eq_ignore_ascii_case("mine") || sets(w).iter().any(|s| s.kind == SetKind::Named && s.name.eq_ignore_ascii_case(n))
}

/// Create Set: a new named Set in this Project, run on the Devices ticked; a
/// command that asked for it (`+ New Set…` in its tab) moves into it.
pub fn create_set(w: Ws) {
    let c = w.cmds;
    let name = c.add_name.get_untracked().trim().to_string();
    if !set_name_ok(&name) || set_taken(w, &name) {
        return;
    }
    let devs = c.add_devs.get_untracked();
    // The same run as "Commands: Add Set…" with the name and Devices given.
    match add_set(&Ctx::shown(w).with_args(json!({ "name": name, "devices": devs }))) {
        Ok(_) => {
            c.add_open.set(false);
            c.add_name.set(String::new());
            c.add_devs.set(Vec::new());
            if let Some(cmd) = c.add_for.get_untracked() {
                c.add_for.set(None);
                if let Some(tc) = find(w, &cmd) {
                    move_into(w, &tc, &model::sets_dir().join(format!("{name}.toml")));
                }
            }
        }
        Err(e) => w.say(e),
    }
}

/// What Add Set… takes instead of its panel.
const ADD_SET_ARGS: &[Arg] = &[
    Arg::required("name", ArgKind::Text, "The new Set's name (letters, digits, spaces, - _ .): its file in the config folder's command-sets."),
    Arg::optional("devices", ArgKind::Texts, "The Devices its commands run on, by name (none: every Device)."),
];

/// Add Set…: a new named Set `name`, used in this Project and run on
/// `devices`. Without, the Commands dock shows its Add Set panel; its
/// Create Set calls this again with what was typed and ticked.
fn add_set(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    let Some(name) = cx.text("name").map(|n| n.trim().to_string()) else {
        show_dock(w);
        w.cmds.add_open.set(true);
        return Ok(Value::Null);
    };
    if !set_name_ok(&name) {
        return Err(format!("\"{name}\" cannot be a Set's name: letters, digits, spaces, - _ and ., not first"));
    }
    if set_taken(w, &name) {
        return Err(format!("You have a Set named {name} already"));
    }
    let devs: Vec<String> = cx.arg("devices").and_then(Value::as_array).map(|a| a.iter().filter_map(|d| d.as_str().map(str::to_string)).collect()).unwrap_or_default();
    if let Some(d) = devs.iter().find(|d| w.dev.get(d).is_none()) {
        return Err(format!("there is no Device \"{d}\""));
    }
    let Some(root) = w.term.loaded.with(|l| l.root.clone()) else {
        return Err(format!("No Project here yet: open a log file from {} first", crate::os_words::this_computer_lower_here()));
    };
    let f = model::sets_dir().join(format!("{name}.toml"));
    let f2 = f.clone();
    try_change(w, &[&f], format!("Made the Set {name} in {}", terminal::project_name(w)), || store::create(&f2, &[root], &devs))?;
    Ok(json!({ "set": name, "devices": devs }))
}

/// A command of this Project by name, wherever it is (a hidden one too).
pub fn find(w: Ws, name: &str) -> Option<TermCmd> {
    terminal::all(w).into_iter().find(|c| c.name == name).or_else(|| sets(w).into_iter().flat_map(|s| s.cmds).find(|c| c.name == name))
}

/// Use here: the Set is used in this Project too.
pub fn use_here(w: Ws, set: &CmdSet) {
    let Some(root) = w.term.loaded.with(|l| l.root.clone()) else { return };
    let mut p = set.projects.clone();
    if !p.contains(&root) {
        p.push(root);
    }
    let f = set.file.clone();
    change(w, &[&set.file], format!("Added {} to {}", set.name, terminal::project_name(w)), || store::set_meta(&f, Some(&p), None));
}

/// Remove from this Project: the Set stays, used elsewhere.
pub fn remove_here(w: Ws, set: &CmdSet) {
    let Some(root) = w.term.loaded.with(|l| l.root.clone()) else { return };
    let p: Vec<PathBuf> = set.projects.iter().filter(|x| **x != root).cloned().collect();
    let f = set.file.clone();
    w.cmds.set_menu.set(None);
    change(w, &[&set.file], format!("{} is no longer in {}: + Add Set brings it back", set.name, terminal::project_name(w)), || store::set_meta(&f, Some(&p), None));
}

/// Turns the Project `p` on or off for a named Set ("Used in").
pub fn flip_project(w: Ws, set: &CmdSet, p: &Path) {
    let mut v = set.projects.clone();
    match v.iter().position(|x| x == p) {
        Some(i) => {
            v.remove(i);
        }
        None => v.push(p.to_path_buf()),
    }
    let f = set.file.clone();
    change(w, &[&set.file], format!("{} is in {}", set.name, crate::kit::plural(v.len(), "Project")), || store::set_meta(&f, Some(&v), None));
}

/// Ticks or unticks a Device a Set runs on (none ticked: every Device).
pub fn flip_device(w: Ws, set: &CmdSet, d: &str) {
    let mut v = set.devices.clone();
    match v.iter().position(|x| x == d) {
        Some(i) => {
            v.remove(i);
        }
        None => v.push(d.to_string()),
    }
    let mut s2 = set.clone();
    s2.devices = v.clone();
    let f = set.file.clone();
    change(w, &[&set.file], format!("{} runs on {}", set.label(), s2.scope()), || store::set_meta(&f, None, Some(&v)));
}

/// Delete Set: its file goes, in every Project.
pub fn delete_set(w: Ws, set: &CmdSet) {
    let f = set.file.clone();
    w.cmds.set_menu.set(None);
    change(w, &[&set.file], format!("Deleted {} and its commands, in every Project", set.name), || std::fs::remove_file(&f).map_err(|e| e.to_string()));
}

/// Export file…: the Set's file, copied to Downloads.
pub fn export_set(w: Ws, set: &CmdSet) {
    let to = crate::picker::downloads_dir().join(format!("{}.toml", set.name));
    w.cmds.set_menu.set(None);
    match std::fs::read_to_string(&set.file).and_then(|t| std::fs::write(&to, t)) {
        Ok(()) => w.say(format!("Saved {}.toml to Downloads: a teammate drops it on their Commands dock", set.name)),
        Err(e) => {
            log::warn!("export commands failed: {} ({}): {}", set.name, to.display(), log_core::fail::describe(&e));
            w.say(format!("Could not save {}: {e}", to.display()));
        }
    }
}

/// Copy as text: the Set's file on the clipboard.
pub fn copy_set(w: Ws, set: &CmdSet) {
    w.cmds.set_menu.set(None);
    let _ = set_clipboard_text(std::fs::read_to_string(&set.file).unwrap_or_default());
    w.say(format!("Copied {}", set.name));
}

/// Import: a `.toml` of commands becomes a named Set used in this Project
/// (a file dropped on the dock); why not, on the status bar.
pub fn import(w: Ws, path: &Path) {
    if let Err(e) = import_file(w, path) {
        w.say(e);
    }
}

/// [`import`], giving the Set's name, or why not.
fn import_file(w: Ws, path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let cmds = match model::parse(&text, Source::Set(path.to_path_buf())) {
        Ok((c, _)) => c,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let Some(root) = w.term.loaded.with(|l| l.root.clone()) else {
        return Err(format!("No Project here yet: open a log file from {} first", crate::os_words::this_computer_lower_here()));
    };
    let base = model::set_name(path);
    let name = if set_taken(w, &base) { (2..).map(|i| format!("{base}-{i}")).find(|n| !set_taken(w, n)).expect("free") } else { base };
    let f = model::sets_dir().join(format!("{name}.toml"));
    let before = snapshot(&[&f]);
    let written = std::fs::create_dir_all(model::sets_dir()).and_then(|_| log_core::fs_util::write_atomic(&f, text.as_bytes())).map_err(|e| e.to_string()).and_then(|_| store::set_meta(&f, Some(&[root]), None));
    if let Err(e) = written {
        restore(w, before);
        return Err(e);
    }
    terminal::reload_now(w);
    let n = cmds.len();
    let warn: Vec<String> = w.term.loaded.with(|l| cmds.iter().filter_map(|c| l.cmds.iter().find(|x| x.name == c.name).filter(|x| x.from.file() != Some(&f)).map(|x| format!("/{} is hidden by the {}'s", c.name, l.set_of(&x.from).map(|s| s.label()).unwrap_or_default()))).collect());
    w.cmds.banner.set(Some(Banner {
        text: format!("Added {name}: {}, used in {}.", crate::kit::plural(n, "command"), terminal::project_name(w)),
        warn: warn.join(" · "),
        undo: before,
        undo_note: format!("Removed {name}"),
        close: None,
    }));
    Ok(name)
}

/// What Import Set from a File… takes instead of the open dialog.
const IMPORT_ARGS: &[Arg] = &[Arg::required("paths", ArgKind::Paths, "`.toml` files of commands on this computer (as Export file… writes them); each becomes a named Set used in this Project.")];

/// Import Set from a File…: each of `paths` becomes a named Set used in
/// this Project. Without, the system's dialog for `.toml` files; it calls
/// this again with the files picked.
fn import_sets(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    let Some(paths) = cx.arg("paths").and_then(Value::as_array).map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_string)).collect::<Vec<_>>()) else {
        import_dialog(w);
        return Ok(Value::Null);
    };
    let (mut made, mut errors) = (Vec::new(), Vec::new());
    for p in paths {
        match import_file(w, &crate::picker::expand(p.trim())) {
            Ok(name) => made.push(name),
            Err(e) => {
                // The user's run says it, as a drop on the dock does.
                if cx.actor.is_none() {
                    w.say(e.clone());
                }
                errors.push(e);
            }
        }
    }
    if made.is_empty() {
        return Err(errors.join("; "));
    }
    Ok(json!({ "imported": made, "errors": errors }))
}

/// Import…: the system's dialog for `.toml` files.
pub fn import_dialog(w: Ws) {
    w.root.run(|| {
        spawn(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::files().multiple(true).title("Import commands").button_label("Import");
            if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                let _ = import_sets(&Ctx::shown(w).with_args(json!({ "paths": paths })));
            }
        })
    });
}

/// Shows the Commands dock.
pub fn show_dock(w: Ws) {
    w.left.set(Some(crate::state::LeftPanel::Commands));
}

// ----- Save this line as a command ---------------------------------------------

/// The name a typed `!` line is saved as: its first word.
pub fn name_for(line: &str) -> String {
    let first = line.trim_start_matches('!').split_whitespace().next().unwrap_or("cmd");
    let base: String = first.rsplit('/').next().unwrap_or(first).chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').collect();
    if base.is_empty() { "cmd".to_string() } else { base }
}

/// Save: the `!` line becomes a command of My commands.
pub fn save_line(w: Ws, line: &str, name: &str) {
    let name = name.trim().trim_start_matches('/').to_string();
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        return w.say("A command's name is letters, digits, - and _".into());
    }
    if find(w, &name).is_some() || model::builtins().iter().any(|b| b.name == name) {
        return w.say(format!("/{name} is already a command: choose another name"));
    }
    let f = mine(w);
    let text = CmdText { name: name.clone(), about: "Saved from the Terminal".into(), run: vec![line.trim_start_matches('!').trim().to_string()], ..CmdText::default() };
    let f2 = f.clone();
    if change(w, &[&f], format!("Saved /{name}: type it here, or double-click it in the Commands dock"), || store::put(&f2, None, &text)) {
        w.cmds.saving.set(None);
    }
}

// ----- ⌘K ---------------------------------------------------------------------

/// The Command Palette's commands for the Commands dock. The dock and the
/// Sets are the window's and the app's, not a View's: whatever the View.
pub fn install(w: Ws) {
    w.palette.add(Command::shared("commands.new", "Commands", "New Command", new_command));
    w.palette.add(Command { asks: true, args: ADD_SET_ARGS, ..Command::view("commands.add_set", "Commands", "Add Set…", add_set) });
    w.palette.add(Command { asks: true, args: IMPORT_ARGS, ..Command::view("commands.import", "Commands", "Import Set from a File…", import_sets) });
    w.palette.add(Command::shared("commands.manage", "Commands", "Manage Commands", show_dock));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_saved_as_its_first_word() {
        assert_eq!(name_for("!tail -n 50 /srv/api/logs/worker.log"), "tail");
        assert_eq!(name_for("!/usr/bin/journalctl -u api"), "journalctl");
        assert_eq!(name_for("!"), "cmd");
    }

    #[test]
    fn set_names_are_file_names() {
        assert!(set_name_ok("prod-ops"));
        assert!(!set_name_ok(""));
        assert!(!set_name_ok("../x"));
        assert!(!set_name_ok("a/b"));
    }
}
