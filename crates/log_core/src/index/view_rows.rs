//! The rows of a view as numbers (decision 6), and the parsed lines kept
//! for the rows on screen (decision 5).
//!
//! - A File View's rows are its file's lines, `0..len`: no array.
//! - A Log Space's rows are its files' lines merged by effective timestamp,
//!   each packed in a `u64` as (file, line). `Merger` merges as the files
//!   are indexed, a line once, in the order `timeline::merge` gives.
//! - `RowCache` keeps the entries of the rows last shown, parsed again from
//!   their source when needed.

use super::meta::{LineMeta, NO_TIME};
use crate::chunked::Chunked;
use crate::model::LogEntry;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::Arc;

/// Bits of a packed row that hold the line.
const LINE_BITS: u32 = 48;

/// Row of line `line` of file `file` (its position in the Log Space).
pub fn pack(file: usize, line: usize) -> u64 {
    debug_assert!(file < 1 << 16 && (line as u64) < 1 << LINE_BITS);
    ((file as u64) << LINE_BITS) | line as u64
}

/// The file and line of a packed row.
pub(crate) fn unpack(row: u64) -> (usize, usize) {
    ((row >> LINE_BITS) as usize, (row & ((1 << LINE_BITS) - 1)) as usize)
}

/// What a view shows, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewRows {
    /// A File View: line `n` is row `n`.
    File { lines: usize },
    /// A Log Space: the merged rows, packed. Shared in chunks, so a Scan or
    /// a count of the rows takes them without a copy, and rows added to a
    /// copy (a Live Log Space's new rows) copy at most one chunk.
    Merged(Chunked<u64>),
}

impl Default for ViewRows {
    fn default() -> Self {
        Self::File { lines: 0 }
    }
}

impl ViewRows {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::File { lines } => *lines,
            Self::Merged(rows) => rows.len(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The file and line of `row`; a File View's file is 0.
    pub(crate) fn get(&self, row: usize) -> Option<(usize, usize)> {
        match self {
            Self::File { lines } => (row < *lines).then_some((0, row)),
            Self::Merged(rows) => rows.get(row).map(|&r| unpack(r)),
        }
    }

    /// Row `row` packed as (file, line).
    pub(crate) fn packed(&self, row: usize) -> Option<u64> {
        match self {
            Self::File { lines } => (row < *lines).then(|| pack(0, row)),
            Self::Merged(rows) => rows.get(row).copied(),
        }
    }

    /// Every row, packed, in order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = u64> + '_ {
        let (lines, merged) = match self {
            Self::File { lines } => (*lines, None),
            Self::Merged(rows) => (0, Some(rows)),
        };
        (0..lines).map(|n| pack(0, n)).chain(merged.into_iter().flat_map(|m| m.iter().copied()))
    }

    /// The merged rows `rows`.
    pub(crate) fn merged(rows: Vec<u64>) -> Self {
        Self::Merged(rows.into())
    }

    /// Add `more` after the rows. A File View stays its lines while they
    /// come in line order; rows out of it write its list out.
    pub fn extend(&mut self, more: Vec<u64>) {
        if let Self::File { lines } = self {
            let next = *lines;
            if more.iter().enumerate().all(|(i, &r)| r == pack(0, next + i)) {
                *lines += more.len();
                return;
            }
            *self = Self::merged((0..next).map(|n| pack(0, n)).collect());
        }
        if let Self::Merged(rows) = self {
            rows.extend(more);
        }
    }

    /// The row showing line `line` of file `file`: the inverse of `get`.
    /// O(1) for a File View, a scan for a Log Space.
    pub fn row_of(&self, file: usize, line: usize) -> Option<usize> {
        match self {
            Self::File { lines } => (file == 0 && line < *lines).then_some(line),
            Self::Merged(rows) => {
                let want = pack(file, line);
                rows.iter().position(|&r| r == want)
            }
        }
    }
}

/// One file of a merge, as far as it is indexed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lane<'a> {
    pub(crate) meta: &'a [LineMeta],
    /// No more lines will come (Indexing ended).
    pub(crate) done: bool,
}

#[derive(Debug, Clone, Default)]
struct LaneState {
    /// The next line not merged yet.
    next: usize,
    /// Its head is in the heap.
    queued: bool,
    /// All its lines are merged, or it waits at the end for the tail.
    finished: bool,
    /// It has no timestamp at all: its rows come after every other row.
    untimed: bool,
}

