//! `RemoteFileSource`: a file on a Server read over SFTP by byte offset.
//!
//! Opening shows the last ~1,000 lines at once, then older lines are read in
//! the background up to the Live Window. New lines come from polling every
//! 500 ms and reading from the remembered offset, so a lost connection
//! carries on exactly where it stopped. The size is polled with one SFTP
//! request; rotation is told by the inode (read with `stat` through exec
//! every few seconds, and when the size shrinks); a smaller size is a
//! truncation.

use super::backward::{BackwardLines, cut_before_start};
use super::line_time::newest_timestamp;
use super::source::{
    BreakKind, EarlierFile, EarlierStart, Inbox, LineSource, Outbox, ReadProgress, SourceCommand, SourceEvent,
    SourceHandle, SourceStatus, remote_channels,
};
use super::splitter::LineSplitter;
use super::supervisor::{Served, SshConnector, Supervised, supervise, wait_for_command};
use crate::remote::browse::{dirname, join};
use crate::remote::compress::{AsyncBridge, decoder};
use crate::remote::rotated::{RotatedFile, list_rotated};
use crate::remote::starting_time::resolve_start;
use crate::remote::{RemoteHub, RemoteSession, ServerStore, shell_quote};
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::File;
use russh_sftp::protocol::StatusCode;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

/// How often the file is checked for new bytes.
const REMOTE_POLL_INTERVAL: Duration = Duration::from_millis(500);
/// How often the inode is read through exec while the size only grows.
const INODE_CHECK_INTERVAL: Duration = Duration::from_secs(3);
/// How long the size request may take before the connection counts as lost.
const SFTP_STAT_TIMEOUT: Duration = Duration::from_secs(5);
/// How often a Gone file's path is looked at again.
const GONE_POLL_INTERVAL: Duration = Duration::from_secs(5);
/// Lines shown at once when a file opens.
const TAIL_LINES: usize = 1_000;
/// Lines of one batch of older lines.
pub const BACKFILL_BATCH: usize = 5_000;
const BLOCK: usize = 64 * 1024;
/// A batch of new bytes read at once.
const READ_CHUNK: usize = 1024 * 1024;
/// The real number of lines is given up on after this long.
const WC_TIMEOUT: Duration = Duration::from_secs(30);

pub struct RemoteFileSource {
    pub hub: Arc<RemoteHub>,
    /// The Servers as they are now (edits apply to the next connection).
    pub servers: Arc<Mutex<ServerStore>>,
    pub server_id: String,
    pub path: String,
    /// `<server>:<path>`.
    pub name: String,
    pub window: usize,
    /// Starting Time as the user typed it (a span such as `1h` or a time):
    /// older lines are not read. `None` reads the last lines as usual.
    pub start_time: Option<String>,
    /// For a file brought by a Live Glob: the inodes that glob has read. The
    /// file goes Gone when it is deleted, and when its path comes to hold a
    /// file the glob already read under another name.
    pub glob_inodes: Option<GlobInodes>,
    /// Where the lines the app keeps in its Remote Cache end: the file is
    /// read on from there if it is still the same file, else read as a new
    /// one below a Break (openspec change `remote-local-cache`, decision 5).
    pub resume: Option<ResumeFrom>,
}

/// The last Checkpoint of the lines the app keeps of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeFrom {
    generation: u32,
    inode: Option<u64>,
    server_end: u64,
    head_hash: u64,
    tail_hash: u64,
    /// Where the oldest line the app keeps of the current Generation starts
    /// on the Server, and how many lines it keeps of it: Load more reads on
    /// above it. `None`: it keeps lines of an older Generation, or the file
    /// is held up to its start, so nothing is read above.
    held: Option<(u64, usize)>,
}

impl ResumeFrom {
    /// From the last Checkpoint a Remote Cache keeps. `held_start` is where
    /// the oldest line it keeps of that Generation starts on the Server
    /// (`server_end` less the length of every line it keeps of it). `None`
    /// when the Checkpoint lacks a hash: the file cannot be told the same.
    pub fn from_checkpoint(checkpoint: &crate::remote::cache::Checkpoint, held_start: Option<u64>) -> Option<Self> {
        Some(Self {
            generation: checkpoint.generation,
            inode: checkpoint.inode,
            server_end: checkpoint.server_end,
            head_hash: checkpoint.head_hash?,
            tail_hash: checkpoint.tail_hash?,
            held: held_start.map(|at| (at.min(checkpoint.server_end), 0)),
        })
    }

    /// Offset in the Server's file after the last line kept.
    pub fn server_end(&self) -> u64 {
        self.server_end
    }

    pub fn inode(&self) -> Option<u64> {
        self.inode
    }

    /// FNV-1a of the file's first 4 KiB and of the 4 KiB before `server_end`.
    pub fn hashes(&self) -> (u64, u64) {
        (self.head_hash, self.tail_hash)
    }

    /// Where the oldest line kept of the current Generation starts.
    pub fn held_start(&self) -> Option<u64> {
        self.held.map(|(at, _)| at)
    }

    /// The app keeps `lines` lines of the current Generation, from
    /// `held_start` on.
    pub fn with_held_lines(mut self, lines: usize) -> Self {
        if let Some((_, n)) = &mut self.held {
            *n = lines;
        }
        self
    }
}

/// The inodes a Live Glob has read, each with the path it was read at.
type GlobInodes = Arc<Mutex<HashMap<u64, String>>>;

impl LineSource for RemoteFileSource {
    fn spawn(self) -> SourceHandle {
        let (event_tx, command_rx, handle) = remote_channels();
        let hub = self.hub.clone();
        hub.spawn(async move { self.run(event_tx, command_rx).await });
        handle
    }
}

/// What a read of the file told about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStat {
    ino: Option<u64>,
    size: u64,
}

/// What the app asked for, kept until the source can act on it (it may be
/// disconnected or sleeping).
struct Ctl {
    window: usize,
    paused: bool,
    /// The app dropped what it held: stop reading older lines for good.
    clear: bool,
    /// Older lines may be read: since a Starting Time from the start, and
    /// otherwise only once the app asked for them (Load more: `SetWindow`).
    older: bool,
    /// A Load more is under way: once the current file is held from its
    /// first line, it reads on into the Rotated Files (newest first) until
    /// the window is full.
    more: bool,
}

/// What a command means for the loop that handles it.
enum Flow {
    Close,
    Reconnect,
    Go,
}

impl Ctl {
    fn new(window: usize, older: bool) -> Self {
        Self { window, paused: false, clear: false, older, more: false }
    }

