//! Indexing (decision 7): a file's Line Index, `LineMeta`, Filter columns
//! and column widths built in the background, published as they grow.
//!
//! 1. A reader thread reads the source in blocks (a small first one so the
//!    first lines show early, then 4 MiB), each ending at a line break, at
//!    most four ahead of the workers.
//! 2. Workers read the lines of a block in parallel: their metadata and
//!    their column values (`ChunkColumns`).
//! 3. The blocks are added in file order, which settles the lines at the
//!    top of a block that continue a line of the block before.
//!
//! Each added block is published to `Indexed` at once; `Progress` tells a
//! listener, at most every 50 ms (and for the first and last block). A
//! cancelled Indexing keeps the lines added so far.

use super::fast;
use super::line_index::{line_text, split_lines};
use super::meta::{RawMeta, micros, seconds};
use super::{FileIndex, ByteSource};
use crate::column::FieldMaxChars;
use crate::filter_index::{ChunkColumns, FilterIndex, LineFacts, Overflowed};
use crate::log_format::CompiledFormat;
use crate::model::LogEntry;
use crate::parser::text::{LineConfig, parse_line_with};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::time::{Duration, Instant};

/// The first block, small so the first screen comes early.
const FIRST_READ: usize = 256 << 10;
/// Every later block.
const READ_BLOCK: usize = super::READ_BLOCK;
/// Blocks read ahead of the workers.
const READ_AHEAD: usize = 4;
/// Lines that must read alike both ways before a file locks on the fast
/// reader.
const LOCK_LINES: usize = 64;
/// How often `Progress` is sent at most.
const PUBLISH_EVERY: Duration = Duration::from_millis(50);

/// How a file's lines are read.
#[derive(Clone, Default)]
pub struct IndexOptions {
    /// The Log Format of the file (`None`: Auto-detect).
    pub format: Option<Arc<CompiledFormat>>,
    /// The Detected Fields turned on.
    pub config: Arc<LineConfig>,
    /// Never lock on the fast reader (to check it against Auto-detect).
    pub no_lock: bool,
    /// Read blocks of this many bytes instead (tests cross block edges).
    pub block_bytes: Option<usize>,
    /// The Arrival Times of the lines of a Live file whose lines have none
    /// of their own (`None`: the lines read as written).
    pub arrival: Option<Arc<super::arrival::ArrivalTable>>,
    /// Bytes indexed so far, incremented as ordered blocks land.
    pub progress: Option<Arc<AtomicU64>>,
}

/// What Indexing has built so far.
#[derive(Debug, Default)]
pub struct IndexedData {
    pub file: FileIndex,
    pub(crate) filter: FilterIndex,
    pub(crate) max_chars: FieldMaxChars,
}

impl IndexedData {
    /// Timestamp of line `row` as the Time Range sees it: its own, else the
    /// one of the line above that has one; none before the first.
    pub(crate) fn effective_timestamp(&self, row: usize) -> Option<f64> {
        let first = self.filter.first_timed_row()?;
        let meta = self.file.meta.get(row).filter(|_| row >= first)?;
        (meta.ts_us != crate::index::meta::NO_TIME).then(|| crate::index::meta::seconds(meta.ts_us))
    }
}

/// How an Indexing ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    Done,
    /// Cancelled: the lines read before stay.
    Cancelled,
    /// The source could not be read on; the lines read before stay.
    Failed(String),
}

/// Indexing's state, shared with whoever shows the file.
#[derive(Debug, Default)]
pub struct Indexed {
    /// Readers take it with `read` (a `RecursiveRwLock`): a view holds it while the rows
    /// it reads lock it again, and a plain read would wait behind a writer
    /// waiting for the view.
    pub data: parking_lot::RecursiveRwLock<IndexedData>,
    /// Bytes of the source when Indexing started.
    total: std::sync::atomic::AtomicU64,
    /// Whether the file locked on the fast reader.
    pub(crate) locked: AtomicBool,
    /// The file starts with a UTF-16 byte order mark: it is not indexed
    /// (`index::encoding`), and has no lines.
    utf16: AtomicBool,
}

impl Indexed {
    /// What an Indexing that ended built.
    pub(crate) fn from_data(data: IndexedData) -> Self {
        let total = data.file.lines.end();
        Self {
            data: parking_lot::RecursiveRwLock::new(data),
            total: std::sync::atomic::AtomicU64::new(total),
            ..Self::default()
        }
    }

    /// Whether the file starts with a UTF-16 byte order mark: it has no lines.
    pub fn is_utf16(&self) -> bool {
        self.utf16.load(Ordering::Acquire)
    }

