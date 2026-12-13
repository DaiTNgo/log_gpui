/// Cuts a stream of bytes into lines and keeps the unfinished last line until
/// its newline arrives, however the stream is cut (a UTF-8 character
/// included).
#[derive(Debug, Default, Clone)]
pub(crate) struct LineSplitter {
    pending: Vec<u8>,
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
        while let Some(pos) = memchr::memchr(b'\n', rest) {
            if self.pending.is_empty() {
                // Nothing held over: decode from the bytes, no copy first.
                lens.push((pos + 1) as u32);
                lines.push(decode_line(&rest[..pos]));
            } else {
                self.pending.extend_from_slice(&rest[..pos]);
                lens.push((self.pending.len() + 1) as u32);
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

    pub(crate) fn clear(&mut self) {
        self.pending.clear();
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
