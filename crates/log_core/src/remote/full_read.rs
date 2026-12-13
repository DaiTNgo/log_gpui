//! Open in full: reading each Generation forward, from where the time
//! search (`time_seek`) says the range starts to where it ends. The estimate
//! and the "newest N lines" fit are in `estimate`.

use super::compress::{AsyncBridge, Compression, decoder};
use super::copy::{self, CopyMeta, GenerationMeta, StopReason};
use super::{ConnectError, RemoteHub, RemoteSession, ServerStore, shell_quote};
use crate::live::backward::START_SLACK_SECS;
use crate::live::line_time::line_timestamp;
use crate::live::splitter::{LineSplitter, decode_line};
use async_channel::Sender;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

pub use super::estimate::{GenerationEstimate, estimate_generations, fit_newest, total_estimate};
pub use super::time_seek::{PROBE_BLOCK, PROBE_MAX, SftpReadAt, align_to_line, find_end_offset, find_start_offset};

// ── Reading ──────────────────────────────────────────────────────────────────

/// One file to read: the Remote File itself or one of its Rotated Files.
#[derive(Debug, Clone, PartialEq)]
pub struct GenerationPlan {
    /// 0 for the file itself, 1 for the Rotated File just before it, …
    pub distance: u32,
    /// File name on the Server.
    pub name: String,
    pub path: String,
    /// Size on the Server when the plan was made (the read ends there).
    pub size: u64,
    pub modified: Option<u64>,
    pub compression: Compression,
    /// Plain files: begin at the first line that starts after this byte (to
    /// fit the Full Read Limit). Nothing before it is read.
    pub start_byte: Option<u64>,
    /// Compressed files: this many lines at the start are not kept.
    pub skip_lines: usize,
    /// Older Generations were left out before this one.
    pub older_dropped: bool,
}

/// What Open in full reads.
#[derive(Debug, Clone)]
pub struct ReadPlan {
    pub server_id: String,
    pub server_name: String,
    /// The Remote File the copy is of.
    pub path: String,
    /// Oldest Generation first.
    pub generations: Vec<GenerationPlan>,
    /// Start and end of the time to read, on the clock of the file.
    pub start: Option<f64>,
    pub to: Option<f64>,
    pub start_text: Option<String>,
    pub to_text: Option<String>,
    pub limit_lines: usize,
    /// The folder of the Remote Copy (made, empty).
    pub dir: PathBuf,
}

/// What the read tells the app, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadEvent {
    /// The next Generation begins. `first_line_no` is its first line's number
    /// in its file when already known (`FirstLineNo` follows when it is not).
    GenerationStart { index: usize, distance: u32, name: String, first_line_no: Option<usize> },
    /// The number of the first line of the Generation, once counted (`None`:
    /// it could not be).
    FirstLineNo { index: usize, first_line_no: Option<usize> },
    Lines { lines: Vec<String>, bytes: Vec<u32> },
    /// How far the file being read has come (bytes of the file on the Server).
    Progress { what: String, done: u64, total: u64 },
    /// Reading ended early; the Break goes after the last line.
    Stopped(StopReason),
    /// The read ended; the copy is on disk.
    Done(CopyMeta),
    /// The read failed; what was read is kept on disk.
    Failed { message: String, meta: Option<CopyMeta> },
}

/// Cancel and Pause of a read, from the app.
#[derive(Debug, Default)]
pub struct ReadControl {
    pub cancel: AtomicBool,
    pub paused: AtomicBool,
}

