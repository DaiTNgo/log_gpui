//! Devices in the UI: the Devices panel of the left dock ([`dock`]), and the
//! Device tab ([`tab`]): its Shell in the middle, its right dock with Files
//! and Transfers ([`files`]), its own status bar ([`tab::status_bar`]) and
//! Device Settings ([`settings`]).
//!
//! [`Devs`] holds the signals (one field of `Ws`); [`Rt`] is what each open
//! Device is doing (connection, folder, ticks, transfers). What cannot sit
//! in a signal (reply channels, the Shell's input, its output so far, the
//! Terminal) is in a thread-local [`Side`] per Device.

pub mod adb_tab;
pub mod add_dialog;
pub mod browser;
pub mod cmds;
pub mod dock;
pub mod edit;
pub mod files;
pub mod files_view;
mod form_index;
mod jump_new;
pub mod settings;
mod ssh_fill;
pub mod tab;
pub mod xfer;

use crate::device::{self, ConnEvent, Device, FileEntry, Kind, ShellIn, Store};
use crate::file::fmt_clock;
use crate::state::{Page, Ws};
use nsh_base::{Terminal, TerminalApi};
use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// Where a Device's connection is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Conn {
    #[default]
    Off,
    Connecting,
    On,
    /// Lost: retrying by itself (unless the Device asks questions when signing in).
    Lost,
}

/// What the middle of a Device tab shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    Shell,
    Settings,
}

/// A panel of the Device tab's right dock.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DPanel {
    #[default]
    Files,
    Transfers,
}

/// A line the form of a Device says about a refusal ("Enter an address").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormError {
    /// The form it is said for: a saved Device's name, or `settings::ADDING`.
    pub key: String,
    pub text: String,
    /// The id of the field it is about, which is outlined in the error color.
    pub field: Option<&'static str>,
}

/// An upload or a download: one file, or a folder's files together.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Transfer {
    pub id: u64,
    pub up: bool,
    /// `build.tar.gz → prod-2:/var/log/api/`
    pub what: String,
    pub done: u64,
    pub total: u64,
    pub finished: bool,
    pub error: Option<String>,
    /// Where a download was saved.
    pub saved: Option<PathBuf>,
    /// When it started (ms since the epoch): its speed.
    pub started_ms: u64,
    /// A folder: its files ended so far, and how many it has.
    pub files: Option<(usize, usize)>,
    /// A folder: its files that failed.
    pub failed: usize,
    /// Its turn has not come yet ("Files copied at once" run at once).
    pub waiting: bool,
    pub cancelled: bool,
    /// An Edit… in progress (`edit`): a row that stays while the file is edited,
    /// with Stop instead of Cancel; `what` is "Editing config.yaml · saved 14:02".
    pub editing: bool,
    /// An Install APK… (ADB): `what` is "Install shop.apk"; it ends "Installed" or the device's reason.
    pub install: bool,
    /// An Editing row's state line (empty: its saves are uploaded as they come).
    pub note: String,
}


impl Transfer {
    /// Copying now or waiting its turn: an Editing row only waits for saves.
    pub fn running(&self) -> bool {
        !self.finished && !self.editing
    }
    /// Bytes a second so far, once it has run a moment.
    pub fn speed(&self, now_ms: u64) -> Option<u64> {
        let ms = now_ms.saturating_sub(self.started_ms);
        (ms >= 500 && self.done > 0).then(|| self.done * 1000 / ms)
    }

    pub fn pct(&self) -> u64 {
        if self.finished && self.error.is_none() && !self.cancelled {
            100
        } else if self.total == 0 {
            // A folder of empty files: by its files.
            self.files.map_or(0, |(d, n)| if n == 0 { 0 } else { (d * 100 / n) as u64 })
        } else {
            (self.done * 100 / self.total).min(100)
        }
    }
}

/// A question the Device asks while signing in.
#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub title: String,
    pub prompts: Vec<(String, bool)>,
}

/// What a name typed on a row of Files makes.
#[derive(Clone, PartialEq, Debug)]
pub enum EditKind {
    /// Rename the file or folder at this full path (a folder's without `/`).
    Rename(String),
    NewFolder,
    NewFile,
}

/// A name being typed on a row of Files: why the last try was refused, and
/// whether one is being made now.
#[derive(Clone, PartialEq, Debug)]
pub struct Edit {
    pub kind: EditKind,
    pub error: Option<String>,
    pub busy: bool,
}

/// What one Device is doing.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Rt {
    pub conn: Conn,
    pub steps: Vec<String>,
    pub ask: Option<Ask>,
    pub answer: String,
    /// A host key never seen, waiting for Trust.
    pub host_key: Option<String>,
    /// The tab shows its Shell from the start of a connection: the steps,
    /// the questions and why it failed are printed there, as `ssh` does,
    /// and answers are typed there.
    pub log: bool,
    /// Why the last connection failed.
    pub error: String,
    pub latency: Option<u64>,
    pub lost_at: String,
    pub retries: u32,
    pub view: View,
    /// The right dock shows (else the Shell takes the whole tab).
    pub dock: bool,
    pub panel: DPanel,
    /// The Files path: a folder (ending in `/`), a file or a glob.
    pub path: String,
    /// The folder listed, and what it holds (or why not).
    pub dir: String,
    pub entries: Option<Result<Vec<FileEntry>, String>>,
    /// Full paths ticked.
    pub ticks: Vec<String>,
    /// The Logcat row of an ADB Device's Files is ticked (it has no path: it is not in `ticks`).
    pub logcat_tick: bool,
    /// The file whose menu is open (its full path, a folder's without `/`).
    pub menu: Option<String>,
    /// Where that menu opens: at the pointer (a right click), else under the row's ⋯.
    pub menu_at: Option<Point<Points>>,
    /// The menu of the folder shown (a right click on the list's empty space), at the pointer.
    pub dir_menu: Option<Point<Points>>,
    /// The quick Filter: Some while its field shows.
    pub filter: Option<String>,
    /// The row the keys move (a full path), and where a Shift-click range starts.
    pub cursor: Option<String>,
    pub anchor: Option<String>,
    /// Files whose name is taken where they go, asked about one by one.
    pub clashes: Vec<xfer::ClashItem>,
    /// A recursive Delete running: (done, of).
    pub deleting: Option<(usize, usize)>,
    /// Delete… asks about these (`(full path, is folder)`).
    pub asking: Option<Vec<(String, bool)>>,
    /// A name typed on a row of the list: a new name, or a new folder's or file's.
    pub edit: Option<Edit>,
    /// The folders shown before, and those Back left (this run of the app only).
    pub back: Vec<String>,
    pub fwd: Vec<String>,
    /// The folder just left: selected once the folder listed holds it.
    pub left: Option<String>,
    /// Folders "Follow logs in it" waits on: no `.log` file in them yet.
    pub waiting_logs: Vec<String>,
    /// Files are dragged over the list.
    pub dropping: bool,
    /// Files follows the Shell's folder.
    pub follow_cwd: bool,
    pub transfers: Vec<Transfer>,
    /// What Edit… asks, oldest first: a file changed on the Device, changes not uploaded.
    pub edit_asks: Vec<edit::EditAsk>,
    /// A file too big to Edit, asked about: (its full path, its size).
    pub big: Option<(String, u64)>,
    /// The Shell's right-click menu.
    pub shell_menu: bool,
    /// The Shell ended (exit): New Shell starts another.
    pub shell_ended: bool,
    /// The Shell's folder when last asked: Files moves when it changes.
    pub shell_cwd: Option<String>,
    /// A Device Browser: the tabs its hub lists, what is ticked and typed.
    pub browser: browser::BrowserRt,
    /// An ADB Device: its Logcat and command as chosen in its tab.
    pub adb: adb_tab::AdbRt,
}

impl Rt {
    fn new(d: &Device) -> Self {
        let home = d.home();
        Rt { dock: true, path: home.clone(), dir: home, follow_cwd: true, ..Rt::default() }
    }
    pub fn running(&self) -> usize {
        self.transfers.iter().filter(|t| t.running()).count()
    }
}

/// What a Device holds that cannot sit in a signal.
#[derive(Default)]
struct Side {
    ask_reply: Option<oneshot::Sender<Option<Vec<String>>>>,
    key_reply: Option<oneshot::Sender<bool>>,
    shell: Option<mpsc::UnboundedSender<ShellIn>>,
    pid: Option<Arc<AtomicU32>>,
    /// Which Shell is current: output of an older one is dropped.
    shell_gen: u64,
    /// The Shell's output so far, written again into a new Terminal (the tab was closed and opened).
    transcript: Vec<u8>,
    term: Option<ComponentRef<Terminal>>,
    /// The tab was closed (or Cancel pressed): a Shell that ends is not a lost connection.
    leaving: bool,
    /// Which connect is current: events of an older one are not shown.
    conn_gen: u64,
    /// The Files path field has the focus. Kept here, not in the panel: the
    /// panel is built again while the field keeps its focus.
    path_focus: bool,
    /// Letters typed in the list to go to a name, and when the last came.
    typed: (String, u64),
    /// What is typed in the name field of a row (Rename, New), and the name
    /// last refused: the field is made again with it, and losing the focus
    /// does not try it again.
    edit_text: String,
    edit_failed: Option<String>,
    /// The open dialog's main button and its Cancel: Enter and Esc.
    dialog: Option<(std::rc::Rc<dyn Fn()>, std::rc::Rc<dyn Fn()>)>,
    /// When a row was last pressed: the list's empty space does not take that press too.
    row_press_ms: u64,
    /// The height of the Files list's viewport, as last laid out: a page of PageUp and PageDown.
    list_h: f32,
}

/// The Files list of `name` was laid out `h` high.
pub(crate) fn set_list_height(name: &str, h: f32) {
    side(name, |s| s.list_h = h);
}

/// The open dialog of `name` (Delete?, a name taken): what
/// Enter and Esc do while it shows.
pub(crate) fn set_dialog(name: &str, ok: impl Fn() + 'static, cancel: impl Fn() + 'static) {
    side(name, |s| s.dialog = Some((std::rc::Rc::new(ok), std::rc::Rc::new(cancel))));
}

/// The typed name of the row being edited.
pub(crate) fn edit_text(name: &str) -> String {
    side(name, |s| s.edit_text.clone())
}

pub(crate) fn set_edit_text(name: &str, t: &str) {
    side(name, |s| s.edit_text = t.to_string());
}

thread_local! {
    static SIDE: RefCell<HashMap<String, Side>> = RefCell::new(HashMap::new());
}

/// The Files list of `name` was the last thing pressed (`on`), or a press
/// in its Shell or a field ended that: the list's keys act only then.
pub(crate) fn set_list_focus(devs: Devs, name: &str, on: bool) {
    let now = devs.list_on.with_untracked(|o| o.as_deref() == Some(name));
    if on && !now {
        devs.list_on.set(Some(name.to_string()));
    } else if !on && now {
        devs.list_on.set(None);
    }
}

pub(crate) fn list_focus(devs: Devs, name: &str) -> bool {
    devs.list_on.with_untracked(|o| o.as_deref() == Some(name))
}

pub(crate) fn set_path_focus(name: &str, on: bool) {
    side(name, |s| s.path_focus = on);
}

pub(crate) fn path_focus(name: &str) -> bool {
    side(name, |s| s.path_focus)
}

fn side<R>(name: &str, f: impl FnOnce(&mut Side) -> R) -> R {
    SIDE.with(|s| f(s.borrow_mut().entry(name.to_string()).or_default()))
}

/// The most of a Shell's output kept for a Terminal made again.
const TRANSCRIPT_MAX: usize = 256 * 1024;

/// The Add Device dialog while it shows: the Device its form started as (the empty SSH one, or
/// the copy Duplicate offers), so "changed" is a draft that differs from it.
#[derive(Clone, PartialEq)]
pub struct Adding {
    pub seed: Device,
    /// The Device being duplicated: the copy keeps its Server settings the form does not show.
    pub from: Option<String>,
}

