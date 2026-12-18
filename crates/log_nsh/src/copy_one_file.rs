//! Copy as one file (openspec `row-order`, design D8): every line a Live Log
//! Space holds, in the order shown, written to one `.log` file with a
//! companion `.log.sources` that says which Source File each line came from.
//!
//! The `.log` holds the text of the lines as they are, one per line, with
//! nothing added, so any editor reads it and a Log Format still parses it.
//! The companion is small and binary:
//!
//! ```text
//! nsh-sources 1\n
//! <N>\n                  how many Source Files
//! <name 1>\n ... <name N>\n
//! <one little-endian u16 per line: the index of its Source File>
//! ```
//!
//! A static open of a `.log` that has a matching companion (one index for
//! each of its lines) gives every row its Source File and opens in File
//! order ([`load_for`], `Space::open_in_with_progress`, `Ws::put_loaded`).
//! Without a companion, or with one that does not match, the file opens as
//! one plain file.

use crate::cmd_ctx::{Ctx, NO_LOG};
use crate::palette_ui::Command;
use crate::space::Space;
use crate::state::*;
use nsh_core::prelude::*;
use serde_json::Value;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The folder of the app's data folder the copies go in.
pub const COPIES: &str = "copies";

/// What follows a copy's file name to name its companion (`app.log.sources`).
pub const COMPANION_EXT: &str = "sources";

/// The first line of a companion.
const MAGIC: &str = "nsh-sources 1";

/// How often the status bar's progress is updated while a copy is written.
const PROGRESS_TICK: Duration = Duration::from_millis(150);

/// The Source File of each line of a copy: the names listed in its
/// companion, and for each line the index of its name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceMap {
    names: Vec<Arc<str>>,
    rows: Vec<u16>,
}

impl SourceMap {
    /// `rows[i]` is the index in `names` of line `i`'s Source File.
    pub fn new(names: &[String], rows: Vec<u16>) -> Self {
        SourceMap { names: names.iter().map(|n| Arc::from(n.as_str())).collect(), rows }
    }

    /// How many lines it covers.
    pub fn rows(&self) -> usize {
        self.rows.len()
    }

    /// The Source Files' names, in the order of their indexes.
    pub fn names(&self) -> &[Arc<str>] {
        &self.names
    }

    /// The index of line `line`'s Source File.
    pub fn file_of(&self, line: usize) -> Option<usize> {
        self.rows.get(line).map(|&i| i as usize)
    }

    /// The name of line `line`'s Source File.
    pub fn name_of(&self, line: usize) -> Option<&Arc<str>> {
        self.names.get(self.file_of(line)?)
    }
}

/// Writes the companion: the header with `names`, then `rows`.
pub fn write_sources(out: &mut impl Write, names: &[String], rows: &[u16]) -> io::Result<()> {
    writeln!(out, "{MAGIC}")?;
    writeln!(out, "{}", names.len())?;
    for n in names {
        // A name is one line of the header.
        writeln!(out, "{}", n.replace(['\n', '\r'], " "))?;
    }
    let mut buf = Vec::with_capacity(rows.len().min(1 << 16) * 2);
    for chunk in rows.chunks(1 << 16) {
        buf.clear();
        for r in chunk {
            buf.extend_from_slice(&r.to_le_bytes());
        }
        out.write_all(&buf)?;
    }
    Ok(())
}

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

/// Takes the line at the start of `rest`, without its line break.
fn take_line<'a>(rest: &mut &'a [u8]) -> io::Result<&'a str> {
    let cur: &'a [u8] = *rest;
    let end = cur.iter().position(|&b| b == b'\n').ok_or_else(|| bad("the header ends too soon"))?;
    let (line, tail) = cur.split_at(end);
    *rest = &tail[1..];
    std::str::from_utf8(line).map_err(|_| bad("a name is not text"))
}

/// Reads a companion. An error says why it is not one.
pub fn read_sources(input: &mut impl Read) -> io::Result<SourceMap> {
    let mut all = Vec::new();
    input.read_to_end(&mut all)?;
    let mut rest: &[u8] = &all;
    if take_line(&mut rest)? != MAGIC {
        return Err(bad("not a sources file"));
    }
    let count: usize = take_line(&mut rest)?.trim().parse().map_err(|_| bad("the count of files is not a number"))?;
    let mut names = Vec::new();
    for _ in 0..count {
        names.push(take_line(&mut rest)?.to_string());
    }
    if rest.len() % 2 != 0 {
        return Err(bad("the indexes end in the middle of one"));
    }
    let rows: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    if rows.iter().any(|&i| i as usize >= names.len()) {
        return Err(bad("a line names a file that is not listed"));
    }
    Ok(SourceMap::new(&names, rows))
}

