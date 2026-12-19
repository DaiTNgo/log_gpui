//! What a Live Log Space holds: for each file followed on a Device, its
//! lines as they arrive from its source (log_core's `RemoteFileSource` or
//! `RemoteCommandSource`, or a test's fake), its Breaks, and where it stands
//! (Paused, cleared, reading older lines, reconnecting). The lines of a
//! Remote File or a Remote Command are kept on disk in its Remote Cache, the
//! others in memory, and read through a Line Index, so new lines are only
//! added: the Log Space built from them takes the new rows at its end. It also
//! keeps the order the lines came in, which Row Order Received shows. No nsh
//! in here.

use crate::device::Follow;
use crate::space::{Space, SpaceFile};
use log_core::index::{BytesSource, ChainSource, DiskSource, HandleBudget};
use log_core::remote::cache::{Checkpoint, RemoteCache};
use log_core::index::file::{Extended, IndexedFile};
use log_core::index::indexing::IndexOptions;
use log_core::index::source::ByteSource as Bytes;
use log_core::index::view_rows::{ViewRows, pack};
use log_core::live::source::EarlierFile;
use log_core::live::{BreakKind, SourceCommand, SourceEvent, SourceHandle, SourceStatus};
use log_core::row_order::RowOrder;
use log_core::space_view::ParsedFile;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The `format_key` of every Browser Console source.
pub const BROWSER_KEY: &str = "browser-console";
/// The key every Logcat's Log Format is kept by: the built-in "logcat"
/// format's glob (`logcat*`) picks it on its own.
pub const LOGCAT_KEY: &str = "logcat";

/// The key a Log Terminal's Log Format is kept by (a command's output has no
/// file name of its own).
pub const TERMINAL_KEY: &str = "terminal";

/// The `format_key` of a followed file at `path` on a Device: its name.
pub fn key_of_path(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

/// The local clock, as Breaks write it (`10:07:07`).
pub fn now() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

/// `1,204`.
pub fn grouped(n: usize) -> String {
    crate::prefs::grouped(n as u64)
}

/// The settings a Live file reads by (Settings › Live & remote).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Live Window: the newest lines each Remote File keeps.
    pub window: usize,
    /// Load More Step: older lines one Load more adds.
    pub step: usize,
    /// Full Read Limit: the most lines a file may hold.
    pub full: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { window: 100_000, step: 10_000, full: 2_000_000 }
    }
}

/// What the Break above a file's oldest line held says.
#[derive(Clone, PartialEq, Debug)]
pub enum Top {
    /// The file is held from its first line: no Break.
    Start,
    /// Older lines left the Live Window.
    Left,
    /// Load more is reading `want` older lines; `got` so far.
    Loading { want: usize, got: usize },
    /// More lines held than the Live Window: new lines no longer push them out.
    Extended,
    /// Held from the first line of `top`, the file of the oldest line held
    /// (the file followed, or a Rotated File read above it); `next`, the
    /// Generation before it (a Rotated File), is on the Device: Load more
    /// reads it.
    Generation { top: String, next: EarlierFile },
    /// As many lines held as the Full Read Limit.
    Limit,
    /// Cleared at this time; this many lines were freed.
    Cleared { at: String, freed: usize },
}

/// A lost connection: since when, which try comes next (1 after the
/// connection dropped, one more after each failed try), and when.
#[derive(Clone, PartialEq, Debug)]
pub struct Lost {
    pub at: String,
    pub tries: u32,
    pub next: Instant,
    /// Why the last try failed (the source's Problem), when it said.
    pub why: Option<String>,
}

/// The wait before the source's next try after `tries` failed ones: the
/// source doubles it from 1 s up to 30 s (`RemoteFileSource::run`).
pub fn backoff(tries: u32) -> Duration {
    Duration::from_secs(1u64 << tries.saturating_sub(1).min(5)).min(Duration::from_secs(30))
}

/// Where the text of a Live file's lines is kept (live-remote-cache
/// decision 2): every change to it goes through here.
enum Text {
    /// In memory: a Local Live File, a Browser Console, a Logcat.
    Memory(Arc<BytesSource>),
    /// On disk, in its Remote Cache: a Remote File or a Remote Command. The
    /// Line Index reads its segments end to end through `chain`, which reads
    /// `segs` of them.
    Cache { cache: RemoteCache, chain: Arc<ChainSource>, segs: usize },
}

/// A change to what is held other than lines added at its end.
enum Change<'a> {
    /// Older lines above everything held; `earlier`: they start an earlier
    /// Generation, read from that Rotated File.
    Prepend { lines: &'a [String], lens: &'a [u32], earlier: Option<&'a str> },
    /// The oldest lines go.
    DropTop(usize),
    /// Every line goes.
    Clear,
}

fn refs(lines: &[String]) -> Vec<&str> {
    lines.iter().map(String::as_str).collect()
}

/// The length each line had where it came from (`bytes`), or, when its
/// source does not say (a Remote Command), its length here and its line break.
fn lens_of(lines: &[String], bytes: &[u32]) -> Vec<u32> {
    if bytes.len() == lines.len() { bytes.to_vec() } else { lines.iter().map(|l| l.len() as u32 + 1).collect() }
}

impl Text {
    /// A cache's lines read as one source: its segments end to end.
    fn chain_of(cache: &RemoteCache) -> std::io::Result<(Arc<ChainSource>, usize)> {
        let (chain, _) = cache.chain(HandleBudget::shared())?;
        Ok((Arc::new(chain), cache.segment_paths().len()))
    }

    fn source(&self) -> Arc<dyn Bytes> {
        match self {
            Text::Memory(b) => b.clone(),
            Text::Cache { chain, .. } => chain.clone(),
        }
    }

    /// The bytes kept in memory: none for a Remote Cache.
    fn memory_bytes(&self) -> u64 {
        match self {
            Text::Memory(b) => b.len().unwrap_or(0),
            Text::Cache { .. } => 0,
        }
    }

    fn line_count(&self) -> usize {
        match self {
            Text::Memory(b) => {
                let n = b.len().unwrap_or(0) as usize;
                b.read_range(0, n).unwrap_or_default().iter().filter(|&&c| c == b'\n').count()
            }
            Text::Cache { cache, .. } => cache.lines(),
        }
    }

    /// Lines at the end, each with its length on the Device.
    fn append(&mut self, lines: &[String], lens: &[u32]) -> std::io::Result<()> {
        match self {
            Text::Memory(b) => {
                b.append(&joined(lines));
                Ok(())
            }
            Text::Cache { cache, chain, segs } => {
                cache.append_with(&refs(lines), &lens_of(lines, lens))?;
                // Segments started by these lines are read on after the others.
                let paths = cache.segment_paths();
                for (_, path) in paths.iter().skip(*segs) {
                    chain.push(Arc::new(DiskSource::on_demand(path.clone(), HandleBudget::shared())))?;
                }
                *segs = paths.len();
                Ok(())
            }
        }
    }

    /// Makes `change`. A cache gives the source its Line Index read until
    /// now, to let go of once a Line Index of the new one is built.
    fn change(&mut self, change: Change<'_>) -> std::io::Result<Option<Arc<ChainSource>>> {
        match self {
            Text::Memory(b) => {
                let n = b.len().unwrap_or(0) as usize;
                let all = b.read_range(0, n).unwrap_or_default();
                let bytes = match change {
                    Change::Prepend { lines, .. } => {
                        let mut out = joined(lines);
                        out.extend(all);
                        out
                    }
                    Change::DropTop(k) => {
                        let mut off = 0;
                        for _ in 0..k {
                            match memchr_nl(&all[off..]) {
                                Some(at) => off += at + 1,
                                None => {
                                    off = all.len();
                                    break;
                                }
                            }
                        }
                        all[off..].to_vec()
                    }
                    Change::Clear => Vec::new(),
                };
                *b = Arc::new(BytesSource::new(bytes));
                Ok(None)
            }
            Text::Cache { cache, chain, segs } => {
                match change {
                    Change::Prepend { lines, lens, earlier } => {
                        let lens = lens_of(lines, lens);
                        match earlier {
                            Some(name) => cache.add_earlier_generation_with(name, 1, &refs(lines), &lens)?,
                            None => {
                                if cache.meta().generations.is_empty() {
                                    cache.begin_generation(1)?;
                                }
                                cache.prepend_with(0, &refs(lines), &lens)?
                            }
                        }
                    }
                    Change::DropTop(k) => cache.drop_top(k)?,
                    Change::Clear => cache.clear()?,
                }
                let (new, n) = Self::chain_of(cache)?;
                *segs = n;
                Ok(Some(std::mem::replace(chain, new)))
            }
        }
    }

    /// The lines after this start a new Generation (the file was rotated,
    /// cut or written over, or a command ran again).
    fn begin_generation(&mut self) -> std::io::Result<()> {
        match self {
            Text::Cache { cache, .. } if cache.meta().generations.last().is_none_or(|g| g.lines() > 0) => cache.begin_generation(1),
            _ => Ok(()),
        }
    }

    fn set_checkpoint(&mut self, checkpoint: Checkpoint) -> std::io::Result<()> {
        match self {
            Text::Cache { cache, .. } => cache.set_checkpoint(checkpoint),
            Text::Memory(_) => Ok(()),
        }
    }

    /// Drops the newest `k` lines (those after the last Checkpoint), and
    /// reads the rest through a new source; the old one is let go.
    fn drop_bottom(&mut self, k: usize) -> std::io::Result<()> {
        let Text::Cache { cache, chain, segs } = self else { return Ok(()) };
        cache.drop_bottom(k)?;
        let (new, n) = Self::chain_of(cache)?;
        *segs = n;
        std::mem::replace(chain, new).release();
        cache.retry_removals();
        Ok(())
    }

    /// Where a new source reads on from the lines kept (decision 6): the
    /// last Checkpoint, and where the oldest line kept starts on the Device
    /// when it is of the newest Generation. None: no Checkpoint to tell the
    /// file is the same.
    fn resume_point(&self) -> Option<crate::device::ResumeFrom> {
        let Text::Cache { cache, .. } = self else { return None };
        let checkpoint = cache.checkpoint()?;
        let generations = &cache.meta().generations;
        let lens = cache.lens_of(generations.len().checked_sub(1)?);
        let held: u64 = lens.iter().map(|&l| u64::from(l)).sum();
        let held_start = (generations.len() == 1).then(|| checkpoint.server_end.saturating_sub(held));
        crate::device::ResumeFrom::from_checkpoint(checkpoint, held_start).map(|r| r.with_held_lines(lens.len()))
    }

    /// Files a reader held open when they were dropped go now.
    fn retry_removals(&mut self) {
        if let Text::Cache { cache, .. } = self {
            cache.retry_removals();
        }
    }
}

/// One file (or Remote Command) followed on a Device.
pub struct LiveFile {
    /// Its name in the Log Space (`app.log`, `app 2.log`).
    pub name: String,
    /// The Device it is on.
    pub device: String,
    pub what: Follow,
    handle: SourceHandle,
    pub status: SourceStatus,
    text: Text,
    /// Its Remote Cache could not be written: it reads no further, and the
    /// lines it has stay shown (decision 8). The notice said once.
    cache_error: Option<String>,
    notice: Option<String>,
    /// Lines taken in after the last Checkpoint: a source that reads on
    /// from it sends them again, so they go when the file sleeps.
    since_checkpoint: usize,
    /// Its Log Space is Dormant (decision 4): no source, no Line Index; the
    /// lines stay in its Remote Cache.
    asleep: bool,
    options: IndexOptions,
    /// The Arrival Times of its lines, when it is a Local Live File whose
    /// lines have no time of their own (read by `options`, so a Line Index
    /// built again keeps them).
    arrival: Arc<log_core::index::arrival::ArrivalTable>,
    /// Its own Log Format (by its name's glob; None: Auto-detect), and the
    /// id of the one its lines are read with now (its own, or its Log
    /// Space's when that has several files).
    own: Option<log_core::log_format::LogFormat>,
    reads: Option<String>,
    pub parsed: ParsedFile,
    /// Breaks drawn above lines (by position in the file), with their text.
    pub breaks: BTreeMap<usize, String>,
    /// Lines asked of the source: the Live Window, or more after Load more.
    pub window: usize,
    /// Older lines are on the Device and not held.
    older_left: bool,
    earlier: Option<EarlierFile>,
    /// Where the lines of each earlier Generation held, read from a Rotated
    /// File, end (by position in the file), with the name of that file: the
    /// lines above the position, up to the one before it, came from it.
    generations: BTreeMap<usize, String>,
    cleared: Option<(String, usize)>,
    /// Load more: the lines held when it started, and how many it reads.
    loading: Option<(usize, usize)>,
    pub lost: Option<Lost>,
    /// What came while Paused, applied on Resume.
    pending: VecDeque<SourceEvent>,
    /// New lines in `pending`.
    pub waiting: usize,
    /// The place of the first line held among every line this file ever
    /// held: it only grows, so lines that come later can be told apart
    /// after older ones were dropped, read back or cleared.
    first: i64,
    /// The user was asked to sign in to its Device (password, host key) and
    /// the file waits for the answer; cleared when it reconnects.
    pub asked: bool,
    /// Sign-ins asked since it last read: it stops asking after a few.
    asks: u8,
    /// The new lines (each `Append`, not the last lines read when it
    /// opened, nor older ones read back) whose LEVEL is ERROR or above
    /// (ERROR, FATAL and what reads as them: CRITICAL, syslog `crit`), since
    /// it was followed. Only grows: a tab counts from where it was last
    /// shown (`live::new_errors`).
    pub errors: u64,
    /// Edit… made it another file (another path or Device) since the last
    /// build: the rows of that build at its place are the other file's lines.
    swapped: bool,
    /// Who it is, for as long as it is followed here: never the same for two
    /// files (a file Edit… swaps in gets its own). With [`Self::first`] it
    /// makes each row's key in the Main View ([`crate::space::Space::row_key`]).
    uid: u64,
    /// A Browser Console tab: where its source says the tab's latest URL, and
    /// the one the Log Space kept as `last_url` ([`BrowserLink`]).
    pub browser: Option<BrowserLink>,
    /// A Logcat of apps: the running processes of those apps as its source
    /// last said them (`SourceEvent::Processes`: pid and full process name,
    /// sorted by pid). Kept for Sources and the `pid` cell's tooltip, never
    /// written into a line (ADR-0007). Empty for any other source, and while
    /// the source is lost or ended.
    pub processes: Vec<(u32, String)>,
    /// A Log Terminal: where to type into it and read its state for the
    /// panel (`live::terminal`). None for any other source.
    pub terminal: Option<log_core::terminal::TerminalLink>,
}

/// What a Live file that follows a tab of a Device Browser keeps beside its
/// source: the latest URL of the tab, to keep as `last_url` of its
/// `SourceSpec::BrowserTab` (it finds its tab again by it).
#[derive(Clone, Debug)]
pub struct BrowserLink {
    pub latest: log_core::live::LatestUrl,
    /// The `last_url` the Log Space has kept for it now.
    pub saved: String,
}

fn joined(lines: &[String]) -> Vec<u8> {
    let mut b = Vec::with_capacity(lines.iter().map(|l| l.len() + 1).sum());
    for l in lines {
        b.extend_from_slice(l.as_bytes());
        b.push(b'\n');
    }
    b
}

