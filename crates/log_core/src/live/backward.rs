use super::line_time::line_timestamp;
use super::splitter::decode_line;
use std::collections::VecDeque;

/// Lines this much older than the Starting Time are still kept: writers of a
/// log do not agree on the second.
pub(crate) const START_SLACK_SECS: f64 = 1.0;

/// Bytes of a file at an offset. A local file and an SFTP handle both fit.
pub trait ReadAt {
    /// Read up to `buf.len()` bytes at `offset`; fewer only at the end.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize>;
}

impl ReadAt for std::fs::File {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        use std::io::{Read, Seek, SeekFrom};
        self.seek(SeekFrom::Start(offset))?;
        let mut done = 0;
        while done < buf.len() {
            let n = self.read(&mut buf[done..])?;
            if n == 0 {
                break;
            }
            done += n;
        }
        Ok(done)
    }
}

impl ReadAt for Vec<u8> {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        let start = (offset as usize).min(self.len());
        let n = buf.len().min(self.len() - start);
        buf[..n].copy_from_slice(&self[start..start + n]);
        Ok(n)
    }
}

/// Cut `lines` (in file order) at the Starting Time `time`: the last Parent
/// Line older than it, and the Continuation Lines that belong to that line,
/// are dropped with everything above. `true` when such a line was found.
pub(crate) fn cut_before_start(mut lines: Vec<String>, mut lens: Vec<u32>, time: f64) -> (Vec<String>, Vec<u32>, bool) {
    let limit = time - START_SLACK_SECS;
    let Some(old) = lines.iter().rposition(|l| line_timestamp(l).is_some_and(|t| t < limit)) else {
        return (lines, lens, false);
    };
    let keep_from = lines[old + 1..]
        .iter()
        .position(|l| line_timestamp(l).is_some())
        .map_or(lines.len(), |i| old + 1 + i);
    lines.drain(..keep_from);
    lens.drain(..keep_from);
    (lines, lens, true)
}

/// Reads the lines of a file from the end towards the start, a block at a
/// time. The first batch holds the last complete lines; the unfinished line
/// after the last newline is left to the forward reader (`follow_offset`).
///
/// The reader only plans the reads (`want_block`) and takes the bytes
/// (`absorb_block`), so a synchronous file and an SFTP handle driven with
/// `await` share the same logic.
#[derive(Debug, Clone)]
pub(crate) struct BackwardLines {
    /// Start of the bytes held in `blocks`.
    pos: u64,
    /// Bytes from `pos` on, as read: the oldest block first. Their first
    /// segment (up to the first newline) is the end of a line whose start is
    /// still further up, unless `pos` is 0. A block read is put in front of
    /// the others, not copied in front of their bytes, so reading many blocks
    /// before a batch is linear; the bytes are joined once, when a batch is
    /// taken.
    blocks: VecDeque<Vec<u8>>,
    /// Bytes in `blocks`.
    held: usize,
    /// Newlines in `blocks`, counted in each block once as it comes.
    newlines: usize,
    block: usize,
    first: bool,
    follow_offset: u64,
    /// Starting Time: reading stops at the first Parent Line older than it.
    stop_before: Option<f64>,
    stopped: bool,
}

impl BackwardLines {
    /// `end` is the size of the file when reading starts.
    pub(crate) fn new(end: u64, block: usize) -> Self {
        Self {
            pos: end,
            blocks: VecDeque::new(),
            held: 0,
            newlines: 0,
            block: block.max(1),
            first: true,
            follow_offset: end,
            stop_before: None,
            stopped: false,
        }
    }

    /// Stop at the first Parent Line older than `time` (less a second of
    /// slack): that line and the Continuation Lines of it are not given, and
    /// nothing older is read.
    pub(crate) fn with_stop_before(mut self, time: Option<f64>) -> Self {
        self.stop_before = time;
        self
    }

    /// Whether a line older than the Starting Time was found.
    pub(crate) fn reached_start_time(&self) -> bool {
        self.stopped
    }

    /// Where forward reading continues: just after the last newline.
    pub(crate) fn follow_offset(&self) -> u64 {
        self.follow_offset
    }

