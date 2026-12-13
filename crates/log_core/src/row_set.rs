//! A set of rows (`roaring-match-sets`, decision 1): the Matches of a
//! Search, the rows that pass a Filter, the hits of a Focus Find. A Roaring
//! bitmap underneath, so a set costs at most about 2 bytes per row of the
//! view however many rows it holds, and reads like the ascending list it
//! replaces: by position (`get`, `binary_search`) as well as by row.

use roaring::RoaringBitmap;
use std::fmt;

/// Rows, ascending, each at most once.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RowSet {
    bits: RoaringBitmap,
    /// `bits.len()`, which Roaring sums over its containers on each call.
    len: usize,
}

/// A row as Roaring keeps it. A view of more than 2³² rows is beyond what
/// any file the app opens holds; say so rather than wrap around.
fn key(row: usize) -> u32 {
    u32::try_from(row).unwrap_or_else(|_| panic!("row {row} is beyond the 2^32 rows a RowSet holds"))
}

impl RowSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// The rows `range`, all of them.
    pub(crate) fn from_range(range: std::ops::Range<usize>) -> Self {
        let mut bits = RoaringBitmap::new();
        if !range.is_empty() {
            bits.insert_range(key(range.start)..=key(range.end - 1));
        }
        Self { len: range.len(), bits }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(crate) fn contains(&self, row: usize) -> bool {
        u32::try_from(row).is_ok_and(|r| self.bits.contains(r))
    }

    /// The `pos`-th row (from 0), as `list[pos]` was.
    pub fn get(&self, pos: usize) -> Option<usize> {
        if pos >= self.len {
            return None;
        }
        self.bits.select(pos as u32).map(|r| r as usize)
    }

    pub(crate) fn first(&self) -> Option<usize> {
        self.bits.min().map(|r| r as usize)
    }

    pub(crate) fn last(&self) -> Option<usize> {
        self.bits.max().map(|r| r as usize)
    }

    /// How many rows are before `row`: where `row` is, or would go.
    pub fn partition_point(&self, row: usize) -> usize {
        match u32::try_from(row) {
            Ok(0) => 0,
            Ok(r) => self.bits.rank(r - 1) as usize,
            Err(_) => self.len,
        }
    }

    /// As `binary_search` on the list: `Ok(position)` of `row` if it is in
    /// the set, else `Err(position)` it would go at.
    pub fn binary_search(&self, row: &usize) -> Result<usize, usize> {
        let at = self.partition_point(*row);
        if self.contains(*row) { Ok(at) } else { Err(at) }
    }

    /// The rows, ascending.
    pub(crate) fn iter(&self) -> Iter<'_> {
        Iter(self.bits.iter())
    }

    /// The rows from row `row` on.
    fn iter_from_row(&self, row: usize) -> Iter<'_> {
        match u32::try_from(row) {
            Ok(r) => Iter(self.bits.range(r..)),
            Err(_) => Iter(self.bits.range(1..1)),
        }
    }

    /// The rows from the `pos`-th on.
    pub(crate) fn iter_from_pos(&self, pos: usize) -> Iter<'_> {
        match self.get(pos) {
            Some(row) => self.iter_from_row(row),
            None => Iter(self.bits.range(1..1)),
        }
    }

    /// Add `row`: cheap when it is after the last, as rows of a live file
    /// are.
    pub(crate) fn push(&mut self, row: usize) {
        let r = key(row);
        if self.bits.try_push(r).is_ok() || self.bits.insert(r) {
            self.len += 1;
        }
    }

    /// Add `rows`, ascending or not.
    pub fn extend(&mut self, rows: impl IntoIterator<Item = usize>) {
        for row in rows {
            self.push(row);
        }
    }

    /// Every row of `self` or `other`.
    pub(crate) fn union_with(&mut self, other: &RowSet) {
        self.bits |= &other.bits;
        self.len = self.bits.len() as usize;
    }

    /// The rows in both.
    pub fn intersect(&self, other: &RowSet) -> RowSet {
        let bits = &self.bits & &other.bits;
        RowSet { len: bits.len() as usize, bits }
    }

    /// Drop rows from `row` on.
    #[cfg(test)]
    fn truncate_from_row(&mut self, row: usize) {
        if let Ok(r) = u32::try_from(row) {
            self.bits.remove_range(r..);
            self.len = self.bits.len() as usize;
        }
    }

    /// Store runs of rows as runs: worth it once a set is complete and holds
    /// long stretches of rows (a Time Range).
    pub fn optimize(&mut self) {
        self.bits.optimize();
    }

    pub fn to_vec(&self) -> Vec<usize> {
        self.iter().collect()
    }

    /// Bytes the set holds on the heap, roughly: the containers' stores plus
    /// their headers.
    #[cfg(test)]
    pub(crate) fn memory_bytes(&self) -> usize {
        let s = self.bits.statistics();
        let stores = s.n_bytes_array_containers + s.n_bytes_bitset_containers + s.n_bytes_run_containers;
        // Each container: its key, its length and the store's own header.
        stores as usize + s.n_containers as usize * 32
    }
}

