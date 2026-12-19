//! The Log Terminal of a Terminal Log Space, app side (openspec change
//! `terminal-log-space`): a Live Log Space whose source is a shell on this
//! computer in a pty, its commands' output being the log.
//!
//! The core is `log_core::terminal` (pty, filter, session actor, source). A
//! Terminal Log Space follows [`Follow::Terminal`] on [`LOCAL_DEVICE`]: one
//! per Log Space, kept as [`SourceSpec::Terminal`] (its pinned lines and the
//! folder its shell was last in). Each [`LiveFile`](super::held::LiveFile) of
//! it holds the [`TerminalLink`] the panel types into; the state the panel
//! shows comes with every Live `Info` (`FileInfo::terminal`).
//!
//! This module is the logic: making one, opening it again, naming it, what
//! typing does, the lifecycle. The floating panel and the Terminal button are
//! in [`super::terminal_ui`].

use super::held::LiveFile;
use crate::device::Follow;
use crate::os_words::LOCAL_DEVICE;
use crate::saved::SourceSpec;
use crate::state::*;
use log_core::live::SourceHandle;
use log_core::terminal::keys;
use log_core::terminal::{Control, History, Phase, Pins, TerminalConfig, TerminalLink, TerminalSource, TerminalState};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The name of a Terminal Log Space before its first command.
pub const NAME: &str = "Terminal";

/// The ids of every palette Command that reaches a Log Terminal (opens it,
/// focuses it, changes its size). None is for an agent: MCP never lists or
/// runs one (`mcp::cmds`), and a test fails when a Command with the prefix
/// is not in this list, or one in it is reachable (ADR-0039, decision D12).
pub const COMMANDS: &[&str] = &["log_terminal.toggle", "log_terminal.maximize"];

/// What MCP answers to a Command that would reach a Log Terminal.
pub const NOT_FOR_AGENTS: &str = "A Log Terminal is the user's: it runs what they type, and no Command, tool or agent reaches it.";

/// The id prefix of every Command that reaches a Log Terminal.
pub const COMMAND_PREFIX: &str = "log_terminal.";

/// Whether palette Command `id` reaches a Log Terminal.
pub fn is_log_terminal_command(id: &str) -> bool {
    id.starts_with(COMMAND_PREFIX)
}

thread_local! {
    /// The link of the source `open` just made, taken by whoever builds its
    /// [`LiveFile`] (`follow_open`, a wake).
    static NEXT_LINK: RefCell<Option<TerminalLink>> = const { RefCell::new(None) };
    /// The typed lines of each Terminal Log Space (this run of the app only).
    static HISTORIES: RefCell<HashMap<u64, History>> = RefCell::new(HashMap::new());
    /// The `ssh` hosts the hint was already offered for, by Log Space.
    static HINTED: RefCell<HashMap<u64, HashSet<String>>> = RefCell::new(HashMap::new());
    /// The text the raw field held at its last change, and when.
    static RAW_SENT: RefCell<(String, Instant)> = RefCell::new((String::new(), Instant::now()));
    /// When the pending line of each Log Space last changed.
    static PENDING_SINCE: RefCell<HashMap<u64, (String, Instant)>> = RefCell::new(HashMap::new());
}

/// The link of the source made last, once.
pub(super) fn take_link() -> Option<TerminalLink> {
    NEXT_LINK.with(|l| l.borrow_mut().take())
}

/// The user's home folder.
pub fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Where the shell integration files are written.
fn support_dir() -> PathBuf {
    crate::picker::cache_dir().join("terminal-shell")
}

/// The pty's size: 120 columns while normal, as wide as the maximized panel
/// when maximized is a later resize (`Control::Resize`).
const COLS: u16 = 120;
const ROWS: u16 = 40;

/// A Log Terminal's source, starting in `folder` (the home folder when it is
/// not there). `start_now`: false waits for the first line typed. Its link is
/// left for [`take_link`].
pub(super) fn source(folder: Option<&str>, start_now: bool) -> SourceHandle {
    use log_core::live::LineSource;
    let folder = folder.map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(home);
    let config = TerminalConfig { shell: String::new(), folder, support_dir: support_dir(), cols: COLS, rows: ROWS, start_now };
    let (source, link) = TerminalSource::new(config);
    NEXT_LINK.with(|l| *l.borrow_mut() = Some(link));
    source.spawn()
}

