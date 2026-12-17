//! Where the bytes of a file are read from (decision 2): a file on disk or
//! bytes in memory, behind one `ByteSource`. The Line Index, Scans and the
//! rows drawn on screen only see this trait, so a source that later moves
//! from memory to a cache file on disk only changes its implementation.

use super::handles::{HandleBudget, HandleLease};
use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

/// The bytes of one file, read at any position.
pub trait ByteSource: Send + Sync {
    /// Bytes the source has now; a live source grows.
    fn len(&self) -> io::Result<u64>;

    /// Read into `buf` from `offset`; fewer bytes than `buf` holds only at
    /// the end of the source.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize>;

    /// Done reading for now: a source that does not stay open lets go of
    /// what it holds open. It opens again on the next read.
    fn release(&self) {}

    /// Its file is kept for a Warm Tab: let go of every handle until it is
    /// shown again (`unpark`), opening the file at the path when read.
    /// Whether nothing is held open now; a source whose text is only
    /// readable through a handle it holds (an older Generation) says no.
    fn park(&self) -> bool {
        false
    }

    /// Shown again after `park`: it stays open again from its next read.
    fn unpark(&self) {}

    /// The identity of the file read (its inode on Unix), when the source
    /// is a file and it can be told.
    fn identity(&self) -> Option<crate::live::local::FileId> {
        None
    }

    fn is_empty(&self) -> io::Result<bool> {
        Ok(self.len()? == 0)
    }

    /// The `len` bytes at `offset`, fewer at the end of the source.
    fn read_range(&self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        let mut buf = vec![0; len];
        let n = self.read_at(offset, &mut buf)?;
        buf.truncate(n);
        Ok(buf)
    }
}

