//! Running a Terminal Command from where it is managed: a double click in
//! the Commands dock, Run in its Commands tab, or its Shortcut where no
//! Terminal is. It runs on a Device chosen for it, never on the Device of
//! the Log Space shown: the one Device it can run on, else the one picked
//! from "Run on" (a Command Set limited to some Devices offers only those).
//! A Device not connected is connected first, without its tab or its Shell;
//! its questions are asked in the result view. What it prints shows only in
//! the result view of its Commands tab, the Terminal's steps run the same
//! way ([`engine::run_steps`]); a step that only has a meaning in a Log
//! Space's Terminal (`/bookmark`, `/clear`, `/help`) is skipped with a note.
//! Only Devices of the Connection Types the command names are offered; one
//! that asks before running asks "Run /name on prod-2?" in the result view
//! with why it asks and what runs (Run runs, Cancel runs nothing; Enter and
//! Esc too while its Run has the keyboard focus), every time it runs.

use super::*;
use crate::device::Device;
use crate::devices::{self, Conn};
use crate::commands::engine::{Sink, run_steps};
use crate::terminal::Kind;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// Where a run from a Commands tab is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Status {
    Connecting,
    Running,
    Done,
    /// Why, when it says more than its lines: `exit 1`.
    Failed(String),
    Stopped,
    /// Cancelled before it ran ("Run on", the values, or "Run /name on prod-2?").
    Cancelled,
}

/// What a run from a Commands tab printed: each line with its kind (`You`
/// is a step's command line, filled in), on which Device, where it is now.
#[derive(Clone, PartialEq, Debug)]
pub struct Run {
    pub dev: String,
    pub status: Status,
    pub lines: Vec<(Kind, String)>,
    /// Which run this is: what an older one prints is dropped.
    pub id: u64,
}

impl Run {
    pub fn running(&self) -> bool {
        matches!(self.status, Status::Connecting | Status::Running)
    }
    /// "running", "done · exit 0", "failed · exit 1".
    pub fn status_text(&self) -> String {
        match &self.status {
            Status::Connecting => format!("connecting to {}…", self.dev),
            Status::Running => "running…".to_string(),
            Status::Done => "done · exit 0".to_string(),
            Status::Failed(e) if e.is_empty() => "failed".to_string(),
            Status::Failed(e) => format!("failed · {e}"),
            Status::Stopped => "stopped".to_string(),
            Status::Cancelled => "did not run".to_string(),
        }
    }
    /// The lines as they show, one per line.
    pub fn text(&self) -> String {
        self.lines.iter().map(|(k, t)| if *k == Kind::You { format!("$ {t}") } else { crate::ansi::strip(t) }).collect::<Vec<_>>().join("\n")
    }
}

thread_local! {
    static IDS: Cell<u64> = const { Cell::new(0) };
}

fn next_id() -> u64 {
    IDS.with(|g| {
        g.set(g.get() + 1);
        g.get()
    })
}

/// How often a run waiting for its Device looks at the connection.
const POLL: Duration = Duration::from_millis(60);

/// The built-ins that only have a meaning in a Log Space's Terminal.
fn terminal_only(name: &str) -> bool {
    matches!(name, "bookmark" | "clear" | "help")
}

/// The Devices `c` can run on: those saved whose Connection Type can run
/// commands and is one of the command's types, within its Command Set's
/// "Runs on"; connected ones first.
/// `Err` says why there is none.
pub fn devices_for(w: Ws, c: &TermCmd) -> Result<Vec<Device>, String> {
    let set = w.term.loaded.with_untracked(|l| l.set_of(&c.from).cloned());
    let all = w.dev.list.get_untracked();
    if all.is_empty() {
        return Err("No Device to run on: add one in the Devices dock".to_string());
    }
    let mut v: Vec<Device> = all.iter().filter(|&d| d.supported() && c.runs_on_kind(d.kind) && set.as_ref().is_none_or(|s| s.runs_on(Some(d)))).cloned().collect();
    if v.is_empty() {
        // Types that cannot run commands: it runs nowhere, whatever is saved.
        if let Some(why) = c.nowhere_error() {
            return Err(why);
        }
        // The command's types say why when its Set alone would have found one.
        let by_set = all.iter().any(|d| d.supported() && d.kind.runs_commands() && set.as_ref().is_none_or(|s| s.runs_on(Some(d))));
        return Err(match set.filter(|s| !s.devices.is_empty()) {
            _ if by_set && !c.types.is_empty() => format!("/{} runs only on {} Devices: no such Device to run on", c.name, c.types_text()),
            Some(s) => format!("{} runs only on {}: no such Device to run on", s.label(), s.scope()),
            None if !c.types.is_empty() => format!("/{} runs only on {} Devices: no such Device to run on", c.name, c.types_text()),
            None => "No Device to run on: none of them can run commands".to_string(),
        });
    }
    let on = |d: &Device| w.dev.rt.with_untracked(|m| m.get(&d.name).is_some_and(|r| r.conn == Conn::On));
    v.sort_by_key(|d| !on(d));
    Ok(v)
}