/// "Terminal…": a new Terminal Log Space, its shell started in the home
/// folder, the panel open with the focus in its field. Asks nothing.
pub fn make(w: Ws) -> Option<u64> {
    let name = crate::space::numbered(NAME, &w.names_taken());
    let id = super::follow_open(w, LOCAL_DEVICE, vec![(Follow::Terminal, None)], None, Some(name), Vec::new(), true, |_, _| Ok(source(None, true)))?;
    super::terminal_ui::show(w, true);
    Some(id)
}

/// A hand rename of Log Space `id`: a Terminal Log Space keeps the name (task 4.4).
pub fn named_by_hand(w: Ws, id: u64) {
    if is_terminal_space(w, id) {
        w.spaces.update(|v| {
            if let Some(e) = v.iter_mut().find(|e| e.id == id) {
                e.name_by_hand = true;
            }
        });
    }
}

/// A Terminal Log Space no tab reads is opened again: its shell does not start
/// (nothing starts by itself); the panel says "Shell stopped · Enter to start".
pub fn reopen(w: Ws, id: u64, folder: Option<String>) {
    super::follow_open(w, LOCAL_DEVICE, vec![(Follow::Terminal, None)], Some(id), None, Vec::new(), false, move |_, _| Ok(source(folder.as_deref(), false)));
}

/// What a Log Space that went Dormant starts again with: no shell, in the
/// folder the old one was in.
pub(super) fn wake_source(f: &LiveFile) -> SourceHandle {
    let folder = f.terminal.as_ref().map(|l| l.state().folder);
    source(folder.as_deref(), false)
}

/// The link of the Terminal Log Space `id` (None: it has none, or is not read now).
pub fn link_of(id: u64) -> Option<TerminalLink> {
    super::read_space(id, |ls| ls.files.iter().find(|f| f.what == Follow::Terminal).and_then(|f| f.terminal.clone())).flatten()
}

/// Whether the Live Log Space `id` is a Terminal Log Space.
pub fn is_terminal_space(w: Ws, id: u64) -> bool {
    w.live.info.with(|m| m.get(&id).is_some_and(|i| i.files.iter().any(|f| f.what == Follow::Terminal)))
        || w.spaces.with(|v| v.iter().any(|e| e.id == id && e.sources.iter().any(|s| matches!(s, SourceSpec::Terminal { .. }))))
}

/// The Terminal Log Space shown, with where its shell stands.
pub fn shown(w: Ws) -> Option<(u64, TerminalState)> {
    let (id, _, info) = super::shown(w)?;
    let state = info.files.iter().find(|f| f.what == Follow::Terminal)?.terminal.clone()?;
    Some((id, state))
}

/// Whether the Terminal Log Space shown also follows files of this computer
/// (the Sources button then shows beside the Terminal button).
pub fn has_files(w: Ws) -> bool {
    super::shown(w).is_some_and(|(_, _, i)| i.files.iter().any(|f| f.what != Follow::Terminal))
}

// ----- typing ---------------------------------------------------------------------

/// Enter at the prompt: `line` goes to the shell, and is kept in ↑↓ (this
/// run only). While a command runs Enter is a key of the program instead
/// ([`raw_keys`]).
pub fn submit(w: Ws, line: &str) {
    let Some((id, state)) = shown(w) else { return };
    let Some(link) = link_of(id) else { return };
    if state.phase == Phase::Running {
        link.send(Control::Keys(b"\r".to_vec()));
        return;
    }
    let line = line.trim();
    if line.is_empty() {
        return;
    }
    w.live.terminal.comp.set(None);
    HISTORIES.with(|h| h.borrow_mut().entry(id).or_default().push(line));
    offer_ssh(w, id, line);
    link.send(Control::Submit(line.to_string()));
    w.live.terminal.typed.set(String::new());
}

/// Text typed while a command runs goes to it as keys, and is kept nowhere.
pub fn raw_text(w: Ws, text: &str) {
    let Some((id, _)) = shown(w) else { return };
    let new = new_text(text);
    if new.is_empty() {
        return;
    }
    if let Some(link) = link_of(id) {
        link.send(Control::Keys(keys::text_bytes(&new)));
    }
}

