//! A Log Terminal's shell and what it does (openspec change
//! `terminal-log-space`, decisions D3, D5–D8, D11).
//!
//! One actor thread owns the pty, the [`StreamFilter`] and the state of the
//! shell. The app sends it [`Control`]s (a line, keys, Stop) and takes
//! [`TerminalEvent`]s; the lines that are the log arrive as `Lines`.
//!
//! Nothing starts by itself: a session made `stopped` starts its shell on the
//! first line it is given.

use super::filter::{FilterEvent, StreamFilter};
use super::integration::{self, Launch};
use super::pty::PtyProcess;
use async_channel::{Receiver, Sender};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// How long a command that was told to stop (⌃C) has before Stop kills it.
pub const STOP_GRACE: Duration = Duration::from_secs(2);
/// How long a shell may be quiet without having sent a mark before it is
/// taken to give none.
const NO_MARKS_QUIET: Duration = Duration::from_secs(2);
/// The longest a shell may take to send its first mark.
const NO_MARKS_LIMIT: Duration = Duration::from_secs(10);
/// Events the app may have in flight; a program faster than the app waits.
const EVENT_CAPACITY: usize = 4096;

/// Where to start and what.
#[derive(Debug, Clone)]
pub struct TerminalConfig {
    /// The shell program; the user's login shell when empty.
    pub shell: String,
    /// The folder the shell starts in.
    pub folder: PathBuf,
    /// Where the integration files are written.
    pub support_dir: PathBuf,
    pub cols: u16,
    pub rows: u16,
    /// Start the shell now; `false`: wait for the first line.
    pub start_now: bool,
}

/// What the app tells the Log Terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    /// A line typed at the prompt: sent to the shell with Enter.
    Submit(String),
    /// Keys, as a terminal sends them, to the running program.
    Keys(Vec<u8>),
    /// ⌃C; kills the program if it is still there after [`STOP_GRACE`].
    Stop,
    Resize(u16, u16),
    /// End the shell and what it runs, keeping the folder for the next start.
    StopShell,
}

/// What the Log Terminal tells the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalEvent {
    /// The shell is running (not yet at its prompt).
    ShellStarted,
    /// A line the shell's rc file printed before the first prompt.
    Greeting(String),
    /// The shell's folder.
    Folder(String),
    /// The shell waits for a line.
    Ready,
    /// A command starts to run: a Run, a new Generation.
    RunStarted { command: String, folder: String },
    /// Lines of the log, completed by one read at `at_ms` (local clock, as
    /// [`crate::index::arrival::local_clock_ms`]).
    Lines { lines: Vec<String>, at_ms: i64 },
    /// The unfinished last line of the output; empty when there is none.
    Pending(String),
    /// A full-screen program started or ended.
    FullScreen(bool),
    /// The command ended; `stopped` when the user's ⌃C or Stop ended it.
    RunEnded { code: Option<i32>, stopped: bool },
    /// The shell gives no command marks: each line runs on its own.
    NoMarks,
    /// Something to tell in the panel.
    Note(String),
    /// The shell drew something at its prompt (see
    /// [`super::source::TerminalLink::read_display`]).
    Display,
    /// The shell ended (its exit code).
    ShellExited(Option<u32>),
    /// The shell could not be started.
    Failed(String),
}

/// What the shell drew where the user types: the prompt and the line being
/// edited, never the output of a command (that is the log). The bytes are for
/// a terminal screen; the screen starts over at every prompt.
pub struct DisplayBuf {
    buf: Vec<u8>,
    epoch: u64,
    /// Told (one pending at most) whenever the screen changes, so the app
    /// shows it at once instead of at its next tick.
    wake: (async_channel::Sender<()>, Receiver<()>),
}

impl Default for DisplayBuf {
    fn default() -> Self {
        Self { buf: Vec::new(), epoch: 0, wake: async_channel::bounded(1) }
    }
}

/// Where a reader of a [`DisplayBuf`] is.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DisplayCursor {
    started: bool,
    epoch: u64,
    off: usize,
}

