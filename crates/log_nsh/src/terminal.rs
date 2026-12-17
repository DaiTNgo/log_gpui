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
//! A line starting with `!` runs a shell command on a Device the Live Log
//! Space shown follows (which one: below, and [`device_name`]), in the
//! Terminal's own shell on that Device ([`crate::term_shell`]): one shell per
//! Log Space and Device, so `cd`, `export`, `source` and aliases stay from
//! one command to the next, and the prompt says its folder ("prod-2 ~/app ›").
//! What it prints streams into the console. Tab on a `!` line completes its
//! last word from the Device (a command's name where one goes, else a
//! file's): one name is put whole, several put what they share and open a
//! list (↑↓, Tab or Enter takes one, Esc closes it). The shell runs on a
//! terminal of its own: while a `!` line runs, Enter sends what is typed to
//! it as its input (not kept in ↑↓, not said here: the Device's terminal
//! echoes it, unless it is a password), and Stop is a ⌃C.
//!
//! The field holds several lines: Enter runs what it holds, Shift+Enter
//! breaks the line (taken from Search's binding of it while the field has
//! the focus). A `!` block of several lines runs as one in the shell; a `/`
//! line takes one line. ↑↓ go through the lines typed before only while the
//! field holds one line (or a list shows); in several they move the caret. After each command the console says how many new lines
//! it caused in the Log Space shown ("ran on prod-2 · 10:07:10 · 12 new
//! lines in api-prod"); those lines are in the view and the Focus Pane like
//! any other. ↑ / ↓ in an empty list go through the lines typed before.
//!
//! The Terminal is there only on a Live Log Space that follows a Device
//! with a Shell (SSH or ADB; [`has_terminal`]): `!` runs on that Device and
//! nowhere else (never on this computer, whose files do not count), and the
//! prompt says its name ("prod-2 ›"). A space of several Devices runs on the
//! Device of the selected row; with no row selected, or one of a file of this
//! computer, the Terminal asks "Run on which Device?" and keeps the answer
//! until a row of another Device is selected (the prompt shows "›" until
//! then). A space of files of this computer only has no Terminal. How many lines a command caused is
//! counted by the Live Log Space (`live::mark`, `live::lines_since`); a
//! press on "12 new lines in api-prod" shows the first of them still held.
//! Right-click a pinned command for Run, Edit… and Unpin; right-click the
//! console for Copy, Copy all and Clear. The lines typed (↑ ↓) are kept for
//! this run of the app only, never in a file: a shell command can hold a
//! password or a token.
//!
//! A command that asks before running ("Ask before running", `ask = true`)
//! puts "Run /restart on prod-2?" in place of the prompt, with why it asks
//! and what runs: Run runs it, Cancel runs nothing. Its Run takes the
//! keyboard focus, and Enter (or Esc) answers it only while it has it. A
//! command that does not run on the Device (another Connection Type, or a
//! Command Set for other Devices: `engine::not_on`) stays in the `/` list,
//! the pins and `/help`, greyed and last, with why in its tooltip; run, it
//! says why and nothing runs. The values shown are those left to type on
//! this Device (`engine::spec_on`).
//!
//! While a command runs, the prompt row has Stop (and ⌃C from the field):
//! its step is ended on the Device and the prompt takes a line again.
//!
//! The commands it runs are the Commands': their files are read by
//! [`crate::commands::model`], their steps run by [`crate::commands::engine`].

use crate::commands::engine::{Sink, Step, arg_names, needs_value, not_on, run_steps, spec_on, steps_on};
use crate::commands::model::{Loaded, Source, TermCmd, builtins, load, project_file, set_files, set_name, stamp, user_file};
use crate::device::Device;
use crate::term_shell;
use crate::kit::*;
use crate::palette_ui::{Command, key_label};
use crate::state::{SharedSpace, Ws};
use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// How long after a command ends its lines are counted (a Live space's
/// lines come a little after what caused them).
const SETTLE: Duration = Duration::from_millis(600);
/// How often the `commands.toml` files are looked at again.
const RELOAD: Duration = Duration::from_secs(2);

// ----- where the Terminal is -----------------------------------------------------

/// What the Terminal says where it cannot run anything.
pub const NO_DEVICE: &str = "This Log Space has no Device to run commands on";

/// The name of the Device `!` runs on, in the Log Space shown: a Live Log
/// Space follows files on several Devices (and on this Mac), so it is
///
/// - with one Device that has a Shell: that one, without asking (files of
///   this Mac do not count);
/// - with several: the Device of the selected row; with no row selected, or
///   one of a file of this Mac, the one chosen when the Terminal asked
///   ([`which_row`]), until a row of another Device is selected;
/// - none (`None`) when a space has no Device with a Shell, or while it has
///   several and none is chosen yet (the Terminal asks when a command runs).
///
/// The Devices come from a memo: a Live batch sets `file` and the Live info,
/// but the Devices stay the same, so what reads them is not made again. The
/// selected row is read only when there are several.
pub fn device_name(w: Ws) -> Option<String> {
    match pick(w) {
        crate::live_sources::TermPick::Run(d) => Some(d),
        _ => None,
    }
}

/// What the Terminal does about the Device now (see [`device_name`]).
fn pick(w: Ws) -> crate::live_sources::TermPick {
    let shell = w.term.shell.get();
    let selected = if shell.len() > 1 { selected_device(w) } else { None };
    crate::live_sources::terminal_pick(&shell, selected.as_deref(), w.term.chosen.get().as_deref())
}

/// The Device of the file the selected row is from (None: no row is
/// selected, or the Log Space shown is not a Live one). A file of this Mac
/// gives its own name, which no Terminal Device is.
fn selected_device(w: Ws) -> Option<String> {
    let row = w.selected.get()?;
    let sp = w.file.get_untracked()?;
    crate::live::device_of_row(sp.id, row, sp.part)
}

/// The Devices the Terminal can run on in the Log Space shown, once each, in
/// order: those its files are on that have a Shell, from the shown space,
/// the Live info and the saved Devices. A space of files of this Mac only has none.
fn shell_devices(file: Signal<Option<SharedSpace>>, info: Signal<HashMap<u64, crate::live::Info>>, devices: Signal<Vec<Device>>) -> Vec<String> {
    let Some(id) = file.with(|f| f.as_ref().map(|f| f.id)) else { return Vec::new() };
    let names: Vec<String> = info.with(|m| m.get(&id).map(|i| i.files.iter().map(|f| f.device.clone()).collect()).unwrap_or_default());
    devices.with(|l| crate::live_sources::distinct(&names).into_iter().filter_map(|n| shell_device(&n, l)).collect())
}

/// `name` when the Terminal can run on it: a Device of a Connection Type
/// that runs commands (SSH, ADB; [`Kind::runs_commands`]), not this Mac.
/// Serial, Telnet and Browser run none, so a Live Log Space that follows one
/// has no Terminal. A name that is no saved Device (deleted since) keeps its Terminal.
///
/// [`Kind::runs_commands`]: crate::device::Kind::runs_commands
pub fn shell_device(name: &str, devices: &[Device]) -> Option<String> {
    if name == crate::os_words::LOCAL_DEVICE {
        return None;
    }
    devices.iter().find(|d| d.name == name).is_none_or(|d| d.kind.runs_commands()).then(|| name.to_string())
}

/// The Terminal is there (its tab, ⌃`, its commands in the Command Palette)
/// only on a Live Log Space that follows a Device with a Shell (SSH or ADB):
/// one that follows files of this Mac only has none ([`NO_DEVICE`] says so).
pub fn has_terminal(w: Ws) -> bool {
    w.term.shell.with(|v| !v.is_empty())
}

/// The Command Palette's commands that need the Terminal: its own
/// (`terminal.…`, each Terminal Command) and "Move Terminal to…".
pub fn needs_terminal(id: &str) -> bool {
    id.starts_with("terminal.") || id.starts_with("bottom_view.terminal_")
}