/// Every signal of the Devices: one field of `Ws`.
#[derive(Clone, Copy)]
pub struct Devs {
    /// Saved Devices, sorted by name.
    pub list: Signal<Vec<Device>>,
    /// The dock's filter.
    pub q: Signal<String>,
    pub rt: Signal<BTreeMap<String, Rt>>,
    /// Quick Connect's field in the dock: `None` while closed.
    pub quick: Signal<Option<String>>,
    /// Device Settings forms being edited, by the Device's saved name.
    pub drafts: Signal<BTreeMap<String, Device>>,
    pub next_transfer: Signal<u64>,
    /// How Files sorts a listing and which columns it shows, for every Device.
    pub fview: Signal<files_view::FilesView>,
    /// The Device whose row in the dock asks "Delete …?" (its menu's Delete Device…).
    pub deleting: Signal<Option<String>>,
    /// The form whose Jump Server menu is open (a saved Device's name, or `settings::ADDING`).
    pub route_menu: Signal<Option<String>>,
    /// The form whose "New Jump Server" panel is open (see `jump_new`).
    pub jump_new: Signal<Option<String>>,
    /// The Add Device dialog: `Some` while it shows. Its draft is `drafts[settings::ADDING]`;
    /// nothing of it is in `list` or in the files until Add.
    pub adding: Signal<Option<Adding>>,
    /// Why the last Save (Device Settings), Add (the dialog) or Test failed; an edit of that
    /// draft clears it.
    pub form_error: Signal<Option<FormError>>,
    /// The Device just added: its row in the dock shows an accent for a moment.
    pub just_added: Signal<Option<String>>,
    /// The "Follow output of a program…" card of This Computer's row (`this_computer`).
    pub prog: crate::this_computer::Prog,
    /// The "Follow a browser…" card (`follow_browser`).
    pub fb: crate::follow_browser::Fb,
    /// The Device whose Files list was the last thing pressed: its keys act.
    pub list_on: Signal<Option<String>>,
}

impl Devs {
    pub fn new() -> Self {
        Devs {
            list: signal(Store::load().devices()),
            q: signal(String::new()),
            rt: signal(BTreeMap::new()),
            quick: signal(None),
            drafts: signal(BTreeMap::new()),
            next_transfer: signal(1),
            fview: signal(files_view::FilesView::load()),
            deleting: signal(None),
            route_menu: signal(None),
            jump_new: signal(None),
            adding: signal(None),
            form_error: signal(None),
            just_added: signal(None),
            prog: crate::this_computer::Prog::new(),
            fb: crate::follow_browser::Fb::new(),
            list_on: signal(None),
        }
    }

    pub fn reload(self) {
        self.list.set(Store::load().devices());
    }

    pub fn get(self, name: &str) -> Option<Device> {
        self.list.with(|l| l.iter().find(|d| d.name == name).cloned())
    }

    /// What `name` is doing (a fresh one for a Device never opened).
    pub fn rt_of(self, name: &str) -> Rt {
        self.rt.with(|m| m.get(name).cloned()).or_else(|| self.get(name).map(|d| Rt::new(&d))).unwrap_or_default()
    }

    /// `f` of what `name` is doing, read in place: the Device's `Rt` is not cloned (its listing
    /// and transfers are not), so a condition or a memo that needs a field or two takes only those.
    /// Subscribes to the whole map all the same: put it in a `computed` to wake only on a change.
    pub fn rt_with<R>(self, name: &str, f: impl FnOnce(&Rt) -> R) -> R {
        let mut f = Some(f);
        let found = self.rt.with(|m| m.get(name).map(|r| (f.take().expect("taken once"))(r)));
        found.unwrap_or_else(|| (f.take().expect("not taken when absent"))(&self.get(name).map(|d| Rt::new(&d)).unwrap_or_default()))
    }

    pub fn update(self, name: &str, f: impl FnOnce(&mut Rt)) {
        let d = self.get(name);
        self.rt.update(|m| {
            let rt = m.entry(name.to_string()).or_insert_with(|| d.as_ref().map(Rt::new).unwrap_or_default());
            f(rt);
        });
    }
}

impl Default for Devs {
    fn default() -> Self {
        Self::new()
    }
}

/// The Device of the shown tab.
pub fn shown(w: Ws) -> Option<String> {
    w.shown_dev.get()
}

/// A click on a Device in the dock: its tab, on Device Settings. Nothing connects.
pub fn open_settings(w: Ws, name: &str) {
    if w.dev.get(name).is_none() {
        return;
    }
    w.dev.update(name, |rt| rt.view = View::Settings);
    w.show_page(Page::Device(name.to_string()));
}

/// A double click on a Device in the dock (and Quick Connect): its tab, on
/// the Shell, connecting it when it is not connected (or lost: now, not later).
pub fn open(w: Ws, name: &str) {
    let Some(d) = w.dev.get(name) else { return };
    w.dev.update(name, |rt| rt.view = View::Shell);
    w.show_page(Page::Device(name.to_string()));
    match w.dev.rt_of(name).conn {
        Conn::Off | Conn::Lost if d.supported() => connect(w, name),
        // Connected for a Terminal Command (no Shell then): its Files and Shell now.
        Conn::On if d.kind.has_shell() && !side(name, |s| s.shell.is_some()) => {
            let path = w.dev.rt_of(name).path;
            list(w, name, &path);
            start_shell(w, name);
        }
        _ => {}
    }
}

/// Connects, then lists Files and starts a Shell.
pub fn connect(w: Ws, name: &str) {
    connect_with(w, name, true);
}

/// Connects without a Shell or Files: to run a Terminal Command from its
/// Commands tab. The Device's tab does not open; its questions are asked
/// where the command runs (they are in the Device's [`Rt`]).
pub fn connect_quiet(w: Ws, name: &str) {
    connect_with(w, name, false);
}

fn connect_with(w: Ws, name: &str, shell: bool) {
    let Some(d) = w.dev.get(name) else { return };
    if !d.supported() {
        return;
    }
    let was_lost = w.dev.rt_of(name).conn == Conn::Lost;
    crate::activity::record("live-connect", format!("a device (shell: {shell}, after a lost connection: {was_lost})"));
    let generation = begin_connecting(w, name, shell, was_lost);
    // A browser has no sign-in, Shell or Files: its hub is the connection.
    if d.kind == Kind::Browser {
        browser::connect(w, &d, generation, was_lost);
        return;
    }
    let (tx, mut rx) = mpsc::unbounded_channel();
    device::remote().connect(&d, tx);
    let name = name.to_string();
    w.root.run(|| {
        spawn(async move {
            while let Some(ev) = rx.recv().await {
                // The tab was closed or Cancel pressed meanwhile: questions
                // are answered Cancel, and a connection made all the same ends.
                let done = if side(&name, |s| s.leaving || s.conn_gen != generation) { stale_event(w, &name, ev) } else { conn_event(w, &name, ev, shell, was_lost) };
                if done {
                    return;
                }
            }
        })
    });
}

/// The Device's state as a connection starts (a Lost one keeps showing
/// Lost while it reconnects); the connection's generation.
fn begin_connecting(w: Ws, name: &str, shell: bool, was_lost: bool) -> u64 {
    w.dev.update(name, |rt| {
        if !was_lost {
            rt.conn = Conn::Connecting;
            if shell {
                rt.log = true;
            }
        }
        rt.steps.clear();
        rt.ask = None;
        rt.host_key = None;
        rt.error.clear();
    });
    let generation = side(name, |s| {
        s.leaving = false;
        s.conn_gen += 1;
        s.conn_gen
    });
    if !was_lost {
        // A new connection: its Shell starts over with what connecting prints.
        side(name, |s| s.transcript.clear());
        if let Some(api) = term_api(name) {
            api.reset();
        }
        say(name, &format!("Connecting to {name}…"));
    }
    generation
}

/// An event of a connection no longer wanted: questions are answered
/// Cancel, and one made all the same ends. True: nothing more comes.
fn stale_event(w: Ws, name: &str, ev: ConnEvent) -> bool {
    match ev {
        ConnEvent::Ask { reply, .. } => {
            let _ = reply.send(None);
        }
        ConnEvent::HostKey { reply, .. } => {
            let _ = reply.send(false);
        }
        ConnEvent::Ready(_) => {
            release(w, name);
            return true;
        }
        ConnEvent::Failed(_) => return true,
        ConnEvent::Step(_) => {}
    }
    false
}

/// An event of the connection: a step, a question, a host key to trust,
/// connected or failed. True: the connection is made or failed.
fn conn_event(w: Ws, name: &str, ev: ConnEvent, shell: bool, was_lost: bool) -> bool {
    let devs = w.dev;
    match ev {
        ConnEvent::Step(t) => {
            if !was_lost {
                say(name, &format!("\x1b[90m{t}\x1b[0m"));
            }
            devs.update(name, |rt| rt.steps.push(t));
            false
        }
        ConnEvent::Ask { title, prompts, reply } => {
            side(name, |s| s.ask_reply = Some(reply));
            let p0 = prompts.first().map(|p| p.0.clone()).unwrap_or_else(|| "Answer".into());
            if !title.is_empty() {
                say(name, &title);
            }
            write_term(name, format!("\x1b[1m{p0}:\x1b[0m ").as_bytes());
            focus_term(name);
            devs.update(name, |rt| {
                rt.conn = Conn::Connecting;
                rt.ask = Some(Ask { title, prompts });
                rt.answer.clear();
            });
            false
        }
        ConnEvent::HostKey { fingerprint, reply } => {
            side(name, |s| s.key_reply = Some(reply));
            say(name, &format!("The key of {name} has not been seen before:"));
            say(name, &format!("  {fingerprint}"));
            write_term(name, b"\x1b[1mTrust it and connect? (yes/no):\x1b[0m ");
            focus_term(name);
            devs.update(name, |rt| {
                rt.conn = Conn::Connecting;
                rt.host_key = Some(fingerprint);
            });
            false
        }
        ConnEvent::Ready(ms) => {
            connected(w, name, ms, shell, was_lost);
            true
        }
        ConnEvent::Failed(e) => {
            log::warn!("connect failed: Device {name}: {e}");
            if devs.rt_of(name).conn == Conn::Lost {
                devs.update(name, |rt| {
                    rt.retries += 1;
                    rt.error = e;
                });
                retry_later(w, name);
            } else {
                say(name, &format!("\x1b[31mCould not connect: {e}\x1b[0m"));
                say(name, "Press Enter to try again.");
                devs.update(name, |rt| {
                    rt.conn = Conn::Off;
                    rt.ask = None;
                    rt.host_key = None;
                    rt.error = e;
                });
            }
            true
        }
    }
}

/// Connected: Files and the Shell, unless quiet (and the Device's tab not open).
fn connected(w: Ws, name: &str, ms: Option<u64>, shell: bool, was_lost: bool) {
    let devs = w.dev;
    let latency = ms.map_or(String::new(), |ms| format!(" ({ms} ms)"));
    log::info!("device {name}: {}{latency}", if was_lost { "reconnected" } else { "connected" });
    if !was_lost {
        say(name, "\x1b[32mConnected.\x1b[0m");
    }
    devs.update(name, |rt| {
        rt.conn = Conn::On;
        rt.latency = ms;
        rt.ask = None;
        rt.host_key = None;
        rt.retries = 0;
        rt.lost_at.clear();
    });
    // A Device whose connection is lost on its own (ADB: the device left
    // adb's list) says so; an SSH one is lost when its Shell ends.
    if let Some(d) = devs.get(name) {
        if let Some(gone) = device::remote().lost_signal(&d) {
            let n = name.to_string();
            w.root.run(|| {
                spawn(async move {
                    gone.await;
                    lost(w, &n);
                })
            });
        }
        // No Shell and no Files (Serial, Telnet): nothing more to start.
        if !d.kind.has_shell() {
            return;
        }
        // ADB: the apps of the device, for the App field of the Logcat row in its Files.
        if d.kind == Kind::Adb {
            adb_tab::seed(w, &d);
        }
    }
    // Quiet, unless the Device's tab opened meanwhile.
    if !shell && !w.pages.with_untracked(|v| v.contains(&Page::Device(name.to_string()))) {
        return;
    }
    let path = devs.rt_of(name).path;
    list(w, name, &path);
    let has_shell = side(name, |s| s.shell.is_some());
    if !has_shell || was_lost {
        start_shell(w, name);
    }
}

