use crate::model::Stream;
use async_channel::{Receiver, Sender};
use std::time::Duration;

/// How often a local file is checked for new bytes.
pub const LOCAL_POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Why a Remote Command runs again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartKind {
    /// The user pressed Restart.
    Manual,
    /// The command exited and Restart on exit is on.
    OnExit,
    /// The connection came back and the command is run again as typed.
    AfterDisconnect,
    /// Resuming by time failed: the command runs as it was written.
    ResumeFailed,
    /// The tab was chosen again or the app opened: the command runs again
    /// below the output its Remote Cache kept, resumed from the time of its
    /// last line (seconds into the day) or as written.
    Reopened(Option<u32>),
}

/// Why the lines of a file stop being continuous.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakKind {
    /// Another file is at the path; the old one is still on disk, renamed.
    Rotated,
    /// Another file is at the path; the old one was deleted (`mv other.log
    /// app.log`).
    Replaced,
    Truncated,
    /// The same file, written over in place: the lines read are gone.
    Rewritten,
    Deleted,
    Disconnected,
    Reconnected,
    /// Older lines left the Live Window.
    LeftWindow,
    /// A Remote Command exited with this code (`None`: killed by a signal).
    Exited(Option<u32>),
    /// A Remote Command runs again from its start: a new Generation.
    Restarted(RestartKind),
    /// The connection came back and the Remote Command went on from the time
    /// of its last line (seconds into the day of the Server's own clock).
    Resumed(u32),
    /// The Server's clock went back while resuming: lines may repeat.
    ClockWentBack,
    /// This many lines of a Remote Command, output while Paused, did not fit
    /// the Live Window and were dropped; their numbers are not reused.
    Skipped(u32),
    /// The user cleared the file.
    Cleared,
    /// An earlier Generation, a Rotated File, is on the Server above the
    /// oldest line held: Open in full reads it. Drawn at the top of the
    /// lines of the file, with a button.
    EarlierAvailable,
    /// The lines since the Starting Time do not fit the Live Window.
    StartTimeOverflow,
    /// The read of a Remote Copy was cancelled; the lines end here.
    ReadCancelled,
    /// The read of a Remote Copy stopped at the Full Read Limit.
    ReadLimit,
    /// The file was rotated while a Remote Copy read it.
    ReadRotated,
    /// Older lines of a Remote Copy were left out to fit the Full Read Limit.
    OlderNotRead,
    /// The Remote Command was edited: the lines after the Break are the new
    /// command's, a new Generation. The Break names both commands.
    CommandChanged,
    /// Above the output of an earlier Run of a Remote Command, kept in its
    /// Remote Cache.
    PreviousRun,
    /// A tab read by a Browser Console was reloaded. The lines go on with the
    /// same Generation. (A move to another page is `SourceEvent::Navigated`,
    /// which has the URL.)
    Reloaded,
}

impl BreakKind {
    pub fn label(self) -> &'static str {
        match self {
            BreakKind::Rotated => "rotated",
            BreakKind::Replaced => "replaced",
            BreakKind::Truncated => "truncated",
            BreakKind::Rewritten => "rewritten",
            BreakKind::Deleted => "deleted",
            BreakKind::Disconnected => "disconnected",
            BreakKind::Reconnected => "reconnected",
            BreakKind::LeftWindow => "older lines left the window",
            BreakKind::Exited(_) => "exited",
            BreakKind::Restarted(_) => "restarted",
            BreakKind::Resumed(_) => "reconnected",
            BreakKind::ClockWentBack => "server clock went back, lines may be repeated",
            BreakKind::Skipped(_) => "older lines left the window",
            BreakKind::Cleared => "cleared",
            BreakKind::EarlierAvailable => "earlier generation",
            BreakKind::StartTimeOverflow => "lines since the Starting Time do not fit the Live Window",
            BreakKind::ReadCancelled => "read cancelled",
            BreakKind::ReadLimit => "stopped at Full Read Limit",
            BreakKind::ReadRotated => "file rotated while reading",
            BreakKind::OlderNotRead => "older lines were not read",
            BreakKind::CommandChanged => "command changed",
            BreakKind::PreviousRun => "previous run",
            BreakKind::Reloaded => "reloaded",
        }
    }

    /// Whether the lines after the Break are a new Generation of the file.
    pub fn starts_generation(self) -> bool {
        matches!(
            self,
            BreakKind::Rotated
                | BreakKind::Replaced
                | BreakKind::Truncated
                | BreakKind::Rewritten
                | BreakKind::Deleted
                | BreakKind::Restarted(_)
                | BreakKind::CommandChanged
        )
    }
}

