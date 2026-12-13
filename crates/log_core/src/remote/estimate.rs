//! How big a read will be, before it starts: lines and bytes of each file,
//! and whether the disk has room. Compressed files say their own size in
//! their last or first bytes; where they do not it is a guess, marked as one.

use super::compress::Compression;
use super::full_read::GenerationPlan;
use super::time_seek::{PROBE_BLOCK, SftpReadAt, find_end_offset, find_start_offset};
use crate::live::backward::ReadAt;
use std::io;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

/// An unpacked size is taken to be at least this many times the packed one
/// when the file does not say, or says less than it weighs packed.
pub const GUESS_RATIO: u64 = 8;
/// Disk space needed beyond the estimate, as a fraction (1.2 times it).
pub const DISK_MARGIN_PERCENT: u64 = 120;

/// What a compressed file says of its unpacked size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unpacked {
    pub bytes: u64,
    /// A guess (the file did not say), not a size read from it.
    pub guessed: bool,
}

/// Size after unpacking by the kind and the pieces of the file that carry it:
/// `head` the first bytes, `tail` the last ones (a few KB).
pub fn unpacked_size(kind: Compression, packed: u64, head: &[u8], tail: &[u8]) -> Unpacked {
    let guess = Unpacked { bytes: packed.saturating_mul(GUESS_RATIO), guessed: true };
    let read = match kind {
        Compression::None => return Unpacked { bytes: packed, guessed: false },
        Compression::Gzip => gzip_isize(tail),
        Compression::Zstd => zstd_content_size(head),
        Compression::Xz => xz_uncompressed_size(tail),
        Compression::Bzip2 | Compression::Unsupported(_) => None,
    };
    match read {
        // A size below the packed one is a wrap of the 4 GB field, or a lie.
        Some(bytes) if bytes >= packed => Unpacked { bytes, guessed: false },
        _ => guess,
    }
}

/// gzip: the last 4 bytes are the size modulo 4 GB.
pub fn gzip_isize(tail: &[u8]) -> Option<u64> {
    let last = tail.len().checked_sub(4).map(|i| &tail[i..])?;
    Some(u64::from(u32::from_le_bytes(last.try_into().ok()?)))
}

