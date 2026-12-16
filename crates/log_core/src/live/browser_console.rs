//! `BrowserConsoleSource`: the console of Chrome, Edge or Brave tabs, read as
//! lines like a file that is being written (openspec change `browser-console`).
//!
//! # Using it
//!
//! One source reads one thing: a tab, or every tab whose URL matches a URL
//! Pattern. Build it with what the app has, and `spawn` it (`LineSource`):
//!
//! ```ignore
//! let source = BrowserConsoleSource::new(
//!     hub,        // BrowserHub of the Device Browser: one connection for all its sources
//!     runtime,    // tokio Handle: the hub runs on it, and so does the source
//!     BrowserFollow::Tab { target_id: Some(id), url },   // or UrlPattern("localhost:3000/*")
//!     claims,     // TabClaims shared by every source of this hub
//!     window,     // Live Window: the most lines held while Paused
//! )
//! .with_previous(last_lines_of_the_remote_cache); // optional, see below
//! let latest_url = source.latest_url();           // read it to save `last_url`
//! let handle = source.spawn();                    // SourceHandle: events and commands
//! ```
//!
//! What the caller gives:
//! - `hub`: a [`BrowserHub`] (one per Device Browser). The source never
//!   connects by itself.
//! - `follow`: [`BrowserFollow::Tab`] with the `target_id` of the tab just
//!   ticked (`None` when the app opened again: ids do not outlive the
//!   browser) and its URL (the saved `last_url`); or
//!   [`BrowserFollow::UrlPattern`].
//! - `claims`: a [`TabClaims`], one for all sources of a hub, so that two
//!   sources never read the same tab (`pick_tab`: "first tab at the URL that
//!   no other source has").
//! - `window`: the Live Window, as for a Remote Command.
//! - The Remote Cache is the app's, as for a Remote Command: it stores the
//!   `Append`ed lines. What the source needs from it is `with_previous`, the
//!   last lines it kept, oldest first: their last time is the mark below
//!   which a message the browser sends again is dropped.
//!
//! What it gives:
//! - `SourceEvent::Append`: a line, then its Continuation Lines, in one
//!   event (`browser_console::line_from_event`). Never `Tail`: a browser has
//!   no lines before the source began (what `Runtime.enable` sends again is
//!   what V8 still holds).
//! - `SourceEvent::Break`: `Reloaded` and `Navigated { url }` when the main
//!   frame of a tab reloads or moves (no new Generation: the line numbers go
//!   on); `Disconnected` when the connection to the browser is lost.
//! - `SourceEvent::Status`: `Connecting`; `Live` while a tab is attached;
//!   `Reconnecting` while the connection is lost; `WaitingForFile` while no
//!   tab matches (it keeps its lines and reads when one does); `Gone` when
//!   the tab it follows was closed (a `BrowserTab` only: a URL Pattern is
//!   never Gone); `Error(why)` when the browser cannot be used (not
//!   Chromium, the hub gave up), until `SourceCommand::Reconnect`.
//! - `SourceEvent::Problem`: a tab that could not be attached.
//!
//! Where the latest URL is: [`LatestUrl::get`] (from
//! `BrowserConsoleSource::latest_url`, a handle that stays valid after
//! `spawn`). For a `Tab` it is the URL of the tab as the browser last said it,
//! `pushState` included, which is what a source saves as `last_url` and what
//! it finds its tab by after a reconnect. For a URL Pattern it stays empty.
//!
//! Commands: `Pause`, `Resume`, `SetWindow` and `Clear` as a Remote Command
//! has them (`Clear` changes nothing here: the app drops the lines it holds,
//! the numbers go on); `Reconnect` asks the hub to connect now and clears an
//! error; `Close` ends the source and lets go of its tabs. A Restart, Replace
//! or Restart on exit means nothing to a browser and is ignored.
//!
//! # How it follows a tab
//!
//! - A reload or move to another page clears the execution contexts of the
//!   main frame (`Runtime.executionContextsCleared`; an iframe or worker
//!   clearing its own does not count). The Break is decided with the URL the
//!   tab says (`Target.targetInfoChanged`), which may come before or after
//!   the clear: the same URL as before is "reloaded", another "navigated to
//!   <url>". A move says its URL within `NAV_WINDOW`, else it is taken as a
//!   reload. `pushState` changes the URL without clearing: only the latest URL
//!   is updated.
//! - Closing the tab ends its stream with `Destroyed`: Gone. When the same
//!   happens after the connection was lost, it is the browser that started
//!   again with other tab ids: the source finds its tab by its latest URL
//!   (fragment aside) among the tabs no other source has, and waits for it
//!   when it is not there yet.
//! - A tab attached again has its old messages sent again by
//!   `Runtime.enable`: those not newer than the last line kept (to the
//!   millisecond) are dropped, until the first one that is newer.

use super::source::{
    BreakKind, Inbox, LineSource, Outbox, SourceCommand, SourceEvent, SourceHandle, SourceStatus, remote_channels,
};
use crate::browser_console::line_from_event;
use crate::cdp::url::{UrlMatcher, pick_tab};
use crate::cdp::{BrowserHub, ConsoleEvent, EVENT_CONTEXTS_CLEARED, EventSource, HubState, HubStatus, TabEvent, TabInfo, TabKind};
use async_channel::{Receiver, Sender};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::AbortHandle;
use tokio::time::Instant;

/// How long a page move has to say its URL: the clear of the contexts and
/// the tab's new URL come in either order, so a Break waits this long for the
/// other one before it is drawn with the URL it has.
pub const NAV_WINDOW: Duration = Duration::from_millis(300);

/// Chrome clears the contexts of the main frame twice for one reload or move,
/// a few milliseconds apart (seen with Chrome 159: 4 ms and 5 ms): a clear
/// this soon after the last is that one.
const SAME_CLEAR: Duration = Duration::from_millis(50);

/// What a source reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserFollow {
    /// One tab. It is followed by its id while the browser runs, and by `url`
    /// (kept up to date: see [`LatestUrl`]) after the browser or the
    /// connection came back.
    Tab {
        /// The `targetId`, when the tab was just picked from the list.
        target_id: Option<String>,
        /// Its URL now (when saved, the `last_url`).
        url: String,
    },
    /// Every tab whose `host/path` matches the glob, those opened later too
    /// (`cdp::url::UrlMatcher`).
    UrlPattern(String),
}