/// `10:02:03` for seconds into the day.
pub fn clock_text(seconds_into_day: u32) -> String {
    let s = seconds_into_day % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// What a source says about its file, worst first by `severity`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceStatus {
    Connecting,
    Live,
    Reconnecting,
    Disconnected,
    WaitingForFile,
    /// A Remote Command exited (its exit code, `None` when it was killed by
    /// a signal) and has not been run again.
    Exited(Option<u32>),
    /// A file of a Live Glob that no longer exists on its Server.
    Gone,
    /// A local file starts with a UTF-16 byte order mark: it is not read
    /// (`index::encoding`); the UI says how to write it as UTF-8.
    Utf16,
    /// A password or passphrase is needed: waits for the user to Connect.
    NeedsSecret,
    /// The Server refused the password or passphrase; waits for the user to
    /// type it again.
    AuthFailed,
    /// The Server asks Sign-in Prompts (names it): waits for the user to
    /// press Connect or Reconnect.
    SignInRequired(String),
    Error(String),
}

/// How a connection state reads at a glance in the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    /// Reading: nothing to do.
    Good,
    /// On its way: wait.
    Busy,
    /// Not reading, but the app or the user can bring it back.
    Warning,
    /// Failed.
    Bad,
}

impl SourceStatus {
    pub fn label(&self) -> String {
        match self {
            SourceStatus::Connecting => "Connecting".into(),
            SourceStatus::Live => "Live".into(),
            SourceStatus::Reconnecting => "Reconnecting".into(),
            SourceStatus::Disconnected => "Disconnected".into(),
            SourceStatus::WaitingForFile => "Waiting for file".into(),
            SourceStatus::Exited(Some(code)) => format!("Exited (code {code})"),
            SourceStatus::Exited(None) => "Exited".into(),
            SourceStatus::Gone => "Gone".into(),
            SourceStatus::Utf16 => crate::index::encoding::UTF16_NOTICE.into(),
            SourceStatus::NeedsSecret => "Waiting to connect".into(),
            SourceStatus::AuthFailed => "Authentication failed".into(),
            SourceStatus::SignInRequired(server) => format!("Sign-in required: {server}"),
            SourceStatus::Error(message) => message.clone(),
        }
    }
}

/// Which output each line of an `Append` came from: one bit per line, set
/// for stderr. Only Remote Commands have one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamMask {
    bits: Vec<u64>,
    len: usize,
}

impl StreamMask {
    fn new() -> Self {
        Self::default()
    }

    fn push(&mut self, stream: Stream) {
        if self.len % 64 == 0 {
            self.bits.push(0);
        }
        if stream == Stream::Stderr {
            self.bits[self.len / 64] |= 1 << (self.len % 64);
        }
        self.len += 1;
    }
}

impl FromIterator<Stream> for StreamMask {
    fn from_iter<I: IntoIterator<Item = Stream>>(iter: I) -> Self {
        let mut mask = Self::new();
        for stream in iter {
            mask.push(stream);
        }
        mask
    }
}

/// A Rotated File that can be loaded above the lines held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlierFile {
    pub name: String,
    pub size: u64,
    pub(crate) compressed: bool,
}

