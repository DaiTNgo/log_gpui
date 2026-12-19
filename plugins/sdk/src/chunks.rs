//! Joining Chunks: a record cut into pieces written on lines one right after another
//! (a program with a line-length limit), each marked with the record's key and
//! `[index/total]`, `index` from 1.
//!
//! ```ignore
//! match chunks.push(span_id, n, index, total, piece, out) {
//!     Some(whole) => read_record(whole.lines, whole.text, out),
//!     None => {} // waiting for the next Chunk, or broken (a diagnostic was added)
//! }
//! // and at the end of each batch:
//! chunks.end_batch(last, out);
//! ```
//!
//! Diagnostics, field `chunk`: `missing` (a record's Chunks stopped before its last and
//! another record began), `out of order` (a Chunk not right after the one before it, or
//! of another record), `bad [i/n]`, `file ended before last chunk`. Each is at the first
//! line of the record it drops.

use crate::{Lines, Out};

struct Pending {
    key: u64,
    total: u32,
    next: u32,
    first: u64,
    last_line: u64,
}

/// A record whose Chunks are all in.
pub struct Whole<'a> {
    pub lines: Lines,
    /// The pieces, joined.
    pub text: &'a str,
}

/// The record being joined. One per file (Chunks of two records never interleave).
#[derive(Default)]
pub struct Chunks {
    pending: Option<Pending>,
    text: String,
}

impl Chunks {
    pub fn new() -> Chunks {
        Chunks::default()
    }

    /// Takes Chunk `index` of `total` of record `key`, on line `line`. Gives the record
    /// when this was its last Chunk.
    pub fn push(
        &mut self,
        key: u64,
        line: u64,
        index: u32,
        total: u32,
        piece: &str,
        out: &mut Out,
    ) -> Option<Whole<'_>> {
        if index == 0 || total == 0 || index > total {
            out.error("chunk", "bad [i/n]", line);
            return None;
        }
        if index == 1 {
            if let Some(p) = self.pending.take() {
                out.error("chunk", "missing", p.first);
            }
            self.text.clear();
            self.pending = Some(Pending {
                key,
                total,
                next: 1,
                first: line,
                last_line: line,
            });
        }
        let fits = self.pending.as_ref().is_some_and(|p| {
            p.key == key
                && p.next == index
                && p.total == total
                && (index == 1 || p.last_line + 1 == line)
        });
        if !fits {
            let at = self.pending.take().map_or(line, |p| p.first);
            out.error("chunk", "out of order", at);
            return None;
        }
        self.text.push_str(piece);
        let p = self.pending.as_mut()?;
        p.next += 1;
        p.last_line = line;
        if index < total {
            return None;
        }
        let p = self.pending.take()?;
        let count = u32::try_from(p.last_line - p.first + 1).unwrap_or(u32::MAX);
        Some(Whole {
            lines: Lines {
                first: p.first,
                count,
            },
            text: &self.text,
        })
    }

    /// Ends a batch: at the end of a file (`last`) a record still waiting is dropped
    /// with `chunk: file ended before last chunk`; otherwise its first line is held.
    pub fn end_batch(&mut self, last: bool, out: &mut Out) {
        let Some(first) = self.pending.as_ref().map(|p| p.first) else {
            return;
        };
        if last {
            self.pending = None;
            out.error("chunk", "file ended before last chunk", first);
        } else {
            out.hold(first);
        }
    }

    /// The first line of the record waiting for more Chunks.
    pub fn held_from(&self) -> Option<u64> {
        self.pending.as_ref().map(|p| p.first)
    }
}

/// Reads a `[i/n]` mark.
pub fn mark(s: &str) -> Option<(u32, u32)> {
    let (i, n) = s.strip_prefix('[')?.strip_suffix(']')?.split_once('/')?;
    Some((i.parse().ok()?, n.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(
        c: &mut Chunks,
        out: &mut Out,
        key: u64,
        line: u64,
        i: u32,
        n: u32,
        piece: &str,
    ) -> Option<(Lines, String)> {
        c.push(key, line, i, n, piece, out)
            .map(|w| (w.lines, w.text.to_string()))
    }

    #[test]
    fn joins_three() {
        let (mut c, mut out) = (Chunks::new(), Out::default());
        assert!(joined(&mut c, &mut out, 7, 40, 1, 3, "ab").is_none());
        assert!(joined(&mut c, &mut out, 7, 41, 2, 3, "cd").is_none());
        assert_eq!(c.held_from(), Some(40));
        let (lines, text) = joined(&mut c, &mut out, 7, 42, 3, 3, "ef").unwrap();
        assert_eq!((lines.first, lines.count, text.as_str()), (40, 3, "abcdef"));
        assert!(out.diag_texts().is_empty());
    }

    #[test]
    fn missing_out_of_order_and_end() {
        let (mut c, mut out) = (Chunks::new(), Out::default());
        joined(&mut c, &mut out, 1, 10, 1, 2, "a");
        joined(&mut c, &mut out, 2, 11, 1, 1, "b"); // 1 lost its 2/2
        joined(&mut c, &mut out, 3, 12, 1, 2, "c");
        joined(&mut c, &mut out, 3, 14, 2, 2, "d"); // a line between
        joined(&mut c, &mut out, 4, 15, 1, 2, "e");
        c.end_batch(true, &mut out);
        assert_eq!(
            out.diag_texts(),
            [
                ("chunk", "missing", 10),
                ("chunk", "out of order", 12),
                ("chunk", "file ended before last chunk", 15)
            ]
        );
        assert_eq!(mark("[2/3]"), Some((2, 3)));
    }
}
