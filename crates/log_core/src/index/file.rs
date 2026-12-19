//! A local file read through its Line Index (task 4b.2): what is held for
//! every line is its position, `LineMeta` and Filter value ids; a line's
//! entry is parsed again from the file when it is asked for, and the
//! entries asked for last are kept in the app's Row Cache
//! (`view_rows::rows`). Lines are read in blocks
//! of `READ_AROUND`, so the lines next to one asked for come with it.

use super::indexing::{IndexOptions, Indexed, Outcome, index_all_utf16};
use super::meta::{LineMeta, flags::ARRIVAL};
use super::view_rows::{row_weight, rows};
use super::{Block, ByteSource, read_entries};
use crate::model::LogEntry;
use crate::parser::text::LineParser;
use std::sync::{Arc, Mutex};

/// Lines read from the file at a time when one is not in the cache.
const READ_AROUND: usize = 256;

/// Bytes hashed at each end of what was indexed, to tell a file rewritten
/// in place from one only written on (how klogg tells them).
const FINGERPRINT_BYTES: u64 = 4096;

/// A file and what Indexing built of it.
pub struct IndexedFile {
    pub source: Arc<dyn ByteSource>,
    pub indexed: Arc<Indexed>,
    options: IndexOptions,
    /// The file's key in the app's Row Cache (`view_rows::rows`).
    file_key: usize,
    fingerprint: Mutex<Fingerprint>,
    /// Where each Generation starts, oldest first: a file not read live has
    /// one.
    generations: Mutex<Vec<GenerationStart>>,
    /// Breaks above lines inside a Generation, by position.
    marks: Mutex<std::collections::BTreeMap<usize, Arc<crate::live::BreakMark>>>,
    /// The output each line of a Remote Command came from, by position.
    streams: Mutex<super::meta::Runs<Option<crate::model::Stream>>>,
    /// Breaks below lines, by position: where a Remote Copy's read stopped.
    marks_after: Mutex<std::collections::BTreeMap<usize, Arc<crate::live::BreakMark>>>,
}

/// What placing the entries of a block takes of its file, each locked once
/// for the whole block.
struct Placing<'a> {
    generations: &'a [GenerationStart],
    marks: &'a std::collections::BTreeMap<usize, Arc<crate::live::BreakMark>>,
    streams: &'a super::meta::Runs<Option<crate::model::Stream>>,
    marks_after: &'a std::collections::BTreeMap<usize, Arc<crate::live::BreakMark>>,
}

/// Most bytes `IndexedFile::extend` indexes in one call.
const EXTEND_BYTES: usize = 4 << 20;

/// The first line of a Generation of a file, and the Break drawn above it.
#[derive(Debug, Clone)]
pub(crate) struct GenerationStart {
    /// Its position in the file's lines.
    pub(crate) pos: usize,
    /// The number of its first line: 1, unless only the end of the file is
    /// held (a Remote Cache).
    pub(crate) first_number: usize,
    /// Its number, as the file's Markers count Generations.
    pub(crate) generation: u32,
    mark: Option<Arc<crate::live::BreakMark>>,
}

/// What the indexed part of a file was: which file, how long, and a hash of
/// its first and last `FINGERPRINT_BYTES`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fingerprint {
    pub(crate) identity: Option<crate::live::local::FileId>,
    pub(crate) len: u64,
    pub(crate) head: u64,
    pub(crate) tail: u64,
    /// The size and time of change the path had when last found unchanged:
    /// while they stay so, nothing is read to check.
    seen: Option<(u64, std::time::SystemTime)>,
}

/// What reading on in a file found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Extended {
    /// Nothing new.
    Same,
    /// New lines at positions `range`. With `replaced_last`, the line before
    /// them was cut off without its line break and is read again, whole,
    /// as the first of them.
    /// With `more`, the file has more whole lines than one call indexes
    /// (`EXTEND_BYTES`): the next call goes on.
    Appended { range: std::ops::Range<usize>, replaced_last: bool, more: bool },
    /// The file is shorter than what was indexed: it was cut or rewritten.
    Shrunk,
    /// The file is longer, but what was indexed was written over in place:
    /// the first or last bytes read are not the same any more.
    Rewritten,
}