    fn apply(&mut self, command: SourceCommand) -> Flow {
        match command {
            SourceCommand::Close => return Flow::Close,
            SourceCommand::Reconnect => return Flow::Reconnect,
            SourceCommand::Pause => self.paused = true,
            SourceCommand::Resume => self.paused = false,
            SourceCommand::SetWindow(n) => {
                self.window = n;
                self.more = true;
                self.older = true;
            }
            // For a Remote Command only.
            SourceCommand::Restart | SourceCommand::SetRestartOnExit(_) | SourceCommand::Replace { .. } => {}
            SourceCommand::Clear => self.clear = true,
        }
        Flow::Go
    }
}

impl Flow {
    /// `Some` when the command ends a wait.
    fn ends(self) -> Option<Flow> {
        match self {
            Flow::Go => None,
            flow => Some(flow),
        }
    }
}

/// What survives a lost connection.
#[derive(Default)]
struct Memory {
    /// Where reading continues.
    offset: u64,
    ino: Option<u64>,
    opened: bool,
    splitter: LineSplitter,
    backward: Option<BackwardLines>,
    /// Lines held in the app for this file.
    loaded: usize,
    /// Whether `stat` through exec works on this server.
    exec_stat: Option<bool>,
    /// When the inode was last read through exec.
    inode_checked: Option<Instant>,
    /// Generation being read, counted like the app counts them.
    generation: u32,
    /// The user cleared the file: older lines are never read on their own.
    no_refill: bool,
    /// Inode of a file at the path that a Live Glob read already: the path
    /// stays Gone while it holds it.
    gone_ino: Option<u64>,
    /// Position in the Rotated Files (newest first) of the next one to load:
    /// the Generations above the file, however they came to be held.
    earlier_next: usize,
    /// The app was told the Rotated File at `earlier_next` can be loaded.
    earlier_offered: bool,
    /// A Rotated File held only from its end: the next load reads on above
    /// the lines of it held.
    earlier_part: Option<EarlierPart>,
    /// Reading up from the current file to the Rotated Files was looked at
    /// once, when the file opened.
    auto_checked: bool,
    /// Lines of the current file are held up to its first byte.
    current_exhausted: bool,
    /// Reading stopped at the Starting Time.
    stop_reached: bool,
    /// The Starting Time, resolved on the clock of the file.
    stop_before: Option<f64>,
    /// The app was told the lines since the Starting Time do not fit.
    overflow_told: bool,
    /// The offset of the last Checkpoint sent, and when.
    checkpointed: Option<(u64, Instant)>,
    /// Where to read on from, until the file is first opened.
    resume: Option<ResumeFrom>,
}

impl Memory {
    /// The file was deleted: a new Generation starts when one is there again.
    fn deleted(&mut self) {
        self.generation += 1;
        self.ino = None;
        self.offset = 0;
        self.splitter.clear();
        self.backward = None;
        self.loaded = 0;
    }
}

impl RemoteFileSource {
    /// The file at the path, open, if it is still the one `from` was taken
    /// of: as long at least, the same inode when both are known, and the
    /// same bytes at its start and before `from.server_end`.
    async fn check_resume(&self, sftp: &SftpSession, stat: FileStat, from: &ResumeFrom) -> Result<Option<File>, Kind> {
        if stat.size < from.server_end || matches!((from.inode, stat.ino), (Some(a), Some(b)) if a != b) {
            return Ok(None);
        }
        let mut file = sftp.open(self.path.clone()).await.map_err(|e| classify(&e))?;
        let len = CHECKPOINT_BYTES.min(from.server_end);
        let head = read_exactly(&mut file, 0, len).await?;
        let tail = read_exactly(&mut file, from.server_end - len, len).await?;
        let same = crate::remote::cache::fnv64(&head) == from.head_hash && crate::remote::cache::fnv64(&tail) == from.tail_hash;
        Ok(same.then_some(file))
    }
}

/// How often at most a Checkpoint is sent while the file grows.
const CHECKPOINT_EVERY: Duration = Duration::from_secs(2);

/// Bytes hashed at the start and before the end of what was read.
const CHECKPOINT_BYTES: u64 = 4096;

/// Tell the app where the file stands, when it moved on since the last
/// Checkpoint and none was sent for `CHECKPOINT_EVERY`: two reads of 4 KiB.
async fn checkpoint(
    file: &mut File,
    mem: &mut Memory,
    events: &Outbox,
) -> Result<(), Kind> {
    let server_end = mem.offset - mem.splitter.pending_len() as u64;
    let due = match mem.checkpointed {
        Some((at, when)) => at != server_end && when.elapsed() >= CHECKPOINT_EVERY,
        None => server_end > 0,
    };
    if !due {
        return Ok(());
    }
    let len = CHECKPOINT_BYTES.min(server_end);
    let head = read_exactly(file, 0, len).await?;
    let tail = read_exactly(file, server_end - len, len).await?;
    mem.checkpointed = Some((server_end, Instant::now()));
    events.send(SourceEvent::Checkpoint {
        generation: mem.generation,
        inode: mem.ino,
        server_end,
        head_hash: crate::remote::cache::fnv64(&head),
        tail_hash: crate::remote::cache::fnv64(&tail),
    }).await;
    Ok(())
}

/// `len` bytes of `file` from `offset` (fewer only at its end).
async fn read_exactly(file: &mut File, offset: u64, len: u64) -> Result<Vec<u8>, Kind> {
    file.seek(std::io::SeekFrom::Start(offset)).await.map_err(|_| Kind::Lost)?;
    let mut out = vec![0u8; len as usize];
    let mut got = 0;
    while got < out.len() {
        let n = file.read(&mut out[got..]).await.map_err(|_| Kind::Lost)?;
        if n == 0 {
            break;
        }
        got += n;
    }
    out.truncate(got);
    Ok(out)
}

fn classify(e: &SftpError) -> Kind {
    match e {
        SftpError::Status(s) => match s.status_code {
            StatusCode::NoSuchFile => Kind::Missing,
            StatusCode::PermissionDenied => Kind::Denied,
            StatusCode::NoConnection | StatusCode::ConnectionLost => Kind::Lost,
            _ => Kind::Other(e.to_string()),
        },
        _ => Kind::Lost,
    }
}

enum Kind {
    Missing,
    Denied,
    Lost,
    Other(String),
}