    pub(crate) fn is_done(&self) -> bool {
        self.pos == 0 && self.held == 0
    }

    /// The next block to read as `(offset, length)`, or `None` when enough is
    /// held to give `max_lines` lines.
    pub(crate) fn want_block(&self, max_lines: usize) -> Option<(u64, usize)> {
        if self.pos == 0 {
            return None;
        }
        // One more newline than wanted: the first segment may be cut.
        if !self.first && self.newlines > max_lines.max(1) {
            return None;
        }
        let take = (self.block as u64).min(self.pos) as usize;
        Some((self.pos - take as u64, take))
    }

    /// Add the block read at the offset `want_block` gave.
    pub(crate) fn absorb_block(&mut self, mut block: Vec<u8>) {
        self.pos -= block.len().min(self.pos as usize) as u64;
        if self.first {
            // Nothing held has a newline yet: the last one, if any, is in
            // this block.
            if let Some(last) = memchr::memrchr(b'\n', &block) {
                // Drop the unfinished tail line.
                self.follow_offset = self.pos + last as u64 + 1;
                block.truncate(last + 1);
                self.clear_held();
                self.first = false;
            } else if self.pos == 0 {
                // No newline in the whole file: nothing complete.
                self.follow_offset = 0;
                block.clear();
                self.clear_held();
                self.first = false;
            }
        }
        if block.is_empty() {
            return;
        }
        self.newlines += memchr::memchr_iter(b'\n', &block).count();
        self.held += block.len();
        self.blocks.push_front(block);
    }

    fn clear_held(&mut self) {
        self.blocks.clear();
        self.held = 0;
        self.newlines = 0;
    }

    /// The bytes held, joined once.
    fn take_held(&mut self) -> Vec<u8> {
        let data = if self.blocks.len() == 1 {
            self.blocks.pop_front().unwrap_or_default()
        } else {
            let mut data = Vec::with_capacity(self.held);
            for b in self.blocks.drain(..) {
                data.extend_from_slice(&b);
            }
            data
        };
        self.held = 0;
        self.newlines = 0;
        data
    }

    /// `take_batch`, and the length of each line in the file, line end
    /// included.
    pub(crate) fn take_batch_with_lens(&mut self, max_lines: usize) -> (Vec<String>, Vec<u32>) {
        let max_lines = max_lines.max(1);
        if self.first {
            // Only an empty file gets here.
            self.first = false;
            self.follow_offset = 0;
            self.clear_held();
            return (Vec::new(), Vec::new());
        }
        let newlines = self.newlines;
        let mut data = self.take_held();
        // The lines given are the last `max_lines` held, found from the end:
        // only their bytes are looked at. Every line held ends with a newline;
        // the first one is the end of a line cut by the block (left held)
        // unless the file's start was reached.
        let mut taken: Vec<(usize, usize)> = Vec::with_capacity(max_lines.min(newlines));
        let mut end = data.len();
        let mut above = memchr::memrchr_iter(b'\n', &data[..end.saturating_sub(1)]);
        while taken.len() < max_lines && end > 0 {
            let start = above.next().map_or(0, |nl| nl + 1);
            if start == 0 && self.pos > 0 {
                break;
            }
            taken.push((start, end));
            end = start;
        }
        let lines: Vec<String> = taken.iter().rev().map(|&(a, b)| decode_line(&data[a..b - 1])).collect();
        let lens: Vec<u32> = taken.iter().rev().map(|&(a, b)| (b - a) as u32).collect();
        // What is left, the bytes above the lines given, stays in place.
        data.truncate(end);
        if !data.is_empty() {
            self.held = data.len();
            self.newlines = newlines.saturating_sub(taken.len());
            self.blocks.push_back(data);
        }
        self.cut_at_start_time(lines, lens)
    }

    /// Set the Starting Time after the first batch was read (it is what tells
    /// the time of the end of the file) and apply it to that batch.
    pub(crate) fn cut_batch_at(&mut self, time: f64, lines: Vec<String>, lens: Vec<u32>) -> (Vec<String>, Vec<u32>) {
        self.stop_before = Some(time);
        self.cut_at_start_time(lines, lens)
    }

