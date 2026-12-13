//! A local file read through its Line Index (task 4b.2): what is held for
//! every line is its position, `LineMeta` and Filter value ids; a line's
//! entry is parsed again from the file when it is asked for, and the
//! entries asked for last are kept in the app's Row Cache
//! (`view_rows::rows`). Lines are read in blocks
//! of `READ_AROUND`, so the lines next to one asked for come with it.

use super::indexing::{IndexOptions, Indexed, Outcome, index_all};
use super::meta::LineMeta;
use super::view_rows::{row_weight, rows};
use super::{ByteSource, read_entries};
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
            let end = indexed.data.read_recursive().file.lines.end();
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
    /// line of a Generation its Break.
    fn place(&self, generations: &[GenerationStart], n: usize, entry: &mut LogEntry) {
        let start = self.generation_of(generations, n);
        entry.index = start.first_number + n - start.pos;
        entry.generation = start.generation;
        // The line above a Generation is no parent of its lines.
        entry.parent = entry.parent.and_then(|p| (p > start.pos).then(|| p - start.pos + start.first_number - 1));
        if n == start.pos {
            entry.break_before = start.mark;
        }
        if let Some(mark) = self.marks.lock().unwrap().get(&n) {
            entry.break_before = Some(mark.clone());
        }
        entry.stream = self.streams.lock().unwrap().get(n).flatten();
        entry.break_after = self.marks_after.lock().unwrap().get(&n).cloned();
    }

    /// Index all of `source` now, on this thread.
    pub fn index_now(source: Arc<dyn ByteSource>, options: IndexOptions) -> Result<Self, String> {
        let (data, outcome) = index_all(&*source, &options);
        if let Outcome::Failed(error) = outcome {
            return Err(error);
        }
        Ok(Self::new(source, Arc::new(Indexed::from_data(data)), options))
    }

    /// Lines indexed.
    pub fn len(&self) -> usize {
        self.indexed.data.read_recursive().file.len()
    }

    /// The metadata of line `n` (0-based).
    pub fn meta(&self, n: usize) -> Option<LineMeta> {
        self.indexed.data.read_recursive().file.meta.get(n).copied()
    }

    /// The longest value (in characters) of each column and field of the
    /// lines indexed so far: nothing is read from the file.
    pub fn max_chars(&self) -> crate::column::FieldMaxChars {
        self.indexed.data.read_recursive().max_chars.clone()
    }

    /// The `k` longest lines from line `from` on (0-based, longest first)
    /// and their lengths in bytes, line breaks included, from the Line
    /// Index: nothing is read from the file.
    pub fn longest_lines_from(&self, from: usize, k: usize) -> Vec<(usize, u64)> {
        self.indexed.data.read_recursive().file.lines.longest_n_from(from, k)
    }

    /// The entry of line `n` (0-based) if the cache has it: nothing is read.
    pub(crate) fn cached_entry(&self, n: usize) -> Option<Arc<LogEntry>> {
        rows().shard(self.file_key).get((self.file_key, 0, n))
    }

    /// The entry of line `n` (0-based), from the cache or read from the
    /// file with the lines around it. `None` when the file no longer has it.
    pub fn entry(&self, n: usize) -> Option<Arc<LogEntry>> {
        if let Some(entry) = rows().shard(self.file_key).get((self.file_key, 0, n)) {
            return Some(entry);
        }
        let data = self.indexed.data.read_recursive();
        let len = data.file.len();
        if n >= len {
            return None;
        }
        let start = n - n % READ_AROUND;
        let end = (start + READ_AROUND).min(len);
        let mut parser = LineParser::new();
        parser.set_config(self.options.config.clone());
        parser.set_format(self.options.format.clone());
        let entries = read_entries(&*self.source, &data.file, start..end, &mut parser).ok()?;
        let lens: Vec<usize> = (start..end).map(|i| data.file.lines.span(i).map_or(0, |(_, len)| len as usize)).collect();
        drop(data);
        let generations = self.generations.lock().unwrap().clone();
        let mut cache = rows().shard(self.file_key);
        let mut found = None;
        for (i, mut entry) in entries.into_iter().enumerate() {
            self.place(&generations, start + i, &mut entry);
            let entry = Arc::new(entry);
            if start + i == n {
                found = Some(entry.clone());
            }
            cache.insert_weighed((self.file_key, 0, start + i), entry, row_weight(lens[i]));
        }
        found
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
        let data = self.indexed.data.read_recursive();
        let (start, end) = (lines.start + first, (lines.start + last + 1).min(data.file.len()));
        if start >= end {
            return out;
        }
        let mut parser = LineParser::new();
        parser.set_config(self.options.config.clone());
        parser.set_format(self.options.format.clone());
        let Ok(entries) = read_entries(&*self.source, &data.file, start..end, &mut parser) else { return out };
        let lens: Vec<usize> = (start..end).map(|i| data.file.lines.span(i).map_or(0, |(_, len)| len as usize)).collect();
        drop(data);
        let generations = self.generations.lock().unwrap().clone();
        let mut cache = rows().shard(self.file_key);
        for (i, mut entry) in entries.into_iter().enumerate() {
            let n = start + i;
            self.place(&generations, n, &mut entry);
            let entry = Arc::new(entry);
            cache.insert_weighed((self.file_key, 0, n), entry.clone(), row_weight(lens[i]));
            out[n - lines.start] = Some(entry);
        }
        out
    }

    /// The text of line `n`, through the cache of the rows last read.
    pub(crate) fn line(&self, n: usize) -> Option<crate::text::Text> {
        self.entry(n).map(|e| e.raw_line.clone())
    }

    /// Index what was written to the file since: its whole new lines, and
    /// its last line again when it was cut off without a line break. A line
    /// still being written (no line break yet) waits for its line break.
    pub fn extend(&self) -> std::io::Result<Extended> {
        let len = self.source.len()?;
        // Read from the file and parsed with no lock held; the index is
        // locked to write only to add the lines (lean-view-memory, decision
        // 9). What it holds is looked at under a short read lock.
        let (end, count, last_span) = {
            let data = self.indexed.data.read_recursive();
            let count = data.file.len();
            (data.file.lines.end(), count, count.checked_sub(1).and_then(|n| data.file.lines.span(n)))
        };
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
            let data = self.indexed.data.read_recursive();
            let removed = match cut_last {
                Some((last, _)) => Some(self.read_back(&data, last)?),
                None => None,
            };
            (removed, data.filter.overflowed())
        };
        let locked = self.indexed.locked.load(std::sync::atomic::Ordering::Acquire);
        let lines = super::indexing::read_more(bytes, &self.options, locked, overflowed);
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
            rows().forget(self.file_key);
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
    use crate::space_view::ParsedFile;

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
}