impl RemoteFileSource {
    async fn run(self, events: Outbox, commands: Inbox) {
        let mut live = FileLive {
            src: &self,
            mem: Memory { resume: self.resume.clone(), ..Memory::default() },
            ctl: Ctl::new(self.window, self.start_time.is_some()),
            events: &events,
            commands: &commands,
        };
        supervise(&SshConnector { hub: &self.hub, servers: &self.servers }, &events, &mut live).await;
    }

    /// What an error that ends serving means. Callers look at `Missing`
    /// first where it means something else.
    fn ended(&self, kind: Kind) -> Served {
        match kind {
            Kind::Lost => Served::Lost,
            Kind::Denied => Served::Stopped(SourceStatus::Error(format!("Permission denied: {}", self.name))),
            Kind::Missing => Served::Stopped(SourceStatus::Error(format!("{}: no such file", self.name))),
            Kind::Other(e) => Served::Stopped(SourceStatus::Error(format!("{}: {e}", self.name))),
        }
    }

    /// Tell the Live Glob this file's inode has been read.
    fn remember_inode(&self, ino: Option<u64>) {
        if let (Some(known), Some(ino)) = (&self.glob_inodes, ino) {
            known.lock().unwrap().entry(ino).or_insert_with(|| self.path.clone());
        }
    }

    /// Size and inode of the file. `Err(Missing)` when it is not there.
    async fn stat(
        &self,
        session: &RemoteSession,
        sftp: &SftpSession,
        mem: &mut Memory,
    ) -> Result<FileStat, Kind> {
        // Between inode checks the size comes from one SFTP request, no
        // process. A smaller size or a missing file asks the question again.
        let recently_checked = mem.inode_checked.is_some_and(|at| at.elapsed() < INODE_CHECK_INTERVAL);
        if mem.exec_stat == Some(true) && mem.opened && mem.ino.is_some() && recently_checked {
            if session.is_closed() {
                return Err(Kind::Lost);
            }
            let asked = tokio::time::timeout(SFTP_STAT_TIMEOUT, sftp.metadata(self.path.clone())).await;
            match asked.unwrap_or(Err(SftpError::Timeout)) {
                Ok(meta) => {
                    let size = meta.size.unwrap_or(0);
                    if size >= mem.offset {
                        return Ok(FileStat { ino: mem.ino, size });
                    }
                }
                Err(e) => return Err(classify(&e)),
            }
        }
        if mem.exec_stat != Some(false) {
            // `-L`: a path that is a symlink (`current.log -> app.2026-12-13.1.log`)
            // is the file it points at, as SFTP's stat and open see it. Without
            // it the size is the link's, a few bytes: a truncation every check.
            let command = format!(
                "stat -L -c '%i %s' {q} 2>/dev/null || stat -L -f '%i %z' {q} 2>/dev/null",
                q = shell_quote(&self.path)
            );
            if let Ok(out) = session.exec(&command).await {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut parts = text.split_whitespace();
                if let (Some(ino), Some(size)) = (
                    parts.next().and_then(|p| p.parse::<u64>().ok()),
                    parts.next().and_then(|p| p.parse::<u64>().ok()),
                ) {
                    mem.exec_stat = Some(true);
                    mem.inode_checked = Some(Instant::now());
                    return Ok(FileStat { ino: Some(ino), size });
                }
                if out.exit_status == Some(0) {
                    mem.exec_stat = Some(false);
                }
            }
        }
        // Without exec: the size only.
        match sftp.metadata(self.path.clone()).await {
            Ok(meta) => Ok(FileStat { ino: None, size: meta.size.unwrap_or(0) }),
            Err(e) => Err(classify(&e)),
        }
    }

    /// How many lines the file has since `time`: the byte where it starts is
    /// searched by timestamp, then the lines after it are counted on the
    /// Server. `None` when either fails or takes too long.
    async fn count_since(
        &self,
        sftp: &SftpSession,
        session: &Arc<RemoteSession>,
        size: u64,
        time: f64,
    ) -> Option<usize> {
        let file = sftp.open(self.path.clone()).await.ok()?;
        let handle = tokio::runtime::Handle::current();
        let offset = tokio::task::spawn_blocking(move || {
            let mut src = crate::remote::time_seek::SftpReadAt { handle, file };
            crate::remote::time_seek::find_start_offset(&mut src, size, time)
        })
        .await
        .ok()?
        .ok()?;
        let command = format!("tail -c +{} -- {} | wc -l", offset + 1, shell_quote(&self.path));
        let out = tokio::time::timeout(WC_TIMEOUT, session.exec(&command)).await.ok()?.ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }

    /// Tell the app which Rotated File would be loaded next, if any.
    async fn announce_earlier(
        &self,
        sftp: &SftpSession,
        mem: &mut Memory,
        events: &Outbox,
    ) -> Result<(), Kind> {
        let list = list_rotated(sftp, &self.path).await.map_err(|_| Kind::Lost)?;
        let next = list.get(mem.earlier_next).map(|f| EarlierFile {
            name: f.name.clone(),
            size: f.size,
            compressed: f.compression.is_compressed(),
        });
        mem.earlier_offered = next.is_some();
        events.send(SourceEvent::EarlierAvailable(next)).await;
        Ok(())
    }