fn draft(w: Ws, page: &str) -> Option<Draft> {
    w.cmds.drafts.with_untracked(|m| m.get(page).cloned())
}

fn set_draft(w: Ws, page: &str, f: impl FnOnce(&mut Draft)) {
    w.cmds.drafts.update(|m| {
        if let Some(d) = m.get_mut(page) {
            f(d);
        }
    });
}

/// The command of tab `page` as the files hold it now.
fn command(w: Ws, page: &str) -> Option<TermCmd> {
    let d = draft(w, page)?;
    match &d.file {
        None => model::builtins().into_iter().find(|c| c.name == d.name),
        Some(f) => sets(w).into_iter().find(|s| &s.file == f).and_then(|s| s.cmds.into_iter().find(|c| c.name == d.name)),
    }
}

/// Why `c` does not run from here, or `None`.
fn why_not_run(w: Ws, c: &TermCmd) -> Option<String> {
    let set = w.term.loaded.with_untracked(|l| l.set_of(&c.from).cloned());
    why_not(w, set.as_ref(), c).or_else(|| (c.from == Source::Built && terminal_only(&c.name)).then(|| format!("/{} works only in a Log Space's Terminal", c.name)))
}

/// A double click in the Commands dock (or a Shortcut where no Terminal
/// is): its Commands tab on the result view, and the Device asked each
/// time there is more than one. One that cannot run here says why and runs nothing.
pub fn run_in_tab(w: Ws, c: &TermCmd) {
    if let Some(y) = why_not_run(w, c) {
        return w.say(y);
    }
    edit(w, c);
    set_draft(w, &c.name, |d| d.view = CmdView::Result);
    choose(w, &c.name, true, false);
}

/// Run in the tab (its form's Run, or Run again with `again`): on the Device
/// chosen for this tab, asked only the first time.
pub fn run_here(w: Ws, page: &str, again: bool) {
    let Some(c) = command(w, page) else { return };
    if let Some(y) = why_not_run(w, &c) {
        return w.say(y);
    }
    set_draft(w, page, |d| d.view = CmdView::Result);
    choose(w, page, false, again);
}

/// The Device to run on: none says why; one runs at once; more are listed
/// (unless `ask` is off and the tab has one chosen).
fn choose(w: Ws, page: &str, ask: bool, again: bool) {
    let Some(c) = command(w, page) else { return };
    match devices_for(w, &c) {
        Err(e) => {
            set_draft(w, page, |d| {
                d.picking = None;
                d.asking = None;
                d.confirm = None;
            });
            let id = next_id();
            w.cmds.runs.update(|m| {
                m.insert(page.to_string(), Run { dev: String::new(), status: Status::Failed(String::new()), lines: vec![(Kind::Err, e)], id });
            });
        }
        Ok(v) => {
            let kept = draft(w, page).and_then(|d| d.dev).filter(|n| v.iter().any(|d| &d.name == n));
            let pick = if v.len() == 1 { Some(v[0].name.clone()) } else if ask { None } else { kept };
            match pick {
                Some(n) => picked(w, page, &n, again),
                None => set_draft(w, page, |d| {
                    d.picking = Some(true);
                    d.asking = None;
                    d.confirm = None;
                }),
            }
        }
    }
}

/// A click on the Device in the result view's first line: "Run on" lists
/// the Devices again; the one chosen is kept for the next run.
pub fn change_device(w: Ws, page: &str) {
    set_draft(w, page, |d| {
        d.picking = Some(false);
        d.asking = None;
        d.confirm = None;
    });
}

