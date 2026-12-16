//! Byte order marks of local files (this-computer 3.1-3.3): a file that
//! starts with a UTF-16 byte order mark is not indexed and says it is
//! UTF-16 (opened, written on, and Followed); a UTF-8 byte order mark is not
//! part of the first line, and the first line starts after it.

use log_core::index::encoding::{UTF16_NOTICE, utf16_message};
use log_core::index::file::{Extended, IndexedFile};
use log_core::index::{BytesSource, DiskSource, HandleBudget, read_lines};
use log_core::live::{LineSource, LocalFileSource, SourceCommand, SourceEvent, SourceHandle, SourceStatus};
use std::sync::Arc;
use std::time::{Duration, Instant};

const BOM_UTF8: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// `text` as UTF-16 (little endian) after its byte order mark, as Windows PowerShell 5.1 writes it.
fn utf16_le(text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

fn utf16_be(text: &str) -> Vec<u8> {
    let mut out = vec![0xFE, 0xFF];
    out.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    out
}

const LOG: &str = "2026-12-08 10:00:01.000 INFO start\r\n2026-12-08 10:00:02.000 INFO next\r\n";

fn index(bytes: Vec<u8>) -> IndexedFile {
    IndexedFile::index_now(Arc::new(BytesSource::new(bytes)), Default::default()).unwrap()
}

#[test]
fn a_utf16_file_has_no_lines_and_says_it_is_utf16() {
    for bytes in [utf16_le(LOG), utf16_be(LOG)] {
        let file = index(bytes);
        assert!(file.is_utf16());
        assert_eq!(file.len(), 0);
        assert!(file.entry(0).is_none());
        // Written on: still nothing read.
        assert_eq!(file.extend().unwrap(), Extended::Same);
        assert_eq!(file.len(), 0);
    }
}

#[test]
fn a_utf8_file_is_not_utf16() {
    for text in [LOG.to_string(), String::new(), "\u{FF}\u{FE}".to_string()] {
        let file = index(text.into_bytes());
        assert!(!file.is_utf16());
    }
    assert_eq!(index(LOG.as_bytes().to_vec()).len(), 2);
}

#[test]
fn the_notice_says_how_to_write_the_file_as_utf8() {
    assert_eq!(UTF16_NOTICE, "This file is UTF-16");
    let message = utf16_message();
    assert!(message.starts_with(UTF16_NOTICE));
    assert!(message.contains("UTF-8"));
}

#[test]
fn a_file_that_gets_a_utf16_mark_after_it_was_opened_empty_has_no_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.log");
    std::fs::write(&path, b"").unwrap();
    let source = Arc::new(DiskSource::on_demand(&path, HandleBudget::shared()));
    let file = IndexedFile::index_now(source, Default::default()).unwrap();
    assert!(!file.is_utf16());

    std::fs::write(&path, utf16_le(LOG)).unwrap();
    assert_eq!(file.extend().unwrap(), Extended::Same);
    assert!(file.is_utf16());
    assert_eq!(file.len(), 0);
}

/// The text of every line of `file`, read from its bytes.
fn texts(file: &IndexedFile) -> Vec<String> {
    let data = file.indexed.data.read();
    read_lines(&*file.source, &data.file.lines, 0..data.file.len()).unwrap()
}

#[test]
fn a_utf8_mark_is_not_in_the_first_line_and_the_first_line_starts_after_it() {
    let mut bytes = BOM_UTF8.to_vec();
    bytes.extend_from_slice(b"2026-12-08 10:00:01.000 INFO start\n2026-12-08 10:00:02.000 INFO next\n");
    let total = bytes.len() as u64;
    let file = index(bytes);
    assert!(!file.is_utf16());
    assert_eq!(texts(&file), ["2026-12-08 10:00:01.000 INFO start", "2026-12-08 10:00:02.000 INFO next"]);
    // The lines cover the file after the mark: the first one is 35 bytes (its line break included).
    assert_eq!(file.indexed.data.read().file.lines.end(), total);
    assert_eq!(file.longest_lines_from(0, 2), [(0, 35), (1, 34)]);
    // Parsed: the first line has its time, as the second has.
    let first = file.entry(0).unwrap();
    assert_eq!(first.raw_line.as_str(), "2026-12-08 10:00:01.000 INFO start");
    assert_eq!(first.time_str(), "2026-12-08 10:00:01.000");
}