impl ReadControl {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Wait while paused; `false` when cancelled meanwhile.
    async fn checkpoint(&self) -> bool {
        while self.paused.load(Ordering::Relaxed) {
            if self.is_cancelled() {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        !self.is_cancelled()
    }

    /// Resolves once the read is cancelled (looked at every
    /// `CANCEL_POLL`): ends a wait for room in a full channel.
    async fn cancelled(&self) {
        while !self.is_cancelled() {
            tokio::time::sleep(CANCEL_POLL).await;
        }
    }

    fn checkpoint_blocking(&self) -> bool {
        while self.paused.load(Ordering::Relaxed) {
            if self.is_cancelled() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        !self.is_cancelled()
    }
}

/// Reading goes on for this long without a connection before it gives up.
const GIVE_UP_AFTER: Duration = Duration::from_secs(300);
const COUNT_TIMEOUT: Duration = Duration::from_secs(30);
const BLOCK: usize = 1024 * 1024;
/// Lines decoded between two looks at the clock for progress.
const CLOCK_EVERY: usize = 1024;
/// How often a read waiting for room in a full channel looks for Cancel.
const CANCEL_POLL: Duration = Duration::from_millis(50);

/// Events of a read that may be in flight to the app: the read waits for the
/// app beyond that, so a fast read never piles lines up in memory.
pub const READ_EVENT_CAPACITY: usize = 32;

/// A bounded channel for `run`'s events.
pub fn read_channel() -> (Sender<ReadEvent>, async_channel::Receiver<ReadEvent>) {
    async_channel::bounded(READ_EVENT_CAPACITY)
}

/// Send `event`, waiting while the channel is full, unless the read is
/// cancelled or the app is gone meanwhile. `false`: not sent, stop reading.
async fn send_or_stop(tx: &Sender<ReadEvent>, ctl: &ReadControl, event: ReadEvent) -> bool {
    let event = match tx.try_send(event) {
        Ok(()) => return true,
        Err(async_channel::TrySendError::Closed(_)) => return false,
        Err(async_channel::TrySendError::Full(event)) => event,
    };
    tokio::select! {
        sent = tx.send(event) => sent.is_ok(),
        () = ctl.cancelled() => false,
    }
}

/// `send_or_stop` for the blocking decode thread.
fn send_or_stop_blocking(handle: &tokio::runtime::Handle, tx: &Sender<ReadEvent>, ctl: &ReadControl, event: ReadEvent) -> bool {
    match tx.try_send(event) {
        Ok(()) => true,
        Err(async_channel::TrySendError::Closed(_)) => false,
        Err(async_channel::TrySendError::Full(event)) => handle.block_on(send_or_stop(tx, ctl, event)),
    }
}

/// Counts decoded lines so the clock is looked at once per `every` lines
/// only, however fast lines come.
struct ClockThrottle {
    every: usize,
    since: usize,
}

impl ClockThrottle {
    fn new(every: usize) -> Self {
        Self { every, since: 0 }
    }

    /// `true` once per `every` lines: time to look at the clock. The count
    /// starts again each time, whatever the clock then says.
    fn tick(&mut self) -> bool {
        self.since += 1;
        if self.since < self.every {
            return false;
        }
        self.since = 0;
        true
    }
}

/// How one Generation ended.
enum Outcome {
    Complete,
    Stopped(StopReason),
}

struct Reader {
    hub: Arc<RemoteHub>,
    servers: Arc<Mutex<ServerStore>>,
    plan: ReadPlan,
    tx: Sender<ReadEvent>,
    ctl: Arc<ReadControl>,
    /// Lines read so far, over every Generation.
    lines: usize,
    /// The count of the lines before the start of the Generation being read.
    pending_count: Option<tokio::task::JoinHandle<Option<usize>>>,
}

/// Read the plan into its folder, telling the app as lines arrive. The last
/// event is `Done` or `Failed`.
pub async fn run(
    hub: Arc<RemoteHub>,
    servers: Arc<Mutex<ServerStore>>,
    plan: ReadPlan,
    tx: Sender<ReadEvent>,
    ctl: Arc<ReadControl>,
) {
    let mut reader = Reader { hub, servers, plan, tx, ctl, lines: 0, pending_count: None };
    let mut generations: Vec<GenerationMeta> = Vec::new();
    let mut failure: Option<String> = None;
    let mut stopped: Option<StopReason> = None;
    let planned = reader.plan.generations.clone();
    for (index, gp) in planned.iter().enumerate() {
        let mut meta = GenerationMeta {
            distance: gp.distance,
            source_name: gp.name.clone(),
            compressed: gp.compression.is_compressed(),
            start_offset: 0,
            end_offset: None,
            first_line_no: None,
            from: reader.plan.start,
            to: reader.plan.to,
            complete: false,
            stop: None,
            lines: 0,
            older_not_read: gp.start_byte.is_some() || gp.skip_lines > 0 || gp.older_dropped,
            file: GenerationMeta::file_name(gp.distance),
        };
        let result = reader.read_generation(index, gp, &mut meta).await;
        if let Some(count) = reader.pending_count.take() {
            meta.first_line_no = count.await.ok().flatten();
        }
        match result {
            Ok(Outcome::Complete) => meta.complete = true,
            Ok(Outcome::Stopped(reason)) => {
                meta.stop = Some(reason);
                stopped = Some(reason);
            }
            Err(message) => failure = Some(message),
        }
        generations.push(meta);
        if stopped.is_some() || failure.is_some() {
            break;
        }
    }
    let meta = CopyMeta {
        server_id: reader.plan.server_id.clone(),
        server_name: reader.plan.server_name.clone(),
        path: reader.plan.path.clone(),
        read_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        start_text: reader.plan.start_text.clone(),
        to_text: reader.plan.to_text.clone(),
        limit_lines: reader.plan.limit_lines,
        generations,
    };
    let written = copy::write_meta(&reader.plan.dir, &meta);
    if let Some(reason) = stopped {
        reader.send(ReadEvent::Stopped(reason)).await;
    }
    let event = match (failure, written) {
        (Some(message), _) => ReadEvent::Failed { message, meta: Some(meta) },
        (None, Err(e)) => ReadEvent::Failed { message: format!("could not save the copy: {e}"), meta: None },
        (None, Ok(())) => ReadEvent::Done(meta),
    };
    reader.send(event).await;
}

impl Reader {
    /// Tell the app, waiting while it is behind (the channel is bounded).
    /// For the last events of a read: the app takes them until it has `Done`
    /// or `Failed`, even after a Cancel.
    async fn send(&self, event: ReadEvent) {
        let _ = self.tx.send(event).await;
    }

    /// Tell the app while reading. `false` when the read was cancelled or
    /// the app is gone while waiting for room: stop reading.
    async fn send_or_stop(&self, event: ReadEvent) -> bool {
        send_or_stop(&self.tx, &self.ctl, event).await
    }

    /// Cancelled, or the app is gone.
    fn should_stop(&self) -> bool {
        self.ctl.is_cancelled() || self.tx.is_closed()
    }

    /// A session to the Server, trying again for a while when it is down.
    async fn session(&self) -> Result<Arc<RemoteSession>, String> {
        let started = Instant::now();
        let mut backoff = Duration::from_secs(1);
        loop {
            if self.should_stop() {
                return Err("cancelled".into());
            }
            let store = self.servers.lock().unwrap().clone();
            match self.hub.session(&store, &self.plan.server_id).await {
                Ok(session) => return Ok(session),
                Err(e @ (ConnectError::NeedsSecret { .. } | ConnectError::AuthFailed { .. })) => return Err(e.message()),
                Err(e) => {
                    if started.elapsed() > GIVE_UP_AFTER {
                        return Err(format!("lost the connection: {}", e.message()));
                    }
                }
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(Duration::from_secs(30));
        }
    }

    async fn read_generation(
        &mut self,
        index: usize,
        gp: &GenerationPlan,
        meta: &mut GenerationMeta,
    ) -> Result<Outcome, String> {
        let file_path = self.plan.dir.join(&meta.file);
        if gp.compression.is_compressed() {
            self.read_compressed(index, gp, meta, &file_path).await
        } else {
            self.read_plain(index, gp, meta, &file_path).await
        }
    }

    async fn read_plain(
        &mut self,
        index: usize,
        gp: &GenerationPlan,
        meta: &mut GenerationMeta,
        out_path: &Path,
    ) -> Result<Outcome, String> {
        use tokio::io::AsyncWriteExt;
        let mut session = self.session().await?;
        let mut sftp = session.open_sftp().await?;
        let (start, end) = {
            let (start, to, start_byte) = (self.plan.start, self.plan.to, gp.start_byte);
            let (size, path) = (gp.size, gp.path.clone());
            let handle = tokio::runtime::Handle::current();
            let probing = session.open_sftp_random().await?;
            let file = probing.open(path.clone()).await.map_err(|e| format!("{}: {e}", gp.name))?;
            tokio::task::spawn_blocking(move || -> io::Result<(u64, u64)> {
                let _probing = probing;
                let mut src = SftpReadAt { handle, file };
                let start = match start {
                    Some(t) => find_start_offset(&mut src, size, t)?,
                    None => 0,
                };
                let end = match to {
                    Some(t) => find_end_offset(&mut src, size, t)?.max(start),
                    None => size,
                };
                let start = match start_byte {
                    Some(b) if b > start => align_to_line(&mut src, b, size)?.min(end),
                    _ => start,
                };
                Ok((start, end))
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{}: {e}", gp.name))?
        };
        meta.start_offset = start;
        meta.end_offset = Some(end);
        let known = (start == 0).then_some(1);
        meta.first_line_no = known;
        if !self.send_or_stop(ReadEvent::GenerationStart {
            index,
            distance: gp.distance,
            name: gp.name.clone(),
            first_line_no: known,
        }).await {
            return Ok(Outcome::Stopped(StopReason::Cancelled));
        }
        if start > 0 {
            // The real number of the first line, counted on the Server while
            // the lines are read.
            let (tx, ctl, path, session2) = (self.tx.clone(), self.ctl.clone(), gp.path.clone(), session.clone());
            self.pending_count = Some(tokio::spawn(async move {
                let command = format!("head -c {start} -- {} | wc -l", shell_quote(&path));
                let counted = tokio::time::timeout(COUNT_TIMEOUT, session2.exec(&command)).await;
                let n = counted
                    .ok()
                    .and_then(|r| r.ok())
                    .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<usize>().ok())
                    .map(|n| n + 1);
                send_or_stop(&tx, &ctl, ReadEvent::FirstLineNo { index, first_line_no: n }).await;
                n
            }));
        }
        let mut out = tokio::fs::File::create(out_path).await.map_err(|e| e.to_string())?;
        let mut file = sftp.open(gp.path.clone()).await.map_err(|e| format!("{}: {e}", gp.name))?;
        let mut splitter = LineSplitter::new();
        let mut offset = start;
        let mut buf = vec![0u8; BLOCK];
        // Where the file is: it is only moved when `offset` is elsewhere, as
        // every seek throws away the reads in flight.
        let mut at = 0u64;
        let mut last_progress = Instant::now() - Duration::from_secs(1);
        while offset < end {
            if !self.ctl.checkpoint().await || self.tx.is_closed() {
                return Ok(Outcome::Stopped(StopReason::Cancelled));
            }
            let want = BLOCK.min((end - offset) as usize);
            let read = async {
                if at != offset {
                    file.seek(io::SeekFrom::Start(offset)).await?;
                    at = offset;
                }
                file.read(&mut buf[..want]).await
            }
            .await;
            let n = match read {
                Ok(0) => break,
                Ok(n) => n,
                Err(_) => {
                    // Connection lost: reconnect and go on from the offset.
                    self.hub.drop_session(&self.plan.server_id).await;
                    session = self.session().await?;
                    sftp = session.open_sftp().await?;
                    file = match sftp.open(gp.path.clone()).await {
                        Ok(f) => f,
                        Err(_) => return Ok(Outcome::Stopped(StopReason::RotatedWhileReading)),
                    };
                    at = 0;
                    continue;
                }
            };
            offset += n as u64;
            at = offset;
            let (mut lines, mut bytes) = splitter.push_with_lens(&buf[..n]);
            if offset >= end {
                if let Some(last) = splitter.finish() {
                    bytes.push(last.len() as u32);
                    lines.push(last);
                }
            }
            let room = self.plan.limit_lines.saturating_sub(self.lines);
            let hit_limit = lines.len() > room;
            lines.truncate(room);
            bytes.truncate(room);
            if !lines.is_empty() {
                let mut text = lines.join("\n");
                text.push('\n');
                out.write_all(text.as_bytes()).await.map_err(|e| e.to_string())?;
                // The app reads the lines from the file: they are on it first.
                out.flush().await.map_err(|e| e.to_string())?;
                self.lines += lines.len();
                meta.lines += lines.len();
                if !self.send_or_stop(ReadEvent::Lines { lines, bytes }).await {
                    return Ok(Outcome::Stopped(StopReason::Cancelled));
                }
            }
            if last_progress.elapsed() > Duration::from_millis(250) || offset >= end {
                last_progress = Instant::now();
                let progress = ReadEvent::Progress { what: gp.name.clone(), done: offset - start, total: end - start };
                if !self.send_or_stop(progress).await {
                    return Ok(Outcome::Stopped(StopReason::Cancelled));
                }
            }
            if hit_limit || self.lines >= self.plan.limit_lines && offset < end {
                out.flush().await.map_err(|e| e.to_string())?;
                meta.end_offset = Some(offset);
                return Ok(Outcome::Stopped(StopReason::FullReadLimit));
            }
        }
        out.flush().await.map_err(|e| e.to_string())?;
        Ok(Outcome::Complete)
    }

    async fn read_compressed(
        &mut self,
        index: usize,
        gp: &GenerationPlan,
        meta: &mut GenerationMeta,
        out_path: &Path,
    ) -> Result<Outcome, String> {
        if !self.send_or_stop(ReadEvent::GenerationStart {
            index,
            distance: gp.distance,
            name: gp.name.clone(),
            first_line_no: None,
        }).await {
            return Ok(Outcome::Stopped(StopReason::Cancelled));
        }
        let (start, to) = (self.plan.start.map(|t| t - START_SLACK_SECS), self.plan.to);
        let room = self.plan.limit_lines.saturating_sub(self.lines);
        // Lines already written to the copy when a decode has to start over.
        let mut written = 0usize;
        let mut first_line_no: Option<usize> = None;
        let started = Instant::now();
        loop {
            let session = self.session().await?;
            let sftp = session.open_sftp().await?;
            let file = sftp.open(gp.path.clone()).await.map_err(|e| format!("{}: {e}", gp.name))?;
            let job = DecodeJob {
                kind: gp.compression,
                size: gp.size,
                name: gp.name.clone(),
                out_path: out_path.to_path_buf(),
                start,
                to,
                room,
                skip_written: written,
                skip_lines: gp.skip_lines,
                tx: self.tx.clone(),
                ctl: self.ctl.clone(),
                index,
            };
            let handle = tokio::runtime::Handle::current();
            let result = tokio::task::spawn_blocking(move || job.run(handle, file)).await.map_err(|e| e.to_string())?;
            written = result.written;
            if first_line_no.is_none() {
                first_line_no = result.first_line_no;
            }
            meta.lines = result.written;
            meta.first_line_no = first_line_no;
            match result.end {
                DecodeEnd::Complete => {
                    self.lines += result.written;
                    return Ok(Outcome::Complete);
                }
                DecodeEnd::Cancelled => {
                    self.lines += result.written;
                    return Ok(Outcome::Stopped(StopReason::Cancelled));
                }
                DecodeEnd::Limit => {
                    self.lines += result.written;
                    return Ok(Outcome::Stopped(StopReason::FullReadLimit));
                }
                DecodeEnd::Lost => {
                    if started.elapsed() > GIVE_UP_AFTER {
                        return Err(format!("{}: lost the connection", gp.name));
                    }
                    self.hub.drop_session(&self.plan.server_id).await;
                    // Decode again from the start, skipping what was kept.
                    continue;
                }
                DecodeEnd::Failed(message) => return Err(format!("{}: {message}", gp.name)),
            }
        }
    }
}

enum DecodeEnd {
    Complete,
    Cancelled,
    Limit,
    /// The connection dropped; the caller decodes again.
    Lost,
    Failed(String),
}

struct DecodeResult {
    end: DecodeEnd,
    /// Lines in the copy for this Generation so far (over every attempt).
    written: usize,
    first_line_no: Option<usize>,
}

/// The decoding of one compressed Rotated File, on a blocking thread.
struct DecodeJob {
    kind: Compression,
    size: u64,
    name: String,
    out_path: PathBuf,
    start: Option<f64>,
    to: Option<f64>,
    room: usize,
    /// Lines the copy already holds, which a second attempt does not repeat.
    skip_written: usize,
    /// Lines at the start of the file that are not kept.
    skip_lines: usize,
    tx: Sender<ReadEvent>,
    ctl: Arc<ReadControl>,
    index: usize,
}

impl DecodeJob {
    fn run(self, handle: tokio::runtime::Handle, file: russh_sftp::client::fs::File) -> DecodeResult {
        let bridge = AsyncBridge::buffered(handle.clone(), file);
        self.decode(handle, bridge)
    }

    /// Decode `file` (the bytes as on the Server) into the copy. On a
    /// blocking thread of `handle`'s runtime.
    fn decode(self, handle: tokio::runtime::Handle, file: impl io::Read + Send + 'static) -> DecodeResult {
        use std::io::{BufRead, Write};
        let counter = Arc::new(AtomicU64::new(0));
        let mut result = DecodeResult { end: DecodeEnd::Complete, written: self.skip_written, first_line_no: None };
        let bridge = CountingRead { inner: file, count: counter.clone() };
        let reader = match decoder(self.kind, bridge) {
            Ok(r) => r,
            Err(e) => {
                result.end = DecodeEnd::Failed(e.to_string());
                return result;
            }
        };
        let mut reader = std::io::BufReader::with_capacity(256 * 1024, reader);
        let out = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(self.skip_written > 0)
            .truncate(self.skip_written == 0)
            .open(&self.out_path);
        let mut out = match out {
            Ok(f) => std::io::BufWriter::new(f),
            Err(e) => {
                result.end = DecodeEnd::Failed(e.to_string());
                return result;
            }
        };
        let (mut seen_kept, mut line_no) = (0usize, 0usize);
        let mut started = self.start.is_none();
        let mut batch_lines: Vec<String> = Vec::new();
        let mut batch_bytes: Vec<u32> = Vec::new();
        let mut buf = Vec::new();
        let mut last_progress = Instant::now() - Duration::from_secs(1);
        // Lines wait for room in the channel: the decode goes no faster
        // than the app takes them. `false`: cancelled or the app is gone
        // while waiting, stop decoding.
        let send = |event: ReadEvent| send_or_stop_blocking(&handle, &self.tx, &self.ctl, event);
        let flush = |lines: &mut Vec<String>, bytes: &mut Vec<u32>| {
            lines.is_empty() || send(ReadEvent::Lines { lines: std::mem::take(lines), bytes: std::mem::take(bytes) })
        };
        // A time is read from a line only when a range is set: to find the
        // start, then to find the end.
        let needs_time = |started: bool| !started || self.to.is_some();
        let mut clock = ClockThrottle::new(CLOCK_EVERY);
        loop {
            buf.clear();
            let n = match reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) => {
                    let _ = out.flush();
                    flush(&mut batch_lines, &mut batch_bytes);
                    // A decoder cannot tell a cut connection from a damaged
                    // file; the file is tried again once.
                    result.end = if e.kind() == io::ErrorKind::InvalidData { DecodeEnd::Failed(e.to_string()) } else { DecodeEnd::Lost };
                    return result;
                }
            };
            line_no += 1;
            if line_no <= self.skip_lines {
                continue;
            }
            let text = decode_line(buf.strip_suffix(b"\n").unwrap_or(&buf));
            let time = if needs_time(started) { line_timestamp(&text) } else { None };
            if !started {
                match time {
                    Some(t) if t >= self.start.unwrap_or(f64::MIN) => started = true,
                    _ => continue,
                }
            }
            if let (Some(to), Some(t)) = (self.to, time) {
                if t > to {
                    break;
                }
            }
            if result.first_line_no.is_none() {
                result.first_line_no = Some(line_no);
                if !send(ReadEvent::FirstLineNo { index: self.index, first_line_no: Some(line_no) }) {
                    result.end = DecodeEnd::Cancelled;
                    break;
                }
            }
            seen_kept += 1;
            if seen_kept <= self.skip_written {
                continue;
            }
            if result.written >= self.room {
                result.end = DecodeEnd::Limit;
                break;
            }
            if out.write_all(text.as_bytes()).and_then(|_| out.write_all(b"\n")).is_err() {
                result.end = DecodeEnd::Failed("could not write the copy".into());
                return result;
            }
            result.written += 1;
            batch_bytes.push(n as u32);
            batch_lines.push(text);
            if batch_lines.len() >= 5_000 {
                // The app reads the lines from the file: they are on it first.
                let _ = out.flush();
                if !flush(&mut batch_lines, &mut batch_bytes) || !self.ctl.checkpoint_blocking() || self.tx.is_closed() {
                    result.end = DecodeEnd::Cancelled;
                    break;
                }
            }
            // The clock is looked at once per `CLOCK_EVERY` lines, not per line.
            if clock.tick() && last_progress.elapsed() > Duration::from_millis(250) {
                last_progress = Instant::now();
                // Progress may be dropped when the app is behind: the next one
                // says more.
                let _ = self.tx.try_send(ReadEvent::Progress {
                    what: self.name.clone(),
                    done: counter.load(Ordering::Relaxed).min(self.size),
                    total: self.size,
                });
            }
        }
        let _ = out.flush();
        if matches!(result.end, DecodeEnd::Cancelled) {
            // What was decoded is in the copy; the app is not waited for.
            return result;
        }
        if !flush(&mut batch_lines, &mut batch_bytes)
            || !send(ReadEvent::Progress { what: self.name.clone(), done: self.size, total: self.size })
        {
            result.end = DecodeEnd::Cancelled;
        }
        result
    }
}

struct CountingRead<R> {
    inner: R,
    count: Arc<AtomicU64>,
}

impl<R: io::Read> io::Read for CountingRead<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(out)?;
        self.count.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `lines` numbered lines, made as they are read; counts what was read.
    struct Lines {
        next: usize,
        lines: usize,
        pending: Vec<u8>,
        read: Arc<AtomicU64>,
    }

    impl Lines {
        fn new(lines: usize) -> (Self, Arc<AtomicU64>) {
            let read = Arc::new(AtomicU64::new(0));
            (Self { next: 0, lines, pending: Vec::new(), read: read.clone() }, read)
        }
    }

    impl io::Read for Lines {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            while self.pending.len() < out.len() && self.next < self.lines {
                self.pending.extend_from_slice(format!("line {:08}\n", self.next).as_bytes());
                self.next += 1;
            }
            let n = out.len().min(self.pending.len());
            out[..n].copy_from_slice(&self.pending[..n]);
            self.pending.drain(..n);
            self.read.fetch_add(n as u64, Ordering::Relaxed);
            Ok(n)
        }
    }

    const LINE_BYTES: u64 = 14;

    fn job(dir: &Path, tx: Sender<ReadEvent>, ctl: Arc<ReadControl>, size: u64) -> DecodeJob {
        DecodeJob {
            kind: Compression::None,
            size,
            name: "app.log.1".into(),
            out_path: dir.join("copy.log"),
            start: None,
            to: None,
            room: usize::MAX,
            skip_written: 0,
            skip_lines: 0,
            tx,
            ctl,
            index: 0,
        }
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
    }

    async fn within<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::time::timeout(Duration::from_secs(10), future).await.expect("the read did not stop")
    }

