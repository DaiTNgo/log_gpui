use super::source::{
    BreakKind, LineSource, SourceCommand, SourceEvent, SourceHandle, SourceStatus,
    LOCAL_POLL_INTERVAL,
};
use super::splitter::LineSplitter;
use async_channel::{Receiver, Sender};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::Duration;

/// Follows a local file: checks its metadata every 250 ms and reads from the
/// byte where it stopped. Detects rotation (another inode, the old one
/// renamed), replacement (another inode, the old one deleted), truncation (a
/// smaller size) and deletion (the file is gone, then waits for it). A file
/// written over in place is told by its Line Index (`Extended::Rewritten`).
pub struct LocalFileSource {
    path: PathBuf,
    /// Where reading starts: the end of what the app has already loaded.
    start_offset: u64,
    poll: Duration,
}

impl LocalFileSource {
    pub fn new(path: impl Into<PathBuf>, start_offset: u64) -> Self {
        Self { path: path.into(), start_offset, poll: LOCAL_POLL_INTERVAL }
    }
}

impl LineSource for LocalFileSource {
    fn spawn(self) -> SourceHandle {
        let (event_tx, events) = async_channel::unbounded();
        let (commands, command_rx) = async_channel::unbounded();
        std::thread::Builder::new()
            .name("local-file-source".into())
            .spawn(move || self.run(event_tx, command_rx))
            .expect("spawn local file source");
        SourceHandle { events, commands }
    }
}

struct Open {
    file: File,
    /// `None` when the identity could not be read: unknown, never equal to
    /// another identity (even another unknown one).
    ino: Option<FileId>,
    offset: u64,
}

/// Identity of a file: its inode on Unix; on Windows its volume serial number
/// and file index (the creation time is no identity there: a file created
/// within ~15 s of another's rename inherits its creation time).
pub(crate) type FileId = u128;

#[cfg(unix)]
pub(crate) fn id_of_open(_file: &File, meta: &std::fs::Metadata) -> Option<FileId> {
    Some(std::os::unix::fs::MetadataExt::ino(meta) as FileId)
}

/// The identity of whatever `path` names now; `None` when that cannot be told.
#[cfg(unix)]
pub(crate) fn id_of_path(_path: &std::path::Path, meta: &std::fs::Metadata) -> Option<FileId> {
    Some(std::os::unix::fs::MetadataExt::ino(meta) as FileId)
}

#[cfg(windows)]
pub(crate) fn id_of_open(file: &File, _meta: &std::fs::Metadata) -> Option<FileId> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    // SAFETY: the handle is valid for the life of `file`; the struct is plain data.
    unsafe {
        let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) == 0 {
            return None;
        }
        Some(
            (FileId::from(info.dwVolumeSerialNumber) << 64)
                | (FileId::from(info.nFileIndexHigh) << 32)
                | FileId::from(info.nFileIndexLow),
        )
    }
}

/// std opens files with full sharing on Windows, so this does not block a rename.
#[cfg(windows)]
pub(crate) fn id_of_path(path: &std::path::Path, meta: &std::fs::Metadata) -> Option<FileId> {
    let file = File::open(path).ok()?;
    id_of_open(&file, meta)
}

/// Whether the file at the path is another file than the one open. Only two
/// known, different identities say so: an unreadable identity is unknown,
/// and unknown never equals (or differs from) anything, so no false rotation
/// is reported. The size checks still catch a truncation or a swap that
/// shrinks the file.
pub(crate) fn is_rotated(open: Option<FileId>, at_path: Option<FileId>) -> bool {
    matches!((open, at_path), (Some(a), Some(b)) if a != b)
}

/// Whether the open file has no name left on disk (`fstat` says no link):
/// it was deleted or written over by a rename, not renamed itself.
#[cfg(unix)]
pub(crate) fn is_unlinked(file: &File) -> bool {
    file.metadata().is_ok_and(|m| std::os::unix::fs::MetadataExt::nlink(&m) == 0)
}

/// Windows tells no link count through std: the handle's standard info does.
/// A file deleted while open is delete-pending (it keeps its name until the
/// last handle closes) unless POSIX delete semantics removed the name at
/// once (no link left): either way it has no name to come back to.
#[cfg(windows)]
pub(crate) fn is_unlinked(file: &File) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileStandardInfo, GetFileInformationByHandleEx, FILE_STANDARD_INFO,
    };
    // SAFETY: the handle is valid for the life of `file`; the struct is plain
    // data, and the size given is its own.
    unsafe {
        let mut info: FILE_STANDARD_INFO = std::mem::zeroed();
        let ok = GetFileInformationByHandleEx(
            file.as_raw_handle() as _,
            FileStandardInfo,
            (&mut info as *mut FILE_STANDARD_INFO).cast(),
            std::mem::size_of::<FILE_STANDARD_INFO>() as u32,
        );
        ok != 0 && (info.DeletePending != 0 || info.NumberOfLinks == 0)
    }
}