/// A Device chosen in "Run on" (or the only one): then the values it takes
/// are asked, or it runs.
pub fn picked(w: Ws, page: &str, dev: &str, again: bool) {
    let runs = draft(w, page).and_then(|d| d.picking).unwrap_or(true);
    set_draft(w, page, |d| {
        d.dev = Some(dev.to_string());
        d.picking = None;
    });
    if !runs {
        return;
    }
    let Some(c) = command(w, page) else { return };
    let last = draft(w, page).map(|d| d.last_args).unwrap_or_default();
    // Any value it takes is asked, `<needed>` or `[optional]`; Run again
    // uses the last ones (none, when all it takes may be left out). What the
    // Device fills itself (its Device Variables) is not asked.
    let spec = engine::spec_on(&c.args, w.dev.get(dev).as_ref());
    if !engine::arg_names(&spec).is_empty() {
        if again && (!last.is_empty() || !engine::needs_value(&spec)) {
            return go(w, page, last);
        }
        return set_draft(w, page, |d| d.asking = Some(last));
    }
    go(w, page, String::new());
}

/// Enter in the field that asks the values: it runs with them.
pub fn submit_args(w: Ws, page: &str, typed: &str) {
    let typed = typed.trim().to_string();
    set_draft(w, page, |d| {
        d.asking = None;
        d.last_args = typed.clone();
    });
    go(w, page, typed);
}

/// Runs with `args`, or first asks "Run /name on prod-2?" when the command
/// (or one its steps run) asks before running.
fn go(w: Ws, page: &str, args: String) {
    let asks = command(w, page).is_some_and(|c| c.ask || w.term.loaded.with_untracked(|l| l.asks(&c.name)));
    if asks {
        return set_draft(w, page, |d| d.confirm = Some(args));
    }
    launch(w, page, args);
}

/// Why "Run /deploy on prod-2?" is asked and what it runs, said under the
/// question (the Terminal's and a Commands tab's): "/deploy asks before
/// running · runs: systemctl restart api …" (the first shell step, filled
/// in for `dev`; "…" when more follow), "(via /restart)" when a command its
/// steps run is the one that asks.
pub(crate) fn why_asked(w: Ws, line: &str, dev: Option<&Device>) -> String {
    let name = line.trim_start().strip_prefix('/').and_then(|r| r.split_whitespace().next()).unwrap_or("");
    let mut s = format!("/{name} asks before running");
    if let Some(a) = w.term.loaded.with_untracked(|l| l.asker(name)).filter(|a| a != name) {
        s.push_str(&format!(" (via /{a})"));
    }
    let shells: Vec<String> = untracked(|| engine::steps_on(w, line, dev, 0))
        .map(|v| v.into_iter().filter_map(|s| if let engine::Step::Shell(c) = s { Some(c) } else { None }).collect())
        .unwrap_or_default();
    if let Some(first) = shells.first() {
        // One row: a script's first line only.
        let mut lines = first.lines();
        s.push_str(" · runs: ");
        s.push_str(lines.next().unwrap_or("").trim());
        if shells.len() > 1 || lines.next().is_some() {
            s.push_str(" …");
        }
    }
    s
}

/// Enter (or Run) on "Run /name on prod-2?": it runs.
pub fn confirmed(w: Ws, page: &str) {
    let Some(args) = draft(w, page).and_then(|d| d.confirm) else { return };
    set_draft(w, page, |d| d.confirm = None);
    launch(w, page, args);
}

/// Esc (or Cancel) on "Run on", on the values asked or on "Run /name on
/// prod-2?": nothing runs. When it was about to run, the result says "Did not
/// run /name", as the Terminal does (commands-review 14), instead of going
/// back to "Not run yet"; the lines of a run before stay above it.
pub fn cancel(w: Ws, page: &str) {
    let Some(d) = draft(w, page) else { return };
    // "Run on" from the Device in the first line only chooses: nothing was to run.
    let would_run = d.picking == Some(true) || d.asking.is_some() || d.confirm.is_some();
    set_draft(w, page, |d| {
        d.picking = None;
        d.asking = None;
        d.confirm = None;
    });
    if !would_run {
        return;
    }
    let note = (Kind::Note, format!("Did not run /{}", d.name));
    w.cmds.runs.update(|m| match m.get_mut(page) {
        Some(r) => {
            r.lines.push(note);
            if !r.running() {
                r.status = Status::Cancelled;
            }
        }
        None => {
            m.insert(page.to_string(), Run { dev: d.dev.clone().unwrap_or_default(), status: Status::Cancelled, lines: vec![note], id: next_id() });
        }
    });
}