/// The most a prompt's screen keeps.
const DISPLAY_LIMIT: usize = 256 * 1024;
/// Clears the screen and what scrolled off it.
pub const DISPLAY_CLEAR: &[u8] = b"\x1b[H\x1b[2J\x1b[3J";

impl DisplayBuf {
    /// Where to wait for the next change of the screen.
    pub(super) fn wake(&self) -> Receiver<()> {
        self.wake.1.clone()
    }

    fn push(&mut self, bytes: &[u8]) {
        let _ = self.wake.0.try_send(());
        self.buf.extend_from_slice(bytes);
        if self.buf.len() > DISPLAY_LIMIT {
            // Readers start again from a clear: what went is long past.
            let cut = self.buf.len() - DISPLAY_LIMIT / 2;
            self.buf.drain(..cut);
            self.epoch += 1;
        }
    }

    fn clear(&mut self) {
        let _ = self.wake.0.try_send(());
        self.buf.clear();
        self.epoch += 1;
    }

    pub(super) fn read(&self, cursor: &mut DisplayCursor) -> Vec<u8> {
        let out = if !cursor.started || cursor.epoch != self.epoch {
            let mut out = DISPLAY_CLEAR.to_vec();
            out.extend_from_slice(&self.buf);
            out
        } else {
            self.buf[cursor.off.min(self.buf.len())..].to_vec()
        };
        *cursor = DisplayCursor { started: true, epoch: self.epoch, off: self.buf.len() };
        out
    }
}

/// Where the shell is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// No shell: nothing was started yet, or it ended.
    Stopped,
    /// Started, not at its prompt yet.
    Starting,
    /// At the prompt.
    Idle,
    /// A command runs.
    Running,
}

/// What the panel shows, kept current by the actor before it sends the event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalState {
    pub phase: Phase,
    pub folder: String,
    /// The command line that runs now, or ran last.
    pub command: String,
    pub pending: String,
    pub full_screen: bool,
    /// Each line runs on its own (no marks).
    pub no_marks: bool,
    /// Lines of the running (or last) command.
    pub run_lines: usize,
    pub process_id: Option<u32>,
    /// The last thing the panel is told ("The command did not stop: it was
    /// killed"); empty when a command starts.
    pub note: String,
    /// What the rc file printed before the first prompt.
    pub greeting: String,
    /// Moves on whenever the shell's screen changed: the app reads it again.
    pub display_rev: u64,
}

/// The app's end of a Log Terminal.
pub struct Terminal {
    pub events: Receiver<TerminalEvent>,
    control: Sender<Control>,
    state: Arc<Mutex<TerminalState>>,
    thread: Option<std::thread::JoinHandle<()>>,
    shutdown: Sender<()>,
    done: Receiver<()>,
    display: Arc<Mutex<DisplayBuf>>,
}