    /// Load the next Rotated File above the lines held, at most `room`
    /// lines; one held only from its end is read on above them first.
    /// `auto`: it was not asked for, so only a plain file is read.
    async fn load_earlier(
        &self,
        sftp: &SftpSession,
        session: &Arc<RemoteSession>,
        mem: &mut Memory,
        events: &Outbox,
        room: usize,
        auto: bool,
    ) -> Result<(), Kind> {
        let part = mem.earlier_part.clone();
        let target = match &part {
            Some(part) => part.target.clone(),
            None => {
                let list = match list_rotated(sftp, &self.path).await {
                    Ok(list) => list,
                    Err(_) => return Err(Kind::Lost),
                };
                let Some(target) = list.get(mem.earlier_next).cloned() else {
                    mem.earlier_offered = false;
                    events.send(SourceEvent::EarlierAvailable(None)).await;
                    return Ok(());
                };
                if !target.compression.is_supported() {
                    mem.earlier_offered = false;
                    events.send(SourceEvent::Problem(format!("{}: compression not supported", target.name))).await;
                    events.send(SourceEvent::EarlierAvailable(None)).await;
                    return Ok(());
                }
                if auto && target.compression.is_compressed() {
                    mem.earlier_offered = true;
                    events.send(SourceEvent::EarlierAvailable(Some(EarlierFile {
                        name: target.name.clone(),
                        size: target.size,
                        compressed: true,
                    }))).await;
                    return Ok(());
                }
                target
            }
        };
        let path = join(&dirname(&self.path), &target.name);
        let room = room.max(1);
        let held = part.as_ref().map_or(0, |p| p.held);
        let read = if target.compression.is_compressed() {
            self.read_compressed_earlier(session, &path, &target, room, held, mem.stop_before, events).await?
        } else {
            let backward = part.as_ref().and_then(|p| p.backward.clone());
            self.read_plain_earlier(sftp, session, &path, &target, room, backward, mem.stop_before, events).await?
        };
        mem.stop_reached |= read.stopped_at_time;
        mem.earlier_offered = false;
        if read.lines == 0 && part.is_none() {
            events.send(SourceEvent::EarlierAvailable(None)).await;
            return Ok(());
        }
        if part.is_none() {
            // A Generation above those held.
            mem.earlier_next += 1;
            mem.generation += 1;
        }
        mem.loaded += read.lines;
        if read.reached_start && !read.stopped_at_time {
            // Held up to the first line of this file: the next one is offered.
            mem.earlier_part = None;
            self.announce_earlier(sftp, mem, events).await?;
        } else {
            // Its older lines are read by the next Load more.
            mem.earlier_part = (!read.stopped_at_time).then(|| EarlierPart {
                target,
                backward: read.backward,
                held: held + read.lines,
            });
            events.send(SourceEvent::EarlierAvailable(None)).await;
        }
        Ok(())
    }

    /// A plain Rotated File is read from its end like the current file, or
    /// on from where `backward` stopped (a file held only from its end).
    #[allow(clippy::too_many_arguments)]
    async fn read_plain_earlier(
        &self,
        sftp: &SftpSession,
        session: &Arc<RemoteSession>,
        path: &str,
        target: &RotatedFile,
        room: usize,
        backward: Option<BackwardLines>,
        stop_before: Option<f64>,
        events: &Outbox,
    ) -> Result<EarlierRead, Kind> {
        let mut file = sftp.open(path.to_string()).await.map_err(|e| classify(&e))?;
        let first = backward.is_none();
        // Its real number of lines first, so the numbers are right at once.
        let total = if first {
            let command = format!("wc -l < {}", shell_quote(path));
            let counted = tokio::time::timeout(WC_TIMEOUT, session.exec(&command)).await;
            counted
                .ok()
                .and_then(|r| r.ok())
                .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<usize>().ok())
        } else {
            None
        };
        let mut backward =
            backward.unwrap_or_else(|| BackwardLines::new(target.size, BLOCK).with_stop_before(stop_before));
        let mut left = room;
        let mut sent = 0usize;
        // Only the first batch of a file begins its Generation.
        let mut start = first.then(|| EarlierStart { name: target.name.clone(), modified: modified_text(target.modified) });
        loop {
            let want = left.min(BACKFILL_BATCH);
            let (lines, bytes) = read_backward(&mut file, &mut backward, want).await?;
            let done = backward.is_done();
            if lines.is_empty() && sent == 0 {
                let stopped_at_time = backward.reached_start_time();
                return Ok(EarlierRead { lines: 0, reached_start: done, stopped_at_time, backward: Some(backward) });
            }
            if lines.is_empty() {
                break;
            }
            left -= lines.len();
            sent += lines.len();
            let last_line_no = start.as_ref().and(total);
            events.send(SourceEvent::Earlier {
                start: start.take(),
                lines,
                bytes,
                last_line_no,
                reached_start: done,
            }).await;
            if left == 0 || done {
                break;
            }
            tokio::task::yield_now().await;
        }
        Ok(EarlierRead {
            lines: sent,
            reached_start: backward.is_done(),
            stopped_at_time: backward.reached_start_time(),
            backward: Some(backward),
        })
    }

    /// A compressed Rotated File is decoded from its start on a blocking
    /// thread; only the last `room` lines above the `skip` last ones (those
    /// held already) are kept.
    #[allow(clippy::too_many_arguments)]
    async fn read_compressed_earlier(
        &self,
        session: &Arc<RemoteSession>,
        path: &str,
        target: &RotatedFile,
        room: usize,
        skip: usize,
        stop_before: Option<f64>,
        events: &Outbox,
    ) -> Result<EarlierRead, Kind> {
        // Decoded from its start: a session that pipelines its reads.
        let sequential = session.open_sftp().await.map_err(|_| Kind::Lost)?;
        let file = sequential.open(path.to_string()).await.map_err(|e| classify(&e))?;
        let handle = tokio::runtime::Handle::current();
        let (kind, size, what, progress_events) =
            (target.compression, target.size, target.name.clone(), events.sender());
        let keep = room.saturating_add(skip);
        let done = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counter = done.clone();
        let job = tokio::task::spawn_blocking(move || -> std::io::Result<(VecDeque<(String, u32)>, usize)> {
            use std::io::BufRead;
            let bridge = CountRead { inner: AsyncBridge::buffered(handle, file), count: counter.clone() };
            let mut reader = std::io::BufReader::with_capacity(256 * 1024, decoder(kind, bridge)?);
            let mut ring: VecDeque<(String, u32)> = VecDeque::new();
            let mut total = 0usize;
            let mut buf = Vec::new();
            let mut last_report = Instant::now() - Duration::from_secs(1);
            loop {
                buf.clear();
                let n = reader.read_until(b'\n', &mut buf)?;
                if n == 0 {
                    break;
                }
                let text = buf.strip_suffix(b"\n").unwrap_or(&buf);
                ring.push_back((super::splitter::decode_line(text), n as u32));
                if ring.len() > keep {
                    ring.pop_front();
                }
                total += 1;
                if last_report.elapsed() > Duration::from_millis(250) {
                    last_report = Instant::now();
                    if progress_events.is_closed() {
                        return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "closed"));
                    }
                    let _ = progress_events.try_send(SourceEvent::Progress(Some(ReadProgress {
                        what: what.clone(),
                        done: counter.load(std::sync::atomic::Ordering::Relaxed),
                        total: Some(size),
                    })));
                }
            }
            Ok((ring, total))
        });
        events.send(SourceEvent::Progress(Some(ReadProgress {
            what: target.name.clone(),
            done: 0,
            total: Some(target.size),
        }))).await;
        let outcome = job.await;
        events.send(SourceEvent::Progress(None)).await;
        let (mut ring, total) = match outcome {
            Ok(Ok(read)) => read,
            Ok(Err(e)) => return Err(Kind::Other(e.to_string())),
            Err(e) => return Err(Kind::Other(e.to_string())),
        };
        let dropped = total - ring.len();
        // The last lines are held already.
        ring.truncate(ring.len().saturating_sub(skip));
        let (lines, bytes): (Vec<String>, Vec<u32>) = ring.into_iter().unzip();
        let (lines, bytes, stopped) = match stop_before {
            Some(time) => cut_before_start(lines, bytes, time),
            None => (lines, bytes, false),
        };
        let kept = lines.len();
        if kept > 0 {
            let first = skip == 0;
            events.send(SourceEvent::Earlier {
                start: first.then(|| EarlierStart { name: target.name.clone(), modified: modified_text(target.modified) }),
                lines,
                bytes,
                last_line_no: first.then_some(total),
                reached_start: dropped == 0,
            }).await;
        }
        Ok(EarlierRead { lines: kept, reached_start: dropped == 0, stopped_at_time: stopped, backward: None })
    }

    /// Open the file and start reading at its end: only lines written from
    /// now on come, and older lines are read only when the app asks (Load
    /// more). With a Starting Time, the lines since that time first, then
    /// older ones in the background back to it. Start counting its lines.
    async fn open_tail(
        &self,
        sftp: &SftpSession,
        session: &Arc<RemoteSession>,
        stat: FileStat,
        mem: &mut Memory,
        events: &Outbox,
        window: usize,
    ) -> Result<File, Kind> {
        let mut file = sftp.open(self.path.clone()).await.map_err(|e| classify(&e))?;
        let mut backward = BackwardLines::new(stat.size, BLOCK);
        // Without a Starting Time one line is read back, and dropped, only to
        // find where the last whole line ends: a line half written is read
        // whole when the rest of it comes.
        let from_end = self.start_time.is_none();
        let want = if from_end { 1 } else { TAIL_LINES.min(window) };
        let (mut first, mut bytes) = read_backward(&mut file, &mut backward, want).await?;
        if from_end {
            first.clear();
            bytes.clear();
        }
        if let Some(text) = &self.start_time {
            let newest = newest_timestamp(first.iter().map(String::as_str));
            match resolve_start(text, newest) {
                Ok(Some(time)) => {
                    mem.stop_before = Some(time);
                    (first, bytes) = backward.cut_batch_at(time, first, bytes);
                    mem.stop_reached |= backward.reached_start_time();
                    if first.is_empty() {
                        events.send(SourceEvent::Problem(format!("no lines since {}", text.trim()))).await;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    events.send(SourceEvent::Problem(format!("Starting Time: {e}"))).await;
                }
            }
        }
        mem.offset = backward.follow_offset();
        mem.loaded = first.len();
        mem.splitter.clear();
        events.send(SourceEvent::Tail {
            lines: first,
            generation: 0,
            bytes,
            end_offset: mem.offset,
        }).await;
        if from_end {
            // Older lines read later start just above the first line that
            // comes live, the one read back included.
            backward = BackwardLines::new(mem.offset, BLOCK);
            if mem.offset > 0 {
                events.send(SourceEvent::Break { kind: BreakKind::LeftWindow }).await;
            }
        }
        // A cleared file never reads older lines on its own.
        mem.backward = if mem.no_refill { None } else { Some(backward) };
        // The real number of lines, in the background.
        let (session, path, follow, events) = (session.clone(), self.path.clone(), mem.offset, events.sender());
        tokio::spawn(async move {
            let command = format!("head -c {follow} -- {} | wc -l", shell_quote(&path));
            let counted = tokio::time::timeout(WC_TIMEOUT, session.exec(&command)).await;
            let total = counted
                .ok()
                .and_then(|r| r.ok())
                .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<usize>().ok());
            let _ = events.send(SourceEvent::TotalLines(total)).await;
        });
        Ok(file)
    }

    /// Read from `mem.offset` up to `limit` and send the finished lines: a
    /// batch per chunk read, each sent (waiting for the app to take it when
    /// it is behind) before the next chunk is read, so a file that grew by
    /// gigabytes is never held whole.
    async fn read_new(
        &self,
        file: &mut File,
        limit: u64,
        mem: &mut Memory,
        events: &Outbox,
    ) -> Result<(), Kind> {
        file.seek(std::io::SeekFrom::Start(mem.offset)).await.map_err(|_| Kind::Lost)?;
        let mut buf = vec![0u8; READ_CHUNK];
        while mem.offset < limit {
            let want = READ_CHUNK.min((limit - mem.offset).min(READ_CHUNK as u64) as usize);
            let n = file.read(&mut buf[..want]).await.map_err(|_| Kind::Lost)?;
            if n == 0 {
                break;
            }
            mem.offset += n as u64;
            let (lines, bytes) = mem.splitter.push_with_lens(&buf[..n]);
            mem.loaded += lines.len();
            if !lines.is_empty() {
                events.send(SourceEvent::Append { lines, bytes, streams: None, arrival_ms: None }).await;
            }
            if events.is_closed() {
                break;
            }
        }
        Ok(())
    }
}

