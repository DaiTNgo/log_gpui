/// Cuts a stream of bytes into lines and keeps the unfinished last line until
/// its newline arrives, however the stream is cut (a UTF-8 character
/// included).
#[derive(Debug, Default, Clone)]
pub(crate) struct LineSplitter {
    pending: Vec<u8>,
    /// What the first bytes of the file said (`LocalFileSource`): see
    /// [`LineSplitter::set_head`] and [`LineSplitter::utf16`].
    head: Head,
}

/// What a splitter knows of the file it cuts into lines.
#[derive(Debug, Default, Clone)]
struct Head {
    /// The file's first bytes were looked at.
    seen: bool,
    /// The file starts with a UTF-16 byte order mark: it is not cut into lines.
    utf16: bool,
    /// The app was told so (`SourceStatus::Utf16`), and not told otherwise since.
    told: bool,
    /// The next bytes pushed start a file: a UTF-8 byte order mark at their
    /// start is not part of the first line.
    at_start: bool,
    /// Bytes of that mark left out, to count in the length of the first line.
    owed: u32,
}

impl LineSplitter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The lines completed by `bytes`, without their line ends.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.push_with_lens(bytes).0
    }

    /// `push`, and the length of each line in the stream, line end included.
    pub(crate) fn push_with_lens(&mut self, bytes: &[u8]) -> (Vec<String>, Vec<u32>) {
        let mut lines = Vec::new();
        let mut lens = Vec::new();
        let mut rest = bytes;
        if std::mem::take(&mut self.head.at_start) {
            // The first line of a file starts after its UTF-8 byte order mark.
            let bom = crate::index::encoding::utf8_bom_len(rest);
            rest = &rest[bom..];
            self.head.owed += bom as u32;
        }
        while let Some(pos) = memchr::memchr(b'\n', rest) {
            // The mark left out counts in the first line's length: the
            // lengths add up to the bytes of the stream.
            let owed = std::mem::take(&mut self.head.owed);
            if self.pending.is_empty() {
                // Nothing held over: decode from the bytes, no copy first.
                lens.push((pos + 1) as u32 + owed);
                lines.push(decode_line(&rest[..pos]));
            } else {
                self.pending.extend_from_slice(&rest[..pos]);
                lens.push((self.pending.len() + 1) as u32 + owed);
                lines.push(decode_line(&std::mem::take(&mut self.pending)));
            }
            rest = &rest[pos + 1..];
        }
        self.pending.extend_from_slice(rest);
        (lines, lens)
    }

    /// The unfinished last line, when no more bytes will come (a command
    /// that ended without a newline).
    pub(crate) fn finish(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        Some(decode_line(&std::mem::take(&mut self.pending)))
    }

    /// Bytes of the unfinished line.
    pub(crate) fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// A new file (or the same one cut short) is read from its start: what
    /// was held of the one before is dropped, and its first bytes are looked
    /// at again. What the app was told stays, to be told otherwise.
    pub(crate) fn clear(&mut self) {
        self.pending.clear();
        self.head = Head { told: self.head.told, ..Head::default() };
    }

    /// Whether the first bytes of the file were looked at since it started.
    pub(crate) fn head_seen(&self) -> bool {
        self.head.seen
    }

    /// The first bytes of the file were looked at: they are a UTF-16 byte
    /// order mark (`utf16`: the file is not cut into lines), or the bytes
    /// pushed next are the start of the file (`at_start`: a UTF-8 byte order
    /// mark is left out of the first line).
    pub(crate) fn set_head(&mut self, utf16: bool, at_start: bool) {
        self.head.seen = true;
        self.head.utf16 = utf16;
        self.head.at_start = at_start && !utf16;
    }

    /// The file starts with a UTF-16 byte order mark.
    pub(crate) fn utf16(&self) -> bool {
        self.head.utf16
    }

    /// Whether the app has to be told of the file's encoding now (true once
    /// per change: UTF-16 not told yet, or told and the file is not any more).
    pub(crate) fn encoding_news(&mut self) -> Option<bool> {
        if self.head.utf16 == self.head.told {
            return None;
        }
        self.head.told = self.head.utf16;
        Some(self.head.utf16)
    }
}