    #[test]
    fn the_read_channel_is_bounded() {
        let (tx, rx) = read_channel();
        assert_eq!(tx.capacity(), Some(READ_EVENT_CAPACITY));
        assert_eq!(rx.capacity(), Some(READ_EVENT_CAPACITY));
    }

    #[test]
    fn a_send_waiting_on_a_full_channel_ends_on_cancel_and_on_a_dropped_app() {
        runtime().block_on(async {
            let event = || ReadEvent::Progress { what: "f".into(), done: 0, total: 1 };
            let (tx, rx) = read_channel();
            let ctl = Arc::new(ReadControl::default());
            while tx.try_send(event()).is_ok() {}
            let cancel = ctl.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                cancel.cancel();
            });
            assert!(!within(send_or_stop(&tx, &ctl, event())).await);

            let ctl = Arc::new(ReadControl::default());
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(20)).await;
                drop(rx);
            });
            assert!(!within(send_or_stop(&tx, &ctl, event())).await);
        });
    }

    #[test]
    fn decoding_waits_for_the_app_and_keeps_every_line() {
        let dir = tempfile::tempdir().unwrap();
        let rt = runtime();
        rt.block_on(async {
            let n = 100_000;
            let (tx, rx) = read_channel();
            let (src, _) = Lines::new(n);
            let job = job(dir.path(), tx, Arc::new(ReadControl::default()), n as u64 * LINE_BYTES);
            let handle = tokio::runtime::Handle::current();
            let decode = tokio::task::spawn_blocking(move || job.decode(handle, src));
            let mut lines = 0;
            while let Ok(event) = within(rx.recv()).await {
                assert!(rx.len() <= READ_EVENT_CAPACITY);
                if let ReadEvent::Lines { lines: got, .. } = event {
                    lines += got.len();
                }
            }
            let result = decode.await.unwrap();
            assert!(matches!(result.end, DecodeEnd::Complete));
            assert_eq!((lines, result.written), (n, n));
        });
    }

    #[test]
    fn decoding_stops_on_cancel_while_the_app_takes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let rt = runtime();
        rt.block_on(async {
            let n = 2_000_000;
            let (tx, rx) = read_channel();
            let ctl = Arc::new(ReadControl::default());
            let (src, read) = Lines::new(n);
            let job = job(dir.path(), tx, ctl.clone(), n as u64 * LINE_BYTES);
            let handle = tokio::runtime::Handle::current();
            let decode = tokio::task::spawn_blocking(move || job.decode(handle, src));
            // The channel fills up and the decode waits.
            while rx.len() < READ_EVENT_CAPACITY {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            ctl.cancel();
            let result = within(decode).await.unwrap();
            assert!(matches!(result.end, DecodeEnd::Cancelled));
            assert!(read.load(Ordering::Relaxed) < n as u64 * LINE_BYTES / 2);
            drop(rx);
        });
    }

    #[test]
    fn decoding_stops_early_when_the_app_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let rt = runtime();
        rt.block_on(async {
            let n = 2_000_000;
            let (tx, rx) = read_channel();
            let (src, read) = Lines::new(n);
            let job = job(dir.path(), tx, Arc::new(ReadControl::default()), n as u64 * LINE_BYTES);
            let handle = tokio::runtime::Handle::current();
            let decode = tokio::task::spawn_blocking(move || job.decode(handle, src));
            while rx.len() < READ_EVENT_CAPACITY {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            drop(rx);
            let result = within(decode).await.unwrap();
            assert!(matches!(result.end, DecodeEnd::Cancelled));
            assert!(read.load(Ordering::Relaxed) < n as u64 * LINE_BYTES / 2);
        });
    }

    #[test]
    fn the_clock_is_looked_at_once_per_interval_however_fast_lines_come() {
        let mut clock = ClockThrottle::new(4);
        let looks: Vec<bool> = (0..12).map(|_| clock.tick()).collect();
        let want = [false, false, false, true];
        assert_eq!(looks, [want, want, want].concat());
        // A look that finds too little time passed still starts the count
        // again: the next look is a whole interval later.
        let mut clock = ClockThrottle::new(CLOCK_EVERY);
        let looks = (0..CLOCK_EVERY * 10).filter(|_| clock.tick()).count();
        assert_eq!(looks, 10);
    }
}