/// The companion of the copy `log`: its path with `.sources` after it.
pub fn companion_path(log: &Path) -> PathBuf {
    let mut s = log.as_os_str().to_os_string();
    s.push(".");
    s.push(COMPANION_EXT);
    PathBuf::from(s)
}

/// The companion of `log` as it matches a file of `lines` lines: one index
/// for each. None when `log` is not a `.log`, has no companion, or the
/// companion is not for this file (the user changed the `.log`).
pub fn load_for(log: &Path, lines: usize) -> Option<Arc<SourceMap>> {
    if !log.extension().is_some_and(|e| e.eq_ignore_ascii_case("log")) {
        return None;
    }
    let side = companion_path(log);
    let mut f = match std::fs::File::open(&side) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            log::warn!("read sources failed: {} ({}): {}", log_core::fail::file_name(&side), side.display(), log_core::fail::describe(&e));
            return None;
        }
    };
    match read_sources(&mut io::BufReader::new(&mut f)) {
        Ok(m) if m.rows() == lines => Some(Arc::new(m)),
        Ok(m) => {
            log::warn!("sources ignored: {} has {} lines, {} lists {}", log_core::fail::file_name(log), lines, log_core::fail::file_name(&side), m.rows());
            None
        }
        Err(e) => {
            log::warn!("sources ignored: {} ({}): {}", log_core::fail::file_name(&side), side.display(), log_core::fail::describe(&e));
            None
        }
    }
}

/// `name` as a file name: no character a file system refuses.
fn file_safe(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches('.').trim_end();
    if s.is_empty() { "log".to_string() } else { s.to_string() }
}

/// The name of a copy of the Log Space `space` made at `stamp`
/// (`YYYYMMDD-HHMMSS`), without `.log`.
pub fn copy_stem(space: &str, stamp: &str) -> String {
    format!("{}-{stamp}", file_safe(space))
}

/// The paths a copy called `stem` goes to in `dir`: `<stem>.log`, or
/// `<stem>-2.log` and so on when two copies are made in the same second.
fn free_paths(dir: &Path, stem: &str) -> (PathBuf, PathBuf) {
    let mut n = 1;
    loop {
        let name = if n == 1 { stem.to_string() } else { format!("{stem}-{n}") };
        let log = dir.join(format!("{name}.log"));
        let side = companion_path(&log);
        if !log.exists() && !side.exists() {
            return (log, side);
        }
        n += 1;
    }
}

/// What a copy wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    pub log: PathBuf,
    pub rows: usize,
}

/// Writes every row of `space`, in the order it has, as `<stem>.log` and
/// `<stem>.log.sources` in `dir` (made if it is not there). The Filter and
/// Quick Hide do not count: they are not in `space`'s rows. `done` counts the
/// rows written, for a progress bar. Blocking: run it off the UI thread.
pub fn write_copy(space: &Space, dir: &Path, stem: &str, done: &AtomicU64) -> io::Result<Copied> {
    std::fs::create_dir_all(dir)?;
    let (log, side) = free_paths(dir, stem);
    match write_files(space, &log, &side, done) {
        Ok(rows) => Ok(Copied { log, rows }),
        Err(e) => {
            let _ = std::fs::remove_file(&log);
            let _ = std::fs::remove_file(&side);
            Err(e)
        }
    }
}

fn write_files(space: &Space, log: &Path, side: &Path, done: &AtomicU64) -> io::Result<usize> {
    let n = space.len();
    let names: Vec<String> = space.files.iter().map(|f| f.name.clone()).collect();
    if names.len() > u16::MAX as usize {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "too many files for one copy"));
    }
    let mut text = BufWriter::new(std::fs::File::create(log)?);
    let mut which: Vec<u16> = Vec::with_capacity(n);
    for r in 0..n {
        if let Some(t) = space.line_text(r) {
            text.write_all(t.as_bytes())?;
        }
        text.write_all(b"\n")?;
        which.push(space.at(r).map_or(0, |(f, _)| f as u16));
        if r % 1024 == 0 {
            done.store(r as u64, Ordering::Relaxed);
        }
    }
    text.flush()?;
    let mut sources = BufWriter::new(std::fs::File::create(side)?);
    write_sources(&mut sources, &names, &which)?;
    sources.flush()?;
    done.store(n as u64, Ordering::Relaxed);
    Ok(n)
}