/// The tabs the sources of one hub read, so that no tab is read twice (the
/// hub gives one stream per tab). Clone it into every source of a hub.
#[derive(Debug, Clone, Default)]
pub struct TabClaims {
    held: Arc<Mutex<HashMap<String, u64>>>,
}

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

impl TabClaims {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a source reads the tab `target_id` now.
    pub fn is_claimed(&self, target_id: &str) -> bool {
        self.held.lock().unwrap().contains_key(target_id)
    }

    fn claim(&self, target_id: &str, owner: u64) {
        self.held.lock().unwrap().insert(target_id.to_string(), owner);
    }

    /// Let go of a tab, unless another source took it since.
    fn release(&self, target_id: &str, owner: u64) {
        let mut held = self.held.lock().unwrap();
        if held.get(target_id) == Some(&owner) {
            held.remove(target_id);
        }
    }
}

/// The latest URL of the tab a source follows, from the source and for the
/// app (see the module docs). Clone freely.
#[derive(Debug, Clone, Default)]
pub struct LatestUrl {
    url: Arc<Mutex<String>>,
}

impl LatestUrl {
    pub fn get(&self) -> String {
        self.url.lock().unwrap().clone()
    }

    fn set(&self, url: &str) {
        let mut held = self.url.lock().unwrap();
        if *held != url {
            *held = url.to_string();
        }
    }
}

/// The console of one tab, or of the tabs at a URL Pattern, as a live source.
pub struct BrowserConsoleSource {
    hub: BrowserHub,
    runtime: tokio::runtime::Handle,
    follow: BrowserFollow,
    claims: TabClaims,
    window: usize,
    previous: Vec<String>,
    latest: LatestUrl,
}

impl BrowserConsoleSource {
    pub fn new(
        hub: BrowserHub,
        runtime: tokio::runtime::Handle,
        follow: BrowserFollow,
        claims: TabClaims,
        window: usize,
    ) -> Self {
        let latest = LatestUrl::default();
        if let BrowserFollow::Tab { url, .. } = &follow {
            latest.set(url);
        }
        BrowserConsoleSource { hub, runtime, follow, claims, window, previous: Vec::new(), latest }
    }

    /// The last lines of the Remote Cache of the source (stored text, oldest
    /// first, Continuation Lines too): messages the browser sends again that
    /// are not newer than the last of them are dropped.
    pub fn with_previous(mut self, lines: Vec<String>) -> Self {
        self.previous = lines;
        self
    }

    /// Where to read the URL of the tab the source follows (valid after
    /// `spawn`).
    pub fn latest_url(&self) -> LatestUrl {
        self.latest.clone()
    }
}

impl LineSource for BrowserConsoleSource {
    fn spawn(self) -> SourceHandle {
        let (events, commands, handle) = remote_channels();
        let runtime = self.runtime.clone();
        runtime.spawn(async move { Live::new(self, events, commands).run().await });
        handle
    }
}

// ─── Times ───────────────────────────────────────────────────────────────────

/// A time of a line, in milliseconds, as the stored text has it (the text
/// shows whole milliseconds: what is more is cut).
fn stored_ms(timestamp_ms: f64) -> i64 {
    ((timestamp_ms * 1000.0).round() as i64).div_euclid(1000)
}

/// The time of the last line of `lines` that has one (a Continuation Line has
/// none), in milliseconds.
fn last_stored_ms(lines: &[String]) -> Option<i64> {
    lines.iter().rev().find_map(|line| {
        if line.starts_with(char::is_whitespace) {
            return None;
        }
        let stamp = line.split('\t').next()?;
        chrono::DateTime::parse_from_rfc3339(stamp).ok().map(|t| t.timestamp_millis())
    })
}

// ─── State ───────────────────────────────────────────────────────────────────

/// What a tab stream says, tagged with the stream it is from.
struct Tagged {
    tab: String,
    /// Which stream of that tab: a stream that was let go of can still have
    /// events on their way.
    gen_no: u64,
    /// `None`: the stream ended.
    event: Option<TabEvent>,
}

/// A move to another page that is waiting for its URL.
struct Nav {
    /// The URL of the tab before.
    old: String,
    deadline: Instant,
}

/// A tab being read.
struct Reader {
    gen_no: u64,
    task: AbortHandle,
    /// The URL of the tab now.
    url: String,
    /// The URL before the last change, and when it changed.
    prev_url: String,
    changed_at: Option<Instant>,
    /// When the last clear of the main frame was taken as a reload or a move.
    last_clear: Option<Instant>,
    attached: bool,
    /// The tab is a service worker or a shared worker: a browser stops one
    /// that is idle and makes another at the same URL when it is needed, so
    /// its closing is not the end of the source.
    worker: bool,
    /// The connection was lost while it was attached.
    lost: bool,
    /// The last time (ms) of a line of this tab that was kept, or the time of
    /// the last line the Remote Cache holds.
    watermark: Option<i64>,
    /// Messages not newer than `watermark` are dropped until one is newer:
    /// the browser sends its old messages again when a tab is attached.
    replaying: bool,
    nav: Option<Nav>,
}

enum Mode {
    Tab { explicit: Option<String> },
    Pattern(Result<UrlMatcher, String>),
}

struct Live {
    hub: BrowserHub,
    runtime: tokio::runtime::Handle,
    mode: Mode,
    claims: TabClaims,
    owner: u64,
    events: Outbox,
    commands: Inbox,
    /// To read the tabs and the connection (the loop waits on its own clone).
    hub_view: watch::Receiver<HubState>,
    merged_tx: Sender<Tagged>,
    merged_rx: Receiver<Tagged>,
    readers: HashMap<String, Reader>,
    next_gen: u64,
    latest: LatestUrl,
    /// A `Tab` whose tab was closed.
    gone: bool,
    /// Why it cannot read (a tab that could not be attached), until
    /// Reconnect.
    error: Option<String>,
    /// Tabs that could not be attached: not tried again until Reconnect.
    failed: HashSet<String>,
    /// The last time (ms) that is stored: the mark a tab starts from.
    seed: Option<i64>,
    last_status: Option<SourceStatus>,
    // The Live Window, as in a Remote Command.
    window: usize,
    paused: bool,
    queue: VecDeque<String>,
    dropped: u32,
}