impl LocalFileSource {
    fn run(self, events: Sender<SourceEvent>, commands: Receiver<SourceCommand>) {
        let mut splitter = LineSplitter::new();
        let mut open: Option<Open> = None;
        let mut waiting = false;
        let mut paused = false;

        // The file as the app loaded it.
        match File::open(&self.path).and_then(|f| f.metadata().map(|m| (f, m))) {
            Ok((file, meta)) => {
                let ino = id_of_open(&file, &meta);
                open = Some(Open { file, ino, offset: self.start_offset.min(meta.len()) });
                let _ = events.try_send(SourceEvent::Status(SourceStatus::Live));
            }
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    log::warn!("open live file failed: ({}): {}; waiting for it", self.path.display(), crate::fail::describe(&e));
                }
                waiting = true;
                let _ = events.try_send(SourceEvent::Status(SourceStatus::WaitingForFile));
            }
        }

        // The lines already in the file when it is followed come with the time Follow started
        // (Arrival Time, `index::arrival`); a file that is not there yet has none such.
        let mut first_at = open.is_some().then(crate::index::arrival::local_clock_ms);

        loop {
            loop {
                match commands.try_recv() {
                    Ok(SourceCommand::Close) => return,
                    Ok(SourceCommand::Pause) => paused = true,
                    Ok(SourceCommand::Resume) => paused = false,
                    Ok(SourceCommand::SetWindow(_))
                | Ok(SourceCommand::Reconnect)
                | Ok(SourceCommand::Clear)
                | Ok(SourceCommand::Restart)
                | Ok(SourceCommand::Replace { .. })
                | Ok(SourceCommand::SetRestartOnExit(_)) => {}
                    Err(async_channel::TryRecvError::Empty) => break,
                    Err(async_channel::TryRecvError::Closed) => return,
                }
            }
            if events.is_closed() {
                return;
            }
            if !paused {
                self.poll_once(&events, &mut open, &mut splitter, &mut waiting, &mut first_at);
            }
            std::thread::sleep(self.poll);
        }
    }

    fn poll_once(
        &self,
        events: &Sender<SourceEvent>,
        open: &mut Option<Open>,
        splitter: &mut LineSplitter,
        waiting: &mut bool,
        first_at: &mut Option<i64>,
    ) {
        let send = |event| {
            let _ = events.try_send(event);
        };
        let meta = std::fs::metadata(&self.path).ok();
        // When the lines this poll reads arrived (the file's size is known now): the whole batch
        // has one time, and what was in the file when Follow started has the time Follow started.
        let at = first_at.take().unwrap_or_else(crate::index::arrival::local_clock_ms);
        match (open.as_mut(), meta) {
            (Some(current), None) => {
                // Deleted: take what the open handle still has, then wait.
                drain(current, splitter, events, at);
                splitter.clear();
                *open = None;
                *waiting = true;
                send(SourceEvent::Break { kind: BreakKind::Deleted });
                send(SourceEvent::Status(SourceStatus::WaitingForFile));
            }
            (None, None) => {}
            (None, Some(meta)) => {
                // The file appeared (or came back): a new Generation.
                if let Ok(file) = File::open(&self.path) {
                    *open = Some(Open { ino: id_of_open(&file, &meta), file, offset: 0 });
                    splitter.clear();
                    if !*waiting {
                        send(SourceEvent::Break { kind: BreakKind::Rotated });
                    }
                    *waiting = false;
                    send(SourceEvent::Status(SourceStatus::Live));
                    if let Some(current) = open.as_mut() {
                        drain(current, splitter, events, at);
                    }
                }
            }
            (Some(current), Some(meta)) => {
                if current.ino.is_none() {
                    // Retry: a failed read is not a final answer.
                    current.ino = id_of_open(&current.file, &meta);
                }
                if is_rotated(current.ino, id_of_path(&self.path, &meta)) {
                    // Rotated or replaced: read the rest of the old file first.
                    let kind = if is_unlinked(&current.file) { BreakKind::Replaced } else { BreakKind::Rotated };
                    drain(current, splitter, events, at);
                    splitter.clear();
                    send(SourceEvent::Break { kind });
                    if let Ok(file) = File::open(&self.path) {
                        *open = Some(Open { ino: id_of_open(&file, &meta), file, offset: 0 });
                        if let Some(current) = open.as_mut() {
                            drain(current, splitter, events, at);
                        }
                    } else {
                        *open = None;
                        *waiting = true;
                        send(SourceEvent::Status(SourceStatus::WaitingForFile));
                    }
                } else if meta.len() < current.offset {
                    splitter.clear();
                    current.offset = 0;
                    send(SourceEvent::Break { kind: BreakKind::Truncated });
                    drain(current, splitter, events, at);
                } else if meta.len() > current.offset {
                    drain(current, splitter, events, at);
                }
            }
        }
    }
}