impl std::fmt::Debug for IndexedFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IndexedFile").field("lines", &self.len()).finish()
    }
}

/// A key no other `IndexedFile` of this run has.
fn next_file_key() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Drop for IndexedFile {
    /// Its rows go from the Row Cache with it.
    fn drop(&mut self) {
        rows().forget(self.file_key);
    }
}

impl IndexedFile {
    /// The file `source` as Indexing (with `options`) read it into `indexed`.
    pub fn new(source: Arc<dyn ByteSource>, indexed: Arc<Indexed>, options: IndexOptions) -> Self {
        let fingerprint = {
            let end = indexed.data.read().file.lines.end();
            Mutex::new(fingerprint_of(&*source, end))
        };
        let generations = Mutex::new(vec![GenerationStart { pos: 0, first_number: 1, generation: 0, mark: None }]);
        Self {
            source,
            indexed,
            options,
            file_key: next_file_key(),
            fingerprint,
            generations,
            marks: Mutex::default(),
            streams: Mutex::default(),
            marks_after: Mutex::default(),
        }
    }

    /// Line `n`'s number in its Generation (1-based), and its Generation.
    pub(crate) fn line_number(&self, n: usize) -> Option<(usize, u32)> {
        if n >= self.len() {
            return None;
        }
        let start = self.generation_of(&self.generations.lock().unwrap(), n);
        Some((start.first_number + n - start.pos, start.generation))
    }

    fn generation_of(&self, generations: &[GenerationStart], n: usize) -> GenerationStart {
        generations[generations.partition_point(|g| g.pos <= n).saturating_sub(1)].clone()
    }

    /// Number the entry of line `n` in its Generation, and give the first
    /// line of a Generation its Break, with what `Placing` took of the file.
    fn place(&self, placing: &Placing, n: usize, entry: &mut LogEntry) {
        let start = self.generation_of(placing.generations, n);
        entry.index = start.first_number + n - start.pos;
        entry.generation = start.generation;
        // The line above a Generation is no parent of its lines.
        entry.parent = entry.parent.and_then(|p| (p > start.pos).then(|| p - start.pos + start.first_number - 1));
        if n == start.pos {
            entry.break_before = start.mark;
        }
        if let Some(mark) = placing.marks.get(&n) {
            entry.break_before = Some(mark.clone());
        }
        entry.stream = placing.streams.get(n).flatten();
        entry.break_after = placing.marks_after.get(&n).cloned();
    }

    /// Index all of `source` now, on this thread.
    pub fn index_now(source: Arc<dyn ByteSource>, options: IndexOptions) -> Result<Self, String> {
        let (data, outcome, utf16) = index_all_utf16(&*source, &options);
        if let Outcome::Failed(error) = outcome {
            return Err(error);
        }
        let indexed = Indexed::from_data(data);
        if utf16 {
            indexed.set_utf16();
        }
        Ok(Self::new(source, Arc::new(indexed), options))
    }

    /// Lines indexed.
    pub fn len(&self) -> usize {
        self.indexed.data.read().file.len()
    }

    /// The file starts with a UTF-16 byte order mark: it is not read (no
    /// lines), and the UI says "This file is UTF-16" (`index::encoding`).
    pub fn is_utf16(&self) -> bool {
        self.indexed.is_utf16()
    }

    /// The metadata of line `n` (0-based).
    pub fn meta(&self, n: usize) -> Option<LineMeta> {
        self.indexed.data.read().file.meta.get(n).copied()
    }

    /// The longest value (in characters) of each column and field of the
    /// lines indexed so far: nothing is read from the file.
    pub fn max_chars(&self) -> crate::column::FieldMaxChars {
        self.indexed.data.read().max_chars.clone()
    }

    /// The `k` longest lines from line `from` on (0-based, longest first)
    /// and their lengths in bytes, line breaks included, from the Line
    /// Index: nothing is read from the file.
    pub fn longest_lines_from(&self, from: usize, k: usize) -> Vec<(usize, u64)> {
        self.indexed.data.read().file.lines.longest_n_from(from, k)
    }

    /// The entry of line `n` (0-based) if the cache has it: nothing is read.
    pub(crate) fn cached_entry(&self, n: usize) -> Option<Arc<LogEntry>> {
        rows().shard(self.file_key).get((self.file_key, 0, n))
    }

