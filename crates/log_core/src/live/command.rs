//! `RemoteCommandSource`: a command run on a Server whose output is read as
//! lines, like a file that is being written.
//!
//! The command runs through an exec channel with no terminal and its input
//! closed. Each execution is a Run: a fresh Run starts a Generation (line
//! numbers from 1); a Run resumed by time after a lost connection goes on with
//! the Generation before it. A Command Preset that was not edited is resumed
//! from the time of its last line (`ResumePoint`); a typed command is run again
//! as it was typed, with a Break saying lines may be missing or repeated.

use super::resume::{ResumePoint, Verdict, parse_timestamp};
use super::source::{
    BreakKind, Inbox, LineSource, Outbox, RestartKind, SourceCommand, SourceEvent, SourceHandle, SourceStatus,
    StreamMask, remote_channels,
};
use super::splitter::LineSplitter;
use super::supervisor::{Connector, Served, SshConnector, Supervised, supervise, wait_for_command};
use crate::adb::advanced::LogcatShape;
use crate::model::Stream;
use crate::remote::{ConnectError, ExecEvent, ExecStream, PresetFields, RemoteHub, RemoteSession, ServerStore};
use crate::workspace::log_space::RemoteTarget;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// First and longest wait before a Run is started again after the command
/// exited, with Restart on exit on.
const RESTART_BACKOFF_FIRST: Duration = Duration::from_secs(1);
const RESTART_BACKOFF_MAX: Duration = Duration::from_secs(30);
/// A Run that lived this long starts the backoff over.
const RUN_LONG_ENOUGH: Duration = Duration::from_secs(60);
/// Runs in a row that exit with a code other than 0 within `QUICK_EXIT`
/// before Restart on exit gives up.
const QUICK_FAILURES_BEFORE_STOP: u32 = 5;
const QUICK_EXIT: Duration = Duration::from_secs(10);
/// How long a resumed Run may go without a line that has a time before it is
/// taken to have worked; until then its output is held back, so that a tool
/// that does not know the since flag shows its usage text nowhere.
const RESUME_PROOF_WITHIN: Duration = Duration::from_secs(3);

pub struct RemoteCommandSource {
    pub hub: Arc<RemoteHub>,
    /// The Servers as they are now (edits apply to the next connection).
    pub servers: Arc<Mutex<ServerStore>>,
    pub server_id: String,
    pub command: String,
    /// The Command Preset the command was written from, only while the
    /// command is exactly what it writes.
    pub preset: Option<PresetFields>,
    pub restart_on_exit: bool,
    /// `<server>$ <command>`.
    pub name: String,
    pub window: usize,
    /// The last lines of the Run its Remote Cache kept, oldest first: the
    /// command runs again below them, resumed from the time of the last
    /// one when it can be. Empty: nothing kept, the first Run.
    pub previous: Vec<(Stream, String)>,
}

/// What a Remote Command runs on: an SSH session, or an ADB device.
pub(crate) trait CommandSession {
    type Run: CommandRun;
    async fn exec_stream(&self, command: &str) -> Result<Self::Run, String>;
    /// The connection is gone.
    fn is_closed(&self) -> bool;
    /// The place's name, for "may still be running on <place>".
    fn place_name(&self) -> String;
    /// What the next Run is: the Command Preset it is written from and the
    /// apps a Logcat keeps (ADB). Called before each Run; nothing to do for
    /// SSH.
    fn use_apps(&self, _preset: Option<&PresetFields>, _packages: &[String]) {}
}

/// One Run of a command.
pub(crate) trait CommandRun {
    /// The next piece of output, then `Exited`, then `None`.
    async fn next(&mut self) -> Option<ExecEvent>;
    /// End the Run; `false` when it may still be running.
    async fn terminate(self) -> bool;
    /// The processes of the apps a Logcat keeps, when they are new or have
    /// changed (all of them, on the first call of a Run that filters): sent to
    /// the app as `SourceEvent::Processes`. `None` for a Run that does not
    /// filter by app.
    fn processes(&mut self) -> Option<Vec<(u32, String)>> {
        None
    }
}

impl CommandSession for RemoteSession {
    type Run = ExecStream;

    async fn exec_stream(&self, command: &str) -> Result<ExecStream, String> {
        RemoteSession::exec_stream(self, command).await
    }