    /// Drop what is older than the Starting Time, if the batch reaches it.
    fn cut_at_start_time(&mut self, lines: Vec<String>, lens: Vec<u32>) -> (Vec<String>, Vec<u32>) {
        let Some(time) = self.stop_before else { return (lines, lens) };
        let (lines, lens, found) = cut_before_start(lines, lens, time);
        if found {
            self.stopped = true;
            self.pos = 0;
            self.clear_held();
        }
        (lines, lens)
    }

    /// Synchronous convenience over a `ReadAt`.
    #[cfg(test)]
    fn next_batch<R: ReadAt>(&mut self, src: &mut R, max_lines: usize) -> std::io::Result<Vec<String>> {
        Ok(self.next_batch_with_lens(src, max_lines)?.0)
    }

    /// `next_batch`, and the length of each line in the file.
    #[cfg(test)]
    fn next_batch_with_lens<R: ReadAt>(
        &mut self,
        src: &mut R,
        max_lines: usize,
    ) -> std::io::Result<(Vec<String>, Vec<u32>)> {
        while let Some((offset, len)) = self.want_block(max_lines) {
            let mut block = vec![0u8; len];
            let n = src.read_at(offset, &mut block)?;
            block.truncate(n);
            if n < len {
                // A short read inside the file: the file shrank; stop here.
                self.absorb_block(block);
                self.pos = 0;
                break;
            }
            self.absorb_block(block);
        }
        Ok(self.take_batch_with_lens(max_lines))
    }
}

#[cfg(test)]
mod block_tests {
    use super::*;

    /// A file of `n` numbered lines of varying length.
    fn numbered(n: usize) -> (Vec<u8>, Vec<String>) {
        let lines: Vec<String> = (0..n).map(|i| format!("line {i} {}", "x".repeat(i % 37))).collect();
        let mut text = lines.join("\n").into_bytes();
        text.push(b'\n');
        (text, lines)
    }

    /// Every batch, read back to the file's start, in file order.
    fn read_all(src: &mut Vec<u8>, block: usize, max_lines: usize) -> (Vec<String>, Vec<u32>, usize) {
        let mut b = BackwardLines::new(src.len() as u64, block);
        let mut batches: Vec<(Vec<String>, Vec<u32>)> = Vec::new();
        let mut guard = 0;
        while !b.is_done() {
            let batch = b.next_batch_with_lens(src, max_lines).unwrap();
            assert!(batch.0.len() <= max_lines.max(1));
            batches.push(batch);
            guard += 1;
            assert!(guard < 100_000, "no progress");
        }
        let count = batches.len();
        let (mut lines, mut lens) = (Vec::new(), Vec::new());
        for (l, n) in batches.into_iter().rev() {
            lines.extend(l);
            lens.extend(n);
        }
        (lines, lens, count)
    }

    #[test]
    fn many_small_blocks_per_batch_give_every_line_once_in_order() {
        let (text, want) = numbered(5_000);
        let mut src = text.clone();
        // Blocks far smaller than a batch: each batch is many blocks.
        for (block, max) in [(7, 1_000), (64, 333), (4096, 5_000), (1, 50), (13, 1)] {
            let (lines, lens, batches) = read_all(&mut src, block, max);
            assert_eq!(lines, want, "block {block}, batch {max}");
            assert_eq!(lens.iter().map(|&n| n as usize).sum::<usize>(), text.len());
            assert!(batches >= want.len().div_ceil(max));
        }
    }

    #[test]
    fn the_unfinished_tail_line_is_left_across_many_blocks() {
        let (mut text, want) = numbered(300);
        // A long tail line with no newline, longer than many blocks.
        let tail = "t".repeat(500);
        text.extend_from_slice(tail.as_bytes());
        let mut src = text.clone();
        let mut b = BackwardLines::new(src.len() as u64, 16);
        let first = b.next_batch(&mut src, 10).unwrap();
        assert_eq!(first, want[290..]);
        assert_eq!(b.follow_offset(), (text.len() - tail.len()) as u64);
        let (lines, _, _) = read_all(&mut src, 16, 10);
        assert_eq!(lines, want);
    }