    /// The entry of line `n` (0-based), from the cache or read from the
    /// file with the lines around it. `None` when the file no longer has it.
    ///
    /// On a miss the Line Index is locked only to take where the block's
    /// lines are (`Block`); the bytes are read and parsed with no lock held,
    /// so Indexing and other reads go on meanwhile. The file's Generations,
    /// Breaks and streams are each locked once for the whole block.
    pub fn entry(&self, n: usize) -> Option<Arc<LogEntry>> {
        if let Some(entry) = rows().shard(self.file_key).get((self.file_key, 0, n)) {
            return Some(entry);
        }
        let mut parser = LineParser::new();
        parser.set_config(self.options.config.clone());
        parser.set_format(self.options.format.clone());
        // A Live file's last line may be read again whole meanwhile: then
        // the block is read again (once; after that it is not kept).
        for attempt in 0..2 {
            let block = {
                let data = self.indexed.data.read();
                let len = data.file.len();
                if n >= len {
                    return None;
                }
                let start = n - n % READ_AROUND;
                Block::of(&data.file, start..(start + READ_AROUND).min(len))?
            };
            let entries = block.read(&*self.source, &mut parser).ok()?;
            if let Some(placed) = self.place_block(&block, entries, attempt == 0) {
                return placed.get(n - block.first).cloned();
            }
        }
        None
    }

    /// Place the entries read of `block` and keep them in the Row Cache when
    /// the index still has the block's lines as they were read; the entries
    /// placed, kept or not. `None` when the block changed and `retry` asks
    /// for it to be read again.
    fn place_block(&self, block: &Block, entries: Vec<LogEntry>, retry: bool) -> Option<Vec<Arc<LogEntry>>> {
        // A line with an Arrival Time has its time in the Line Index, not in its text.
        let arrivals: Vec<Option<i64>> = if self.options.arrival.is_some() {
            let data = self.indexed.data.read();
            (0..entries.len())
                .map(|i| data.file.meta.get(block.first + i).filter(|m| m.flags & ARRIVAL != 0).map(|m| m.ts_us))
                .collect()
        } else {
            Vec::new()
        };
        let generations = self.generations.lock().unwrap();
        let marks = self.marks.lock().unwrap();
        let streams = self.streams.lock().unwrap();
        let marks_after = self.marks_after.lock().unwrap();
        let placing = Placing { generations: &generations, marks: &marks, streams: &streams, marks_after: &marks_after };
        let placed: Vec<Arc<LogEntry>> = entries
            .into_iter()
            .enumerate()
            .map(|(i, mut entry)| {
                self.place(&placing, block.first + i, &mut entry);
                if let Some(Some(us)) = arrivals.get(i) {
                    entry.set_arrival(*us);
                }
                Arc::new(entry)
            })
            .collect();
        drop((generations, marks, streams, marks_after));
        // Checked and kept under the index's lock: `extend` takes it to
        // write before it forgets a row it read again, so a row read before
        // is either seen changed here or forgotten after.
        let data = self.indexed.data.read();
        let last = block.end() - 1;
        let same = data.file.lines.span(last).is_some_and(|(start, len)| {
            let lens = block.lens.iter().sum::<u64>();
            start + len == block.offset + lens && len == *block.lens.last().expect("a block has a line")
        });
        if !same {
            return (!retry).then_some(placed);
        }
        let mut cache = rows().shard(self.file_key);
        for (i, entry) in placed.iter().enumerate() {
            cache.insert_weighed((self.file_key, 0, block.first + i), entry.clone(), row_weight(block.lens[i] as usize));
        }
        Some(placed)
    }