impl Live {
    fn new(source: BrowserConsoleSource, events: Outbox, commands: Inbox) -> Live {
        let BrowserConsoleSource { hub, runtime, follow, claims, window, previous, latest } = source;
        let mode = match follow {
            BrowserFollow::Tab { target_id, .. } => Mode::Tab { explicit: target_id },
            BrowserFollow::UrlPattern(pattern) => Mode::Pattern(UrlMatcher::new(&pattern)),
        };
        let (merged_tx, merged_rx) = async_channel::bounded(1024);
        Live {
            hub_view: hub.subscribe(),
            hub,
            runtime,
            mode,
            claims,
            owner: NEXT_OWNER.fetch_add(1, Ordering::Relaxed),
            events,
            commands,
            merged_tx,
            merged_rx,
            readers: HashMap::new(),
            next_gen: 0,
            latest,
            gone: false,
            error: None,
            failed: HashSet::new(),
            seed: last_stored_ms(&previous),
            last_status: None,
            window,
            paused: false,
            queue: VecDeque::new(),
            dropped: 0,
        }
    }

    fn is_tab(&self) -> bool {
        matches!(self.mode, Mode::Tab { .. })
    }

    async fn run(mut self) {
        self.last_status = Some(SourceStatus::Connecting);
        self.events.push(SourceEvent::Status(SourceStatus::Connecting));
        self.reconcile();
        self.refresh_status();
        let merged = self.merged_rx.clone();
        let commands = self.commands.clone();
        let mut hub_wait = self.hub_view.clone();
        loop {
            // Backpressure: what the last event gave is taken by the app
            // before more is read.
            self.events.flush().await;
            if self.events.is_closed() {
                return;
            }
            let deadline = self.nav_deadline();
            let timer = async {
                match deadline {
                    Some(d) => tokio::time::sleep_until(d).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                tagged = merged.recv() => {
                    if let Ok(tagged) = tagged {
                        self.on_tagged(tagged);
                    }
                }
                changed = hub_wait.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    self.reconcile();
                }
                command = commands.recv() => {
                    if !self.on_command(command.unwrap_or(SourceCommand::Close)) {
                        return;
                    }
                }
                _ = timer => self.resolve_due_navs(),
            }
            self.refresh_status();
        }
    }

    // ---- what to read ----

    /// Attach to the tabs that should be read and are not.
    fn reconcile(&mut self) {
        let tabs: Vec<TabInfo> = self.hub_view.borrow().tabs.clone();
        let wanted: Vec<(String, String)> = match &mut self.mode {
            Mode::Tab { explicit } => {
                if self.gone || self.error.is_some() || !self.readers.is_empty() {
                    return;
                }
                let id = match explicit.take() {
                    Some(id) => Some(id),
                    None => {
                        let url = self.latest.get();
                        let claims = &self.claims;
                        pick_tab(&url, tabs.iter().map(|t| (t.target_id.as_str(), t.url.as_str())), |id| claims.is_claimed(id))
                            .map(str::to_string)
                    }
                };
                match id {
                    Some(id) => {
                        let url = tabs.iter().find(|t| t.target_id == id).map(|t| t.url.clone()).unwrap_or_default();
                        vec![(id, url)]
                    }
                    None => Vec::new(),
                }
            }
            Mode::Pattern(Ok(matcher)) => tabs
                .iter()
                .filter(|t| t.kind == TabKind::Page && matcher.is_match(&t.url))
                .filter(|t| !self.readers.contains_key(&t.target_id))
                .filter(|t| !self.claims.is_claimed(&t.target_id) && !self.failed.contains(&t.target_id))
                .map(|t| (t.target_id.clone(), t.url.clone()))
                .collect(),
            Mode::Pattern(Err(_)) => Vec::new(),
        };
        for (id, url) in wanted {
            self.open_reader(&id, url);
        }
    }

    fn open_reader(&mut self, id: &str, url: String) {
        self.next_gen += 1;
        let gen_no = self.next_gen;
        self.claims.claim(id, self.owner);
        let stream = self.hub.open_tab(id);
        let tx = self.merged_tx.clone();
        let tab = id.to_string();
        let task = self.runtime.spawn(async move {
            while let Some(event) = stream.recv().await {
                if tx.send(Tagged { tab: tab.clone(), gen_no, event: Some(event) }).await.is_err() {
                    return;
                }
            }
            let _ = tx.send(Tagged { tab, gen_no, event: None }).await;
        });
        self.readers.insert(
            id.to_string(),
            Reader {
                gen_no,
                task: task.abort_handle(),
                url,
                prev_url: String::new(),
                changed_at: None,
                last_clear: None,
                attached: false,
                worker: false,
                lost: false,
                watermark: self.seed,
                replaying: false,
                nav: None,
            },
        );
    }

    /// Let go of a tab: its stream is dropped, which detaches the hub.
    fn remove_reader(&mut self, id: &str) -> Option<Reader> {
        let reader = self.readers.remove(id)?;
        reader.task.abort();
        self.claims.release(id, self.owner);
        Some(reader)
    }

    // ---- what the tabs say ----