pub(crate) fn decode_line(bytes: &[u8]) -> String {
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod timing {
    use super::LineSplitter;
    use std::time::Instant;

    /// Before/after measure for the newline search; run with
    /// `cargo test -p log_core --release --lib splitter_timing -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn splitter_timing() {
        for line_len in [120usize, 4096] {
            let mut line = vec![b'x'; line_len - 1];
            line.push(b'\n');
            let buf: Vec<u8> = line.iter().copied().cycle().take(64 << 20).collect();
            let mut best = f64::MAX;
            for _ in 0..5 {
                let mut s = LineSplitter::new();
                let t = Instant::now();
                // Feed in 64 KiB reads, as a live stream would arrive.
                let mut n = 0;
                for chunk in buf.chunks(64 << 10) {
                    n += s.push_with_lens(chunk).1.len();
                }
                best = best.min(t.elapsed().as_secs_f64());
                assert_eq!(n, buf.len() / line_len);
            }
            println!("splitter {line_len}-byte lines, 64 MiB: {:.1} ms ({:.0} MiB/s)", best * 1e3, 64.0 / best);
        }
    }
}

#[cfg(test)]
mod bom_tests {
    use super::LineSplitter;

    const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

    fn from_start() -> LineSplitter {
        let mut s = LineSplitter::new();
        s.set_head(false, true);
        s
    }

    /// The first line of a file has no byte order mark; its length still counts it, so lengths add up to the stream.
    #[test]
    fn a_utf8_mark_at_the_start_of_a_file_is_left_out_of_the_first_line() {
        let mut s = from_start();
        let bytes = [&BOM[..], b"10:00:01 INFO start\n10:00:02 INFO next\n"].concat();
        let (lines, lens) = s.push_with_lens(&bytes);
        assert_eq!(lines, ["10:00:01 INFO start", "10:00:02 INFO next"]);
        assert_eq!(lens, [23, 19]);
        assert_eq!(lens.iter().sum::<u32>() as usize, bytes.len());
    }

    #[test]
    fn the_mark_is_left_out_when_the_first_line_comes_in_pieces() {
        let mut s = from_start();
        assert!(s.push(&[&BOM[..], b"10:00:01 IN"].concat()).is_empty());
        assert_eq!(s.push(b"FO start\n"), ["10:00:01 INFO start"]);
    }

    #[test]
    fn only_the_start_of_a_file_has_a_mark_to_leave_out() {
        // Not told it is the start (a file read from the middle, a stream): kept as it came.
        let mut s = LineSplitter::new();
        assert_eq!(s.push(&[&BOM[..], b"x\n"].concat()), ["\u{FEFF}x"]);
        // Told, but the bytes do not start with one: nothing is left out, and it is asked once.
        let mut s = from_start();
        assert_eq!(s.push(b"abc\n"), ["abc"]);
        assert_eq!(s.push(&[&BOM[..], b"x\n"].concat()), ["\u{FEFF}x"]);
        // The file starts again: its mark is left out again.
        s.clear();
        s.set_head(false, true);
        assert_eq!(s.push(&[&BOM[..], b"y\n"].concat()), ["y"]);
    }

    #[test]
    fn a_utf16_file_is_told_once_and_a_file_that_is_not_any_more_is_told_too() {
        let mut s = LineSplitter::new();
        assert_eq!(s.encoding_news(), None);
        s.set_head(true, true);
        assert!(s.utf16());
        assert_eq!(s.encoding_news(), Some(true));
        assert_eq!(s.encoding_news(), None);
        // Another file at the path: looked at again, and told it is fine.
        s.clear();
        assert!(!s.head_seen());
        s.set_head(false, true);
        assert_eq!(s.encoding_news(), Some(false));
        assert_eq!(s.encoding_news(), None);
    }
}