/// A Rotated File whose lines arrive as an earlier Generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlierStart {
    pub name: String,
    /// When the file was last written, as `YYYY-MM-DD HH:MM:SS` (on the Server's
    /// clock as it reports it), for the Break label.
    pub(crate) modified: Option<String>,
}

impl EarlierFile {
    /// A Rotated File called `name`, of `size` bytes on the Server, as a
    /// source other than log_core's own (a test's fake) offers it.
    pub fn new(name: impl Into<String>, size: u64, compressed: bool) -> Self {
        Self { name: name.into(), size, compressed }
    }
}

impl EarlierStart {
    /// The start of the Rotated File `name`, last written at `modified`
    /// (`YYYY-MM-DD HH:MM:SS`), as a source other than log_core's own (a
    /// test's fake) sends it.
    pub fn new(name: impl Into<String>, modified: Option<String>) -> Self {
        Self { name: name.into(), modified }
    }
}

/// How far a long read has come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadProgress {
    /// What is read, e.g. `web1:/app/app.log.2.gz`.
    pub(crate) what: String,
    pub(crate) done: u64,
    pub(crate) total: Option<u64>,
}

/// What a source sends to the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceEvent {
    /// Lines of a Rotated File, an earlier Generation of the file, inserted
    /// above everything held. `start` is given with the first batch of a
    /// Rotated File: it begins the Generation and draws the Break between it
    /// and the one below; later batches of the same file only add lines at
    /// its top. `last_line_no` is the number in the Rotated File of the last
    /// line of the batch when `start` is given (`None`: not known).
    Earlier {
        start: Option<EarlierStart>,
        lines: Vec<String>,
        bytes: Vec<u32>,
        last_line_no: Option<usize>,
        reached_start: bool,
    },
    /// The next Rotated File that could be loaded, or none (told whenever the
    /// lines held reach the start of the oldest Generation held).
    EarlierAvailable(Option<EarlierFile>),
    /// The Live Window filled before the Starting Time was reached: how many
    /// lines there are since it (`None`: not counted), and the time as typed.
    StartTimeOverflow { lines: Option<usize>, since: String },
    /// A long read is under way (`None`: it ended).
    Progress(Option<ReadProgress>),
    /// The last lines of the file, shown at once. `bytes` is the length of
    /// each line in the file, line end included (empty when not known), and
    /// `end_offset` the offset just after the last of them.
    Tail { lines: Vec<String>, generation: u32, bytes: Vec<u32>, end_offset: u64 },
    /// Lines older than everything received so far, inserted above.
    Backfill { lines: Vec<String>, generation: u32, bytes: Vec<u32> },
    /// New lines, each ended by a newline in the file. A Remote Command also
    /// says which output each line came from (`streams` is as long as
    /// `lines`; a file has none) and has no `bytes`. `arrival_ms` is when the
    /// batch was read, for the whole batch, on the clock the lines' own times
    /// are on (local wall time as milliseconds, read as UTC, as
    /// `read_timestamp` reads a time; see `index::arrival::local_clock_ms`);
    /// only a Local Live File says it (`None`: the source gives no Arrival Time).
    Append { lines: Vec<String>, bytes: Vec<u32>, streams: Option<StreamMask>, arrival_ms: Option<i64> },
    /// The inode of the file the lines now come from.
    Inode(Option<u64>),
    /// Where the file being read stands on the Server, to tell next time
    /// whether it is the same file (openspec change `remote-local-cache`,
    /// decision 5): `server_end` is the offset after its last complete line,
    /// `head_hash` the FNV-1a of its first `min(4096, server_end)` bytes and
    /// `tail_hash` that of the `min(4096, server_end)` bytes before
    /// `server_end`, all as they are on the Server.
    Checkpoint { generation: u32, inode: Option<u64>, server_end: u64, head_hash: u64, tail_hash: u64 },
    /// The real number of complete lines before the first `Append`, once known
    /// (`None` when it could not be counted).
    TotalLines(Option<usize>),
    Break { kind: BreakKind },
    /// A Break in its own words: a Log Terminal's Run starts ("▶ npm run dev
    /// · ~/app") or ends ("exit 0", "stopped · exit 130"). With
    /// `starts_generation` the lines after it are a new Generation (line
    /// numbers from 1).
    Marker { text: String, starts_generation: bool },
    /// The state of a Log Terminal changed (its pending line, whether a
    /// command runs, its folder): the app reads it from the terminal's link.
    TerminalChanged,
    /// A tab read by a Browser Console moved to another page: a Break
    /// "navigated to <url>", with the same Generation (the line numbers go
    /// on). `url` is the new URL, as the tab says it.
    Navigated { url: String },
    Status(SourceStatus),
    /// The Remote Command was edited: its lines stay and a new Run of the new
    /// command starts (a new Generation). `from` and `to` are the names
    /// `<server>$ <command>`, for the Break.
    CommandChanged { from: String, to: String },
    /// A Remote Command started a Run: the command line as sent to the Server
    /// (the `--since` form when resumed).
    Run { command: String },
    /// Something went wrong that the status does not say (kept as the last
    /// error of the source).
    Problem(String),
    /// The running processes of the app a Logcat follows (openspec change
    /// `adb-logcat`, decision 15): `(pid, full process name)`, e.g.
    /// `(4190, "com.example.maps:remote")`, sorted by pid. Sent once after the
    /// source seeds and again whenever the list changes; the last one sent
    /// is what runs now. Only a Logcat of apps sends it.
    Processes(Vec<(u32, String)>),
}