/// How long the field may keep text the app emptied, before it is taken as
/// empty again.
const FIELD_LAG: Duration = Duration::from_millis(150);

/// What is new in the field's `text`. The raw field is emptied after each
/// change, but another change can arrive before the field shows that (fast
/// typing, a burst): it then still holds what was sent, and only what follows
/// it is new.
fn new_text(text: &str) -> String {
    RAW_SENT.with(|r| {
        let mut r = r.borrow_mut();
        let (sent, at) = &*r;
        let new = if at.elapsed() < FIELD_LAG && text.len() > sent.len() && text.starts_with(sent.as_str()) { text[sent.len()..].to_string() } else { text.to_string() };
        *r = (text.to_string(), Instant::now());
        new
    })
}

/// A key pressed while a command runs: sent as a terminal sends it. ⌃Z is
/// refused with a note (no job control).
pub fn raw_key(w: Ws, key: &str) {
    if keys::is_job_control(key) {
        w.say("No job control here: ⌃C stops the command, and Terminal Log Space runs one command at a time".to_string());
        return;
    }
    let Some((id, _)) = shown(w) else { return };
    if let (Some(link), Some(bytes)) = (link_of(id), keys::key_bytes(key)) {
        link.send(Control::Keys(bytes));
    }
}

/// Stop: ⌃C to what runs (killed after 2 s if it stays).
pub fn stop(w: Ws) {
    if let Some(link) = shown(w).and_then(|(id, _)| link_of(id)) {
        link.send(Control::Stop);
    }
}

/// ↑ (`down` false) or ↓ in the field: the lines typed before, in this run.
pub fn recall(w: Ws, down: bool) {
    let Some((id, _)) = shown(w) else { return };
    let typed = w.live.terminal.typed.get_untracked();
    let line = HISTORIES.with(|h| {
        let mut h = h.borrow_mut();
        let h = h.entry(id).or_default();
        if down { h.down().map(str::to_string) } else { h.up(&typed).map(str::to_string) }
    });
    if let Some(line) = line {
        w.live.terminal.typed.set(line);
    }
}

// ----- pinned lines ---------------------------------------------------------------

/// The lines pinned in the Terminal Log Space `id`, in the order pinned.
pub fn pins_of(w: Ws, id: u64) -> Vec<String> {
    w.spaces.with(|v| {
        v.iter().find(|e| e.id == id).and_then(|e| e.sources.iter().find_map(|s| if let SourceSpec::Terminal { pins, .. } = s { Some(pins.lines().to_vec()) } else { None })).unwrap_or_default()
    })
}

/// Changes the Terminal source of the Log Space `id` as `f` says.
fn edit_spec(w: Ws, id: u64, f: impl FnOnce(&mut Pins, &mut Option<String>)) {
    // Only a change is written (an unchanged list would wake everything that reads it).
    let Some((mut pins, mut folder)) = w.spaces.with_untracked(|v| {
        v.iter().find(|e| e.id == id).and_then(|e| e.sources.iter().find_map(|s| if let SourceSpec::Terminal { pins, folder } = s { Some((pins.clone(), folder.clone())) } else { None }))
    }) else {
        return;
    };
    let before = (pins.clone(), folder.clone());
    f(&mut pins, &mut folder);
    if before == (pins.clone(), folder.clone()) {
        return;
    }
    w.spaces.update(|v| {
        if let Some(SourceSpec::Terminal { pins: p, folder: fo }) = v.iter_mut().find(|e| e.id == id).and_then(|e| e.sources.iter_mut().find(|s| matches!(s, SourceSpec::Terminal { .. }))) {
            *p = pins;
            *fo = folder;
        }
    });
}

/// Pins the line typed (or the last command), a chip on the panel.
pub fn pin(w: Ws, line: &str) {
    let Some((id, _)) = shown(w) else { return };
    edit_spec(w, id, |pins, _| {
        pins.pin(line);
    });
}

pub fn unpin(w: Ws, line: &str) {
    let Some((id, _)) = shown(w) else { return };
    edit_spec(w, id, |pins, _| pins.unpin(line));
}