    /// The entries of lines `lines` (0-based), from the cache or read from
    /// the file: the lines the cache lacks in one read, from the first of
    /// them to the last, not rounded out to `READ_AROUND` as [`Self::entry`]
    /// does (the rows a jump of the scroll bar lands on read what they
    /// show, not the 256 lines around them). `None` past the file's end.
    pub fn entries_in(&self, lines: std::ops::Range<usize>) -> Vec<Option<Arc<LogEntry>>> {
        let mut out: Vec<Option<Arc<LogEntry>>> = {
            let mut cache = rows().shard(self.file_key);
            lines.clone().map(|n| cache.get((self.file_key, 0, n))).collect()
        };
        let (Some(first), Some(last)) = (out.iter().position(Option::is_none), out.iter().rposition(Option::is_none)) else {
            return out;
        };
        let mut parser = LineParser::new();
        parser.set_config(self.options.config.clone());
        parser.set_format(self.options.format.clone());
        // As `entry`: read again once when a Live file's last line changed.
        for attempt in 0..2 {
            let block = {
                let data = self.indexed.data.read();
                let (start, end) = (lines.start + first, (lines.start + last + 1).min(data.file.len()));
                if start >= end {
                    return out;
                }
                let Some(block) = Block::of(&data.file, start..end) else { return out };
                block
            };
            let Ok(entries) = block.read(&*self.source, &mut parser) else { return out };
            if let Some(placed) = self.place_block(&block, entries, attempt == 0) {
                for (i, entry) in placed.into_iter().enumerate() {
                    out[block.first + i - lines.start] = Some(entry);
                }
                break;
            }
        }
        out
    }

    /// The text of line `n`, through the cache of the rows last read.
    pub(crate) fn line(&self, n: usize) -> Option<crate::text::Text> {
        self.entry(n).map(|e| e.raw_line.clone())
    }

    /// The entries of lines `lines` (0-based), read and parsed now in one
    /// read, neither looked for in nor kept in the Row Cache: for a pass over
    /// every line (the Telemetry Model) that must not push the rows on screen
    /// out of it. Fewer than asked past the file's end; none when the file
    /// no longer has them (it shrank). Not placed: no Generation, Break,
    /// stream or Arrival Time is set on them.
    pub fn parse_uncached(&self, lines: std::ops::Range<usize>) -> Vec<LogEntry> {
        let block = {
            let data = self.indexed.data.read();
            let end = lines.end.min(data.file.len());
            if lines.start >= end {
                return Vec::new();
            }
            match Block::of(&data.file, lines.start..end) {
                Some(b) => b,
                None => return Vec::new(),
            }
        };
        let mut parser = LineParser::new();
        parser.set_config(self.options.config.clone());
        parser.set_format(self.options.format.clone());
        block.read(&*self.source, &mut parser).unwrap_or_default()
    }

    /// The bytes of lines `lines` (0-based) as one block, in one read: `buf` gets the
    /// bytes (line endings kept), `lens` each line's length with its ending. Both are
    /// cleared first, so a reader reuses them batch after batch (a Reader Plugin's
    /// input, change `reader-plugins` design 5). Returns how many lines it gave: fewer
    /// past the file's end, 0 when the file no longer has them.
    pub fn raw_block(&self, lines: std::ops::Range<usize>, buf: &mut Vec<u8>, lens: &mut Vec<u32>) -> usize {
        buf.clear();
        lens.clear();
        let got = {
            let data = self.indexed.data.read();
            let end = lines.end.min(data.file.len());
            if lines.start >= end {
                return 0;
            }
            data.file.lines.spans(lines.start, end)
        };
        let Some((offset, got_lens)) = got else { return 0 };
        let Ok(want) = usize::try_from(got_lens.iter().sum::<u64>()) else { return 0 };
        let Ok(bytes) = self.source.read_range(offset, want) else { return 0 };
        if bytes.len() < want {
            return 0;
        }
        buf.extend_from_slice(&bytes[..want]);
        lens.extend(got_lens.iter().map(|&l| u32::try_from(l).unwrap_or(u32::MAX)));
        lens.len()
    }

    /// The text of lines `lines` (0-based) and whether each is a
    /// Continuation Line, read in one read with no parsing and no Row Cache
    /// (as [`Self::scan_raw`]), given to `each` in order with its line number.
    /// Stops early past the file's end or when the file no longer has them.
    pub fn raw_lines(&self, lines: std::ops::Range<usize>, each: &mut dyn FnMut(usize, &str, bool)) {
        let got = {
            let data = self.indexed.data.read();
            let end = lines.end.min(data.file.len());
            if lines.start >= end {
                return;
            }
            data.file.lines.spans(lines.start, end).map(|(offset, lens)| {
                let cont: Vec<bool> = (lines.start..lines.start + lens.len()).map(|n| data.file.meta.get(n).is_some_and(|m| m.parent_dist > 0)).collect();
                (offset, lens, cont)
            })
        };
        let Some((offset, lens, cont)) = got else { return };
        let Ok(want) = usize::try_from(lens.iter().sum::<u64>()) else { return };
        let Ok(bytes) = self.source.read_range(offset, want) else { return };
        let mut at = 0usize;
        for (i, &len) in lens.iter().enumerate() {
            let len = len as usize;
            let Some(slice) = bytes.get(at..at + len) else { break };
            at += len;
            let raw = super::line_index::line_text(slice);
            match std::str::from_utf8(raw) {
                Ok(s) => each(lines.start + i, s, cont[i]),
                Err(_) => each(lines.start + i, &String::from_utf8_lossy(raw), cont[i]),
            }
        }
    }