/// A Remote File kept connected by the supervisor.
struct FileLive<'a> {
    src: &'a RemoteFileSource,
    mem: Memory,
    ctl: Ctl,
    events: &'a Outbox,
    commands: &'a Inbox,
}

impl Supervised<RemoteSession> for FileLive<'_> {
    fn server_id(&self) -> &str {
        &self.src.server_id
    }

    fn shown(&self) -> bool {
        self.mem.opened
    }

    async fn serve(&mut self, session: &Arc<RemoteSession>, was_down: bool) -> Served {
        // Tail and backfill read blocks here and there: a session
        // that sends only the blocks asked for.
        let sftp = match session.open_sftp_random().await {
            Ok(sftp) => sftp,
            Err(_) if session.is_closed() => return Served::Lost,
            Err(_) => {
                return Served::Stopped(SourceStatus::Error(format!(
                    "SFTP not available on {}",
                    session.server.name
                )));
            }
        };
        let announced_reconnect = !was_down || !self.mem.opened;
        let backfill_ready = self.mem.backward.is_some();
        let mut serving = Serving {
            src: self.src,
            session,
            sftp,
            mem: &mut self.mem,
            ctl: &mut self.ctl,
            events: self.events,
            commands: self.commands,
            file: None,
            announced_reconnect,
            announced_live: false,
            backfill_ready,
            reannounce: false,
        };
        serving.run().await
    }

    async fn wait_for_reconnect(&mut self) -> bool {
        let flow = wait_for_command(None, self.commands, |command| self.ctl.apply(command).ends()).await;
        matches!(flow, Some(Flow::Reconnect))
    }

    async fn sleep(&mut self, duration: Duration) -> bool {
        sleep_with_commands(duration, self.commands, &mut self.ctl).await
    }
}