/// A chip: types the line and presses Enter, as if typed.
pub fn run_pinned(w: Ws, line: &str) {
    let Some((_, state)) = shown(w) else { return };
    // A command is running: the chip waits for the prompt, it is not typed into the program.
    if state.phase == Phase::Running {
        w.say("A command is running: stop it (⌃C) to run another".to_string());
        return;
    }
    submit(w, line);
}

// ----- the name -------------------------------------------------------------------

/// A Terminal Log Space takes the name of the command it runs (or ran last)
/// unless the user named it by hand. Called with every new Info.
pub(super) fn sync_name(w: Ws, id: u64, info: &super::Info) {
    let Some(state) = info.files.iter().find(|f| f.what == Follow::Terminal).and_then(|f| f.terminal.as_ref()) else { return };
    // No command yet (a new Log Space, or a shell started again): the name it has is kept.
    if state.command.trim().is_empty() {
        return;
    }
    let wanted = keys::space_name(&state.command);
    let (name, by_hand) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.name.clone(), e.name_by_hand)).unwrap_or_default());
    if by_hand || name.is_empty() {
        return;
    }
    // A command named like another Log Space is numbered past it. The name it has now is not "another".
    let taken: Vec<String> = w.names_taken().into_iter().filter(|n| *n != name).collect();
    let wanted = crate::space::numbered(&wanted, &taken);
    if name == wanted {
        return;
    }
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            e.name = wanted.clone();
        }
    });
    super::rename(w, crate::actions::Target::Space(id), wanted);
}

// ----- the "Save as SSH Device" hint ----------------------------------------------

/// What the panel offers after an `ssh` line to a host no Device has: the
/// host, user and port of the line (once per host and Log Space).
pub fn offer_ssh(w: Ws, id: u64, line: &str) {
    let Some(target) = keys::ssh_target(line) else { return };
    let known = w.dev.list.with_untracked(|d| d.iter().any(|d| d.host == target.host || d.name == target.host));
    if known {
        return;
    }
    let first = HINTED.with(|h| h.borrow_mut().entry(id).or_default().insert(target.host.clone()));
    if first {
        w.live.terminal.ssh_hint.set(Some(target));
    }
}

/// The hint's chip: Add Device with the host, user and port filled in; nothing
/// is saved until the user says so there.
pub fn save_ssh(w: Ws) {
    let Some(t) = w.live.terminal.ssh_hint.get_untracked() else { return };
    w.live.terminal.ssh_hint.set(None);
    let mut seed = crate::device::Device::new(&t.host, crate::device::Kind::Ssh);
    seed.host = t.host.clone();
    if let Some(user) = t.user {
        seed.user = user;
    }
    if let Some(port) = t.port {
        seed.port = port;
    }
    crate::devices::add_dialog::open(w, seed, None);
}

pub fn dismiss_ssh(w: Ws) {
    w.live.terminal.ssh_hint.set(None);
}

// ----- the button blinks ----------------------------------------------------------

/// How long the program has waited with a pending line standing, for the
/// Log Space `id`: the moment the pending line last changed is kept here.
pub(super) fn pending_quiet(id: u64, state: &TerminalState) -> Duration {
    PENDING_SINCE.with(|p| {
        let mut p = p.borrow_mut();
        match p.get(&id) {
            Some((text, at)) if *text == state.pending => at.elapsed(),
            _ => {
                p.insert(id, (state.pending.clone(), Instant::now()));
                Duration::ZERO
            }
        }
    })
}

/// Whether the program of the Terminal Log Space `id` waits for input now.
pub fn waits(id: u64, state: &TerminalState) -> bool {
    keys::waits_for_input(&state.pending, state.phase == Phase::Running, pending_quiet(id, state))
}

// ----- lifecycle ------------------------------------------------------------------