/// zstd: the Frame Content Size of the first frame, when it is written.
pub fn zstd_content_size(head: &[u8]) -> Option<u64> {
    if head.len() < 6 || head[..4] != [0x28, 0xb5, 0x2f, 0xfd] {
        return None;
    }
    let descriptor = head[4];
    let size_flag = descriptor >> 6;
    let single_segment = descriptor & 0x20 != 0;
    let dictionary = match descriptor & 0b11 {
        0 => 0,
        1 => 1,
        2 => 2,
        _ => 4,
    };
    let mut at = 5 + usize::from(!single_segment) + dictionary;
    let width = match size_flag {
        0 if single_segment => 1,
        0 => return None,
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let field = head.get(at..at + width)?;
    at += width;
    let _ = at;
    let mut value = 0u64;
    for (i, b) in field.iter().enumerate() {
        value |= u64::from(*b) << (8 * i);
    }
    if size_flag == 1 {
        value += 256;
    }
    Some(value)
}

/// xz: the Stream Footer and the Index before it, which list the unpacked
/// size of every block. `tail` has to hold them (a few KB is plenty).
pub fn xz_uncompressed_size(tail: &[u8]) -> Option<u64> {
    let footer = tail.len().checked_sub(12).map(|i| &tail[i..])?;
    if &footer[10..12] != b"YZ" {
        return None;
    }
    let backward = (u64::from(u32::from_le_bytes(footer[4..8].try_into().ok()?)) + 1) * 4;
    let index_end = tail.len() - 12;
    let index_start = index_end.checked_sub(usize::try_from(backward).ok()?)?;
    let index = &tail[index_start..index_end];
    if index.first() != Some(&0) {
        return None;
    }
    let mut pos = 1;
    let records = varint(index, &mut pos)?;
    let mut total = 0u64;
    for _ in 0..records {
        let _unpadded = varint(index, &mut pos)?;
        total = total.checked_add(varint(index, &mut pos)?)?;
    }
    Some(total)
}

fn varint(bytes: &[u8], pos: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in 0..9 {
        let b = *bytes.get(*pos)?;
        *pos += 1;
        value |= u64::from(b & 0x7f) << (7 * shift);
        if b & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// Lines in `bytes` bytes of text, by the length of the lines of a sample
/// (`sample` is text from the end of the file). A sample with no complete
/// line counts as a line of 100 bytes.
pub fn estimate_lines(bytes: u64, sample: &[u8]) -> u64 {
    let newlines = memchr::memchr_iter(b'\n', sample).count() as u64;
    let average = (sample.len() as u64).checked_div(newlines).map_or(100, |a| a.max(1));
    bytes / average
}

/// What a whole read comes to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Estimate {
    pub lines: u64,
    pub bytes: u64,
    /// Some part is a guess.
    pub approximate: bool,
}

impl Estimate {
    pub fn add(&mut self, other: Estimate) {
        self.lines += other.lines;
        self.bytes += other.bytes;
        self.approximate |= other.approximate;
    }

    /// `≈ 3.4M lines (290 MB)`; the sign is dropped for an exact count.
    pub fn text(&self) -> String {
        let sign = if self.approximate { "≈ " } else { "" };
        format!("{sign}{} lines ({})", short_count(self.lines), crate::units::format_bytes(self.bytes))
    }

    pub fn over(&self, limit: usize) -> bool {
        self.lines > limit as u64
    }
}

/// `812`, `12.4K`, `3.4M`.
pub fn short_count(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{:.1}K", n as f64 / 1_000.0),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0),
    }
}

/// Whether `free` bytes are enough for `needed` plus the margin.
pub fn disk_has_room(needed: u64, free: u64) -> bool {
    needed.saturating_mul(DISK_MARGIN_PERCENT) / 100 <= free
}

/// Free bytes on the disk that holds `dir`, when the system can tell: the
/// bytes available to this user. `None` when the call fails, so the caller
/// never refuses on a guess.
pub fn free_bytes(dir: &std::path::Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
        // SAFETY: an all-zero `statvfs` is a valid value of the plain C struct.
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: `c` is NUL-terminated and `st` is valid for writes; both
        // outlive the call.
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)] // the field widths differ by platform
        Some((st.f_bavail as u64).saturating_mul(st.f_frsize as u64))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut free_to_caller = 0u64;
        // SAFETY: `wide` is NUL-terminated and outlives the call; the
        // out-pointers are valid (or null, which the API allows) for its duration.
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut free_to_caller, std::ptr::null_mut(), std::ptr::null_mut())
        };
        (ok != 0).then_some(free_to_caller)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = dir;
        None
    }
}

// ── Estimating and fitting Generations ───────────────────────────────────────

/// What reading one Generation would take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationEstimate {
    pub distance: u32,
    pub lines: u64,
    pub bytes: u64,
    pub approximate: bool,
    /// Average bytes of a line, for fitting.
    pub average_line: u64,
}