/// A Terminal Command: one of the `commands.toml` entries `register` puts in
/// the Command Palette's registry, at runtime, as `terminal./<name>`. Each
/// runs a shell command on the Device (in the Terminal, or in its Commands
/// tab), so MCP's `run_command` never runs one. The Terminal's own commands
/// (`terminal.toggle`, "Move Terminal to…") run nothing on the Device and
/// are not Terminal Commands.
pub fn is_terminal_command(id: &str) -> bool {
    id.starts_with(PREFIX)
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

/// "prod-2 ›", and whether the connection is lost (the prompt is faint then,
/// and the hint on the right says "prod-2 is offline"). The prompt's text never
/// changes with the connection, so the field and what is typed in it hold still.
fn prompt_text(w: Ws) -> (String, bool) {
    match device_name(w) {
        Some(n) => {
            let off = offline(w, &n);
            // Offline too: the text stays, so the field does not move.
            match shell_dir(w, &n) {
                Some((dir, home)) => (format!("{} {} ›", prompt_name(&n), prompt_dir(&dir, &home)), off),
                None => (format!("{} ›", prompt_name(&n)), off),
            }
        }
        None => ("›".to_string(), false),
    }
}

/// The folder and home of the Terminal's own shell on `device`, in the Log
/// Space shown (`term_shell`), once a `!` line ran there.
fn shell_dir(w: Ws, device: &str) -> Option<(String, String)> {
    let space = w.file.with(|f| f.as_ref().map(|f| f.id))?;
    w.term.cwd.with(|m| m.get(&(space, device.to_string())).cloned())
}

/// The full folder of the shell the prompt names, for its tooltip.
fn prompt_tip(w: Ws) -> Option<String> {
    let n = device_name(w)?;
    shell_dir(w, &n).map(|(dir, _)| dir)
}

/// A folder as the prompt says it: the home folder as `~`, cut in the
/// middle past 32 characters.
pub fn prompt_dir(dir: &str, home: &str) -> String {
    const MAX: usize = 32;
    let short = if !home.is_empty() && home != "/" && dir == home {
        "~".to_string()
    } else if !home.is_empty() && home != "/" && dir.starts_with(&format!("{home}/")) {
        format!("~{}", &dir[home.len()..])
    } else {
        dir.to_string()
    };
    let chars: Vec<char> = short.chars().collect();
    if chars.len() <= MAX {
        return short;
    }
    let head = (MAX - 1) / 2;
    let tail = MAX - 1 - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// The prompt row under the console: one of a kind (the field and its inset).
const PROMPT_H: f32 = 34.0;
/// The "Save as" field: one of a kind, room for a command's name.
const SAVE_NAME_W: f32 = 130.0;
/// The `/` list: its width, how far above the field's row it opens (the
/// prompt row and a gap), and its tallest before it scrolls. One of a kind.
const SLASH_LIST_W: f32 = 560.0;
const SLASH_LIST_BOTTOM: f32 = PROMPT_H + sp::XS;
const SLASH_LIST_MAX_H: f32 = 300.0;
/// A line of the field (its monospaced text), and the most lines it grows
/// to before it scrolls: the field holds several lines (Shift+Enter).
const FIELD_LINE_H: f32 = 17.0;
const FIELD_MAX_LINES: usize = 8;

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
    /// The command running is a `!` line in the Terminal's own shell: Enter
    /// sends what is typed to it as its input ([`term_shell::input`]).
    pub feeding: Signal<bool>,
    pub focused: Signal<bool>,
    /// The console's text selected now (empty: none).
    pub selected: Signal<String>,
    pub field: ElementRef,
    pub scroller: ElementRef,
    /// The Devices of the Log Space shown that have a Shell (see [`device_name`]).
    shell: Memo<Vec<String>>,
    /// The Device the user chose when the Terminal asked, kept until a row of
    /// another Device is selected or another Log Space shows.
    chosen: Signal<Option<String>>,
    /// A line waiting for "Run on which Device?" to be answered.
    pub which: Signal<Option<String>>,
    /// A line waiting for "Run /restart on prod-2?" to be answered.
    pub confirm: Signal<Option<String>>,
    /// The question's Run: it takes the keyboard focus while it is asked.
    ask_run: ElementRef,
    /// The question's Run has the keyboard focus: only then do Enter and
    /// Esc answer it.
    ask_focused: Signal<bool>,
    /// The field had the focus when the question came: it gets it back after.
    ask_back: Signal<bool>,
    /// Which runs are still wanted: Stop moves it on, and every run started
    /// before it is no longer live (its step ends on the Device).
    run_gen: Signal<u64>,
    /// The folder and home of each own shell (`term_shell`), by Log Space id
    /// and Device name, for the prompt: in memory only, never in a file.
    pub cwd: Signal<HashMap<(u64, String), (String, String)>>,
    /// The names a Tab on a `!` line offered (more than one), and where the
    /// word they complete starts in the line.
    pub comp: Signal<Option<(usize, Vec<String>)>>,
    /// Moved on by each Tab: an answer for an older one is dropped.
    comp_gen: Signal<u64>,
}

impl Term {
    /// Made once with the window's state, from its shown space and its Live info.
    pub fn new(file: Signal<Option<SharedSpace>>, info: Signal<HashMap<u64, crate::live::Info>>, devices: Signal<Vec<Device>>) -> Self {
        Term {
            shell: computed(move || shell_devices(file, info, devices)),
            chosen: signal(None),
            which: signal(None),
            open: signal(false),
            q: signal(String::new()),
            sel: signal(0),
            lines: signal(Vec::new()),
            loaded: signal(Loaded::default()),
            caused: signal(None),
            history: signal(Vec::new()),
            hist_at: signal(None),
            busy: signal(false),
            feeding: signal(false),
            focused: signal(false),
            selected: signal(String::new()),
            field: element_ref(),
            scroller: element_ref(),
            confirm: signal(None),
            ask_run: element_ref(),
            ask_focused: signal(false),
            ask_back: signal(false),
            run_gen: signal(0),
            cwd: signal(HashMap::new()),
            comp: signal(None),
            comp_gen: signal(0),
        }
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
    refresh(w, false);
}

/// Reads the files again now (after the app wrote one).
pub fn reload_now(w: Ws) {
    refresh(w, true);
}

/// Reads the files (`force`: even when none changed) and writes `loaded` only
/// when what was read differs, so a read that finds the same does not wake
/// every reader. The shortcuts are bound again only when a name or a key moved:
/// a keystroke in a Script changes neither.
fn refresh(w: Ws, force: bool) {
    let (root, project) = project_of(w);
    if !force {
        let user = user_file();
        let mut stamps = vec![project.as_deref().and_then(stamp), stamp(&user)];
        stamps.extend(set_files().iter().map(|f| stamp(f)));
        let fresh = w.term.loaded.with(|l| l.project == project && l.root == root && l.user == user && l.stamp == stamps);
        if fresh && w.term.loaded.with(|l| !l.stamp.is_empty()) {
            return;
        }
    }
    let now = load(root, project);
    fn keys(l: &Loaded) -> Vec<(&str, &str)> {
        l.cmds.iter().map(|c| (c.name.as_str(), c.key.as_str())).collect()
    }
    let (same, same_keys) = w.term.loaded.with_untracked(|old| (*old == now, !old.stamp.is_empty() && keys(old) == keys(&now)));
    if same {
        return;
    }
    w.term.loaded.set(now);
    if !same_keys {
        register(w);
    }
}

// ----- shortcuts, through the Command Palette's registry -------------------------

const PREFIX: &str = "terminal./";

/// Puts every Terminal Command into the palette's registry (with its shortcut),
/// and takes out those no longer in a file.
fn register(w: Ws) {
    let cmds = all(w);
    let ids: Vec<String> = cmds.iter().map(|c| format!("{PREFIX}{}", c.name)).collect();
    w.palette.commands.update(|v| v.retain(|c| !c.id.starts_with(PREFIX) || ids.iter().any(|id| *id == *c.id)));
    for (c, id) in cmds.into_iter().zip(ids) {
        let name = c.name.clone();
        // The Terminal of the tab shown (over MCP: task 6.4).
        w.palette.add(Command { key: c.key.into(), log_only: true, ..Command::window(id, "Terminal", format!("/{}", c.name), move |w| run_bound(w, &name)) });
    }
}

/// A Terminal Command's shortcut (or its row in the palette): one without
/// args runs at once; one that takes args (needed or optional, as the
/// Commands tab asks them) opens the Terminal with its name typed, as a pin
/// does ([`run_pinned`]). Where no Terminal is, it runs in its Commands tab,
/// as a double click in the Commands dock does.
fn run_bound(w: Ws, name: &str) {
    let Some(c) = all(w).into_iter().find(|c| c.name == name) else { return };
    if !has_terminal(w) {
        return crate::commands::run_in_tab(w, &c);
    }
    show(w);
    run_pinned(w, &c);
}

/// Binds ⌃` and the commands' shortcuts, and reads the `commands.toml` files
/// now, whenever the shown space changes, and every few seconds.
pub fn install(w: Ws) {
    // ⌃` (terminal.toggle) is registered by `bottom::install`, which also hides it.
    reload(w);
    // Only when another space (or another first file) shows: a Live Log
    // Space's new build, every tick, is the same space, so its files are not
    // looked at again on the UI thread then.
    let shown = std::cell::RefCell::new(None::<Option<(u64, Option<PathBuf>)>>);
    effect(move || {
        let now = w.file.with(|f| f.as_ref().map(|f| (f.id, f.space.files.first().map(|x| x.path.clone()))));
        if shown.borrow().as_ref() == Some(&now) {
            return;
        }
        *shown.borrow_mut() = Some(now);
        untracked(|| reload(w));
    });
    fn tick(w: Ws) {
        set_timeout(RELOAD, move || {
            reload(w);
            tick(w);
        });
    }
    tick(w);
    // The Device chosen when the Terminal asked: kept for the Log Space it
    // was chosen in, until a row of another Device is selected.
    let was = std::cell::Cell::new(None::<u64>);
    effect(move || {
        let id = w.file.with(|f| f.as_ref().map(|f| f.id));
        let shell = w.term.shell.get();
        let selected = if shell.len() > 1 { selected_device(w) } else { None };
        untracked(|| {
            let t = w.term;
            if was.replace(id) != id || shell.len() < 2 {
                t.chosen.set(None);
                t.which.set(None);
                return;
            }
            let kept = t.chosen.get();
            let after = crate::live_sources::remembered_after(&shell, selected.as_deref(), kept.as_deref());
            if after != kept {
                t.chosen.set(after);
            }
        });
    });
}

/// Shows the Terminal. No first line: the prompt says where `!` runs.
pub fn show(w: Ws) {
    w.term.open.set(true);
}

pub(crate) fn focus(w: Ws) {
    let f = w.term.field;
    set_timeout(Duration::from_millis(30), move || f.focus());
}

// ----- the / list ----------------------------------------------------------------

/// The commands the typed `/word` keeps: those it starts first, then those
/// with its letters in order; those that do not run on this Device last
/// (shown greyed, [`not_here`]). `None` while no `/` list shows.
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
    let dev = device_name(w).and_then(|_| untracked(|| server(w)));
    first.sort_by_cached_key(|c| not_here(w, c, dev.as_ref()).is_some());
    Some(first)
}

/// Why `c` does not run on `dev`, this Terminal's Device: its Command Set
/// runs on other Devices, or it on other Connection Types. One rule for both
/// (`engine::not_on`, what running it says): the `/` list, the pins and
/// `/help` show such a command greyed with this reason, not hidden, so no
/// command goes missing without a word (commands-review 14).
fn not_here(w: Ws, c: &TermCmd, dev: Option<&Device>) -> Option<String> {
    w.term.loaded.with_untracked(|l| not_on(l.set_of(&c.from), c, dev))
}

fn in_order(word: &str, name: &str) -> bool {
    let mut it = name.chars();
    word.chars().all(|ch| it.any(|n| n == ch))
}

/// How far above the bottom a list opens: over the field, as tall as its lines.
fn list_bottom(w: Ws) -> f32 {
    let lines = w.term.q.with_untracked(|q| q.split('\n').count()).clamp(1, FIELD_MAX_LINES);
    SLASH_LIST_BOTTOM + (lines - 1) as f32 * FIELD_LINE_H
}

/// ↑↓ are the Terminal's (a list, or the lines typed before) while a list
/// shows or the field holds one line; in several lines they move the caret.
fn arrows_ours(w: Ws) -> bool {
    shell_listed(w).is_some_and(|v| !v.is_empty()) || listed(w).is_some_and(|v| !v.is_empty()) || !w.term.q.with(|q| q.contains('\n'))
}

fn arrow(w: Ws, down: bool) {
    let t = w.term;
    if let Some(v) = shell_listed(w).filter(|v| !v.is_empty()) {
        let s = t.sel.get();
        t.sel.set(if down { (s + 1).min(v.len() - 1) } else { s.saturating_sub(1) });
        return;
    }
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

/// Tab: on a `!` line the Device completes its last word
/// ([`shell_complete`]); on a `/` line the picked command's name, then a
/// space for its args.
fn complete(w: Ws) {
    if w.term.q.with_untracked(|q| q.starts_with('!')) {
        return shell_complete(w);
    }
    if let Some(c) = listed(w).and_then(|v| v.get(w.term.sel.get()).cloned()) {
        w.term.q.set(format!("/{} ", c.name));
        w.term.sel.set(0);
    }
}

/// The names a Tab offered that the last word of the line, as typed now,
/// still starts; `None` when the list is closed or that word is another.
fn shell_listed(w: Ws) -> Option<Vec<String>> {
    let (at, names) = w.term.comp.get()?;
    let q = w.term.q.get();
    let (now, word, _) = term_shell::last_word(&q)?;
    if now != at {
        return None;
    }
    Some(names.into_iter().filter(|n| n.starts_with(&word)).collect())
}

/// Puts `name` as the last word of the line, the list closed.
fn take_name(w: Ws, name: &str) {
    let t = w.term;
    let q = t.q.get_untracked();
    if let Some((at, _, _)) = term_shell::last_word(&q) {
        t.q.set(term_shell::put_word(&q, at, name, true));
    }
    t.comp.set(None);
    t.sel.set(0);
}

/// Tab on a `!` line: the Device the line runs on says what its last word
/// completes to (a command's name where one goes, else a file's), in the
/// Terminal's own shell when it is free (`term_shell::complete`). One name
/// is put in the line; several put what they share and open a list. An
/// answer that comes late (after another Tab, a change of the line, or
/// [`term_shell::COMPLETE_WAIT`]) is dropped; offline, nothing is asked.
fn shell_complete(w: Ws) {
    let t = w.term;
    if let Some(v) = untracked(|| shell_listed(w)).filter(|v| !v.is_empty()) {
        return take_name(w, &v[t.sel.get_untracked().min(v.len() - 1)]);
    }
    let q = t.q.get_untracked();
    let Some((at, word, command)) = term_shell::last_word(&q) else { return };
    let Some(name) = untracked(|| device_name(w)) else { return };
    if untracked(|| offline(w, &name)) {
        return;
    }
    let Some(d) = untracked(|| server(w)) else { return };
    let Some(space) = w.file.with_untracked(|f| f.as_ref().map(|f| f.id)) else { return };
    t.comp_gen.update(|g| *g += 1);
    let asked_gen = t.comp_gen.get_untracked();
    w.root.run(|| {
        spawn(async move {
            let asked = std::time::Instant::now();
            let got = term_shell::complete(space, d, command, word.clone()).await;
            if t.comp_gen.get_untracked() != asked_gen || t.q.get_untracked() != q || asked.elapsed() > term_shell::COMPLETE_WAIT {
                return;
            }
            let Some((names, home)) = got else { return };
            let names: Vec<String> = names.iter().map(|n| term_shell::tilde(n, &word, home.as_deref())).collect();
            match names.as_slice() {
                [] => {}
                [one] => t.q.set(term_shell::put_word(&q, at, one, true)),
                _ => {
                    let shared = term_shell::common(&names);
                    if shared.chars().count() > word.chars().count() {
                        t.q.set(term_shell::put_word(&q, at, &shared, false));
                    }
                    t.sel.set(0);
                    t.comp.set(Some((at, names)));
                }
            }
        })
    });
}

/// A Tab's list of names, over the console from just above the field: a
/// press takes one.
fn comp_list(w: Ws, v: Vec<String>) -> View {
    let sel = w.term.sel.get().min(v.len().saturating_sub(1));
    let mut list = view().p(px(sp::XS));
    for (i, n) in v.iter().enumerate() {
        let name = n.clone();
        list = list.child(
            row_btn()
                .px(px(sp::MD))
                .py(px(sp::TINY))
                .rounded(px(radius::MD))
                .bg(rgb(if i == sel { pal::SELECTED.get() } else { pal::BG.get() }))
                .test_id(&format!("term-comp-{i}"))
                .on_press(move || {
                    take_name(w, &name);
                    focus(w);
                })
                .child(mono(n.clone()).text_color(rgb(if n.ends_with('/') { pal::ACCENT_TEXT.get() } else { pal::FG.get() }))),
        );
    }
    let hint = |s: &'static str| ui(s).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()));
    view()
        .absolute()
        .left(px(sp::MD))
        .bottom(px(list_bottom(w)))
        .w(px(SLASH_LIST_W))
        .rounded(px(radius::XL))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("term-comp")
        .child(scroll().max_h(px(SLASH_LIST_MAX_H)).child(list))
        .child(
            view()
                .flex_row()
                .gap(px(sp::XL))
                .px(px(sp::MD))
                .pt(px(sp::SM))
                .pb(px(sp::TINY))
                .mt(px(sp::XS))
                .border_t(px(1.0))
                .border_color(rgb(pal::LINE_SOFT.get()))
                .child(hint("↑↓ choose"))
                .child(hint("Tab or Enter take"))
                .child(hint("Esc close")),
        )
}

/// Enter: the picked command of the list (completed when it needs a value:
/// one with only optional values, typed whole, runs), else the line typed.
fn submit(w: Ws) {
    let t = w.term;
    // Enter takes the name picked in a Tab's list: nothing runs yet.
    if let Some(v) = untracked(|| shell_listed(w)).filter(|v| !v.is_empty()) {
        return take_name(w, &v[t.sel.get_untracked().min(v.len() - 1)]);
    }
    if let Some(c) = listed(w).and_then(|v| v.get(t.sel.get()).cloned()) {
        if needs(w, &c) {
            complete(w);
            return;
        }
        t.q.set(format!("/{}", c.name));
    }
    // A `!` line runs in the shell: what is typed is its input (as is, not
    // trimmed; an empty line too), never kept in ↑↓ nor said here: the
    // Device's terminal echoes it, unless it is a password.
    if t.busy.get() {
        if t.feeding.get() {
            let space = w.file.get_untracked().map(|f| f.id);
            if space.is_some_and(|sp| term_shell::input(sp, &t.q.get_untracked())) {
                t.q.set(String::new());
            }
        }
        return;
    }
    let line = t.q.get().trim().to_string();
    if line.is_empty() {
        return;
    }
    // A Terminal Command takes one line: the field keeps it, to be fixed.
    if line.starts_with('/') && line.contains('\n') {
        say(w, Kind::You, line);
        return say(w, Kind::Err, "A Terminal Command takes one line: put its values after its name, or run shell lines with !");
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

/// What `/name args` (or `!cmd`) runs in the Terminal, on its Device.
fn steps_of(w: Ws, line: &str, depth: usize) -> Result<Vec<Step>, String> {
    steps_on(w, line, server(w).as_ref(), depth)
}

/// Runs a line typed in the Terminal (or a command's shortcut, or a pin): a
/// command that asks before running (or runs one that does) asks first.
pub fn run_line(w: Ws, line: String) {
    // Several Devices and none chosen: it asks which first ([`which_row`]),
    // unless it only changes the Terminal (`/clear`, `/help`: no Device).
    if let crate::live_sources::TermPick::Ask(_) = untracked(|| pick(w)) {
        let own = line.strip_prefix('/').and_then(|r| r.split_whitespace().next()).is_some_and(|n| builtins().iter().any(|b| b.name == n));
        if !own {
            return ask_which(w, line);
        }
    }
    if let Some(name) = line.strip_prefix('/').and_then(|r| r.split_whitespace().next()) {
        // One that cannot run here (another Connection Type…) says why at once instead.
        if w.term.loaded.with_untracked(|l| l.asks(name)) && untracked(|| steps_of(w, &line, 0)).is_ok() {
            return ask(w, line);
        }
    }
    run_now(w, line);
}

/// "Run on which Device?" in place of the prompt: the Log Space follows
/// several Devices and no row of one is selected, so a line (a `!` command or
/// a Terminal Command) waits for the answer.
fn ask_which(w: Ws, line: String) {
    show(w);
    let t = w.term;
    t.ask_back.set(t.focused.get_untracked());
    t.focused.set(false);
    t.which.set(Some(line));
}

/// A Device was chosen on "Run on which Device?": the line runs on it (it
/// still asks before running when its command does), and the choice stays
/// until a row of another Device is selected.
fn chose_device(w: Ws, device: String) {
    let t = w.term;
    let Some(line) = t.which.get_untracked() else { return };
    t.chosen.set(Some(device));
    t.which.set(None);
    if t.ask_back.get_untracked() {
        focus(w);
    }
    run_line(w, line);
}

/// Esc (or Cancel) on "Run on which Device?": nothing runs.
fn cancelled_which(w: Ws) {
    let t = w.term;
    let Some(line) = t.which.get_untracked() else { return };
    t.which.set(None);
    if t.ask_back.get_untracked() {
        focus(w);
    }
    say(w, Kind::Note, format!("Did not run {}", command_label(&line)));
}

/// "Run /restart on prod-2?" in place of the prompt. Its Run takes the
/// keyboard focus: Enter and Esc answer it only while it has it, so a key
/// meant for the log, a field, a popup or Find never does. The focus goes
/// back to the field after when it was there.
fn ask(w: Ws, line: String) {
    show(w);
    let t = w.term;
    t.ask_back.set(t.focused.get_untracked());
    // The field goes while it is asked: its keys (↑↓ Tab) with it.
    t.focused.set(false);
    t.confirm.set(Some(line));
    // Its Run takes the focus once the row is up (`confirm_row`).
}

/// The question is answered: it goes, and the focus goes back to the field
/// when it was there when it was asked (else off the question: a key
/// pressed then goes where it would have gone without it).
fn answered(w: Ws) {
    let t = w.term;
    t.ask_run.blur();
    t.ask_focused.set(false);
    t.confirm.set(None);
    if t.ask_back.get_untracked() {
        focus(w);
    }
}

/// Enter (or Run) on "Run /restart on prod-2?": it runs.
fn confirmed(w: Ws) {
    let Some(line) = w.term.confirm.get_untracked() else { return };
    answered(w);
    run_now(w, line);
}

/// Esc (or Cancel) on "Run /restart on prod-2?": nothing runs.
fn cancelled(w: Ws) {
    let Some(line) = w.term.confirm.get_untracked() else { return };
    answered(w);
    say(w, Kind::Note, format!("Did not run {}", command_label(&line)));
}

/// Stop (or ⌃C) while a command runs: no run started before is live any
/// more, so its shell step is ended on the Device (`engine::shell`) and
/// nothing more it prints shows; the console says "Stopped" and the prompt
/// takes a line again at once.
pub(crate) fn stop(w: Ws) {
    let t = w.term;
    if !t.busy.get_untracked() {
        return;
    }
    t.run_gen.update(|g| *g += 1);
    t.busy.set(false);
    t.feeding.set(false);
    log::info!("terminal command stopped");
    say(w, Kind::Note, "Stopped");
    if t.confirm.with_untracked(Option::is_none) {
        focus(w);
    }
}

/// Runs `line` now.
fn run_now(w: Ws, line: String) {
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
    let space = w.file.with_untracked(|f| f.as_ref().map(|f| f.id));
    // A Stop after this moves `run_gen` on: this run is no longer live.
    let run_id = t.run_gen.get_untracked();
    let live = move || t.run_gen.get_untracked() == run_id;
    w.root.run(|| {
        spawn(async move {
            let (ok, on) = run_steps(steps, dev, Rc::new(TermSink { w, run_id, space })).await;
            log::info!("terminal command {} {}", command_label(&line), if !live() { "stopped" } else if ok { "done" } else { "failed" });
            // Stopped: the prompt is back already, and a run started since owns `busy`.
            if !live() {
                return;
            }
            if ok || on.is_some() {
                set_timeout(SETTLE, move || {
                    if !live() {
                        return;
                    }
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

/// What the log says a Terminal line ran: `/name` (its arguments left out),
/// or `!` for a shell command (its text may hold a secret).
fn command_label(line: &str) -> String {
    match line.trim_start().strip_prefix('/') {
        Some(rest) => format!("/{}", rest.split_whitespace().next().unwrap_or("")),
        None => "!".to_string(),
    }
}

/// The Terminal's console, for the runs started while `run_gen` was `run_id`:
/// after a Stop it is no longer live, and what still comes is dropped.
struct TermSink {
    w: Ws,
    run_id: u64,
    /// The Log Space shown when it ran: its own shell runs `!` lines.
    space: Option<u64>,
}

impl Sink for TermSink {
    fn say(&self, kind: Kind, text: String) {
        if self.live() {
            say(self.w, kind, text);
        }
    }
    fn built(&self, name: &str, args: &str) {
        if self.live() {
            builtin(self.w, name, args);
        }
    }
    fn live(&self) -> bool {
        self.w.term.run_gen.get_untracked() == self.run_id
    }
    fn shell_space(&self) -> Option<u64> {
        self.space
    }
    // The shell's folder is its state, not output: kept after a Stop too.
    fn feeding(&self, on: bool) {
        if self.live() || !on {
            self.w.term.feeding.set(on);
        }
    }
    fn cwd(&self, device: &str, dir: &str, home: &str) {
        if let Some(space) = self.space {
            self.w.term.cwd.update(|m| {
                m.insert((space, device.to_string()), (dir.to_string(), home.to_string()));
            });
        }
    }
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
    text.push_str(&format!("{} in {}", plural(n, "new line"), w.space_name()));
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

/// The Device `!` runs on ([`device_name`]); none where the Terminal has
/// none, or while it still has to ask which.
pub fn server(w: Ws) -> Option<Device> {
    device_name(w).and_then(|n| w.dev.get(&n))
}

/// What `c` takes after its name here: its values without those this Log
/// Space's Device fills itself (its Device Variables, `engine::spec_on`).
fn spec_here(w: Ws, c: &TermCmd) -> String {
    spec_on(&c.args, untracked(|| server(w)).as_ref())
}

/// Whether a pin or a Shortcut of `c` puts `/name ` in the prompt to type
/// instead of running: it takes a value here, `<needed>` or `[optional]`, as
/// the Commands tab asks any of them (commands-review 14).
fn asks(w: Ws, c: &TermCmd) -> bool {
    !arg_names(&spec_here(w, c)).is_empty()
}

/// Whether `c` cannot run without a value typed after its name here: a
/// `<value>` its Device does not fill.
fn needs(w: Ws, c: &TermCmd) -> bool {
    needs_value(&spec_here(w, c))
}

fn builtin(w: Ws, name: &str, args: &str) {
    let t = w.term;
    match name {
        "clear" => t.lines.set(Vec::new()),
        "help" => {
            let dev = untracked(|| server(w));
            let mut off = Vec::new();
            for c in all(w) {
                let key = if c.key.is_empty() { String::new() } else { format!("  {}", key_label(&c.key)) };
                let spec = spec_on(&c.args, dev.as_ref());
                let args = if spec.is_empty() { String::new() } else { format!(" {spec}") };
                // One that does not run here: faint, last, with why in place of what it does.
                match not_here(w, &c, dev.as_ref()) {
                    Some(why) => off.push(format!("/{}{args} — {why}", c.name)),
                    None => say(w, Kind::Out, format!("/{}{args} — {}{key}", c.name, c.about)),
                }
            }
            for l in off {
                say(w, Kind::Note, l);
            }
            say(w, Kind::Out, "!<command> — run a shell command on the Device of this Live Log Space");
            say(w, Kind::Note, "! lines share one shell per Device: cd, export and aliases stay · Shift+Enter for a block of several lines · Tab completes a file or a command · while one runs, Enter sends what is typed to it");
            say(w, Kind::Note, "Terminal Commands run on their own, not in that shell · full-screen programs and jobs in the background: use the Device Shell");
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
        k.bookmarks.push(crate::marks::Bookmark { id, space: c.space, rows: rows.clone().into(), note, list, gone: Default::default(), by: None });
        k.last = Some(id);
    });
    say(w, Kind::Note, format!("▸ Bookmarked {}", plural(n, "line")));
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
            .ml(px(sp::LG))
            .text_size(px(font::CAP))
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
        .gap(px(sp::MD))
        .ml(px(sp::XXL))
        .mt(px(sp::XS))
        .mb(px(sp::XXS))
        .px(px(sp::MD))
        .py(px(sp::SM))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::ACCENT_WASH_EDGE.get()))
        .bg(rgb(pal::ACCENT_WASH.get()))
        .test_id("term-save-form")
        .child(ui("Save as").text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get())))
        .child(
            input()
                .w(px(SAVE_NAME_W))
                .h(px(size::BTN))
                .font_family(MONO)
                .text_size(px(font::MONO))
                .label("Command name")
                .value(typed)
                .on_change(move |s: &str| typed.set(s.to_string()))
                .submit_behavior(nsh_core::SubmitBehavior::Submit)
                .on_submit(move |_: &str| crate::commands::save_line(w, &line, &typed.get_untracked()))
                .test_id("term-save-name"),
        )
        .child(ui("My commands, every Project").flex_1().min_w(px(0.0)).truncate().text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get())))
        .child(
            view()
                .h(px(size::BTN))
                .px(px(sp::LG))
                .rounded(px(radius::MD))
                .bg(rgb(pal::ACCENT.get()))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .test_id("term-save-do")
                .on_press(move || crate::commands::save_line(w, &line2, &typed.get_untracked()))
                .child(ui("Save").text_size(px(font::MONO)).font_weight(font::weight::medium()).text_color(rgb(pal::BG.get()))),
        )
        .child(ui("×").text_size(px(font::TITLE)).text_color(rgb(pal::HINT.get())).cursor_pointer().label("Cancel").test_id("term-save-x").on_press(move || cs.saving.set(None)));
    view().child(row).child(form)
}

fn line_view(w: Ws, i: usize, l: &Line) -> View {
    // What the command printed reads darkest; what the app says about it is quieter.
    let (pre, color, weight) = match l.kind {
        Kind::You => ("› ", pal::FG.get(), 600),
        Kind::Out => ("  ", pal::FG.get(), 400),
        Kind::Err => ("  ", pal::ERROR.get(), 400),
        Kind::Note => ("  ", pal::MUTED.get(), 400),
        Kind::Caused => ("  ", pal::MUTED.get(), 400),
    };
    let mut row = view().flex_row().mt(px(if l.kind == Kind::You { sp::MD } else { 0.0 }));
    if !pre.is_empty() {
        row = row.child(mono(pre).text_color(rgb(if l.kind == Kind::You { pal::ACCENT.get() } else { pal::GHOST.get() })).font_weight(font::weight::semibold()));
    }
    let Some((r, c)) = l.link.clone() else {
        // A block of several lines typed: a line of text each, as typed.
        if l.text.contains('\n') {
            let mut col = view().flex_col().flex_1().min_w(px(0.0));
            for part in l.text.split('\n') {
                col = col.child(ansi_text(part, color).whitespace_normal().font_weight(FontWeight(weight)));
            }
            return row.child(col);
        }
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
/// Parsed once per line and color (`ansi::parse_cached`): a row scrolled
/// back into sight does not parse it again.
pub(crate) fn ansi_text(raw: &str, color: u32) -> Text {
    let parsed = crate::ansi::parse_cached(raw, color);
    let (plain, spans) = (&parsed.0, &parsed.1);
    if spans.is_empty() {
        return mono(plain.clone()).text_color(rgb(color));
    }
    let mut out = mono("").text_color(rgb(color));
    let mut at = 0;
    for &(ref r, look) in spans {
        if r.start > at {
            out = out.child(SharedString::from(plain[at..r.start].to_string()));
        }
        let mut t = text(SharedString::from(plain[r.clone()].to_string())).text_color(rgb(look.fg));
        if let Some(bg) = look.bg {
            t = t.bg(rgb(bg));
        }
        if look.bold {
            t = t.font_weight(font::weight::bold());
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
            let _ = set_clipboard_text(sel.clone());
        }));
    }
    items.push(MenuItem::new("Copy all").on_select(move || {
        let _ = set_clipboard_text(console_text(w));
    }));
    items.push(MenuItem::new("Clear").on_select(move || builtin(w, "clear", "")));
    let _ = popup_menu_at(items, at);
}

/// Runs a pinned command, or its Shortcut: one that takes a value here is
/// typed in the prompt instead; one that does not run on this Device runs at
/// once, which says why (nothing runs).
fn run_pinned(w: Ws, c: &TermCmd) {
    if asks(w, c) && not_here(w, c, untracked(|| server(w)).as_ref()).is_none() {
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
    let dev = untracked(|| server(w));
    let mut list = view().p(px(sp::XS));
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
        list = list.child(ui(title).pt(px(sp::SM)).pb(px(sp::TINY)).px(px(sp::MD)).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())));
        for c in items {
            let i = v.iter().position(|x| x == c).unwrap_or(0);
            let on = i == sel;
            let name = c.name.clone();
            let pin_name = c.name.clone();
            let pin_on = crate::commands::pinned(w, &c.name);
            // One that does not run on this Device: greyed, with why (a press runs it, which says why).
            let why = not_here(w, c, dev.as_ref());
            let mut item = row_btn()
                .gap(px(sp::MD))
                .px(px(sp::MD))
                .py(px(sp::SM))
                .rounded(px(radius::MD))
                .bg(rgb(if on { pal::SELECTED.get() } else { pal::BG.get() }))
                .opacity(if why.is_some() { alpha::DISABLED } else { 1.0 });
            if let Some(why) = why {
                item = item.label(why.clone()).tooltip(crate::start::tip(why));
            }
            list = list.child(
                item
                    .test_id(&format!("term-cmd-{}", c.name))
                    .on_press(move || {
                        w.term.q.set(format!("/{name}"));
                        w.term.sel.set(0);
                        submit(w);
                        focus(w);
                    })
                    .child(mono(format!("/{}", c.name)).text_color(rgb(pal::ACCENT_TEXT.get())).font_weight(font::weight::semibold()))
                    // The values left to type on this Device: not those it fills.
                    .child(mono(spec_on(&c.args, dev.as_ref())).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())))
                    .child(ui(c.about.clone()).flex_1().min_w(px(0.0)).truncate().text_color(rgb(pal::MUTED.get())))
                    .child(
                        box_btn(size::BTN_XS, size::BTN_XS, radius::MD)
                            .label(if pin_on { "Unpin from above the prompt" } else { "Pin above the prompt" })
                            .tooltip(crate::start::tip(if pin_on { "Unpin from above the prompt" } else { "Pin above the prompt" }))
                            .test_id(&format!("term-pin-{}", c.name))
                            .on_press(move || crate::commands::toggle_pin(w, &pin_name))
                            .child(icon(ic::PIN, size::ICON_SM).text_color(rgb(if pin_on { pal::ACCENT_TEXT.get() } else { pal::GHOST.get() }))),
                    )
                    .child(mono(if c.key.is_empty() { String::new() } else { key_label(&c.key) }).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get()))),
            );
        }
    }
    if v.is_empty() {
        list = list.child(ui("No command matches · /help lists them").p(px(sp::MD)).text_color(rgb(pal::FAINT.get())));
    }
    let hint = |s: &'static str| ui(s).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()));
    // A popup over the console, from just above the field.
    view()
        .absolute()
        .left(px(sp::MD))
        .bottom(px(list_bottom(w)))
        .w(px(SLASH_LIST_W))
        .rounded(px(radius::XL))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("term-slash")
        .child(scroll().max_h(px(SLASH_LIST_MAX_H)).child(list))
        .child(
        view()
            .flex_row()
            .gap(px(sp::XL))
            .px(px(sp::MD))
            .pt(px(sp::SM))
            .pb(px(sp::TINY))
            .mt(px(sp::XS))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE_SOFT.get()))
            .child(hint("↑↓ choose"))
            .child(hint("Tab complete"))
            .child(hint("Enter run"))
            .child(spacer())
            .child(ui(format!("Pin to keep a command above the prompt · runs on {}", server(w).map_or("no Device".to_string(), |d| d.name))).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
            .child(ui("Manage commands…").text_size(px(font::CAP)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().test_id("term-manage").on_press(move || crate::commands::show_dock(w))),
        )
}

/// The pinned commands, above the prompt: a click runs one (one that takes
/// a value here, `<needed>` or `[optional]`, is typed in the prompt
/// instead); a right click opens Run, Edit…, Unpin. One that does not run on
/// this Device stays, greyed, with why.
fn pins_row(w: Ws) -> View {
    let pins: Vec<TermCmd> = crate::commands::pins(w);
    let dev = device_name(w).and_then(|_| untracked(|| server(w)));
    // Only the pins, the commands and the Device's name are tracked: a Live
    // batch does not make the chips (and their tooltips) again.
    let dn = device_name(w).filter(|n| untracked(|| w.dev.get(n).is_some())).unwrap_or_else(|| "this Device".to_string());
    let mut row = view().flex_row().flex_wrap().items_center().gap(px(sp::SM)).pt(px(sp::SM)).pl(px(sp::XL2)).pr(px(sp::LG)).label("Pinned commands").test_id("term-pins");
    for c in &pins {
        let key = if c.key.is_empty() { String::new() } else { format!("  {}", key_label(&c.key)) };
        let spec = spec_on(&c.args, dev.as_ref());
        let why = not_here(w, c, dev.as_ref());
        let tip_text = match &why {
            // Greyed: a press runs it, which says why and runs nothing.
            Some(y) => format!("{y}{key} · right-click for more"),
            None if asks(w, c) => format!("Fill /{} in the prompt: it {} {spec}{key} · right-click for more", c.name, if needs_value(&spec) { "needs" } else { "takes" }),
            None => format!("Run /{} on {dn}{key} · right-click for more", c.name),
        };
        let (run_c, menu_c) = (c.clone(), c.clone());
        let mut chip = row_btn()
            .opacity(if why.is_some() { alpha::DISABLED } else { 1.0 })
            .h(px(size::BTN_SM))
            .gap(px(sp::SM))
            .px(px(sp::MD))
            .rounded(px(radius::FULL))
            .border_1()
            .border_color(rgb(pal::LINE.get()))
            .bg(rgb(pal::DOCK.get()))
            .tooltip(crate::start::tip(tip_text))
            .test_id(&format!("term-pinned-{}", c.name))
            .on_press(move || run_pinned(w, &run_c))
            .on_context_menu(move |e: &ContextMenuEvent| pin_menu(w, menu_c.clone(), e.page_position))
            .child(mono(format!("/{}", c.name)).text_size(px(font::SM)).font_weight(font::weight::semibold()).text_color(rgb(pal::ACCENT_TEXT.get())));
        if let Some(y) = &why {
            chip = chip.label(y.clone());
        }
        if !spec.is_empty() {
            chip = chip.child(mono(spec).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
        }
        if !c.key.is_empty() {
            chip = chip.child(mono(key_label(&c.key)).text_size(px(font::XS)).text_color(rgb(pal::MUTED.get())));
        }
        row = row.child(chip);
    }
    row.child(spacer()).child(
        box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
            .label("Commands dock")
            .tooltip(crate::start::tip("Commands dock"))
            .test_id("term-cmds-dock")
            .on_press(move || crate::commands::show_dock(w))
            .child(icon(ic::COMMANDS, size::ICON_SM).text_color(rgb(pal::MUTED.get()))),
    )
}

/// The prompt row: the Device `!` runs on, the field, what it is doing.
fn prompt_row(w: Ws) -> View {
    let t = w.term;
    // At least a row's height; more as the field takes several lines.
    view()
        .min_h(px(PROMPT_H))
        .py(px(sp::XS))
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .pl(px(sp::XL2))
        .pr(px(sp::LG))
        // The Device `!` runs on, then the prompt: "prod-2 ›" (faint while lost; the hint says so).
        .child(
            mono(move || SharedString::from(prompt_text(w).0))
                .flex_none()
                .font_weight(font::weight::bold())
                .text_color(move || rgb(if prompt_text(w).1 { pal::FAINT.get() } else if t.q.with(|q| q.starts_with('!')) { pal::OK_TEXT.get() } else { pal::ACCENT_TEXT.get() }))
                // The shell's whole folder (the prompt may cut it), else the Device.
                .tooltip(
                    view().px(px(sp::MD)).py(px(sp::XS)).rounded(px(radius::MD)).bg(rgb(pal::FG.get())).child(
                        ui(move || SharedString::from(prompt_tip(w).or_else(|| device_name(w).map(|n| format!("Runs on {n}"))).unwrap_or_default()))
                            .text_size(px(font::SM))
                            .text_color(rgb(pal::BG.get())),
                    ),
                )
                .test_id("term-prompt"),
        )
        .child(
            input()
                .multiline(true)
                .flex_1()
                .max_h(px(FIELD_LINE_H * FIELD_MAX_LINES as f32 + sp::MD))
                .font_family(MONO)
                .text_size(px(font::MD))
                .placeholder(move || if t.feeding.get() { "input for the running command".to_string() } else { "/ command · ! shell".to_string() })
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
        // What it is doing; while a command runs, "running…" and Stop (⌃C) in
        // the same slot at the row's end: the field keeps its place.
        .child(
            view()
                .flex_none()
                .flex_row()
                .items_center()
                .child(
                    ui(move || {
                        let (_, off) = prompt_text(w);
                        SharedString::from(if t.busy.get() {
                            "running…".to_string()
                        } else if off {
                            format!("{} is offline", device_name(w).map_or(String::new(), |n| prompt_name(&n)))
                        } else {
                            String::new()
                        })
                    })
                    .text_size(px(font::CAP))
                    .text_color(rgb(pal::FAINT.get())),
                )
                .child(when(move || t.busy.get(), move || stop_button(w))),
        )
}

/// Stop, while a command runs: no taller than the prompt row. Pressed, it
/// leaves the keyboard focus where it is (⌃C still stops from the field).
fn stop_button(w: Ws) -> View {
    view()
        .flex_none()
        .ml(px(sp::MD))
        .h(px(size::BTN_SM))
        .px(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .focusable(false)
        .label("Stop")
        .tooltip(crate::start::tip("Stop what runs · ⌃C"))
        .test_id("term-stop")
        .on_press(move || stop(w))
        .child(ui("Stop").text_size(px(font::CAP)).font_weight(font::weight::medium()).text_color(rgb(pal::FG2.get())))
}

/// "Run /restart on prod-2?" in place of the prompt, before a command that
/// asks runs, with why it asks and what it runs ("/restart asks before
/// running · runs: systemctl restart api"), on one row of the prompt's
/// height. Run runs it, Cancel runs nothing; Enter and Esc do the same only
/// while its Run has the keyboard focus (bound in [`body`]), else the hint
/// says it is waiting and a click on the row gives it the focus again.
fn confirm_row(w: Ws, line: String) -> View {
    // Its Run takes the keyboard focus once this row is up: the field it
    // takes the place of is gone by then (Enter in it asked).
    let run = w.term.ask_run;
    set_timeout(Duration::from_millis(30), move || run.focus());
    let t = w.term;
    let on = match device_name(w) {
        Some(n) => format!("on {}?", prompt_name(&n)),
        None => "?".to_string(),
    };
    let why = crate::commands::run::why_asked(w, &line, untracked(|| server(w)).as_ref());
    let button = |label: &'static str, id: &'static str, primary: bool, press: fn(Ws)| {
        view()
            .h(px(size::BTN))
            .px(px(sp::LG))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(if primary { pal::ACCENT.get() } else { pal::LINE.get() }))
            .bg(rgb(if primary { pal::ACCENT.get() } else { pal::BG.get() }))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .test_id(id)
            .on_press(move || press(w))
            .child(ui(label).text_size(px(font::MONO)).font_weight(font::weight::medium()).text_color(rgb(if primary { pal::BG.get() } else { pal::FG2.get() })))
    };
    view()
        .h(px(PROMPT_H))
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .pl(px(sp::XL2))
        .pr(px(sp::LG))
        .bg(rgb(pal::ACCENT_WASH.get()))
        .label("Run this command?")
        .test_id("term-confirm")
        .focusable(false)
        .on_press(move || t.ask_run.focus())
        .child(ui("Run").flex_none().font_weight(font::weight::medium()))
        .child(mono(line).min_w(px(0.0)).truncate().font_weight(font::weight::semibold()).text_color(rgb(pal::ACCENT_TEXT.get())))
        .child(ui(on).flex_none().font_weight(font::weight::medium()))
        // Why it asks and what runs: what is left of the row, cut at its end.
        .child(ui(why).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())).test_id("term-confirm-why"))
        // Whether Enter and Esc answer it now; before the buttons, so they hold still.
        .child(ui(move || SharedString::from(if t.ask_focused.get() { "Enter runs · Esc cancels" } else { "Waiting for an answer" })).flex_none().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())).test_id("term-confirm-hint"))
        .child(
            button("Run", "term-confirm-run", true, confirmed)
                .focusable(true)
                .element_ref(&t.ask_run)
                .on_focus(move || t.ask_focused.set(true))
                .on_blur(move || t.ask_focused.set(false)),
        )
        .child(button("Cancel", "term-confirm-cancel", false, cancelled).focusable(false))
}