/// Answers the Device's question (`None`: Cancel).
pub fn answer(w: Ws, name: &str, values: Option<Vec<String>>) {
    let cancel = values.is_none();
    if let Some(r) = side(name, |s| s.ask_reply.take()) {
        let _ = r.send(values);
    }
    w.dev.update(name, |rt| {
        rt.ask = None;
        rt.answer.clear();
        if !cancel {
            rt.steps.push("Answered".to_string());
        }
    });
}

pub fn trust(w: Ws, name: &str, ok: bool) {
    if let Some(r) = side(name, |s| s.key_reply.take()) {
        let _ = r.send(ok);
    }
    w.dev.update(name, |rt| {
        rt.host_key = None;
        if ok {
            rt.steps.push("Trusted the host key".to_string());
        }
    });
}

/// Cancels connecting (or ends the connection): the Shell ends, Files
/// empties, a question asked is answered Cancel. What else reads the Device
/// keeps the connection (see [`release`]).
pub fn disconnect(w: Ws, name: &str) {
    if w.dev.rt.with_untracked(|m| m.get(name).is_some_and(|r| r.conn != Conn::Off)) {
        log::info!("device {name}: disconnected");
    }
    // Files being edited stop being watched; what was not uploaded is kept.
    edit::end_device(w, name);
    let (shell, ask, key) = side(name, |s| {
        s.leaving = true;
        s.pid = None;
        s.shell_gen += 1;
        s.conn_gen += 1;
        (s.shell.take(), s.ask_reply.take(), s.key_reply.take())
    });
    if let Some(sh) = shell {
        let _ = sh.send(ShellIn::Close);
    }
    if let Some(a) = ask {
        let _ = a.send(None);
    }
    if let Some(k) = key {
        let _ = k.send(false);
    }
    if w.dev.get(name).is_some() {
        w.dev.update(name, |rt| {
            rt.conn = Conn::Off;
            rt.ask = None;
            rt.host_key = None;
            rt.log = false;
            rt.steps.clear();
            rt.retries = 0;
            rt.entries = None;
            rt.menu = None;
            rt.shell_ended = false;
            rt.shell_menu = false;
            rt.browser.state = None;
            rt.browser.ticks.clear();
        });
    }
    release(w, name);
}

/// The Device's tab was closed: that is its disconnect. The Shell, Files,
/// questions waiting and the Shell's output all go; opened again, the tab
/// starts afresh (on its Settings, or connecting on a double click).
pub fn tab_closed(w: Ws, name: &str) {
    disconnect(w, name);
    // `leaving` and the generations stay: a connect or Shell still under way is dropped.
    side(name, |s| {
        s.transcript.clear();
        s.term = None;
        s.path_focus = false;
    });
    w.dev.rt.update(|m| {
        m.remove(name);
    });
    w.dev.drafts.update(|m| {
        m.remove(name);
    });
}

/// Whether a Live Log Space uses the Device: one reading it, or an open
/// tab of one that reads nothing now (a Warm or Dormant Tab, rule 44).
fn followed(w: Ws, name: &str) -> bool {
    crate::live::uses_device(w, name)
}

/// Ends the connection to the Device unless something still uses it: its
/// tab while connected, or a Live Log Space reading it (which then keeps the
/// connection until it is closed; it shares it with the tab). Called when
/// the tab disconnects or closes, and when a Live Log Space closes.
pub fn release(w: Ws, name: &str) {
    let tab_on = w.pages.with_untracked(|v| v.contains(&Page::Device(name.to_string()))) && w.dev.rt.with_untracked(|m| m.get(name).is_some_and(|r| r.conn != Conn::Off));
    if tab_on || followed(w, name) {
        return;
    }
    crate::activity::record("live-disconnect", "a device".to_string());
    let Some(d) = w.dev.get(name) else { return };
    // A browser's connection is its hub: it ends with the Device's.
    if d.kind == Kind::Browser {
        browser::drop_hub(name);
        return;
    }
    let _ = blocking(move || device::remote().disconnect(&d));
}

/// A Commands tab that connected `name` to run a command closed: the
/// connection ends unless the Device's tab or a Live Log Space uses it.
/// While a Reload reads from it, the last Reload lets it go instead.
pub fn release_quiet(w: Ws, name: &str) {
    if w.pages.with_untracked(|v| v.contains(&Page::Device(name.to_string()))) || followed(w, name) {
        return;
    }
    let reloading = RELOADS.with(|r| match r.borrow_mut().get_mut(name) {
        Some(h) if h.reloads > 0 => {
            h.let_go = true;
            true
        }
        _ => false,
    });
    if reloading {
        return;
    }
    let (ask, key) = side(name, |s| {
        s.conn_gen += 1;
        (s.ask_reply.take(), s.key_reply.take())
    });
    if let Some(a) = ask {
        let _ = a.send(None);
    }
    if let Some(k) = key {
        let _ = k.send(false);
    }
    w.dev.rt.update(|m| {
        m.remove(name);
    });
    release(w, name);
}

/// The connection dropped: say when, keep what Files listed, and retry by
/// itself (a Device that asks questions waits for Retry now).
fn lost(w: Ws, name: &str) {
    if side(name, |s| s.leaving) || w.dev.rt_of(name).conn != Conn::On {
        return;
    }
    crate::activity::record("live-lost", "a device lost its connection".to_string());
    log::warn!("device connection lost: the Device does not answer (Device {name}): retrying");
    side(name, |s| {
        s.shell = None;
        s.pid = None;
    });
    w.dev.update(name, |rt| {
        rt.conn = Conn::Lost;
        rt.lost_at = format!("{} UTC", fmt_clock(now_ms() % 86_400_000));
        rt.retries = 0;
    });
    retry_later(w, name);
}

fn retry_later(w: Ws, name: &str) {
    let Some(d) = w.dev.get(name) else { return };
    let retries = w.dev.rt_of(name).retries;
    // An ADB device over USB waits as long as it is in use (plugged back
    // any time); over Wi-Fi, the SSH backoff for about five minutes.
    let usb = d.kind == Kind::Adb && d.host.trim().is_empty();
    let limit = if d.kind == Kind::Adb && !usb { 12 } else { 5 };
    if d.asks || (!usb && retries >= limit) {
        return;
    }
    let name = name.to_string();
    let delay = if usb { Duration::from_secs(2) } else { Duration::from_secs(4 << retries.min(3)) };
    w.root.run(|| {
        set_timeout(delay, move || {
            if w.dev.rt_of(&name).conn == Conn::Lost {
                connect(w, &name);
            }
        })
    });
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// The most folders Back remembers.
const HISTORY_MAX: usize = 50;

/// How a folder was reached: Back and Forward move along the history,
/// anything else adds to it.
#[derive(Clone, Copy, PartialEq)]
enum Hist {
    Push,
    Moved,
}

/// Lists a folder (or the folder of a file or glob) in Files; the folder
/// left is kept for Back. The same folder again (Refresh) keeps the selection.
pub fn list(w: Ws, name: &str, path: &str) {
    go(w, name, path, Hist::Push);
}

/// Back: the folder shown before (the one left is kept for Forward).
pub fn go_back(w: Ws, name: &str) {
    let Some(prev) = w.dev.rt_with(name, |rt| rt.back.last().cloned()) else { return };
    w.dev.update(name, |rt| {
        rt.back.pop();
        let cur = rt.dir.clone();
        rt.fwd.push(cur);
    });
    go(w, name, &prev, Hist::Moved);
}

/// Forward: the folder Back left.
pub fn go_forward(w: Ws, name: &str) {
    let Some(next) = w.dev.rt_with(name, |rt| rt.fwd.last().cloned()) else { return };
    w.dev.update(name, |rt| {
        rt.fwd.pop();
        let cur = rt.dir.clone();
        rt.back.push(cur);
    });
    go(w, name, &next, Hist::Moved);
}

/// Up one folder.
pub fn go_up(w: Ws, name: &str) {
    let dir = w.dev.rt_with(name, |rt| rt.dir.clone());
    if dir != "/" {
        list(w, name, &device::dir_of(dir.trim_end_matches('/')));
    }
}

/// Refresh: the folder again, as it is now.
pub fn refresh(w: Ws, name: &str) {
    let path = w.dev.rt_with(name, |rt| rt.path.clone());
    list(w, name, &path);
}

fn go(w: Ws, name: &str, path: &str, hist: Hist) {
    let Some(d) = w.dev.get(name) else { return };
    let dir = device::dir_of(path);
    let path = path.to_string();
    w.dev.update(name, |rt| {
        if rt.dir != dir {
            let old = rt.dir.clone();
            if hist == Hist::Push && !old.is_empty() {
                rt.back.push(old.clone());
                if rt.back.len() > HISTORY_MAX {
                    rt.back.remove(0);
                }
                rt.fwd.clear();
            }
            rt.left = Some(old);
            rt.ticks.clear();
            rt.logcat_tick = false;
            rt.edit = None;
            rt.filter = None;
            rt.cursor = None;
            rt.anchor = None;
        }
        rt.path = path.clone();
        rt.dir = dir.clone();
        rt.menu = None;
        rt.menu_at = None;
        rt.dir_menu = None;
    });
    let name = name.to_string();
    w.root.run(|| {
        spawn(async move {
            let d2 = dir.clone();
            let r = blocking(move || device::remote().list(&d, &d2)).await.unwrap_or_else(|e| Err(e.to_string()));
            // Another folder was typed meanwhile.
            if w.dev.rt_of(&name).dir != dir {
                return;
            }
            w.dev.update(&name, |rt| {
                // A file typed in full is ticked.
                if let Ok(v) = &r {
                    if !path.ends_with('/') && !device::is_glob(&path) && v.iter().any(|e| !e.is_dir && format!("{dir}{}", e.name) == path) && !rt.ticks.contains(&path) {
                        rt.ticks.push(path.clone());
                    }
                }
                // The folder just left, when it is in this one: selected, the list scrolls to it.
                if let (Some(left), Ok(v)) = (rt.left.take(), &r) {
                    let base = left.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
                    if device::dir_of(left.trim_end_matches('/')) == dir && v.iter().any(|e| e.is_dir && e.name == base) && rt.ticks.is_empty() {
                        rt.ticks = vec![left.clone()];
                        rt.cursor = Some(left.clone());
                        rt.anchor = Some(left);
                    }
                }
                rt.entries = Some(r);
            });
        })
    });
}

/// The files Download, Delete, Follow and Open a copy act on: those ticked, or what a glob matches.
pub fn picked(rt: &Rt) -> Vec<String> {
    if device::is_glob(&rt.path) {
        if let Some(Ok(v)) = &rt.entries {
            return device::glob_picks(&rt.path, v).into_iter().map(|n| format!("{}{n}", rt.dir)).collect();
        }
    }
    rt.ticks.clone()
}

/// The files of [`picked`]: what Follow and Open a copy read (a folder ticked is not read).
pub fn picked_files(rt: &Rt) -> Vec<String> {
    picked(rt).into_iter().filter(|p| !p.ends_with('/')).collect()
}

fn base(path: &str) -> String {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path).to_string()
}

/// Where downloads go: `$LOG_NSH_DOWNLOAD_DIR`, else `~/Downloads`.
fn downloads_dir() -> PathBuf {
    crate::picker::downloads_dir()
}

/// The name of the Device copies folder.
pub const COPIES_FOLDER: &str = "device-copies";

/// Where copies of a Device's files are kept to open as Log Spaces.
pub fn copies_dir(name: &str) -> PathBuf {
    copies_root().join(name)
}

/// The Device copies folder, in the app's cache folder: one folder a Device.
pub fn copies_root() -> PathBuf {
    crate::picker::cache_dir().join(COPIES_FOLDER)
}

/// Runs one transfer in the background, its progress in Transfers: one
/// file, queued behind those already copying ([`xfer`]).
fn transfer(w: Ws, name: &str, up: bool, local: PathBuf, remote_path: String, then: impl FnOnce(Result<PathBuf, String>) + 'static) {
    xfer::file(w, name, up, local, remote_path, then);
}