/// The next [`LiveFile::uid`].
static NEXT_UID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl LiveFile {
    pub fn new(name: String, device: String, what: Follow, handle: SourceHandle, options: IndexOptions, window: usize) -> Self {
        let arrival = Arc::new(log_core::index::arrival::ArrivalTable::new());
        let options = IndexOptions { arrival: Some(arrival.clone()), ..options };
        let text = Text::Memory(Arc::new(BytesSource::new(Vec::new())));
        let parsed = Self::index(text.source(), &options);
        LiveFile {
            name,
            device,
            what,
            handle,
            status: SourceStatus::Connecting,
            text,
            cache_error: None,
            notice: None,
            since_checkpoint: 0,
            asleep: false,
            options,
            arrival,
            own: None,
            reads: None,
            parsed,
            breaks: BTreeMap::new(),
            window,
            older_left: false,
            earlier: None,
            generations: BTreeMap::new(),
            cleared: None,
            loading: None,
            lost: None,
            pending: VecDeque::new(),
            waiting: 0,
            first: 0,
            asked: false,
            asks: 0,
            errors: 0,
            swapped: false,
            uid: NEXT_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            browser: None,
            processes: Vec::new(),
            terminal: None,
        }
    }

    /// It is a Log Terminal's output, typed into through `link`.
    pub fn with_terminal(mut self, link: log_core::terminal::TerminalLink) -> Self {
        self.terminal = Some(link);
        self
    }

    /// Keeps its lines on disk in the Remote Cache in `dir` (a Remote File or
    /// a Remote Command), a segment every `segment_lines` lines. A cache that
    /// cannot be opened stops it reading, with a notice (decision 8).
    pub fn with_cache(mut self, dir: &std::path::Path, target: log_core::remote::cache::CacheTarget, server_id: &str, segment_lines: usize) -> Self {
        let opened = RemoteCache::open(dir, server_id, target, segment_lines.max(1)).and_then(|mut cache| {
            // Nothing of an earlier read is shown again: what it held goes.
            if cache.lines() > 0 {
                cache.clear()?;
            }
            let (chain, segs) = Text::chain_of(&cache)?;
            Ok(Text::Cache { cache, chain, segs })
        });
        match opened {
            Ok(text) => {
                self.text = text;
                self.parsed = Self::index(self.text.source(), &self.options);
            }
            Err(e) => self.cache_failed(&e),
        }
        self
    }

    /// Whether its lines are kept in a Remote Cache on disk.
    pub fn cached(&self) -> bool {
        matches!(self.text, Text::Cache { .. })
    }

    /// The folder of its Remote Cache.
    pub fn cache_dir(&self) -> Option<PathBuf> {
        match &self.text {
            Text::Cache { cache, .. } => Some(cache.dir().to_path_buf()),
            Text::Memory(_) => None,
        }
    }

    /// It leaves its Log Space (removed, or Edit… made it another file): its
    /// Remote Cache is closed and its folder removed (decision 3).
    pub fn forget_cache(self) {
        let Some(dir) = self.cache_dir() else { return };
        // Closed first: its lock goes with it.
        drop(self);
        if let Err(e) = log_core::remote::cache::remove(&dir) {
            log::warn!("Remote Cache not removed: {} ({e})", dir.display());
        }
    }

    /// Its Remote Cache could not be written: it stops reading for good, its
    /// lines stay shown, and the notice is said once (decision 8).
    fn cache_failed(&mut self, e: &std::io::Error) {
        if self.cache_error.is_some() {
            return;
        }
        let text = format!("{} is not read any further: could not write its Remote Cache ({e})", self.name);
        log::warn!("live file {} on {}: {text}", self.name, self.device);
        self.send(SourceCommand::Close);
        self.status = SourceStatus::Error(text.clone());
        self.pending.clear();
        self.waiting = 0;
        self.loading = None;
        self.notice = Some(text.clone());
        self.cache_error = Some(text);
    }

    /// A tab of a Device Browser: `latest` says its URL as the source sees it, `saved` is its `last_url` kept now.
    pub fn with_browser(mut self, latest: log_core::live::LatestUrl, saved: String) -> Self {
        self.browser = Some(BrowserLink { latest, saved });
        self
    }

    /// The Device wants the user (a password, a key's passphrase, a host key
    /// to trust, a one-time code) before this file can read.
    pub fn needs_sign_in(&self) -> bool {
        match &self.status {
            SourceStatus::NeedsSecret | SourceStatus::AuthFailed | SourceStatus::SignInRequired(_) => true,
            SourceStatus::Error(e) => e.contains("Host key not trusted"),
            _ => false,
        }
    }

    /// Its Device is signed in: try again now, and ask again if that fails.
    pub fn reconnect(&mut self) {
        self.asked = false;
        self.send(SourceCommand::Reconnect);
    }

    /// Its own Log Format, which `options` reads with.
    pub fn with_own(mut self, own: Option<log_core::log_format::LogFormat>) -> Self {
        self.reads = own.as_ref().map(|f| f.id.clone());
        self.own = own;
        self
    }

    /// What its own Log Format is looked up by: the file's name (or a
    /// command's), the way `with_own` was given it.
    pub fn format_key(&self) -> String {
        match &self.what {
            Follow::File(p) => key_of_path(p),
            Follow::Command(c) => super::command_name(c),
            // One key for every browser source: a Log Format chosen for one is for all.
            Follow::Tab(_) | Follow::UrlPattern(_) => BROWSER_KEY.to_string(),
            Follow::Logcat(_) => LOGCAT_KEY.to_string(),
            Follow::Terminal => TERMINAL_KEY.to_string(),
        }
    }

    /// Its own Log Format is now `own`; the Log Space's `apply_format` reads it again with it when that applies.
    pub fn set_own(&mut self, own: Option<log_core::log_format::LogFormat>) {
        self.own = own;
    }

    /// Reads its lines with `format` from now on (those held are read
    /// again). Returns whether that changed anything.
    fn read_with(&mut self, format: Option<&log_core::log_format::LogFormat>) -> bool {
        let id = format.map(|f| f.id.clone());
        if id == self.reads {
            return false;
        }
        self.reads = id;
        self.options = IndexOptions { arrival: Some(self.arrival.clone()), ..crate::formats::options_of(format) };
        self.parsed = Self::index(self.text.source(), &self.options);
        true
    }

    fn index(source: Arc<dyn Bytes>, options: &IndexOptions) -> ParsedFile {
        match IndexedFile::index_now(source, options.clone()) {
            Ok(f) => ParsedFile::from_indexed(f),
            Err(e) => ParsedFile::failed(e.to_string()),
        }
    }

    /// `prod-2:/var/log/api/app.log`, or `prod-2$ kubectl logs -f worker`.
    pub fn label(&self) -> String {
        match &self.what {
            Follow::File(p) => format!("{}:{p}", self.device),
            Follow::Command(c) => format!("{}$ {c}", self.device),
            Follow::Tab(url) => format!("{} › {}", self.device, crate::device::browser_url::host_path(url)),
            Follow::UrlPattern(p) => format!("{} › {}", self.device, crate::device::browser_url::pattern_text(p)),
            Follow::Logcat(spec) => spec.name(&self.device),
            Follow::Terminal => "Terminal".to_string(),
        }
    }

    /// [`Self::label`] as shown: files of this computer say its word ("This PC:…").
    fn shown_label(&self) -> String {
        crate::os_words::shown_source_here(&self.label())
    }

    /// Where it is, as Clock Offsets are kept: its Device's name, or
    /// `os_words::LOCAL_DEVICE` for a file on this computer (its `device` already).
    pub fn place(&self) -> &str {
        &self.device
    }

    /// It has no file to read older lines from: a Remote Command or a Browser
    /// Console source (no Load more, nothing to Download).
    pub fn is_command(&self) -> bool {
        self.what.is_stream()
    }

    /// What its status says: "Waiting for a tab" for a Browser Console with
    /// no tab to read, "Waiting for ~/app/logs/flutter.log" for a file of this
    /// computer that is not there yet, "This file is UTF-16" with how to write
    /// it as UTF-8 for a UTF-16 file, else [`SourceStatus::label`].
    pub fn status_label(&self) -> String {
        match (&self.status, &self.what) {
            (SourceStatus::WaitingForFile, what) if what.is_browser() => "Waiting for a tab".to_string(),
            (SourceStatus::WaitingForFile, Follow::File(path)) if self.device == crate::os_words::LOCAL_DEVICE => crate::program_log::waiting_text(&crate::picker::tilde(std::path::Path::new(path))),
            (SourceStatus::Utf16, _) => log_core::index::encoding::utf16_message(),
            (s, _) => s.label(),
        }
    }

    pub fn held(&self) -> usize {
        // Asleep, its Line Index is let go: its Remote Cache counts them.
        if self.asleep { self.text.line_count() } else { self.parsed.len() }
    }

    /// Its lines have no time of their own, so each shows the time the app
    /// read it (Arrival Time).
    pub fn arrival_time(&self) -> bool {
        self.arrival.is_arrival()
    }

    /// The bytes of the lines held in memory: none when they are in its
    /// Remote Cache on disk (rule 43), only a Local Live File's.
    pub fn held_bytes(&self) -> u64 {
        self.text.memory_bytes()
    }

    /// How many of the lines `from..` held have a LEVEL of ERROR or above.
    fn errors_from(&self, from: usize) -> u64 {
        let Some(indexed) = self.parsed.indexed.as_ref() else { return 0 };
        (from..indexed.len()).filter(|&n| indexed.meta(n).is_some_and(|m| matches!(m.level(), log_core::model::LogLevel::Error | log_core::model::LogLevel::Fatal))).count() as u64
    }

    /// The place the next line will have among every line this file held.
    pub fn next_seq(&self) -> i64 {
        self.first + self.held() as i64
    }

    /// The lines held, as they were written.
    pub fn bytes(&self) -> Vec<u8> {
        let source = self.text.source();
        let n = source.len().unwrap_or(0) as usize;
        source.read_range(0, n).unwrap_or_default()
    }

    /// [`Self::bytes`], to read later on another thread: the lines held now
    /// (the length is taken here), read when it is called.
    pub fn bytes_later(&self) -> impl FnOnce() -> Vec<u8> + Send + use<> {
        let source = self.text.source();
        let n = source.len().unwrap_or(0) as usize;
        move || source.read_range(0, n).unwrap_or_default()
    }

    /// Writes the lines held now to a file, later on another thread (Save
    /// output, decision 9): a Remote Cache's segments are copied from disk
    /// as they stand now, a segment from after the lines that left the Live
    /// Window; text in memory is written as it is.
    pub fn write_later(&self) -> impl FnOnce(&std::path::Path) -> std::io::Result<()> + Send + use<> {
        let segments: Option<Vec<(PathBuf, u64, u64)>> = match &self.text {
            Text::Cache { cache, .. } => Some(
                cache
                    .meta()
                    .generations
                    .iter()
                    .flat_map(|g| g.segments.iter().map(|s| (s.skip_bytes, s.bytes)))
                    .zip(cache.segment_paths())
                    .map(|((skip, bytes), (_, path))| (path, skip, bytes))
                    .collect(),
            ),
            Text::Memory(_) => None,
        };
        let read = self.bytes_later();
        move |to| match segments {
            Some(segments) => {
                use std::io::{Read as _, Seek as _};
                let mut out = std::io::BufWriter::new(std::fs::File::create(to)?);
                for (path, skip, bytes) in segments {
                    let mut seg = std::fs::File::open(&path)?;
                    seg.seek(std::io::SeekFrom::Start(skip))?;
                    std::io::copy(&mut seg.take(bytes.saturating_sub(skip)), &mut out)?;
                }
                std::io::Write::flush(&mut out)
            }
            None => std::fs::write(to, read()),
        }
    }

    pub fn send(&self, c: SourceCommand) {
        self.handle.send(c);
    }

    /// The name of the file the oldest line held came from: the Rotated File
    /// of the earliest Generation read above, else the file followed.
    pub fn top_file(&self) -> &str {
        self.generations.values().next().map_or(self.name.as_str(), String::as_str)
    }

    /// Load more can read older lines of it: of the file followed, or of
    /// its Rotated Files.
    fn more_on_device(&self) -> bool {
        self.older_left || self.earlier.is_some()
    }

    /// What the Break above the oldest line says.
    pub fn top(&self, limits: &Limits) -> Top {
        if let Some((at, freed)) = &self.cleared {
            return Top::Cleared { at: at.clone(), freed: *freed };
        }
        if let Some((from, want)) = self.loading {
            return Top::Loading { want, got: self.held().saturating_sub(from) };
        }
        if self.held() >= limits.full {
            return Top::Limit;
        }
        if !self.older_left {
            return match &self.earlier {
                Some(e) => Top::Generation { top: self.top_file().to_string(), next: e.clone() },
                None => Top::Start,
            };
        }
        if self.window > limits.window { Top::Extended } else { Top::Left }
    }

    /// Lines at the end. Returns whether the rows before them changed too
    /// (the last line was cut without its line break and read again).
    fn push(&mut self, lines: &[String], lens: &[u32]) -> bool {
        if lines.is_empty() {
            return false;
        }
        if let Err(e) = self.text.append(lines, lens) {
            self.cache_failed(&e);
            return false;
        }
        let Some(indexed) = self.parsed.indexed.clone() else { return true };
        loop {
            match indexed.extend() {
                Ok(Extended::Appended { more: true, .. }) => continue,
                Ok(Extended::Appended { replaced_last, .. }) => return replaced_last,
                Ok(Extended::Same) => return false,
                _ => {
                    self.parsed = Self::index(self.text.source(), &self.options);
                    return true;
                }
            }
        }
    }

    /// Makes `change` to what is held, read again; the Breaks move by `by`
    /// lines. A Remote Cache that cannot be written leaves what is held as
    /// it was, and the file reads no further.
    fn set(&mut self, change: Change<'_>, by: isize) {
        let end = self.next_seq();
        let old = match self.text.change(change) {
            Ok(old) => old,
            Err(e) => {
                self.cache_failed(&e);
                return;
            }
        };
        // The Arrival Times follow their lines before the Line Index is built again.
        self.arrival.reframe(by, self.text.line_count());
        self.parsed = Self::index(self.text.source(), &self.options);
        // The old Line Index's files are let go before the dropped ones are
        // removed (Windows does not remove a file held open).
        if let Some(old) = old {
            old.release();
        }
        self.text.retry_removals();
        // Nothing held (cleared, read again from scratch): the next line comes after every earlier one.
        self.first = if self.held() == 0 { end } else { self.first - by as i64 };
        self.breaks = std::mem::take(&mut self.breaks)
            .into_iter()
            .filter_map(|(pos, t)| {
                let p = pos as isize + by;
                (p >= 0).then_some((p as usize, t))
            })
            .collect();
        // A Generation none of whose lines is held any more is gone.
        self.generations = std::mem::take(&mut self.generations)
            .into_iter()
            .filter_map(|(pos, name)| {
                let p = pos as isize + by;
                (p > 0).then_some((p as usize, name))
            })
            .collect();
    }

    /// Older lines above everything held (`earlier`: they start an earlier
    /// Generation, from that Rotated File).
    fn prepend(&mut self, lines: &[String], lens: &[u32], earlier: Option<&str>) {
        self.set(Change::Prepend { lines, lens, earlier }, lines.len() as isize);
    }

    /// Lets the oldest `k` lines go.
    fn drop_oldest(&mut self, k: usize) {
        self.set(Change::DropTop(k), -(k as isize));
        self.older_left = true;
    }

    /// Reads on a new source from scratch: what is held goes.
    fn restart(&mut self, handle: SourceHandle, window: usize) {
        self.send(SourceCommand::Close);
        self.handle = handle;
        self.set(Change::Clear, 0);
        self.arrival.new_generation();
        self.breaks.clear();
        self.generations.clear();
        self.window = window;
        self.older_left = false;
        self.loading = None;
        self.cleared = None;
        self.earlier = None;
        self.lost = None;
        self.processes.clear();
        self.pending.clear();
        self.waiting = 0;
    }

    /// Applies one event. Returns whether rows other than new ones at the
    /// end changed (the space is built again). Nothing it says goes to the
    /// toast (reactive-overlay-close 04): a Problem shows in the view.
    fn apply(&mut self, ev: SourceEvent, _limits: &Limits) -> bool {
        // Its Remote Cache could not be written: nothing more is taken in.
        if self.cache_error.is_some() {
            return false;
        }
        // A new Generation decides again whether its lines take Arrival
        // Time, and its lines go to a new Generation of the Remote Cache.
        let starts_generation = match &ev {
            SourceEvent::Break { kind } => kind.starts_generation(),
            // A command of a Log Terminal starts a Run.
            SourceEvent::Marker { starts_generation, .. } => *starts_generation,
            _ => false,
        };
        if starts_generation {
            self.arrival.new_generation();
            if let Err(e) = self.text.begin_generation() {
                self.cache_failed(&e);
                return false;
            }
        }
        match ev {
            // A Break in its own words: where a command of a Log Terminal starts or ends.
            SourceEvent::Marker { text, .. } => {
                self.breaks
                    .entry(self.held())
                    .and_modify(|t| {
                        t.push_str(" · ");
                        t.push_str(&text);
                    })
                    .or_insert(text);
                false
            }
            SourceEvent::Tail { lines, bytes, .. } => {
                self.since_checkpoint += lines.len();
                self.push(&lines, &bytes)
            }
            SourceEvent::Append { lines, bytes, arrival_ms, .. } => {
                let from = self.held();
                // Before the lines are indexed, which read their times from it.
                self.arrival.batch(from, &lines, arrival_ms, self.options.format.as_deref());
                self.since_checkpoint += lines.len();
                let structural = self.push(&lines, &bytes);
                self.errors += self.errors_from(from);
                structural
            }
            SourceEvent::Backfill { lines, bytes, .. } => {
                if self.cleared.is_some() {
                    return false;
                }
                let n = lines.len();
                self.prepend(&lines, &bytes, None);
                // A batch shorter than asked for reached the file's first line.
                let asked = self.window.saturating_sub(self.held() - n).min(log_core::live::remote::BACKFILL_BATCH);
                if n < asked {
                    self.older_left = false;
                    self.loading = None;
                } else if self.held() >= self.window {
                    self.older_left = true;
                }
                if let Some((from, want)) = self.loading {
                    if self.held() >= from + want {
                        self.loading = None;
                    }
                }
                true
            }
            SourceEvent::Earlier { start, lines, bytes, reached_start, .. } => {
                if self.cleared.is_some() {
                    return false;
                }
                let n = lines.len();
                // The lines below these came from the file of the oldest
                // line held until now, not always the file followed.
                let below = self.top_file().to_string();
                self.prepend(&lines, &bytes, start.as_ref().map(|s| s.name.as_str()));
                if let Some(s) = start {
                    self.breaks.insert(n, format!("{} · {} ends here; the lines below are {below}", self.shown_label(), s.name));
                    self.generations.insert(n, s.name);
                }
                // Load more reads the rest of a Rotated File read in part.
                self.older_left = !reached_start;
                if let Some((from, want)) = self.loading {
                    if self.held() >= from + want {
                        self.loading = None;
                    }
                }
                true
            }
            SourceEvent::EarlierAvailable(f) => {
                self.earlier = f;
                // Told after each Rotated File read: this Load more is over.
                self.loading = None;
                false
            }
            SourceEvent::Break { kind } => match kind {
                BreakKind::LeftWindow | BreakKind::Skipped(_) => {
                    self.older_left = true;
                    false
                }
                BreakKind::Disconnected | BreakKind::Reconnected | BreakKind::Resumed(_) | BreakKind::Cleared => false,
                kind => {
                    let text = match kind {
                        BreakKind::Exited(Some(code)) => format!("{} · exited with code {code} at {}", self.shown_label(), now()),
                        k if k.starts_generation() => format!("{} · {} {} — this is line 1 of the new {}", self.shown_label(), k.label(), now(), self.name),
                        k => format!("{} · {} {}", self.shown_label(), k.label(), now()),
                    };
                    self.breaks.insert(self.held(), text);
                    false
                }
            },
            // Edit… changed what a Logcat reads: a Break says what it reads now, and the
            // lines after it are read with the Log Format of its (new) layout.
            SourceEvent::CommandChanged { .. } => {
                if let Follow::Logcat(spec) = &self.what {
                    let text = format!("{} · {}", self.shown_label(), spec.now_reads());
                    self.breaks.entry(self.held()).and_modify(|t| {
                        t.push_str(" · ");
                        t.push_str(&text);
                    }).or_insert(text);
                    let lib = crate::formats::library();
                    self.own = super::own_format(&lib, &self.what, LOGCAT_KEY);
                }
                // Its lines take Arrival Time, or not, by what the new layout carries.
                self.arrival.new_generation();
                false
            }
            SourceEvent::Navigated { url } => {
                let text = format!("{} · navigated to {url} {}", self.shown_label(), now());
                self.breaks.insert(self.held(), text);
                false
            }
            SourceEvent::Status(s) => {
                match &s {
                    SourceStatus::Reconnecting => {
                        if self.lost.is_none() {
                            log::warn!("live connection lost: {} (Device {}): reconnecting", self.name, self.device);
                        }
                        let tries = self.lost.as_ref().map_or(1, |l| l.tries + 1);
                        let at = self.lost.as_ref().map_or_else(now, |l| l.at.clone());
                        let why = self.lost.as_ref().and_then(|l| l.why.clone());
                        self.lost = Some(Lost { at, tries, next: Instant::now() + backoff(tries), why });
                    }
                    SourceStatus::Live => {
                        self.asks = 0;
                        if self.lost.is_none() && !matches!(self.status, SourceStatus::Live) {
                            log::info!("device {}: connected (live file {})", self.device, self.name);
                        }
                        if let Some(l) = self.lost.take() {
                            log::info!("live file {} on {}: reconnected after {} tries", self.name, self.device, l.tries);
                            // A Logcat whose lines have no date cannot read on from the time of its last line.
                            let went_on = match &self.what {
                                Follow::Logcat(spec) if !log_core::adb::advanced::LogcatShape::of(&spec.advanced).date => "it reads from now on: lines in between may be missing",
                                _ => "it read on where it stopped",
                            };
                            self.breaks.insert(self.held(), format!("{} · connection lost {} — back {}; {went_on}", crate::os_words::shown_device_here(&self.device), l.at, now()));
                        }
                    }
                    _ => {}
                }
                // The processes it listed are no longer known once it has ended.
                if matches!(s, SourceStatus::Disconnected | SourceStatus::Gone | SourceStatus::Exited(_) | SourceStatus::Error(_)) {
                    self.processes.clear();
                }
                self.status = s;
                false
            }
            // Not rows: Sources and the `pid` cell's tooltip read it (the Info is made again).
            SourceEvent::Processes(list) => {
                self.processes = list;
                false
            }
            SourceEvent::Problem(p) => {
                self.problem(p);
                false
            }
            // Where the file on the Device stood after the lines taken in:
            // a Dormant Tab reads on from there (decision 5).
            SourceEvent::Checkpoint { generation, inode, server_end, head_hash, tail_hash } => {
                let checkpoint = Checkpoint { generation, inode, server_end, head_hash: Some(head_hash), tail_hash: Some(tail_hash) };
                match self.text.set_checkpoint(checkpoint) {
                    Ok(()) => self.since_checkpoint = 0,
                    Err(e) => self.cache_failed(&e),
                }
                false
            }
            _ => false,
        }
    }

    /// What went wrong that the status does not say. While the connection is
    /// lost it is why the last try failed, said in the lost strip; else a
    /// Break where it happened, kept with the lines.
    fn problem(&mut self, p: String) {
        if let Some(l) = &mut self.lost {
            if l.why.as_deref() != Some(p.as_str()) {
                log::warn!("live file {} on {}: {p}", self.name, self.device);
            }
            l.why = Some(p);
            return;
        }
        log::warn!("live file {} on {}: {p}", self.name, self.device);
        let text = format!("{} · {p} {}", self.shown_label(), now());
        self.breaks
            .entry(self.held())
            .and_modify(|t| {
                t.push_str(" · ");
                t.push_str(&p);
            })
            .or_insert(text);
    }

    /// Its Log Space goes Dormant (decision 4): its source closes and what
    /// it sent is dropped, the lines after the last Checkpoint go from the
    /// bottom of its Remote Cache (the next source sends them again), and
    /// its Line Index is let go. Its Remote Cache, Breaks and places stay.
    fn sleep(&mut self) {
        self.send(SourceCommand::Close);
        while self.handle.events.try_recv().is_ok() {}
        self.pending.clear();
        self.waiting = 0;
        self.loading = None;
        self.lost = None;
        self.asked = false;
        let held = self.held();
        // A Log Terminal sends no Checkpoint: nothing it sent is sent again.
        let k = if self.what == Follow::Terminal { 0 } else { self.since_checkpoint.min(held) };
        if k > 0 {
            match self.text.drop_bottom(k) {
                Ok(()) => {
                    // A Break below the lines dropped stays at the end.
                    let end = held - k;
                    self.breaks = std::mem::take(&mut self.breaks).into_iter().fold(BTreeMap::new(), |mut m, (pos, t)| {
                        m.entry(pos.min(end)).and_modify(|x: &mut String| {
                            x.push_str(" · ");
                            x.push_str(&t);
                        }).or_insert(t);
                        m
                    });
                    self.arrival.reframe(0, end);
                }
                Err(e) => self.cache_failed(&e),
            }
        }
        self.since_checkpoint = 0;
        self.asleep = true;
        self.parsed = ParsedFile::empty();
    }

    /// Where its new source reads on from, when its Log Space wakes: None
    /// when the file must be read again from scratch ([`Self::restart`]).
    pub fn resume_point(&self) -> Option<crate::device::ResumeFrom> {
        self.text.resume_point()
    }

    /// Its Log Space is chosen again: its lines are indexed again from its
    /// Remote Cache, and `handle` reads on (from the resume point given to
    /// it, or from scratch when `fresh`, what is kept going). `Err`: no
    /// source could be made; the lines kept still show.
    fn wake(&mut self, handle: Result<SourceHandle, String>, fresh: bool, window: usize) {
        match handle {
            Ok(h) if fresh => {
                // Asleep still: `restart` places the next line after every one held.
                self.restart(h, window);
                self.status = SourceStatus::Connecting;
            }
            Ok(h) => {
                self.handle = h;
                self.status = SourceStatus::Connecting;
            }
            Err(e) => self.status = SourceStatus::Error(e),
        }
        self.asleep = false;
        self.parsed = Self::index(self.text.source(), &self.options);
    }

    /// The Live Window holds: the oldest lines past it go (not after Load more).
    fn keep_window(&mut self, limits: &Limits) -> bool {
        if self.loading.is_some() || self.window > limits.window || (self.cleared.is_some() && self.what != Follow::Terminal) {
            return false;
        }
        // A Load more that read fewer lines than the Live Window still
        // keeps a whole Live Window.
        let (held, window) = (self.held(), self.window.max(limits.window));
        if held > window + window / 10 {
            let mut drop = held - window;
            // A Log Terminal drops its oldest Runs whole: to the next Run's
            // Break, unless the one that runs now is all that is left.
            if self.what == Follow::Terminal {
                drop = whole_runs(&self.breaks, drop, held);
            }
            self.drop_oldest(drop);
            return true;
        }
        false
    }
}