/// What the app tells a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceCommand {
    Pause,
    Resume,
    SetWindow(usize),
    /// Stop reading older lines and never refill: the app dropped what it held.
    Clear,
    /// Try again now (after Disconnected or an error the user has fixed).
    Reconnect,
    /// Run a Remote Command again from its start, ending the Run in progress.
    Restart,
    /// Turn Restart on exit on or off for a Remote Command.
    SetRestartOnExit(bool),
    /// Run another command (or the same one on another Server) in place of a
    /// Remote Command: the Run in progress ends, the lines stay, and the new
    /// command starts a new Run. `name` is `<server>$ <command>`.
    Replace { server_id: String, target: crate::workspace::log_space::RemoteTarget, name: String },
    Close,
}

/// The app's end of a running source.
#[derive(Debug, Clone)]
pub struct SourceHandle {
    pub events: Receiver<SourceEvent>,
    pub commands: Sender<SourceCommand>,
}

impl SourceHandle {
    pub fn send(&self, command: SourceCommand) {
        let _ = self.commands.try_send(command);
    }
}

/// A file read as it is written. The app does not know where the file is.
pub trait LineSource: Send + 'static {
    /// Start reading in the background.
    fn spawn(self) -> SourceHandle;
}

/// Events a remote source may have in flight to the app. A source that is
/// faster than the app waits for the app to take some (natural
/// backpressure) instead of piling them up: memory stays bounded at about
/// this many batches of lines.
pub(crate) const REMOTE_EVENT_CAPACITY: usize = 32;

/// The channels of a remote source: its events (bounded) and the app's
/// commands, which its `Outbox` hears while it waits for room.
pub(crate) fn remote_channels() -> (Outbox, Inbox, SourceHandle) {
    let (mut outbox, events) = Outbox::channel();
    let (commands, rx) = async_channel::unbounded();
    let inbox = Inbox::new(rx);
    outbox.hear(inbox.clone());
    (outbox, inbox, SourceHandle { events, commands })
}

/// The source's end of the app's commands. While its `Outbox` waits for
/// room it takes the commands that come and keeps them here, in order, so
/// the source's loop still gets each one.
#[derive(Debug, Clone)]
pub(crate) struct Inbox {
    rx: Receiver<SourceCommand>,
    held: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<SourceCommand>>>,
}

impl Inbox {
    pub(crate) fn new(rx: Receiver<SourceCommand>) -> Self {
        Self { rx, held: Default::default() }
    }