/// The rows of a set, ascending.
#[derive(Clone)]
pub struct Iter<'a>(roaring::bitmap::Iter<'a>);

impl fmt::Debug for Iter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("row_set::Iter")
    }
}

impl Iterator for Iter<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        self.0.next().map(|r| r as usize)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for Iter<'_> {
    fn next_back(&mut self) -> Option<usize> {
        self.0.next_back().map(|r| r as usize)
    }
}

impl<'a> IntoIterator for &'a RowSet {
    type Item = usize;
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl FromIterator<usize> for RowSet {
    fn from_iter<I: IntoIterator<Item = usize>>(rows: I) -> Self {
        let mut set = RowSet::new();
        set.extend(rows);
        set
    }
}

impl From<Vec<usize>> for RowSet {
    fn from(rows: Vec<usize>) -> Self {
        rows.into_iter().collect()
    }
}

impl From<&[usize]> for RowSet {
    fn from(rows: &[usize]) -> Self {
        rows.iter().copied().collect()
    }
}

impl<const N: usize> From<[usize; N]> for RowSet {
    fn from(rows: [usize; N]) -> Self {
        rows.into_iter().collect()
    }
}

impl PartialEq<Vec<usize>> for RowSet {
    fn eq(&self, other: &Vec<usize>) -> bool {
        self.len == other.len() && self.iter().eq(other.iter().copied())
    }
}

impl PartialEq<[usize]> for RowSet {
    fn eq(&self, other: &[usize]) -> bool {
        self.len == other.len() && self.iter().eq(other.iter().copied())
    }
}

impl fmt::Debug for RowSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pseudo-random ascending list, `n` rows below `max`.
    fn rows(seed: u64, n: usize, max: usize) -> Vec<usize> {
        let mut x = seed;
        let mut v: Vec<usize> = (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x as usize) % max
            })
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    fn check_like_vec(list: &[usize], probes: &[usize]) {
        let set = RowSet::from(list);
        assert_eq!(set.len(), list.len());
        assert_eq!(set.is_empty(), list.is_empty());
        assert_eq!(set.to_vec(), list);
        assert_eq!(set.first(), list.first().copied());
        assert_eq!(set.last(), list.last().copied());
        for (pos, &row) in list.iter().enumerate().take(2000) {
            assert_eq!(set.get(pos), Some(row));
        }
        assert_eq!(set.get(list.len()), None);
        for &p in probes {
            assert_eq!(set.contains(p), list.binary_search(&p).is_ok(), "contains {p}");
            assert_eq!(set.binary_search(&p), list.binary_search(&p), "binary_search {p}");
            assert_eq!(set.partition_point(p), list.partition_point(|&r| r < p), "partition_point {p}");
            let from: Vec<usize> = set.iter_from_row(p).take(5).collect();
            let want: Vec<usize> = list[list.partition_point(|&r| r < p)..].iter().take(5).copied().collect();
            assert_eq!(from, want, "iter_from_row {p}");
        }
        for pos in [0, 1, list.len() / 2, list.len().saturating_sub(1), list.len(), list.len() + 3] {
            let got: Vec<usize> = set.iter_from_pos(pos).take(5).collect();
            let want: Vec<usize> = list[pos.min(list.len())..].iter().take(5).copied().collect();
            assert_eq!(got, want, "iter_from_pos {pos}");
        }
    }

    #[test]
    fn reads_like_the_list() {
        let probes: Vec<usize> = (0..300).chain([65_535, 65_536, 65_537, 131_072, 1_000_000, 9_999_999]).collect();
        check_like_vec(&[], &probes);
        check_like_vec(&[7], &probes);
        check_like_vec(&(0..200).collect::<Vec<_>>(), &probes);
        check_like_vec(&(65_000..70_000).collect::<Vec<_>>(), &probes);
        check_like_vec(&rows(1, 5_000, 10_000_000), &probes);
        let dense = rows(2, 200_000, 300_000);
        let probes: Vec<usize> = probes.iter().copied().chain(dense.iter().step_by(997).copied()).collect();
        check_like_vec(&dense, &probes);
    }

    #[test]
    fn push_extend_union_intersect() {
        let mut set = RowSet::new();
        set.push(5);
        set.push(9);
        set.push(9);
        set.push(2);
        assert_eq!(set, vec![2, 5, 9]);
        set.extend([70_000, 1]);
        assert_eq!(set, vec![1, 2, 5, 9, 70_000]);
        let mut a = RowSet::from(vec![1, 3, 5]);
        a.union_with(&RowSet::from(vec![2, 3, 100_000]));
        assert_eq!(a, vec![1, 2, 3, 5, 100_000]);
        assert_eq!(a.len(), 5);
        assert_eq!(a.intersect(&RowSet::from(vec![3, 4, 100_000])), vec![3, 100_000]);
        a.truncate_from_row(4);
        assert_eq!(a, vec![1, 2, 3]);
    }

    #[test]
    fn from_range_and_optimize() {
        let mut set = RowSet::from_range(10..200_010);
        assert_eq!(set.len(), 200_000);
        assert_eq!(set.get(0), Some(10));
        assert_eq!(set.last(), Some(200_009));
        assert!(RowSet::from_range(5..5).is_empty());
        set.optimize();
        assert!(set.memory_bytes() < 1_000, "a run costs a few bytes: {}", set.memory_bytes());
        assert_eq!(set.partition_point(100), 90);
    }

    #[test]
    fn dense_set_costs_at_most_two_bytes_per_row() {
        let set = RowSet::from(rows(3, 2_900_000, 3_000_000));
        assert!(set.memory_bytes() <= 2 * 3_000_000, "{} bytes", set.memory_bytes());
    }
}