/// What a Clear took out of a Log Terminal's file `file`, to put back (⌘Z):
/// its lines as they were, with the Breaks and Generations among them.
#[derive(Clone, PartialEq)]
pub struct ClearedText {
    pub file: usize,
    pub bytes: Vec<u8>,
    pub breaks: BTreeMap<usize, String>,
    pub generations: BTreeMap<usize, String>,
}

/// How many of the oldest lines go so that only whole Runs of a Log Terminal
/// do: `want` lines at least, up to the next Break (where a Run starts),
/// and `want` when there is no Break after it that leaves something held.
fn whole_runs(breaks: &BTreeMap<usize, String>, want: usize, held: usize) -> usize {
    match breaks.range(want..held).next() {
        Some((&at, _)) if at > 0 => at,
        _ => want,
    }
}

/// What one pump did to the order the lines came in ([`LiveSpace::pump`]).
struct Note {
    /// The lines each file took at its end.
    fresh: Vec<usize>,
    /// Older lines a file read above what it held: `(file, from, to)`, the
    /// places among every line it held, `from..to`.
    front: Vec<(usize, i64, i64)>,
}

impl LiveFile {
    /// [`Self::apply`], noting for file `i` the lines it added at the end
    /// and the older ones it put above.
    fn apply_noted(&mut self, ev: SourceEvent, limits: &Limits, i: usize, note: &mut Note) -> bool {
        let (held, first) = (self.held(), self.first);
        let structural = self.apply(ev, limits);
        if self.first < first {
            // Older lines read above: their places are below the first held.
            note.front.push((i, self.first, first));
        } else if self.held() > held {
            note.fresh[i] += self.held() - held;
        }
        structural
    }
}

fn memchr_nl(b: &[u8]) -> Option<usize> {
    b.iter().position(|c| *c == b'\n')
}

/// Every file of one Live Log Space, and the space last built from them.
pub struct LiveSpace {
    pub name: String,
    pub files: Vec<LiveFile>,
    /// Paused since this time: what arrives waits.
    pub paused: Option<String>,
    pub limits: Limits,
    built: Option<Arc<Space>>,
    /// Each file's line count when `built` was made.
    had: Vec<usize>,
    /// Each file's `first` when `built` was made.
    built_first: Vec<i64>,
    /// The files removed since `built` was made (their place then), in order.
    removed: Vec<usize>,
    /// The rows must be built from scratch next time.
    rebuild: bool,
    /// Its own Log Format, kept (None: not set yet), and what it reads with
    /// now (ADR-0022): the file's own with one file, its own with several.
    pub format: Option<log_core::log_format::FormatChoice>,
    /// Each file's own Log Format in this Log Space, by `format_key()` (ADR-0029,
    /// Source File's Log Format): what the file reads with when Shown Alone.
    /// Kept with the Log Space (`SpaceEntry::live_file_formats`) and across
    /// reconnects. `apply_format` never reads it: the whole Log Space is read
    /// with `format` whatever it holds.
    pub source_formats: BTreeMap<String, log_core::log_format::FormatChoice>,
    reading: crate::space::Reading,
    /// Counts the changes made to it from outside a pump (and each build
    /// taken in): a build prepared before one of them is not taken in.
    pub version: u64,
    /// No tab reads it now (rule 44): its sources are Paused, so they read
    /// nothing, and read on from where they stopped when it reads again
    /// ([`Self::set_hidden`]). Not the user's Pause (`paused`).
    pub hidden: bool,
    /// The Clock Offset of each place, in milliseconds, by [`LiveFile::place`]
    /// (a Device's name, or `os_words::LOCAL_DEVICE` for the files on this computer).
    /// A place with no entry has 0. Set by the user in Sources, never by the
    /// app; kept with the Log Space (`SpaceEntry::clock_offsets`). Change it
    /// with [`Self::set_clock_offset`], which orders the rows again.
    pub clock_offsets: BTreeMap<String, i64>,
    /// "Giờ như trong file": the rows show and are ordered by the time in the
    /// file, whatever `clock_offsets` holds (which is kept, not cleared).
    pub raw_time: bool,
    /// How its rows are ordered (openspec `row-order`): Received (the
    /// default of a Live Log Space), Time or File. Read by every build
    /// ([`Plan`]); change it with [`Self::set_row_order`].
    pub order: RowOrder,
    /// The order the user listed the files in (their places in `files`, as
    /// `SpaceEntry::file_order` keeps it; empty or not each place once: as the
    /// files are held). File order follows it.
    listed: Vec<usize>,
    /// The order the lines came in, `(LiveFile::uid, place among every line
    /// the file held)` (the key of `Space::row_key`), whatever `order` is,
    /// so a switch back to Received finds it. Each pump that took lines adds
    /// them at the end, sorted by their own time ([`Space::sort_tick`]); the
    /// Live Window trim drops a file's lines that left; older lines read
    /// (Load more, an earlier Generation) go in front as one block. Kept for
    /// as long as the space is kept (a Dormant tab keeps it, closing the last
    /// tab drops it with the space).
    arrived: VecDeque<(u64, i64)>,
    /// The pumps that took new lines since the last build taken in. More
    /// than one and a build in Received is made from `arrived`, not by
    /// sorting all of those lines together.
    ticks: u32,
    /// A Dormant Tab's (decision 4): its files read nothing and hold no Line
    /// Index, their lines in their Remote Caches; chosen again, it wakes.
    pub dormant: bool,
}

/// The largest Clock Offset of a place, in milliseconds (±1 hour).
pub const CLOCK_OFFSET_MAX_MS: i64 = 3_600_000;
/// A Clock Offset is a multiple of this, in milliseconds.
pub const CLOCK_OFFSET_STEP_MS: i64 = 100;

/// A build of a Live Log Space made off the UI thread ([`LiveSpace::prepare`]),
/// to take in on it ([`LiveSpace::commit`]).
pub struct Prepared {
    pub space: Arc<Space>,
    had: Vec<usize>,
    first: Vec<i64>,
    version: u64,
    ticks: u32,
}

/// What a build of a Live Log Space is made from ([`LiveSpace::plan`]): cheap
/// to take while the space is locked; [`Plan::build`] makes the build with
/// the lock let go, so the UI thread does not wait on it.
pub struct Plan {
    /// The last build, to add the new lines to (None: built from scratch).
    base: Option<(Arc<Space>, Vec<usize>)>,
    name: String,
    files: Vec<SpaceFile>,
    reading: crate::space::Reading,
    /// What each file reads with when Shown Alone (Source File's Log Format, else its own).
    alone: Vec<Option<log_core::log_format::LogFormat>>,
    had: Vec<usize>,
    first: Vec<i64>,
    version: u64,
    /// How the rows are ordered ([`LiveSpace::order`]).
    order: RowOrder,
    /// The files as the user listed them ([`LiveSpace::listed`]), each place once.
    listed: Vec<usize>,
    /// The order the lines came in ([`LiveSpace::arrived`]) and each file's
    /// `uid`, to build in Received from scratch (taken only when there is no
    /// `base` to add to).
    arrived: Option<Vec<(u64, i64)>>,
    uids: Vec<u64>,
    ticks: u32,
}

/// The rows of the lines in `arrived`, each as (file, line in it): a line
/// whose file is no longer here, or that is not held, is left out.
fn arrival_rows(arrived: &[(u64, i64)], uids: &[u64], first: &[i64], held: &[usize]) -> Vec<u64> {
    let mut out = Vec::with_capacity(arrived.len());
    // Lines come in runs of one file: the last one found is tried first.
    let mut last = 0;
    for &(uid, seq) in arrived {
        let f = if uids.get(last) == Some(&uid) {
            last
        } else {
            match uids.iter().position(|u| *u == uid) {
                Some(f) => f,
                None => continue,
            }
        };
        last = f;
        let line = seq - first[f];
        if line >= 0 && (line as usize) < held[f] {
            out.push(pack(f, line as usize));
        }
    }
    out
}

impl Plan {
    /// The slow part of a build: new lines added to the last build, else the
    /// space built again from its files, in the order of `order`.
    pub fn build(self, buckets: usize, labels: usize) -> Prepared {
        let Plan { base, name, files, reading, alone, had, first, version, order, listed, arrived, uids, ticks } = self;
        let grown = base.as_ref().and_then(|(b, h)| match order {
            RowOrder::Time => b.appended(h),
            // A tick is sorted by its own time and goes after every row there is.
            RowOrder::Received => b.appended_in(h, RowOrder::Received),
            // Lines of a file go in the middle of the rows: built again.
            RowOrder::File | RowOrder::Auto => None,
        });
        let space = match (grown, order) {
            (Some(s), _) => s,
            (None, RowOrder::Time) => Space::of_read_with(name, files, reading, alone, buckets, labels),
            (None, RowOrder::Received) => {
                let rows: Vec<u64> = match (&base, arrived) {
                    (_, Some(a)) => arrival_rows(&a, &uids, &first, &had),
                    // Added to the last build, which could not take them: its rows, then this tick's.
                    (Some((b, h)), None) => (0..b.len()).filter_map(|n| b.place(n)).chain(Space::sort_tick(&files, h)).map(|(f, l)| pack(f, l)).collect(),
                    (None, None) => Vec::new(),
                };
                Space::of_arrival_with(name, files, ViewRows::Merged(rows.into()), reading, alone, buckets, labels)
            }
            (None, RowOrder::File | RowOrder::Auto) => {
                // One file after another, each in its own line order.
                let rows: Vec<u64> = listed.iter().flat_map(|&f| (0..had[f]).map(move |l| pack(f, l))).collect();
                Space::of_arrival_with(name, files, ViewRows::Merged(rows.into()), reading, alone, buckets, labels)
            }
        };
        Prepared { space: Arc::new(space), had, first, version, ticks }
    }
}

/// The most lines one pump takes from one file.
pub const LINES_PER_PUMP: usize = 20_000;

impl LiveSpace {
    pub fn new(name: String, limits: Limits) -> Self {
        LiveSpace { name, files: Vec::new(), paused: None, limits, built: None, had: Vec::new(), built_first: Vec::new(), removed: Vec::new(), rebuild: true, format: None, source_formats: BTreeMap::new(), reading: Default::default(), version: 0, hidden: false, clock_offsets: BTreeMap::new(), raw_time: false, order: RowOrder::Received, listed: Vec::new(), arrived: VecDeque::new(), ticks: 0, dormant: false }
    }

    /// Works out the Log Format its files are read with, from how many it
    /// has (ADR-0022), and reads again those whose format changed.
    pub fn apply_format(&mut self) {
        let lib = crate::formats::library();
        // Each file as it is Shown Alone (its Source File's Log Format, else its own): a Log Space
        // of one file reads it so, and one of several that has no Log Format yet takes the first
        // file's, so the columns it had stay. Once it has one, only that reads (a Source File's
        // Log Format is never used while the whole Log Space shows).
        let own: Vec<Option<&log_core::log_format::LogFormat>> = self.files.iter().map(|f| log_core::log_format::alone_format(&lib, self.source_formats.get(&f.format_key()), f.own.as_ref())).collect();
        let (applied, kept) = log_core::log_format::space_format(&lib, self.format.as_ref(), &own);
        let applied = applied.cloned();
        let mut changed = false;
        for f in &mut self.files {
            changed |= f.read_with(applied.as_ref());
        }
        self.format = kept.clone();
        let reading = crate::space::Reading::of(applied, kept);
        if changed || reading != self.reading {
            self.rebuild = true;
        }
        self.reading = reading;
    }

    /// The Source File's Log Format of the file `key` (its `format_key()`)
    /// is now `choice`. Returns whether that changed anything; the next
    /// build is made again then (what Shown Alone reads comes from it).
    #[allow(dead_code)] // for source-file-log-format 3.x/4.x/5.x
    pub fn set_source_format(&mut self, key: &str, choice: log_core::log_format::FormatChoice) -> bool {
        if self.source_formats.get(key) == Some(&choice) {
            return false;
        }
        self.source_formats.insert(key.to_string(), choice);
        self.rebuild = true;
        // A Log Space of one file reads it with this.
        self.apply_format();
        true
    }

    /// Every file's Source File's Log Format at once (an Undo puts back the
    /// map it replaced). Returns whether that changed anything.
    #[allow(dead_code)] // for source-file-log-format 3.x/4.x/5.x
    pub fn replace_source_formats(&mut self, formats: BTreeMap<String, log_core::log_format::FormatChoice>) -> bool {
        if self.source_formats == formats {
            return false;
        }
        self.source_formats = formats;
        self.rebuild = true;
        self.apply_format();
        true
    }

    /// What each file reads with when Shown Alone (ADR-0029): its Source File's
    /// Log Format, else its own (None: Auto-detect). Never what the whole Log
    /// Space reads with, which is `reading`.
    pub fn alone_formats(&self) -> Vec<Option<log_core::log_format::LogFormat>> {
        let lib = crate::formats::library();
        self.files.iter().map(|f| log_core::log_format::alone_format(&lib, self.source_formats.get(&f.format_key()), f.own.as_ref()).cloned()).collect()
    }

    /// The Source File's Log Format of the file at place `i` (None: it has none).
    #[allow(dead_code)] // for source-file-log-format 3.x/4.x/5.x
    pub fn source_format_of(&self, i: usize) -> Option<&log_core::log_format::FormatChoice> {
        self.files.get(i).and_then(|f| self.source_formats.get(&f.format_key()))
    }

    /// The id of the Log Format its files are read with now (None: Auto-detect).
    pub fn reading_format_id(&self) -> Option<String> {
        self.reading.format.as_ref().map(|f| f.id.clone())
    }

    /// Renames the space (`file` None) or one of its files; the next build shows it.
    pub fn rename(&mut self, file: Option<usize>, new: String) -> bool {
        match file {
            None => self.name = new,
            Some(i) => match self.files.get_mut(i) {
                Some(f) => f.name = new,
                None => return false,
            },
        }
        self.rebuild = true;
        true
    }

    /// The Clock Offset of `device` (a Device's name, or `os_words::LOCAL_DEVICE` for
    /// this computer's files) in milliseconds: 0 when none was set. What the
    /// user set, whether or not `raw_time` is on.
    pub fn clock_offset(&self, device: &str) -> i64 {
        self.clock_offsets.get(device).copied().unwrap_or(0)
    }

    /// Sets the Clock Offset of `device` to `ms` milliseconds, rounded to
    /// 100 ms and kept within ±1 hour; 0 takes the entry away. Rows are
    /// ordered by the adjusted time, so the next build is made from scratch
    /// (like a file added or removed) and one under way is not taken in
    /// ([`Self::version`]). Returns whether the offset changed.
    pub fn set_clock_offset(&mut self, device: &str, ms: i64) -> bool {
        let step = CLOCK_OFFSET_STEP_MS;
        let ms = ((ms as f64 / step as f64).round() as i64 * step).clamp(-CLOCK_OFFSET_MAX_MS, CLOCK_OFFSET_MAX_MS);
        if self.clock_offset(device) == ms {
            return false;
        }
        if ms == 0 {
            self.clock_offsets.remove(device);
        } else {
            self.clock_offsets.insert(device.to_string(), ms);
        }
        self.version += 1;
        // The offset orders the rows in Time only: elsewhere it is kept, not applied.
        self.rebuild |= self.order.is_time();
        true
    }

    /// Turns "Giờ như trong file" on or off: while on, rows show and are
    /// ordered by the time in the file and the offsets stay as set. Returns
    /// whether it changed.
    pub fn set_raw_time(&mut self, raw: bool) -> bool {
        if self.raw_time == raw {
            return false;
        }
        self.raw_time = raw;
        self.version += 1;
        self.rebuild |= self.order.is_time();
        true
    }

    /// Takes the offsets and the switch as kept with the Log Space (opening
    /// it again); no build is asked for, it has none yet.
    pub fn load_clock(&mut self, offsets: BTreeMap<String, i64>, raw: bool) {
        self.clock_offsets = offsets.into_iter().filter(|(_, ms)| *ms != 0).collect();
        self.raw_time = raw;
    }

    /// The Clock Offset in force for the rows of file `file` (its place in
    /// `files`), in milliseconds: its place's offset, or 0 while `raw_time`
    /// is on, or whatever the offset is when the Row Order is not Time (the
    /// offsets are kept, and apply again in Time). The TIMESTAMP cell of such
    /// a row shows the time in the file plus this, and `+1.20s` beside it
    /// when it is not 0. 0 for no such file.
    pub fn offset_for_row(&self, file: usize) -> i64 {
        match self.files.get(file) {
            Some(f) if self.order.is_time() && !self.raw_time => self.clock_offset(f.place()),
            _ => 0,
        }
    }

    /// The Row Order a Log Space opens with, as kept with it: a value that
    /// does not fit a Live Log Space (Auto) is the default, Received. Asks
    /// for no build: it has none yet.
    pub fn load_order(&mut self, order: RowOrder) {
        self.order = if order.allowed(true) { order } else { RowOrder::default_for(true) };
    }

    /// The same space with Row Order `order` (see [`Self::load_order`]).
    #[cfg(test)]
    #[must_use]
    pub fn with_order(mut self, order: RowOrder) -> Self {
        self.load_order(order);
        self
    }

    /// Orders the rows by `order` from now on: built from scratch next time
    /// (from the order the lines came in for Received), and a build under
    /// way is not taken in. Returns whether it changed: false for the same
    /// order, or one a Live Log Space cannot have (Auto).
    pub fn set_row_order(&mut self, order: RowOrder) -> bool {
        if self.order == order || !order.allowed(true) {
            return false;
        }
        self.order = order;
        self.version += 1;
        self.rebuild = true;
        true
    }

    /// The files are listed in the order `listed` (the places in `files` the user
    /// dragged them to; see [`LiveSpace::listed`]). Returns whether that changed
    /// how the rows are ordered: it asks for a build then, in File order.
    pub fn set_listed(&mut self, listed: Vec<usize>) -> bool {
        if self.listed == listed {
            return false;
        }
        self.listed = listed;
        if self.order == RowOrder::File {
            self.version += 1;
            self.rebuild = true;
        }
        true
    }

    /// Builds again from what it holds, whatever the Row Order (the order of the files changed).
    pub fn force_rebuild(&mut self) {
        self.version += 1;
        self.rebuild = true;
    }

    /// Forgets the lines of the file with `uid` in the order they came in.
    fn forget(&mut self, uid: u64) {
        self.arrived.retain(|&(u, _)| u != uid);
    }

    pub fn add(&mut self, f: LiveFile) {
        // A file joining a space no tab reads reads nothing either.
        if self.hidden {
            f.send(SourceCommand::Pause);
        }
        self.files.push(f);
        self.rebuild = true;
        self.apply_format();
    }