/// Uploads files of this computer into the folder Files shows. Transfers does not take over the dock.
pub fn upload(w: Ws, name: &str, paths: Vec<PathBuf>) {
    let dir = w.dev.rt_of(name).dir;
    upload_to(w, name, paths, dir);
}

/// Uploads files of this computer into the folder `dir` of the Device
/// (ending in `/`); Files lists it again when it shows that folder.
pub fn upload_to(w: Ws, name: &str, paths: Vec<PathBuf>, dir: String) {
    xfer::upload(w, name, paths, dir);
}

/// The paths in the downloads folder that a download still running saves to:
/// no other download takes them.
static SAVING: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Where Download and Open in full save `files` of the Device `name`, in
/// the downloads folder: under names no file there has, nor a download
/// still running (log_core's rule: the name on the Device, then the
/// Device's name in front, then a number). The names are kept for these
/// downloads until [`download_ended`].
pub fn download_targets(name: &str, files: &[String]) -> Vec<PathBuf> {
    targets_in(&downloads_dir(), name, files)
}

/// [`download_targets`] in the folder `to`.
fn targets_in(to: &Path, name: &str, files: &[String]) -> Vec<PathBuf> {
    let mut saving = SAVING.lock().unwrap();
    let mut existing: std::collections::HashSet<String> = std::fs::read_dir(to).map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    existing.extend(saving.iter().filter(|p| p.parent() == Some(to)).filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()));
    // A Device's name is put in a file name as it is, but for what a path cannot hold.
    let device = name.replace(['/', '\\', ':'], "_");
    let pairs: Vec<(String, String)> = files.iter().map(|f| (device.clone(), f.trim_end_matches('/').to_string())).collect();
    let targets: Vec<PathBuf> = log_core::remote::download::download_names(&pairs, &existing).into_iter().map(|n| to.join(n)).collect();
    saving.extend(targets.iter().cloned());
    targets
}

/// Where Files' quick Download saves `files` in `to`: each under its own
/// name, else `name (1).ext` and the next number, as a browser does, never a
/// name a file there has nor a download still running. The names are kept
/// for these downloads until [`download_ended`].
pub fn targets_numbered(to: &Path, files: &[String]) -> Vec<PathBuf> {
    let mut saving = SAVING.lock().unwrap();
    let mut taken: std::collections::HashSet<String> = std::fs::read_dir(to).map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    taken.extend(saving.iter().filter(|p| p.parent() == Some(to)).filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()));
    let mut out = Vec::new();
    for f in files {
        let name = base(f);
        let free = if taken.contains(&name) { files_view::keep_both_name(&name, |c| taken.contains(c)) } else { name };
        taken.insert(free.clone());
        out.push(to.join(free));
    }
    saving.extend(out.iter().cloned());
    out
}

/// The download saving to `path` ended (saved or not): its name is kept no more.
pub fn download_ended(path: &Path) {
    SAVING.lock().unwrap().retain(|p| p != path);
}

/// Downloads to `<Download folder>/<Device>/`, never over a file that is
/// there: each file is saved under a name no file has yet, which the note says.
pub fn download(w: Ws, name: &str, files: Vec<String>) {
    xfer::download(w, name, files, None);
}

/// Download to…: the files and folders go to a folder picked on this
/// computer; a name already there is asked about.
pub fn download_to(w: Ws, name: &str, files: Vec<String>) {
    let n = name.to_string();
    w.root.run(|| {
        spawn(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::folders().title("Download to").button_label("Download here");
            if let Ok(Some(mut paths)) = nsh_core::element::pick_paths(dialog).await {
                if let Some(to) = paths.pop() {
                    xfer::download(w, &n, files, Some(to));
                }
            }
        })
    });
}

/// Follow: the files are followed live, in a new Live Log Space (`live`).
/// Open a copy: they are copied to this computer, then open as one Static
/// Log Space. Files whose Remote Copies a Static Log Space reads already
/// are not read from the Device again: the app goes to the Log Space of
/// exactly these files and says so; when only some are held, or no one Log
/// Space has exactly these, the others are read and all open as a new one.
pub fn open_files(w: Ws, name: &str, files: Vec<String>, follow: bool) {
    if files.is_empty() {
        return;
    }
    // Follow: the files are read live, in a new Live Log Space or the Device's open one (Settings).
    if follow {
        w.dev.update(name, |rt| rt.ticks.clear());
        crate::live::follow(w, name, files.into_iter().map(device::Follow::File).collect(), follow_into(w, name), None);
        return;
    }
    let dir = copies_dir(name);
    // Each file under its own folder path, so two `app.log` of two folders stay apart.
    let locals: Vec<PathBuf> = files.iter().map(|f| dir.join(f.trim_start_matches('/'))).collect();
    let names: Vec<String> = files.iter().map(|f| base(f)).collect();
    let what = names.join(", ");
    // Read by an earlier Open a copy that has not opened its Log Space yet: not read twice at once.
    if COPYING.with(|c| locals.iter().any(|p| c.borrow().contains(p))) {
        w.say(format!("Still copying {what} of {name}"));
        return;
    }
    // A Remote Copy a Log Space reads is never written over: not read again.
    let (spaces, held) = copies_held(w, &locals);
    if held.iter().all(|h| *h) {
        // The Static Log Space of exactly these files, in any order: the app goes to it.
        let mine: std::collections::BTreeSet<&PathBuf> = locals.iter().collect();
        let same = spaces.iter().find(|e| {
            let theirs: Vec<Option<&PathBuf>> = e.sources.iter().map(copy_path).collect();
            theirs.iter().all(|p| p.is_some()) && theirs.into_iter().flatten().collect::<std::collections::BTreeSet<_>>() == mine
        });
        if let Some(e) = same {
            let (copies, was) = if names.len() == 1 { ("A copy", "was") } else { ("Copies", "were") };
            let note = format!("{copies} of {what} of {name} {was} already open in the Log Space {}: not read again.", e.name);
            let id = e.id;
            w.dev.update(name, |rt| rt.ticks.clear());
            w.open_entry(id, None);
            w.say(note);
            return;
        }
    }
    // Every file's copy, in the order picked: there already, or once read (None: it could not be).
    let got: std::rc::Rc<RefCell<Vec<Option<PathBuf>>>> = std::rc::Rc::new(RefCell::new(locals.iter().zip(&held).map(|(p, h)| h.then(|| p.clone())).collect()));
    let left = std::rc::Rc::new(std::cell::Cell::new(held.iter().filter(|h| !**h).count()));
    let n = name.to_string();
    let open: std::rc::Rc<dyn Fn()> = std::rc::Rc::new({
        let got = got.clone();
        move || {
            let paths: Vec<PathBuf> = got.borrow().iter().flatten().cloned().collect();
            w.dev.update(&n, |rt| rt.ticks.clear());
            if !paths.is_empty() {
                w.open_space(paths, None);
            }
        }
    });
    if left.get() == 0 {
        open();
        return;
    }
    for (i, (f, local)) in files.into_iter().zip(locals).enumerate() {
        if held[i] {
            continue;
        }
        COPYING.with(|c| c.borrow_mut().push(local.clone()));
        let (got, left, open, target) = (got.clone(), left.clone(), open.clone(), local.clone());
        transfer(w, name, false, local, f, move |r| {
            COPYING.with(|c| c.borrow_mut().retain(|p| p != &target));
            got.borrow_mut()[i] = r.ok();
            left.set(left.get() - 1);
            if left.get() == 0 {
                open();
            }
        });
    }
}

/// The Logcat row of an ADB Device's Files has no path: this is the key its
/// ⋯ menu is open under (`Rt::menu`), a name no full path can be.
pub const LOGCAT_KEY: &str = "logcat";

/// The Logcat the Logcat row of `name`'s Files follows: the Device's buffers
/// and the apps typed in the row's App field.
pub fn logcat_spec(w: Ws, name: &str) -> Option<device::LogcatSpec> {
    let d = w.dev.get(name)?;
    let app = w.dev.rt_with(name, |rt| rt.adb.app.clone());
    Some(adb_tab::logcat_of(&d, &app))
}

/// A press on the Logcat row, as a file manager's on a file: a click selects
/// only it; Cmd-click (Ctrl-click off the Mac) adds it to the selection or takes it out.
pub fn logcat_pressed(w: Ws, name: &str, e: &nsh_core::PressEvent) {
    set_list_focus(w.dev, name, true);
    side(name, |s| s.row_press_ms = now_ms());
    if w.dev.rt_with(name, |rt| rt.edit.is_some()) {
        edit_blur(w, name);
    }
    let mods = e.modifiers;
    let add = if cfg!(target_os = "macos") { mods.cmd } else { mods.ctrl || mods.cmd };
    w.dev.update(name, |rt| {
        rt.menu = None;
        rt.dir_menu = None;
        if add {
            rt.logcat_tick = !rt.logcat_tick;
        } else {
            rt.ticks.clear();
            rt.anchor = None;
            rt.cursor = None;
            rt.logcat_tick = true;
        }
    });
}

/// A right click on the Logcat row (`at`), or its ⋯ (None): its menu. The row is
/// selected alone first, unless it is in the selection already.
pub fn logcat_context(w: Ws, name: &str, at: Option<Point<Points>>) {
    set_list_focus(w.dev, name, true);
    side(name, |s| s.row_press_ms = now_ms());
    w.dev.update(name, |rt| {
        if !rt.logcat_tick {
            rt.ticks.clear();
            rt.logcat_tick = true;
        }
        rt.menu = Some(LOGCAT_KEY.to_string());
        rt.menu_at = at;
        rt.dir_menu = None;
    });
}

/// Follow of an ADB Device's Files: the Logcat (when its row is ticked) and
/// the files, in one Live Log Space, the Logcat first.
pub fn follow_sources(w: Ws, name: &str, files: Vec<String>, logcat: bool) {
    let mut what = Vec::new();
    if logcat {
        match logcat_spec(w, name) {
            Some(spec) => what.push(device::Follow::Logcat(spec)),
            None => return,
        }
    }
    what.extend(files.into_iter().map(device::Follow::File));
    if what.is_empty() {
        return;
    }
    w.dev.update(name, |rt| {
        rt.ticks.clear();
        rt.logcat_tick = false;
    });
    crate::live::follow(w, name, what, follow_into(w, name), None);
}

/// Install APK…: the `.apk` files picked on this computer, each its own Transfer "Install <name>".
pub fn install(w: Ws, name: &str, paths: Vec<PathBuf>) {
    xfer::install(w, name, paths);
}

/// Logcat settings… of the Logcat row's menu: Device Settings, shown at its Logcat.
pub fn open_logcat_settings(w: Ws, name: &str) {
    settings::reveal_logcat_when_built();
    open_settings(w, name);
}