    pub(crate) fn try_recv(&self) -> Result<SourceCommand, async_channel::TryRecvError> {
        match self.held.lock().unwrap().pop_front() {
            Some(command) => Ok(command),
            None => self.rx.try_recv(),
        }
    }

    pub(crate) async fn recv(&self) -> Result<SourceCommand, async_channel::RecvError> {
        let held = self.held.lock().unwrap().pop_front();
        match held {
            Some(command) => Ok(command),
            None => self.rx.recv().await,
        }
    }

    fn hold(&self, command: SourceCommand) {
        self.held.lock().unwrap().push_back(command);
    }
}

/// How a wait for room ended.
enum Waited {
    Sent,
    /// A command the source acts on at once came: the event was not sent.
    Interrupted(SourceEvent),
    /// The app is gone or closed the source: nothing more is sent.
    Closed,
}

/// The source's end of a bounded event channel. `send` waits while the
/// channel is full; code that cannot wait (a command handled between reads)
/// `push`es, and what it pushed goes first, in order, on the next `send` or
/// `flush`, which the source's loop calls before it reads more.
///
/// A source that waits for room still hears the app: a Close ends the wait
/// at once (and every later send), and a Restart or Replace ends it with
/// the event kept for later, so the loop acts on it even when the app has
/// stopped taking events.
#[derive(Debug)]
pub(crate) struct Outbox {
    tx: Sender<SourceEvent>,
    /// Pushed while the channel was full, oldest first.
    waiting: std::sync::Mutex<std::collections::VecDeque<SourceEvent>>,
    /// The app's commands, heard while waiting for room.
    inbox: Option<Inbox>,
    /// The app closed the source while it waited: nothing more is sent.
    closing: std::sync::atomic::AtomicBool,
}

impl Outbox {
    pub(crate) fn new(tx: Sender<SourceEvent>) -> Self {
        Self { tx, waiting: Default::default(), inbox: None, closing: Default::default() }
    }

    /// A bounded channel for a remote source.
    pub(crate) fn channel() -> (Self, Receiver<SourceEvent>) {
        let (tx, rx) = async_channel::bounded(REMOTE_EVENT_CAPACITY);
        (Self::new(tx), rx)
    }

    /// Hear `inbox` while waiting for room.
    pub(crate) fn hear(&mut self, inbox: Inbox) {
        self.inbox = Some(inbox);
    }

    /// Send `event` after what is waiting, waiting for room (or for a
    /// command that ends the wait: then it goes on the next `flush`).
    pub(crate) async fn send(&self, event: SourceEvent) {
        if self.is_closing() {
            return;
        }
        self.waiting.lock().unwrap().push_back(event);
        self.flush().await;
    }

    /// Send `event` now if there is room and nothing waits, else keep it for
    /// the next `send` or `flush`.
    pub(crate) fn push(&self, event: SourceEvent) {
        if self.is_closing() {
            return;
        }
        let mut waiting = self.waiting.lock().unwrap();
        if waiting.is_empty() {
            match self.tx.try_send(event) {
                Ok(()) | Err(async_channel::TrySendError::Closed(_)) => {}
                Err(async_channel::TrySendError::Full(event)) => waiting.push_back(event),
            }
        } else {
            waiting.push_back(event);
        }
    }

    /// Send what was pushed, waiting for room (or for a command that ends
    /// the wait: what is left then waits for the next `flush`).
    pub(crate) async fn flush(&self) {
        loop {
            let Some(event) = self.waiting.lock().unwrap().pop_front() else { return };
            match self.wait_send(event).await {
                Waited::Sent => {}
                Waited::Interrupted(event) => {
                    self.waiting.lock().unwrap().push_front(event);
                    return;
                }
                Waited::Closed => {
                    // The app is gone: nothing more will be read.
                    self.waiting.lock().unwrap().clear();
                    return;
                }
            }
        }
    }