    pub(crate) fn set_utf16(&self) {
        self.utf16.store(true, Ordering::Release);
    }

    /// Take what an Index Cache kept of the file (`persist-line-index`):
    /// Indexing is done, of a source of `total` bytes.
    pub fn take_saved(&self, saved: super::cache::Saved, total: u64) {
        *self.data.write() = saved.data;
        self.locked.store(saved.locked, Ordering::Release);
        self.total.store(total, Ordering::Release);
    }
}

/// What a listener hears: the lines indexed so far, and how far through the
/// source; `outcome` once it ended.
#[derive(Debug, Clone, PartialEq)]
struct Progress {
    lines: usize,
    bytes: u64,
    total: u64,
    outcome: Option<Outcome>,
}

/// Index all of `source` on the calling thread, the same way.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn index_all(source: &dyn ByteSource, options: &IndexOptions) -> (IndexedData, Outcome) {
    let (data, outcome, _) = index_all_utf16(source, options);
    (data, outcome)
}

/// [`index_all`], and whether the file starts with a UTF-16 byte order mark
/// (then it has no lines).
pub(crate) fn index_all_utf16(source: &dyn ByteSource, options: &IndexOptions) -> (IndexedData, Outcome, bool) {
    let indexed = Indexed::default();
    let (tx, _rx) = async_channel::unbounded();
    let outcome = run(source, options, &indexed, &AtomicBool::new(false), &tx);
    source.release();
    let utf16 = indexed.is_utf16();
    (indexed.data.into_inner(), outcome, utf16)
}

/// A line's metadata and facts, read the fast way when the file locked on
/// it and the line allows, else by the app's parser.
fn read_line(
    text: &str,
    options: &IndexOptions,
    locked: bool,
    each: &mut dyn FnMut(RawMeta, &LineFacts),
) -> bool {
    if locked {
        if let Some(facts) = fast::read_line(text, &options.config) {
            let raw = RawMeta {
                has_time: true,
                ts_us: facts.timestamp.map(micros),
                level: facts.level,
                not_utf8: false,
                arrival: false,
            };
            each(raw, &facts);
            return true;
        }
    }
    let event = parse_line_with(0, text, options.format.as_deref());
    let mut entry = LogEntry::from_event(event);
    entry.extra = options.config.extra_spans(&entry);
    let facts = LineFacts::of_entry(&entry);
    each(RawMeta::of_entry(&entry), &facts);
    false
}

/// Whether the lines of `head` read alike the fast way and by the app's
/// parser: `LOCK_LINES` of them do, and none differs. Lines the fast reader
/// leaves (a stack trace, a blank line) do not count either way. The file
/// then locks on the fast reader.
fn decide_lock(head: &[u8], options: &IndexOptions) -> bool {
    if options.no_lock || options.format.is_some() {
        return false;
    }
    let mut lines: Vec<&[u8]> = split_lines(head).collect();
    // The last line of the head may be cut off.
    if !head.ends_with(b"\n") {
        lines.pop();
    }
    let mut alike = 0;
    for bytes in lines {
        let text = String::from_utf8_lossy(line_text(bytes));
        let Some(fast) = fast::read_line(&text, &options.config) else { continue };
        let mut same = false;
        read_line(&text, options, false, &mut |_, slow| same = *slow == fast);
        if !same {
            return false;
        }
        alike += 1;
        if alike == LOCK_LINES {
            return true;
        }
    }
    false
}

struct Block {
    seq: usize,
    data: Vec<u8>,
    /// The number of its first line (0-based); only counted when the lines
    /// may have Arrival Times.
    first_line: usize,
}

/// How many lines `data` holds (the last one may have no line break).
fn count_lines(data: &[u8]) -> usize {
    memchr::memchr_iter(b'\n', data).count() + usize::from(!data.is_empty() && !data.ends_with(b"\n"))
}

struct BlockOut {
    seq: usize,
    lens: Vec<u64>,
    metas: Vec<RawMeta>,
    columns: ChunkColumns,
}