    /// No tab reads it any more (`hidden`), or one reads it again: its
    /// sources are Paused, or Resumed to read on from where they stopped
    /// (a Remote File from its offset on the Device, a Local Live File from
    /// the byte reached; a file rotated or cut meanwhile gives its Break).
    /// What they sent before is left in their channels for the next pump.
    /// The order the lines came in is kept meanwhile (a Dormant tab), and
    /// goes with the space when its last tab closes. Returns whether it changed.
    pub fn set_hidden(&mut self, hidden: bool) -> bool {
        if self.hidden == hidden {
            return false;
        }
        self.hidden = hidden;
        let c = if hidden { SourceCommand::Pause } else { SourceCommand::Resume };
        for f in &self.files {
            f.send(c.clone());
        }
        true
    }

    /// Whether everything its sources sent was taken in by a pump (while
    /// the user has it Paused, what waits for Resume counts as taken).
    pub fn drained(&self) -> bool {
        self.files.iter().all(|f| f.handle.events.is_empty() && (self.paused.is_some() || f.pending.is_empty()))
    }

    /// Whether it can go Dormant keeping its lines (decision 4): every file
    /// keeps them in a Remote Cache. A Local Live File, a Browser Console or
    /// a Logcat keeps its text in memory: such a Log Space goes Dormant as
    /// before, its lines let go.
    pub fn can_sleep(&self) -> bool {
        !self.files.is_empty() && self.files.iter().all(LiveFile::cached)
    }

    /// Goes Dormant ([`LiveFile::sleep`]): nothing is read and no Line Index
    /// or build is held; the lines stay in the Remote Caches.
    pub fn sleep(&mut self) {
        for f in &mut self.files {
            f.sleep();
        }
        self.dormant = true;
        self.hidden = false;
        self.built = None;
        self.had.clear();
        self.built_first.clear();
        self.removed.clear();
        self.rebuild = true;
        self.version += 1;
    }

    /// Chosen again after [`Self::sleep`]: each file is indexed again from
    /// its Remote Cache and reads on with the source `open` makes for it,
    /// given where it stopped (None: read it again from its Starting Time,
    /// what it kept going). A file whose Remote Cache failed reads nothing.
    pub fn wake(&mut self, mut open: impl FnMut(&LiveFile, Option<crate::device::ResumeFrom>) -> Result<SourceHandle, String>) {
        let window = self.limits.window;
        for f in &mut self.files {
            if f.cache_error.is_some() {
                f.asleep = false;
                f.parsed = LiveFile::index(f.text.source(), &f.options);
                continue;
            }
            let resume = f.resume_point();
            // A Log Terminal's lines are never read again from scratch: what it held stays.
            let fresh = resume.is_none() && f.what != Follow::Terminal;
            let handle = open(f, resume);
            if f.what == Follow::Terminal
                && let Some(link) = super::terminal::take_link()
            {
                f.terminal = Some(link);
            }
            f.wake(handle, fresh, window);
        }
        self.dormant = false;
        self.rebuild = true;
        self.version += 1;
    }

    /// What its files could not keep in their Remote Cache, each said once
    /// (decision 8).
    pub fn take_notices(&mut self) -> Vec<String> {
        self.files.iter_mut().filter_map(|f| f.notice.take()).collect()
    }

    /// The bytes of the lines its files hold in memory.
    pub fn held_bytes(&self) -> u64 {
        self.files.iter().map(LiveFile::held_bytes).sum()
    }

    /// Whether `what` on `device` is followed here already.
    pub fn follows(&self, device: &str, what: &Follow) -> bool {
        self.files.iter().any(|x| x.device == device && x.what == *what)
    }

    /// Files followed into this space (none followed here already, see
    /// [`Self::follows`]). Only when at least one joins does the space
    /// change: a build under way is not taken in, and a space of one file
    /// followed with `keep` takes that file's Log Format (ADR-0022), so its
    /// columns stay. Nothing joining (a file followed again) changes nothing.
    pub fn join(&mut self, files: Vec<LiveFile>, keep: bool) {
        if files.is_empty() {
            return;
        }
        self.version += 1;
        if keep && self.files.len() == 1 {
            self.format = None;
        }
        for f in files {
            self.add(f);
        }
    }

    /// Takes what the sources sent. Returns whether anything shown changed.
    /// The lines it takes are added, sorted by their own time, to the order
    /// the lines came in ([`Self::arrived`]).
    pub fn pump(&mut self) -> bool {
        if self.dormant {
            return false;
        }
        let mut changed = false;
        // A Logcat was edited: its own Log Format may have changed, so the files read again.
        let mut reformat = false;
        let limits = self.limits;
        // What this pump did to the order: new lines at the end of each file,
        // older lines read above, and the files whose oldest lines left.
        let mut note = Note { fresh: vec![0; self.files.len()], front: Vec::new() };
        let mut trimmed: Vec<usize> = Vec::new();
        for (i, f) in self.files.iter_mut().enumerate() {
            let mut taken = 0;
            // What waited while Paused first, in the order it came (Resume
            // leaves it to the pump, off the UI thread).
            if self.paused.is_none() {
                while let Some(ev) = f.pending.pop_front() {
                    reformat |= matches!(ev, SourceEvent::CommandChanged { .. });
                    let structural = f.apply_noted(ev, &limits, i, &mut note);
                    self.rebuild |= structural;
                    changed = true;
                }
            }
            while taken < LINES_PER_PUMP {
                let Ok(ev) = f.handle.events.try_recv() else { break };
                taken += match &ev {
                    SourceEvent::Append { lines, .. } | SourceEvent::Tail { lines, .. } => lines.len().max(1),
                    _ => 1,
                };
                // While Paused, lines wait; how the connection is shown at once.
                let now_too = matches!(ev, SourceEvent::Status(_) | SourceEvent::Problem(_) | SourceEvent::Processes(_));
                if self.paused.is_some() && !now_too {
                    if let SourceEvent::Append { lines, .. } = &ev {
                        f.waiting += lines.len();
                    }
                    f.pending.push_back(ev);
                    changed = true;
                    continue;
                }
                reformat |= matches!(ev, SourceEvent::CommandChanged { .. });
                let structural = f.apply_noted(ev, &limits, i, &mut note);
                self.rebuild |= structural;
                changed = true;
            }
            if f.keep_window(&limits) {
                self.rebuild = true;
                changed = true;
                trimmed.push(i);
            }
        }
        self.record(note, &trimmed);
        if reformat {
            self.apply_format();
            changed = true;
        }
        changed
    }

    /// Writes what a pump took in the order the lines came in: the lines of
    /// the files in `trimmed` that left the Live Window go, older lines read
    /// go in front as one block (in file order, an older Generation above),
    /// and the new lines of every file go at the end, sorted by their own time
    /// (no Clock Offset), then by file, then by line.
    fn record(&mut self, note: Note, trimmed: &[usize]) {
        if !trimmed.is_empty() {
            let cut: Vec<(u64, i64)> = trimmed.iter().map(|&i| (self.files[i].uid, self.files[i].first)).collect();
            self.arrived.retain(|&(uid, seq)| !cut.iter().any(|&(u, first)| u == uid && seq < first));
        }
        let mut front = note.front;
        if !front.is_empty() {
            // One block: file after file, each from its oldest line up.
            front.sort_unstable();
            let mut block: Vec<(u64, i64)> = Vec::new();
            for (i, from, to) in front {
                let f = &self.files[i];
                let (lo, hi) = (from.max(f.first), to.min(f.next_seq()));
                block.extend((lo..hi).map(|seq| (f.uid, seq)));
            }
            for e in block.into_iter().rev() {
                self.arrived.push_front(e);
            }
        }
        let fresh: Vec<usize> = self.files.iter().zip(&note.fresh).map(|(f, n)| (*n).min(f.held())).collect();
        if fresh.iter().any(|&n| n > 0) {
            let had: Vec<usize> = self.files.iter().zip(&fresh).map(|(f, n)| f.held() - n).collect();
            let files = self.space_files();
            for (i, line) in Space::sort_tick(&files, &had) {
                let f = &self.files[i];
                self.arrived.push_back((f.uid, f.first + line as i64));
            }
            self.ticks += 1;
        }
        let held: usize = self.files.iter().map(LiveFile::held).sum();
        if self.arrived.len() != held {
            self.repair_arrived();
        }
    }

    /// The files as a build reads them, but for what a row key and a Clock
    /// Offset add ([`Self::plan`]).
    fn space_files(&self) -> Vec<SpaceFile> {
        self.files.iter().map(|f| SpaceFile::read(f.name.clone(), PathBuf::from(f.label()), f.parsed.clone())).collect()
    }

    /// Makes `arrived` say every line held once, whatever went wrong: what is
    /// right in it stays in its order, the lines it misses come at the end.
    fn repair_arrived(&mut self) {
        log::warn!("live space {}: the order lines came in did not match the lines held ({} against {}); repaired", self.name, self.arrived.len(), self.files.iter().map(LiveFile::held).sum::<usize>());
        let mut seen: Vec<Vec<bool>> = self.files.iter().map(|f| vec![false; f.held()]).collect();
        let files = &self.files;
        self.arrived.retain(|&(uid, seq)| {
            let Some(i) = files.iter().position(|f| f.uid == uid) else { return false };
            let line = seq - files[i].first;
            if line < 0 || line as usize >= seen[i].len() || seen[i][line as usize] {
                return false;
            }
            seen[i][line as usize] = true;
            true
        });
        for (f, seen) in self.files.iter().zip(&seen) {
            for (line, _) in seen.iter().enumerate().filter(|(_, s)| !**s) {
                self.arrived.push_back((f.uid, f.first + line as i64));
            }
        }
        // Rows keep the place of a line, so the next build starts again.
        self.rebuild = true;
    }

    pub fn pause(&mut self) {
        if self.paused.is_none() {
            self.paused = Some(now());
        }
    }

    /// Resume: what waited is applied by the next pump, in the order it came.
    pub fn resume(&mut self) {
        self.paused = None;
        for f in &mut self.files {
            f.waiting = 0;
        }
    }

    /// New lines waiting while Paused, all files together.
    pub fn waiting(&self) -> usize {
        self.files.iter().map(|f| f.waiting).sum()
    }