    #[test]
    fn a_file_without_newline_gives_nothing() {
        let mut src = b"no newline at all, longer than a block".to_vec();
        let (lines, _, _) = read_all(&mut src, 4, 10);
        assert!(lines.is_empty());
        let mut b = BackwardLines::new(src.len() as u64, 4);
        assert!(b.next_batch(&mut src, 10).unwrap().is_empty());
        assert_eq!(b.follow_offset(), 0);
        assert!(b.is_done());
    }

    #[test]
    fn multibyte_text_split_across_blocks_is_whole() {
        let lines: Vec<String> = (0..200).map(|i| format!("{i} héllo wörld ✓ {}", "日本".repeat(i % 5))).collect();
        let mut text = lines.join("\n").into_bytes();
        text.push(b'\n');
        let mut src = text;
        for block in [1, 3, 5, 17] {
            let (got, _, _) = read_all(&mut src, block, 7);
            assert_eq!(got, lines, "block {block}");
        }
    }
}

#[cfg(test)]
mod start_time_tests {
    use super::*;

    fn lines_from(text: &str, t: Option<f64>, max: usize) -> (Vec<String>, bool) {
        let mut src = text.as_bytes().to_vec();
        let mut b = BackwardLines::new(src.len() as u64, 16).with_stop_before(t);
        let got = b.next_batch(&mut src, max).unwrap();
        (got, b.reached_start_time())
    }

    fn t(s: &str) -> f64 {
        line_timestamp(&format!("{s} INFO x")).unwrap()
    }

    const LOG: &str = "2026-10-19 09:00:00 INFO old\n  old continued\n2026-10-19 10:00:00 INFO a\n  a continued\n2026-10-19 10:05:00 INFO b\n";

    #[test]
    fn stops_at_the_first_older_parent_line_and_keeps_continuations_of_new_ones() {
        let (got, stopped) = lines_from(LOG, Some(t("2026-10-19 10:00:00")), 100);
        assert!(stopped);
        assert_eq!(got, ["2026-10-19 10:00:00 INFO a", "  a continued", "2026-10-19 10:05:00 INFO b"]);
    }

    #[test]
    fn a_line_without_time_between_new_lines_stays() {
        let text = "2026-10-19 10:00:00 INFO a\nno time\n2026-10-19 10:01:00 INFO b\n";
        let (got, stopped) = lines_from(text, Some(t("2026-10-19 09:00:00")), 100);
        assert!(!stopped);
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn a_second_of_skew_is_tolerated() {
        let text = "2026-10-19 09:59:59 INFO a\n2026-10-19 10:00:01 INFO b\n";
        let (got, stopped) = lines_from(text, Some(t("2026-10-19 10:00:00")), 100);
        assert!(!stopped);
        assert_eq!(got.len(), 2);
        let text = "2026-10-19 09:59:58 INFO a\n2026-10-19 10:00:01 INFO b\n";
        let (got, stopped) = lines_from(text, Some(t("2026-10-19 10:00:00")), 100);
        assert!(stopped);
        assert_eq!(got, ["2026-10-19 10:00:01 INFO b"]);
    }

    #[test]
    fn everything_older_gives_no_lines() {
        let (got, stopped) = lines_from(LOG, Some(t("2026-10-19 11:00:00")), 100);
        assert!(stopped);
        assert!(got.is_empty());
    }

    #[test]
    fn without_a_start_time_nothing_changes() {
        let (got, stopped) = lines_from(LOG, None, 100);
        assert!(!stopped);
        assert_eq!(got.len(), 5);
    }

    #[test]
    fn the_start_time_is_found_across_batches() {
        // Only two lines per batch: the old line is in a later batch.
        let mut src = LOG.as_bytes().to_vec();
        let mut b = BackwardLines::new(src.len() as u64, 16).with_stop_before(Some(t("2026-10-19 10:00:00")));
        let first = b.next_batch(&mut src, 2).unwrap();
        assert_eq!(first, ["  a continued", "2026-10-19 10:05:00 INFO b"]);
        assert!(!b.reached_start_time());
        let second = b.next_batch(&mut src, 3).unwrap();
        assert_eq!(second, ["2026-10-19 10:00:00 INFO a"]);
        assert!(b.reached_start_time() && b.is_done());
    }
}