/// "Run /restart on  [prod-1] [prod-2]  Cancel" in place of the prompt, on
/// one row of its height: a Live Log Space of several Devices, no row of one
/// selected, so which one the line runs on is asked (never this computer).
/// The choice is kept for this Terminal until a row of another Device is
/// selected.
fn which_row(w: Ws, line: String) -> View {
    let devices = w.term.shell.get_untracked();
    let button = |label: String, id: String, primary: bool, press: Rc<dyn Fn()>| {
        view()
            .flex_none()
            .h(px(size::BTN))
            .px(px(sp::LG))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(if primary { pal::ACCENT.get() } else { pal::LINE.get() }))
            .bg(rgb(if primary { pal::ACCENT.get() } else { pal::BG.get() }))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .test_id(&id)
            .on_press(move || press())
            .child(ui(label).text_size(px(font::MONO)).font_weight(font::weight::medium()).text_color(rgb(if primary { pal::BG.get() } else { pal::FG2.get() })))
    };
    let mut row = view()
        .h(px(PROMPT_H))
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .pl(px(sp::XL2))
        .pr(px(sp::LG))
        .bg(rgb(pal::ACCENT_WASH.get()))
        .label("Run on which Device?")
        .test_id("term-which")
        .child(ui("Run").flex_none().font_weight(font::weight::medium()))
        .child(mono(line).min_w(px(0.0)).truncate().font_weight(font::weight::semibold()).text_color(rgb(pal::ACCENT_TEXT.get())))
        .child(ui("on which Device?").flex_none().font_weight(font::weight::medium()))
        .child(spacer());
    for d in devices {
        let n = d.clone();
        row = row.child(button(prompt_name(&d), format!("term-which-{d}"), true, Rc::new(move || chose_device(w, n.clone()))));
    }
    row.child(button("Cancel".to_string(), "term-which-cancel".to_string(), false, Rc::new(move || cancelled_which(w))))
}