    /// Scans `range` directly from `source` using `LineIndex`, without touching
    /// `RowCache` or `LineParser`. Returns matching line numbers in order, or
    /// `None` if `cancel` is set.
    pub fn scan_raw(
        &self,
        range: std::ops::Range<usize>,
        cancel: &std::sync::atomic::AtomicBool,
        on_lines: &(dyn Fn(usize) + Sync),
        pred: &(dyn Fn(&str) -> bool + Sync),
    ) -> Option<Vec<usize>> {
        let end = range.end.min(self.len());
        if range.start >= end {
            return Some(Vec::new());
        }
        crate::par::filter_parts(range.start..end, cancel, |part, out| {
            let got = {
                let data = self.indexed.data.read();
                let part_end = part.end.min(data.file.len());
                (part.start < part_end)
                    .then(|| data.file.lines.spans(part.start, part_end))
                    .flatten()
            };
            let Some((offset, lens)) = got else { return };
            let Ok(want) = usize::try_from(lens.iter().sum::<u64>()) else { return };
            let Ok(bytes) = self.source.read_range(offset, want) else { return };
            let mut at = 0usize;
            for (i, &len) in lens.iter().enumerate() {
                let len = len as usize;
                let Some(slice) = bytes.get(at..at + len) else { break };
                at += len;
                let raw = super::line_index::line_text(slice);
                let hit = match std::str::from_utf8(raw) {
                    Ok(s) => pred(s),
                    Err(_) => pred(&String::from_utf8_lossy(raw)),
                };
                if hit {
                    out.push(part.start + i);
                }
            }
            on_lines(lens.len());
        })
    }

    /// Scans sorted line numbers `lines` directly from `source` using `LineIndex`,
    /// without touching `RowCache` or `LineParser`. Returns matching line numbers in
    /// order, or `None` if `cancel` is set.
    pub fn scan_selected_raw(
        &self,
        lines: &[usize],
        cancel: &std::sync::atomic::AtomicBool,
        on_lines: &(dyn Fn(usize) + Sync),
        pred: &(dyn Fn(&str) -> bool + Sync),
    ) -> Option<Vec<usize>> {
        if lines.is_empty() {
            return Some(Vec::new());
        }
        crate::par::filter_parts(0..lines.len(), cancel, |part, out| {
            let sub = &lines[part];
            let mut start_idx = 0;
            while start_idx < sub.len() {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                let mut end_idx = start_idx + 1;
                while end_idx < sub.len()
                    && sub[end_idx].saturating_sub(sub[end_idx - 1]) <= 64
                    && sub[end_idx].saturating_sub(sub[start_idx]) < 4096
                {
                    end_idx += 1;
                }
                let first = sub[start_idx];
                let last = sub[end_idx - 1];
                let got = {
                    let data = self.indexed.data.read();
                    let file_len = data.file.len();
                    if first >= file_len {
                        None
                    } else {
                        let clamped = last.min(file_len - 1);
                        data.file.lines.spans(first, clamped + 1)
                    }
                };
                if let Some((offset, lens)) = got {
                    if let Ok(want) = usize::try_from(lens.iter().sum::<u64>()) {
                        if let Ok(bytes) = self.source.read_range(offset, want) {
                            let mut cur_line = first;
                            let mut at = 0usize;
                            let mut target_i = start_idx;
                            for &len in &lens {
                                let len = len as usize;
                                while target_i < end_idx && sub[target_i] == cur_line {
                                    if let Some(slice) = bytes.get(at..at + len) {
                                        let raw = super::line_index::line_text(slice);
                                        let hit = match std::str::from_utf8(raw) {
                                            Ok(s) => pred(s),
                                            Err(_) => pred(&String::from_utf8_lossy(raw)),
                                        };
                                        if hit {
                                            out.push(cur_line);
                                        }
                                    }
                                    target_i += 1;
                                }
                                at += len;
                                cur_line += 1;
                                if target_i >= end_idx {
                                    break;
                                }
                            }
                        }
                    }
                }
                start_idx = end_idx;
            }
            on_lines(sub.len());
        })
    }