    fn is_closed(&self) -> bool {
        RemoteSession::is_closed(self)
    }

    fn place_name(&self) -> String {
        self.server.name.clone()
    }
}

impl CommandRun for ExecStream {
    async fn next(&mut self) -> Option<ExecEvent> {
        ExecStream::next(self).await
    }

    async fn terminate(self) -> bool {
        ExecStream::terminate(self).await
    }
}

/// What a Remote Command source runs, wherever it runs it.
pub(crate) struct CommandSpec {
    /// The place: a Server id, or an ADB Device's.
    pub(crate) server_id: String,
    pub(crate) command: String,
    pub(crate) preset: Option<PresetFields>,
    pub(crate) restart_on_exit: bool,
    pub(crate) name: String,
    pub(crate) window: usize,
    pub(crate) previous: Vec<(Stream, String)>,
    /// The apps of a Logcat (ADB); empty: every app.
    pub(crate) packages: Vec<String>,
}

impl LineSource for RemoteCommandSource {
    fn spawn(self) -> SourceHandle {
        let (event_tx, command_rx, handle) = remote_channels();
        let hub = self.hub.clone();
        hub.spawn(async move { self.run(event_tx, command_rx).await });
        handle
    }
}

/// How the next Run starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plan {
    /// The first Run, as written, with no Break.
    First,
    /// The user pressed Restart: as written, a new Generation.
    Manual,
    /// The command exited and Restart on exit is on.
    OnExit,
    /// The connection came back.
    AfterDisconnect,
    /// Resuming did not work: as written, a new Generation.
    ResumeFailed,
    /// The user edited the command: the new one runs as written. Its Break
    /// was already sent when the edit was applied.
    Replaced,
    /// Below the output of an earlier Run kept in the Remote Cache.
    Reopened,
}

/// What a wait ended with.
#[derive(Debug, PartialEq, Eq)]
enum Wake {
    Timeout,
    Restart,
    Reconnect,
    /// Restart on exit was turned on or off.
    Changed,
    /// The command (and maybe the Server) was edited: see `State::apply_replacement`.
    Replace,
    Closed,
}

/// How a Run ended.
enum RunEnd {
    Closed,
    Restart,
    /// The command was edited while the Run was going.
    Replace,
    /// The Run was a resume and the tool did not take its since flag.
    ResumeFailed,
    Exited(Option<u32>),
}

/// How a Run is started.
struct RunStart {
    command: String,
    /// A resumed Run holds its output back until it has shown it works; the
    /// Break that goes with it waits too.
    resumed: bool,
    deferred_break: Option<BreakKind>,
}

/// What a Replace asks for.
struct Replacement {
    server_id: String,
    command: String,
    preset: Option<PresetFields>,
    name: String,
    packages: Vec<String>,
}

/// What survives a lost connection and the end of a Run.
struct State {
    /// What runs, and where. An edit changes these while the source goes on.
    server_id: String,
    command: String,
    preset: Option<PresetFields>,
    /// The apps of a Logcat (ADB); empty: every app.
    packages: Vec<String>,
    /// A Run told the app its processes (so an empty list is told when a
    /// Run stops filtering).
    listed: bool,
    /// `<server>$ <command>`.
    name: String,
    /// An edit waiting to be applied (when no Run is in the way).
    replacement: Option<Replacement>,
    /// How the first Run on the next connection starts.
    next: Plan,
    window: usize,
    paused: bool,
    restart_on_exit: bool,
    /// Lines output while Paused, at most `window`.
    queue: VecDeque<(Stream, String)>,
    /// Lines dropped from `queue` for the Live Window, not yet announced.
    dropped: u32,
    splitters: [LineSplitter; 2],
    /// `None` for a typed or edited command, or once resuming failed.
    resume: Option<ResumePoint>,
    resume_disabled: bool,
    /// A Run has been started before.
    started: bool,
}