/// Sleep, handling commands as they come. `false` when closed; a Reconnect
/// ends the sleep early.
async fn sleep_with_commands(duration: Duration, commands: &Inbox, ctl: &mut Ctl) -> bool {
    let deadline = tokio::time::Instant::now() + duration;
    let flow = wait_for_command(Some(deadline), commands, |command| ctl.apply(command).ends()).await;
    !matches!(flow, Some(Flow::Close))
}

/// A step of serving: `Err` ends the session.
type Step<T = ()> = Result<T, Served>;

/// One connected session of a Remote File: each turn is one poll of it.
struct Serving<'a> {
    src: &'a RemoteFileSource,
    session: &'a Arc<RemoteSession>,
    sftp: SftpSession,
    mem: &'a mut Memory,
    ctl: &'a mut Ctl,
    events: &'a Outbox,
    commands: &'a Inbox,
    file: Option<File>,
    announced_reconnect: bool,
    announced_live: bool,
    backfill_ready: bool,
    /// A rotation moved the Rotated Files: the button names another file.
    reannounce: bool,
}

impl Serving<'_> {
    async fn run(&mut self) -> Served {
        loop {
            if let Err(served) = self.turn().await {
                return served;
            }
        }
    }

    /// One poll of the file.
    async fn turn(&mut self) -> Step {
        // What was pushed last turn reaches the app before more is read.
        self.events.flush().await;
        self.intake()?;
        if self.ctl.paused {
            return self.sleep(REMOTE_POLL_INTERVAL).await;
        }
        let Some(stat) = self.stat().await? else {
            return self.missing().await;
        };
        if self.glob_gone(stat).await? {
            return Ok(());
        }
        self.resume(stat).await?;
        let opened = if self.mem.opened { self.follow(stat).await? } else { self.first_open(stat).await? };
        if !opened {
            // Gone between the stat and the open: look again at once.
            return Ok(());
        }
        self.announce();
        self.new_bytes(stat).await?;
        if self.backfill().await? {
            // Keep going without waiting for the next poll.
            tokio::task::yield_now().await;
            return Ok(());
        }
        self.overflow(stat).await;
        self.earlier().await?;
        self.sleep(REMOTE_POLL_INTERVAL).await
    }

    async fn sleep(&mut self, duration: Duration) -> Step {
        if sleep_with_commands(duration, self.commands, self.ctl).await { Ok(()) } else { Err(Served::Closed) }
    }

    /// Commands first.
    fn intake(&mut self) -> Step {
        loop {
            match self.commands.try_recv() {
                Ok(command) => {
                    if let Flow::Close = self.ctl.apply(command) {
                        return Err(Served::Closed);
                    }
                }
                Err(async_channel::TryRecvError::Empty) => break,
                Err(async_channel::TryRecvError::Closed) => return Err(Served::Closed),
            }
        }
        if self.events.is_closed() {
            return Err(Served::Closed);
        }
        if self.ctl.clear {
            // What the app held is gone: no older line is read again.
            self.ctl.clear = false;
            self.mem.backward = None;
            self.mem.no_refill = true;
            self.mem.loaded = 0;
            self.backfill_ready = false;
        }
        Ok(())
    }

    /// The file now; `None` when it is not there.
    async fn stat(&mut self) -> Step<Option<FileStat>> {
        match self.src.stat(self.session, &self.sftp, self.mem).await {
            Ok(stat) => Ok(Some(stat)),
            Err(Kind::Missing) => Ok(None),
            Err(kind) => Err(self.src.ended(kind)),
        }
    }

    /// Not there: gone, or not created yet.
    async fn missing(&mut self) -> Step {
        if self.file.take().is_some() || (self.mem.opened && self.mem.ino.is_some()) {
            self.events.send(SourceEvent::Break { kind: BreakKind::Deleted }).await;
            self.mem.deleted();
        }
        self.announced_live = false;
        let (status, wait) = if self.src.glob_inodes.is_some() {
            (SourceStatus::Gone, GONE_POLL_INTERVAL)
        } else {
            (SourceStatus::WaitingForFile, REMOTE_POLL_INTERVAL)
        };
        self.events.send(SourceEvent::Status(status)).await;
        self.sleep(wait).await
    }

    /// A file of a Live Glob whose path holds a file the glob read under
    /// another name is Gone: it is not read again. `true` when it is (and
    /// the wait before the next look is over).
    async fn glob_gone(&mut self, stat: FileStat) -> Step<bool> {
        let src = self.src;
        if let (Some(known), Some(ino)) = (&src.glob_inodes, stat.ino) {
            let others = known.lock().unwrap().get(&ino).is_some_and(|path| *path != src.path);
            if others || self.mem.gone_ino == Some(ino) {
                if self.mem.opened && self.mem.gone_ino != Some(ino) {
                    // The rest of the old file, then the cut.
                    if let Some(old) = self.file.as_mut() {
                        if let Err(Kind::Lost) = src.read_new(old, u64::MAX, self.mem, self.events).await {
                            return Err(Served::Lost);
                        }
                    }
                    self.file = None;
                    self.events.send(SourceEvent::Break { kind: BreakKind::Deleted }).await;
                    self.mem.deleted();
                }
                self.mem.gone_ino = Some(ino);
                self.announced_live = false;
                self.events.send(SourceEvent::Status(SourceStatus::Gone)).await;
                self.sleep(GONE_POLL_INTERVAL).await?;
                return Ok(true);
            }
        }
        self.mem.gone_ino = None;
        Ok(false)
    }

    /// Kept by the app: read on from there when it is the same file.
    async fn resume(&mut self, stat: FileStat) -> Step {
        if self.mem.opened {
            return Ok(());
        }
        let Some(from) = self.mem.resume.take() else { return Ok(()) };
        match self.src.check_resume(&self.sftp, stat, &from).await {
            Ok(Some(handle)) => {
                self.mem.offset = from.server_end;
                self.mem.generation = from.generation;
                self.mem.ino = stat.ino;
                self.mem.opened = true;
                match from.held {
                    // Without a Starting Time, Load more reads on above the
                    // oldest line kept. With one, the lines kept reach it or
                    // fill the window: none is read past it.
                    Some((start, lines)) if self.src.start_time.is_none() => {
                        self.mem.loaded = lines;
                        self.mem.current_exhausted = start == 0;
                        self.mem.backward = (start > 0 && !self.mem.no_refill).then(|| BackwardLines::new(start, BLOCK));
                        self.backfill_ready = self.mem.backward.is_some();
                    }
                    // What the app keeps is what it had: no backfill.
                    _ => self.mem.loaded = usize::MAX / 2,
                }
                self.mem.checkpointed = Some((from.server_end, Instant::now()));
                self.src.remember_inode(stat.ino);
                self.events.send(SourceEvent::Inode(stat.ino)).await;
                self.file = Some(handle);
            }
            Ok(None) => {
                // Another file now: the kept lines are a Generation above
                // the new one.
                let rotated = matches!((from.inode, stat.ino), (Some(a), Some(b)) if a != b);
                let kind = if rotated { BreakKind::Rotated } else { BreakKind::Truncated };
                // The new file is read from its first byte, as a rotation
                // seen while following is: what was written to it while
                // the app was away is not taken for older lines.
                self.mem.generation = from.generation;
                self.new_generation(kind);
                self.mem.opened = true;
            }
            Err(Kind::Lost) => return Err(Served::Lost),
            Err(_) => {}
        }
        Ok(())
    }

    /// First sight of the file in this run: show its end at once. `false`
    /// when it went missing.
    async fn first_open(&mut self, stat: FileStat) -> Step<bool> {
        match self.src.open_tail(&self.sftp, self.session, stat, self.mem, self.events, self.ctl.window).await {
            Ok(handle) => self.file = Some(handle),
            Err(Kind::Missing) => return Ok(false),
            Err(kind) => return Err(self.src.ended(kind)),
        }
        self.opened(stat);
        self.mem.opened = true;
        self.backfill_ready = true;
        Ok(true)
    }

    /// Same file, or a new one? A rotated or truncated file is a new
    /// Generation, opened again. `false` when it went missing.
    async fn follow(&mut self, stat: FileStat) -> Step<bool> {
        let rotated = matches!((self.mem.ino, stat.ino), (Some(a), Some(b)) if a != b);
        let truncated = !rotated && stat.size < self.mem.offset;
        if !(rotated || truncated || self.file.is_none()) {
            return Ok(true);
        }
        if rotated {
            // The rest of the old file, from the handle still open.
            if let Some(old) = self.file.as_mut() {
                if let Err(Kind::Lost) = self.src.read_new(old, u64::MAX, self.mem, self.events).await {
                    return Err(Served::Lost);
                }
            }
            self.new_generation(BreakKind::Rotated);
        } else if truncated {
            self.new_generation(BreakKind::Truncated);
        } else if self.mem.ino.is_none() && self.mem.offset == 0 && self.mem.loaded == 0 {
            // The file appeared after waiting: a new Generation.
            self.mem.splitter.clear();
        }
        match self.sftp.open(self.src.path.clone()).await {
            Ok(handle) => self.file = Some(handle),
            Err(e) => match classify(&e) {
                Kind::Missing => return Ok(false),
                kind => return Err(self.src.ended(kind)),
            },
        }
        self.opened(stat);
        Ok(true)
    }

    /// The file at `stat` is open: tell the app and the Live Glob its inode.
    fn opened(&mut self, stat: FileStat) {
        self.mem.ino = stat.ino;
        self.src.remember_inode(stat.ino);
        self.events.push(SourceEvent::Inode(stat.ino));
    }

    /// The file was rotated or truncated: a Break, and reading starts over.
    fn new_generation(&mut self, kind: BreakKind) {
        self.mem.splitter.clear();
        self.events.push(SourceEvent::Break { kind });
        self.mem.generation += 1;
        self.mem.earlier_next += 1;
        // The Rotated Files moved on: one held in part has another name now.
        self.mem.earlier_part = None;
        self.reannounce = true;
        self.mem.offset = 0;
        self.mem.backward = None;
        self.mem.loaded = 0;
    }

    fn announce(&mut self) {
        if !self.announced_reconnect {
            self.announced_reconnect = true;
            self.events.push(SourceEvent::Break { kind: BreakKind::Reconnected });
        }
        if !self.announced_live {
            self.announced_live = true;
            self.events.push(SourceEvent::Status(SourceStatus::Live));
        }
    }

    /// New bytes, and a Checkpoint when due.
    async fn new_bytes(&mut self, stat: FileStat) -> Step {
        let Some(handle) = self.file.as_mut() else { return Ok(()) };
        if stat.size > self.mem.offset {
            match self.src.read_new(handle, stat.size, self.mem, self.events).await {
                Ok(()) => {}
                Err(Kind::Lost) => return Err(Served::Lost),
                Err(Kind::Denied) => return Err(self.src.ended(Kind::Denied)),
                Err(_) => {}
            }
        }
        if let Err(Kind::Lost) = checkpoint(handle, self.mem, self.events).await {
            return Err(Served::Lost);
        }
        Ok(())
    }

    /// Older lines, a batch per turn, until the Live Window is full. `true`
    /// when a batch was sent.
    async fn backfill(&mut self) -> Step<bool> {
        if !self.backfill_ready || !self.ctl.older {
            return Ok(false);
        }
        let mem = &mut *self.mem;
        let (Some(handle), Some(backward)) = (self.file.as_mut(), mem.backward.as_mut()) else {
            return Ok(false);
        };
        if mem.loaded < self.ctl.window && !backward.is_done() {
            let want = (self.ctl.window - mem.loaded).min(BACKFILL_BATCH);
            match read_backward(handle, backward, want).await {
                Ok((lines, bytes)) if !lines.is_empty() => {
                    mem.loaded += lines.len();
                    mem.stop_reached |= backward.reached_start_time();
                    mem.current_exhausted |= backward.is_done() && !backward.reached_start_time();
                    self.events.send(SourceEvent::Backfill { lines, generation: 0, bytes }).await;
                    return Ok(true);
                }
                Ok(_) => {
                    mem.stop_reached |= backward.reached_start_time();
                    mem.current_exhausted |= backward.is_done() && !backward.reached_start_time();
                    mem.backward = None;
                }
                Err(Kind::Lost) => return Err(Served::Lost),
                Err(_) => mem.backward = None,
            }
        } else if backward.is_done() {
            // A full Live Window keeps its place in the file: a bigger
            // window (Load more) reads on from there.
            mem.stop_reached |= backward.reached_start_time();
            mem.current_exhausted |= backward.is_done() && !backward.reached_start_time();
            mem.backward = None;
        }
        Ok(false)
    }

    /// The Live Window filled before the Starting Time was reached: tell how
    /// many lines there are since.
    async fn overflow(&mut self, stat: FileStat) {
        let (Some(time), true) = (self.mem.stop_before, self.mem.opened) else { return };
        if self.mem.overflow_told || self.mem.loaded < self.ctl.window || self.mem.stop_reached {
            return;
        }
        self.mem.overflow_told = true;
        let lines = self.src.count_since(&self.sftp, self.session, stat.size, time).await;
        let since = self.src.start_time.clone().unwrap_or_default();
        self.events.send(SourceEvent::StartTimeOverflow { lines, since: since.trim().to_string() }).await;
    }

    /// The file is held up to its first byte: offer the Rotated Files, and
    /// read into the newest one when it is plain and there is room. Load
    /// more reads on into them, newest first, until the window is full.
    async fn earlier(&mut self) -> Step {
        let mem = &mut *self.mem;
        let can_read = mem.opened && mem.current_exhausted && !mem.no_refill && !mem.stop_reached;
        if can_read && !mem.auto_checked {
            mem.auto_checked = true;
            let room = self.ctl.window.saturating_sub(mem.loaded);
            let result = if room > 0 {
                self.src.load_earlier(&self.sftp, self.session, mem, self.events, room, true).await
            } else {
                self.src.announce_earlier(&self.sftp, mem, self.events).await
            };
            match result {
                Ok(()) => {}
                Err(Kind::Lost) => return Err(Served::Lost),
                Err(_) => {
                    self.events.send(SourceEvent::Progress(None)).await;
                }
            }
        } else if self.reannounce && mem.auto_checked {
            self.reannounce = false;
            if let Err(Kind::Lost) = self.src.announce_earlier(&self.sftp, mem, self.events).await {
                return Err(Served::Lost);
            }
        } else if self.ctl.more {
            let room = self.ctl.window.saturating_sub(mem.loaded);
            let more = mem.earlier_part.is_some() || mem.earlier_offered;
            if !can_read || !mem.auto_checked || !more || room == 0 {
                // This Load more read all it could.
                self.ctl.more = false;
                return Ok(());
            }
            let before = mem.loaded;
            match self.src.load_earlier(&self.sftp, self.session, mem, self.events, room, false).await {
                Ok(()) => {}
                Err(Kind::Lost) => return Err(Served::Lost),
                Err(_) => {
                    mem.earlier_part = None;
                    mem.earlier_offered = false;
                    self.events.send(SourceEvent::Progress(None)).await;
                    self.events.send(SourceEvent::EarlierAvailable(None)).await;
                }
            }
            if mem.loaded == before {
                // Nothing came: no read again each poll.
                self.ctl.more = false;
            }
        }
        Ok(())
    }
}