/// Copy as one file on the Live Log Space `id`: its held lines are written
/// off the UI thread, with the progress on the status bar, and the copy
/// opens as a new Static Log Space (in File order, with its Source Column).
pub fn copy_as_one_file(w: Ws, id: u64) {
    let name = w.name_of(id).unwrap_or_default();
    let Some(shared) = w.loaded_space_untracked(id) else {
        w.say(format!("{name} is not read yet: show its tab first"));
        return;
    };
    let space = shared.space;
    let total = space.len();
    if total == 0 {
        w.say(format!("{name} holds no lines to copy"));
        return;
    }
    let dir = crate::picker::cache_dir().join(COPIES);
    let stem = copy_stem(&name, &chrono::Local::now().format("%Y%m%d-%H%M%S").to_string());
    let done = Arc::new(AtomicU64::new(0));
    let counted = done.clone();
    w.status.set(format!("Copying {name} — 0%"));
    w.root.run(|| {
        spawn(async move {
            let mut job = blocking(move || write_copy(&space, &dir, &stem, &counted));
            let res = loop {
                tokio::select! {
                    r = &mut job => break r,
                    _ = timer(PROGRESS_TICK) => {
                        let pct = done.load(Ordering::Relaxed) * 100 / total as u64;
                        w.status.set(format!("Copying {name} — {pct}%"));
                    }
                }
            };
            w.status.set(String::new());
            match res {
                Ok(Ok(copied)) => {
                    w.say(format!("Copied {} lines of {name} to {}", copied.rows, crate::picker::tilde(&copied.log)));
                    w.open_space(vec![copied.log], None);
                }
                Ok(Err(e)) => {
                    log::warn!("copy as one file failed: {name}: {}", log_core::fail::describe(&e));
                    w.say(format!("Could not copy {name}: {e}"));
                }
                Err(e) => {
                    log::warn!("copy as one file failed: the background task ended: {name}: {e}");
                    w.say(format!("Could not copy {name}: {e}"));
                }
            }
        })
    });
}

/// Copy as one file, as a Command (palette, MCP `run_command`): on the Live
/// Log Space of the View.
fn copy_cmd(cx: &Ctx) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let id = v.file.with_untracked(|f| f.as_ref().map(|f| f.id)).ok_or(NO_LOG)?;
    if !crate::live::is_live(cx.w, id) {
        return Err("not a Live Log Space".into());
    }
    copy_as_one_file(cx.w, id);
    Ok(Value::Null)
}