    fn on_tagged(&mut self, tagged: Tagged) {
        let Tagged { tab, gen_no, event } = tagged;
        if self.readers.get(&tab).is_none_or(|r| r.gen_no != gen_no) {
            return;
        }
        match event {
            // The stream ended with no last word: the hub or another source
            // took the tab. Wait for the next change of the tab list.
            None => {
                self.remove_reader(&tab);
            }
            Some(TabEvent::Attached { tab: info, .. }) => {
                if let Some(r) = self.readers.get_mut(&tab) {
                    r.attached = true;
                    r.worker = info.kind.is_worker();
                    r.lost = false;
                    r.replaying = true;
                    r.nav = None;
                    r.url = info.url.clone();
                }
                self.note_url(&info.url);
            }
            Some(TabEvent::Console(console)) => self.on_console(&tab, console),
            Some(TabEvent::InfoChanged(info)) => {
                let mut due = false;
                if let Some(r) = self.readers.get_mut(&tab) {
                    if r.url != info.url {
                        r.prev_url = std::mem::replace(&mut r.url, info.url.clone());
                        r.changed_at = Some(Instant::now());
                    }
                    due = r.nav.as_ref().is_some_and(|n| n.old != r.url);
                }
                self.note_url(&info.url);
                if due {
                    self.resolve_nav(&tab);
                }
            }
            Some(TabEvent::ConnectionLost) => {
                let was_out = self.readers.values().any(|r| r.lost);
                if let Some(r) = self.readers.get_mut(&tab) {
                    r.lost = true;
                    r.attached = false;
                    r.nav = None;
                }
                if !was_out {
                    self.events.push(SourceEvent::Break { kind: BreakKind::Disconnected });
                }
            }
            Some(TabEvent::Destroyed) => {
                let reader = self.remove_reader(&tab);
                let (after_loss, worker) = reader.map_or((false, false), |r| (r.lost, r.worker));
                // A tab that is not there after a reconnect is one of a
                // browser that started again: find it by its URL. A worker
                // that stopped is made again by the browser with another id:
                // find it by its URL too. Else the tab was closed.
                if self.is_tab() && !after_loss && !worker {
                    self.gone = true;
                }
                self.reconcile();
            }
            Some(TabEvent::Failed(why)) => {
                self.remove_reader(&tab);
                self.failed.insert(tab);
                self.events.push(SourceEvent::Problem(why.clone()));
                if self.is_tab() {
                    self.error = Some(why);
                }
            }
        }
    }

    /// The URL a `Tab` source finds its tab by.
    fn note_url(&self, url: &str) {
        if self.is_tab() && !url.is_empty() {
            self.latest.set(url);
        }
    }

    fn on_console(&mut self, tab: &str, console: ConsoleEvent) {
        let ConsoleEvent { source, method, params } = console;
        if method == EVENT_CONTEXTS_CLEARED {
            if source == EventSource::Tab {
                self.begin_nav(tab);
            }
            return;
        }
        let Some(line) = line_from_event(&method, &params) else { return };
        let ms = stored_ms(line.timestamp_ms);
        let Some(reader) = self.readers.get_mut(tab) else { return };
        if reader.replaying {
            if reader.watermark.is_some_and(|w| ms <= w) {
                return;
            }
            reader.replaying = false;
        }
        reader.watermark = Some(reader.watermark.map_or(ms, |w| w.max(ms)));
        if self.is_tab() {
            self.seed = Some(self.seed.map_or(ms, |s| s.max(ms)));
        }
        // The Break of a move comes before the first line of the new page.
        self.resolve_nav(tab);
        self.deliver(line.lines().map(str::to_string).collect());
    }

    // ---- Breaks of a reload or a move ----

    /// The contexts of the main frame were cleared: a reload or a move.
    fn begin_nav(&mut self, tab: &str) {
        let Some(r) = self.readers.get_mut(tab) else { return };
        if r.nav.is_some() || r.last_clear.is_some_and(|at| at.elapsed() < SAME_CLEAR) {
            return;
        }
        r.last_clear = Some(Instant::now());
        // The new URL may have come just before this: the old one is the
        // one it replaced.
        let old = match r.changed_at {
            Some(at) if at.elapsed() < NAV_WINDOW => r.prev_url.clone(),
            _ => r.url.clone(),
        };
        let moved = old != r.url;
        r.nav = Some(Nav { old, deadline: Instant::now() + NAV_WINDOW });
        if moved {
            self.resolve_nav(tab);
        }
    }

    /// Draw the Break of a reload or move, with the URL the tab has now.
    fn resolve_nav(&mut self, tab: &str) {
        let Some(r) = self.readers.get_mut(tab) else { return };
        let Some(nav) = r.nav.take() else { return };
        r.changed_at = None;
        if r.url == nav.old {
            self.events.push(SourceEvent::Break { kind: BreakKind::Reloaded });
        } else {
            self.events.push(SourceEvent::Navigated { url: r.url.clone() });
        }
    }

    fn nav_deadline(&self) -> Option<Instant> {
        self.readers.values().filter_map(|r| r.nav.as_ref().map(|n| n.deadline)).min()
    }

    fn resolve_due_navs(&mut self) {
        let now = Instant::now();
        let due: Vec<String> = self
            .readers
            .iter()
            .filter(|(_, r)| r.nav.as_ref().is_some_and(|n| n.deadline <= now))
            .map(|(id, _)| id.clone())
            .collect();
        for id in due {
            self.resolve_nav(&id);
        }
    }

    // ---- status ----

    fn status(&self) -> SourceStatus {
        if self.gone {
            return SourceStatus::Gone;
        }
        if let Some(why) = &self.error {
            return SourceStatus::Error(why.clone());
        }
        if let Mode::Pattern(Err(why)) = &self.mode {
            return SourceStatus::Error(why.clone());
        }
        let hub = self.hub_view.borrow().status.clone();
        let reading = self.readers.values().any(|r| r.attached);
        match hub {
            HubStatus::Failed { error } => SourceStatus::Error(error),
            HubStatus::Retrying { .. } => SourceStatus::Reconnecting,
            _ if self.readers.values().any(|r| r.lost) => SourceStatus::Reconnecting,
            _ if reading => SourceStatus::Live,
            HubStatus::Connecting => SourceStatus::Connecting,
            HubStatus::Connected { .. } if self.readers.is_empty() => SourceStatus::WaitingForFile,
            HubStatus::Connected { .. } => SourceStatus::Connecting,
        }
    }

    fn refresh_status(&mut self) {
        let status = self.status();
        if self.last_status.as_ref() != Some(&status) {
            self.last_status = Some(status.clone());
            self.events.push(SourceEvent::Status(status));
        }
    }

    // ---- commands of the app ----