impl State {
    /// Apply what does not end the Run; `Close` and `Restart` are for the
    /// caller.
    fn handle(&mut self, command: SourceCommand, events: &Outbox) -> Wake {
        match command {
            SourceCommand::Close => return Wake::Closed,
            SourceCommand::Restart => return Wake::Restart,
            SourceCommand::Reconnect => return Wake::Reconnect,
            SourceCommand::Replace { server_id, target: RemoteTarget::Command { command, preset, packages, .. }, name } => {
                self.replacement = Some(Replacement { server_id, command, preset, name, packages });
                return Wake::Replace;
            }
            // A file is never swapped into a command.
            SourceCommand::Replace { .. } => {}
            // The app drops the lines it holds; the command goes on, numbers
            // keep counting. A command has no older lines to load.
            SourceCommand::Clear => {}
            SourceCommand::Pause => self.paused = true,
            SourceCommand::Resume => {
                self.paused = false;
                self.flush_queue(events);
            }
            SourceCommand::SetWindow(n) => {
                self.window = n;
                self.trim_queue();
            }
            SourceCommand::SetRestartOnExit(on) => {
                self.restart_on_exit = on;
                return Wake::Changed;
            }
        }
        Wake::Timeout
    }

    /// Switch to the edited command: the lines held stay, a Break says what
    /// changed, and what runs next is a new Run, a new Generation.
    fn apply_replacement(&mut self, events: &Outbox) {
        let Some(new) = self.replacement.take() else { return };
        events.push(SourceEvent::CommandChanged { from: self.name.clone(), to: new.name.clone() });
        self.server_id = new.server_id;
        self.command = new.command;
        self.preset = new.preset;
        self.packages = new.packages;
        self.name = new.name;
        self.resume_disabled = false;
        self.next = Plan::Replaced;
        self.resume = self.preset.clone().map(ResumePoint::new);
        self.queue.clear();
        self.dropped = 0;
        self.splitters = [LineSplitter::new(), LineSplitter::new()];
    }

    /// Restart was asked while no Run could be restarted: the next one is a
    /// Restart, unless it is the first of an edited command anyway.
    fn restart_asked(&mut self) {
        if self.next != Plan::Replaced {
            self.next = Plan::Manual;
        }
    }

    /// How the first Run on this connection starts; later ones on another
    /// connection come after a disconnect.
    fn take_plan(&mut self) -> Plan {
        let after = if self.started { Plan::AfterDisconnect } else { Plan::First };
        std::mem::replace(&mut self.next, after)
    }

    fn trim_queue(&mut self) {
        let keep = self.window.max(1);
        while self.queue.len() > keep {
            self.queue.pop_front();
            self.dropped += 1;
        }
    }

    /// Send what was held while Paused.
    fn flush_queue(&mut self, events: &Outbox) {
        if self.dropped > 0 {
            events.push(SourceEvent::Break { kind: BreakKind::Skipped(self.dropped) });
            self.dropped = 0;
        }
        if !self.queue.is_empty() {
            let batch: Vec<(Stream, String)> = self.queue.drain(..).collect();
            send_lines(events, batch, dateless_logcat(self.preset.as_ref()));
        }
    }

    /// Give lines to the app now, or hold them while Paused.
    fn deliver(&mut self, events: &Outbox, batch: Vec<(Stream, String)>) {
        if batch.is_empty() {
            return;
        }
        if self.paused {
            self.queue.extend(batch);
            self.trim_queue();
        } else {
            send_lines(events, batch, dateless_logcat(self.preset.as_ref()));
        }
    }

    /// The command of a Run that starts again after the connection was lost
    /// or the command exited, when it cannot be resumed by time: as written,
    /// except for a Logcat whose lines carry no date, which reads from now
    /// on (`-T 1`: its newest line, and what follows) because the time of
    /// its last line is not known to resume from.
    fn from_now_command(&self) -> String {
        match &self.preset {
            Some(PresetFields::Logcat { buffers, advanced, .. }) if !LogcatShape::of(advanced).date => {
                let now = PresetFields::Logcat { buffers: buffers.clone(), lines: 1, advanced: advanced.clone() };
                now.first_command().unwrap_or_else(|| self.command.clone())
            }
            _ => self.command.clone(),
        }
    }

    /// The command and time of the last line to resume a Run from, when the
    /// command can be resumed by time: never a Logcat whose lines carry no
    /// date (it has no time of its last line).
    fn resumable(&self) -> Option<(String, u32)> {
        if dateless_logcat(self.preset.as_ref()) {
            return None;
        }
        self.resume.as_ref().filter(|_| !self.resume_disabled).and_then(|rp| rp.command().map(|command| (command, rp.last_seconds_of_day().unwrap_or(0))))
    }
}