thread_local! {
    /// The Remote Copies an Open a copy is reading now.
    static COPYING: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// The file a Static Log Space reads the source `s` from, when the app may
/// have it under the Device copies folder: a Remote Copy's, or a plain path.
fn copy_path(s: &crate::saved::SourceSpec) -> Option<&PathBuf> {
    match s {
        crate::saved::SourceSpec::RemoteCopy { data_path, .. } => Some(data_path),
        crate::saved::SourceSpec::Local(p) => Some(p),
        _ => None,
    }
}

/// The Static Log Spaces of the sidebar, and which of the Remote Copies
/// `locals` a Log Space reads: one of those, or one removed whose Undo is
/// still there (Undo shows it again, read from that copy). Such a copy is
/// not written: the Log Space reads it through its Line Index.
fn copies_held(w: Ws, locals: &[PathBuf]) -> (Vec<crate::saved::SpaceEntry>, Vec<bool>) {
    let spaces: Vec<crate::saved::SpaceEntry> = w.spaces.with_untracked(|v| v.iter().filter(|e| e.kind == crate::saved::SpaceKind::Static).cloned().collect());
    let undoable = crate::space_cleanup::undoable();
    let held = locals.iter().map(|p| p.is_file() && spaces.iter().chain(&undoable).any(|e| e.sources.iter().any(|s| copy_path(s) == Some(p)))).collect();
    (spaces, held)
}

// ----- Reload of a Remote Copy --------------------------------------------------

/// What file `i` of the Static Log Space `id` is a Remote Copy of: its
/// Device, its path there, and the copy it is read from. None: it is not a
/// Remote Copy.
pub fn remote_copy_of(w: Ws, id: u64, i: usize) -> Option<(String, String, PathBuf)> {
    w.spaces.with_untracked(|v| match v.iter().find(|e| e.id == id && e.kind == crate::saved::SpaceKind::Static)?.sources.get(i)? {
        crate::saved::SourceSpec::RemoteCopy { device, path, data_path } => Some((device.clone(), path.clone(), data_path.clone())),
        _ => None,
    })
}

/// A Device Reloads read from: how many read from it now, and whether the
/// last one lets it go (a Reload connected it, or what else connected it
/// let it go meanwhile).
#[derive(Default)]
struct ReloadHold {
    reloads: usize,
    let_go: bool,
}

thread_local! {
    /// The Devices Reloads read from now.
    static RELOADS: RefCell<HashMap<String, ReloadHold>> = RefCell::new(HashMap::new());
}

/// How often a Reload looks whether its Device is connected yet.
const RELOAD_POLL: Duration = Duration::from_millis(60);

/// Reload: the Remote Copies among the files `files` of the Static Log
/// Space `id` are read again from their Device, each whole or not at all
/// (as Download: a read that fails leaves the copy it had), each a download
/// in its Device's Transfers. Then the Log Space reads them again, every
/// file keeping its place and name. A Device not connected is connected
/// quietly (its questions in the sign-in dialog), and let go afterwards
/// when nothing else uses it.
pub fn reload_copies(w: Ws, id: u64, files: Vec<usize>) {
    let copies: Vec<(String, String, PathBuf)> = files.into_iter().filter_map(|i| remote_copy_of(w, id, i)).collect();
    if copies.is_empty() {
        return;
    }
    // Read by an Open a copy or a Reload still running: not read twice at once.
    let (busy, copies): (Vec<_>, Vec<_>) = copies.into_iter().partition(|(_, _, local)| COPYING.with(|c| c.borrow().contains(local)));
    if copies.is_empty() {
        let what = busy.iter().map(|(_, p, _)| base(p)).collect::<Vec<_>>().join(", ");
        w.say(format!("Still copying {what}"));
        return;
    }
    crate::activity::record("reload-copy", format!("{} file(s)", copies.len()));
    let what = copies.iter().map(|(_, p, _)| base(p)).collect::<Vec<_>>().join(", ");
    let mut devices: Vec<String> = copies.iter().map(|(d, _, _)| d.clone()).collect();
    devices.sort();
    devices.dedup();
    let note = format!("Reloading {what} from {}…", devices.join(", "));
    w.status.set(note.clone());
    for (_, _, local) in &copies {
        COPYING.with(|c| c.borrow_mut().push(local.clone()));
    }
    // Each file read (or not): once all are, the Log Space reads them again.
    let count = copies.len();
    let left = std::rc::Rc::new(std::cell::Cell::new(count));
    let failed: std::rc::Rc<RefCell<Vec<(String, String)>>> = std::rc::Rc::default();
    let one: Done = std::rc::Rc::new(move |local: &Path, file: &str, r: Result<(), String>| {
        COPYING.with(|c| c.borrow_mut().retain(|p| p != local));
        if let Err(e) = r {
            failed.borrow_mut().push((file.to_string(), e));
        }
        left.set(left.get() - 1);
        if left.get() == 0 {
            reloaded(w, id, &what, &devices, &note, count, failed.take());
        }
    });
    // By Device: connected first, then its files read.
    let mut by_device: BTreeMap<String, Vec<(String, PathBuf)>> = BTreeMap::new();
    for (name, path, local) in copies {
        by_device.entry(name).or_default().push((path, local));
    }
    for (name, files) in by_device {
        if !w.dev.get(&name).is_some_and(|d| d.supported() && d.kind.has_files()) {
            let why = if w.dev.get(&name).is_some() { format!("{name} cannot read files") } else { format!("there is no Device {name} any more") };
            for (path, local) in files {
                one(&local, &base(&path), Err(why.clone()));
            }
            continue;
        }
        let retries = w.dev.rt_of(&name).retries;
        reload_began(w, &name);
        let one = one.clone();
        let n = name.clone();
        when_connected(
            w,
            name,
            retries,
            Box::new(move |r: Result<(), String>| match r {
                Ok(()) => read_copies(w, &n, files, one),
                Err(e) => {
                    reload_ended(w, &n);
                    let why = format!("could not connect to {n}: {e}");
                    for (path, local) in files {
                        one(&local, &base(&path), Err(why.clone()));
                    }
                }
            }),
        );
    }
}

/// What a Reload calls when a file was read again (or could not be): the
/// copy, the file's name, how it went.
type Done = std::rc::Rc<dyn Fn(&Path, &str, Result<(), String>)>;

/// A Reload reads from the Device `name`: connected quietly first when it
/// is not connected (nor connecting).
fn reload_began(w: Ws, name: &str) {
    let quiet = !matches!(w.dev.rt_of(name).conn, Conn::On | Conn::Connecting);
    RELOADS.with(|r| {
        let mut m = r.borrow_mut();
        let h = m.entry(name.to_string()).or_default();
        h.reloads += 1;
        h.let_go |= quiet;
    });
    if quiet {
        // A question while signing in is asked in the sign-in dialog, over whatever shows.
        if w.live.signin.with_untracked(Option::is_none) {
            w.live.signin.set(Some(crate::live::SignIn { device: name.to_string(), owner: crate::live::SignInOwner::Reload }));
        }
        connect_quiet(w, name);
    }
}

/// A Reload no longer reads from the Device `name`: the last one lets it
/// go when it was connected for a Reload, unless something else uses it
/// (its tab, a Live Log Space, a Commands tab).
fn reload_ended(w: Ws, name: &str) {
    let let_go = RELOADS.with(|r| {
        let mut m = r.borrow_mut();
        let Some(h) = m.get_mut(name) else { return false };
        h.reloads = h.reloads.saturating_sub(1);
        if h.reloads > 0 {
            return false;
        }
        m.remove(name).is_some_and(|h| h.let_go)
    });
    if let_go && !crate::commands::run::holds(w, name) {
        release_quiet(w, name);
    }
}

/// Calls `then` once the Device `name` is connected, or with why not (the
/// connection failed or was cancelled; a lost one tried again in vain).
fn when_connected(w: Ws, name: String, retries: u32, then: Box<dyn FnOnce(Result<(), String>)>) {
    let rt = w.dev.rt_of(&name);
    let r = match rt.conn {
        Conn::On => Ok(()),
        Conn::Off => Err(if rt.error.is_empty() { "cancelled".to_string() } else { rt.error }),
        Conn::Lost if rt.retries > retries => Err(rt.error),
        Conn::Connecting | Conn::Lost => {
            w.root.run(|| set_timeout(RELOAD_POLL, move || when_connected(w, name, retries, then)));
            return;
        }
    };
    if w.live.signin.get_untracked().is_some_and(|s| s.device == name) {
        w.live.signin.set(None);
    }
    then(r);
}

/// Reads the Remote Copies `files` (path on the Device, copy) of the
/// connected Device `name` again, each a download in its Transfers.
fn read_copies(w: Ws, name: &str, files: Vec<(String, PathBuf)>, one: Done) {
    // Deleted meanwhile: nothing to read from.
    if w.dev.get(name).is_none() {
        reload_ended(w, name);
        for (path, local) in files {
            one(&local, &base(&path), Err(format!("there is no Device {name} any more")));
        }
        return;
    }
    let left = std::rc::Rc::new(std::cell::Cell::new(files.len()));
    for (path, local) in files {
        let (one, left, n, file, target) = (one.clone(), left.clone(), name.to_string(), base(&path), local.clone());
        transfer(w, name, false, local, path, move |r| {
            left.set(left.get() - 1);
            if left.get() == 0 {
                reload_ended(w, &n);
            }
            one(&target, &file, r.map(|_| ()));
        });
    }
}

/// Every file of a Reload was read again (but `failed`, with why): the Log
/// Space `id` reads its files again, if a tab reads it (else it reads the
/// new copies when it opens), and the note says how it went.
fn reloaded(w: Ws, id: u64, what: &str, devices: &[String], note: &str, count: usize, failed: Vec<(String, String)>) {
    if failed.len() < count && w.loaded_space_untracked(id).is_some() {
        w.load_planned(id, false, std::rc::Rc::new(|e: &crate::saved::SpaceEntry| Some(e.clone())));
    } else if w.status.with_untracked(|s| s == note) {
        w.status.set(String::new());
    }
    if failed.is_empty() {
        w.say(format!("Reloaded {what} from {}", devices.join(", ")));
        return;
    }
    let names = failed.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", ");
    let stays = if failed.len() == 1 { "the copy it had stays" } else { "the copies they had stay" };
    w.say(format!("Could not reload {names}: {}; {stays}", failed[0].1));
}

/// Deletes files and folders (a folder with all it holds).
pub fn delete(w: Ws, name: &str, files: Vec<(String, bool)>) {
    xfer::delete(w, name, files);
}

/// Rename… (F2) on the row `key` (a folder's ends in `/`): its name becomes a field.
pub fn start_rename(w: Ws, name: &str, key: &str) {
    // `adb` has no rename (a Non-Goal of adb-files): say so rather than offer a name that is refused.
    if w.dev.get(name).is_some_and(|d| d.kind == Kind::Adb) {
        w.say(format!("{name} cannot rename files over adb"));
        return;
    }
    let path = key.trim_end_matches('/').to_string();
    set_edit_text(name, &base(&path));
    side(name, |s| s.edit_failed = None);
    w.dev.update(name, |rt| {
        rt.menu = None;
        rt.dir_menu = None;
        rt.edit = Some(Edit { kind: EditKind::Rename(path), error: None, busy: false });
    });
}

/// New folder or New file: a row at the top of the list with a name to type.
pub fn start_new(w: Ws, name: &str, folder: bool) {
    set_edit_text(name, if folder { "New folder" } else { "untitled.txt" });
    side(name, |s| s.edit_failed = None);
    w.dev.update(name, |rt| {
        rt.menu = None;
        rt.dir_menu = None;
        rt.edit = Some(Edit { kind: if folder { EditKind::NewFolder } else { EditKind::NewFile }, error: None, busy: false });
    });
}

/// Esc: the row is as it was (a new one goes).
pub fn edit_cancel(w: Ws, name: &str) {
    w.dev.update(name, |rt| rt.edit = None);
}

/// The field lost the focus (a click elsewhere): a Rename is saved, a New
/// one cancelled. The name just refused is not tried again.
pub fn edit_blur(w: Ws, name: &str) {
    let Some(ed) = w.dev.rt_with(name, |rt| rt.edit.clone()) else { return };
    if ed.busy {
        return;
    }
    let text = edit_text(name);
    if side(name, |s| s.edit_failed.as_deref() == Some(text.trim())) {
        return;
    }
    match ed.kind {
        EditKind::Rename(_) => edit_commit(w, name, &text),
        _ => edit_cancel(w, name),
    }
}