    /// `false` when the source is closed.
    fn on_command(&mut self, command: SourceCommand) -> bool {
        match command {
            SourceCommand::Close => return false,
            SourceCommand::Reconnect => {
                self.error = None;
                self.failed.clear();
                self.hub.reconnect();
                self.reconcile();
            }
            SourceCommand::Pause => self.paused = true,
            SourceCommand::Resume => {
                self.paused = false;
                self.flush_queue();
            }
            SourceCommand::SetWindow(n) => {
                self.window = n;
                self.trim_queue();
            }
            // The app drops the lines it holds; the numbers go on.
            SourceCommand::Clear => {}
            // A browser has nothing to run again, and no command to replace.
            SourceCommand::Restart | SourceCommand::SetRestartOnExit(_) | SourceCommand::Replace { .. } => {}
        }
        true
    }

    // ---- Live Window (as in a Remote Command) ----

    fn trim_queue(&mut self) {
        let keep = self.window.max(1);
        while self.queue.len() > keep {
            self.queue.pop_front();
            self.dropped += 1;
        }
    }

    /// Send what was held while Paused.
    fn flush_queue(&mut self) {
        if self.dropped > 0 {
            self.events.push(SourceEvent::Break { kind: BreakKind::Skipped(self.dropped) });
            self.dropped = 0;
        }
        if !self.queue.is_empty() {
            let lines: Vec<String> = self.queue.drain(..).collect();
            self.send_lines(lines);
        }
    }

    /// Give lines to the app now, or hold them while Paused.
    fn deliver(&mut self, lines: Vec<String>) {
        if lines.is_empty() {
            return;
        }
        if self.paused {
            self.queue.extend(lines);
            self.trim_queue();
        } else {
            self.send_lines(lines);
        }
    }