/// What loading a Rotated File gave.
struct EarlierRead {
    lines: usize,
    /// The lines reach the first line of the Rotated File.
    reached_start: bool,
    stopped_at_time: bool,
    /// Where reading a plain file stopped (`None`: compressed).
    backward: Option<BackwardLines>,
}

/// A Rotated File held only from its end: Load more reads on above the
/// lines of it held before it goes to the next one.
#[derive(Clone)]
struct EarlierPart {
    target: RotatedFile,
    /// Where reading a plain file stands (`None`: compressed, decoded again
    /// from its start).
    backward: Option<BackwardLines>,
    /// Its lines held, counted from its end.
    held: usize,
}

/// `YYYY-MM-DD HH:MM:SS` for a modified time in seconds since the epoch.
fn modified_text(secs: Option<u64>) -> Option<String> {
    let secs = i64::try_from(secs?).ok()?;
    chrono::DateTime::from_timestamp(secs, 0).map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
}

/// Counts the bytes that pass through, for the progress of a decode.
struct CountRead<R> {
    inner: R,
    count: Arc<std::sync::atomic::AtomicU64>,
}

impl<R: std::io::Read> std::io::Read for CountRead<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(out)?;
        self.count.fetch_add(n as u64, std::sync::atomic::Ordering::Relaxed);
        Ok(n)
    }
}