/// The Terminal Log Space `id` stops reading (its last tab closed, removed,
/// or Dormant): its folder is kept for the next start, and the shell and
/// what it runs end at once.
pub(super) fn end(w: Ws, id: u64) {
    if let Some(link) = link_of(id) {
        let folder = link.state().folder;
        // Not here: going Dormant runs inside a change of the Log Spaces, and writing them again from it would loop.
        nsh_core::prelude::set_timeout(Duration::ZERO, move || edit_spec(w, id, |_, kept| *kept = Some(folder)));
        link.stop_now(Duration::from_millis(500));
        track_running(id, &TerminalState { phase: Phase::Stopped, ..link.state() });
    }
}

/// What a Log Space that is gone leaves behind in this module.
pub(super) fn forget(id: u64) {
    HISTORIES.with(|h| drop(h.borrow_mut().remove(&id)));
    HINTED.with(|h| drop(h.borrow_mut().remove(&id)));
    PENDING_SINCE.with(|h| drop(h.borrow_mut().remove(&id)));
}

/// The app quits: every shell and what it runs ends, without asking.
pub fn quit() {
    for link in super::all_terminal_links() {
        link.stop_now(Duration::from_millis(500));
    }
    // Nothing is left running: no note for the next start.
    let ours = format!("{}-", std::process::id());
    for f in std::fs::read_dir(running_dir()).into_iter().flatten().flatten() {
        if f.file_name().to_string_lossy().starts_with(&ours) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

// ----- what a crash leaves behind -------------------------------------------------

/// Where a note is kept of each command that runs, until it ends: if the app
/// dies without quitting (macOS has no kill-on-parent-death), the next start
/// reads what was left.
fn running_dir() -> PathBuf {
    crate::picker::cache_dir().join("terminal-running")
}

fn record_path(id: u64) -> PathBuf {
    running_dir().join(format!("{}-{id}.txt", std::process::id()))
}

thread_local! {
    /// The command each Terminal Log Space has a note for: (process id, line).
    static RECORDED: RefCell<HashMap<u64, (u32, String)>> = RefCell::new(HashMap::new());
}

/// Keeps the note of the command that runs in Terminal Log Space `id` (and
/// drops it when the command ends). Called with every new Info.
pub(super) fn track_running(id: u64, state: &TerminalState) {
    let running = (state.phase == Phase::Running).then(|| state.process_id.map(|p| (p, state.command.clone()))).flatten();
    RECORDED.with(|r| {
        let mut r = r.borrow_mut();
        match running {
            Some(now) if r.get(&id) != Some(&now) => {
                let _ = std::fs::create_dir_all(running_dir());
                let _ = std::fs::write(record_path(id), format!("{}\n{}\n", now.0, now.1.replace('\n', " ")));
                r.insert(id, now);
            }
            Some(_) => {}
            None => {
                if r.remove(&id).is_some() {
                    let _ = std::fs::remove_file(record_path(id));
                }
            }
        }
    });
}

/// Whether process `pid` is still there.
#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    std::process::Command::new("kill").arg("-0").arg(pid.to_string()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

#[cfg(not(unix))]
fn process_alive(_pid: u32) -> bool {
    false
}

/// The commands an earlier run of the app left running (it crashed: a quit
/// stops them), as `(line, process id)`; their notes are taken away.
pub fn leftovers() -> Vec<(String, u32)> {
    let ours = std::process::id();
    let mut out = Vec::new();
    for f in std::fs::read_dir(running_dir()).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().to_string();
        let Some(app) = name.split('-').next().and_then(|p| p.parse::<u32>().ok()) else { continue };
        // Another app running now still owns its notes.
        if app == ours || process_alive(app) {
            continue;
        }
        let text = std::fs::read_to_string(f.path()).unwrap_or_default();
        let mut lines = text.lines();
        if let (Some(pid), Some(line)) = (lines.next().and_then(|p| p.parse::<u32>().ok()), lines.next()) {
            if process_alive(pid) {
                out.push((line.to_string(), pid));
            }
        }
        let _ = std::fs::remove_file(f.path());
    }
    out
}

/// At start: says which command an earlier run left running, and its process id.
pub fn report_leftovers(w: Ws) {
    let left = leftovers();
    if left.is_empty() {
        return;
    }
    let list = left.iter().map(|(line, pid)| format!("{line} (process {pid})")).collect::<Vec<_>>().join(", ");
    w.say(format!("A command of the last run may still be running: {list} — stop it with kill <process id>"));
}