/// A k-way merge of files by effective timestamp, advanced as their lines
/// are indexed. Rows sort by (timestamp, file, line), a Continuation Line
/// stays right below its Parent Line, and the rows of a file with no
/// timestamp at all come last, in file order. A line is merged only once
/// every file still being indexed has a line to compare it with, so what
/// comes out is what the merge of the whole files gives.
#[derive(Debug, Clone, Default)]
pub(crate) struct Merger {
    lanes: Vec<LaneState>,
    heap: BinaryHeap<Reverse<(i64, usize, usize)>>,
    /// A lane whose Continuation Lines are being merged below their Parent
    /// Line; its next line was not indexed yet.
    open_run: Option<usize>,
    tail_done: bool,
    /// Each file's Clock Offset in µs, added to the timestamps it sorts by
    /// (a file past the end of the list has none).
    offsets_us: Vec<i64>,
}

impl Merger {
    pub(crate) fn new(files: usize) -> Self {
        Self { lanes: vec![LaneState::default(); files], ..Self::default() }
    }

    /// A merge of as many files as `offsets_us` has, each sorting by its
    /// timestamps plus its Clock Offset.
    pub(crate) fn with_offsets(offsets_us: &[i64]) -> Self {
        Self { offsets_us: offsets_us.to_vec(), ..Self::new(offsets_us.len()) }
    }

    /// Merge the Continuation Lines of `file` from its next line; whether
    /// the run ended (it may go on in lines not indexed yet).
    fn run(&mut self, file: usize, lane: &Lane, out: &mut Vec<u64>) -> bool {
        let state = &mut self.lanes[file];
        while lane.meta.get(state.next).is_some_and(|m| m.parent_dist > 0) {
            out.push(pack(file, state.next));
            state.next += 1;
        }
        state.next < lane.meta.len() || lane.done
    }

    /// Put `file`'s next line in the heap when it is known; whether the lane
    /// can go on without waiting for more lines.
    fn queue(&mut self, file: usize, lane: &Lane) -> bool {
        let state = &mut self.lanes[file];
        if state.finished || state.queued {
            return true;
        }
        match lane.meta.get(state.next) {
            Some(m) if m.ts_us != NO_TIME => {
                let at = m.ts_us.saturating_add(self.offsets_us.get(file).copied().unwrap_or(0));
                self.heap.push(Reverse((at, file, state.next)));
                state.queued = true;
                true
            }
            // Lines before the first timestamp: wait for it, or for the end.
            Some(_) if !lane.done => false,
            Some(_) => {
                state.untimed = true;
                state.finished = true;
                true
            }
            None if lane.done => {
                state.finished = true;
                true
            }
            None => false,
        }
    }

    /// Merge what `lanes` (in the Log Space's file order) allow into `out`.
    pub(crate) fn advance(&mut self, lanes: &[Lane], out: &mut Vec<u64>) {
        debug_assert_eq!(lanes.len(), self.lanes.len());
        if self.tail_done {
            return;
        }
        if let Some(file) = self.open_run {
            if !self.run(file, &lanes[file], out) {
                return;
            }
            self.open_run = None;
        }
        loop {
            let mut ready = true;
            for (file, lane) in lanes.iter().enumerate() {
                ready &= self.queue(file, lane);
            }
            if !ready {
                return;
            }
            let Some(Reverse((_, file, line))) = self.heap.pop() else { break };
            out.push(pack(file, line));
            let state = &mut self.lanes[file];
            state.queued = false;
            state.next = line + 1;
            if !self.run(file, &lanes[file], out) {
                self.open_run = Some(file);
                return;
            }
        }
        // Every timed line is merged: the files with no timestamp follow.
        for (file, lane) in lanes.iter().enumerate() {
            if self.lanes[file].untimed {
                out.extend((self.lanes[file].next..lane.meta.len()).map(|line| pack(file, line)));
            }
        }
        self.tail_done = true;
    }

    /// Whether `file` turned out to have no timestamp at all.
    pub(crate) fn is_untimed(&self, file: usize) -> bool {
        self.lanes.get(file).is_some_and(|l| l.untimed)
    }
}

/// Where a parsed line comes from: its file in the view, its Generation and
/// its line number.
type RowKey = (usize, u32, usize);

/// No node: the end of the recency list.
const NIL: usize = usize::MAX;

/// A kept entry, linked in the recency list (most recently used first).
#[derive(Debug)]
struct Node {
    key: RowKey,
    entry: Arc<LogEntry>,
    weight: usize,
    prev: usize,
    next: usize,
}