    /// What [`Self::clear`] is about to take from the Log Terminals of this
    /// space, for [`Self::put_back`]: their lines, Breaks and Generations.
    pub fn text_to_keep(&self) -> Vec<ClearedText> {
        self.files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.what == Follow::Terminal && f.held() > 0)
            .map(|(file, f)| ClearedText { file, bytes: f.bytes(), breaks: f.breaks.clone(), generations: f.generations.clone() })
            .collect()
    }

    /// Puts back what a Clear took from the Log Terminals: their lines above
    /// those written since (a command that runs goes on), with the Breaks.
    /// Returns the lines put back. Their Arrival Times are not kept.
    pub fn put_back(&mut self, kept: &[ClearedText]) -> usize {
        let mut put = 0;
        for k in kept {
            let Some(f) = self.files.get_mut(k.file).filter(|f| f.what == Follow::Terminal) else { continue };
            let pieces: Vec<&[u8]> = k.bytes.split_inclusive(|b| *b == b'\n').collect();
            let lines: Vec<String> = pieces.iter().map(|p| String::from_utf8_lossy(p).trim_end_matches(['\n', '\r']).to_string()).collect();
            let lens: Vec<u32> = pieces.iter().map(|p| p.len() as u32).collect();
            if lines.is_empty() {
                continue;
            }
            f.prepend(&lines, &lens, None);
            // What was written since moved down with its Breaks; the old ones go above them.
            for (at, text) in &k.breaks {
                f.breaks.entry(*at).and_modify(|t| *t = format!("{text} · {t}")).or_insert_with(|| text.clone());
            }
            for (at, name) in &k.generations {
                f.generations.entry(*at).or_insert_with(|| name.clone());
            }
            f.cleared = None;
            put += lines.len();
        }
        if put > 0 {
            self.arrived.clear();
            self.rebuild = true;
        }
        put
    }

    /// Drops every line held (the files on the Device are unchanged): only
    /// new lines show from now on. Lines waiting while Paused stay. Returns
    /// the lines freed.
    pub fn clear(&mut self) -> usize {
        let at = now();
        let mut freed = 0;
        for f in &mut self.files {
            let n = f.held();
            freed += n;
            f.set(Change::Clear, 0);
            f.breaks.clear();
            f.generations.clear();
            f.cleared = Some((at.clone(), n));
            f.loading = None;
            f.older_left = false;
            f.send(SourceCommand::Clear);
        }
        // Nothing held: the order the lines came in starts again.
        self.arrived.clear();
        self.rebuild = true;
        freed
    }

    /// Load more: each Remote File reads `n` (the Load More Step when
    /// `None`) older lines, up to the Full Read Limit. Returns the files
    /// that read, and those at the Full Read Limit.
    pub fn load_more(&mut self, n: Option<usize>) -> (usize, usize) {
        let limits = self.limits;
        let (mut reading, mut at_limit) = (0, 0);
        for f in &mut self.files {
            if f.is_command() || f.cleared.is_some() || !f.more_on_device() || f.loading.is_some() {
                continue;
            }
            let held = f.held();
            if held >= limits.full {
                at_limit += 1;
                continue;
            }
            let target = (held + n.unwrap_or(limits.step)).min(limits.full);
            f.window = target;
            f.loading = Some((held, target - held));
            f.send(SourceCommand::SetWindow(target));
            reading += 1;
        }
        (reading, at_limit)
    }

    /// Whether Load more can read anything now.
    pub fn can_load_more(&self) -> bool {
        self.files.iter().any(|f| !f.is_command() && f.cleared.is_none() && f.more_on_device() && f.loading.is_none() && f.held() < self.limits.full)
    }

    /// Stops Load more, keeping the lines read so far.
    pub fn cancel_load(&mut self) {
        for f in &mut self.files {
            if f.loading.take().is_some() {
                f.window = f.held().max(self.limits.window);
                // The source reads no more older lines than it has now.
                f.send(SourceCommand::SetWindow(f.held()));
            }
        }
    }

    /// Back to Live Window: each file read past the Live Window starts again
    /// on a new source from `follow`, which reads its newest Live Window
    /// lines. (Its old source counts the lines it read as held: dropping
    /// them here would leave Load more nothing to read.)
    pub fn back_to_window(&mut self, mut follow: impl FnMut(&LiveFile) -> Option<SourceHandle>) {
        let limits = self.limits;
        let mut restarted = Vec::new();
        for f in &mut self.files {
            if f.window <= limits.window && f.loading.is_none() {
                continue;
            }
            if let Some(h) = follow(f) {
                f.restart(h, limits.window);
                restarted.push(f.uid);
                self.rebuild = true;
            }
        }
        for uid in restarted {
            self.forget(uid);
        }
    }

    /// Retry now: every file waiting to reconnect tries at once.
    pub fn retry(&mut self) {
        for f in &mut self.files {
            // A browser that cannot be used (not Chromium) waits for this too.
            if f.lost.is_some() || f.needs_sign_in() || (f.what.is_browser() && matches!(f.status, SourceStatus::Error(_))) {
                f.asks = 0;
                f.reconnect();
            }
        }
    }

    /// Files that need the user to sign in to their Device and have not
    /// asked yet: the Devices to ask (each once).
    pub fn take_sign_ins(&mut self) -> Vec<String> {
        let mut devices = Vec::new();
        for f in &mut self.files {
            if f.needs_sign_in() && !f.asked && f.asks < 3 {
                f.asked = true;
                f.asks += 1;
                if !devices.contains(&f.device) {
                    devices.push(f.device.clone());
                }
            }
        }
        devices
    }

    /// Files that asked for a sign-in to `device`, which is connected now: read again.
    pub fn signed_in(&mut self, device: &str) {
        for f in &mut self.files {
            if f.asked && f.device == device && f.needs_sign_in() {
                f.reconnect();
            }
        }
    }

    /// Stops following file `i` and takes it out (never the last file);
    /// its name, for what the app says.
    pub fn remove(&mut self, i: usize) -> Option<String> {
        if self.files.len() < 2 || i >= self.files.len() {
            return None;
        }
        let f = self.files.remove(i);
        f.send(SourceCommand::Close);
        self.forget(f.uid);
        // Its Source File's Log Format goes, unless a file of the same name stays.
        let key = f.format_key();
        if !self.files.iter().any(|x| x.format_key() == key) {
            self.source_formats.remove(&key);
        }
        self.removed.push(i);
        self.rebuild = true;
        self.apply_format();
        let name = f.name.clone();
        // Out of the Log Space: its Remote Cache goes.
        f.forget_cache();
        Some(name)
    }

    /// Edit… changed only the Starting Time of file `i`: it is the same
    /// file, read again from scratch on `handle` (the lines it held go; a
    /// Bookmark keeps them as no longer held). `false`: no such file.
    pub fn reread(&mut self, i: usize, handle: SourceHandle) -> bool {
        let window = self.limits.window;
        let Some(f) = self.files.get_mut(i) else { return false };
        f.restart(handle, window);
        f.status = SourceStatus::Connecting;
        f.asked = false;
        f.asks = 0;
        let uid = f.uid;
        // Read again from scratch: its lines start again in the order they came in.
        self.forget(uid);
        self.rebuild = true;
        true
    }

    /// Edit… changed the path or Device of file `i`: `f` takes its place
    /// (its place in the space, so its File View stays) and the old file
    /// stops being followed. Its lines are another file's: they go, from
    /// Bookmarks too ([`Self::same_file`]). The old file's name.
    pub fn swap(&mut self, i: usize, mut f: LiveFile) -> Option<String> {
        let old = self.files.get_mut(i)?;
        old.send(SourceCommand::Close);
        // Places among every line held only grow: a line of the new file is never taken for one of the old.
        f.first = old.next_seq();
        f.swapped = true;
        let old = std::mem::replace(old, f);
        let (name, uid) = (old.name.clone(), old.uid);
        // Another file now: the old one's Remote Cache goes.
        old.forget_cache();
        // The new file has a uid of its own, so its lines start fresh; the old file's go.
        self.forget(uid);
        self.rebuild = true;
        self.apply_format();
        Some(name)
    }

    /// Edit… of a Live Glob, in one change: `files` join, and those at the
    /// places `out` (places now) are taken out, as Remove from Log Space
    /// does (never the last file). The names of those taken out.
    pub fn regroup(&mut self, files: Vec<LiveFile>, mut out: Vec<usize>) -> Vec<String> {
        self.join(files, false);
        out.sort_unstable();
        out.dedup();
        let mut gone: Vec<String> = out.into_iter().rev().filter_map(|i| self.remove(i)).collect();
        gone.reverse();
        gone
    }

    pub fn close(&self) {
        for f in &self.files {
            f.send(SourceCommand::Close);
        }
    }

    /// The Log Space as it is now, if it changed since it was last built:
    /// new lines are added to the last build; anything else builds it again.
    #[cfg(test)]
    pub fn build(&mut self, buckets: usize, labels: usize) -> Option<Arc<Space>> {
        let p = self.prepare(buckets, labels)?;
        self.commit(p)
    }

    /// [`Self::build`]'s new build, not taken in yet: the slow part, which
    /// runs off the UI thread (the rows of the last build stay those shown
    /// until [`Self::commit`]).
    pub fn prepare(&self, buckets: usize, labels: usize) -> Option<Prepared> {
        Some(self.plan()?.build(buckets, labels))
    }

    /// What the next build is made from, if the space changed since it was
    /// last built ([`Plan::build`] makes it, out of the lock). While Paused
    /// only a change made by the user (Clear, Rename, a file removed or
    /// added, a Log Format) builds it again: new lines a pump took in before
    /// Pause wait for Resume like those that came after.
    pub fn plan(&self) -> Option<Plan> {
        if self.dormant {
            return None;
        }
        let now: Vec<usize> = self.files.iter().map(|f| f.held()).collect();
        if !self.rebuild && self.built.is_some() && (now == self.had || self.paused.is_some()) {
            return None;
        }
        let alone = self.alone_formats();
        // The last build is added to only while each file reads the same alone, and
        // while what is added is the lines of one pump (Received): the order they
        // came in is that of the pump's own sorting; more pumps are built from it.
        // A file's lines go in the middle of the rows in File order.
        let adds = !(self.order == RowOrder::Received && self.ticks > 1) && !matches!(self.order, RowOrder::File | RowOrder::Auto);
        let base = match (&self.built, self.rebuild) {
            (Some(b), false) if adds && b.alone_formats_are(&alone) => Some((b.clone(), self.had.clone())),
            _ => None,
        };
        let files = self.files.iter().enumerate().map(|(i, f)| SpaceFile::read(f.name.clone(), PathBuf::from(f.label()), f.parsed.clone()).with_clock_offset_ms(self.offset_for_row(i)).with_row_key(f.uid, f.first)).collect();
        // The order the lines came in, for a build from scratch in Received.
        let arrived = (base.is_none() && self.order == RowOrder::Received).then(|| self.arrived.iter().copied().collect());
        Some(Plan { base, name: self.name.clone(), files, reading: self.reading.clone(), alone, had: now, first: self.files.iter().map(|f| f.first).collect(), version: self.version, order: self.order, listed: crate::saved::listed_order(&self.listed, self.files.len()), arrived, uids: self.files.iter().map(|f| f.uid).collect(), ticks: self.ticks })
    }

    /// A file waits on a lost connection or on a sign-in: the UI keeps
    /// showing it (the next try's countdown, the sign-in dialog) on every tick.
    pub fn needs_ui(&self) -> bool {
        self.files.iter().any(|f| f.lost.is_some() || f.asked || f.needs_sign_in())
    }

    /// Takes in a build [`Self::prepare`] made: it is the last build from
    /// now on. None when the space changed since it was prepared (it is
    /// built again next time).
    pub fn commit(&mut self, p: Prepared) -> Option<Arc<Space>> {
        if p.version != self.version {
            return None;
        }
        self.built = Some(p.space.clone());
        self.had = p.had;
        self.built_first = p.first;
        self.removed.clear();
        for f in &mut self.files {
            f.swapped = false;
        }
        self.ticks = self.ticks.saturating_sub(p.ticks);
        self.rebuild = false;
        self.version += 1;
        Some(p.space)
    }

    /// The rows of the last build (or of file `part` shown alone) whose lines
    /// came after `marks` (each file's [`LiveFile::next_seq`] then; a file
    /// added since counts all its lines), sorted.
    #[cfg(test)]
    pub fn new_rows(&self, marks: &[i64], part: Option<usize>) -> Vec<usize> {
        self.rows_held(&self.lines_since(marks, part), part)
    }

    /// The lines that came after `marks` (as [`Self::new_rows`] takes them):
    /// each one's file and its place among every line that file held, which
    /// stays the same while rows move (older lines left, a clear).
    pub fn lines_since(&self, marks: &[i64], part: Option<usize>) -> Vec<(usize, i64)> {
        let mut out = Vec::new();
        for (i, f) in self.files.iter().enumerate() {
            if part.is_some_and(|p| p != i) {
                continue;
            }
            let m = marks.get(i).copied().unwrap_or(f.first).max(f.first);
            out.extend((m..f.next_seq()).map(|seq| (i, seq)));
        }
        out
    }

    /// The rows of the last build (or of file `part` alone) of those of
    /// `lines` still held, sorted: none once they all left.
    pub fn rows_held(&self, lines: &[(usize, i64)], part: Option<usize>) -> Vec<usize> {
        let mut rows: Vec<usize> = lines.iter().filter_map(|&(i, seq)| self.row_held(i, seq, part)).collect();
        rows.sort_unstable();
        rows
    }

    /// The row of the last build (or of file `part` alone) of line `seq` of
    /// file `i`, while it is held.
    pub fn row_held(&self, i: usize, seq: i64, part: Option<usize>) -> Option<usize> {
        let space = self.built.as_ref()?;
        // As the last build holds it: a pump may have moved the file since
        // (on the worker), and its build is not taken in yet.
        let (first, had) = (*self.built_first.get(i)?, *self.had.get(i)?);
        if seq < first || seq >= first + had as i64 {
            return None;
        }
        let line = (seq - first) as usize;
        if part.is_some() { Some(line) } else { space.row_of(i, line) }
    }

    /// Row `row` of the last build (or of file `part` alone, by its place
    /// then): its file now, its place among every line that file held, and
    /// the number it shows with (1-based). None when its file was removed
    /// since, or Edit… made it another file.
    pub fn line_at(&self, row: usize, part: Option<usize>) -> Option<(usize, i64, usize)> {
        let space = self.built.as_ref()?;
        let (i, line) = match part {
            Some(p) => (p, row),
            None => space.place(row)?,
        };
        let seq = self.built_first.get(i)? + line as i64;
        Some((self.same_file(i)?, seq, line + 1))
    }

    /// File `i` of the last build: its place now, while it is still the same
    /// file; None when it was removed since, or Edit… gave its place another
    /// file (another path or Device).
    pub fn same_file(&self, i: usize) -> Option<usize> {
        self.file_now(i).filter(|&n| !self.files.get(n).is_some_and(|f| f.swapped))
    }

    /// File `i` of the last build: its place now; None when it was removed since.
    pub fn file_now(&self, mut i: usize) -> Option<usize> {
        for &r in &self.removed {
            if i == r {
                return None;
            }
            if i > r {
                i -= 1;
            }
        }
        Some(i)
    }

    /// The Breaks drawn above rows of `space` (built from this space), by row.
    pub fn break_rows(&self, space: &Space) -> BTreeMap<usize, String> {
        let mut out = BTreeMap::new();
        for (i, f) in self.files.iter().enumerate() {
            for (pos, text) in &f.breaks {
                // A Break after the last line held waits for the next line.
                if let Some(row) = space.row_of(i, *pos) {
                    out.insert(row, text.clone());
                }
            }
        }
        out
    }

    /// The Breaks after the last row: the newest lines are still to come.
    pub fn trailing_breaks(&self) -> Vec<String> {
        self.files.iter().flat_map(|f| f.breaks.range(f.held()..).map(|(_, t)| t.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log_core::live::source::EarlierStart;

    fn fake(window: usize) -> (LiveFile, async_channel::Sender<SourceEvent>, async_channel::Receiver<SourceCommand>) {
        let (tx, events) = async_channel::unbounded();
        let (commands, rx) = async_channel::unbounded();
        let f = LiveFile::new("app.log".into(), "prod-2".into(), Follow::File("/var/log/app.log".into()), SourceHandle { events, commands }, IndexOptions::default(), window);
        (f, tx, rx)
    }

    fn lines(from: usize, to: usize) -> Vec<String> {
        (from..to).map(|i| format!("2026-12-08 10:00:{:02}.000 INFO api line {i}", i % 60)).collect()
    }

    fn msgs(sp: &Space) -> Vec<String> {
        sp.parsed(0, sp.len()).iter().map(|r| r.message().to_string()).collect()
    }

    /// Two Devices: `api` on prod-1 and `payment` on prod-2, whose clock is
    /// 1.2 s slow (multi-device-live-space: "Sửa thứ tự gửi/nhận").
    fn skewed() -> LiveSpace {
        let (mut api, tx1, _rx1) = fake(100);
        api.device = "prod-1".into();
        api.name = "api".into();
        let (mut pay, tx2, _rx2) = fake(100);
        pay.name = "payment".into();
        pay.what = Follow::File("/srv/payment/app.log".into());
        // Merged by time: the Clock Offset orders the rows only there (row-order).
        let mut s = LiveSpace::new("checkout-prod".into(), Limits::default()).with_order(RowOrder::Time);
        s.add(api);
        s.add(pay);
        tx1.try_send(SourceEvent::Tail { lines: vec!["2026-12-08 10:42:07.112 INFO api POST /api/checkout".into()], generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        tx2.try_send(SourceEvent::Tail { lines: vec!["2026-12-08 10:42:05.980 INFO payment authorize start".into()], generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        // The senders are dropped here: the files keep what they held.
        s
    }

    /// A line at second `sec` (and `ms`) of 10:00, saying `msg`.
    fn at(sec: usize, ms: usize, msg: &str) -> String {
        format!("2026-12-08 10:00:{sec:02}.{ms:03} INFO {msg}")
    }

    fn tail(tx: &async_channel::Sender<SourceEvent>, lines: Vec<String>) {
        tx.try_send(SourceEvent::Tail { lines, generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
    }

    /// The key of the row saying `msg` (live-keep-place: the Main View keys its rows by it).
    fn key_of(sp: &Space, msg: &str) -> (usize, Option<(u64, i64)>) {
        let n = msgs(sp).iter().position(|m| m == msg).unwrap_or_else(|| panic!("no {msg}: {:?}", msgs(sp)));
        (n, sp.row_key(n))
    }

    #[test]
    fn a_rows_key_stays_while_rows_move_under_it() {
        let (app, tx_app, _rx1) = fake(10);
        let (mut wrk, tx_wrk, _rx2) = fake(10);
        wrk.name = "worker.log".into();
        wrk.what = Follow::File("/var/log/worker.log".into());
        // Merged by time: a line of the other file lands above the view (in Received it would come last).
        let mut s = LiveSpace::new("api".into(), Limits { window: 10, step: 10, full: 100 }).with_order(RowOrder::Time);
        // worker.log first: taking it out moves app.log to place 0.
        s.add(wrk);
        s.add(app);
        tail(&tx_app, (1..11).map(|i| at(i, 0, &format!("app {i}"))).collect());
        s.pump();
        let first = s.build(8, 2).unwrap();
        let (row, key) = key_of(&first, "app 8");
        assert!(key.is_some(), "a Live row has a key");
        assert_ne!(first.row_key(row), first.row_key(row + 1), "each line its own key");

        // A line of the other file sorts above: the space is built again, the row moves down, its key stays.
        tail(&tx_wrk, vec![at(5, 500, "wrk 1")]);
        s.pump();
        let merged = s.build(8, 2).unwrap();
        assert_eq!(key_of(&merged, "app 8"), (row + 1, key));

        // Past the Live Window: the oldest lines of app.log leave, the row moves up, its key stays.
        tail(&tx_app, (11..15).map(|i| at(i, 0, &format!("app {i}"))).collect());
        s.pump();
        let trimmed = s.build(8, 2).unwrap();
        assert!(!msgs(&trimmed).iter().any(|m| m == "app 1"), "the oldest left: {:?}", msgs(&trimmed));
        let (moved, same) = key_of(&trimmed, "app 8");
        assert!(moved < row + 1, "row {moved}, was {}", row + 1);
        assert_eq!(same, key);

        // An earlier file taken out: the keys of the other file's rows stay.
        let wrk_row = key_of(&trimmed, "wrk 1").1;
        assert_ne!(wrk_row.map(|k| k.0), key.map(|k| k.0), "a file of its own");
        s.remove(0);
        let alone = s.build(8, 2).unwrap();
        assert_eq!(key_of(&alone, "app 8").1, key);
        // The file shown alone keys its rows the same.
        let part = trimmed.alone(1).unwrap();
        assert_eq!(key_of(&part, "app 8").1, key);
    }

    #[test]
    fn a_clock_offset_orders_the_rows_again_and_raw_time_puts_them_back() {
        let mut s = skewed();
        let before = s.build(8, 2).unwrap();
        assert_eq!(msgs(&before), vec!["payment authorize start", "api POST /api/checkout"]);
        assert_eq!((s.clock_offset("prod-2"), s.offset_for_row(1)), (0, 0));

        // +1.2 s on prod-2: its line is after the api's. Built again, not appended.
        let version = s.version;
        assert!(s.set_clock_offset("prod-2", 1200));
        assert_eq!(s.version, version + 1, "a build under way is not taken in");
        let after = s.build(8, 2).unwrap();
        assert_eq!(msgs(&after), vec!["api POST /api/checkout", "payment authorize start"]);
        assert_eq!(s.clock_offset("prod-2"), 1200);
        assert_eq!((s.offset_for_row(0), s.offset_for_row(1)), (0, 1200));
        // The row's time is the adjusted one: 10:42:05.980 + 1.2 s = 10:42:07.180.
        assert_eq!(after.own_time(1).unwrap() - after.own_time(0).unwrap(), 68_000);

        // "Giờ như trong file": the order of the files' own times, the offset kept.
        assert!(s.set_raw_time(true));
        assert!(!s.set_raw_time(true));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["payment authorize start", "api POST /api/checkout"]);
        assert_eq!((s.clock_offset("prod-2"), s.offset_for_row(1)), (1200, 0));
        assert!(s.set_raw_time(false));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["api POST /api/checkout", "payment authorize start"]);

        // Back to 0: the entry goes, and so does the offset.
        assert!(s.set_clock_offset("prod-2", 0));
        assert!(s.clock_offsets.is_empty());
        assert!(!s.set_clock_offset("prod-2", 0));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["payment authorize start", "api POST /api/checkout"]);
    }

    #[test]
    fn a_clock_offset_is_rounded_to_100_ms_and_kept_within_an_hour() {
        let mut s = skewed();
        s.set_clock_offset("prod-1", 1234);
        assert_eq!(s.clock_offset("prod-1"), 1200);
        s.set_clock_offset("prod-1", -1260);
        assert_eq!(s.clock_offset("prod-1"), -1300);
        s.set_clock_offset("prod-1", 99_999_999);
        assert_eq!(s.clock_offset("prod-1"), CLOCK_OFFSET_MAX_MS);
        s.set_clock_offset("prod-1", i64::MIN / 4);
        assert_eq!(s.clock_offset("prod-1"), -CLOCK_OFFSET_MAX_MS);
        // 40 ms rounds to 0: no entry.
        s.set_clock_offset("prod-1", 40);
        assert!(s.clock_offsets.is_empty());
        // Kept with the Log Space and given back when it opens again; a 0 is no entry.
        s.load_clock([("prod-2".to_string(), 1200), ("prod-1".to_string(), 0)].into(), true);
        assert_eq!(s.clock_offsets.len(), 1);
        assert!(s.raw_time);
    }

    #[test]
    fn lines_that_come_later_are_placed_by_the_adjusted_time() {
        let (mut api, tx1, _rx1) = fake(100);
        api.device = "prod-1".into();
        api.name = "api".into();
        let (mut pay, tx2, _rx2) = fake(100);
        pay.name = "payment".into();
        pay.what = Follow::File("/srv/payment/app.log".into());
        let mut s = LiveSpace::new("checkout-prod".into(), Limits::default()).with_order(RowOrder::Time);
        s.add(api);
        s.add(pay);
        s.set_clock_offset("prod-2", 1200);
        tx1.try_send(SourceEvent::Tail { lines: vec!["2026-12-08 10:42:07.112 INFO api one".into()], generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        tx2.try_send(SourceEvent::Tail { lines: vec!["2026-12-08 10:42:05.980 INFO payment two".into()], generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["api one", "payment two"]);
        // 10:42:08.000 on prod-2 is 10:42:09.200: after an api line at 10:42:08.500.
        tx2.try_send(SourceEvent::Append { lines: vec!["2026-12-08 10:42:08.000 INFO payment four".into()], bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        tx1.try_send(SourceEvent::Append { lines: vec!["2026-12-08 10:42:08.500 INFO api three".into()], bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["api one", "payment two", "api three", "payment four"]);
    }

    #[test]
    fn new_lines_are_added_to_the_last_build() {
        let (f, tx, _rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits { window: 100, step: 10, full: 1000 });
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(0, 3), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        assert!(s.pump());
        let a = s.build(8, 2).unwrap();
        assert_eq!(a.len(), 3);
        tx.try_send(SourceEvent::Append { lines: lines(3, 5), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        let b = s.build(8, 2).unwrap();
        assert_eq!(msgs(&b), vec!["api line 0", "api line 1", "api line 2", "api line 3", "api line 4"]);
        assert!(s.build(8, 2).is_none(), "nothing new");
    }

    #[test]
    fn new_rows_are_the_lines_after_a_mark_even_after_a_clear_or_older_lines() {
        let (f, tx, _rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits { window: 100, step: 10, full: 1000 });
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(5, 8), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        s.build(8, 2);
        let mark: Vec<i64> = s.files.iter().map(|f| f.next_seq()).collect();
        // Older lines read back above do not count; the two that came after the mark do.
        tx.try_send(SourceEvent::Backfill { lines: lines(3, 5), generation: 0, bytes: vec![] }).unwrap();
        tx.try_send(SourceEvent::Append { lines: lines(8, 10), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        let b = s.build(8, 2).unwrap();
        assert_eq!(b.len(), 7);
        assert_eq!(s.new_rows(&mark, None), vec![5, 6]);
        // After Clear, only what comes next is new.
        let mark: Vec<i64> = s.files.iter().map(|f| f.next_seq()).collect();
        s.clear();
        tx.try_send(SourceEvent::Append { lines: lines(10, 11), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        s.build(8, 2);
        assert_eq!(s.new_rows(&mark, None), vec![0]);
    }

    #[test]
    fn a_row_is_taken_as_its_line_and_found_again_after_lines_left() {
        let (f, tx, _rx) = fake(3);
        let mut s = LiveSpace::new("prod-2".into(), Limits { window: 3, step: 2, full: 10 });
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(0, 3), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        s.build(8, 2);
        let (a, b) = (s.line_at(0, None).unwrap(), s.line_at(2, None).unwrap());
        assert_eq!((a.0, a.2, b.2), (0, 1, 3));
        // Two more lines push the first two out of the Live Window.
        tx.try_send(SourceEvent::Append { lines: lines(3, 5), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        // Before the build, rows are still the last build's.
        assert_eq!(s.line_at(2, None), Some(b));
        let sp = s.build(8, 2).unwrap();
        assert_eq!(msgs(&sp), vec!["api line 2", "api line 3", "api line 4"]);
        assert_eq!(s.row_held(a.0, a.1, None), None, "line 0 left");
        assert_eq!(s.row_held(b.0, b.1, None), Some(0), "line 2 is the first row now");
    }

    #[test]
    fn a_file_removed_since_the_build_has_no_place_now() {
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        let mut txs = Vec::new();
        for _ in 0..3 {
            let (f, tx, rx) = fake(100);
            s.add(f);
            txs.push((tx, rx));
        }
        for (i, (tx, _)) in txs.iter().enumerate() {
            tx.try_send(SourceEvent::Tail { lines: lines(i * 10, i * 10 + 2), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        }
        s.pump();
        s.build(8, 2);
        s.remove(1);
        assert_eq!((s.file_now(0), s.file_now(1), s.file_now(2)), (Some(0), None, Some(1)));
        s.build(8, 2);
        assert_eq!(s.file_now(1), Some(1), "counted from the new build");
    }

    #[test]
    fn a_file_edited_to_another_path_keeps_its_place_but_not_its_lines() {
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        let (a, tx_a, _ra) = fake(100);
        let (b, tx_b, rx_b) = fake(100);
        s.add(a);
        s.add(b);
        tx_a.try_send(SourceEvent::Tail { lines: lines(0, 2), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        tx_b.try_send(SourceEvent::Tail { lines: lines(10, 13), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        s.build(8, 2);
        let before = s.files[1].next_seq();
        let (mut c, tx_c, _rc) = fake(100);
        c.name = "worker.log".into();
        c.what = Follow::File("/var/log/worker.log".into());
        assert_eq!(s.swap(1, c), Some("app.log".to_string()));
        assert!(rx_b.try_recv().is_ok_and(|x| x == SourceCommand::Close), "the old file stops being followed");
        assert_eq!(s.files.len(), 2);
        assert_eq!(s.files[1].name, "worker.log", "in the old file's place");
        // The last build's rows of the old file are no line of the new one; the other file's are.
        let rows: Vec<_> = (0..5).map(|r| s.line_at(r, None).map(|l| l.0)).collect();
        assert_eq!(rows.iter().filter(|x| **x == Some(1)).count(), 0, "{rows:?}");
        assert_eq!(rows.iter().filter(|x| **x == Some(0)).count(), 2, "{rows:?}");
        assert_eq!(s.same_file(1), None);
        tx_c.try_send(SourceEvent::Tail { lines: lines(20, 21), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        let sp = s.build(8, 2).unwrap();
        assert_eq!(sp.len(), 3, "the old file's lines went");
        assert_eq!(s.same_file(1), Some(1), "after the build its rows are its own");
        assert_eq!(s.files[1].next_seq(), before + 1, "places go on from the old file's");
    }

    #[test]
    fn a_new_starting_time_reads_the_same_file_again() {
        let (f, tx, rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(0, 3), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        s.build(8, 2);
        let line = s.line_at(0, None).unwrap();
        let (tx2, events) = async_channel::unbounded();
        let (commands, _rx2) = async_channel::unbounded();
        assert!(s.reread(0, SourceHandle { events, commands }));
        assert!(rx.try_recv().is_ok_and(|x| x == SourceCommand::Close), "the old source closes");
        assert_eq!(s.line_at(0, None).map(|l| l.0), Some(0), "still the same file");
        tx2.try_send(SourceEvent::Tail { lines: lines(0, 5), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        let sp = s.build(8, 2).unwrap();
        assert_eq!(sp.len(), 5, "read again from scratch");
        assert_eq!(s.row_held(line.0, line.1, None), None, "a line held before is no longer held: a Bookmark keeps it so");
    }

    #[test]
    fn a_glob_edit_adds_before_it_takes_out() {
        let mut s = LiveSpace::new("prod-3".into(), Limits::default());
        let (a, _ta, _ra) = fake(100);
        s.add(a);
        let (b, _tb, _rb) = fake(100);
        let mut b = b;
        b.name = "b.log".into();
        // The only file goes, a new one comes: the space is never left empty.
        assert_eq!(s.regroup(vec![b], vec![0]), vec!["app.log".to_string()]);
        assert_eq!(s.files.iter().map(|f| f.name.clone()).collect::<Vec<_>>(), vec!["b.log".to_string()]);
        // Nothing comes: the last file stays.
        assert!(s.regroup(Vec::new(), vec![0]).is_empty());
        assert_eq!(s.files.len(), 1);
    }

    #[test]
    fn paused_lines_wait_and_clear_drops_what_is_held() {
        let (f, tx, rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(0, 2), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        s.build(8, 2);
        s.pause();
        tx.try_send(SourceEvent::Append { lines: lines(2, 6), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        assert_eq!(s.waiting(), 4);
        assert!(s.build(8, 2).is_none(), "the view does not change while Paused");
        s.resume();
        // What waited is applied by the next pump.
        s.pump();
        assert_eq!(s.build(8, 2).unwrap().len(), 6);
        assert_eq!(s.clear(), 6);
        assert_eq!(s.build(8, 2).unwrap().len(), 0);
        assert_eq!(rx.try_recv().unwrap(), SourceCommand::Clear);
        assert!(matches!(s.files[0].top(&s.limits), Top::Cleared { freed: 6, .. }));
        tx.try_send(SourceEvent::Append { lines: lines(6, 7), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["api line 6"]);
    }

    #[test]
    fn load_more_goes_on_into_rotated_files_and_breaks_name_their_own_file() {
        let (f, tx, rx) = fake(10);
        let mut s = LiveSpace::new("prod-2".into(), Limits { window: 10, step: 2, full: 20 });
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(4, 6), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        tx.try_send(SourceEvent::EarlierAvailable(Some(EarlierFile::new("app.log.1", 60, false)))).unwrap();
        s.pump();
        assert_eq!(s.files[0].top(&s.limits), Top::Generation { top: "app.log".into(), next: EarlierFile::new("app.log.1", 60, false) });
        // Load more reads on into app.log.1, here in part: Load more again reads the rest.
        assert_eq!(s.load_more(None), (1, 0));
        assert_eq!(rx.try_recv().unwrap(), SourceCommand::SetWindow(4));
        tx.try_send(SourceEvent::Earlier { start: Some(EarlierStart::new("app.log.1", None)), lines: lines(2, 4), bytes: vec![], last_line_no: Some(3), reached_start: false }).unwrap();
        tx.try_send(SourceEvent::EarlierAvailable(None)).unwrap();
        s.pump();
        assert_eq!(s.files[0].top(&s.limits), Top::Left);
        assert_eq!(s.files[0].top_file(), "app.log.1");
        assert_eq!(s.load_more(None), (1, 0));
        assert_eq!(rx.try_recv().unwrap(), SourceCommand::SetWindow(6));
        tx.try_send(SourceEvent::Earlier { start: None, lines: lines(1, 2), bytes: vec![], last_line_no: None, reached_start: true }).unwrap();
        tx.try_send(SourceEvent::EarlierAvailable(Some(EarlierFile::new("app.log.2", 30, false)))).unwrap();
        s.pump();
        // The top names the file of the oldest line held, app.log.1, not app.log.
        assert_eq!(s.files[0].top(&s.limits), Top::Generation { top: "app.log.1".into(), next: EarlierFile::new("app.log.2", 30, false) });
        // app.log.2 above: its Break says the lines below are app.log.1's.
        assert_eq!(s.load_more(None), (1, 0));
        tx.try_send(SourceEvent::Earlier { start: Some(EarlierStart::new("app.log.2", None)), lines: lines(0, 1), bytes: vec![], last_line_no: Some(1), reached_start: true }).unwrap();
        tx.try_send(SourceEvent::EarlierAvailable(None)).unwrap();
        s.pump();
        assert_eq!(s.files[0].top(&s.limits), Top::Start);
        let b = &s.files[0].breaks;
        assert!(b[&1].ends_with("app.log.2 ends here; the lines below are app.log.1"), "{b:?}");
        assert!(b[&4].ends_with("app.log.1 ends here; the lines below are app.log"), "{b:?}");
        assert_eq!(msgs(&s.build(8, 2).unwrap())[0], "api line 0");
    }

    #[test]
    fn load_more_reads_older_lines_above() {
        let (f, tx, rx) = fake(3);
        let mut s = LiveSpace::new("prod-2".into(), Limits { window: 3, step: 2, full: 10 });
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(5, 8), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        tx.try_send(SourceEvent::Break { kind: BreakKind::LeftWindow }).unwrap();
        s.pump();
        s.build(8, 2);
        assert_eq!(s.files[0].top(&s.limits), Top::Left);
        assert_eq!(s.load_more(None), (1, 0));
        assert_eq!(rx.try_recv().unwrap(), SourceCommand::SetWindow(5));
        assert_eq!(s.files[0].top(&s.limits), Top::Loading { want: 2, got: 0 });
        tx.try_send(SourceEvent::Backfill { lines: lines(3, 5), generation: 0, bytes: vec![] }).unwrap();
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap())[0], "api line 3");
        assert_eq!(s.files[0].top(&s.limits), Top::Extended);
        // New lines no longer push the older ones out; Back to Live Window does.
        tx.try_send(SourceEvent::Append { lines: lines(8, 9), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        assert_eq!(s.build(8, 2).unwrap().len(), 6);
        let (tx2, events) = async_channel::unbounded();
        let (commands, _rx2) = async_channel::unbounded();
        let mut new = Some(SourceHandle { events, commands });
        s.back_to_window(|_| new.take());
        assert_eq!(rx.try_recv().unwrap(), SourceCommand::Close);
        tx2.try_send(SourceEvent::Tail { lines: lines(6, 9), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["api line 6", "api line 7", "api line 8"]);
        assert_eq!(s.files[0].window, 3);
    }

    #[test]
    fn a_file_opened_at_its_end_loads_more_and_still_keeps_a_whole_live_window() {
        let (f, tx, rx) = fake(10);
        let mut s = LiveSpace::new("prod-2".into(), Limits { window: 10, step: 3, full: 100 });
        s.add(f);
        // Live starts at the end: no line, older ones on the Device.
        tx.try_send(SourceEvent::Tail { lines: vec![], generation: 0, bytes: vec![], end_offset: 4096 }).unwrap();
        tx.try_send(SourceEvent::Break { kind: BreakKind::LeftWindow }).unwrap();
        tx.try_send(SourceEvent::Append { lines: lines(100, 102), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        s.build(8, 2);
        assert_eq!(s.files[0].top(&s.limits), Top::Left);
        assert!(s.can_load_more());
        assert_eq!(s.load_more(None), (1, 0));
        assert_eq!(rx.try_recv().unwrap(), SourceCommand::SetWindow(5));
        tx.try_send(SourceEvent::Backfill { lines: lines(97, 100), generation: 0, bytes: vec![] }).unwrap();
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap())[0], "api line 97");
        // Lines that come next push the oldest out only past the Live Window.
        tx.try_send(SourceEvent::Append { lines: lines(102, 112), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        assert_eq!(s.build(8, 2).unwrap().len(), 10);
    }

    #[test]
    fn a_build_prepared_before_a_change_is_not_taken_in() {
        let (f, tx, _rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(0, 3), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        let p = s.prepare(8, 2).unwrap();
        // Renamed (on the UI thread) while the build was made.
        s.version += 1;
        assert!(s.rename(None, "other".into()));
        assert!(s.commit(p).is_none());
        let p = s.prepare(8, 2).unwrap();
        assert_eq!(s.commit(p).unwrap().len(), 3);
        assert!(s.prepare(8, 2).is_none(), "nothing new");
    }

    #[test]
    fn pause_drops_the_build_a_worker_made_and_holds_the_lines_it_pumped() {
        let (f, tx, _rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(0, 2), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        s.build(8, 2);
        // A worker pumps two lines and takes what to build from them...
        tx.try_send(SourceEvent::Append { lines: lines(2, 4), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        assert!(s.pump());
        let plan = s.plan().unwrap();
        // ...and Pause comes (on the UI thread) while it builds, out of the lock.
        s.version += 1;
        s.pause();
        let p = plan.build(8, 2);
        assert_eq!(p.space.len(), 4, "the worker built the lines it pumped");
        assert!(s.commit(p).is_none(), "Pause does not take in the lines pumped before it");
        // While Paused nothing builds them, more lines or not.
        tx.try_send(SourceEvent::Append { lines: lines(4, 5), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        assert!(s.plan().is_none());
        assert_eq!(s.waiting(), 1);
        // Resume: the next pump and build show them all.
        s.resume();
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["api line 0", "api line 1", "api line 2", "api line 3", "api line 4"]);
    }

    #[test]
    fn following_a_file_again_changes_nothing() {
        let (f, _tx, _rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        s.add(f);
        s.format = Some(log_core::log_format::FormatChoice::AutoDetect);
        let p = s.prepare(8, 2).unwrap();
        let version = s.version;
        // The same file again: it is followed here already, and nothing joins.
        assert!(s.follows("prod-2", &Follow::File("/var/log/app.log".into())));
        assert!(!s.follows("prod-3", &Follow::File("/var/log/app.log".into())));
        s.join(Vec::new(), true);
        assert_eq!(s.version, version, "the space is not changed");
        assert_eq!(s.format, Some(log_core::log_format::FormatChoice::AutoDetect), "its Log Format stays");
        assert!(s.commit(p).is_some(), "a build under way is still taken in");
        // Another file joins: the space changes.
        let (mut g, _tx2, _rx2) = fake(100);
        g.what = Follow::File("/var/log/worker.log".into());
        let version = s.version;
        let p = s.prepare(8, 2);
        s.join(vec![g], true);
        assert_eq!(s.version, version + 1);
        assert_eq!(s.files.len(), 2);
        assert!(p.is_none_or(|p| s.commit(p).is_none()));
    }

    #[test]
    fn a_source_files_log_format_is_kept_by_the_files_name_and_the_whole_space_ignores_it() {
        use log_core::log_format::FormatChoice;
        let (f, _tx, _rx) = fake(100);
        let (mut g, _tx2, _rx2) = fake(100);
        g.what = Follow::File("/var/log/worker.log".into());
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        s.add(f);
        s.add(g);
        assert_eq!(s.files[1].format_key(), "worker.log");
        s.format = Some(FormatChoice::AutoDetect);
        s.apply_format();
        let reading = s.reading_format_id();
        // Set by name; the Log Space still reads with its own Log Format.
        assert!(s.set_source_format("worker.log", FormatChoice::Format("fmt-worker".into())));
        assert!(!s.set_source_format("worker.log", FormatChoice::Format("fmt-worker".into())), "the same again changes nothing");
        s.apply_format();
        assert_eq!(s.reading_format_id(), reading);
        assert_eq!(s.format, Some(FormatChoice::AutoDetect));
        assert_eq!(s.source_format_of(1), Some(&FormatChoice::Format("fmt-worker".into())));
        assert_eq!(s.source_format_of(0), None);
        // The file leaves: its entry goes with it.
        assert!(s.remove(1).is_some());
        assert!(s.source_formats.is_empty());
    }

    #[test]
    fn a_trim_past_the_live_window_happens_in_the_pump() {
        let (f, tx, _rx) = fake(10);
        let mut s = LiveSpace::new("prod-2".into(), Limits { window: 10, step: 5, full: 100 });
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(0, 10), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        s.build(8, 2);
        tx.try_send(SourceEvent::Append { lines: lines(10, 25), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        assert!(s.pump());
        // The pump left the Live Window's lines; the build shows them.
        assert_eq!(s.files[0].held(), 10);
        let p = s.prepare(8, 2).unwrap();
        let sp = s.commit(p).unwrap();
        assert_eq!(msgs(&sp).first().map(String::as_str), Some("api line 15"));
        assert_eq!(sp.len(), 10);
    }

    // ----- Row Order (openspec `row-order`): the order the lines came in, and Received

    fn append(tx: &async_channel::Sender<SourceEvent>, lines: Vec<String>) {
        tx.try_send(SourceEvent::Append { lines, bytes: vec![], streams: None, arrival_ms: None }).unwrap();
    }

    fn backfill(tx: &async_channel::Sender<SourceEvent>, lines: Vec<String>) {
        tx.try_send(SourceEvent::Backfill { lines, generation: 0, bytes: vec![] }).unwrap();
    }

    /// A Live Log Space in Received (its default) of `app.log` and `worker.log`,
    /// with the sender of each one's source, and the uid of each.
    fn received(window: usize) -> (LiveSpace, async_channel::Sender<SourceEvent>, async_channel::Sender<SourceEvent>, u64, u64) {
        let (app, tx_app, _r1) = fake(window);
        let (mut wrk, tx_wrk, _r2) = fake(window);
        wrk.name = "worker.log".into();
        wrk.what = Follow::File("/var/log/worker.log".into());
        let mut s = LiveSpace::new("api".into(), Limits { window, step: 10, full: 1000 });
        s.add(app);
        s.add(wrk);
        let (a, w) = (s.files[0].uid, s.files[1].uid);
        (s, tx_app, tx_wrk, a, w)
    }

    /// The order the lines came in, as a list.
    fn arrived(s: &LiveSpace) -> Vec<(u64, i64)> {
        s.arrived.iter().copied().collect()
    }

    #[test]
    fn a_live_space_starts_in_received_and_keeps_only_orders_it_can_have() {
        let mut s = LiveSpace::new("api".into(), Limits::default());
        assert_eq!(s.order, RowOrder::Received);
        // Auto is for a Static Log Space.
        assert!(!s.set_row_order(RowOrder::Auto));
        assert!(!s.set_row_order(RowOrder::Received), "the same order changes nothing");
        s.load_order(RowOrder::Auto);
        assert_eq!(s.order, RowOrder::Received);
        s.load_order(RowOrder::File);
        assert_eq!(s.order, RowOrder::File);
        let version = s.version;
        assert!(s.set_row_order(RowOrder::Time));
        assert_eq!((s.order, s.version, s.rebuild), (RowOrder::Time, version + 1, true));
    }

    #[test]
    fn received_adds_a_lagging_devices_line_at_the_end_without_building_the_space_again() {
        let (mut s, tx_app, tx_wrk, a, w) = received(100);
        tail(&tx_app, vec![at(1, 0, "app 1"), at(2, 0, "app 2")]);
        s.pump();
        let first = s.build(8, 2).unwrap();
        assert_eq!(msgs(&first), vec!["app 1", "app 2"]);
        // worker.log's line is 10:00:01.500: by time it goes between the two; as received it goes last.
        append(&tx_wrk, vec![at(1, 500, "wrk 1")]);
        s.pump();
        let next = s.build(8, 2).unwrap();
        assert_eq!(msgs(&next), vec!["app 1", "app 2", "wrk 1"]);
        assert_eq!(next.lineage(), first.lineage(), "added to the last build: no rebuild");
        assert_eq!(arrived(&s), vec![(a, 0), (a, 1), (w, 0)]);
        // The row keeps the key of its line.
        assert_eq!(next.row_key(2), Some((w, 0)));
        // The same lag in Time is a space built again, with the line in its place.
        assert!(s.set_row_order(RowOrder::Time));
        let by_time = s.build(8, 2).unwrap();
        assert_eq!(msgs(&by_time), vec!["app 1", "wrk 1", "app 2"]);
        assert_ne!(by_time.lineage(), next.lineage());
    }

    #[test]
    fn a_tick_is_sorted_by_its_own_time_then_by_file_and_goes_after_every_row() {
        let (mut s, tx_app, tx_wrk, _a, _w) = received(100);
        tail(&tx_app, vec![at(1, 0, "app 1")]);
        s.pump();
        let first = s.build(8, 2).unwrap();
        // One tick: app at :03, worker at :02.900 and at :03 too. The worker's earlier line comes
        // first; the equal times keep the file order (app.log before worker.log).
        append(&tx_app, vec![at(3, 0, "app 3")]);
        append(&tx_wrk, vec![at(3, 0, "wrk 3"), at(2, 900, "wrk 2.9")]);
        s.pump();
        let next = s.build(8, 2).unwrap();
        assert_eq!(msgs(&next), vec!["app 1", "wrk 2.9", "app 3", "wrk 3"]);
        assert_eq!(next.lineage(), first.lineage());
        // Its lines are in the sequence in that order.
        let keys: Vec<Option<(u64, i64)>> = (0..4).map(|n| next.row_key(n)).collect();
        assert_eq!(keys.iter().map(|k| k.map(|k| k.0)).collect::<Vec<_>>(), vec![Some(s.files[0].uid), Some(s.files[1].uid), Some(s.files[0].uid), Some(s.files[1].uid)]);
        assert_eq!(arrived(&s).len(), 4);
    }

    #[test]
    fn the_order_lines_came_in_is_kept_in_time_and_found_again_in_received() {
        let (mut s, tx_app, tx_wrk, _a, _w) = received(100);
        tail(&tx_app, vec![at(1, 0, "app 1"), at(3, 0, "app 3")]);
        s.pump();
        s.build(8, 2);
        append(&tx_wrk, vec![at(2, 0, "wrk 2")]);
        s.pump();
        let received = msgs(&s.build(8, 2).unwrap());
        assert_eq!(received, vec!["app 1", "app 3", "wrk 2"]);
        // In Time the lines still arrive, and are recorded.
        assert!(s.set_row_order(RowOrder::Time));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 1", "wrk 2", "app 3"]);
        append(&tx_app, vec![at(4, 0, "app 4")]);
        append(&tx_wrk, vec![at(3, 500, "wrk 3.5")]);
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 1", "wrk 2", "app 3", "wrk 3.5", "app 4"]);
        // Back: the rows come in the order the lines came, the Time ones included.
        assert!(s.set_row_order(RowOrder::Received));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 1", "app 3", "wrk 2", "wrk 3.5", "app 4"]);
        // One file after another.
        assert!(s.set_row_order(RowOrder::File));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 1", "app 3", "app 4", "wrk 2", "wrk 3.5"]);
        // The files listed in another order: worker.log first. It builds again, and the keys stay on their lines.
        assert!(s.set_listed(vec![1, 0]));
        let listed = s.build(8, 2).unwrap();
        assert_eq!(msgs(&listed), vec!["wrk 2", "wrk 3.5", "app 1", "app 3", "app 4"]);
        // The same listing changes nothing; one that is not each place once is the order held.
        assert!(!s.set_listed(vec![1, 0]));
        assert!(s.set_listed(vec![1, 1]));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 1", "app 3", "app 4", "wrk 2", "wrk 3.5"]);
        // In another Row Order the listing is kept and does not move the rows.
        assert!(s.set_listed(vec![1, 0]));
        assert!(s.set_row_order(RowOrder::Received));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 1", "app 3", "wrk 2", "wrk 3.5", "app 4"]);
    }

    #[test]
    fn two_pumps_before_a_build_keep_each_ticks_own_order() {
        let (mut s, tx_app, tx_wrk, _a, _w) = received(100);
        tail(&tx_app, vec![at(5, 0, "app 5")]);
        s.pump();
        s.build(8, 2);
        // Two pumps, then one build (the first was not taken in): the lines of
        // the second tick are not sorted in among those of the first.
        append(&tx_app, vec![at(7, 0, "app 7")]);
        s.pump();
        append(&tx_wrk, vec![at(6, 0, "wrk 6")]);
        s.pump();
        let sp = s.build(8, 2).unwrap();
        assert_eq!(msgs(&sp), vec!["app 5", "app 7", "wrk 6"]);
        // Built again from the sequence, the same.
        s.set_row_order(RowOrder::Time);
        s.set_row_order(RowOrder::Received);
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 5", "app 7", "wrk 6"]);
    }

    #[test]
    fn a_trim_drops_only_the_lines_that_left_and_keeps_the_order_of_the_rest() {
        let (mut s, tx_app, tx_wrk, a, w) = received(10);
        tail(&tx_app, (1..7).map(|i| at(i, 0, &format!("app {i}"))).collect());
        s.pump();
        s.build(8, 2);
        append(&tx_wrk, vec![at(3, 500, "wrk 1"), at(4, 500, "wrk 2")]);
        s.pump();
        let before = s.build(8, 2).unwrap();
        assert_eq!(msgs(&before), vec!["app 1", "app 2", "app 3", "app 4", "app 5", "app 6", "wrk 1", "wrk 2"]);
        let key = before.row_key(5);
        // app.log holds 12 lines, past its Live Window of 10 and a tenth: app 1 and app 2 leave.
        append(&tx_app, (7..13).map(|i| at(i, 0, &format!("app {i}"))).collect());
        s.pump();
        assert_eq!(s.files[0].held(), 10);
        let after = s.build(8, 2).unwrap();
        assert_eq!(msgs(&after), vec!["app 3", "app 4", "app 5", "app 6", "wrk 1", "wrk 2", "app 7", "app 8", "app 9", "app 10", "app 11", "app 12"]);
        // The row of app 6 moved up two, its key stayed.
        assert_eq!((after.row_key(3), key), (key, Some((a, 5))));
        assert!(arrived(&s).iter().all(|&(u, seq)| u != a || seq >= 2), "{:?}", arrived(&s));
        assert_eq!(arrived(&s).iter().filter(|&&(u, _)| u == w).count(), 2);
        // Built again from the sequence (a switch there and back): the same rows.
        s.set_row_order(RowOrder::Time);
        s.set_row_order(RowOrder::Received);
        assert_eq!(msgs(&s.build(8, 2).unwrap()), msgs(&after));
    }

    #[test]
    fn older_lines_go_on_top_as_one_block_in_file_order_the_oldest_generation_above() {
        let (mut s, tx_app, tx_wrk, a, w) = received(100);
        tail(&tx_app, vec![at(10, 0, "app 10")]);
        tail(&tx_wrk, vec![at(11, 0, "wrk 11")]);
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 10", "wrk 11"]);
        // Load more: both files read older lines; app.log reads twice in one pump, the second read older.
        backfill(&tx_app, vec![at(8, 0, "app 8"), at(9, 0, "app 9")]);
        backfill(&tx_app, vec![at(6, 0, "app 6"), at(7, 0, "app 7")]);
        backfill(&tx_wrk, vec![at(7, 500, "wrk 7.5")]);
        s.pump();
        let sp = s.build(8, 2).unwrap();
        // One block (app.log's lines, then worker.log's) above the rows there were, which did not move.
        assert_eq!(msgs(&sp), vec!["app 6", "app 7", "app 8", "app 9", "wrk 7.5", "app 10", "wrk 11"]);
        assert_eq!(arrived(&s), vec![(a, -4), (a, -3), (a, -2), (a, -1), (w, -1), (a, 0), (w, 0)]);
        // The keys of the lines there were are the same.
        assert_eq!((sp.row_key(5), sp.row_key(6)), (Some((a, 0)), Some((w, 0))));
        // A new line still goes at the end.
        append(&tx_wrk, vec![at(5, 0, "wrk 5")]);
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()).last().map(String::as_str), Some("wrk 5"));
    }

    #[test]
    fn paused_lines_are_added_when_resumed_in_the_order_they_came() {
        let (mut s, tx_app, _tx_wrk, a, _w) = received(100);
        tail(&tx_app, vec![at(1, 0, "app 1")]);
        s.pump();
        s.build(8, 2);
        s.pause();
        append(&tx_app, vec![at(2, 0, "app 2")]);
        append(&tx_app, vec![at(3, 0, "app 3")]);
        s.pump();
        // Pause does not touch the order: what waits is not in it yet.
        assert_eq!(arrived(&s), vec![(a, 0)]);
        assert!(s.plan().is_none());
        s.resume();
        s.pump();
        assert_eq!(arrived(&s), vec![(a, 0), (a, 1), (a, 2)]);
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 1", "app 2", "app 3"]);
    }

    #[test]
    fn a_file_swapped_removed_cleared_or_read_again_leaves_the_order() {
        let (mut s, tx_app, tx_wrk, a, w) = received(100);
        tail(&tx_app, vec![at(1, 0, "app 1"), at(2, 0, "app 2")]);
        s.pump();
        s.build(8, 2);
        tail(&tx_wrk, vec![at(1, 500, "wrk 1")]);
        s.pump();
        s.build(8, 2);
        assert_eq!(arrived(&s), vec![(a, 0), (a, 1), (w, 0)]);
        // Edit… swaps worker.log for another file: its lines go, the new file starts fresh.
        let (mut c, tx_c, _rc) = fake(100);
        c.name = "other.log".into();
        c.what = Follow::File("/var/log/other.log".into());
        let c_uid = c.uid;
        assert_eq!(s.swap(1, c), Some("worker.log".to_string()));
        assert_eq!(arrived(&s), vec![(a, 0), (a, 1)]);
        tail(&tx_c, vec![at(4, 0, "other 4")]);
        s.pump();
        assert_eq!(arrived(&s), vec![(a, 0), (a, 1), (c_uid, 1)], "places go on from the old file's");
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 1", "app 2", "other 4"]);
        // The file read again from scratch (a new Starting Time) starts again; the other file's lines stay.
        let (tx2, events) = async_channel::unbounded();
        let (commands, _r2) = async_channel::unbounded();
        assert!(s.reread(0, SourceHandle { events, commands }));
        assert_eq!(arrived(&s), vec![(c_uid, 1)]);
        tx2.try_send(SourceEvent::Tail { lines: vec![at(9, 0, "app 9")], generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["other 4", "app 9"]);
        // A file taken out takes its lines.
        assert!(s.remove(1).is_some());
        assert_eq!(arrived(&s).len(), 1);
        assert!(arrived(&s).iter().all(|&(u, _)| u == a));
        // Clear: the sequence starts again.
        assert_eq!(s.clear(), 1);
        assert!(arrived(&s).is_empty());
        append(&tx2, vec![at(10, 0, "app 10")]);
        s.pump();
        assert_eq!(arrived(&s).len(), 1);
    }

    #[test]
    fn a_dormant_space_keeps_the_order_lines_came_in() {
        let (mut s, tx_app, tx_wrk, _a, _w) = received(100);
        tail(&tx_app, vec![at(2, 0, "app 2")]);
        s.pump();
        s.build(8, 2);
        let before = arrived(&s);
        // No tab reads it: its sources are Paused and it reads nothing; the order stays.
        assert!(s.set_hidden(true));
        s.pump();
        assert_eq!(arrived(&s), before);
        assert!(s.set_hidden(false));
        // A line sent meanwhile comes with the next pump, after the rows there are.
        append(&tx_wrk, vec![at(1, 0, "wrk 1")]);
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["app 2", "wrk 1"]);
    }

    #[test]
    fn the_clock_offset_is_kept_but_applies_only_in_time() {
        let (mut s, tx_app, tx_wrk, _a, _w) = received(100);
        // api.log is on prod-1, worker.log on prod-2 (whose clock is 1.2 s slow).
        s.files[0].device = "prod-1".into();
        tail(&tx_app, vec!["2026-12-08 10:42:07.112 INFO api one".into()]);
        s.pump();
        s.build(8, 2);
        tail(&tx_wrk, vec!["2026-12-08 10:42:05.980 INFO payment two".into()]);
        s.pump();
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["api one", "payment two"]);
        // Received: set and kept, but it neither orders the rows nor shows (no build is asked for).
        assert!(s.set_clock_offset("prod-2", 1200));
        assert_eq!(s.clock_offset("prod-2"), 1200);
        assert_eq!((s.offset_for_row(0), s.offset_for_row(1)), (0, 0));
        assert!(s.build(8, 2).is_none());
        // Time: the offset applies as it was set; raw time takes it off, still kept.
        assert!(s.set_row_order(RowOrder::Time));
        assert_eq!((s.offset_for_row(0), s.offset_for_row(1)), (0, 1200));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["api one", "payment two"]);
        assert!(s.set_raw_time(true));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["payment two", "api one"]);
        assert!(s.set_raw_time(false));
        s.build(8, 2);
        // Back in Received it is ignored again, and still there.
        assert!(s.set_row_order(RowOrder::Received));
        assert_eq!((s.clock_offset("prod-2"), s.offset_for_row(1)), (1200, 0));
        assert_eq!(msgs(&s.build(8, 2).unwrap()), vec!["api one", "payment two"]);
    }

    #[test]
    fn a_live_space_is_sent_to_a_worker_and_back() {
        fn send<T: Send + 'static>() {}
        send::<std::sync::Arc<std::sync::Mutex<LiveSpace>>>();
        send::<Prepared>();
        send::<Plan>();
    }

    #[test]
    fn a_lost_connection_counts_its_tries_and_leaves_a_break() {
        let (f, tx, _rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(0, 2), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        tx.try_send(SourceEvent::Status(SourceStatus::Live)).unwrap();
        tx.try_send(SourceEvent::Break { kind: BreakKind::Disconnected }).unwrap();
        tx.try_send(SourceEvent::Status(SourceStatus::Reconnecting)).unwrap();
        tx.try_send(SourceEvent::Status(SourceStatus::Reconnecting)).unwrap();
        s.pump();
        assert_eq!(s.files[0].lost.as_ref().map(|l| l.tries), Some(2));
        assert_eq!(backoff(2), Duration::from_secs(2));
        assert_eq!(backoff(9), Duration::from_secs(30));
        tx.try_send(SourceEvent::Status(SourceStatus::Live)).unwrap();
        tx.try_send(SourceEvent::Append { lines: lines(2, 3), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        let sp = s.build(8, 2).unwrap();
        let rows = s.break_rows(&sp);
        assert!(rows.get(&2).is_some_and(|t| t.starts_with("prod-2 · connection lost")), "{rows:?}");
    }

    #[test]
    fn a_problem_shows_in_the_view_not_the_toast() {
        let (f, tx, _rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        s.add(f);
        tx.try_send(SourceEvent::Tail { lines: lines(0, 2), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        tx.try_send(SourceEvent::Status(SourceStatus::Live)).unwrap();
        // Connected: a Break after the lines held.
        tx.try_send(SourceEvent::Problem("resume not supported".into())).unwrap();
        s.pump();
        assert!(s.files[0].breaks.get(&2).is_some_and(|t| t.contains("resume not supported")), "{:?}", s.files[0].breaks);
        // Lost: why the last try failed, in the lost strip; no Break more,
        // and the next try keeps it.
        tx.try_send(SourceEvent::Status(SourceStatus::Reconnecting)).unwrap();
        tx.try_send(SourceEvent::Problem("auth failed".into())).unwrap();
        tx.try_send(SourceEvent::Status(SourceStatus::Reconnecting)).unwrap();
        s.pump();
        assert_eq!(s.files[0].lost.as_ref().and_then(|l| l.why.as_deref()), Some("auth failed"));
        assert_eq!(s.files[0].breaks.len(), 1, "{:?}", s.files[0].breaks);
    }

    /// A file of a Device (`name` on `device`), its source's sender, and the commands it was told.
    fn on(device: &str, name: &str, path: &str) -> (LiveFile, async_channel::Sender<SourceEvent>, async_channel::Receiver<SourceCommand>) {
        let (tx, events) = async_channel::unbounded();
        let (commands, rx) = async_channel::unbounded();
        let f = LiveFile::new(name.into(), device.into(), Follow::File(path.into()), SourceHandle { events, commands }, IndexOptions::default(), 100);
        (f, tx, rx)
    }

    /// The user cancels the sign-in dialog: the file stays waiting for a
    /// sign-in, the menus offer Reconnect, and Reconnect asks again (without
    /// closing and opening the tab).
    #[test]
    fn reconnect_asks_again_after_the_sign_in_was_cancelled() {
        use crate::live::{info_of, waits_to_reconnect};
        let (api, tx, rx) = on("prod-1", "api", "/var/log/api/app.log");
        let mut s = LiveSpace::new("api".into(), Limits::default());
        s.add(api);
        tx.try_send(SourceEvent::Status(SourceStatus::SignInRequired("prod-1".into()))).unwrap();
        s.pump();
        assert_eq!(s.take_sign_ins(), vec!["prod-1".to_string()], "asked once");
        assert!(s.take_sign_ins().is_empty(), "not asked again by itself after Cancel");
        assert!(waits_to_reconnect(&info_of(&s, None)), "the menus offer Reconnect");
        s.retry();
        assert!(matches!(rx.try_recv(), Ok(SourceCommand::Reconnect)));
        assert_eq!(s.take_sign_ins(), vec!["prod-1".to_string()], "Reconnect asks again");
    }

    #[test]
    fn a_device_that_drops_leaves_the_files_of_another_device_reading() {
        use crate::live::{device_states_of, info_of, lost_devices};
        let (api, tx1, _r1) = on("prod-1", "api", "/var/log/api/app.log");
        let (pay, tx2, _r2) = on("prod-2", "payment", "/srv/payment/app.log");
        let pay_lines = |from: usize, to: usize| -> Vec<String> { (from..to).map(|i| format!("2026-12-08 10:00:{:02}.500 INFO payment line {i}", i % 60)).collect() };
        let mut s = LiveSpace::new("checkout-prod".into(), Limits::default());
        s.add(api);
        s.add(pay);
        tx1.try_send(SourceEvent::Tail { lines: lines(0, 2), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        tx1.try_send(SourceEvent::Status(SourceStatus::Live)).unwrap();
        tx2.try_send(SourceEvent::Tail { lines: pay_lines(0, 2), generation: 0, bytes: vec![], end_offset: 0 }).unwrap();
        tx2.try_send(SourceEvent::Status(SourceStatus::Live)).unwrap();
        s.pump();
        assert!(s.files.iter().all(|f| f.status == SourceStatus::Live && f.lost.is_none()));
        // prod-2 drops (two tries fail); prod-1 keeps sending.
        tx2.try_send(SourceEvent::Break { kind: BreakKind::Disconnected }).unwrap();
        tx2.try_send(SourceEvent::Status(SourceStatus::Reconnecting)).unwrap();
        tx2.try_send(SourceEvent::Status(SourceStatus::Reconnecting)).unwrap();
        tx1.try_send(SourceEvent::Append { lines: lines(2, 4), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        assert!(s.pump());
        assert!(s.files[0].lost.is_none() && s.files[0].status == SourceStatus::Live, "prod-1 is not lost");
        assert_eq!(s.files[0].held(), 4, "prod-1 read on while prod-2 was down");
        assert_eq!(s.files[1].lost.as_ref().map(|l| l.tries), Some(2));
        assert_eq!(s.files[1].status, SourceStatus::Reconnecting);
        // Each Device has its own state; only prod-2 is reconnecting.
        let info = info_of(&s, None);
        assert!(super::super::waits_to_reconnect(&info), "a lost file: the menus offer Reconnect");
        assert_eq!(device_states_of(&info), vec![("prod-1".to_string(), SourceStatus::Live), ("prod-2".to_string(), SourceStatus::Reconnecting)]);
        assert_eq!(lost_devices(&info).iter().map(|(d, _, _)| d.as_str()).collect::<Vec<_>>(), vec!["prod-2"]);
        assert!(s.files[0].breaks.is_empty(), "no Break for prod-1: {:?}", s.files[0].breaks);
        // prod-2 is back: a Break above its next line, and only its own.
        tx2.try_send(SourceEvent::Status(SourceStatus::Live)).unwrap();
        tx2.try_send(SourceEvent::Append { lines: pay_lines(2, 3), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        tx1.try_send(SourceEvent::Append { lines: lines(4, 5), bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        let sp = s.build(8, 2).unwrap();
        let rows = s.break_rows(&sp);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows.values().all(|t| t.starts_with("prod-2 · connection lost")), "{rows:?}");
        assert!(s.files[0].breaks.is_empty());
        let info = info_of(&s, None);
        assert!(device_states_of(&info).iter().all(|(_, st)| *st == SourceStatus::Live));
        assert!(lost_devices(&info).is_empty());
    }

    // ── Remote Cache (live-remote-cache 2.6) ─────────────────────────────

    /// A folder of its own under the temp folder, removed when dropped.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("log_nsh-held-{tag}-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn file_target() -> log_core::remote::cache::CacheTarget {
        log_core::remote::cache::CacheTarget::File { path: "prod-2\0/var/log/app.log".into() }
    }

    /// `fake(window)` keeping its lines in a Remote Cache under `root`.
    fn cached_fake(window: usize, root: &std::path::Path) -> (LiveFile, async_channel::Sender<SourceEvent>, async_channel::Receiver<SourceCommand>) {
        let (f, tx, rx) = fake(window);
        let f = f.with_cache(&root.join("1").join("app"), file_target(), "1", (window / 10).max(1));
        assert!(f.cached());
        (f, tx, rx)
    }

    /// What a space shows: its rows, its Breaks by row, and each file's
    /// place among every line it held and the Break above its oldest line.
    fn shown(s: &mut LiveSpace) -> (Vec<String>, BTreeMap<usize, String>, Vec<i64>, Vec<Top>) {
        let sp = s.build(8, 2).unwrap_or_else(|| s.built.clone().unwrap());
        let limits = s.limits;
        (msgs(&sp), s.break_rows(&sp), s.files.iter().map(|f| f.first).collect(), s.files.iter().map(|f| f.top(&limits)).collect())
    }

    #[test]
    fn a_remote_cache_shows_the_same_rows_as_memory() {
        let root = TempDir::new("same");
        let limits = Limits { window: 20, step: 10, full: 1_000 };
        let (mem, tx_m, _rx_m) = fake(20);
        let (disk, tx_d, _rx_d) = cached_fake(20, &root.0);
        let mut a = LiveSpace::new("a".into(), limits);
        let mut b = LiveSpace::new("b".into(), limits);
        a.add(mem);
        b.add(disk);
        let lens = |l: &[String]| l.iter().map(|x| x.len() as u32 + 1).collect::<Vec<_>>();
        let both = |ev: SourceEvent, a: &mut LiveSpace, b: &mut LiveSpace| {
            tx_m.try_send(ev.clone()).unwrap();
            tx_d.try_send(ev).unwrap();
            a.pump();
            b.pump();
            let (x, y) = (shown(a), shown(b));
            assert_eq!(x, y);
            x
        };
        let l = lines(100, 105);
        both(SourceEvent::Tail { lines: l.clone(), generation: 0, bytes: lens(&l), end_offset: 0 }, &mut a, &mut b);
        let l = lines(95, 100);
        both(SourceEvent::Backfill { lines: l.clone(), generation: 0, bytes: lens(&l) }, &mut a, &mut b);
        let l = lines(105, 112);
        both(SourceEvent::Append { lines: l.clone(), bytes: lens(&l), streams: None, arrival_ms: None }, &mut a, &mut b);
        both(SourceEvent::Checkpoint { generation: 0, inode: Some(1), server_end: 999, head_hash: 1, tail_hash: 2 }, &mut a, &mut b);
        let l = lines(90, 92);
        both(SourceEvent::Earlier { start: Some(EarlierStart::new("app.log.1", None)), lines: l.clone(), bytes: lens(&l), last_line_no: Some(2), reached_start: true }, &mut a, &mut b);
        both(SourceEvent::Break { kind: BreakKind::Rotated }, &mut a, &mut b);
        // Past the Live Window (20 × 1.1): the oldest lines leave, from the Rotated File first.
        let l = lines(112, 125);
        let (rows, _, first, top) = both(SourceEvent::Append { lines: l.clone(), bytes: lens(&l), streams: None, arrival_ms: None }, &mut a, &mut b);
        assert_eq!(rows.len(), 20, "{rows:?}");
        assert!(first[0] > 0);
        assert_eq!(top[0], Top::Left);
        // Load more reads older lines above.
        a.load_more(Some(3));
        b.load_more(Some(3));
        let l = lines(85, 88);
        let (rows, ..) = both(SourceEvent::Backfill { lines: l.clone(), generation: 0, bytes: lens(&l) }, &mut a, &mut b);
        assert_eq!(rows.len(), 23);
        // Clear, then a new line.
        a.clear();
        b.clear();
        assert_eq!(shown(&mut a), shown(&mut b));
        let l = lines(125, 126);
        let (rows, _, _, top) = both(SourceEvent::Append { lines: l.clone(), bytes: lens(&l), streams: None, arrival_ms: None }, &mut a, &mut b);
        assert_eq!(rows.len(), 1);
        assert!(matches!(top[0], Top::Cleared { .. }));
    }

    #[test]
    fn a_remote_caches_lines_are_not_in_memory() {
        let root = TempDir::new("ram");
        let (mut f, tx, _rx) = cached_fake(100, &root.0);
        tail(&tx, lines(0, 50));
        let limits = Limits::default();
        while let Ok(ev) = f.handle.events.try_recv() {
            f.apply(ev, &limits);
        }
        assert_eq!(f.held(), 50);
        assert_eq!(f.held_bytes(), 0, "the text is on disk");
        assert!(f.cache_dir().is_some_and(|d| d.join("meta.json").exists()));
        // The same lines in memory count their bytes.
        let (mut m, tx, _rx) = fake(100);
        tail(&tx, lines(0, 50));
        while let Ok(ev) = m.handle.events.try_recv() {
            m.apply(ev, &limits);
        }
        assert!(m.held_bytes() > 0);
        assert_eq!(f.bytes(), m.bytes(), "read back from disk as written");
    }

    #[cfg(unix)]
    #[test]
    fn a_remote_cache_that_cannot_be_written_stops_the_file_and_keeps_its_rows() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = TempDir::new("ro");
        let (f, tx, rx) = cached_fake(20, &root.0);
        let mut s = LiveSpace::new("a".into(), Limits { window: 20, step: 10, full: 1_000 });
        s.add(f);
        tail(&tx, lines(0, 2));
        s.pump();
        let before = shown(&mut s).0;
        assert_eq!(before.len(), 2);
        // Its Generation's folder can no longer be written: the next segment cannot be made.
        let gen_dir = s.files[0].cache_dir().unwrap().join("gen-0");
        std::fs::set_permissions(&gen_dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        tail(&tx, lines(2, 4));
        tail(&tx, lines(4, 6));
        s.pump();
        std::fs::set_permissions(&gen_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let notices = s.take_notices();
        assert_eq!(notices.len(), 1, "said once: {notices:?}");
        assert!(notices[0].starts_with("app.log is not read any further: could not write its Remote Cache ("), "{}", notices[0]);
        assert!(s.take_notices().is_empty());
        assert!(matches!(s.files[0].status, SourceStatus::Error(_)));
        assert!(std::iter::from_fn(|| rx.try_recv().ok()).any(|c| c == SourceCommand::Close));
        // What it had stays shown; nothing more is taken in.
        assert_eq!(shown(&mut s).0, before);
        tail(&tx, lines(6, 8));
        s.pump();
        assert_eq!(shown(&mut s).0.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_remote_cache_that_cannot_be_opened_says_so() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = TempDir::new("noopen");
        std::fs::set_permissions(&root.0, std::fs::Permissions::from_mode(0o500)).unwrap();
        let (f, _tx, rx) = fake(20);
        let mut f = f.with_cache(&root.0.join("1").join("app"), file_target(), "1", 2);
        std::fs::set_permissions(&root.0, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!f.cached());
        assert!(f.notice.take().is_some_and(|n| n.contains("could not write its Remote Cache")));
        assert!(matches!(f.status, SourceStatus::Error(_)));
        assert_eq!(rx.try_recv().ok(), Some(SourceCommand::Close));
    }

    /// `fake(100)` for `path`, keeping its lines in a Remote Cache under `root`.
    fn cached_at(root: &std::path::Path, path: &str, dir: &str) -> (LiveFile, async_channel::Sender<SourceEvent>, async_channel::Receiver<SourceCommand>) {
        let (mut f, tx, rx) = fake(100);
        f.what = Follow::File(path.into());
        f.name = key_of_path(path);
        let target = log_core::remote::cache::CacheTarget::File { path: format!("prod-2\0{path}") };
        let f = f.with_cache(&root.join("1").join(dir), target, "1", 10);
        (f, tx, rx)
    }

    #[test]
    fn a_file_leaving_its_log_space_takes_its_remote_cache_with_it() {
        let root = TempDir::new("leave");
        let (a, tx_a, _ra) = cached_at(&root.0, "/var/log/a.log", "a");
        let (b, tx_b, _rb) = cached_at(&root.0, "/var/log/b.log", "b");
        let (c, tx_c, _rc) = cached_at(&root.0, "/var/log/c.log", "c");
        let (dir_a, dir_b, dir_c) = (a.cache_dir().unwrap(), b.cache_dir().unwrap(), c.cache_dir().unwrap());
        let mut s = LiveSpace::new("x".into(), Limits::default());
        s.add(a);
        s.add(b);
        s.add(c);
        for tx in [&tx_a, &tx_b, &tx_c] {
            tail(tx, lines(0, 5));
        }
        s.pump();
        // Remove from Log Space: its folder goes.
        assert_eq!(s.remove(1), Some("b.log".to_string()));
        assert!(!dir_b.exists() && dir_a.is_dir() && dir_c.is_dir());
        // Edit… to another path: the old file's folder goes, the new one has its own.
        let (d, _td, _rd) = cached_at(&root.0, "/var/log/d.log", "d");
        let dir_d = d.cache_dir().unwrap();
        assert_eq!(s.swap(1, d), Some("c.log".to_string()));
        assert!(!dir_c.exists() && dir_d.is_dir());
        // Edit… of the Starting Time only: the same folder, emptied, read again.
        let (events, _tx2) = {
            let (tx, events) = async_channel::unbounded();
            (events, tx)
        };
        let (commands, _rx2) = async_channel::unbounded();
        assert!(s.reread(0, SourceHandle { events, commands }));
        assert!(dir_a.is_dir());
        assert_eq!(s.files[0].held(), 0);
        assert_eq!(log_core::remote::cache::read_meta(&dir_a).map(|m| m.generations.iter().map(|g| g.lines()).sum::<usize>()).unwrap_or(0), 0);
    }

    #[test]
    fn a_sleeping_space_keeps_its_lines_on_disk_and_reads_on_from_its_checkpoint() {
        let root = TempDir::new("sleep");
        let (f, tx, _rx) = cached_fake(20, &root.0);
        let mut s = LiveSpace::new("a".into(), Limits { window: 20, step: 10, full: 1_000 });
        s.add(f);
        let l = lines(0, 5);
        let lens: Vec<u32> = l.iter().map(|x| x.len() as u32 + 1).collect();
        let end: u64 = lens.iter().map(|&n| u64::from(n)).sum();
        tx.try_send(SourceEvent::Tail { lines: l, generation: 0, bytes: lens, end_offset: end }).unwrap();
        tx.try_send(SourceEvent::Checkpoint { generation: 0, inode: Some(3), server_end: end, head_hash: 1, tail_hash: 2 }).unwrap();
        // Two lines after the Checkpoint: the next source sends them again.
        tail(&tx, lines(5, 7));
        s.pump();
        let before = shown(&mut s).0;
        assert_eq!(before.len(), 7);
        assert!(s.can_sleep());
        s.sleep();
        assert!(s.dormant && s.plan().is_none() && !s.pump());
        assert_eq!(s.files[0].held(), 5, "the lines after the Checkpoint went");
        assert_eq!(s.files[0].parsed.len(), 0, "no Line Index while Dormant");
        // Woken: indexed again from disk; the new source reads on from the Checkpoint.
        let mut asked = None;
        s.wake(|_, resume| {
            asked = resume;
            let (_tx, events) = async_channel::unbounded();
            let (commands, _rx) = async_channel::unbounded();
            Ok(SourceHandle { events, commands })
        });
        let resume = asked.expect("a resume point");
        assert_eq!(resume.server_end(), end);
        assert_eq!(resume.held_start(), Some(0), "held from the file's first byte");
        assert_eq!(shown(&mut s).0, before[..5].to_vec());
        assert_eq!(s.files[0].first, 0, "places kept");
    }

    /// Task 6.1 of live-remote-cache: memory and timings of a Live File of
    /// `PROBE_LINES` lines (default 1.000.000) with a Live Window of
    /// `PROBE_WINDOW` (default 100.000), its text in memory or (`PROBE_CACHE=1`)
    /// in a Remote Cache. Run one at a time:
    /// `PROBE_CACHE=1 cargo test --lib probe_remote_cache -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn probe_remote_cache() {
        fn rss_mb() -> f64 {
            let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
            String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().unwrap_or(0.0) / 1024.0
        }
        let env = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let (total, window) = (env("PROBE_LINES", 1_000_000), env("PROBE_WINDOW", 100_000));
        let cache = std::env::var("PROBE_CACHE").is_ok_and(|v| v == "1");
        let root = TempDir::new("probe");
        let limits = Limits { window, step: window, full: total * 2 };
        let (f, tx, _rx) = if cache { cached_fake(window, &root.0) } else { fake(window) };
        let mut s = LiveSpace::new("probe".into(), limits);
        s.add(f);
        let start_rss = rss_mb();
        let t = std::time::Instant::now();
        let (mut end, mut cuts, mut cut_ms) = (0u64, 0usize, Vec::new());
        let batch = 10_000;
        for at in (0..total).step_by(batch) {
            let l = lines(at, (at + batch).min(total));
            let lens: Vec<u32> = l.iter().map(|x| x.len() as u32 + 1).collect();
            end += lens.iter().map(|&n| u64::from(n)).sum::<u64>();
            tx.try_send(SourceEvent::Tail { lines: l, generation: 0, bytes: lens, end_offset: end }).unwrap();
            tx.try_send(SourceEvent::Checkpoint { generation: 0, inode: Some(3), server_end: end, head_hash: 1, tail_hash: 2 }).unwrap();
            let before = s.files[0].held();
            let p = std::time::Instant::now();
            s.pump();
            if s.files[0].held() < before + batch {
                cuts += 1;
                cut_ms.push(p.elapsed().as_secs_f64() * 1000.0);
            }
        }
        let fill = t.elapsed();
        let _ = s.build(64, 8);
        let held_rss = rss_mb();
        let worst = cut_ms.iter().cloned().fold(0.0, f64::max);
        let mean = if cut_ms.is_empty() { 0.0 } else { cut_ms.iter().sum::<f64>() / cut_ms.len() as f64 };
        println!(
            "probe {} lines={total} window={window}: held={} fill={:.0} ms, cuts={cuts} (pump with cut: mean {mean:.0} ms, worst {worst:.0} ms), rss {start_rss:.0} -> {held_rss:.0} MB (+{:.0}), held_bytes={}",
            if cache { "cache" } else { "memory" },
            s.files[0].held(),
            fill.as_secs_f64() * 1000.0,
            held_rss - start_rss,
            s.files[0].held_bytes()
        );
        if cache {
            let t = std::time::Instant::now();
            s.sleep();
            let slept = t.elapsed();
            let asleep_rss = rss_mb();
            let t = std::time::Instant::now();
            s.wake(|_, _| {
                let (_tx, events) = async_channel::unbounded();
                let (commands, _rx) = async_channel::unbounded();
                Ok(SourceHandle { events, commands })
            });
            let woke = t.elapsed();
            let t = std::time::Instant::now();
            let built = s.build(64, 8).map(|b| b.len()).unwrap_or(0);
            let build = t.elapsed();
            println!(
                "probe cache sleep {:.0} ms (rss {asleep_rss:.0} MB), wake (index again) {:.0} ms, first build {:.0} ms of {built} rows, rss {:.0} MB",
                slept.as_secs_f64() * 1000.0,
                woke.as_secs_f64() * 1000.0,
                build.as_secs_f64() * 1000.0,
                rss_mb()
            );
        }
    }

    // ---- A Logcat with Advanced options (openspec logcat-advanced).

    fn logcat_fake(spec: crate::device::LogcatSpec) -> (LiveFile, async_channel::Sender<SourceEvent>, async_channel::Receiver<SourceCommand>) {
        let (tx, events) = async_channel::unbounded();
        let (commands, rx) = async_channel::unbounded();
        let f = LiveFile::new("logcat".into(), "pixel-7".into(), Follow::Logcat(spec), SourceHandle { events, commands }, IndexOptions::default(), 100);
        (f, tx, rx)
    }

    fn lost_and_back(spec: crate::device::LogcatSpec) -> String {
        let (f, tx, _rx) = logcat_fake(spec);
        let mut s = LiveSpace::new("pixel-7".into(), Limits::default());
        s.add(f);
        tx.try_send(SourceEvent::Status(SourceStatus::Live)).unwrap();
        tx.try_send(SourceEvent::Status(SourceStatus::Reconnecting)).unwrap();
        tx.try_send(SourceEvent::Status(SourceStatus::Live)).unwrap();
        s.pump();
        s.files[0].breaks.values().next().cloned().unwrap_or_default()
    }

    #[test]
    fn a_logcat_with_no_dates_says_it_reads_from_now_on_after_a_lost_connection() {
        use log_core::adb::advanced::{LogcatAdvanced, LogcatLayout, LogcatTime};
        let with = |advanced| crate::device::LogcatSpec { advanced, ..Default::default() };
        for advanced in [
            LogcatAdvanced { layout: LogcatLayout::Brief, ..Default::default() },
            LogcatAdvanced { layout: LogcatLayout::Raw, ..Default::default() },
            LogcatAdvanced { time: LogcatTime::SinceBoot, ..Default::default() },
        ] {
            let text = lost_and_back(with(advanced));
            assert!(text.starts_with("pixel-7 · connection lost") && text.ends_with("it reads from now on: lines in between may be missing"), "{text}");
        }
        // With dates it resumes by time, as before.
        for advanced in [LogcatAdvanced::default(), LogcatAdvanced { layout: LogcatLayout::Time, time: LogcatTime::Us, ..Default::default() }] {
            let text = lost_and_back(with(advanced));
            assert!(text.ends_with("it read on where it stopped"), "{text}");
        }
    }

    #[test]
    fn editing_a_logcat_leaves_a_break_with_what_it_reads_now() {
        use log_core::adb::advanced::LogcatAdvanced;
        let (f, tx, _rx) = logcat_fake(crate::device::LogcatSpec::default());
        let mut s = LiveSpace::new("pixel-7".into(), Limits::default());
        s.add(f);
        tx.try_send(SourceEvent::Append { lines: vec!["I/tag( 1): before".into()], bytes: vec![], streams: None, arrival_ms: None }).unwrap();
        s.pump();
        // Edit… gave the Logcat its new options; the source then says the command changed.
        s.files[0].what = Follow::Logcat(crate::device::LogcatSpec { advanced: LogcatAdvanced { device_filter: "OkHttp:D *:S".into(), ..Default::default() }, ..Default::default() });
        tx.try_send(SourceEvent::CommandChanged { from: "pixel-7:logcat".into(), to: "pixel-7:logcat · advanced".into() }).unwrap();
        assert!(s.pump());
        let text = s.files[0].breaks.get(&1).cloned().unwrap_or_default();
        assert!(text.ends_with("now reads main, system, crash · filtered on the device: OkHttp:D *:S"), "{text}");
        // A Command that is not a Logcat has no such Break (its Break comes from its own Edit…).
        let (f, tx, _rx) = fake(100);
        let mut s = LiveSpace::new("prod-2".into(), Limits::default());
        s.add(f);
        tx.try_send(SourceEvent::CommandChanged { from: "a".into(), to: "b".into() }).unwrap();
        s.pump();
        assert!(s.files[0].breaks.is_empty());
    }

    #[test]
    fn a_log_terminals_runs_leave_breaks_in_their_own_words() {
        let (f, tx, _rx) = fake(100);
        let mut s = LiveSpace::new("This Mac".into(), Limits::default());
        s.add(f);
        let marker = |text: &str, starts_generation| SourceEvent::Marker { text: text.into(), starts_generation };
        tx.try_send(marker("▶ docker logs -f api · ~/app", true)).unwrap();
        tx.try_send(SourceEvent::Append { lines: vec!["a1".into(), "a2".into()], bytes: vec![], streams: None, arrival_ms: Some(0) }).unwrap();
        tx.try_send(marker("stopped · exit 130", false)).unwrap();
        tx.try_send(marker("▶ docker logs -f worker · ~/app", true)).unwrap();
        tx.try_send(SourceEvent::Append { lines: vec!["w1".into()], bytes: vec![], streams: None, arrival_ms: Some(1) }).unwrap();
        s.pump();
        let breaks = &s.files[0].breaks;
        assert_eq!(breaks.get(&0).map(String::as_str), Some("▶ docker logs -f api · ~/app"), "{breaks:?}");
        // The end of one Run and the start of the next sit on one Break, above the new lines.
        assert_eq!(breaks.get(&2).map(String::as_str), Some("stopped · exit 130 · ▶ docker logs -f worker · ~/app"), "{breaks:?}");
        assert_eq!(s.files[0].held(), 3);
    }

    #[test]
    fn whole_runs_go_to_the_next_break() {
        let breaks: BTreeMap<usize, String> = [(0, "a".to_string()), (5, "b".to_string()), (10, "c".to_string())].into();
        // 3 lines over: the first Run (5 lines) goes whole.
        assert_eq!(whole_runs(&breaks, 3, 15), 5);
        // Exactly at a Break: that many.
        assert_eq!(whole_runs(&breaks, 5, 15), 5);
        // Past the last Break: the Run that runs now is all that is left, so just what is over.
        assert_eq!(whole_runs(&breaks, 12, 15), 12);
        // No Breaks: just what is over.
        assert_eq!(whole_runs(&BTreeMap::new(), 4, 15), 4);
    }

    #[test]
    fn a_log_terminal_keeps_whole_runs_in_its_live_window() {
        let (tx, events) = async_channel::unbounded();
        let (commands, _rx) = async_channel::unbounded();
        let f = LiveFile::new("Terminal".into(), "This computer".into(), Follow::Terminal, SourceHandle { events, commands }, IndexOptions::default(), 10);
        let mut s = LiveSpace::new("Terminal".into(), Limits { window: 10, step: 10, full: 100 });
        s.add(f);
        let marker = |text: &str| SourceEvent::Marker { text: text.into(), starts_generation: true };
        let append = |from: usize, to: usize| SourceEvent::Append { lines: (from..to).map(|i| format!("l{i}")).collect(), bytes: vec![], streams: None, arrival_ms: Some(0) };
        // Three Runs of five lines: 15 held is past the window (10 and a tenth).
        tx.try_send(marker("▶ one")).unwrap();
        tx.try_send(append(0, 5)).unwrap();
        tx.try_send(marker("▶ two")).unwrap();
        tx.try_send(append(5, 10)).unwrap();
        tx.try_send(marker("▶ three")).unwrap();
        tx.try_send(append(10, 15)).unwrap();
        s.pump();
        let breaks: Vec<(usize, &str)> = s.files[0].breaks.iter().map(|(at, t)| (*at, t.as_str())).collect();
        assert_eq!(breaks.len(), 2, "the first Run left whole, with its Break: {breaks:?}");
        assert!(breaks[0].0 == 0 && breaks[0].1.contains("two") && breaks[1].0 == 5 && breaks[1].1.contains("three"), "{breaks:?}");
        assert_eq!(s.files[0].held(), 10);
    }

    #[test]
    fn clear_on_a_log_terminal_can_be_put_back_below_what_was_written_since() {
        let (tx, events) = async_channel::unbounded();
        let (commands, _rx) = async_channel::unbounded();
        let f = LiveFile::new("Terminal".into(), "This computer".into(), Follow::Terminal, SourceHandle { events, commands }, IndexOptions::default(), 100);
        let mut s = LiveSpace::new("Terminal".into(), Limits { window: 100, step: 10, full: 1000 });
        s.add(f);
        let marker = |text: &str| SourceEvent::Marker { text: text.into(), starts_generation: true };
        let append = |lines: &[&str]| SourceEvent::Append { lines: lines.iter().map(|l| l.to_string()).collect(), bytes: vec![], streams: None, arrival_ms: Some(0) };
        tx.try_send(marker("▶ one")).unwrap();
        tx.try_send(append(&["a1", "a2", "a3"])).unwrap();
        s.pump();
        let kept = s.text_to_keep();
        assert_eq!(kept.len(), 1);
        assert_eq!(s.clear(), 3);
        assert_eq!(s.files[0].held(), 0);
        // The command that still runs writes on.
        tx.try_send(append(&["b1", "b2"])).unwrap();
        s.pump();
        assert_eq!(s.files[0].held(), 2);
        assert_eq!(s.put_back(&kept), 3);
        assert_eq!(s.files[0].held(), 5);
        let text = String::from_utf8(s.files[0].bytes()).unwrap();
        assert!(text.contains("a1") && text.find("a3").unwrap() < text.find("b1").unwrap(), "{text:?}");
        assert_eq!(s.files[0].breaks.get(&0).map(String::as_str), Some("▶ one"), "{:?}", s.files[0].breaks);
        // Nothing to put back for a file that is not a Log Terminal.
        let (f2, _tx2, _rx2) = fake(100);
        let mut s2 = LiveSpace::new("api".into(), Limits::default());
        s2.add(f2);
        assert!(s2.text_to_keep().is_empty());
    }
}