/// A Logcat whose lines carry no date (layouts brief, tag, process, thread
/// and raw, or time since boot): the app gives its lines the time it read
/// them (Arrival Time, as for a Local Live File), since resuming by time is
/// not possible for it either.
fn dateless_logcat(preset: Option<&PresetFields>) -> bool {
    matches!(preset, Some(PresetFields::Logcat { advanced, .. }) if !LogcatShape::of(advanced).date)
}

/// Lines to the app. A batch of a Logcat with no dates says when it was read.
fn send_lines(events: &Outbox, batch: Vec<(Stream, String)>, arrival: bool) {
    let streams: StreamMask = batch.iter().map(|(s, _)| *s).collect();
    let lines: Vec<String> = batch.into_iter().map(|(_, l)| l).collect();
    let arrival_ms = arrival.then(crate::index::arrival::local_clock_ms);
    events.push(SourceEvent::Append { lines, bytes: Vec::new(), streams: Some(streams), arrival_ms });
}

/// A Remote Command kept connected by the supervisor.
struct CommandLive<'a> {
    st: State,
    events: &'a Outbox,
    commands: &'a Inbox,
}

impl<S: CommandSession> Supervised<S> for CommandLive<'_> {
    fn server_id(&self) -> &str {
        &self.st.server_id
    }

    fn shown(&self) -> bool {
        self.st.started
    }

    async fn serve(&mut self, session: &Arc<S>, _was_down: bool) -> Served {
        Runner.serve(session, &mut self.st, self.events, self.commands).await
    }

    fn retrying(&mut self, error: &ConnectError) {
        self.events.push(SourceEvent::Problem(error.message()));
    }

    async fn wait_for_reconnect(&mut self) -> bool {
        loop {
            match wait(None, self.commands, &mut self.st, self.events).await {
                Wake::Reconnect => return true,
                Wake::Closed => return false,
                Wake::Restart => self.st.restart_asked(),
                // Nothing runs: the edited command is connected to at once.
                Wake::Replace => {
                    self.st.apply_replacement(self.events);
                    return true;
                }
                Wake::Changed | Wake::Timeout => {}
            }
        }
    }

    async fn sleep(&mut self, duration: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + duration;
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            match wait(Some(left), self.commands, &mut self.st, self.events).await {
                Wake::Timeout | Wake::Reconnect => return true,
                Wake::Closed => return false,
                Wake::Restart => self.st.restart_asked(),
                Wake::Replace => {
                    self.st.apply_replacement(self.events);
                    return true;
                }
                Wake::Changed => {}
            }
        }
    }
}

/// Wait for `duration` (for ever when `None`), handling what the app says
/// that does not end the wait.
async fn wait(
    duration: Option<Duration>,
    commands: &Inbox,
    st: &mut State,
    events: &Outbox,
) -> Wake {
    let deadline = duration.map(|d| tokio::time::Instant::now() + d);
    events.flush().await;
    loop {
        // What a command pushed (the lines held while Paused) goes out
        // before the wait goes on.
        let wake = wait_for_command(deadline, commands, |command| Some(st.handle(command, events))).await;
        events.flush().await;
        match wake {
            None => return Wake::Timeout,
            Some(Wake::Timeout) => {}
            Some(other) => return other,
        }
    }
}

impl RemoteCommandSource {
    async fn run(self, events: Outbox, commands: Inbox) {
        let spec = CommandSpec {
            server_id: self.server_id,
            command: self.command,
            preset: self.preset,
            restart_on_exit: self.restart_on_exit,
            name: self.name,
            window: self.window,
            previous: self.previous,
            packages: Vec::new(),
        };
        run_command(&SshConnector { hub: &self.hub, servers: &self.servers }, spec, events, commands).await;
    }
}