#[test]
fn a_utf8_mark_on_a_file_written_on_later_is_left_out_too() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.log");
    std::fs::write(&path, b"").unwrap();
    let source = Arc::new(DiskSource::on_demand(&path, HandleBudget::shared()));
    let file = IndexedFile::index_now(source, Default::default()).unwrap();

    // The mark first, then the lines.
    std::fs::write(&path, BOM_UTF8).unwrap();
    assert_eq!(file.extend().unwrap(), Extended::Same);
    let mut bytes = BOM_UTF8.to_vec();
    bytes.extend_from_slice(b"2026-12-08 10:00:01.000 INFO start\n");
    std::fs::write(&path, &bytes).unwrap();
    assert!(matches!(file.extend().unwrap(), Extended::Appended { .. }));
    assert_eq!(texts(&file), ["2026-12-08 10:00:01.000 INFO start"]);

    // And on: no Rewritten, the file only grew.
    bytes.extend_from_slice(b"2026-12-08 10:00:02.000 INFO next\n");
    std::fs::write(&path, &bytes).unwrap();
    assert!(matches!(file.extend().unwrap(), Extended::Appended { .. }));
    assert_eq!(texts(&file), ["2026-12-08 10:00:01.000 INFO start", "2026-12-08 10:00:02.000 INFO next"]);
}

#[test]
fn a_file_of_just_the_utf8_mark_has_no_lines() {
    let file = index(BOM_UTF8.to_vec());
    assert!(!file.is_utf16());
    assert_eq!(file.len(), 0);
}

// ----- Follow ---------------------------------------------------------------------

/// The events the source sends until `done` says so (or `limit` passes).
fn events_within(handle: &SourceHandle, limit: Duration, mut done: impl FnMut(&[SourceEvent]) -> bool) -> Vec<SourceEvent> {
    let started = Instant::now();
    let mut seen = Vec::new();
    while started.elapsed() < limit {
        while let Ok(event) = handle.events.try_recv() {
            seen.push(event);
        }
        if done(&seen) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    seen
}

/// [`events_within`] five seconds.
fn events_until(handle: &SourceHandle, done: impl FnMut(&[SourceEvent]) -> bool) -> Vec<SourceEvent> {
    events_within(handle, Duration::from_secs(5), done)
}

fn appended(events: &[SourceEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            SourceEvent::Append { lines, .. } => Some(lines.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn told_utf16(events: &[SourceEvent]) -> bool {
    events.iter().any(|e| matches!(e, SourceEvent::Status(SourceStatus::Utf16)))
}

#[test]
fn following_a_utf16_file_sends_no_lines_and_says_utf16() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.log");
    std::fs::write(&path, utf16_le(LOG)).unwrap();
    let handle = LocalFileSource::new(&path, 0).spawn();

    let events = events_until(&handle, told_utf16);
    assert!(told_utf16(&events), "{} was never told", UTF16_NOTICE);
    // It grows: still no lines.
    let mut more = utf16_le(LOG);
    more.extend(utf16_le(LOG).into_iter().skip(2));
    std::fs::write(&path, more).unwrap();
    let events = events_within(&handle, Duration::from_secs(1), |_| false);
    assert!(appended(&events).is_empty(), "{:?}", appended(&events));
    handle.send(SourceCommand::Close);
}

#[test]
fn following_a_utf16_file_from_the_middle_says_utf16_too() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.log");
    let bytes = utf16_le(&LOG.repeat(50));
    std::fs::write(&path, &bytes).unwrap();
    // It starts in the middle of the file: the mark at its start is still looked for.
    let handle = LocalFileSource::new(&path, bytes.len() as u64 / 2).spawn();

    let events = events_until(&handle, told_utf16);
    assert!(told_utf16(&events));
    assert!(appended(&events).is_empty());
    handle.send(SourceCommand::Close);
}

#[test]
fn following_a_file_with_a_utf8_mark_sends_the_first_line_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.log");
    let mut bytes = BOM_UTF8.to_vec();
    bytes.extend_from_slice(b"2026-12-08 10:00:01.000 INFO start\n2026-12-08 10:00:02.000 INFO next\n");
    std::fs::write(&path, &bytes).unwrap();
    let handle = LocalFileSource::new(&path, 0).spawn();

    let events = events_until(&handle, |e| appended(e).len() >= 2);
    assert_eq!(appended(&events), ["2026-12-08 10:00:01.000 INFO start", "2026-12-08 10:00:02.000 INFO next"]);
    assert!(!told_utf16(&events));
    handle.send(SourceCommand::Close);
}

#[test]
fn a_file_rotated_from_utf16_to_utf8_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.log");
    std::fs::write(&path, utf16_le(LOG)).unwrap();
    let handle = LocalFileSource::new(&path, 0).spawn();
    assert!(told_utf16(&events_until(&handle, told_utf16)));

    // Written again as UTF-8 (shorter: cut short, a new Generation).
    std::fs::write(&path, "2026-12-08 10:00:03.000 INFO utf8\n").unwrap();
    let events = events_until(&handle, |e| !appended(e).is_empty());
    assert_eq!(appended(&events), ["2026-12-08 10:00:03.000 INFO utf8"]);
    assert!(events.iter().any(|e| matches!(e, SourceEvent::Status(SourceStatus::Live))), "told it is live again");
    handle.send(SourceCommand::Close);
}