/// The run `id` of tab `page` is still the one wanted.
fn current(w: Ws, page: &str, id: u64) -> bool {
    w.cmds.runs.with_untracked(|m| m.get(page).is_some_and(|r| r.id == id && r.running()))
}

fn update_run(w: Ws, page: &str, id: u64, f: impl FnOnce(&mut Run)) {
    w.cmds.runs.update(|m| {
        if let Some(r) = m.get_mut(page).filter(|r| r.id == id) {
            f(r);
        }
    });
}

fn fail(w: Ws, page: &str, id: u64, why: String) {
    update_run(w, page, id, |r| {
        r.lines.push((Kind::Err, why));
        r.status = Status::Failed(String::new());
    });
}

/// Runs the command of tab `page` with `args` on its Device, connecting to it first.
/// A value it needs left out: says which, and nothing runs (no connection).
fn launch(w: Ws, page: &str, args: String) {
    let Some(dn) = draft(w, page).and_then(|d| d.dev) else { return };
    let on_dev = w.dev.get(&dn);
    let refused = command(w, page).and_then(|c| engine::missing_value(&c.name, &engine::spec_on(&c.args, on_dev.as_ref()), &args).or_else(|| engine::extra_words(&c.name, &c.args, on_dev.as_ref(), &args, &c.run)));
    if let Some(why) = refused {
        let id = next_id();
        w.cmds.runs.update(|m| {
            m.insert(page.to_string(), Run { dev: dn.clone(), status: Status::Failed(String::new()), lines: vec![(Kind::Err, why)], id });
        });
        return;
    }
    let Some(d) = w.dev.get(&dn) else { return };
    let id = next_id();
    let rt = w.dev.rt_of(&dn);
    let on = w.dev.rt.with_untracked(|m| m.get(&dn).is_some_and(|r| r.conn == Conn::On));
    w.cmds.runs.update(|m| {
        m.insert(page.to_string(), Run { dev: dn.clone(), status: if on { Status::Running } else { Status::Connecting }, lines: Vec::new(), id });
    });
    if on {
        return steps(w, page.to_string(), id, d, args);
    }
    let tab = w.pages.with_untracked(|v| v.contains(&Page::Device(dn.clone())));
    if rt.conn != Conn::Connecting {
        devices::connect_quiet(w, &dn);
        if !tab {
            set_draft(w, page, |x| {
                if !x.opened.contains(&dn) {
                    x.opened.push(dn.clone());
                }
            });
        }
    }
    wait(w, page.to_string(), id, d, args, rt.retries);
}

/// Waits for the Device to be connected, then runs; a connection that
/// fails (or is cancelled) runs nothing and says why.
fn wait(w: Ws, page: String, id: u64, d: Device, args: String, retries: u32) {
    w.root.run(|| {
        set_timeout(POLL, move || {
            if !current(w, &page, id) {
                return;
            }
            let rt = w.dev.rt_of(&d.name);
            match rt.conn {
                Conn::On => {
                    update_run(w, &page, id, |r| r.status = Status::Running);
                    steps(w, page, id, d, args);
                }
                Conn::Off => fail(w, &page, id, format!("Could not connect to {}: {}", d.name, if rt.error.is_empty() { "cancelled" } else { rt.error.as_str() })),
                Conn::Lost if rt.retries > retries => fail(w, &page, id, format!("Could not connect to {}: {}", d.name, rt.error)),
                _ => wait(w, page, id, d, args, retries),
            }
        });
    });
}

/// The result view of a Commands tab, as a place the steps print into.
struct TabSink {
    w: Ws,
    page: String,
    id: u64,
}