/// The entries of the rows last shown, parsed again from their source. Each
/// entry weighs what it was kept with (`insert_weighed`; 1 by default), and
/// past the capacity the least recently used go. The entries are linked by
/// recency in a slab, so using one and letting the oldest go are O(1): no
/// sort under the shard's lock.
#[derive(Debug)]
pub(crate) struct RowCache {
    capacity: usize,
    weight: usize,
    index: HashMap<RowKey, usize>,
    nodes: Vec<Option<Node>>,
    free: Vec<usize>,
    /// Most recently used.
    head: usize,
    /// Least recently used: the next to go.
    tail: usize,
}

impl Default for RowCache {
    fn default() -> Self {
        Self::new(1)
    }
}

/// Bytes of parsed rows the whole app keeps: a few screens around the ones
/// shown, however many files are open.
const ROW_CACHE_BYTES: usize = 64 << 20;

/// Shards of the shared Row Cache: a file's rows are all in one, so the UI
/// thread and the reads in the background rarely wait on each other.
const ROW_SHARDS: usize = 16;

/// What a parsed row of a line `len` bytes long is counted as.
pub(crate) fn row_weight(len: usize) -> usize {
    std::mem::size_of::<LogEntry>() + len + 64
}

impl RowCache {
    fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            weight: 0,
            index: HashMap::new(),
            nodes: Vec::new(),
            free: Vec::new(),
            head: NIL,
            tail: NIL,
        }
    }

    fn node(&self, at: usize) -> &Node {
        self.nodes[at].as_ref().expect("a linked node")
    }

    fn node_mut(&mut self, at: usize) -> &mut Node {
        self.nodes[at].as_mut().expect("a linked node")
    }

    /// Take node `at` out of the recency list.
    fn unlink(&mut self, at: usize) {
        let (prev, next) = {
            let n = self.node(at);
            (n.prev, n.next)
        };
        match prev {
            NIL => self.head = next,
            p => self.node_mut(p).next = next,
        }
        match next {
            NIL => self.tail = prev,
            n => self.node_mut(n).prev = prev,
        }
    }

    /// Put node `at` first in the recency list.
    fn link_front(&mut self, at: usize) {
        let head = self.head;
        {
            let n = self.node_mut(at);
            n.prev = NIL;
            n.next = head;
        }
        match head {
            NIL => self.tail = at,
            h => self.node_mut(h).prev = at,
        }
        self.head = at;
    }

    /// Drop node `at`: out of the list, the index and the weight.
    fn remove_at(&mut self, at: usize) {
        self.unlink(at);
        let node = self.nodes[at].take().expect("a linked node");
        self.index.remove(&node.key);
        self.weight -= node.weight;
        self.free.push(at);
    }

    /// The entry of `key`, when it is kept; it counts as used.
    pub(crate) fn get(&mut self, key: RowKey) -> Option<Arc<LogEntry>> {
        let at = *self.index.get(&key)?;
        if self.head != at {
            self.unlink(at);
            self.link_front(at);
        }
        Some(self.node(at).entry.clone())
    }

    /// Keep `entry` as the entry of `key`, weighing `weight`. Past the
    /// capacity the least recently used go, one at a time.
    pub(crate) fn insert_weighed(&mut self, key: RowKey, entry: Arc<LogEntry>, weight: usize) {
        if let Some(&at) = self.index.get(&key) {
            let old = std::mem::replace(&mut self.node_mut(at).weight, weight);
            self.node_mut(at).entry = entry;
            self.weight = self.weight - old + weight;
            if self.head != at {
                self.unlink(at);
                self.link_front(at);
            }
        } else {
            let node = Node { key, entry, weight, prev: NIL, next: NIL };
            let at = match self.free.pop() {
                Some(at) => {
                    self.nodes[at] = Some(node);
                    at
                }
                None => {
                    self.nodes.push(Some(node));
                    self.nodes.len() - 1
                }
            };
            self.index.insert(key, at);
            self.weight += weight;
            self.link_front(at);
        }
        // The one just kept stays, however much it weighs.
        while self.weight > self.capacity && self.tail != self.head {
            self.remove_at(self.tail);
        }
    }

    /// Forget the entry of `key`, if it is kept.
    pub(crate) fn remove(&mut self, key: RowKey) {
        if let Some(&at) = self.index.get(&key) {
            self.remove_at(at);
        }
    }

    /// Forget every line of file `file`.
    fn forget_file(&mut self, file: usize) {
        let gone: Vec<usize> = self.index.iter().filter(|(k, _)| k.0 == file).map(|(_, &at)| at).collect();
        for at in gone {
            self.remove_at(at);
        }
        if self.index.is_empty() {
            self.nodes.clear();
            self.free.clear();
        }
    }

    /// Entries kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.index.len()
    }
}