    /// Send one event, waiting for room while hearing the app.
    async fn wait_send(&self, event: SourceEvent) -> Waited {
        if self.is_closing() {
            return Waited::Closed;
        }
        let event = match self.tx.try_send(event) {
            Ok(()) => return Waited::Sent,
            Err(async_channel::TrySendError::Closed(_)) => return Waited::Closed,
            Err(async_channel::TrySendError::Full(event)) => event,
        };
        let Some(inbox) = &self.inbox else {
            return if self.tx.send(event).await.is_ok() { Waited::Sent } else { Waited::Closed };
        };
        // A copy waits in the channel's queue, so that a command that ends
        // the wait leaves the event itself to send later. Only a full
        // channel pays for the copy.
        let send = self.tx.send(event.clone());
        tokio::pin!(send);
        loop {
            tokio::select! {
                biased;
                command = inbox.rx.recv() => match command {
                    Ok(SourceCommand::Close) | Err(_) => {
                        inbox.hold(SourceCommand::Close);
                        self.closing.store(true, std::sync::atomic::Ordering::Relaxed);
                        return Waited::Closed;
                    }
                    Ok(command) => {
                        let ends_wait = matches!(command, SourceCommand::Restart | SourceCommand::Replace { .. });
                        inbox.hold(command);
                        if ends_wait {
                            return Waited::Interrupted(event);
                        }
                    }
                },
                sent = &mut send => return if sent.is_ok() { Waited::Sent } else { Waited::Closed },
            }
        }
    }

    /// Events pushed and not sent yet.
    #[cfg(test)]
    pub(crate) fn waiting(&self) -> usize {
        self.waiting.lock().unwrap().len()
    }

    fn is_closing(&self) -> bool {
        self.closing.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The app is gone, or closed the source while it waited.
    pub(crate) fn is_closed(&self) -> bool {
        self.is_closing() || self.tx.is_closed()
    }

    /// Another sender on the same channel, for a task of its own (it does not
    /// wait behind what this one pushed).
    pub(crate) fn sender(&self) -> Sender<SourceEvent> {
        self.tx.clone()
    }
}

#[cfg(test)]
mod outbox_tests {
    use super::*;

    fn line(i: usize) -> SourceEvent {
        SourceEvent::Append { lines: vec![format!("line {i}")], bytes: Vec::new(), streams: None, arrival_ms: None }
    }