/// Task 1.3 of `roaring-match-sets`: the time of a lookup on 100,000,000
/// rows. `cargo test --release -p log_core --lib row_set_probe -- --ignored --nocapture`
#[cfg(test)]
mod probe {
    use super::*;
    use std::time::Instant;

    const ROWS: usize = 100_000_000;

    fn time(label: &str, set: &RowSet) {
        let n = 2_000;
        let step = set.len().max(1) / n;
        let t = Instant::now();
        let mut sink = 0usize;
        for i in 0..n {
            sink ^= set.get(i * step).unwrap_or(0);
        }
        let get = t.elapsed() / n as u32;
        let t = Instant::now();
        for i in 0..n {
            sink ^= set.partition_point(i * (ROWS / n));
        }
        let rank = t.elapsed() / n as u32;
        let t = Instant::now();
        for i in 0..n {
            sink ^= set.iter_from_pos(i * step).take(60).sum::<usize>();
        }
        let page = t.elapsed() / n as u32;
        println!(
            "{label:<28} rows {:>11}  {:>10} B ({:.3} B/row of view)  get {get:?}  rank {rank:?}  page of 60 {page:?}  [{sink}]",
            set.len(),
            set.memory_bytes(),
            set.memory_bytes() as f64 / ROWS as f64,
        );
    }

    #[test]
    #[ignore]
    fn row_set_probe() {
        let half: RowSet = (0..ROWS).filter(|r| (r.wrapping_mul(2654435761) >> 7) & 1 == 0).collect();
        time("50% scattered", &half);
        let sparse: RowSet = (0..ROWS).step_by(100_000).collect();
        time("0.001% scattered", &sparse);
        let mut range = RowSet::from_range(20_000_000..70_000_000);
        time("one stretch", &range);
        range.optimize();
        time("one stretch, optimize()", &range);
        let mut half_opt = half.clone();
        let t = Instant::now();
        half_opt.optimize();
        println!("optimize() of 50% scattered: {:?}", t.elapsed());
    }
}