/// Estimate each Generation of `generations` for the time range, reading a
/// few blocks of each file (no more than the search and the sizes need).
pub async fn estimate_generations(
    sftp: &russh_sftp::client::SftpSession,
    generations: &[GenerationPlan],
    start: Option<f64>,
    to: Option<f64>,
) -> Result<Vec<GenerationEstimate>, String> {
    let mut out = Vec::new();
    for gp in generations {
        let mut file = sftp.open(gp.path.clone()).await.map_err(|e| format!("{}: {e}", gp.name))?;
        let size = gp.size;
        if gp.compression.is_compressed() {
            let tail_len = size.min(8 * 1024) as usize;
            let mut head = vec![0u8; size.min(64) as usize];
            let mut tail = vec![0u8; tail_len];
            read_exact_at(&mut file, 0, &mut head).await.map_err(|e| e.to_string())?;
            read_exact_at(&mut file, size - tail_len as u64, &mut tail).await.map_err(|e| e.to_string())?;
            let unpacked = unpacked_size(gp.compression, size, &head, &tail);
            // The line length of compressed text is not known without
            // unpacking: 100 bytes a line is taken.
            let lines = unpacked.bytes / 100;
            out.push(GenerationEstimate {
                distance: gp.distance,
                lines,
                bytes: unpacked.bytes,
                approximate: true,
                average_line: 100,
            });
            continue;
        }
        let handle = tokio::runtime::Handle::current();
        let (s, t) = (start, to);
        let (from, until, sample) = tokio::task::spawn_blocking(move || -> io::Result<(u64, u64, Vec<u8>)> {
            let mut src = SftpReadAt { handle, file };
            let from = match s {
                Some(t) => find_start_offset(&mut src, size, t)?,
                None => 0,
            };
            let until = match t {
                Some(t) => find_end_offset(&mut src, size, t)?.max(from),
                None => size,
            };
            let take = (until - from).min(PROBE_BLOCK as u64) as usize;
            let mut sample = vec![0u8; take];
            let n = src.read_at(until - take as u64, &mut sample)?;
            sample.truncate(n);
            Ok((from, until, sample))
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{}: {e}", gp.name))?;
        let bytes = until - from;
        let lines = estimate_lines(bytes, &sample);
        let average_line = bytes.checked_div(lines).map_or(100, |a| a.max(1));
        out.push(GenerationEstimate { distance: gp.distance, lines, bytes, approximate: true, average_line });
    }
    Ok(out)
}

async fn read_exact_at(file: &mut russh_sftp::client::fs::File, offset: u64, buf: &mut [u8]) -> io::Result<()> {
    file.seek(io::SeekFrom::Start(offset)).await?;
    let mut done = 0;
    while done < buf.len() {
        let n = file.read(&mut buf[done..]).await?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        done += n;
    }
    Ok(())
}

/// The total of the estimates of the Generations.
pub fn total_estimate(estimates: &[GenerationEstimate]) -> Estimate {
    let mut total = Estimate::default();
    for e in estimates {
        total.add(Estimate { lines: e.lines, bytes: e.bytes, approximate: e.approximate });
    }
    total
}

/// "Read newest N lines": keep the newest Generations whole, cut the one the
/// limit falls in from its start, and leave the older ones out. `plan` and
/// `estimates` are oldest first, one for one.
pub fn fit_newest(plan: &mut Vec<GenerationPlan>, estimates: &[GenerationEstimate], limit: usize) {
    let mut room = limit as u64;
    let mut keep_from = plan.len();
    for (i, e) in estimates.iter().enumerate().rev() {
        if room == 0 {
            break;
        }
        keep_from = i;
        if e.lines > room {
            // This one is cut: only its last `room` lines are read.
            let gp = &mut plan[i];
            if gp.compression.is_compressed() {
                gp.skip_lines = (e.lines - room) as usize;
            } else {
                gp.start_byte = Some(gp.size.saturating_sub(room * e.average_line));
            }
            break;
        }
        room -= e.lines;
    }
    let dropped = keep_from > 0;
    plan.drain(..keep_from);
    if dropped {
        if let Some(first) = plan.first_mut() {
            first.older_dropped = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn gzip_says_its_size_in_the_last_four_bytes() {
        let text = "a line of log text\n".repeat(5_000);
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(text.as_bytes()).unwrap();
        let packed = enc.finish().unwrap();
        let got = unpacked_size(Compression::Gzip, packed.len() as u64, &packed[..6], &packed);
        assert_eq!(got, Unpacked { bytes: text.len() as u64, guessed: false });
    }

    #[test]
    fn a_gzip_size_below_the_packed_size_is_a_guess() {
        // 34 bytes of text, 50 packed: the field cannot be the whole story.
        let packed = include_bytes!("testdata/t.gz");
        let got = unpacked_size(Compression::Gzip, packed.len() as u64, &packed[..6], packed);
        assert_eq!(got, Unpacked { bytes: packed.len() as u64 * 8, guessed: true });
    }

    #[test]
    fn zstd_says_its_size_in_the_first_frame() {
        // Written by the zstd tool from a 100 KB file.
        let text = "a line of log text\n".repeat(5_000);
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(text.as_bytes()).unwrap();
        let out = std::process::Command::new("zstd").arg("-q").arg("-c").arg(file.path()).output();
        let Ok(out) = out else { return };
        if !out.status.success() {
            return;
        }
        assert_eq!(zstd_content_size(&out.stdout), Some(text.len() as u64));
        let got = unpacked_size(Compression::Zstd, out.stdout.len() as u64, &out.stdout[..16], &[]);
        assert!(!got.guessed);
    }

    #[test]
    fn zstd_without_a_written_size_is_a_guess() {
        // Magic, descriptor 0 (no size, no single segment), window byte.
        let head = [0x28, 0xb5, 0x2f, 0xfd, 0x00, 0x58, 0x00, 0x00];
        assert_eq!(zstd_content_size(&head), None);
        assert!(unpacked_size(Compression::Zstd, 1000, &head, &[]).guessed);
    }

    #[test]
    fn xz_lists_the_size_of_its_blocks_in_the_index() {
        let packed = include_bytes!("testdata/t.xz");
        assert_eq!(xz_uncompressed_size(packed), Some(34));
        assert_eq!(xz_uncompressed_size(&packed[..20]), None);
    }

    #[test]
    fn bzip2_is_always_a_guess() {
        let got = unpacked_size(Compression::Bzip2, 1000, b"BZh91A", &[]);
        assert_eq!(got, Unpacked { bytes: 8000, guessed: true });
    }

    #[test]
    fn plain_files_are_exact() {
        assert_eq!(unpacked_size(Compression::None, 123, &[], &[]), Unpacked { bytes: 123, guessed: false });
    }

    #[test]
    fn lines_by_the_length_of_the_sample() {
        let sample = b"0123456789\n".repeat(50);
        assert_eq!(estimate_lines(11_000, &sample), 1_000);
        assert_eq!(estimate_lines(10_000, b"no newline here"), 100);
    }

    #[test]
    fn the_text_of_an_estimate() {
        let mut e = Estimate { lines: 3_400_000, bytes: 290 * 1024 * 1024, approximate: true };
        assert_eq!(e.text(), "≈ 3.4M lines (290 MB)");
        e.approximate = false;
        assert_eq!(e.text(), "3.4M lines (290 MB)");
        assert!(e.over(2_000_000) && !e.over(4_000_000));
        let mut sum = Estimate::default();
        sum.add(Estimate { lines: 5, bytes: 50, approximate: false });
        sum.add(e);
        assert_eq!(sum.lines, 3_400_005);
        assert!(!sum.approximate);
    }

    #[test]
    fn disk_room_needs_a_margin() {
        assert!(disk_has_room(1_000, 1_200));
        assert!(!disk_has_room(1_000, 1_100));
        assert!(!disk_has_room(3 << 30, 2 << 30));
    }

    #[test]
    fn the_disk_of_a_folder_has_some_free_space() {
        let dir = tempfile::tempdir().unwrap();
        let free = free_bytes(dir.path());
        if cfg!(any(unix, windows)) {
            assert!(free.expect("free space is readable here") > 0);
        }
    }

    #[test]
    fn a_folder_that_is_not_there_has_no_known_free_space() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(free_bytes(&dir.path().join("missing").join("deeper")), None);
    }

    fn gp(distance: u32, size: u64, compressed: bool) -> GenerationPlan {
        GenerationPlan {
            distance,
            name: format!("f{distance}"),
            path: format!("/f{distance}"),
            size,
            modified: None,
            compression: if compressed { Compression::Gzip } else { Compression::None },
            start_byte: None,
            skip_lines: 0,
            older_dropped: false,
        }
    }

    fn est(distance: u32, lines: u64, average_line: u64) -> GenerationEstimate {
        GenerationEstimate { distance, lines, bytes: lines * average_line, approximate: true, average_line }
    }

    #[test]
    fn newest_fits_whole_files_then_cuts_the_one_the_limit_falls_in() {
        // Oldest first: 2 (compressed, 1,500 lines), 1 (800), 0 (500).
        let mut plan = vec![gp(2, 3_000, true), gp(1, 80_000, false), gp(0, 50_000, false)];
        let estimates = [est(2, 1_500, 100), est(1, 800, 100), est(0, 500, 100)];
        fit_newest(&mut plan, &estimates, 1_000);
        // 500 of the file, then the last 500 of `app.log.1`; the oldest is out.
        let names: Vec<_> = plan.iter().map(|p| p.distance).collect();
        assert_eq!(names, [1, 0]);
        assert_eq!(plan[0].start_byte, Some(80_000 - 500 * 100));
        assert!(plan[0].older_dropped);
        assert_eq!(plan[1].start_byte, None);
    }

    #[test]
    fn newest_cuts_a_compressed_file_by_lines_to_skip() {
        let mut plan = vec![gp(1, 3_000, true), gp(0, 50_000, false)];
        fit_newest(&mut plan, &[est(1, 1_500, 100), est(0, 500, 100)], 1_000);
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].skip_lines, 1_000);
        assert!(!plan[0].older_dropped && plan[0].start_byte.is_none());
    }

    #[test]
    fn newest_keeps_everything_that_fits() {
        let mut plan = vec![gp(1, 100, false), gp(0, 100, false)];
        fit_newest(&mut plan, &[est(1, 10, 10), est(0, 10, 10)], 1_000);
        assert_eq!(plan.len(), 2);
        assert!(plan.iter().all(|p| p.start_byte.is_none() && p.skip_lines == 0 && !p.older_dropped));
    }
}
