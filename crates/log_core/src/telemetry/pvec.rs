//! Lists the Assembler shares with the snapshots it publishes (change
//! `reader-plugins`, design decision 9): kept in chunks behind `Arc`s, so a
//! snapshot is a copy of the chunk list only, and a change copies only the
//! chunk it touches, and only while a snapshot still holds it.

use std::sync::Arc;

/// Items in a chunk.
const CHUNK: usize = 4096;

/// A list grown at its end, whose items can be replaced.
#[derive(Debug, Clone)]
pub struct PVec<T> {
    chunks: Vec<Arc<Vec<T>>>,
    len: usize,
}

impl<T> Default for PVec<T> {
    fn default() -> Self {
        PVec { chunks: Vec::new(), len: 0 }
    }
}

impl<T: Clone> PVec<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, i: usize) -> Option<&T> {
        self.chunks.get(i / CHUNK)?.get(i % CHUNK)
    }

    pub fn push(&mut self, v: T) {
        if self.len % CHUNK == 0 {
            self.chunks.push(Arc::new(Vec::with_capacity(CHUNK)));
        }
        Arc::make_mut(self.chunks.last_mut().expect("a chunk")).push(v);
        self.len += 1;
    }

    /// Replaces item `i`; nothing when there is none.
    pub fn set(&mut self, i: usize, v: T) {
        if i < self.len {
            Arc::make_mut(&mut self.chunks[i / CHUNK])[i % CHUNK] = v;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.chunks.iter().flat_map(|c| c.iter())
    }
}

/// The lines of one record of a Source File, as the Assembler finds a line
/// again: the record's first line and line count, its trace's number, and
/// the item (a span's store number, or a log record's number with the top
/// bit set).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRange {
    pub line: u64,
    pub count: u32,
    pub trace: u32,
    pub item: u32,
}

impl LineRange {
    pub fn last(&self) -> u64 {
        self.line + self.count.max(1) as u64 - 1
    }
}

/// The records of one Source File by their first line, one entry each:
/// a line is found by the entry with the greatest first line not past it,
/// then checked to be in its range (design decision 6).
#[derive(Debug, Clone, Default)]
pub struct LineRanges {
    /// Sorted by line, none empty; each chunk's lines come before the next's.
    chunks: Vec<Arc<Vec<LineRange>>>,
}

impl LineRanges {
    /// Adds the record at `r.line`; a record already at that line is replaced.
    pub fn insert(&mut self, r: LineRange) {
        // Lines mostly come in order: add at the end then.
        if let Some(last) = self.chunks.last_mut() {
            if last.last().is_some_and(|l| l.line < r.line) {
                if last.len() < CHUNK {
                    Arc::make_mut(last).push(r);
                } else {
                    self.chunks.push(Arc::new(vec![r]));
                }
                return;
            }
        } else {
            self.chunks.push(Arc::new(vec![r]));
            return;
        }
        let c = self.chunks.partition_point(|c| c[0].line <= r.line).saturating_sub(1);
        let chunk = Arc::make_mut(&mut self.chunks[c]);
        match chunk.binary_search_by_key(&r.line, |l| l.line) {
            Ok(i) => chunk[i] = r,
            Err(i) => chunk.insert(i, r),
        }
        if chunk.len() > 2 * CHUNK {
            let rest = chunk.split_off(CHUNK);
            self.chunks.insert(c + 1, Arc::new(rest));
        }
    }

    /// The record whose lines hold `line`.
    pub fn find(&self, line: u64) -> Option<&LineRange> {
        let c = self.chunks.partition_point(|c| c[0].line <= line).checked_sub(1)?;
        let chunk = &self.chunks[c];
        let i = chunk.partition_point(|l| l.line <= line).checked_sub(1)?;
        let r = &chunk[i];
        (line <= r.last()).then_some(r)
    }

    pub fn len(&self) -> usize {
        self.chunks.iter().map(|c| c.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}