/// Called with the Live commands: puts Copy as one file in the Command Palette.
pub fn install(w: Ws) {
    w.palette.add(Command { log_only: true, ..Command::view("live.copy_as_one_file", "Live", "Copy as one file", copy_cmd) });
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Dir {
        fn new(tag: &str) -> Self {
            let d = std::env::temp_dir().join(format!("log_nsh_copy_one_file_{tag}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn file(&self, name: &str, text: &str) -> PathBuf {
            let p = self.0.join(name);
            std::fs::write(&p, text).unwrap();
            p
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_companion_reads_back_as_written() {
        let n = names(&["prod-1:app.log", "prod-2:worker.log"]);
        let rows = vec![0, 1, 1, 0, 1];
        let mut out = Vec::new();
        write_sources(&mut out, &n, &rows).unwrap();
        let m = read_sources(&mut out.as_slice()).unwrap();
        assert_eq!(m.rows(), 5);
        assert_eq!(m.names().iter().map(|s| s.to_string()).collect::<Vec<_>>(), n);
        assert_eq!((0..5).map(|i| m.file_of(i).unwrap()).collect::<Vec<_>>(), vec![0, 1, 1, 0, 1]);
        assert_eq!(m.name_of(2).map(|s| &**s), Some("prod-2:worker.log"));
        assert_eq!(m.file_of(5), None);
        // Two bytes a line, after the header.
        assert!(out.starts_with(b"nsh-sources 1\n2\nprod-1:app.log\nprod-2:worker.log\n"));
        assert_eq!(out.len(), b"nsh-sources 1\n2\nprod-1:app.log\nprod-2:worker.log\n".len() + 10);
    }

    #[test]
    fn a_companion_of_no_lines_or_many_files_round_trips() {
        let mut out = Vec::new();
        write_sources(&mut out, &names(&["a"]), &[]).unwrap();
        assert_eq!(read_sources(&mut out.as_slice()).unwrap().rows(), 0);
        // An index past the first byte, in little-endian.
        let many: Vec<String> = (0..300).map(|i| format!("f{i}")).collect();
        let mut out = Vec::new();
        write_sources(&mut out, &many, &[299, 0, 256]).unwrap();
        let m = read_sources(&mut out.as_slice()).unwrap();
        assert_eq!((m.file_of(0), m.file_of(1), m.file_of(2)), (Some(299), Some(0), Some(256)));
        assert_eq!(m.name_of(2).map(|s| &**s), Some("f256"));
    }

    #[test]
    fn a_name_with_a_line_break_stays_on_one_line() {
        let mut out = Vec::new();
        write_sources(&mut out, &names(&["a\nb"]), &[0, 0]).unwrap();
        let m = read_sources(&mut out.as_slice()).unwrap();
        assert_eq!(m.name_of(1).map(|s| &**s), Some("a b"));
    }

    #[test]
    fn what_is_not_a_companion_is_refused() {
        let mut ok = Vec::new();
        write_sources(&mut ok, &names(&["a", "b"]), &[0, 1]).unwrap();
        // Not a sources file.
        assert!(read_sources(&mut &b"hello\n1\na\n"[..]).is_err());
        // A header that ends too soon.
        assert!(read_sources(&mut &b"nsh-sources 1\n2\na\n"[..]).is_err());
        // An index cut in the middle.
        assert!(read_sources(&mut &ok[..ok.len() - 1]).is_err());
        // An index past the files listed.
        let mut past = Vec::new();
        write_sources(&mut past, &names(&["a"]), &[0, 3]).unwrap();
        assert!(read_sources(&mut past.as_slice()).is_err());
    }

    #[test]
    fn the_companion_is_named_after_the_copy() {
        assert_eq!(companion_path(Path::new("/x/api-20261218-101500.log")), PathBuf::from("/x/api-20261218-101500.log.sources"));
    }

    #[test]
    fn a_copy_is_named_after_its_space_and_the_time() {
        assert_eq!(copy_stem("api-prod", "20261218-101500"), "api-prod-20261218-101500");
        assert_eq!(copy_stem("a/b: c?", "20261218-101500"), "a_b_ c_-20261218-101500");
        assert_eq!(copy_stem("  ", "20261218-101500"), "log-20261218-101500");
    }

    #[test]
    fn the_companion_is_used_only_when_it_matches_the_file() {
        let d = Dir::new("match");
        let log = d.file("a.log", "one\ntwo\nthree\n");
        assert!(load_for(&log, 3).is_none(), "no companion");
        let mut side = Vec::new();
        write_sources(&mut side, &names(&["x", "y"]), &[0, 1, 0]).unwrap();
        std::fs::write(companion_path(&log), &side).unwrap();
        let m = load_for(&log, 3).expect("it matches");
        assert_eq!(m.name_of(1).map(|s| &**s), Some("y"));
        assert!(load_for(&log, 4).is_none(), "the .log has another line count");
        // Only a `.log` has one.
        let txt = d.file("a.txt", "one\ntwo\nthree\n");
        std::fs::write(companion_path(&txt), &side).unwrap();
        assert!(load_for(&txt, 3).is_none());
        // A damaged companion is ignored, not an error.
        std::fs::write(companion_path(&log), b"damaged").unwrap();
        assert!(load_for(&log, 3).is_none());
    }

    #[test]
    fn a_copy_keeps_the_rows_in_order_and_their_sources() {
        let d = Dir::new("copy");
        let a = d.file("app.log", "2026-12-08 10:00:01.000 INFO api one\n  continuation of one\n2026-12-08 10:00:05.000 ERROR api three\n");
        let b = d.file("worker.log", "2026-12-08 10:00:03.000 WARN worker two\n2026-12-08 10:00:09.000 INFO worker four\n");
        let space = Space::open("api-prod".into(), &[a, b], 4, 2).unwrap();
        let done = AtomicU64::new(0);
        let out = d.0.join("copies");
        let copied = write_copy(&space, &out, "api-prod-20261218-101500", &done).unwrap();
        assert_eq!(copied.rows, space.len());
        assert_eq!(done.load(Ordering::Relaxed), space.len() as u64);
        assert_eq!(copied.log, out.join("api-prod-20261218-101500.log"));
        // The text is the lines as they are, in the order the space shows, with nothing added.
        let want: String = (0..space.len()).map(|r| format!("{}\n", space.line_text(r).unwrap())).collect();
        assert_eq!(std::fs::read_to_string(&copied.log).unwrap(), want);
        assert!(want.contains("  continuation of one\n"), "{want}");
        // Opened alone, the copy has the same rows and the same Source File for each.
        let again = Space::open("copy".into(), std::slice::from_ref(&copied.log), 4, 2).unwrap();
        assert!(again.is_merged(), "the SOURCE column shows");
        let sources = |s: &Space| s.parsed(0, 100).iter().map(|r| (r.source.to_string(), r.raw.to_string())).collect::<Vec<_>>();
        assert_eq!(sources(&again), sources(&space));
        assert_eq!(again.file_name(1), space.file_name(1));
        // A second copy in the same second gets its own name.
        let second = write_copy(&space, &out, "api-prod-20261218-101500", &done).unwrap();
        assert_eq!(second.log, out.join("api-prod-20261218-101500-2.log"));
        // Without the companion it opens as one plain file.
        std::fs::remove_file(companion_path(&copied.log)).unwrap();
        let plain = Space::open("copy".into(), &[copied.log], 4, 2).unwrap();
        assert!(!plain.is_merged());
        assert_eq!(plain.len(), space.len());
    }
}