/// Enter in the name field: renames, or makes the folder or the empty
/// file. A name refused (taken, not a name) is said under the field, which
/// stays; once done, the row it made or renamed is selected.
pub fn edit_commit(w: Ws, name: &str, typed: &str) {
    let Some(d) = w.dev.get(name) else { return };
    let Some(ed) = w.dev.rt_with(name, |rt| rt.edit.clone()) else { return };
    if ed.busy {
        return;
    }
    let text = typed.trim().to_string();
    let (dir, taken) = w.dev.rt_with(name, |rt| {
        let taken = match &rt.entries {
            Some(Ok(v)) => v.iter().any(|e| e.name == text),
            _ => false,
        };
        (rt.dir.clone(), taken)
    });
    // Refused: the field stays; Esc reaches it (or the list, should the field lose the focus).
    let refuse = |why: String| {
        set_list_focus(w.dev, name, true);
        side(name, |s| s.edit_failed = Some(text.clone()));
        w.dev.update(name, |rt| {
            if let Some(e) = rt.edit.as_mut() {
                e.error = Some(why.clone());
            }
        });
    };
    if let EditKind::Rename(from) = &ed.kind {
        if text == base(from) {
            edit_cancel(w, name);
            return;
        }
    }
    if text.is_empty() {
        refuse("Type a name".to_string());
        return;
    }
    if text.contains('/') || text == "." || text == ".." {
        refuse(format!("“{text}” is not a name"));
        return;
    }
    if taken {
        refuse(format!("{text} already exists"));
        return;
    }
    w.dev.update(name, |rt| {
        if let Some(e) = rt.edit.as_mut() {
            e.busy = true;
            e.error = None;
        }
    });
    let target = format!("{dir}{text}");
    let n = name.to_string();
    let kind = ed.kind.clone();
    w.root.run(|| {
        spawn(async move {
            let (k2, t2) = (kind.clone(), target.clone());
            let r = blocking(move || {
                let r = device::remote();
                match &k2 {
                    EditKind::Rename(from) => r.rename(&d, from, &t2),
                    EditKind::NewFolder => r.mkdir(&d, &t2),
                    EditKind::NewFile => r.create_file(&d, &t2),
                }
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
            match r {
                Ok(()) => {
                    let key = if matches!(kind, EditKind::NewFolder) || matches!(&kind, EditKind::Rename(f) if w.dev.rt_with(&n, |rt| matches!(&rt.entries, Some(Ok(v)) if v.iter().any(|e| e.is_dir && e.name == base(f))))) {
                        format!("{target}/")
                    } else {
                        target.clone()
                    };
                    w.dev.update(&n, |rt| {
                        rt.edit = None;
                        rt.ticks = vec![key.clone()];
                        rt.cursor = Some(key.clone());
                        rt.anchor = Some(key.clone());
                    });
                    if let EditKind::Rename(from) = &kind {
                        w.say(format!("Renamed {} to {text} on {n}", base(from)));
                    }
                    refresh(w, &n);
                }
                Err(e) => {
                    set_list_focus(w.dev, &n, true);
                    side(&n, |s| s.edit_failed = Some(text.clone()));
                    w.dev.update(&n, |rt| {
                        if let Some(ed) = rt.edit.as_mut() {
                            ed.busy = false;
                            ed.error = Some(e.clone());
                        }
                    });
                }
            }
        })
    });
}

/// Home: lists the signed-in user's home folder (the Default Logs folder
/// when the Device does not say where home is).
pub fn go_home(w: Ws, name: &str) {
    let Some(d) = w.dev.get(name) else { return };
    let n = name.to_string();
    w.root.run(|| {
        spawn(async move {
            let d2 = d.clone();
            // An ADB Device's home is where Files starts: `/sdcard/` (the phone has no home folder to ask for).
            let home = if d.kind == Kind::Adb { d.home() } else { blocking(move || device::remote().home_dir(&d2)).await.ok().and_then(Result::ok).unwrap_or_else(|| d.home()) };
            list(w, &n, &home);
        })
    });
}

/// Open in Shell: types `cd '<dir>'` and Enter into the Device's Shell, then focuses it.
pub fn cd_shell(w: Ws, name: &str, dir: &str) {
    w.dev.update(name, |rt| {
        rt.view = View::Shell;
        rt.menu = None;
    });
    shell_input(name, ShellIn::Data(files_view::cd_line(dir).into_bytes()));
    focus_term(name);
}

// ----- picking rows and the list's keys ------------------------------------------

/// The rows Files shows, in their order (sorted, the Filter applied): the
/// path each is ticked by (a folder's ends in `/`).
pub fn shown_paths(w: Ws, name: &str) -> Vec<String> {
    let v = w.dev.fview.get_untracked();
    w.dev.rt_with(name, |rt| {
        let Some(Ok(entries)) = &rt.entries else { return Vec::new() };
        let filter = rt.filter.clone().unwrap_or_default();
        files_view::sorted(entries, v)
            .into_iter()
            .filter(|e| files_view::kept(&e.name, &filter))
            .map(|e| if e.is_dir { format!("{}{}/", rt.dir, e.name) } else { format!("{}{}", rt.dir, e.name) })
            .collect()
    })
}

fn toggle(rt: &mut Rt, key: &str) {
    if let Some(i) = rt.ticks.iter().position(|t| t == key) {
        rt.ticks.remove(i);
    } else {
        rt.ticks.push(key.to_string());
    }
}

/// Selects every row from `from` to `to` (as [`shown_paths`] orders
/// them): the selection becomes that range, or grows by it with `add`.
fn select_range(w: Ws, name: &str, from: &str, to: &str, add: bool) {
    let rows = shown_paths(w, name);
    let (Some(a), Some(b)) = (rows.iter().position(|r| r == from), rows.iter().position(|r| r == to)) else { return };
    let (a, b) = (a.min(b), a.max(b));
    w.dev.update(name, |rt| {
        if !add {
            rt.ticks.clear();
            rt.logcat_tick = false;
        }
        for r in &rows[a..=b] {
            if !rt.ticks.contains(r) {
                rt.ticks.push(r.clone());
            }
        }
        rt.cursor = Some(to.to_string());
    });
}

/// Selects only the row `key`, the cursor and the anchor on it.
fn select_only(w: Ws, name: &str, key: &str) {
    w.dev.update(name, |rt| {
        rt.ticks = vec![key.to_string()];
        rt.logcat_tick = false;
        rt.cursor = Some(key.to_string());
        rt.anchor = Some(key.to_string());
    });
}

/// A file Follow cannot read live: an archive opens as a copy.
pub fn is_archive(path: &str) -> bool {
    [".gz", ".zst", ".xz", ".bz2", ".zip", ".tar"].iter().any(|x| path.ends_with(x))
}

/// What a double click on the row `key` does: a folder opens, a file is
/// edited with the editor of this computer ([`open_default`]). Only that
/// row, whatever is selected.
pub fn activate(w: Ws, name: &str, key: &str) {
    if key.ends_with('/') {
        list(w, name, key);
    } else {
        select_only(w, name, key);
        open_default(w, name, key);
    }
}

/// The default command on one file (a double click, Enter): Edit on an SSH
/// Device; an archive (no editor reads it) opens as a copy, as does any file
/// of a Device that cannot Edit. A file over [`edit::BIG_FILE`] asks first:
/// Open a copy or Edit anyway.
pub fn open_default(w: Ws, name: &str, path: &str) {
    let ssh = w.dev.get(name).is_some_and(|d| d.kind == Kind::Ssh);
    if !ssh || is_archive(path) {
        open_files(w, name, vec![path.to_string()], false);
        return;
    }
    let size = w.dev.rt_with(name, |rt| match &rt.entries {
        Some(Ok(v)) => v.iter().find(|e| !e.is_dir && format!("{}{}", rt.dir, e.name) == path).map_or(0, |e| e.size),
        _ => 0,
    });
    if size > edit::BIG_FILE {
        w.dev.update(name, |rt| rt.big = Some((path.to_string(), size)));
        return;
    }
    edit::edit(w, name, path);
}

/// The answer to "app.log is 1.2 GB. Open a copy here instead?": a copy, or Edit anyway.
pub fn answer_big(w: Ws, name: &str, edit_it: bool) {
    let mut asked = None;
    w.dev.update(name, |rt| asked = rt.big.take());
    let Some((path, _)) = asked else { return };
    if edit_it {
        edit::edit(w, name, &path);
    } else {
        open_files(w, name, vec![path], false);
    }
}

/// Where Follow from Files goes on the Device `name`: None (a new Live Log
/// Space), or with "Follow from Files" set to the open Live Log Space, the
/// newest one with a tab open that follows something on this Device.
pub fn follow_into(w: Ws, name: &str) -> Option<u64> {
    if w.set.prefs.with_untracked(|p| p.choice(crate::prefs::FILES_FOLLOW)) != "open" {
        return None;
    }
    crate::live::spaces(w).into_iter().map(|(id, _)| id).filter(|id| crate::live::follows_on(w, *id, name) && w.loaded_space_untracked(*id).is_some()).max()
}

/// Follow logs in it: follows the glob `<dir>*.log` as a Live Glob, the
/// files that match now and those that start to match. A folder with no
/// `.log` file yet is waited on ([`wait_logs`]): Files says so, with Cancel.
pub fn follow_logs_in(w: Ws, name: &str, dir: &str) {
    let dir = format!("{}/", dir.trim_end_matches('/'));
    if w.dev.rt_with(name, |rt| rt.waiting_logs.contains(&dir)) {
        return;
    }
    look_for_logs(w, name, dir, true);
}

/// Looks once in `dir` for `.log` files: found, they are followed as a
/// Live Glob; none, the folder is waited on (`first`: it starts to be).
fn look_for_logs(w: Ws, name: &str, dir: String, first: bool) {
    let Some(d) = w.dev.get(name) else { return };
    let pat = format!("{dir}*.log");
    let n = name.to_string();
    w.root.run(|| {
        spawn(async move {
            // Cancelled meanwhile.
            if !first && !w.dev.rt_with(&n, |rt| rt.waiting_logs.contains(&dir)) {
                return;
            }
            let dir2 = dir.clone();
            let listed = blocking(move || device::remote().list(&d, &dir2)).await.unwrap_or_else(|e| Err(e.to_string()));
            if !first && !w.dev.rt_with(&n, |rt| rt.waiting_logs.contains(&dir)) {
                return;
            }
            match listed {
                Ok(entries) => {
                    let now: Vec<device::Follow> = device::glob_picks(&pat, &entries).into_iter().map(|f| device::Follow::File(format!("{dir}{f}"))).collect();
                    if now.is_empty() {
                        if first {
                            w.dev.update(&n, |rt| rt.waiting_logs.push(dir.clone()));
                            w.say(format!("No .log file in {dir} yet: waiting for one"));
                        }
                        wait_logs(w, &n, dir);
                        return;
                    }
                    w.dev.update(&n, |rt| rt.waiting_logs.retain(|x| *x != dir));
                    crate::live::picker::follow_glob(w, &n, now, follow_into(w, &n), None, None, pat);
                }
                Err(e) => {
                    w.dev.update(&n, |rt| rt.waiting_logs.retain(|x| *x != dir));
                    w.say(format!("Could not list {dir}: {e}"));
                }
            }
        })
    });
}

/// Looks again after "Look for new files every", as a Live Glob does,
/// while the folder is waited on and the Device connected.
fn wait_logs(w: Ws, name: &str, dir: String) {
    let secs = w.set.prefs.with_untracked(|p| p.number("globScan")).max(1);
    let n = name.to_string();
    w.root.run(|| {
        set_timeout(Duration::from_secs(secs), move || {
            if !w.dev.rt_with(&n, |rt| rt.waiting_logs.contains(&dir)) {
                return;
            }
            if w.dev.rt_with(&n, |rt| rt.conn) != Conn::On {
                // Not connected (lost, or the tab closed): it stops waiting.
                w.dev.update(&n, |rt| rt.waiting_logs.retain(|x| *x != dir));
                return;
            }
            look_for_logs(w, &n, dir, false);
        });
    });
}

/// Cancel of a folder waited on: it is not followed.
pub fn stop_waiting_logs(w: Ws, name: &str, dir: &str) {
    w.dev.update(name, |rt| rt.waiting_logs.retain(|x| x != dir));
}

/// Enter (⌘↓): a folder selected alone opens, a file selected alone does what
/// a double click does; several files selected open as copies.
fn run_default(w: Ws, name: &str) {
    let (all, cursor) = w.dev.rt_with(name, |rt| (picked(rt), rt.cursor.clone()));
    let all = if all.is_empty() { cursor.into_iter().collect() } else { all };
    if let [one] = all.as_slice() {
        if one.ends_with('/') {
            list(w, name, one);
            return;
        }
    }
    let files: Vec<String> = all.into_iter().filter(|p| !p.ends_with('/')).collect();
    if let [one] = files.as_slice() {
        open_default(w, name, one);
        return;
    }
    open_files(w, name, files, false);
}

/// A press on the row `key` (a folder's ends in `/`), as a file manager:
/// a click selects only it; Cmd-click (Ctrl-click off the Mac) adds it or
/// takes it out; Shift-click selects from the anchor; a double click
/// opens it ([`activate`]).
pub fn row_pressed(w: Ws, name: &str, key: &str, e: &nsh_core::PressEvent) {
    set_list_focus(w.dev, name, true);
    side(name, |s| s.row_press_ms = now_ms());
    if w.dev.rt_with(name, |rt| rt.edit.is_some()) {
        edit_blur(w, name);
    }
    let mods = e.modifiers;
    let add = crate::picker::Platform::current().adds_to_selection(mods.cmd, mods.ctrl);
    if e.clicks >= 2 && !add && !mods.shift {
        activate(w, name, key);
        return;
    }
    if mods.shift {
        let anchor = w.dev.rt_with(name, |rt| rt.anchor.clone().or_else(|| rt.cursor.clone()));
        if let Some(a) = anchor {
            select_range(w, name, &a, key, add);
            return;
        }
    }
    if add {
        w.dev.update(name, |rt| {
            toggle(rt, key);
            rt.cursor = Some(key.to_string());
            rt.anchor = Some(key.to_string());
        });
        return;
    }
    select_only(w, name, key);
}

/// A right click on the row `key` (`full` without the folder's `/`): its
/// menu, for the whole selection when the row is in it; a row outside the
/// selection is selected alone first.
pub fn row_context(w: Ws, name: &str, key: &str, full: &str, at: Option<Point<Points>>) {
    set_list_focus(w.dev, name, true);
    side(name, |s| s.row_press_ms = now_ms());
    if !w.dev.rt_with(name, |rt| rt.ticks.iter().any(|t| t == key)) {
        select_only(w, name, key);
    }
    w.dev.update(name, |rt| {
        rt.cursor = Some(key.to_string());
        rt.menu = Some(full.to_string());
        rt.menu_at = at;
        rt.dir_menu = None;
    });
}

/// A right click on the list's empty space: the menu of the folder shown,
/// at the pointer. The selection stays.
pub fn dir_context(w: Ws, name: &str, at: Point<Points>) {
    set_list_focus(w.dev, name, true);
    w.dev.update(name, |rt| {
        rt.menu = None;
        rt.dir_menu = Some(at);
    });
}

/// A click on the list's empty space: nothing selected (a row's press is not one).
pub fn empty_pressed(w: Ws, name: &str) {
    if now_ms().saturating_sub(side(name, |s| s.row_press_ms)) < 100 {
        return;
    }
    set_list_focus(w.dev, name, true);
    clear_selection(w, name);
    w.dev.update(name, |rt| {
        rt.menu = None;
        rt.dir_menu = None;
    });
}

/// Whether a dialog of Files shows (Delete?, a name taken,
/// what Edit… asks).
pub fn dialog_open(rt: &Rt) -> bool {
    rt.asking.is_some() || !rt.clashes.is_empty() || !rt.edit_asks.is_empty() || rt.big.is_some()
}

/// The rows a PageUp or PageDown moves before the list is laid out.
const PAGE_ROWS: usize = 12;

/// The rows a PageUp or PageDown moves: those the list shows, less one
/// (the row at the edge stays in sight), as Explorer and Finder do.
fn page_rows(name: &str) -> usize {
    let h = side(name, |s| s.list_h);
    if h <= 0.0 { PAGE_ROWS } else { ((h / crate::kit::size::ROW_H).floor() as usize).saturating_sub(1).max(1) }
}
/// Letters typed within this long go to a name together.
const TYPE_AHEAD_MS: u64 = 1000;

/// Clear: nothing selected.
pub fn clear_selection(w: Ws, name: &str) {
    w.dev.update(name, |rt| {
        rt.ticks.clear();
        rt.logcat_tick = false;
        rt.anchor = None;
    });
}

/// Asks before deleting `paths` (a folder's ends in `/`).
pub fn ask_delete(w: Ws, name: &str, paths: Vec<String>) {
    if paths.is_empty() {
        return;
    }
    set_list_focus(w.dev, name, true);
    w.dev.update(name, |rt| rt.asking = Some(paths.into_iter().map(|p| {
        let dir = p.ends_with('/');
        (p, dir)
    }).collect()));
}

/// A key of the Files list (`up`, `shift+down`, `mod+space`, a letter, …):
/// acts only while the list was the last thing pressed. While a dialog
/// shows, Enter is its main button, Esc its Cancel, and the list's keys do
/// nothing. True: it acted.
pub fn list_key(w: Ws, name: &str, key: &str) -> bool {
    if !list_focus(w.dev, name) || w.dev.rt_with(name, |rt| rt.conn != Conn::On || rt.view != View::Shell || !rt.dock || rt.panel != DPanel::Files) {
        return false;
    }
    if w.dev.rt_with(name, dialog_open) {
        let d = side(name, |s| s.dialog.clone());
        match (key, d) {
            ("enter", Some((ok, _))) => ok(),
            ("escape", Some((_, cancel))) => cancel(),
            _ => {}
        }
        return true;
    }
    // A name being typed on a row, the field not focused (a name refused): Esc cancels it.
    if key == "escape" && w.dev.rt_with(name, |rt| rt.edit.is_some()) {
        edit_cancel(w, name);
        return true;
    }
    if w.dev.rt_with(name, |rt| rt.dir_menu.is_some() || rt.menu.is_some()) && key == "escape" {
        w.dev.update(name, |rt| {
            rt.menu = None;
            rt.dir_menu = None;
        });
        return true;
    }
    let rows = shown_paths(w, name);
    let cursor = w.dev.rt_with(name, |rt| rt.cursor.clone());
    let at = cursor.as_ref().and_then(|c| rows.iter().position(|r| r == c));
    let last = rows.len().saturating_sub(1);
    let moved = |by: isize| -> Option<String> {
        let i = match at {
            None if by < 0 => last,
            None => 0,
            Some(i) => (i as isize + by).clamp(0, last as isize) as usize,
        };
        rows.get(i).cloned()
    };
    let to = |r: Option<String>, extend: bool| {
        let Some(r) = r else { return };
        if extend {
            let anchor = w.dev.rt_with(name, |rt| rt.anchor.clone()).or(cursor.clone()).unwrap_or_else(|| r.clone());
            select_range(w, name, &anchor, &r, false);
            w.dev.update(name, |rt| rt.anchor = Some(anchor));
        } else {
            select_only(w, name, &r);
        }
    };
    let page = page_rows(name) as isize;
    match key {
        // Selecting reads nothing, so the selection follows the cursor.
        "up" => to(moved(-1), false),
        "down" => to(moved(1), false),
        "shift+up" => to(moved(-1), true),
        "shift+down" => to(moved(1), true),
        "home" => to(rows.first().cloned(), false),
        "end" => to(rows.last().cloned(), false),
        "pageup" => to(moved(-page), false),
        "pagedown" => to(moved(page), false),
        "mod+space" | "ctrl+space" | "alt+space" => {
            let Some(c) = cursor else { return true };
            w.dev.update(name, |rt| {
                toggle(rt, &c);
                rt.anchor = Some(c.clone());
            });
        }
        "enter" | "mod+down" => run_default(w, name),
        "backspace" | "mod+up" | "alt+up" => go_up(w, name),
        "alt+left" | "mod+[" => go_back(w, name),
        "alt+right" | "mod+]" => go_forward(w, name),
        "f5" | "mod+r" => refresh(w, name),
        "delete" | "mod+backspace" => {
            let picks = w.dev.rt_with(name, picked);
            let paths = if picks.is_empty() { cursor.into_iter().collect() } else { picks };
            ask_delete(w, name, paths);
        }
        "f2" => {
            if let Some(c) = cursor {
                start_rename(w, name, &c);
            }
        }
        "mod+a" => w.dev.update(name, |rt| {
            rt.ticks = rows.clone();
            rt.logcat_tick = false;
        }),
        "escape" => clear_selection(w, name),
        "mod+c" => {
            let picks = w.dev.rt_with(name, picked);
            let paths = if picks.is_empty() { cursor.into_iter().collect() } else { picks };
            if !paths.is_empty() {
                let _ = set_clipboard_text(paths.join("\n"));
                w.say(format!("Copied {}", crate::kit::plural(paths.len(), "path")));
            }
        }
        "mod+f" => w.dev.update(name, |rt| {
            if rt.filter.is_none() {
                rt.filter = Some(String::new());
            }
        }),
        // Letters go to the first name they start, those typed within a second together.
        k if k.chars().count() == 1 => {
            let now = now_ms();
            let typed = side(name, |s| {
                if now.saturating_sub(s.typed.1) > TYPE_AHEAD_MS {
                    s.typed.0.clear();
                }
                s.typed.0.push_str(k);
                s.typed.1 = now;
                s.typed.0.to_lowercase()
            });
            if let Some(r) = rows.iter().find(|r| base(r).to_lowercase().starts_with(&typed)) {
                select_only(w, name, &r.clone());
            }
        }
        _ => return false,
    }
    true
}

// ----- the Shell --------------------------------------------------------------

/// Starts a Shell (a new one replaces the current): its output goes to the
/// Terminal, and a Shell that ends while connected means the connection dropped
/// (or `exit` was typed: then New Shell).
pub fn start_shell(w: Ws, name: &str) {
    let Some(d) = w.dev.get(name) else { return };
    let (old, generation) = side(name, |s| {
        s.shell_gen += 1;
        (s.shell.take(), s.shell_gen)
    });
    // A New Shell starts on an empty screen; the first one goes on under what connecting printed.
    if let Some(o) = old {
        let _ = o.send(ShellIn::Close);
        side(name, |s| s.transcript.clear());
        if let Some(api) = term_api(name) {
            api.reset();
        }
    }
    w.dev.update(name, |rt| {
        rt.shell_ended = false;
        rt.shell_menu = false;
        rt.shell_cwd = None;
    });
    let n = name.to_string();
    w.root.run(|| {
        spawn(async move {
            let r = blocking(move || device::remote().shell(&d, 120, 32)).await.unwrap_or_else(|e| Err(e.to_string()));
            let mut sh = match r {
                Ok(sh) => sh,
                Err(e) => {
                    write_term(&n, format!("Could not start a shell: {e}\r\n").as_bytes());
                    return;
                }
            };
            if side(&n, |s| s.shell_gen) != generation {
                let _ = sh.input.send(ShellIn::Close);
                return;
            }
            side(&n, |s| {
                s.shell = Some(sh.input.clone());
                s.pid = Some(sh.pid.clone());
            });
            while let Some(bytes) = sh.output.recv().await {
                if side(&n, |s| s.shell_gen) != generation {
                    return;
                }
                write_term(&n, &bytes);
            }
            if side(&n, |s| s.shell_gen) != generation {
                return;
            }
            // The Shell ended: the connection dropped, unless the session is still fine (`exit`).
            let d = w.dev.get(&n);
            let alive = match d {
                Some(d) => blocking(move || device::remote().list(&d, "/").is_ok()).await.unwrap_or(false),
                None => false,
            };
            if alive {
                side(&n, |s| s.shell = None);
                write_term(&n, b"\r\n[The shell ended. Right-click: New Shell]\r\n");
                w.dev.update(&n, |rt| rt.shell_ended = true);
            } else {
                lost(w, &n);
            }
        })
    });
}

fn term_api(name: &str) -> Option<std::rc::Rc<TerminalApi>> {
    side(name, |s| s.term).and_then(|t| t.api::<TerminalApi>())
}

/// Shows Shell output and keeps it for a Terminal made later.
fn write_term(name: &str, bytes: &[u8]) {
    side(name, |s| {
        s.transcript.extend_from_slice(bytes);
        if s.transcript.len() > TRANSCRIPT_MAX {
            let cut = s.transcript.len() - TRANSCRIPT_MAX;
            s.transcript.drain(..cut);
        }
    });
    if let Some(api) = term_api(name) {
        api.write_bytes(bytes);
    }
}

/// A line of the Shell's own (not the Device's): what connecting does.
fn say(name: &str, line: &str) {
    write_term(name, format!("{line}\r\n").as_bytes());
}

fn focus_term(name: &str) {
    if let Some(api) = term_api(name) {
        api.focus();
    }
}

/// What is typed in a Device tab's Shell. While connecting it answers the
/// question printed there (a passphrase is not echoed, as `ssh` does;
/// ⌃C cancels); once a connection failed or was cancelled, Enter connects
/// again; else it goes to the Device's shell.
pub fn term_input(w: Ws, name: &str, data: &str) {
    set_list_focus(w.dev, name, false);
    let rt = w.dev.rt_of(name);
    match rt.conn {
        Conn::Connecting => {
            let asking = rt.host_key.is_some() || rt.ask.is_some();
            let echo = rt.host_key.is_some() || rt.ask.as_ref().is_some_and(|q| q.prompts.first().is_some_and(|p| p.1));
            for c in data.chars() {
                match c {
                    '\x03' => {
                        write_term(name, b"^C\r\n");
                        disconnect(w, name);
                        say(name, "Cancelled. Press Enter to connect again.");
                        w.dev.update(name, |rt| rt.log = true);
                        return;
                    }
                    _ if !asking => {}
                    '\r' | '\n' => {
                        let typed = w.dev.rt_of(name).answer;
                        write_term(name, b"\r\n");
                        w.dev.update(name, |rt| rt.answer.clear());
                        if rt.host_key.is_some() {
                            match typed.trim().to_ascii_lowercase().as_str() {
                                "yes" | "y" => trust(w, name, true),
                                "no" | "n" => {
                                    trust(w, name, false);
                                    say(name, "Not trusted.");
                                }
                                _ => write_term(name, b"Please type yes or no: "),
                            }
                        } else {
                            answer(w, name, Some(vec![typed]));
                        }
                        return;
                    }
                    '\x7f' | '\x08' => {
                        let had = w.dev.rt_of(name).answer.pop().is_some();
                        w.dev.update(name, |rt| {
                            rt.answer.pop();
                        });
                        if echo && had {
                            write_term(name, b"\x08 \x08");
                        }
                    }
                    c if !c.is_control() => {
                        w.dev.update(name, |rt| rt.answer.push(c));
                        if echo {
                            write_term(name, c.to_string().as_bytes());
                        }
                    }
                    _ => {}
                }
            }
        }
        Conn::Off => {
            if data.contains(['\r', '\n']) {
                connect(w, name);
            }
        }
        Conn::On | Conn::Lost => shell_input(name, ShellIn::Data(data.as_bytes().to_vec())),
    }
}

/// What the Terminal sends: keys typed, and its size.
pub fn shell_input(name: &str, m: ShellIn) {
    if let Some(sh) = side(name, |s| s.shell.clone()) {
        let _ = sh.send(m);
    }
}

/// The Terminal of a Device tab was made: it shows what the Shell printed so far.
pub fn attach_term(name: &str, r: ComponentRef<Terminal>) {
    side(name, |s| s.term = Some(r));
    let name = name.to_string();
    // Its API is there once it is mounted.
    set_timeout(Duration::from_millis(1), move || {
        let bytes = side(&name, |s| s.transcript.clone());
        if let Some(api) = term_api(&name) {
            api.write_bytes(&bytes);
            // Typing goes to the Shell: a question of connecting is answered there.
            api.focus();
        }
    });
}

pub fn clear_shell(name: &str) {
    side(name, |s| s.transcript.clear());
    if let Some(api) = term_api(name) {
        api.reset();
    }
    // Ask the shell for a fresh prompt.
    shell_input(name, ShellIn::Data(b"\x0c".to_vec()));
}

/// The text the Terminal shows (for tests and Copy).
pub fn shell_text(name: &str) -> String {
    term_api(name).map(|a| a.text()).unwrap_or_default()
}

/// Files follows the Shell: when the Shell's folder changes (`cd`), Files
/// lists it. The folder the Shell starts in does not move Files away from
/// the Default Logs; `now` (the toggle was turned on) goes there at once.
pub fn sync_cwd(w: Ws, name: &str, now: bool) {
    let wanted = w.dev.rt_with(name, |rt| rt.follow_cwd && rt.conn == Conn::On && rt.dock && rt.panel == DPanel::Files && !device::is_glob(&rt.path));
    if !wanted {
        return;
    }
    let Some(d) = w.dev.get(name) else { return };
    if d.kind != Kind::Ssh {
        return;
    }
    let Some(pid) = side(name, |s| s.pid.as_ref().map(|p| p.load(Ordering::SeqCst))) else { return };
    let n = name.to_string();
    spawn(async move {
        let cwd = blocking(move || device::remote().shell_cwd(&d, pid)).await.ok().flatten();
        let Some(cwd) = cwd else { return };
        let (known, follow, dir, on) = w.dev.rt_with(&n, |rt| (rt.shell_cwd.clone(), rt.follow_cwd, rt.dir.clone(), rt.conn == Conn::On));
        let moved = known.as_ref().is_some_and(|c| c != &cwd);
        // Written only when it changed: `update` wakes every reader of `w.dev.rt`, and this runs every 1.5 s.
        if known.as_ref() != Some(&cwd) {
            w.dev.update(&n, |rt| rt.shell_cwd = Some(cwd.clone()));
        }
        if (moved || now) && follow && dir != cwd && on {
            list(w, &n, &cwd);
        }
    });
}

/// Add Device: the dialog with the Device Settings form, SSH chosen, nothing saved until Add
/// ([`add_dialog`]).
pub fn add_device(w: Ws) {
    add_dialog::open_empty(w);
}

/// The menu of a Device's row in the dock (right click): Duplicate, Copy
/// address, Delete Device…. Nothing that connects, disconnects or opens
/// Settings: a double click, a click and the tab's status bar do those.
pub fn row_menu(w: Ws, name: &str, at: Point<Points>) {
    let (a, b, c) = (name.to_string(), name.to_string(), name.to_string());
    let items = vec![
        MenuItem::new("Duplicate").on_select(move || duplicate(w, &a)),
        MenuItem::new("Copy address").on_select(move || copy_address(w, &b)),
        MenuItem::separator(),
        MenuItem::new("Delete Device…").on_select(move || w.dev.deleting.set(Some(c.clone()))),
    ];
    let _ = popup_menu_at(items, at);
}

/// Duplicate: the Add Device dialog filled from `name` (see [`Store::copy_of`]); the copy is saved
/// when Add is pressed, not before, and is not connected.
pub fn duplicate(w: Ws, name: &str) {
    match Store::load().copy_of(name) {
        Ok(d) => add_dialog::open(w, d, Some(name.to_string())),
        Err(e) => w.say(format!("Could not duplicate: {e}")),
    }
}

/// Copy address: the Device's whole address on the clipboard.
pub fn copy_address(w: Ws, name: &str) {
    let Some(d) = w.dev.get(name) else { return };
    let addr = d.copy_address();
    let _ = set_clipboard_text(addr.clone());
    w.say(format!("Copied {addr}"));
}

/// Deletes a Device, from Device Settings' Remove or its row's Delete
/// Device…: its tab disconnects and closes; a Live Log Space reading it
/// keeps the lines it has.
pub fn remove(w: Ws, name: &str) {
    w.dev.deleting.set(None);
    disconnect(w, name);
    let mut store = Store::load();
    match store.remove(name) {
        Ok(()) => {
            // A browser's hub goes with its Device (a source reading a tab keeps its own clone).
            browser::drop_hub(name);
            w.close_page(&Page::Device(name.to_string()));
            w.dev.rt.update(|m| {
                m.remove(name);
            });
            w.dev.drafts.update(|m| {
                m.remove(name);
            });
            w.dev.reload();
            w.say(format!("Deleted {name}"));
        }
        Err(e) => w.say(format!("Could not delete: {e}")),
    }
}

pub fn import_ssh_config(w: Ws) {
    // The same run as "Devices: Import from ~/.ssh/config".
    if let Err(e) = cmds::import_ssh(&crate::cmd_ctx::Ctx::shown(w)) {
        w.say(e);
    }
}

/// Quick Connect from the Open picker: saves `user@host[:port][:/path]` as
/// a Device (made if new) and gives its name and the path typed, without
/// leaving the picker, which then lists the Device. A new Device signs in as
/// `sign_in` (a key file: `~/.ssh/id_ed25519`, else `id_rsa`), through the
/// Jump Server `jump` when one is given. A Device already saved keeps its own.
/// "Workspace: Quick Connect…" with `address` saves it here too
/// (`devices::cmds`); `Err` says why it could not.
pub fn quick_save(w: Ws, typed: &str, sign_in: device::SignIn, jump: Option<String>) -> Result<(String, Option<String>), String> {
    let mut store = Store::load();
    let before: Vec<String> = store.devices().into_iter().map(|d| d.name).collect();
    match store.quick_connect(typed) {
        Ok((name, path)) => {
            let new = !before.contains(&name);
            if new && (sign_in != device::SignIn::Agent || jump.is_some()) {
                if let Some(mut d) = store.devices().into_iter().find(|d| d.name == name) {
                    d.sign_in = sign_in;
                    if sign_in == device::SignIn::Key {
                        let ssh = crate::picker::home().join(".ssh");
                        let key = ["id_ed25519", "id_ecdsa", "id_rsa"].iter().map(|k| ssh.join(k)).find(|p| p.is_file()).unwrap_or_else(|| ssh.join("id_ed25519"));
                        d.key_path = key.display().to_string();
                    }
                    d.jump = jump;
                    if let Err(e) = store.put(&name, &d) {
                        w.say(e);
                    }
                }
            }
            w.dev.reload();
            w.dev.quick.set(None);
            if let Some(p) = &path {
                w.dev.update(&name, |rt| {
                    rt.path = p.clone();
                    rt.dir = device::dir_of(&p);
                });
            }
            Ok((name, path))
        }
        Err(e) => Err(e),
    }
}

pub fn quick_connect(w: Ws, typed: &str) {
    let mut store = Store::load();
    match store.quick_connect(typed) {
        Ok((name, path)) => {
            w.dev.reload();
            w.dev.quick.set(None);
            if let Some(p) = path {
                w.dev.update(&name, |rt| {
                    rt.path = p.clone();
                    rt.dir = device::dir_of(&p);
                });
            }
            open(w, &name);
        }
        Err(e) => w.say(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[PathBuf]) -> Vec<String> {
        v.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn a_download_takes_a_name_no_file_and_no_running_download_has() {
        let to = std::env::temp_dir().join(format!("log_nsh_targets_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&to);
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join("app.log"), "mine").unwrap();
        let f = |p: &str| vec![p.to_string()];

        // The folder has the name: the Device's name goes in front.
        let a = targets_in(&to, "prod-2", &f("/var/log/app.log"));
        assert_eq!(names(&a), ["prod-2-app.log"]);
        // The same file again while the first still runs: then a number.
        let b = targets_in(&to, "prod-2", &f("/var/log/app.log"));
        assert_eq!(names(&b), ["prod-2-app.log-2"]);
        // Another Device's `app.log`, started together with those: its own file.
        let c = targets_in(&to, "prod-3", &f("/var/log/app.log"));
        assert_eq!(names(&c), ["prod-3-app.log"]);

        // A name the folder does not have is kept; a second Device asking
        // while that download runs gets another.
        let d = targets_in(&to, "prod-2", &f("/var/log/db.log"));
        let e = targets_in(&to, "prod-3", &f("/var/log/db.log"));
        assert_eq!((names(&d), names(&e)), (vec!["db.log".to_string()], vec!["prod-3-db.log".to_string()]));
        // Two files of one download with the same name are two files.
        let g = targets_in(&to, "prod-2", &["/a/x.log".to_string(), "/b/x.log".to_string()]);
        assert_eq!(names(&g), ["prod-2-x.log", "prod-2-x.log-2"]);

        // Ended without a file (it failed): the name is free again.
        for p in a.iter().chain(&b).chain(&c).chain(&d).chain(&e).chain(&g) {
            download_ended(p);
        }
        assert_eq!(names(&targets_in(&to, "prod-3", &f("/var/log/db.log"))), ["db.log"]);
        download_ended(&to.join("db.log"));
        let _ = std::fs::remove_dir_all(&to);
    }
}