fn index_block(block: Block, options: &IndexOptions, locked: bool, overflowed: Overflowed) -> BlockOut {
    let mut out = BlockOut { seq: block.seq, lens: Vec::new(), metas: Vec::new(), columns: ChunkColumns::new(overflowed) };
    let mut arrival = options.arrival.as_ref().and_then(|table| table.cursor(block.first_line));
    for (i, bytes) in split_lines(&block.data).enumerate() {
        out.lens.push(bytes.len() as u64);
        let text = String::from_utf8_lossy(line_text(bytes));
        let not_utf8 = matches!(text, Cow::Owned(_));
        let at = arrival.as_mut().and_then(|cursor| cursor.at(block.first_line + i));
        let (metas, columns) = (&mut out.metas, &mut out.columns);
        read_line(&text, options, locked, &mut |raw, facts| match at {
            // A line with an Arrival Time: that is its time, whatever its text says.
            Some(us) => {
                let shown = super::arrival::arrival_text(us);
                let mut timed = facts.clone();
                timed.has_time = true;
                timed.timestamp = Some(seconds(us));
                timed.time_str = &shown;
                metas.push(RawMeta { not_utf8, has_time: true, ts_us: Some(us), arrival: true, ..raw });
                columns.push(&timed);
            }
            None => {
                metas.push(RawMeta { not_utf8, ..raw });
                columns.push(facts);
            }
        });
    }
    out
}

/// Lines read and parsed, to be added to a file's index (`add_more`): the
/// reading needs no lock on the index, the adding a short one.
pub(crate) struct MoreLines(BlockOut);

/// Read the lines of `bytes` as Indexing would, for an index whose columns
/// overflowed as `overflowed` says; `first_line` is the number of the first
/// of them (0-based, for their Arrival Times).
pub(crate) fn read_more(bytes: Vec<u8>, options: &IndexOptions, locked: bool, overflowed: Overflowed, first_line: usize) -> MoreLines {
    MoreLines(index_block(Block { seq: 0, data: bytes, first_line }, options, locked, overflowed))
}

/// Add lines read by `read_more` after those `data` holds.
pub(crate) fn add_more(data: &mut IndexedData, more: MoreLines) {
    add_block(data, more.0);
}

fn add_block(data: &mut IndexedData, out: BlockOut) {
    let continues = data.file.meta.continues();
    data.max_chars.merge(&out.columns.settled_max_chars(continues));
    data.filter.append_chunk(out.columns, continues);
    for (len, raw) in out.lens.into_iter().zip(out.metas) {
        data.file.lines.push(len);
        data.file.meta.push(raw);
    }
}