    fn send_lines(&self, lines: Vec<String>) {
        self.events.push(SourceEvent::Append { lines, bytes: Vec::new(), streams: None, arrival_ms: None });
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        for (id, reader) in self.readers.drain() {
            reader.task.abort();
            self.claims.release(&id, self.owner);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdp::fake::{FakeBrowser, FakeConn, target};
    use crate::cdp::{EVENT_CONSOLE_API, EVENT_EXCEPTION, HubConfig, is_allowed};
    use serde_json::{Value, json};

    const WAIT: Duration = Duration::from_secs(5);
    /// 2026-12-15T10:05:12.481Z.
    const T0: f64 = 1_797_329_112_481.0;
    const CART: &str = "http://localhost:3000/cart";
    const CHECKOUT: &str = "http://localhost:3000/checkout";

    fn fast() -> HubConfig {
        HubConfig {
            backoff_first: Duration::from_millis(20),
            backoff_max: Duration::from_millis(50),
            give_up_after: Duration::from_secs(60),
        }
    }

    async fn connected(targets: &[Value]) -> (FakeBrowser, FakeConn, BrowserHub) {
        let mut fake = FakeBrowser::start().await;
        let hub = BrowserHub::spawn_with(&tokio::runtime::Handle::current(), fake.endpoint.clone(), fast());
        let mut server = fake.accept().await;
        server.handshake(targets).await;
        let mut rx = hub.subscribe();
        let ready = tokio::time::timeout(WAIT, rx.wait_for(|s| matches!(s.status, HubStatus::Connected { .. }))).await;
        drop(ready.expect("connected in time").expect("hub alive"));
        (fake, server, hub)
    }

    fn page(id: &str, url: &str) -> Value {
        target(id, "page", url, "Title")
    }

    fn source(hub: &BrowserHub, follow: BrowserFollow) -> BrowserConsoleSource {
        BrowserConsoleSource::new(hub.clone(), tokio::runtime::Handle::current(), follow, TabClaims::new(), 1000)
    }

    fn tab(id: Option<&str>, url: &str) -> BrowserFollow {
        BrowserFollow::Tab { target_id: id.map(str::to_string), url: url.to_string() }
    }

    fn log(ts: f64, message: &str) -> Value {
        json!({ "type": "log", "args": [{ "type": "string", "value": message }], "timestamp": ts })
    }

    /// The stored text of `log(ts, message)`.
    fn text(ts: f64, message: &str) -> String {
        line_from_event(EVENT_CONSOLE_API, &log(ts, message)).expect("a line").text
    }

    async fn recv(handle: &SourceHandle) -> SourceEvent {
        tokio::time::timeout(WAIT, handle.events.recv()).await.expect("event in time").expect("source open")
    }

    /// The next event that is not a Status.
    async fn next(handle: &SourceHandle) -> SourceEvent {
        loop {
            match recv(handle).await {
                SourceEvent::Status(_) => {}
                other => return other,
            }
        }
    }

    /// Statuses until `want` (any other event on the way is skipped).
    async fn status(handle: &SourceHandle, want: SourceStatus) {
        loop {
            if let SourceEvent::Status(got) = recv(handle).await {
                if got == want {
                    return;
                }
            }
        }
    }

    async fn append(handle: &SourceHandle) -> Vec<String> {
        match next(handle).await {
            SourceEvent::Append { lines, .. } => lines,
            other => panic!("expected lines, got {other:?}"),
        }
    }

    async fn quiet() {
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    // ---- lines ----

    #[tokio::test]
    async fn the_lines_of_a_tab_are_appended() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;
        status(&handle, SourceStatus::Live).await;

        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0, "hello")).await;
        server
            .event(
                Some("S1"),
                EVENT_EXCEPTION,
                json!({ "timestamp": T0 + 5.0, "exceptionDetails": {
                    "text": "Uncaught", "lineNumber": 4, "url": "http://localhost:3000/app.js",
                    "exception": { "type": "object", "subtype": "error", "className": "TypeError",
                        "description": "TypeError: x is undefined\n    at f (http://localhost:3000/app.js:5:3)\n    at g (http://localhost:3000/app.js:9:1)" } } }),
            )
            .await;
        assert_eq!(append(&handle).await, [text(T0, "hello")]);
        let lines = append(&handle).await;
        assert!(lines[0].contains("\tERROR\t") && lines[0].ends_with("TypeError: x is undefined"), "{lines:?}");
        // The stack is the Continuation Lines, in the same event.
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[1].starts_with("    at f ") && lines[2].starts_with("    at g "), "{lines:?}");
        // Everything the hub sent is on the allow-list: no script was run.
        assert!(server.sent().iter().all(|m| is_allowed(m)), "{:?}", server.sent());
    }

    #[tokio::test]
    async fn a_message_that_is_not_a_line_gives_nothing() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;
        server.event(Some("S1"), EVENT_CONSOLE_API, json!({ "type": "clear", "args": [], "timestamp": T0 })).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + 1.0, "after")).await;
        assert_eq!(append(&handle).await, [text(T0 + 1.0, "after")]);
    }

    // ---- reload, move, pushState ----

    #[tokio::test]
    async fn a_reload_draws_a_break_and_the_lines_go_on() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0, "one")).await;
        assert_eq!(append(&handle).await, [text(T0, "one")]);

        // The Break waits for the tab to say another URL, and is drawn at
        // the latest after NAV_WINDOW.
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        assert_eq!(next(&handle).await, SourceEvent::Break { kind: BreakKind::Reloaded });
        // No new Generation: the Break is not one.
        assert!(!BreakKind::Reloaded.starts_generation());

        // A line right after the clear draws the Break before it.
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + 9.0, "two")).await;
        assert_eq!(next(&handle).await, SourceEvent::Break { kind: BreakKind::Reloaded });
        assert_eq!(append(&handle).await, [text(T0 + 9.0, "two")]);
    }

    #[tokio::test]
    async fn a_move_says_navigated_to_the_new_url_whichever_comes_first() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;

        // The clear first, then the URL.
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        server.event(None, "Target.targetInfoChanged", json!({ "targetInfo": page("A", CHECKOUT) })).await;
        assert_eq!(next(&handle).await, SourceEvent::Navigated { url: CHECKOUT.into() });

        // The URL first, then the clear.
        tokio::time::sleep(SAME_CLEAR + Duration::from_millis(20)).await;
        server.event(None, "Target.targetInfoChanged", json!({ "targetInfo": page("A", CART) })).await;
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        assert_eq!(next(&handle).await, SourceEvent::Navigated { url: CART.into() });
        assert_eq!(BreakKind::Reloaded.label(), "reloaded");
        // One Break each.
        quiet().await;
        assert!(handle.events.try_recv().map_or(true, |e| matches!(e, SourceEvent::Status(_))));
    }

    /// What Chrome 159 sent for a move and for a reload (task 2.1, the spike):
    /// the contexts are cleared twice a few milliseconds apart, and on a move
    /// the first clear comes before the new URL.
    #[tokio::test]
    async fn the_two_clears_chrome_sends_for_one_move_or_reload_are_one_break() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;

        // A move: clear, the new URL, clear, then the first line of the page.
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        server.event(None, "Target.targetInfoChanged", json!({ "targetInfo": page("A", CHECKOUT) })).await;
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0, "page two")).await;
        assert_eq!(next(&handle).await, SourceEvent::Navigated { url: CHECKOUT.into() });
        assert_eq!(append(&handle).await, [text(T0, "page two")]);

        // A reload: the same URL, clear, clear, line.
        tokio::time::sleep(SAME_CLEAR + Duration::from_millis(20)).await;
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        server.event(None, "Target.targetInfoChanged", json!({ "targetInfo": page("A", CHECKOUT) })).await;
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + 1000.0, "page two again")).await;
        assert_eq!(next(&handle).await, SourceEvent::Break { kind: BreakKind::Reloaded });
        assert_eq!(append(&handle).await, [text(T0 + 1000.0, "page two again")]);
        quiet().await;
        assert!(handle.events.try_recv().map_or(true, |e| matches!(e, SourceEvent::Status(_))));
    }

    #[tokio::test]
    async fn a_frame_or_a_worker_clearing_its_contexts_is_not_a_break() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;
        let frame = target("F", "iframe", "http://ads.example/", "");
        server
            .event(Some("S1"), "Target.attachedToTarget", json!({ "sessionId": "S2", "targetInfo": frame, "waitingForDebugger": false }))
            .await;
        for method in ["Runtime.enable", "Log.enable", "Target.setAutoAttach"] {
            let command = server.expect(method).await;
            assert_eq!(command.session_id.as_deref(), Some("S2"));
            server.reply(&command, json!({})).await;
        }
        server.event(Some("S2"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        // The iframe's own messages are the tab's lines.
        server.event(Some("S2"), EVENT_CONSOLE_API, log(T0, "from the frame")).await;
        assert_eq!(append(&handle).await, [text(T0, "from the frame")]);
        quiet().await;
        assert!(handle.events.try_recv().is_err());
    }

    #[tokio::test]
    async fn push_state_updates_the_latest_url_and_draws_no_break() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let src = source(&hub, tab(Some("A"), CART));
        let latest = src.latest_url();
        assert_eq!(latest.get(), CART);
        let handle = src.spawn();
        server.serve_attach("A", "S1").await;

        let spa = "http://localhost:3000/cart/7";
        server.event(None, "Target.targetInfoChanged", json!({ "targetInfo": page("A", spa) })).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0, "after pushState")).await;
        // No Break before the line.
        assert_eq!(append(&handle).await, [text(T0, "after pushState")]);
        assert_eq!(latest.get(), spa);

        // A reload of the page that pushState made is a reload of it, not a
        // move away from where the tab was opened.
        tokio::time::sleep(NAV_WINDOW + Duration::from_millis(100)).await;
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        assert_eq!(next(&handle).await, SourceEvent::Break { kind: BreakKind::Reloaded });
    }

    // ---- closing, connection lost ----

    #[tokio::test]
    async fn a_closed_tab_is_gone() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;
        status(&handle, SourceStatus::Live).await;
        server.event(None, "Target.targetDestroyed", json!({ "targetId": "A" })).await;
        status(&handle, SourceStatus::Gone).await;
        // Gone stays: another tab at the URL is not this source's.
        server.event(None, "Target.targetCreated", json!({ "targetInfo": page("B", CART) })).await;
        quiet().await;
        assert!(handle.events.try_recv().is_err());
        assert_eq!(server.sent().iter().filter(|m| m.as_str() == "Target.attachToTarget").count(), 1);
    }

    #[tokio::test]
    async fn a_worker_that_stopped_is_found_again_by_its_url() {
        const SW: &str = "http://localhost:3000/sw.js";
        let (_fake, mut server, hub) = connected(&[target("W", "service_worker", SW, "")]).await;
        let handle = source(&hub, tab(Some("W"), SW)).spawn();
        server.serve_attach("W", "S1").await;
        status(&handle, SourceStatus::Live).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0, "from the worker")).await;
        assert_eq!(append(&handle).await, [text(T0, "from the worker")]);

        // The browser stops an idle worker, and makes another when the page needs it.
        server.event(None, "Target.targetDestroyed", json!({ "targetId": "W" })).await;
        status(&handle, SourceStatus::WaitingForFile).await;
        server.event(None, "Target.targetCreated", json!({ "targetInfo": target("W2", "service_worker", SW, "") })).await;
        server.serve_attach("W2", "S2").await;
        status(&handle, SourceStatus::Live).await;
        server.event(Some("S2"), EVENT_CONSOLE_API, log(T0 + 5.0, "again")).await;
        assert_eq!(append(&handle).await, [text(T0 + 5.0, "again")]);
    }

    #[tokio::test]
    async fn a_lost_connection_is_a_break_and_the_lines_that_come_again_are_dropped() {
        let (mut fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;
        status(&handle, SourceStatus::Live).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + 1.0, "kept")).await;
        assert_eq!(append(&handle).await, [text(T0 + 1.0, "kept")]);

        server.close().await;
        assert_eq!(next(&handle).await, SourceEvent::Break { kind: BreakKind::Disconnected });

        let mut server = fake.accept().await;
        server.handshake(&[page("A", CART)]).await;
        server.serve_attach("A", "S9").await;
        status(&handle, SourceStatus::Live).await;
        // `Runtime.enable` sends the messages again: the old ones are dropped.
        server.event(Some("S9"), EVENT_CONSOLE_API, log(T0, "older")).await;
        server.event(Some("S9"), EVENT_CONSOLE_API, log(T0 + 1.0, "kept")).await;
        server.event(Some("S9"), EVENT_CONSOLE_API, log(T0 + 2.0, "new")).await;
        assert_eq!(append(&handle).await, [text(T0 + 2.0, "new")]);
    }

    #[tokio::test]
    async fn a_browser_that_started_again_is_found_by_the_url_and_waited_for() {
        let (mut fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let src = source(&hub, tab(Some("A"), CART));
        let latest = src.latest_url();
        let handle = src.spawn();
        server.serve_attach("A", "S1").await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + 1.0, "before")).await;
        assert_eq!(append(&handle).await, [text(T0 + 1.0, "before")]);

        server.close().await;
        assert_eq!(next(&handle).await, SourceEvent::Break { kind: BreakKind::Disconnected });

        // The browser is back without the tab: the source waits, not Gone.
        let mut server = fake.accept().await;
        server.handshake(&[]).await;
        status(&handle, SourceStatus::WaitingForFile).await;
        // The tab comes back with another id, first blank.
        server.event(None, "Target.targetCreated", json!({ "targetInfo": page("Z", "about:blank") })).await;
        server.event(None, "Target.targetInfoChanged", json!({ "targetInfo": page("Z", &format!("{CART}#top")) })).await;
        server.serve_attach("Z", "S2").await;
        status(&handle, SourceStatus::Live).await;
        // What the browser sends again is not shown twice, a new line is.
        server.event(Some("S2"), EVENT_CONSOLE_API, log(T0 + 1.0, "before")).await;
        server.event(Some("S2"), EVENT_CONSOLE_API, log(T0 + 3.0, "after")).await;
        assert_eq!(append(&handle).await, [text(T0 + 3.0, "after")]);
        assert_eq!(latest.get(), format!("{CART}#top"));
    }

    #[tokio::test]
    async fn a_source_that_was_opened_again_finds_its_tab_by_the_url() {
        let (_fake, mut server, hub) = connected(&[page("X", "http://example.com/"), page("Z", CART)]).await;
        // The app has no tab id: only the URL it saved, and the last lines of
        // the Remote Cache.
        let kept = vec![text(T0 + 4.0, "kept"), "    at f (http://localhost:3000/app.js:5:3)".to_string()];
        let handle = source(&hub, tab(None, CART)).with_previous(kept).spawn();
        server.serve_attach("Z", "S1").await;
        status(&handle, SourceStatus::Live).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + 3.0, "older")).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + 4.0, "kept")).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + 5.0, "new")).await;
        assert_eq!(append(&handle).await, [text(T0 + 5.0, "new")]);
    }

    #[tokio::test]
    async fn two_sources_at_the_same_url_take_two_tabs() {
        let (_fake, mut server, hub) = connected(&[page("A", CART), page("B", CART)]).await;
        let claims = TabClaims::new();
        let make = || BrowserConsoleSource::new(hub.clone(), tokio::runtime::Handle::current(), tab(None, CART), claims.clone(), 1000);
        let first = make().spawn();
        server.serve_attach("A", "S1").await;
        let second = make().spawn();
        server.serve_attach("B", "S2").await;
        assert!(claims.is_claimed("A") && claims.is_claimed("B"));

        server.event(Some("S2"), EVENT_CONSOLE_API, log(T0, "from b")).await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0, "from a")).await;
        assert_eq!(append(&second).await, [text(T0, "from b")]);
        assert_eq!(append(&first).await, [text(T0, "from a")]);

        // Closing a source lets go of its tab.
        first.send(SourceCommand::Close);
        let command = server.expect("Target.detachFromTarget").await;
        assert_eq!(command.params["sessionId"], "S1");
        server.reply(&command, json!({})).await;
        assert!(!claims.is_claimed("A"));
    }

    // ---- URL Pattern ----

    #[tokio::test]
    async fn a_url_pattern_follows_the_tabs_that_match_also_those_opened_later() {
        let (_fake, mut server, hub) =
            connected(&[page("A", CART), page("X", "http://example.com/x"), target("SW", "service_worker", "http://localhost:3000/sw.js", "")]).await;
        let src = source(&hub, BrowserFollow::UrlPattern("localhost:3000/*".into()));
        assert_eq!(src.latest_url().get(), "");
        let handle = src.spawn();
        server.serve_attach("A", "S1").await;
        status(&handle, SourceStatus::Live).await;

        server.event(None, "Target.targetCreated", json!({ "targetInfo": page("B", CHECKOUT) })).await;
        server.serve_attach("B", "S2").await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0, "cart")).await;
        server.event(Some("S2"), EVENT_CONSOLE_API, log(T0 + 1.0, "checkout")).await;
        // The two tabs are two streams: the lines may come in either order
        // (the timeline puts them in order of their time).
        let mut both = append(&handle).await;
        both.extend(append(&handle).await);
        both.sort();
        assert_eq!(both, [text(T0, "cart"), text(T0 + 1.0, "checkout")]);

        // A tab that closes is not the end of the source.
        server.event(None, "Target.targetDestroyed", json!({ "targetId": "A" })).await;
        server.event(Some("S2"), EVENT_CONSOLE_API, log(T0 + 2.0, "still here")).await;
        assert_eq!(append(&handle).await, [text(T0 + 2.0, "still here")]);

        // The tab of another site and the worker were never attached to.
        let attached = server.sent().iter().filter(|m| m.as_str() == "Target.attachToTarget").count();
        assert_eq!(attached, 2);
        assert!(server.sent().iter().all(|m| is_allowed(m)), "{:?}", server.sent());
    }

    #[tokio::test]
    async fn a_url_pattern_with_no_tab_waits_and_a_bad_one_says_why() {
        let (_fake, mut server, hub) = connected(&[page("X", "http://example.com/x")]).await;
        let handle = source(&hub, BrowserFollow::UrlPattern("localhost:3000/*".into())).spawn();
        status(&handle, SourceStatus::WaitingForFile).await;
        server.event(None, "Target.targetCreated", json!({ "targetInfo": page("A", CART) })).await;
        server.serve_attach("A", "S1").await;
        status(&handle, SourceStatus::Live).await;

        let bad = source(&hub, BrowserFollow::UrlPattern("localhost:[3000/*".into())).spawn();
        loop {
            if let SourceEvent::Status(SourceStatus::Error(why)) = recv(&bad).await {
                assert!(why.contains("URL Pattern"), "{why}");
                break;
            }
        }
    }

    // ---- Live Window, Clear, errors ----

    #[tokio::test]
    async fn the_live_window_holds_the_last_lines_while_paused() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;
        status(&handle, SourceStatus::Live).await;
        handle.send(SourceCommand::SetWindow(2));
        handle.send(SourceCommand::Pause);
        quiet().await;
        for i in 0..3 {
            server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + i as f64, &format!("m{i}"))).await;
        }
        quiet().await;
        assert!(handle.events.try_recv().is_err(), "nothing goes out while Paused");
        handle.send(SourceCommand::Resume);
        assert_eq!(next(&handle).await, SourceEvent::Break { kind: BreakKind::Skipped(1) });
        assert_eq!(append(&handle).await, [text(T0 + 1.0, "m1"), text(T0 + 2.0, "m2")]);
    }

    #[tokio::test]
    async fn clear_changes_nothing_for_the_source() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0, "one")).await;
        assert_eq!(append(&handle).await, [text(T0, "one")]);
        handle.send(SourceCommand::Clear);
        quiet().await;
        server.event(Some("S1"), EVENT_CONSOLE_API, log(T0 + 1.0, "two")).await;
        assert_eq!(append(&handle).await, [text(T0 + 1.0, "two")]);
    }

    #[tokio::test]
    async fn a_tab_that_cannot_be_attached_is_an_error_until_reconnect() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        let command = server.expect("Target.attachToTarget").await;
        server.reply_error(&command, -32602, "No target with given id found").await;
        loop {
            if let SourceEvent::Status(SourceStatus::Error(why)) = recv(&handle).await {
                assert!(why.contains("No target with given id found"), "{why}");
                break;
            }
        }
        // Reconnect tries again (the tab is picked by its URL now).
        handle.send(SourceCommand::Reconnect);
        server.serve_attach("A", "S2").await;
        status(&handle, SourceStatus::Live).await;
    }

    #[tokio::test]
    async fn closing_the_source_detaches_from_the_tab() {
        let (_fake, mut server, hub) = connected(&[page("A", CART)]).await;
        let handle = source(&hub, tab(Some("A"), CART)).spawn();
        server.serve_attach("A", "S1").await;
        handle.send(SourceCommand::Close);
        let command = server.expect("Target.detachFromTarget").await;
        assert_eq!(command.params["sessionId"], "S1");
        server.reply(&command, json!({})).await;
    }

    // ---- pure helpers ----

    #[test]
    fn times_are_compared_as_the_stored_text_has_them() {
        assert_eq!(stored_ms(T0), 1_797_329_112_481);
        // The text shows whole milliseconds: 481.9 is 481 there.
        assert_eq!(stored_ms(T0 + 0.9), 1_797_329_112_481);
        let lines = vec![text(T0, "a"), "    at f (x.js:1:1)".to_string()];
        assert_eq!(last_stored_ms(&lines), Some(1_797_329_112_481));
        assert_eq!(last_stored_ms(&[]), None);
        assert_eq!(last_stored_ms(&["    at f (x.js:1:1)".to_string()]), None);
        assert_eq!(last_stored_ms(&["not a time\tINFO\t-\tx".to_string()]), None);
    }

    #[test]
    fn a_tab_is_claimed_by_one_source_and_let_go_by_that_one_only() {
        let claims = TabClaims::new();
        claims.claim("A", 1);
        assert!(claims.is_claimed("A"));
        // Another source took it since: the first's release changes nothing.
        claims.claim("A", 2);
        claims.release("A", 1);
        assert!(claims.is_claimed("A"));
        claims.release("A", 2);
        assert!(!claims.is_claimed("A"));
    }
}