    /// Index what was written to the file since: its whole new lines, and
    /// its last line again when it was cut off without a line break. A line
    /// still being written (no line break yet) waits for its line break.
    pub fn extend(&self) -> std::io::Result<Extended> {
        if self.indexed.is_utf16() {
            return Ok(Extended::Same);
        }
        let len = self.source.len()?;
        // Read from the file and parsed with no lock held; the index is
        // locked to write only to add the lines (lean-view-memory, decision
        // 9). What it holds is looked at under a short read lock.
        let (mut end, count, last_span) = {
            let data = self.indexed.data.read();
            let count = data.file.len();
            (data.file.lines.end(), count, count.checked_sub(1).and_then(|n| data.file.lines.span(n)))
        };
        // Nothing read yet (the file was empty): what came first may be a
        // byte order mark, as Indexing looks for one.
        if end == 0 && len > 0 {
            let head = self.source.read_range(0, len.min(3) as usize)?;
            if super::encoding::is_utf16(&head) {
                self.indexed.set_utf16();
                return Ok(Extended::Same);
            }
            if super::encoding::is_partial_utf8_bom(&head) {
                return Ok(Extended::Same);
            }
            let bom = super::encoding::utf8_bom_len(&head) as u64;
            if bom > 0 {
                let mut data = self.indexed.data.write();
                if data.file.lines.end() != 0 || !data.file.is_empty() {
                    // Indexed meanwhile by someone else: what was read is not news.
                    return Ok(Extended::Same);
                }
                data.file.lines.skip_start(bom);
                drop(data);
                *self.fingerprint.lock().unwrap() = fingerprint_of(&*self.source, bom);
                end = bom;
            }
        }
        if len < end {
            return Ok(Extended::Shrunk);
        }
        if len == end {
            return Ok(Extended::Same);
        }
        // Written over (`cp bigger.log app.log`): reading on from `end` would
        // show lines cut at the old offsets.
        {
            let known = self.fingerprint.lock().unwrap();
            let now = fingerprint_of(&*self.source, end);
            if now.head != known.head || now.tail != known.tail {
                return Ok(Extended::Rewritten);
            }
        }
        // A last line without its line break is read again with what came.
        let cut_last = match last_span {
            Some((start, line_len)) => {
                let last = self.source.read_range(start + line_len - 1, 1)?;
                (last != b"\n").then_some((count - 1, start))
            }
            None => None,
        };
        let from = cut_last.map_or(end, |(_, start)| start);
        // A batch at a time (task 9.1): a file that grew a lot is indexed
        // over several calls, the UI drawn between them.
        let mut want = ((len - from) as usize).min(EXTEND_BYTES);
        let mut bytes = self.source.read_range(from, want)?;
        let mut whole = memchr::memrchr(b'\n', &bytes).map_or(0, |at| at + 1);
        if whole == 0 && want < (len - from) as usize {
            // One line longer than a batch: read it whole.
            want = (len - from) as usize;
            bytes = self.source.read_range(from, want)?;
            whole = memchr::memrchr(b'\n', &bytes).map_or(0, |at| at + 1);
        }
        if whole == 0 {
            return Ok(Extended::Same);
        }
        bytes.truncate(whole);
        // What is left may be only a line still being written: then the
        // next call finds nothing new.
        let more = want < (len - from) as usize;
        let (removed, overflowed) = {
            let data = self.indexed.data.read();
            let removed = match cut_last {
                Some((last, _)) => Some(self.read_back(&data, last)?),
                None => None,
            };
            (removed, data.filter.overflowed())
        };
        let locked = self.indexed.locked.load(std::sync::atomic::Ordering::Acquire);
        // The line read again (if any) and the new ones are numbered from where the index stops now.
        let first_line = cut_last.map_or(count, |(last, _)| last);
        let lines = super::indexing::read_more(bytes, &self.options, locked, overflowed, first_line);
        let mut data = self.indexed.data.write();
        if data.file.lines.end() != end || data.file.len() != count {
            // Indexed meanwhile by someone else: what was read is not news.
            return Ok(Extended::Same);
        }
        if let (Some((last, _)), Some(removed)) = (cut_last, removed) {
            data.file.lines.pop();
            data.file.meta.truncate(last);
            let parent_row = (0..last).rev().find(|&r| data.file.meta.get(r).is_some_and(|m| m.parent_dist == 0)).unwrap_or(0);
            data.filter.truncate_to(last, parent_row, &[removed][..]);
            // Only the line read again changes: the rows above it stay.
            rows().forget_row(self.file_key, last);
        }
        super::indexing::add_more(&mut data, lines);
        let (new_len, new_end) = (data.file.len(), data.file.lines.end());
        drop(data);
        *self.fingerprint.lock().unwrap() = fingerprint_of(&*self.source, new_end);
        let first = cut_last.map_or(count, |(last, _)| last);
        Ok(Extended::Appended { range: first..new_len, replaced_last: cut_last.is_some(), more })
    }