fn run(
    source: &dyn ByteSource,
    options: &IndexOptions,
    indexed: &Indexed,
    cancel: &AtomicBool,
    tx: &async_channel::Sender<Progress>,
) -> Outcome {
    let total = match source.len() {
        Ok(total) => total,
        Err(e) => return Outcome::Failed(e.to_string()),
    };
    indexed.total.store(total, Ordering::Release);
    let mut head = vec![0; FIRST_READ.min(total as usize)];
    let (locked, bom) = match source.read_at(0, &mut head) {
        Ok(n) => {
            let head = &head[..n];
            // UTF-16 is not decoded: no lines, and the file says so.
            if super::encoding::is_utf16(head) {
                indexed.set_utf16();
                if let Some(p) = &options.progress {
                    p.fetch_add(total, Ordering::Relaxed);
                }
                return Outcome::Done;
            }
            // The first line starts after a UTF-8 byte order mark.
            let bom = super::encoding::utf8_bom_len(head);
            (decide_lock(&head[bom..], options), bom)
        }
        Err(e) => return Outcome::Failed(e.to_string()),
    };
    drop(head);
    if bom > 0 {
        indexed.data.write().file.lines.skip_start(bom as u64);
    }
    indexed.locked.store(locked, Ordering::Release);

    let overflowed = Arc::new(RwLock::new(Overflowed::default()));
    let failed: Mutex<Option<String>> = Mutex::new(None);
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| {
            let cores = n.get();
            if cores >= 4 { cores - 2 } else { cores.saturating_sub(1) }
        })
        .max(1);
    let mut outcome = Outcome::Done;
    std::thread::scope(|s| {
        let (block_tx, block_rx) = mpsc::sync_channel::<Block>(READ_AHEAD);
        // Shared by the workers only: once they all stop, a reader waiting
        // to hand over a block stops too.
        let block_rx = Arc::new(Mutex::new(block_rx));
        let (out_tx, out_rx) = mpsc::channel::<BlockOut>();

        let failed = &failed;
        s.spawn(move || {
            let mut carry: Vec<u8> = Vec::new();
            let mut offset = bom as u64;
            let mut seq = 0;
            let mut line = 0usize;
            loop {
                if cancel.load(Ordering::Acquire) {
                    return;
                }
                let want = options.block_bytes.unwrap_or(if seq == 0 { FIRST_READ } else { READ_BLOCK });
                let mut buf = std::mem::take(&mut carry);
                let have = buf.len();
                buf.resize(have + want, 0);
                let got = match source.read_at(offset, &mut buf[have..]) {
                    Ok(got) => got,
                    Err(e) => {
                        *failed.lock().unwrap() = Some(e.to_string());
                        return;
                    }
                };
                offset += got as u64;
                buf.truncate(have + got);
                let eof = got < want;
                if !eof {
                    match memchr::memrchr(b'\n', &buf) {
                        Some(at) => carry = buf.split_off(at + 1),
                        // One line longer than the block: read on.
                        None => {
                            carry = buf;
                            continue;
                        }
                    }
                }
                if !buf.is_empty() {
                    let lines = if options.arrival.is_some() { count_lines(&buf) } else { 0 };
                    if block_tx.send(Block { seq, data: buf, first_line: line }).is_err() {
                        return;
                    }
                    line += lines;
                    seq += 1;
                }
                if eof {
                    return;
                }
            }
        });

        for _ in 0..workers {
            let (block_rx, out_tx, overflowed) = (block_rx.clone(), out_tx.clone(), overflowed.clone());
            s.spawn(move || {
                loop {
                    let block = block_rx.lock().unwrap().recv();
                    let Ok(block) = block else { return };
                    let seen = overflowed.read().unwrap().clone();
                    if out_tx.send(index_block(block, options, locked, seen)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(out_tx);
        drop(block_rx);

        let mut waiting = BTreeMap::new();
        let mut next = 0;
        let mut published = None::<Instant>;
        let mut reported = 0u64;
        for out in out_rx.iter() {
            if cancel.load(Ordering::Acquire) {
                outcome = Outcome::Cancelled;
                break;
            }
            waiting.insert(out.seq, out);
            while let Some(out) = waiting.remove(&next) {
                next += 1;
                let mut data = indexed.data.write();
                add_block(&mut data, out);
                *overflowed.write().unwrap() = data.filter.overflowed();
                let lines = data.file.len();
                let bytes = data.file.lines.end();
                drop(data);
                if let Some(p) = &options.progress {
                    let delta = bytes.saturating_sub(reported);
                    if delta > 0 {
                        p.fetch_add(delta, Ordering::Relaxed);
                        reported = bytes;
                    }
                }
                if published.is_none_or(|at| at.elapsed() >= PUBLISH_EVERY) {
                    published = Some(Instant::now());
                    let _ = tx.try_send(Progress { lines, bytes, total, outcome: None });
                }
            }
        }
        if matches!(outcome, Outcome::Done) && failed.lock().unwrap().is_none() && reported < total {
            if let Some(p) = &options.progress {
                p.fetch_add(total.saturating_sub(reported), Ordering::Relaxed);
            }
        }
        // Dropping the receiver stops the workers, and then the reader.
        drop(out_rx);
    });
    if cancel.load(Ordering::Acquire) {
        outcome = Outcome::Cancelled;
    }
    if let Some(error) = failed.into_inner().unwrap() {
        outcome = Outcome::Failed(error);
    }
    let mut data = indexed.data.write();
    data.file.shrink_to_fit();
    outcome
}

#[cfg(test)]
mod bench {
    //! Indexing time of generated ~1M-line files (nsh-core-performance 02).
    //! Run with `cargo test --release --lib index::indexing::bench -- --ignored --nocapture`.
    use super::*;
    use crate::index::BytesSource;
    use std::fmt::Write as _;

    const LINES: usize = 1_000_000;
    const LEVELS: [&str; 5] = ["INFO", "WARN", "ERROR", "DEBUG", "TRACE"];

    fn standard() -> Vec<u8> {
        let mut s = String::new();
        for i in 0..LINES {
            let (h, m, sec, ms) = (i / 3_600_000 % 24, i / 60_000 % 60, i / 1000 % 60, i % 1000);
            let level = LEVELS[i % 5];
            let _ = writeln!(s, "2026-09-05 {h:02}:{m:02}:{sec:02}.{ms:03} [{level}] [svc{}] request {i} done user=u{} took={}ms", i % 7, i % 1500, i % 300);
        }
        s.into_bytes()
    }

    fn json() -> Vec<u8> {
        let mut s = String::new();
        for i in 0..LINES {
            let (h, m, sec, ms) = (i / 3_600_000 % 24, i / 60_000 % 60, i / 1000 % 60, i % 1000);
            let level = LEVELS[i % 5].to_lowercase();
            let _ = writeln!(s, r#"{{"ts":"2026-09-05T{h:02}:{m:02}:{sec:02}.{ms:03}Z","level":"{level}","service":"svc{}","msg":"request {i} done","user":"u{}","took":{},"ok":true}}"#, i % 7, i % 1500, i % 300);
        }
        s.into_bytes()
    }

    fn formatted() -> Vec<u8> {
        let mut s = String::new();
        for i in 0..LINES {
            let (h, m, sec) = (i / 3_600_000 % 24, i / 60_000 % 60, i / 1000 % 60);
            let _ = writeln!(s, r#"10.0.{}.{} - u{} [05/Sep/2026:{h:02}:{m:02}:{sec:02} +0000] "GET /api/{} HTTP/1.1" {} {} "-" "curl/8""#, i % 250, i % 200, i % 1500, i % 50, [200, 404, 500][i % 3], i % 5000);
        }
        s.into_bytes()
    }

    fn time(label: &str, bytes: &[u8], options: &IndexOptions) {
        let source = BytesSource::new(bytes.to_vec());
        let start = Instant::now();
        let (data, outcome) = index_all(&source, options);
        let index = start.elapsed();
        assert_eq!(outcome, Outcome::Done);
        assert_eq!(data.file.len(), LINES);
        let text = std::str::from_utf8(bytes).unwrap();
        let start = Instant::now();
        let mut parser = crate::parser::text::LineParser::new();
        parser.set_format(options.format.clone());
        let mut n = 0usize;
        for (i, line) in text.lines().enumerate() {
            n += parser.parse(i + 1, line).spans.get("message").map_or(0, |r| r.len());
        }
        let parse = start.elapsed();
        eprintln!("{label:<24} index {:>8.1} ms   parse rows {:>8.1} ms  ({n})", index.as_secs_f64() * 1e3, parse.as_secs_f64() * 1e3);
    }

    #[test]
    #[ignore]
    fn index_1m_lines() {
        let auto = IndexOptions::default();
        let slow = IndexOptions { no_lock: true, ..IndexOptions::default() };
        let access = crate::log_format::compile_template(crate::log_format::BUILT_IN[0].1).unwrap();
        let format = IndexOptions { format: Some(Arc::new(access)), ..IndexOptions::default() };
        let standard = standard();
        time("standard (fast reader)", &standard, &auto);
        time("standard (Auto-detect)", &standard, &slow);
        time("json", &json(), &auto);
        let formatted = formatted();
        time("access (Auto-detect)", &formatted, &auto);
        time("access (Log Format)", &formatted, &format);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter_index::FilterIndex;
    use crate::index::BytesSource;
    use std::fmt::Write as _;

    /// Each column as a comparable summary: name, overflow, lines covered and
    /// its values with their counts.
    fn columns(index: &FilterIndex) -> Vec<(String, bool, usize, Vec<(String, usize)>)> {
        let mut out: Vec<_> = index
            .columns
            .iter()
            .map(|c| {
                let mut values: Vec<_> = c.values.iter().map(|v| (v.folded.clone(), v.count)).collect();
                values.sort();
                (c.key.clone(), c.overflow, c.covered(), values)
            })
            .collect();
        out.sort();
        out
    }

    /// Indexing in blocks builds the columns `FilterIndex::build` builds from
    /// every parsed line: a high-cardinality column overflows the same way,
    /// case variants are one value, and Continuation Lines at the top of a
    /// block are settled the same way.
    #[test]
    fn blocks_build_the_columns_parsed_lines_build() {
        let mut s = String::new();
        for i in 0..3_000 {
            let _ = writeln!(
                s,
                r#"{{"ts":"2026-09-05T00:00:{:02}.{:03}Z","level":"{}","user":"u{}","team":"{}","n":{i}}}"#,
                i / 1000 % 60,
                i % 1000,
                ["info", "WARN", "Error"][i % 3],
                i % 1_400,
                if i % 2 == 0 { format!("T{}", i % 600) } else { format!("t{}", i % 600) },
            );
            if i % 7 == 0 {
                s.push_str("    at continuation line\n");
            }
        }
        let bytes = s.into_bytes();
        let entries = crate::parser::parse_text_bytes(&bytes).unwrap().entries;
        let want = columns(&FilterIndex::build(&entries));
        for block_bytes in [997, 64 << 10] {
            let options = IndexOptions { block_bytes: Some(block_bytes), ..IndexOptions::default() };
            let (data, outcome) = index_all(&BytesSource::new(bytes.clone()), &options);
            assert_eq!(outcome, Outcome::Done);
            assert_eq!(columns(&data.filter), want, "block_bytes {block_bytes}");
        }
        let user = want.iter().find(|c| c.0 == "user").unwrap();
        assert!(user.1, "1400 users overflow");
        let team = want.iter().find(|c| c.0 == "team").unwrap();
        assert_eq!((team.1, team.3.len()), (false, 600), "T1 and t1 are one value");
    }
}