    #[test]
    fn a_fast_sender_waits_for_the_app_and_keeps_order() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (out, rx) = Outbox::channel();
            let producer = tokio::spawn(async move {
                for i in 0..1_000 {
                    out.send(line(i)).await;
                }
            });
            // The producer cannot run ahead of the channel's capacity.
            tokio::task::yield_now().await;
            tokio::task::yield_now().await;
            assert!(rx.len() <= REMOTE_EVENT_CAPACITY);
            for i in 0..1_000 {
                assert_eq!(rx.recv().await.unwrap(), line(i));
                assert!(rx.len() <= REMOTE_EVENT_CAPACITY);
            }
            producer.await.unwrap();
        });
    }

    #[test]
    fn pushed_events_wait_while_full_and_go_first_in_order() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (out, rx) = Outbox::channel();
            for i in 0..REMOTE_EVENT_CAPACITY {
                out.push(line(i));
            }
            assert_eq!(out.waiting(), 0);
            // Full: these wait, in order.
            out.push(line(100));
            out.push(line(101));
            assert_eq!(out.waiting(), 2);
            assert_eq!(rx.len(), REMOTE_EVENT_CAPACITY);
            let drain = async {
                let mut got = Vec::new();
                while got.len() < REMOTE_EVENT_CAPACITY + 3 {
                    got.push(rx.recv().await.unwrap());
                }
                got
            };
            let (got, ()) = tokio::join!(drain, out.send(line(102)));
            let mut want: Vec<SourceEvent> = (0..REMOTE_EVENT_CAPACITY).map(line).collect();
            want.extend([line(100), line(101), line(102)]);
            assert_eq!(got, want);
            assert_eq!(out.waiting(), 0);
        });
    }

    #[test]
    fn a_closed_app_ends_waiting() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (out, rx) = Outbox::channel();
            for i in 0..REMOTE_EVENT_CAPACITY + 5 {
                out.push(line(i));
            }
            drop(rx);
            out.flush().await;
            out.send(line(0)).await;
            assert_eq!(out.waiting(), 0);
            assert!(out.is_closed());
        });
    }

    /// A source whose channel is full, as when the app stopped taking events.
    fn full() -> (Outbox, Inbox, SourceHandle) {
        let (out, inbox, handle) = remote_channels();
        for i in 0..REMOTE_EVENT_CAPACITY {
            out.push(line(i));
        }
        assert_eq!(handle.events.len(), REMOTE_EVENT_CAPACITY);
        (out, inbox, handle)
    }

    async fn within<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::time::timeout(Duration::from_secs(5), future).await.expect("the source did not hear the app")
    }

    #[test]
    fn close_ends_a_send_waiting_on_a_full_channel() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (out, inbox, handle) = full();
            let app = handle.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                app.send(SourceCommand::Close);
            });
            within(out.send(line(100))).await;
            assert!(out.is_closed());
            assert_eq!(out.waiting(), 0);
            // Later sends do not wait, and the loop still gets the Close.
            within(out.send(line(101))).await;
            out.push(line(102));
            assert_eq!(out.waiting(), 0);
            assert_eq!(inbox.try_recv(), Ok(SourceCommand::Close));
            assert_eq!(handle.events.len(), REMOTE_EVENT_CAPACITY);
        });
    }

    #[test]
    fn a_dropped_app_ends_a_send_waiting_on_a_full_channel() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (out, inbox, handle) = full();
            // The app keeps its event end but lets go of the commands.
            let SourceHandle { events, commands } = handle;
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                drop(commands);
            });
            within(out.send(line(100))).await;
            assert!(out.is_closed());
            assert_eq!(inbox.try_recv(), Ok(SourceCommand::Close));
            drop(events);
        });
    }

    #[test]
    fn restart_and_replace_end_the_wait_and_keep_the_events() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (out, inbox, handle) = full();
            let replace = SourceCommand::Replace {
                server_id: "s".into(),
                target: crate::workspace::log_space::RemoteTarget::Command {
                    command: "x".into(),
                    preset: None,
                    restart_on_exit: false,
                    packages: Vec::new(),
                },
                name: "s$ x".into(),
            };
            for command in [SourceCommand::Restart, replace] {
                let app = handle.clone();
                let sent = command.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    app.send(sent);
                });
                within(out.send(line(100))).await;
                assert!(!out.is_closed());
                assert_eq!(inbox.try_recv(), Ok(command));
                assert_eq!(out.waiting(), 1);
                // Not sent twice: the kept one goes on the next flush.
                let first = handle.events.recv().await.unwrap();
                assert!(matches!(first, SourceEvent::Append { .. }));
                out.flush().await;
                assert_eq!(out.waiting(), 0);
            }
            let mut got = Vec::new();
            while let Ok(event) = handle.events.try_recv() {
                got.push(event);
            }
            let mut want: Vec<SourceEvent> = (2..REMOTE_EVENT_CAPACITY).map(line).collect();
            want.extend([line(100), line(100)]);
            assert_eq!(got, want);
        });
    }

    #[test]
    fn pause_is_kept_for_the_loop_while_the_send_waits() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (out, inbox, handle) = full();
            handle.send(SourceCommand::Pause);
            let drain = async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                handle.events.recv().await.unwrap()
            };
            let (_, first) = within(async { tokio::join!(out.send(line(100)), drain) }).await;
            assert_eq!(first, line(0));
            assert_eq!(out.waiting(), 0);
            assert_eq!(inbox.try_recv(), Ok(SourceCommand::Pause));
            assert!(inbox.try_recv().is_err());
        });
    }
}