/// The Row Cache of the whole app: the parsed rows of every file, by the
/// file's key (`IndexedFile::file_key`), its Generation and its line,
/// within `ROW_CACHE_BYTES`.
#[derive(Debug)]
pub(crate) struct SharedRowCache {
    shards: Vec<std::sync::Mutex<RowCache>>,
}

impl SharedRowCache {
    /// A cache of `capacity` bytes in all.
    fn new(capacity: usize) -> Self {
        let each = (capacity / ROW_SHARDS).max(1);
        Self { shards: (0..ROW_SHARDS).map(|_| std::sync::Mutex::new(RowCache::new(each))).collect() }
    }

    /// The shard that holds the rows of file `file`.
    pub(crate) fn shard(&self, file: usize) -> std::sync::MutexGuard<'_, RowCache> {
        self.shards[file % ROW_SHARDS].lock().unwrap()
    }

    /// Forget every row of file `file`.
    pub(crate) fn forget(&self, file: usize) {
        self.shard(file).forget_file(file);
    }

    /// Forget only line `line` of file `file` (Generation 0).
    pub(crate) fn forget_row(&self, file: usize, line: usize) {
        self.shard(file).remove((file, 0, line));
    }
}

/// The app's Row Cache.
pub(crate) fn rows() -> &'static SharedRowCache {
    static ROWS: std::sync::OnceLock<SharedRowCache> = std::sync::OnceLock::new();
    ROWS.get_or_init(|| SharedRowCache::new(ROW_CACHE_BYTES))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(n: usize) -> Arc<LogEntry> {
        Arc::new(LogEntry::new(n, 0.0, String::new(), String::new(), crate::model::LogLevel::Info, String::new(), String::new()))
    }

    fn kept(cache: &mut RowCache, n: usize) -> bool {
        cache.get((1, 0, n)).is_some()
    }

    #[test]
    fn the_least_recently_used_go_first() {
        let mut cache = RowCache::new(3);
        for n in 0..3 {
            cache.insert_weighed((1, 0, n), entry(n), 1);
        }
        // Using row 0 makes row 1 the oldest.
        assert_eq!(cache.get((1, 0, 0)).unwrap().index, 0);
        cache.insert_weighed((1, 0, 3), entry(3), 1);
        assert_eq!(cache.len(), 3);
        assert!(!kept(&mut cache, 1));
        assert!(kept(&mut cache, 0) && kept(&mut cache, 2) && kept(&mut cache, 3));
    }

    #[test]
    fn eviction_goes_by_weight_and_keeps_the_one_just_kept() {
        let mut cache = RowCache::new(10);
        for n in 0..5 {
            cache.insert_weighed((1, 0, n), entry(n), 2);
        }
        assert_eq!(cache.weight, 10);
        cache.insert_weighed((1, 0, 5), entry(5), 5);
        // Rows 0..3 go to fit 5 more.
        assert_eq!(cache.weight, 9);
        assert!((0..3).all(|n| !kept(&mut cache, n)));
        assert!((3..6).all(|n| kept(&mut cache, n)));
        // Heavier than the whole cache: it alone stays.
        cache.insert_weighed((1, 0, 6), entry(6), 50);
        assert_eq!(cache.len(), 1);
        assert!(kept(&mut cache, 6));
    }

    #[test]
    fn keeping_a_row_again_replaces_it_and_its_weight() {
        let mut cache = RowCache::new(100);
        cache.insert_weighed((1, 0, 0), entry(0), 10);
        cache.insert_weighed((1, 0, 0), entry(7), 4);
        assert_eq!(cache.weight, 4);
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.get((1, 0, 0)).unwrap().index, 7);
    }

    #[test]
    fn forgetting_a_row_or_a_file_leaves_the_rest() {
        let mut cache = RowCache::new(100);
        for n in 0..4 {
            cache.insert_weighed((1, 0, n), entry(n), 1);
            cache.insert_weighed((2, 0, n), entry(n), 1);
        }
        cache.remove((1, 0, 3));
        assert_eq!(cache.weight, 7);
        assert!(!kept(&mut cache, 3) && kept(&mut cache, 2));
        cache.forget_file(2);
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.weight, 3);
        assert!(cache.get((2, 0, 0)).is_none());
        // Slots freed are used again, and the order still holds.
        for n in 10..14 {
            cache.insert_weighed((1, 0, n), entry(n), 1);
        }
        assert_eq!(cache.nodes.len(), 8);
        assert!((0..3).chain(10..14).all(|n| kept(&mut cache, n)));
    }
}