/// `max_lines` lines older than what `backward` gave before.
async fn read_backward(
    file: &mut File,
    backward: &mut BackwardLines,
    max_lines: usize,
) -> Result<(Vec<String>, Vec<u32>), Kind> {
    while let Some((offset, len)) = backward.want_block(max_lines) {
        file.seek(std::io::SeekFrom::Start(offset)).await.map_err(|_| Kind::Lost)?;
        let mut block = vec![0u8; len];
        let mut done = 0;
        while done < len {
            let n = file.read(&mut block[done..]).await.map_err(|_| Kind::Lost)?;
            if n == 0 {
                break;
            }
            done += n;
        }
        block.truncate(done);
        let short = done < len;
        backward.absorb_block(block);
        if short {
            break;
        }
    }
    Ok(backward.take_batch_with_lens(max_lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::cache::Checkpoint;

    fn checkpoint() -> Checkpoint {
        Checkpoint { generation: 2, inode: Some(7), server_end: 5_000, head_hash: Some(1), tail_hash: Some(2) }
    }

    #[test]
    fn a_checkpoint_with_both_hashes_resumes() {
        let from = ResumeFrom::from_checkpoint(&checkpoint(), Some(1_000)).unwrap().with_held_lines(40);
        assert_eq!(from.generation, 2);
        assert_eq!(from.inode, Some(7));
        assert_eq!(from.server_end, 5_000);
        assert_eq!((from.head_hash, from.tail_hash), (1, 2));
        assert_eq!(from.held, Some((1_000, 40)));
    }

    #[test]
    fn a_checkpoint_lacking_a_hash_does_not_resume() {
        let mut c = checkpoint();
        c.head_hash = None;
        assert_eq!(ResumeFrom::from_checkpoint(&c, Some(0)), None);
        let mut c = checkpoint();
        c.tail_hash = None;
        assert_eq!(ResumeFrom::from_checkpoint(&c, None), None);
    }

    #[test]
    fn lines_of_an_older_generation_read_nothing_above() {
        let from = ResumeFrom::from_checkpoint(&checkpoint(), None).unwrap().with_held_lines(40);
        assert_eq!(from.held, None);
        // A start past the end is held at the end.
        let from = ResumeFrom::from_checkpoint(&checkpoint(), Some(9_000)).unwrap();
        assert_eq!(from.held, Some((5_000, 0)));
    }
}
