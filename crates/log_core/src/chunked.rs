//! A list that grows at its end and is shared by its copies: its items are
//! kept in chunks of [`CHUNK`], each behind an `Arc`. A copy shares every
//! chunk; adding to a copy writes only its last chunk (copied first when it
//! is shared). So a Live Log Space built again with new rows at the end
//! copies at most one chunk and the list of chunks (one pointer per
//! `CHUNK` items), not the rows.

use std::sync::Arc;

/// Items per chunk.
pub const CHUNK: usize = 1 << CHUNK_BITS;
const CHUNK_BITS: u32 = 12;

#[derive(Clone)]
pub struct Chunked<T> {
    /// Full chunks, then the last one (full or not); never an empty one.
    chunks: Vec<Arc<Vec<T>>>,
    len: usize,
}

impl<T> Default for Chunked<T> {
    fn default() -> Self {
        Self { chunks: Vec::new(), len: 0 }
    }
}

impl<T: Clone> Chunked<T> {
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
        if i >= self.len {
            return None;
        }
        self.chunks.get(i >> CHUNK_BITS)?.get(i & (CHUNK - 1))
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ {
        self.chunks.iter().flat_map(|c| c.iter())
    }

    pub fn push(&mut self, item: T) {
        match self.chunks.last_mut() {
            Some(last) if last.len() < CHUNK => Arc::make_mut(last).push(item),
            _ => {
                let mut c = Vec::with_capacity(CHUNK);
                c.push(item);
                self.chunks.push(Arc::new(c));
            }
        }
        self.len += 1;
    }

    pub fn extend(&mut self, items: impl IntoIterator<Item = T>) {
        for item in items {
            self.push(item);
        }
    }

    /// Keeps the first `len` items.
    pub fn truncate(&mut self, len: usize) {
        if len >= self.len {
            return;
        }
        self.chunks.truncate(len.div_ceil(CHUNK));
        let rest = len & (CHUNK - 1);
        if rest > 0 {
            if let Some(last) = self.chunks.last_mut() {
                Arc::make_mut(last).truncate(rest);
            }
        }
        self.len = len;
    }

    /// Takes the items from `at` on out.
    pub fn split_off(&mut self, at: usize) -> Vec<T> {
        let tail: Vec<T> = self.iter().skip(at).cloned().collect();
        self.truncate(at);
        tail
    }

    /// Whether `o` holds its chunks: one is the other with items added, or
    /// they are copies. For tests (this crate's and `log_nsh`'s) only.
    #[doc(hidden)]
    pub fn shares_with(&self, o: &Self) -> bool {
        self.chunks.first().zip(o.chunks.first()).is_some_and(|(a, b)| Arc::ptr_eq(a, b))
    }
}

impl<T: Clone> FromIterator<T> for Chunked<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut c = Self::new();
        c.extend(iter);
        c
    }
}

impl<T: Clone> From<Vec<T>> for Chunked<T> {
    fn from(v: Vec<T>) -> Self {
        v.into_iter().collect()
    }
}

impl<T: Clone + PartialEq> PartialEq for Chunked<T> {
    fn eq(&self, o: &Self) -> bool {
        self.len == o.len && self.iter().eq(o.iter())
    }
}

impl<T: Clone + Eq> Eq for Chunked<T> {}

impl<T: Clone + std::fmt::Debug> std::fmt::Debug for Chunked<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_reads_and_cuts_as_a_vec_does() {
        let n = CHUNK * 2 + 7;
        let v: Vec<u64> = (0..n as u64).collect();
        let mut c: Chunked<u64> = v.clone().into();
        assert_eq!(c.len(), n);
        assert!(c.iter().copied().eq(v.iter().copied()));
        assert_eq!((c.get(0), c.get(CHUNK), c.get(n - 1), c.get(n)), (Some(&0), Some(&(CHUNK as u64)), Some(&(n as u64 - 1)), None));
        let tail = c.split_off(CHUNK + 3);
        assert_eq!(tail, v[CHUNK + 3..].to_vec());
        assert_eq!(c.len(), CHUNK + 3);
        c.truncate(CHUNK);
        assert_eq!(c.len(), CHUNK);
        c.push(9);
        assert_eq!(c.get(CHUNK), Some(&9));
        c.truncate(0);
        assert!(c.is_empty() && c.iter().next().is_none());
    }

    #[test]
    fn a_copy_shares_its_chunks_and_items_added_to_it_are_its_own() {
        let a: Chunked<u64> = (0..(CHUNK * 3) as u64 + 5).collect();
        let mut b = a.clone();
        b.extend([7, 8]);
        // Every full chunk is still the one `a` holds.
        assert!(a.chunks[..3].iter().zip(&b.chunks[..3]).all(|(x, y)| Arc::ptr_eq(x, y)));
        assert!(b.shares_with(&a));
        assert_eq!(a.len() + 2, b.len());
        assert_eq!(a.get(a.len()), None);
        assert_eq!(b.get(a.len()), Some(&7));
        // Another copy of `a` added to does not see `b`'s items.
        let mut c = a.clone();
        c.push(1);
        assert_eq!((b.get(a.len()), c.get(a.len())), (Some(&7), Some(&1)));
    }
}