/// About the height of a line of the console (12.5 pt monospace), before it is measured.
const LINE_H: f32 = 18.0;

/// The Terminal's lines and its field. It sits where `panels` puts it (a tab
/// of the Bottom View by default); as a tab it has no head of its own.
pub fn body(w: Ws) -> View {
    let t = w.term;
    // A virtual list, a row per line: only the lines in sight are made, and
    // a line added draws its own row (each row's line is a memo: the rows
    // whose line did not change are not drawn again).
    let lines = nsh_core::element::list(move || t.lines.with(Vec::len), move |at| {
        let line = computed(move || t.lines.with(|v| v.get(at.index()).cloned()));
        view().child(dynamic(move || match line.get() {
            Some(l) => line_with_save(w, at.index(), &l),
            None => view(),
        }))
    })
    .estimated_item_size(px(LINE_H))
    // At its end, it stays there as lines come (`say` scrolls there too).
    .follow_end(px(LINE_H))
    .content_padding_x(px(sp::XL2))
    .content_padding_top(px(sp::MD))
    .content_padding_bottom(px(sp::XS))
    .size_full()
    .element_ref(&t.scroller)
    .test_id("term-lines");
    let body = view()
        .flex_1()
        .min_h(px(0.0))
        .bg(rgb(pal::CONSOLE.get()))
        .selectable(true)
        .on_text_selection_change(move |e: &TextSelectionEvent| t.selected.set(e.text.to_string()))
        .on_context_menu(move |e: &ContextMenuEvent| console_menu(w, e.page_position))
        .label("Terminal — right-click: Copy all, Clear")
        .test_id("term-console")
        .child(lines);
    let asking = computed(move || t.confirm.get());
    let choosing = computed(move || t.which.get());
    let field = view()
        .flex_none()
        .relative()
        .border_t(px(1.0))
        .border_color(rgb(pal::CELL_LINE.get()))
        .bg(rgb(pal::BG.get()))
        .child(dynamic(move || pins_row(w)))
        // The prompt, or in its place "Run /restart on prod-2?" (the same height: nothing moves).
        .child(dynamic(move || match (choosing.get(), asking.get()) {
            (Some(line), _) => which_row(w, line),
            (None, Some(line)) => confirm_row(w, line),
            (None, None) => untracked(|| prompt_row(w)),
        }))
        .child(dynamic(move || match listed(w).filter(|_| t.confirm.with(Option::is_none) && t.which.with(Option::is_none)) {
            Some(v) => slash_list(w, v),
            None => match shell_listed(w) {
                Some(v) if !v.is_empty() => comp_list(w, v),
                _ => view(),
            },
        }));
    // ↑↓ and Tab, only while the field has the focus (a key has one
    // binding at a time: Search's ↑↓ come back on blur); Enter is the field's submit.
    let keys = when(move || t.focused.get(), move || {
        let keys = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("tab", keys, move |_| complete(w));
        // ⇧Enter breaks the field's line: taken from Search's binding of it
        // (which keeps it from its own field) and let go on to the field.
        on_key_with("shift+enter", KeyOptions { pass_through: true, ..keys }, |_| {});
        view()
    });
    // In several lines ↑↓ are the field's (the caret), unless a list shows.
    let arrow_keys = when(move || t.focused.get() && arrows_ours(w), move || {
        let keys = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("down", keys, move |_| arrow(w, true));
        on_key_with("up", keys, move |_| arrow(w, false));
        view()
    });
    // Esc closes a Tab's list, only while it shows and the field has the focus.
    let comp_keys = when(move || t.focused.get() && shell_listed(w).is_some_and(|v| !v.is_empty()), move || {
        on_key_with("escape", KeyOptions { when: When::Always, ..KeyOptions::default() }, move |_| t.comp.set(None));
        view()
    });
    // ⌃C stops what runs, only while a command runs and the field has the
    // focus (⌘C, copy, is another key on a Mac). Where Ctrl+C is copy, the
    // key goes on to the field too, so what is selected there is still copied.
    let stop_keys = when(move || t.busy.get() && t.focused.get(), move || {
        let keys = KeyOptions { when: When::Always, pass_through: !apple_keys(), ..KeyOptions::default() };
        on_key_with("ctrl+c", keys, move |_| stop(w));
        view()
    });
    // Enter and Esc answer "Run /restart on prod-2?" only while its Run has
    // the keyboard focus: a key meant for the log, a field, a popup or Find
    // never answers it. Enter comes before the focused Run's own press (the
    // same answer).
    let ask_keys = when(move || t.ask_focused.get() && t.confirm.with(Option::is_some), move || {
        on_key_with("enter", KeyOptions { for_focus: true, ..KeyOptions::default() }, move |_| confirmed(w));
        on_key_with("escape", KeyOptions::default(), move |_| cancelled(w));
        view()
    });
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG.get())).test_id("terminal").child(keys).child(arrow_keys).child(comp_keys).child(stop_keys).child(ask_keys).child(body).child(field)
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
            .gap(px(sp::XL2))
            .p(px(sp::XXL))
            .rounded(px(radius::XL))
            .border_1()
            .border_color(rgb(pal::CELL_LINE.get()))
            .bg(rgb(pal::DOCK.get()))
            .test_id("set-term-card")
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(ui("Terminal Commands have their own dock").text_size(px(font::LG)).font_weight(font::weight::medium()))
                    .child(ui("Run, pin and share them from the Commands dock; ✎ on a command edits it in a tab. Their shortcuts are in Keymap.").whitespace_normal().mt(px(sp::TINY)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
            )
            .child(
                view()
                    .h(px(size::SMALL_BAR_H))
                    .px(px(sp::XL))
                    .rounded(px(radius::MD))
                    .bg(rgb(pal::ACCENT.get()))
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .test_id("set-term-open-dock")
                    .on_press(move || crate::commands::show_dock(w))
                    .child(ui("Open the Commands dock").font_weight(font::weight::medium()).text_color(rgb(pal::BG.get()))),
            ),
    );
    if let Some(p) = l.project.clone() {
        out = out.child(ui("Open .logviewer/commands.toml").mt(px(sp::LG)).text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().test_id("set-term-open").on_press(move || open_file(w, p.clone())));
    }
    for e in &l.errors {
        out = out.child(ui(e.clone()).whitespace_normal().mt(px(sp::SM)).text_size(px(font::SM)).text_color(rgb(pal::ERROR.get())));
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
    fn matches_letters_in_order() {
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
        assert!(is_terminal_command("terminal./smoke") && is_terminal_command("terminal./tail-errors"));
        assert!(!is_terminal_command("terminal.toggle") && !is_terminal_command("bottom_view.terminal_split") && !is_terminal_command("commands.new"));
    }

    /// The Terminal is only on a Live Log Space that follows a Device with a Shell.
    #[test]
    fn only_a_device_with_a_shell_has_a_terminal() {
        use crate::device::Kind;
        let devices: Vec<Device> = [("prod-2", Kind::Ssh), ("tv-box", Kind::Adb), ("board-01", Kind::Serial), ("router-old", Kind::Telnet), ("chrome-dev", Kind::Browser)].iter().map(|(n, k)| Device::new(n, *k)).collect();
        assert_eq!(shell_device("prod-2", &devices).as_deref(), Some("prod-2"));
        assert_eq!(shell_device("tv-box", &devices).as_deref(), Some("tv-box"));
        for n in ["board-01", "router-old", "chrome-dev"] {
            assert_eq!(shell_device(n, &devices), None, "{n}");
        }
        // This Mac has none either.
        assert_eq!(shell_device(crate::os_words::LOCAL_DEVICE, &devices), None);
    }
}