    /// Line `n` as it was indexed, read again (the file only grew since).
    fn read_back(&self, data: &super::indexing::IndexedData, n: usize) -> std::io::Result<LogEntry> {
        let mut parser = LineParser::new();
        parser.set_config(self.options.config.clone());
        parser.set_format(self.options.format.clone());
        read_entries(&*self.source, &data.file, n..n + 1, &mut parser)?
            .pop()
            .ok_or_else(|| std::io::Error::other("the line is gone"))
    }
}

/// The fingerprint of the first `end` bytes of `source` (fewer when the
/// source is shorter now: `len` says how many were there).
pub(crate) fn fingerprint_of(source: &dyn ByteSource, end: u64) -> Fingerprint {
    let len = source.len().unwrap_or(0).min(end);
    let n = len.min(FINGERPRINT_BYTES);
    let hash = |at: u64| source.read_range(at, n as usize).map(|b| crate::hash::fnv1a(&b)).unwrap_or(0);
    Fingerprint { identity: source.identity(), len, head: hash(0), tail: hash(len - n), seen: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{DiskSource, HandleBudget};
    use crate::space_view::ParsedFile;
    use std::io::Write;

    fn open(path: &std::path::Path) -> IndexedFile {
        let source: Arc<dyn ByteSource> = Arc::new(DiskSource::on_demand(path, HandleBudget::shared()));
        IndexedFile::index_now(source, IndexOptions::default()).unwrap()
    }

    /// The rows read through the Row Cache, block by block, are the rows
    /// the whole file parses to.
    #[test]
    fn rows_read_by_block_are_the_rows_of_the_file() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        for n in 0..(READ_AROUND * 2 + 17) {
            writeln!(file, "2024-01-01 00:00:{:02} INFO line {n}", n % 60).unwrap();
            if n % 7 == 0 {
                writeln!(file, "  continued {n}").unwrap();
            }
        }
        file.flush().unwrap();
        let indexed = open(file.path());
        let all = {
            let data = indexed.indexed.data.read();
            let mut parser = LineParser::new();
            read_entries(&*indexed.source, &data.file, 0..data.file.len(), &mut parser).unwrap()
        };
        assert_eq!(all.len(), indexed.len());
        // Out of order, so a block starts with a Continuation Line too.
        for n in (0..indexed.len()).rev().step_by(3).chain(0..indexed.len()) {
            let got = indexed.entry(n).unwrap();
            assert_eq!(got.raw_line, all[n].raw_line, "line {n}");
            assert_eq!(got.index, all[n].index, "line {n}");
            assert_eq!(got.parent, all[n].parent, "line {n}");
        }
        assert!(indexed.entry(indexed.len()).is_none());
    }

    /// A Live file's last line, cut off before its line break, is read again
    /// whole when the rest comes: only its row goes from the Row Cache.
    #[test]
    fn completing_the_last_line_forgets_only_its_row() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        write!(file, "first\nsecond\nthi").unwrap();
        file.flush().unwrap();
        let indexed = open(file.path());
        assert_eq!(indexed.len(), 3);
        let first = indexed.entry(0).unwrap();
        let second = indexed.entry(1).unwrap();
        assert_eq!(indexed.entry(2).unwrap().raw_line, "thi");

        write!(file, "rd\nfourth\n").unwrap();
        file.flush().unwrap();
        assert_eq!(indexed.extend().unwrap(), Extended::Appended { range: 2..4, replaced_last: true, more: false });

        // The rows above the cut line stay as they were read.
        assert!(Arc::ptr_eq(&indexed.cached_entry(0).unwrap(), &first));
        assert!(Arc::ptr_eq(&indexed.cached_entry(1).unwrap(), &second));
        assert!(indexed.cached_entry(2).is_none());
        assert_eq!(indexed.entry(2).unwrap().raw_line, "third");
        assert_eq!(indexed.entry(3).unwrap().raw_line, "fourth");
    }

    #[test]
    fn entries_in_reads_what_entry_reads() {
        // Continuation Lines among them: one at the top of a read keeps its Parent Line.
        let text: String = (0..600)
            .map(|i| if i % 7 == 3 { format!("  at continuation {i}\n") } else { format!("2026-12-08 10:00:{:02}.000 INFO api line {i}\n", i % 60) })
            .collect();
        let one_by_one = ParsedFile::from_text(&text);
        let ranged = ParsedFile::from_text(&text);
        // Some lines kept already: the read covers the gaps around them.
        assert_eq!(ranged.entries_in(300..310).len(), 10);
        let got = ranged.entries_in(250..420);
        assert_eq!(got.len(), 170);
        for (k, e) in got.iter().enumerate() {
            let (e, want) = (e.as_ref().unwrap(), one_by_one.entry(250 + k).unwrap());
            assert_eq!((&e.raw_line, e.index, e.parent, e.payload(), e.level), (&want.raw_line, want.index, want.parent, want.payload(), want.level), "line {}", 250 + k);
        }
        // Past the end: none.
        let tail = ranged.entries_in(595..605);
        assert!(tail[..5].iter().all(Option::is_some) && tail[5..].iter().all(Option::is_none));
    }

    #[test]
    fn scan_raw_and_selected_match_without_warming_row_cache() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        for n in 0..(READ_AROUND * 2 + 123) {
            if n % 11 == 0 {
                writeln!(file, "2024-01-01 00:00:00 ERROR target-token line {n}").unwrap();
            } else {
                writeln!(file, "2024-01-01 00:00:00 INFO other line {n}").unwrap();
            }
        }
        file.flush().unwrap();
        let indexed = open(file.path());
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let seen = std::sync::atomic::AtomicUsize::new(0);
        let hits = indexed
            .scan_raw(
                0..indexed.len(),
                &cancel,
                &|n| {
                    seen.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
                },
                &|s| s.contains("target-token"),
            )
            .unwrap();
        let expected: Vec<usize> = (0..indexed.len()).filter(|n| n % 11 == 0).collect();
        assert_eq!(hits, expected);
        assert_eq!(seen.load(std::sync::atomic::Ordering::Relaxed), indexed.len());
        assert!(indexed.cached_entry(0).is_none(), "scan_raw must not pollute RowCache");

        let selected: Vec<usize> = (0..indexed.len()).step_by(3).collect();
        let sel_seen = std::sync::atomic::AtomicUsize::new(0);
        let sel_hits = indexed
            .scan_selected_raw(
                &selected,
                &cancel,
                &|n| {
                    sel_seen.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
                },
                &|s| s.contains("target-token"),
            )
            .unwrap();
        let expected_sel: Vec<usize> = selected.iter().copied().filter(|n| n % 11 == 0).collect();
        assert_eq!(sel_hits, expected_sel);
        assert_eq!(sel_seen.load(std::sync::atomic::Ordering::Relaxed), selected.len());
        assert!(indexed.cached_entry(0).is_none(), "scan_selected_raw must not pollute RowCache");

        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(indexed.scan_raw(0..indexed.len(), &cancel, &|_| {}, &|_| true).is_none());
        assert!(indexed.scan_selected_raw(&selected, &cancel, &|_| {}, &|_| true).is_none());
    }
}