/// Run a Remote Command over `conn` until it is closed.
pub(crate) async fn run_command<C>(conn: &C, spec: CommandSpec, events: Outbox, commands: Inbox)
where
    C: Connector,
    C::Session: CommandSession,
{
    let st = State {
        server_id: spec.server_id.clone(),
        command: spec.command.clone(),
        preset: spec.preset.clone(),
        packages: spec.packages.clone(),
        listed: false,
        name: spec.name.clone(),
        replacement: None,
        next: if spec.previous.is_empty() { Plan::First } else { Plan::Reopened },
        window: spec.window,
        paused: false,
        restart_on_exit: spec.restart_on_exit,
        queue: VecDeque::new(),
        dropped: 0,
        splitters: [LineSplitter::new(), LineSplitter::new()],
        resume: spec.preset.clone().map(|preset| {
            let mut point = ResumePoint::new(preset);
            for (stream, line) in &spec.previous {
                point.record(*stream, line);
            }
            point
        }),
        resume_disabled: false,
        started: false,
    };
    let mut live = CommandLive { st, events: &events, commands: &commands };
    supervise(conn, &events, &mut live).await;
}

/// The steps of a Remote Command, the same over SSH and ADB.
struct Runner;

impl Runner {

    /// Run the command on `session`, again and again as the plan says, until
    /// the connection is lost, the source closed, or the user must act.
    async fn serve<S: CommandSession>(
        &self,
        session: &Arc<S>,
        st: &mut State,
        events: &Outbox,
        commands: &Inbox,
    ) -> Served {
        let mut plan = st.take_plan();
        if plan == Plan::Manual {
            self.reset_resume(st);
        }
        let on_server = st.server_id.clone();
        let mut backoff = RESTART_BACKOFF_FIRST;
        let mut quick_failures = 0u32;
        loop {
            if events.is_closed() {
                return Served::Closed;
            }
            let start = self.prepare(plan, st, events);
            events.flush().await;
            session.use_apps(st.preset.as_ref(), &st.packages);
            let mut stream = match session.exec_stream(&start.command).await {
                Ok(stream) => stream,
                Err(_) if session.is_closed() => return Served::Lost,
                Err(e) => {
                    return Served::Stopped(SourceStatus::Error(format!("{}: {e}", st.name)));
                }
            };
            events.push(SourceEvent::Run { command: start.command.clone() });
            events.push(SourceEvent::Status(SourceStatus::Live));
            match stream.processes() {
                Some(list) => {
                    st.listed = true;
                    events.push(SourceEvent::Processes(list));
                }
                // The Run before listed processes and this one filters no more.
                None if st.listed => {
                    st.listed = false;
                    events.push(SourceEvent::Processes(Vec::new()));
                }
                None => {}
            }
            st.started = true;
            st.next = Plan::AfterDisconnect;
            let started = Instant::now();
            match self.pump(&mut stream, st, events, commands, start).await {
                RunEnd::Closed => {
                    self.finish(stream, events, session, st).await;
                    return Served::Closed;
                }
                RunEnd::Replace => {
                    self.finish(stream, events, session, st).await;
                    st.apply_replacement(events);
                    if st.server_id != on_server {
                        return Served::Replaced;
                    }
                    st.next = Plan::AfterDisconnect;
                    plan = Plan::Replaced;
                    quick_failures = 0;
                    backoff = RESTART_BACKOFF_FIRST;
                }
                RunEnd::Restart => {
                    self.finish(stream, events, session, st).await;
                    plan = Plan::Manual;
                    quick_failures = 0;
                    backoff = RESTART_BACKOFF_FIRST;
                    self.reset_resume(st);
                }
                RunEnd::ResumeFailed => {
                    // The tool did not take the since flag: run it as written.
                    self.finish(stream, events, session, st).await;
                    st.resume_disabled = true;
                    st.resume = None;
                    events.push(SourceEvent::Problem("resume not supported".into()));
                    plan = Plan::ResumeFailed;
                }
                RunEnd::Exited(code) => {
                    if session.is_closed() {
                        return Served::Lost;
                    }
                    events.push(SourceEvent::Break { kind: BreakKind::Exited(code) });
                    events.push(SourceEvent::Status(SourceStatus::Exited(code)));
                    let lived = started.elapsed();
                    if code != Some(0) && lived < QUICK_EXIT {
                        quick_failures += 1;
                    } else {
                        quick_failures = 0;
                    }
                    if lived > RUN_LONG_ENOUGH {
                        backoff = RESTART_BACKOFF_FIRST;
                    }
                    // Wait for the backoff when Restart on exit is on, or for
                    // the user.
                    loop {
                        let automatic = st.restart_on_exit && quick_failures < QUICK_FAILURES_BEFORE_STOP;
                        match wait(automatic.then_some(backoff), commands, st, events).await {
                            Wake::Closed => return Served::Closed,
                            Wake::Replace => {
                                st.apply_replacement(events);
                                if st.server_id != on_server {
                                    return Served::Replaced;
                                }
                                st.next = Plan::AfterDisconnect;
                                plan = Plan::Replaced;
                                quick_failures = 0;
                                backoff = RESTART_BACKOFF_FIRST;
                                break;
                            }
                            Wake::Restart => {
                                plan = Plan::Manual;
                                quick_failures = 0;
                                backoff = RESTART_BACKOFF_FIRST;
                                self.reset_resume(st);
                                break;
                            }
                            // Reconnect is for a connection, not for a Run that exited.
                            Wake::Reconnect | Wake::Changed => {}
                            Wake::Timeout => {
                                if automatic {
                                    backoff = (backoff * 2).min(RESTART_BACKOFF_MAX);
                                    plan = Plan::OnExit;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Start counting from a fresh start of the command.
    fn reset_resume(&self, st: &mut State) {
        st.resume = st.preset.clone().filter(|_| !st.resume_disabled).map(ResumePoint::new);
    }

    /// The command line of the next Run, and the Break that goes before it.
    fn prepare(&self, plan: Plan, st: &mut State, events: &Outbox) -> RunStart {
        let written = st.command.clone();
        let as_written = |break_kind: Option<BreakKind>| {
            if let Some(kind) = break_kind {
                events.push(SourceEvent::Break { kind });
            }
            RunStart { command: written.clone(), resumed: false, deferred_break: None }
        };
        // Run again after a lost connection or an exit, with nothing to resume from.
        let from_now = st.from_now_command();
        let as_from_now = |break_kind: Option<BreakKind>| {
            if let Some(kind) = break_kind {
                events.push(SourceEvent::Break { kind });
            }
            RunStart { command: from_now.clone(), resumed: false, deferred_break: None }
        };
        match plan {
            Plan::First | Plan::Replaced => as_written(None),
            Plan::Manual => as_written(Some(BreakKind::Restarted(RestartKind::Manual))),
            Plan::ResumeFailed => as_written(Some(BreakKind::Restarted(RestartKind::ResumeFailed))),
            Plan::Reopened => {
                let resumable = st.resumable();
                match resumable {
                    Some((command, seconds)) => {
                        if let Some(rp) = st.resume.as_mut() {
                            rp.begin_resume();
                        }
                        let kind = BreakKind::Restarted(RestartKind::Reopened(Some(seconds)));
                        RunStart { command, resumed: true, deferred_break: Some(kind) }
                    }
                    None => {
                        self.reset_resume(st);
                        as_written(Some(BreakKind::Restarted(RestartKind::Reopened(None))))
                    }
                }
            }
            Plan::OnExit | Plan::AfterDisconnect => {
                let resumable = st.resumable();
                match resumable {
                    Some((command, seconds)) => {
                        if let Some(rp) = st.resume.as_mut() {
                            rp.begin_resume();
                        }
                        let kind = if plan == Plan::OnExit {
                            BreakKind::Restarted(RestartKind::OnExit)
                        } else {
                            BreakKind::Resumed(seconds)
                        };
                        RunStart { command, resumed: true, deferred_break: Some(kind) }
                    }
                    None => {
                        self.reset_resume(st);
                        as_from_now(Some(BreakKind::Restarted(if plan == Plan::OnExit {
                            RestartKind::OnExit
                        } else {
                            RestartKind::AfterDisconnect
                        })))
                    }
                }
            }
        }
    }

    /// Read the Run until it ends.
    async fn pump<R: CommandRun>(
        &self,
        stream: &mut R,
        st: &mut State,
        events: &Outbox,
        commands: &Inbox,
        start: RunStart,
    ) -> RunEnd {
        let mut proof = Proof {
            pending: start.resumed,
            deferred_break: start.deferred_break,
            held: Vec::new(),
            deadline: tokio::time::Instant::now() + RESUME_PROOF_WITHIN,
        };
        st.splitters = [LineSplitter::new(), LineSplitter::new()];
        loop {
            // The processes of a Logcat's apps, when the last output changed them.
            if let Some(list) = stream.processes() {
                events.push(SourceEvent::Processes(list));
            }
            // Backpressure: what the last output gave is taken by the app
            // before more output is read.
            events.flush().await;
            let proof_timer = async {
                if proof.pending {
                    tokio::time::sleep_until(proof.deadline).await
                } else {
                    std::future::pending().await
                }
            };
            tokio::select! {
                event = stream.next() => match event {
                    Some(ExecEvent::Stdout(bytes)) => {
                        let lines = st.splitters[0].push(&bytes);
                        self.take_lines(Stream::Stdout, lines, &mut proof, st, events);
                    }
                    Some(ExecEvent::Stderr(bytes)) => {
                        let lines = st.splitters[1].push(&bytes);
                        self.take_lines(Stream::Stderr, lines, &mut proof, st, events);
                    }
                    ended => {
                        let code = match ended {
                            Some(ExecEvent::Exited(code)) => code,
                            _ => None,
                        };
                        // What was written without a newline is a line now.
                        for (i, which) in [Stream::Stdout, Stream::Stderr].into_iter().enumerate() {
                            if let Some(last) = st.splitters[i].finish() {
                                self.take_lines(which, vec![last], &mut proof, st, events);
                            }
                        }
                        if proof.pending {
                            // It ended before showing a line with a time.
                            if code != Some(0) {
                                return RunEnd::ResumeFailed;
                            }
                            self.release(&mut proof, st, events);
                        }
                        if let Some(rp) = st.resume.as_mut() {
                            rp.end_filtering();
                        }
                        return RunEnd::Exited(code);
                    }
                },
                command = commands.recv() => match command {
                    Ok(command) => match st.handle(command, events) {
                        Wake::Closed => return RunEnd::Closed,
                        Wake::Restart => return RunEnd::Restart,
                        Wake::Replace => return RunEnd::Replace,
                        _ => {}
                    },
                    Err(_) => return RunEnd::Closed,
                },
                _ = proof_timer => self.release(&mut proof, st, events),
            }
        }
    }

    /// Lines that came out of one of the outputs.
    fn take_lines(
        &self,
        stream: Stream,
        lines: Vec<String>,
        proof: &mut Proof,
        st: &mut State,
        events: &Outbox,
    ) {
        if lines.is_empty() {
            return;
        }
        if proof.pending {
            // A real log line of a preset has a time; an error text does not.
            let works = st
                .preset
                .as_ref()
                .is_some_and(|p| lines.iter().any(|l| parse_timestamp(p, l).is_some()));
            proof.held.extend(lines.into_iter().map(|l| (stream, l)));
            if works {
                self.release(proof, st, events);
            }
            return;
        }
        let batch: Vec<(Stream, String)> = lines.into_iter().map(|l| (stream, l)).collect();
        self.accept(batch, st, events);
    }

    /// A resumed Run has shown it works (or time ran out without it failing):
    /// its Break and the lines held are let through.
    fn release(&self, proof: &mut Proof, st: &mut State, events: &Outbox) {
        if !proof.pending {
            return;
        }
        proof.pending = false;
        if let Some(kind) = proof.deferred_break.take() {
            events.push(SourceEvent::Break { kind });
        }
        let held = std::mem::take(&mut proof.held);
        self.accept(held, st, events);
    }

    /// Drop the lines already received (a resumed Run), note them for the next
    /// resume, and deliver the rest.
    fn accept(&self, batch: Vec<(Stream, String)>, st: &mut State, events: &Outbox) {
        let mut kept: Vec<(Stream, String)> = Vec::with_capacity(batch.len());
        for (stream, line) in batch {
            let verdict = match st.resume.as_mut() {
                Some(rp) => rp.filter(stream, &line),
                None => Verdict::Keep,
            };
            match verdict {
                Verdict::Drop => continue,
                Verdict::KeepClockWentBack => {
                    let before = std::mem::take(&mut kept);
                    st.deliver(events, before);
                    events.push(SourceEvent::Break { kind: BreakKind::ClockWentBack });
                }
                Verdict::Keep => {}
            }
            if let Some(rp) = st.resume.as_mut() {
                rp.record(stream, &line);
            }
            kept.push((stream, line));
        }
        st.deliver(events, kept);
    }

    /// End a Run on the Server: ask it to stop, and say so when it may not have.
    async fn finish<S: CommandSession>(&self, stream: S::Run, events: &Outbox, session: &Arc<S>, st: &State) {
        if !stream.terminate().await {
            events.push(SourceEvent::Problem(format!("{} may still be running on {}", st.command, session.place_name())));
        }
        events.flush().await;
    }
}

/// The wait of a resumed Run to show that it works.
struct Proof {
    pending: bool,
    deferred_break: Option<BreakKind>,
    held: Vec<(Stream, String)>,
    deadline: tokio::time::Instant,
}

/// A Logcat whose lines have no date (openspec `logcat-advanced`): Arrival
/// Time, and a restart from now instead of a resume by time.
#[cfg(test)]
mod dateless_logcat_tests {
    use super::*;
    use crate::adb::advanced::{LogcatAdvanced, LogcatLayout, LogcatTime};

    fn logcat(advanced: LogcatAdvanced) -> PresetFields {
        PresetFields::Logcat { buffers: "main,system,crash".into(), lines: 500, advanced }
    }

    fn state(preset: Option<PresetFields>) -> State {
        let command = preset.as_ref().and_then(PresetFields::first_command).unwrap_or_default();
        State {
            server_id: "pixel-7".into(),
            command,
            resume: preset.clone().map(ResumePoint::new),
            preset,
            packages: Vec::new(),
            listed: false,
            name: "pixel-7:logcat".into(),
            replacement: None,
            next: Plan::First,
            window: 1000,
            paused: false,
            restart_on_exit: true,
            queue: VecDeque::new(),
            dropped: 0,
            splitters: [LineSplitter::new(), LineSplitter::new()],
            resume_disabled: false,
            started: false,
        }
    }

    #[test]
    fn only_a_logcat_with_no_date_on_its_lines_is_dateless() {
        let with = |layout, time| logcat(LogcatAdvanced { layout, time, ..Default::default() });
        assert!(!dateless_logcat(None));
        assert!(!dateless_logcat(Some(&PresetFields::Journal { unit: String::new(), lines: 1 })));
        assert!(!dateless_logcat(Some(&logcat(LogcatAdvanced::default()))));
        assert!(!dateless_logcat(Some(&with(LogcatLayout::Time, LogcatTime::Us))));
        assert!(!dateless_logcat(Some(&with(LogcatLayout::Long, LogcatTime::Ns))));
        for layout in [LogcatLayout::Brief, LogcatLayout::Tag, LogcatLayout::Process, LogcatLayout::Thread, LogcatLayout::Raw] {
            assert!(dateless_logcat(Some(&with(layout, LogcatTime::Ms))), "{layout:?}");
        }
        assert!(dateless_logcat(Some(&with(LogcatLayout::Threadtime, LogcatTime::SinceBoot))));
    }

    #[test]
    fn a_dateless_logcat_restarts_from_its_newest_line_and_a_dated_one_as_written() {
        let brief = state(Some(logcat(LogcatAdvanced { layout: LogcatLayout::Brief, ..Default::default() })));
        let command = brief.from_now_command();
        assert!(command.contains("-v brief") && command.ends_with(" -T 1"), "{command}");
        assert_ne!(command, brief.command);
        let plain = state(Some(logcat(LogcatAdvanced::default())));
        assert_eq!(plain.from_now_command(), plain.command);
        assert!(plain.command.ends_with(" -T 500"), "{}", plain.command);
        // Not a Logcat at all: the command as it was written.
        let typed = state(None);
        assert_eq!(typed.from_now_command(), typed.command);
    }

    #[test]
    fn a_dateless_logcat_never_resumes_by_time() {
        let line = "2026-12-18 00:01:06.205 +0700  5019  5019 I tag: x";
        let mut dated = state(Some(logcat(LogcatAdvanced::default())));
        dated.resume.as_mut().unwrap().record(Stream::Stdout, line);
        assert!(dated.resumable().is_some());
        // Even a line that reads as a time does not give a dateless Logcat a resume point.
        let mut brief = state(Some(logcat(LogcatAdvanced { layout: LogcatLayout::Brief, ..Default::default() })));
        brief.resume.as_mut().unwrap().record(Stream::Stdout, line);
        assert!(brief.resumable().is_none());
    }
}