impl Sink for TabSink {
    fn say(&self, kind: Kind, text: String) {
        // "runs df -h" is the step's command line.
        let line = match (kind, text.strip_prefix("runs ")) {
            (Kind::Note, Some(cmd)) => (Kind::You, cmd.to_string()),
            _ => (kind, text),
        };
        update_run(self.w, &self.page, self.id, |r| r.lines.push(line));
    }
    fn built(&self, name: &str, _args: &str) {
        self.say(Kind::Note, format!("Skipped /{name}: only in a Log Space's Terminal"));
    }
    fn live(&self) -> bool {
        current(self.w, &self.page, self.id)
    }
}

/// Runs the steps of `/name args` on `d` (connected), into the result view.
fn steps(w: Ws, page: String, id: u64, d: Device, args: String) {
    let Some(c) = command(w, &page) else { return fail(w, &page, id, "This command is gone from its file".to_string()) };
    let line = if args.is_empty() { format!("/{}", c.name) } else { format!("/{} {args}", c.name) };
    let steps = match engine::steps_on(w, &line, Some(&d), 0) {
        Ok(s) => s,
        Err(e) => return fail(w, &page, id, e),
    };
    let sink = Rc::new(TabSink { w, page: page.clone(), id });
    w.root.run(|| {
        spawn(async move {
            let device = d.name.clone();
            let (ok, _) = run_steps(steps, Some(d), sink).await;
            log::info!("command /{} on {device} {}", c.name, if ok { "done" } else { "failed" });
            update_run(w, &page, id, |r| {
                if !r.running() {
                    return;
                }
                r.status = if ok {
                    Status::Done
                } else {
                    let exit = r.lines.iter().rev().find(|(k, t)| *k == Kind::Err && t.starts_with("exit ")).map(|(_, t)| t.clone());
                    Status::Failed(exit.unwrap_or_default())
                };
            });
        })
    });
}

/// Stop: what it prints from now on is dropped and no step follows; a
/// connection this tab was making is cancelled.
pub fn stop(w: Ws, page: &str) {
    let Some(r) = w.cmds.runs.with_untracked(|m| m.get(page).cloned()).filter(Run::running) else { return };
    if r.status == Status::Connecting && draft(w, page).is_some_and(|d| d.opened.contains(&r.dev)) {
        let_go(w, page, &r.dev);
    }
    w.cmds.runs.update(|m| {
        if let Some(x) = m.get_mut(page) {
            x.status = Status::Stopped;
            x.id = next_id();
        }
    });
}

/// The tab no longer needs `dev`: its connection ends unless another
/// Commands tab that connected it is open, or its tab or a Live Log Space uses it.
fn let_go(w: Ws, page: &str, dev: &str) {
    set_draft(w, page, |d| d.opened.retain(|x| x != dev));
    let others = w.pages.with_untracked(|v| {
        v.iter().any(|p| match p {
            Page::Command(n) if n != page => draft(w, n).is_some_and(|d| d.opened.iter().any(|x| x == dev)),
            _ => false,
        })
    });
    if !others {
        devices::release_quiet(w, dev);
    }
}

/// Whether a Commands tab still open connected `dev`: it lets it go when it closes.
pub fn holds(w: Ws, dev: &str) -> bool {
    w.pages.with_untracked(|v| v.iter().any(|p| matches!(p, Page::Command(n) if draft(w, n).is_some_and(|d| d.opened.iter().any(|x| x == dev)))))
}

/// The Commands tab `page` closed: its run stops, the Devices it connected are let go.
pub fn closed(w: Ws, page: &str) {
    w.cmds.runs.update(|m| {
        if let Some(r) = m.get_mut(page).filter(|r| r.running()) {
            r.status = Status::Stopped;
            r.id = next_id();
        }
    });
    for dev in draft(w, page).map(|d| d.opened).unwrap_or_default() {
        let_go(w, page, &dev);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_says_where_it_is() {
        let mut r = Run { dev: "prod-2".into(), status: Status::Connecting, lines: vec![(Kind::You, "df -h".into()), (Kind::Out, "/dev/sda1 40%".into())], id: 1 };
        assert!(r.running());
        assert_eq!(r.status_text(), "connecting to prod-2…");
        r.status = Status::Failed("exit 1".into());
        assert_eq!(r.status_text(), "failed · exit 1");
        assert!(!r.running());
        assert_eq!(r.text(), "$ df -h\n/dev/sda1 40%");
        assert!(terminal_only("bookmark") && terminal_only("clear") && !terminal_only("launch"));
    }
}