/// Read until `buf` is full or the file ends.
fn read_full_at(file: &File, mut offset: u64, buf: &mut [u8]) -> io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(file, &mut buf[got..], offset);
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_read(file, &mut buf[got..], offset);
        match n {
            Ok(0) => break,
            Ok(n) => {
                got += n;
                offset += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(got)
}

/// A file on disk, read with `read_at` (`seek_read` on Windows). std opens
/// files sharing read, write and delete on Windows, so a writer can keep
/// appending and a rotation can rename or delete the file while it is open.
///
/// A file that does not stay open (one that is not live) opens on the first
/// read and closes on `release`, after a pass over it. Every open handle
/// holds a lease of the `HandleBudget` its source was given.
///
/// Reads through the open handle share a read lock, so the workers of a
/// Scan and the rows read for the screen read the file at once (positioned
/// reads need no exclusive handle); only opening, releasing and parking the
/// handle lock it to write.
pub struct DiskSource {
    path: PathBuf,
    budget: Arc<HandleBudget>,
    stay_open: AtomicBool,
    /// Parked (`park`) while it stayed open: it stays open again once
    /// shown again.
    parked: AtomicBool,
    open: parking_lot::RecursiveRwLock<Option<(File, HandleLease)>>,
}

impl DiskSource {
    /// A file opened when read and closed after each pass.
    pub fn on_demand(path: impl Into<PathBuf>, budget: Arc<HandleBudget>) -> Self {
        Self { path: path.into(), budget, stay_open: false.into(), parked: false.into(), open: Default::default() }
    }

    /// Run `f` on the open file, opening it first when it is closed. The
    /// open handle is shared: `f` runs under a read lock.
    fn with_file<T>(&self, f: impl FnOnce(&File) -> io::Result<T>) -> io::Result<T> {
        {
            let open = self.open.read();
            if let Some((file, _)) = open.as_ref() {
                return f(file);
            }
        }
        let mut open = self.open.write();
        if open.is_none() {
            let lease = self.budget.acquire()?;
            *open = Some((File::open(&self.path)?, lease));
        }
        let open = parking_lot::RecursiveRwLockWriteGuard::downgrade(open);
        f(&open.as_ref().expect("opened above").0)
    }
}

impl ByteSource for DiskSource {
    fn len(&self) -> io::Result<u64> {
        self.with_file(|file| Ok(file.metadata()?.len()))
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        self.with_file(|file| read_full_at(file, offset, buf))
    }

    fn identity(&self) -> Option<crate::live::local::FileId> {
        self.with_file(|file| Ok(crate::live::local::id_of_open(file, &file.metadata()?))).ok().flatten()
    }

    fn release(&self) {
        if !self.stay_open.load(Ordering::Acquire) {
            *self.open.write() = None;
        }
    }

    fn park(&self) -> bool {
        if self.stay_open.swap(false, Ordering::AcqRel) {
            self.parked.store(true, Ordering::Release);
        }
        *self.open.write() = None;
        true
    }

    fn unpark(&self) {
        if self.parked.swap(false, Ordering::AcqRel) {
            self.stay_open.store(true, Ordering::Release);
        }
    }
}

/// A source read from `start` on: the lines of a Remote Cache segment
/// after those that left the Live Window.
pub struct OffsetSource {
    inner: Arc<dyn ByteSource>,
    start: u64,
}

impl OffsetSource {
    pub fn new(inner: Arc<dyn ByteSource>, start: u64) -> Self {
        Self { inner, start }
    }
}

impl ByteSource for OffsetSource {
    fn len(&self) -> io::Result<u64> {
        Ok(self.inner.len()?.saturating_sub(self.start))
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read_at(self.start + offset, buf)
    }

    fn release(&self) {
        self.inner.release();
    }

    fn park(&self) -> bool {
        self.inner.park()
    }

    fn unpark(&self) {
        self.inner.unpark();
    }
}

/// The Generations of a local file read live, end to end: each one read
/// through its own handle, so the lines of a file rotated or replaced away
/// stay readable. An older Generation keeps the length it had when the next
/// one began, with a line break added when its last line had none. Offsets
/// of the lines already indexed never move.
pub struct ChainSource {
    parts: RwLock<Vec<Part>>,
}

struct Part {
    source: Arc<dyn ByteSource>,
    /// Where it starts in the chain.
    base: u64,
    /// An older Generation: the bytes of the source it keeps, and whether a
    /// line break is added after them.
    frozen: Option<(u64, bool)>,
}

impl ChainSource {
    pub fn new(source: Arc<dyn ByteSource>) -> Self {
        Self { parts: RwLock::new(vec![Part { source, base: 0, frozen: None }]) }
    }

    /// The newest Generation stops growing: it keeps the bytes it has now,
    /// ending with a line break.
    pub fn freeze(&self) -> io::Result<()> {
        let mut parts = self.parts.write().unwrap();
        let last = parts.last_mut().expect("a chain has a part");
        if last.frozen.is_some() {
            return Ok(());
        }
        let len = last.source.len()?;
        let ends_in_break = len == 0 || last.source.read_range(len - 1, 1)? == b"\n";
        last.frozen = Some((len, !ends_in_break));
        Ok(())
    }

    /// A new Generation after the frozen ones, read through `source`; where
    /// it starts in the chain.
    pub fn push(&self, source: Arc<dyn ByteSource>) -> io::Result<u64> {
        self.freeze()?;
        let mut parts = self.parts.write().unwrap();
        let last = parts.last().expect("a chain has a part");
        let base = last.base + last.len()?;
        parts.push(Part { source, base, frozen: None });
        Ok(base)
    }

    /// How many Generations it reads.
    pub fn generations(&self) -> usize {
        self.parts.read().unwrap().len()
    }
}

impl Part {
    fn len(&self) -> io::Result<u64> {
        match self.frozen {
            Some((bytes, added)) => Ok(bytes + u64::from(added)),
            None => self.source.len(),
        }
    }

    /// Read from `offset` in this part: a frozen one reads no byte written
    /// to its file since, and its added line break is a `\n` after them.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let Some((bytes, added)) = self.frozen else { return self.source.read_at(offset, buf) };
        if buf.is_empty() || offset >= bytes + u64::from(added) {
            return Ok(0);
        }
        let mut got = 0;
        if offset < bytes {
            let want = buf.len().min((bytes - offset) as usize);
            got = self.source.read_at(offset, &mut buf[..want])?;
            if got < want {
                return Ok(got); // the file was cut since: what is left
            }
        }
        if added && got < buf.len() {
            buf[got] = b'\n';
            got += 1;
        }
        Ok(got)
    }
}