/// Looks at the first bytes of the file once (`index::encoding`), whatever
/// byte it is read from: UTF-16 is told to the app (`SourceStatus::Utf16`)
/// and the file is not read; a UTF-8 byte order mark at the start of a file
/// read from its start is left out of the first line. False while the file
/// has too few bytes to tell: nothing is read yet.
fn head_checked(current: &mut Open, splitter: &mut LineSplitter, events: &Sender<SourceEvent>) -> bool {
    use crate::index::encoding;
    if !splitter.head_seen() {
        let mut head = Vec::with_capacity(3);
        let read = current.file.seek(SeekFrom::Start(0)).and_then(|_| (&mut current.file).take(3).read_to_end(&mut head));
        if read.is_err() || encoding::is_undecided(&head) {
            return false;
        }
        splitter.set_head(encoding::is_utf16(&head), current.offset == 0);
    }
    match splitter.encoding_news() {
        Some(true) => {
            let _ = events.try_send(SourceEvent::Status(SourceStatus::Utf16));
        }
        Some(false) => {
            let _ = events.try_send(SourceEvent::Status(SourceStatus::Live));
        }
        None => {}
    }
    true
}

/// Most bytes one `Append` is read from.
const CHUNK_BYTES: usize = 4 << 20;

/// Read everything after `current.offset`, a chunk at a time, and send the
/// completed lines of each chunk: a burst or a rewritten large file never
/// makes one huge batch. Waits while the app is behind. Each batch says it
/// arrived at `arrival_ms` (`index::arrival::local_clock_ms`).
fn drain(current: &mut Open, splitter: &mut LineSplitter, events: &Sender<SourceEvent>, arrival_ms: i64) {
    if !head_checked(current, splitter, events) {
        return;
    }
    if splitter.utf16() {
        // A UTF-16 file is not read: what it grows by is passed over.
        if let Ok(meta) = current.file.metadata() {
            current.offset = meta.len();
        }
        return;
    }
    if current.file.seek(SeekFrom::Start(current.offset)).is_err() {
        return;
    }
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut current.file).take(CHUNK_BYTES as u64).read_to_end(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        current.offset += buf.len() as u64;
        let lines = splitter.push(&buf);
        if !lines.is_empty() {
            let _ = events.try_send(SourceEvent::Append { lines, bytes: Vec::new(), streams: None, arrival_ms: Some(arrival_ms) });
        }
        while events.len() >= 4 && !events.is_closed() {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[cfg(test)]
mod identity_tests {
    use super::{is_rotated, is_unlinked};
    use std::fs::File;

    #[test]
    fn two_different_known_identities_are_a_rotation() {
        assert!(is_rotated(Some(1), Some(2)));
        assert!(!is_rotated(Some(7), Some(7)));
    }

    #[test]
    fn an_unknown_identity_is_never_a_rotation_nor_equal_to_another_unknown() {
        assert!(!is_rotated(None, None));
        assert!(!is_rotated(None, Some(3)));
        assert!(!is_rotated(Some(3), None));
    }

    /// Renamed away: the open file keeps a name. Deleted: it has none. The
    /// same answer on every platform (Windows: delete-pending or no link).
    #[test]
    fn unlinked_only_when_the_open_file_lost_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
        std::fs::write(&path, "a\n").unwrap();
        let file = File::open(&path).unwrap();
        assert!(!is_unlinked(&file));
        let moved = dir.path().join("app.log.1");
        std::fs::rename(&path, &moved).unwrap();
        assert!(!is_unlinked(&file), "renamed away is not unlinked");
        std::fs::remove_file(&moved).unwrap();
        assert!(is_unlinked(&file), "deleted while open is unlinked");
    }
}