impl Terminal {
    pub fn start(config: TerminalConfig) -> Terminal {
        let (event_tx, events) = async_channel::bounded(EVENT_CAPACITY);
        let (control, control_rx) = async_channel::unbounded();
        let (shutdown, shutdown_rx) = async_channel::bounded(1);
        let state = Arc::new(Mutex::new(TerminalState {
            phase: Phase::Stopped,
            folder: config.folder.to_string_lossy().into_owned(),
            command: String::new(),
            pending: String::new(),
            full_screen: false,
            no_marks: false,
            run_lines: 0,
            process_id: None,
            note: String::new(),
            greeting: String::new(),
            display_rev: 0,
        }));
        let display = Arc::new(Mutex::new(DisplayBuf::default()));
        let actor = Actor::new(config, event_tx, state.clone(), display.clone());
        // Dropped when the actor's thread ends: the link tells by it.
        let (done_tx, done) = async_channel::bounded::<()>(1);
        let thread = std::thread::Builder::new()
            .name("log-terminal".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().expect("terminal runtime");
                rt.block_on(actor.run(control_rx, shutdown_rx));
                drop(done_tx);
            })
            .expect("spawn log terminal");
        Terminal { events, control, state, thread: Some(thread), shutdown, done, display }
    }

    pub fn send(&self, control: Control) {
        let _ = self.control.try_send(control);
    }

    /// A handle to type into this terminal and read its state, that outlives
    /// nothing: it stops working when the terminal is dropped.
    pub fn link(&self) -> super::source::TerminalLink {
        super::source::TerminalLink::new(self.control.clone(), self.state.clone(), self.shutdown.clone(), self.done.clone(), self.display.clone())
    }

    pub fn state(&self) -> TerminalState {
        self.state.lock().unwrap().clone()
    }

    /// End the shell and what it runs now, and wait until it is done (what
    /// quitting and closing the last tab do).
    pub fn shut_down(&mut self) {
        let _ = self.shutdown.try_send(());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.shut_down();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marks {
    /// A shell was started and has sent nothing that tells.
    Unknown,
    Marked,
    /// No marks: each line runs on its own.
    Plain,
}

struct Actor {
    config: TerminalConfig,
    events: Sender<TerminalEvent>,
    state: Arc<Mutex<TerminalState>>,
    pty: Option<PtyProcess>,
    bytes: Option<Receiver<Vec<u8>>>,
    filter: StreamFilter,
    marks: Marks,
    phase: Phase,
    folder: String,
    /// The folder before the last `cd` (Plain mode's `cd -`).
    previous_folder: Option<String>,
    /// A line given while the shell was not ready, to send when it is.
    queued: Option<String>,
    /// The line sent to the shell whose command has not started yet.
    submitted: Option<String>,
    command: String,
    stopping: bool,
    kill_at: Option<Instant>,
    started_at: Instant,
    last_bytes_at: Instant,
    batch: Vec<String>,
    last_pending: String,
    run_lines: usize,
    done: bool,
    display: Arc<Mutex<DisplayBuf>>,
    /// The command line the shell's `C` mark gave, for the run that starts.
    typed: Option<String>,
    /// Plain mode: the line being typed, which the app edits (there is no
    /// shell to do it).
    plain_line: Vec<u8>,
}

impl Actor {
    fn new(mut config: TerminalConfig, events: Sender<TerminalEvent>, state: Arc<Mutex<TerminalState>>, display: Arc<Mutex<DisplayBuf>>) -> Actor {
        if config.shell.is_empty() {
            config.shell = integration::login_shell();
        }
        let folder = config.folder.to_string_lossy().into_owned();
        let now = Instant::now();
        Actor {
            config,
            events,
            state,
            pty: None,
            bytes: None,
            filter: StreamFilter::new(),
            marks: Marks::Unknown,
            phase: Phase::Stopped,
            folder,
            previous_folder: None,
            queued: None,
            submitted: None,
            command: String::new(),
            stopping: false,
            kill_at: None,
            started_at: now,
            last_bytes_at: now,
            batch: Vec::new(),
            last_pending: String::new(),
            run_lines: 0,
            done: false,
            display,
            typed: None,
            plain_line: Vec::new(),
        }
    }

    async fn run(mut self, control: Receiver<Control>, shutdown: Receiver<()>) {
        if self.config.start_now {
            self.start_shell().await;
        }
        while !self.done {
            let deadline = self.deadline();
            let bytes = self.bytes.clone();
            tokio::select! {
                biased;
                _ = shutdown.recv() => break,
                c = control.recv() => match c {
                    Ok(c) => self.control(c).await,
                    Err(_) => break,
                },
                data = recv(bytes) => match data {
                    Ok(data) => self.on_bytes(data).await,
                    Err(_) => self.on_end().await,
                },
                _ = sleep(deadline) => self.tick().await,
            }
        }
        self.kill_all();
    }

    fn deadline(&self) -> Option<Instant> {
        let mut at = self.kill_at;
        if self.phase == Phase::Starting && self.marks == Marks::Unknown {
            let quiet = self.last_bytes_at + NO_MARKS_QUIET;
            let limit = self.started_at + NO_MARKS_LIMIT;
            let d = quiet.min(limit);
            at = Some(at.map_or(d, |a| a.min(d)));
        }
        at
    }

    async fn emit(&mut self, event: TerminalEvent) {
        // What the panel says besides the state: kept where it reads it.
        match &event {
            TerminalEvent::Note(text) => self.state.lock().unwrap().note = text.clone(),
            TerminalEvent::Greeting(text) => self.state.lock().unwrap().greeting = text.clone(),
            TerminalEvent::RunStarted { .. } => self.state.lock().unwrap().note.clear(),
            _ => {}
        }
        if self.events.send(event).await.is_err() {
            self.done = true;
        }
    }

    fn publish(&self) {
        let mut s = self.state.lock().unwrap();
        s.phase = self.phase;
        s.folder = self.folder.clone();
        s.command = self.command.clone();
        s.pending = self.last_pending.clone();
        s.full_screen = self.filter.full_screen();
        s.no_marks = self.marks == Marks::Plain;
        s.run_lines = self.run_lines;
        s.process_id = self.pty.as_ref().and_then(|p| p.process_id());
    }

    fn kill_all(&mut self) {
        if let Some(mut pty) = self.pty.take() {
            pty.kill();
        }
        self.bytes = None;
    }

    async fn start_shell(&mut self) {
        self.kill_all();
        let shell = self.config.shell.clone();
        let launch = match integration::launch(&shell, &self.config.support_dir) {
            Ok(l) => l,
            Err(e) => {
                self.emit(TerminalEvent::Failed(format!("Could not prepare {shell}: {e}"))).await;
                return;
            }
        };
        let folder = PathBuf::from(&self.folder);
        let folder = if folder.is_dir() { folder } else { home_dir() };
        match PtyProcess::spawn(&launch, &folder, self.config.cols, self.config.rows) {
            Ok(pty) => {
                self.bytes = Some(pty.output().clone());
                self.pty = Some(pty);
                self.filter = StreamFilter::new();
                self.display.lock().unwrap().clear();
                self.typed = None;
                self.plain_line.clear();
                self.marks = Marks::Unknown;
                self.phase = Phase::Starting;
                self.started_at = Instant::now();
                self.last_bytes_at = self.started_at;
                self.last_pending.clear();
                self.stopping = false;
                self.kill_at = None;
                self.publish();
                self.emit(TerminalEvent::ShellStarted).await;
            }
            Err(e) => {
                self.phase = Phase::Stopped;
                self.publish();
                self.emit(TerminalEvent::Failed(format!("Could not start {shell}: {e}"))).await;
            }
        }
    }

    async fn control(&mut self, control: Control) {
        match control {
            Control::Submit(line) => self.submit(line).await,
            Control::Keys(keys) => self.keys(keys).await,
            Control::Stop => self.stop().await,
            Control::Resize(cols, rows) => {
                self.config.cols = cols;
                self.config.rows = rows;
                if let Some(pty) = &self.pty {
                    pty.resize(cols, rows);
                }
            }
            Control::StopShell => {
                self.kill_all();
                self.display.lock().unwrap().clear();
                self.state.lock().unwrap().display_rev += 1;
                self.queued = None;
                self.phase = Phase::Stopped;
                self.kill_at = None;
                self.filter = StreamFilter::new();
                self.last_pending.clear();
                self.run_lines = 0;
                self.publish();
            }
        }
    }

    /// Keys, as a terminal sends them. They go straight to the shell, which
    /// edits the line, completes, keeps its history and draws its prompt;
    /// the app only starts a stopped shell on Enter. With a shell that gives
    /// no marks there is none to do that, and the app edits the line.
    async fn keys(&mut self, keys: Vec<u8>) {
        match (self.phase, self.marks) {
            (Phase::Stopped, _) => {
                if keys.iter().any(|b| matches!(b, b'\r' | b'\n')) {
                    self.queued = None;
                    self.marks = Marks::Unknown;
                    self.start_shell().await;
                }
            }
            (Phase::Idle, Marks::Plain) => self.plain_keys(keys).await,
            _ => self.write(&keys),
        }
    }

    /// Plain mode: what is typed at the prompt is the app's to edit.
    async fn plain_keys(&mut self, keys: Vec<u8>) {
        let mut skip = 0usize;
        let mut echo = Vec::new();
        let mut run: Option<String> = None;
        let mut bytes = keys.into_iter().peekable();
        while let Some(b) = bytes.next() {
            if skip > 0 {
                // The rest of an escape sequence (an arrow key).
                skip = if (0x40..=0x7e).contains(&b) && b != b'[' { 0 } else { skip };
                continue;
            }
            match b {
                0x1b => skip = 1,
                b'\r' | b'\n' => {
                    echo.extend_from_slice(b"\r\n");
                    run = Some(String::from_utf8_lossy(&std::mem::take(&mut self.plain_line)).into_owned());
                    break;
                }
                0x7f | 0x08 => {
                    let mut popped = false;
                    while let Some(last) = self.plain_line.pop() {
                        popped = true;
                        if !(0x80..0xc0).contains(&last) {
                            break;
                        }
                    }
                    if popped {
                        echo.extend_from_slice(b"\x08 \x08");
                    }
                }
                0x03 => {
                    self.plain_line.clear();
                    echo.extend_from_slice(b"^C\r\n");
                    run = Some(String::new());
                    break;
                }
                b if b >= 0x20 && b != 0x7f => {
                    self.plain_line.push(b);
                    echo.push(b);
                }
                _ => {}
            }
        }
        self.show(&echo).await;
        match run {
            Some(line) if !line.trim().is_empty() => self.run_plain(line).await,
            Some(_) => self.plain_prompt().await,
            None => {}
        }
    }

    /// Plain mode: the prompt the app draws, with the folder.
    async fn plain_prompt(&mut self) {
        self.display.lock().unwrap().clear();
        self.state.lock().unwrap().display_rev += 1;
        let text = format!("{} › ", super::source::tilde(&self.folder));
        self.show(text.as_bytes()).await;
    }

    /// Bytes for the terminal screen.
    async fn show(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.display.lock().unwrap().push(bytes);
        self.state.lock().unwrap().display_rev += 1;
        self.emit(TerminalEvent::Display).await;
    }

    fn write(&mut self, bytes: &[u8]) {
        if let Some(pty) = &mut self.pty {
            let _ = pty.write(bytes);
        }
    }

    async fn submit(&mut self, line: String) {
        match (self.phase, self.marks) {
            (Phase::Running, _) => {
                // A line typed to a running program.
                self.write(format!("{line}\r").as_bytes());
            }
            (Phase::Stopped, _) => {
                self.queued = Some(line);
                self.marks = Marks::Unknown;
                self.start_shell().await;
            }
            (Phase::Starting, _) => self.queued = Some(line),
            (Phase::Idle, Marks::Plain) => self.run_plain(line).await,
            (Phase::Idle, _) => self.send_line(line),
        }
    }

    fn send_line(&mut self, line: String) {
        self.submitted = Some(line.clone());
        self.write(format!("{line}\r").as_bytes());
    }

    async fn stop(&mut self) {
        if self.phase != Phase::Running {
            return;
        }
        self.stopping = true;
        if let Some(pty) = &mut self.pty {
            let _ = pty.interrupt();
        }
        self.kill_at = Some(Instant::now() + STOP_GRACE);
    }

    async fn tick(&mut self) {
        let now = Instant::now();
        if self.kill_at.is_some_and(|at| at <= now) {
            self.kill_at = None;
            if self.phase == Phase::Running {
                self.force_stop("The command did not stop: it was killed".into()).await;
            }
        }
        if self.phase == Phase::Starting
            && self.marks == Marks::Unknown
            && (now >= self.last_bytes_at + NO_MARKS_QUIET || now >= self.started_at + NO_MARKS_LIMIT)
        {
            self.go_plain().await;
        }
    }

    /// The command ignored ⌃C: kill it, and start the shell again when the
    /// kill took the shell with it.
    async fn force_stop(&mut self, why: String) {
        if self.marks == Marks::Plain {
            self.kill_all();
            self.end_run(Some(137)).await;
            self.emit(TerminalEvent::Ready).await;
            self.plain_prompt().await;
            return;
        }
        let killed = self.pty.as_mut().is_some_and(|p| p.kill_foreground());
        if !killed {
            // The shell itself (or a Windows Job Object): everything goes.
            self.kill_all();
            self.end_run(None).await;
            self.phase = Phase::Stopped;
            self.publish();
            self.emit(TerminalEvent::Note(why.clone())).await;
            let folder = self.folder.clone();
            self.start_shell().await;
            self.emit(TerminalEvent::Note(format!("Shell started again in {folder}"))).await;
            return;
        }
        self.emit(TerminalEvent::Note(why.clone())).await;
    }

    async fn go_plain(&mut self) {
        self.marks = Marks::Plain;
        self.kill_all();
        self.phase = Phase::Idle;
        self.publish();
        self.emit(TerminalEvent::NoMarks).await;
        self.emit(TerminalEvent::Ready).await;
        if let Some(line) = self.queued.take() {
            self.run_plain(line).await;
        } else {
            self.plain_prompt().await;
        }
    }

    /// Plain mode: `cd` is the app's; any other line runs on its own.
    async fn run_plain(&mut self, line: String) {
        if let Some(target) = cd_target(&line) {
            self.change_folder(&target).await;
            self.emit(TerminalEvent::Ready).await;
            self.plain_prompt().await;
            return;
        }
        let launch: Launch = integration::one_line(&self.config.shell, &line);
        match PtyProcess::spawn(&launch, Path::new(&self.folder), self.config.cols, self.config.rows) {
            Ok(pty) => {
                self.bytes = Some(pty.output().clone());
                self.pty = Some(pty);
                self.filter = StreamFilter::new();
                self.filter.start_output();
                self.command = line.clone();
                self.run_lines = 0;
                self.phase = Phase::Running;
                self.stopping = false;
                self.last_pending.clear();
                self.publish();
                let folder = self.folder.clone();
                self.emit(TerminalEvent::RunStarted { command: line, folder }).await;
            }
            Err(e) => {
                self.emit(TerminalEvent::Failed(format!("Could not run the line: {e}"))).await;
                self.emit(TerminalEvent::Ready).await;
            }
        }
    }

    async fn change_folder(&mut self, target: &str) {
        let home = home_dir();
        let next = match target {
            "" | "~" => home,
            "-" => match &self.previous_folder {
                Some(p) => PathBuf::from(p),
                None => PathBuf::from(&self.folder),
            },
            t => {
                let t = t.strip_prefix("~/").map(|rest| home.join(rest)).unwrap_or_else(|| PathBuf::from(t));
                if t.is_absolute() { t } else { Path::new(&self.folder).join(t) }
            }
        };
        match next.canonicalize() {
            Ok(path) if path.is_dir() => {
                let text = path.to_string_lossy().into_owned();
                let text = text.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(text);
                self.previous_folder = Some(std::mem::replace(&mut self.folder, text.clone()));
                self.publish();
                self.emit(TerminalEvent::Folder(text)).await;
            }
            _ => self.emit(TerminalEvent::Note(format!("cd: no such folder: {target}"))).await,
        }
    }

    async fn on_bytes(&mut self, data: Vec<u8>) {
        self.last_bytes_at = Instant::now();
        let mut events = Vec::new();
        // What the shell draws outside a command (its prompt and the line
        // being edited) is for the screen; what a command prints is only the
        // log. The prompt's mark starts the screen over.
        let mut shown: Vec<u8> = Vec::new();
        let mut cleared = false;
        for &byte in &data {
            let outside = !self.filter.in_output();
            let before = events.len();
            self.filter.feed(&[byte], &mut events);
            if outside {
                shown.push(byte);
            }
            if events[before..].iter().any(|e| matches!(e, FilterEvent::PromptStart)) {
                shown.clear();
                cleared = true;
            }
        }
        // ConPTY (Windows) asks where the cursor is as it starts and waits for
        // the answer; the screen may not exist (the panel is closed), so the
        // session answers, and the screen is not asked as well.
        if cfg!(windows) && self.phase == Phase::Starting {
            for _ in 0..take_cursor_queries(&mut shown) {
                self.write(CURSOR_REPLY);
            }
        }
        if cleared || !shown.is_empty() {
            if self.marks != Marks::Plain {
                let mut display = self.display.lock().unwrap();
                if cleared {
                    display.clear();
                }
                display.push(&shown);
                drop(display);
                self.state.lock().unwrap().display_rev += 1;
                self.emit(TerminalEvent::Display).await;
            }
        }
        for event in events {
            self.on_filter(event).await;
            if self.done {
                return;
            }
        }
        self.flush_lines().await;
        let pending = self.filter.pending().to_string();
        if pending != self.last_pending {
            self.last_pending = pending.clone();
            self.publish();
            self.emit(TerminalEvent::Pending(pending)).await;
        }
    }

    async fn flush_lines(&mut self) {
        if self.batch.is_empty() {
            return;
        }
        let lines = std::mem::take(&mut self.batch);
        self.run_lines += lines.len();
        self.publish();
        self.emit(TerminalEvent::Lines { lines, at_ms: crate::index::arrival::local_clock_ms() }).await;
    }

    async fn on_filter(&mut self, event: FilterEvent) {
        match event {
            FilterEvent::Line(line) => {
                // The terminal echoes ⌃C as `^C`; it is not output.
                if self.stopping && line == "^C" {
                    return;
                }
                self.batch.push(line);
            }
            FilterEvent::Greeting(text) => self.emit(TerminalEvent::Greeting(text)).await,
            FilterEvent::Folder(folder) => {
                self.flush_lines().await;
                if folder != self.folder {
                    self.previous_folder = Some(std::mem::replace(&mut self.folder, folder.clone()));
                }
                self.publish();
                self.emit(TerminalEvent::Folder(folder)).await;
            }
            FilterEvent::PromptStart => {
                self.flush_lines().await;
                self.marks = Marks::Marked;
                if self.phase == Phase::Running {
                    // The prompt came without an end mark.
                    self.end_run(None).await;
                }
                let first = self.phase != Phase::Idle;
                self.phase = Phase::Idle;
                self.publish();
                if first {
                    self.emit(TerminalEvent::Ready).await;
                }
                if let Some(line) = self.queued.take() {
                    self.send_line(line);
                }
            }
            FilterEvent::CommandLineStart => {
                self.marks = Marks::Marked;
            }
            FilterEvent::CommandLine(text) => {
                self.typed = Some(text);
            }
            FilterEvent::OutputStart => {
                self.flush_lines().await;
                self.marks = Marks::Marked;
                let submitted = self.submitted.take();
                self.command = self.typed.take().or(submitted).unwrap_or_default();
                self.run_lines = 0;
                self.stopping = false;
                self.phase = Phase::Running;
                self.publish();
                let folder = self.folder.clone();
                self.emit(TerminalEvent::RunStarted { command: self.command.clone(), folder }).await;
            }
            FilterEvent::CommandEnd(code) => {
                self.flush_lines().await;
                self.end_run(code).await;
            }
            FilterEvent::FullScreen(on) => {
                self.flush_lines().await;
                self.publish();
                self.emit(TerminalEvent::FullScreen(on)).await;
                // The panel cannot draw it and the keys would go to a program nobody sees:
                // end it at once (⌃C would not leave vim anyway).
                if on && self.phase == Phase::Running && !self.stopping {
                    self.stopping = true;
                    let program = full_screen_name(&self.command);
                    let why = format!("{program} is a full-screen program: it was ended. Use your own terminal for it.");
                    self.force_stop(why).await;
                }
            }
        }
    }

    async fn end_run(&mut self, code: Option<i32>) {
        if self.phase != Phase::Running {
            return;
        }
        let stopped = self.stopping;
        self.stopping = false;
        self.kill_at = None;
        self.phase = Phase::Idle;
        self.last_pending.clear();
        self.publish();
        self.emit(TerminalEvent::Pending(String::new())).await;
        self.emit(TerminalEvent::RunEnded { code, stopped }).await;
    }

    /// The pty ended: the shell is gone, or a line that ran on its own is done.
    async fn on_end(&mut self) {
        self.flush_lines().await;
        let code = {
            let mut code = None;
            if let Some(pty) = &mut self.pty {
                for _ in 0..50 {
                    if let Some(c) = pty.exited() {
                        code = Some(c);
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
            code
        };
        self.pty = None;
        self.bytes = None;
        if self.marks == Marks::Plain {
            // The line has ended.
            let pending = self.filter.pending().to_string();
            if !pending.is_empty() {
                self.batch.push(pending);
                self.flush_lines().await;
            }
            self.end_run(code.map(|c| c as i32)).await;
            self.phase = Phase::Idle;
            self.publish();
            self.emit(TerminalEvent::Ready).await;
            self.plain_prompt().await;
            return;
        }
        if self.phase == Phase::Running {
            self.end_run(code.map(|c| c as i32)).await;
        }
        self.phase = Phase::Stopped;
        self.last_pending.clear();
        self.publish();
        self.emit(TerminalEvent::ShellExited(code)).await;
    }
}

/// The program of a command line, for what is said about it: its first word
/// (after `sudo` and `VAR=value`), without its folder.
fn full_screen_name(command: &str) -> String {
    let word = command
        .split_whitespace()
        .find(|w| *w != "sudo" && !(w.contains('=') && !w.starts_with('-') && !w.contains('/')))
        .unwrap_or("The command");
    word.rsplit(['/', '\\']).next().unwrap_or(word).to_string()
}

/// What a terminal answers to a cursor position query: row 1, column 1.
const CURSOR_REPLY: &[u8] = b"\x1b[1;1R";

/// Takes every cursor position query (`ESC [ 6 n`) out of `bytes`; how many.
fn take_cursor_queries(bytes: &mut Vec<u8>) -> usize {
    const QUERY: &[u8] = b"\x1b[6n";
    let mut count = 0;
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(QUERY) {
            count += 1;
            i += QUERY.len();
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    if count > 0 {
        *bytes = out;
    }
    count
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// The folder a `cd` line names (`""` for a bare `cd`), or `None` when the
/// line is anything else.
fn cd_target(line: &str) -> Option<String> {
    let line = line.trim();
    let rest = line.strip_prefix("cd")?;
    if !(rest.is_empty() || rest.starts_with(char::is_whitespace)) {
        return None;
    }
    let target = rest.trim();
    // `cd a && make` and the like are a command line, not a folder change.
    if target.contains(['&', '|', ';', '$', '`', '(', '>', '<']) {
        return None;
    }
    let target = target.trim_matches(|c| c == '"' || c == '\'');
    Some(target.to_string())
}

async fn recv(rx: Option<Receiver<Vec<u8>>>) -> Result<Vec<u8>, async_channel::RecvError> {
    match rx {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}

async fn sleep(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::{cd_target, full_screen_name, take_cursor_queries};

    #[test]
    fn the_program_of_a_command_line_is_named_for_the_note() {
        assert_eq!(full_screen_name("vim notes.md"), "vim");
        assert_eq!(full_screen_name("sudo /usr/bin/htop"), "htop");
        assert_eq!(full_screen_name("EDITOR=vim LESS=R less /etc/hosts"), "less");
        assert_eq!(full_screen_name(""), "The command");
    }

    #[test]
    fn cursor_queries_are_taken_out_and_counted() {
        let mut b = b"a\x1b[6nb\x1b[6n\x1b[6nc\x1b[1m".to_vec();
        assert_eq!(take_cursor_queries(&mut b), 3);
        assert_eq!(b, b"abc\x1b[1m");
        let mut b = b"plain".to_vec();
        assert_eq!(take_cursor_queries(&mut b), 0);
        assert_eq!(b, b"plain");
    }

    #[test]
    fn cd_lines_are_recognised() {
        assert_eq!(cd_target("cd"), Some(String::new()));
        assert_eq!(cd_target("cd api"), Some("api".into()));
        assert_eq!(cd_target("  cd   ~/app  "), Some("~/app".into()));
        assert_eq!(cd_target("cd 'my app'"), Some("my app".into()));
        assert_eq!(cd_target("cd -"), Some("-".into()));
    }

    #[test]
    fn other_lines_are_not_cd() {
        assert_eq!(cd_target("cdrecord x"), None);
        assert_eq!(cd_target("ls"), None);
        assert_eq!(cd_target("cd api && make"), None);
        assert_eq!(cd_target("cd $HOME"), None);
    }
}