impl ByteSource for ChainSource {
    fn len(&self) -> io::Result<u64> {
        let parts = self.parts.read().unwrap();
        let last = parts.last().expect("a chain has a part");
        Ok(last.base + last.len()?)
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let parts = self.parts.read().unwrap();
        let mut got = 0;
        let mut at = parts.partition_point(|p| p.base <= offset).saturating_sub(1);
        while got < buf.len() && at < parts.len() {
            let part = &parts[at];
            let from = (offset + got as u64).saturating_sub(part.base);
            let n = part.read_at(from, &mut buf[got..])?;
            got += n;
            if from + (n as u64) < part.len()? {
                break; // the end of the newest Generation, as it is now
            }
            at += 1;
        }
        Ok(got)
    }

    fn release(&self) {
        for part in self.parts.read().unwrap().iter() {
            part.source.release();
        }
    }

    /// Only one Generation: an older one is read through the handle it
    /// keeps, the path naming another file now.
    fn park(&self) -> bool {
        let parts = self.parts.read().unwrap();
        parts.len() == 1 && parts[0].source.park()
    }

    fn unpark(&self) {
        for part in self.parts.read().unwrap().iter() {
            part.source.unpark();
        }
    }

    /// The newest Generation's: the file at the path.
    fn identity(&self) -> Option<crate::live::local::FileId> {
        self.parts.read().unwrap().last().and_then(|p| p.source.identity())
    }
}

/// Bytes in memory: text held in memory, or the Live Window of a Remote File
/// until Remote is written to a local cache (a later change).
#[derive(Default)]
pub struct BytesSource {
    bytes: RwLock<Vec<u8>>,
}

impl BytesSource {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes: RwLock::new(bytes) }
    }

    /// Add `more` at the end.
    pub fn append(&self, more: &[u8]) {
        self.bytes.write().unwrap().extend_from_slice(more);
    }
}

impl ByteSource for BytesSource {
    fn len(&self) -> io::Result<u64> {
        Ok(self.bytes.read().unwrap().len() as u64)
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let bytes = self.bytes.read().unwrap();
        let Ok(start) = usize::try_from(offset) else { return Ok(0) };
        let Some(have) = bytes.get(start..) else { return Ok(0) };
        let n = have.len().min(buf.len());
        buf[..n].copy_from_slice(&have[..n]);
        Ok(n)
    }

    fn park(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn temp_file(bytes: &[u8]) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        std::io::Write::write_all(&mut file, bytes).unwrap();
        file
    }

    /// Two reads of one open file run at once: each waits inside its read
    /// for the other to be inside too, which a lock held across reads never
    /// lets happen.
    #[test]
    fn reads_of_an_open_file_do_not_wait_on_each_other() {
        let file = temp_file(b"0123456789\n");
        let source = Arc::new(DiskSource::on_demand(file.path(), HandleBudget::shared()));
        assert_eq!(source.read_range(0, 4).unwrap(), b"0123");
        let (a_in, a_seen) = mpsc::channel();
        let (b_in, b_seen) = mpsc::channel();
        let reader = |source: Arc<DiskSource>, tell: mpsc::Sender<()>, wait: mpsc::Receiver<()>| {
            std::thread::spawn(move || {
                source
                    .with_file(|file| {
                        tell.send(()).unwrap();
                        let both = wait.recv_timeout(Duration::from_secs(5)).is_ok();
                        let mut buf = [0; 4];
                        read_full_at(file, 2, &mut buf)?;
                        assert_eq!(&buf, b"2345");
                        Ok(both)
                    })
                    .unwrap()
            })
        };
        let a = reader(source.clone(), a_in, b_seen);
        let b = reader(source.clone(), b_in, a_seen);
        assert!(a.join().unwrap(), "the first read waited for the second to end");
        assert!(b.join().unwrap(), "the second read waited for the first to end");
    }

    /// Released, parked and opened again, a file reads the same.
    #[test]
    fn a_released_or_parked_file_opens_again_when_read() {
        let file = temp_file(b"abc\ndef\n");
        let budget = HandleBudget::new(4);
        let source = DiskSource::on_demand(file.path(), budget.clone());
        assert_eq!(source.read_range(4, 3).unwrap(), b"def");
        assert_eq!(budget.open(), 1);
        source.release();
        assert_eq!(budget.open(), 0);
        assert_eq!(source.len().unwrap(), 8);
        assert!(source.park());
        assert_eq!(budget.open(), 0);
        assert_eq!(source.read_range(0, 3).unwrap(), b"abc");
        assert_eq!(budget.open(), 1);
    }
}
