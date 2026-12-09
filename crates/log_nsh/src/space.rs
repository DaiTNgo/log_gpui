//! A Static Log Space: files opened together, read as one timeline merged by
//! timestamp (`log_core`'s `build_space_view`). Every file is read through its
//! Line Index, so no row text is kept: the rows on screen are read again. No
//! nsh in here.

use crate::file::{GoTo, ParsedRow, Stats, clock, clock_ms, level_color, level_marker};
use log_core::filter_index::{ViewIndex, ViewIndexRead};
use log_core::space_view::{ParsedFile, build_space_view};
use log_core::view_data::{BoundRows, ViewData};
use log_core::workspace::log_space::{LogSpace, LogSpaceKind};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// One file of a Log Space.
pub struct SpaceFile {
    /// Its name in the sidebar and the SOURCE column.
    pub name: String,
    pub path: PathBuf,
    parsed: ParsedFile,
}

pub struct Space {
    pub name: String,
    pub files: Vec<SpaceFile>,
    /// The merged rows, the files they read (by file id) and their Filter
    /// columns, for Filter and Highlight Rules.
    view: ViewData,
    parsed: HashMap<String, ParsedFile>,
    index: ViewIndex,
    /// Counts for the status bar, the ruler and the Contents dock; times for Go to time.
    pub stats: Stats,
    /// How finely `stats` counts, to count a file shown alone the same way.
    buckets: usize,
    labels: usize,
    /// Each file shown alone (a click on it in the sidebar), made the first
    /// time it is asked for, from the file as already read.
    alone: Vec<OnceLock<Arc<Space>>>,
}

/// What a Log Space of `paths` is called: the file's name for one file, else
/// the folder they share (`payments`), else the first file's stem.
pub fn space_name(paths: &[PathBuf]) -> String {
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let whole = |p: &Path| p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    match paths {
        [] => String::new(),
        [one] => whole(one),
        [first, rest @ ..] => {
            let dir = first.parent();
            if rest.iter().all(|p| p.parent() == dir) {
                if let Some(name) = dir.and_then(|d| d.file_name()) {
                    return name.to_string_lossy().into_owned();
                }
            }
            stem(first)
        }
    }
}

/// `name`, or, when `taken` has it, `name` with the first free number before
/// its extension: `payments` -> `payments 2`, `app.log` -> `app 2.log`.
pub fn numbered(name: &str, taken: &[String]) -> String {
    if !taken.iter().any(|t| t == name) {
        return name.to_string();
    }
    // The extension starts at the first dot that is not the first character (`.env` has none).
    let (base, ext) = match name.char_indices().skip(1).find(|&(_, c)| c == '.') {
        Some((i, _)) => name.split_at(i),
        None => (name, ""),
    };
    (2..).map(|n| format!("{base} {n}{ext}")).find(|n| !taken.iter().any(|t| t == n)).unwrap()
}

/// The names `paths` get in a Log Space whose files are already called
/// `taken`: each file's name, numbered when it is taken (or given to a file
/// before it in `paths`).
pub fn file_names(paths: &[PathBuf], taken: &[String]) -> Vec<String> {
    let mut used = taken.to_vec();
    paths
        .iter()
        .map(|p| {
            let n = numbered(&p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), &used);
            used.push(n.clone());
            n
        })
        .collect()
}

impl Space {
    /// Opens and indexes every file (blocking: run it off the UI thread), merges
    /// them by timestamp and counts what the status bar shows. A file that
    /// cannot be read fails the whole open, naming it.
    pub fn open(name: String, paths: &[PathBuf], buckets: usize, labels: usize) -> io::Result<Self> {
        Self::open_named(name, paths, &[], buckets, labels)
    }

    /// As [`Space::open`], with the files called `names` (in the order of
    /// `paths`); a file without one is called by its file name, numbered.
    pub fn open_named(name: String, paths: &[PathBuf], names: &[String], buckets: usize, labels: usize) -> io::Result<Self> {
        let mut parsed = Vec::new();
        for path in paths {
            let p = crate::formats::parsed(path).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
            parsed.push((path.clone(), p));
        }
        let mut given: Vec<String> = names.iter().take(paths.len()).cloned().collect();
        let rest = file_names(&paths[given.len()..], &given);
        given.extend(rest);
        let files = parsed.into_iter().zip(given).map(|((path, parsed), name)| SpaceFile { name, path, parsed }).collect();
        Ok(Self::of(name, files, buckets, labels))
    }

    /// A Log Space of files already read: merged by timestamp, then counted.
    fn of(name: String, files: Vec<SpaceFile>, buckets: usize, labels: usize) -> Self {
        let mut space = LogSpace::new(name.clone(), name.clone(), LogSpaceKind::Static);
        let as_text: Vec<String> = files.iter().map(|f| f.path.to_string_lossy().into_owned()).collect();
        let _ = space.add_imported_files(&as_text);
        // The space view goes by the order of `ordered_files`: keep `files` in it.
        let mut files: Vec<Option<SpaceFile>> = files.into_iter().map(Some).collect();
        let mut parsed = HashMap::new();
        let mut ordered = Vec::new();
        for f in space.ordered_files() {
            let path = PathBuf::from(f.path.clone().unwrap_or_default());
            if let Some(sf) = files.iter_mut().find(|s| s.as_ref().is_some_and(|s| s.path == path)).and_then(Option::take) {
                parsed.insert(f.file_id.clone(), sf.parsed.clone());
                ordered.push(sf);
            }
        }
        let built = build_space_view(&space, &parsed);
        let alone = ordered.iter().map(|_| OnceLock::new()).collect();
        let mut out = Self { name, files: ordered, view: built.view, parsed, index: built.index, stats: Stats::default(), buckets, labels, alone };
        out.stats = out.count(buckets, labels);
        out
    }

    /// File `i` shown alone: its rows only, counted on their own, read from
    /// the file as it was read for this space (blocking the first time: the
    /// rows are counted). A one-file space is its own view of the file.
    pub fn alone(&self, i: usize) -> Option<Arc<Space>> {
        let f = self.files.get(i)?;
        let cell = self.alone.get(i)?;
        Some(
            cell.get_or_init(|| {
                let one = SpaceFile { name: f.name.clone(), path: f.path.clone(), parsed: f.parsed.clone() };
                Arc::new(Self::of(f.name.clone(), vec![one], self.buckets, self.labels))
            })
            .clone(),
        )
    }

    pub fn len(&self) -> usize {
        self.view.len()
    }

    pub fn is_empty(&self) -> bool {
        self.view.is_empty()
    }

    /// Whether the rows come from more than one file (the SOURCE column shows).
    pub fn is_merged(&self) -> bool {
        self.files.len() > 1
    }

    /// Row `n`'s file (by place) and line in it.
    fn at(&self, n: usize) -> Option<(usize, usize)> {
        self.view.get(n)
    }

    /// Reads the rows and their Filter columns (blocking: the files' locks are
    /// held while `f` runs).
    pub fn with_rows<T>(&self, f: impl FnOnce(&BoundRows<'_>, &ViewIndexRead<'_>) -> T) -> T {
        let rows = self.view.bind(&self.parsed);
        let index = self.index.read(&self.view.rows);
        f(&rows, &index)
    }

    /// Row `n`'s file (its place in `files`) and line in that file (0-based).
    pub fn place(&self, n: usize) -> Option<(usize, usize)> {
        self.at(n)
    }

    /// Rows `from..from + count`, parsed (time, level, tag, message, source).
    pub fn parsed(&self, from: usize, count: usize) -> Vec<ParsedRow> {
        let to = (from + count).min(self.len());
        (from..to)
            .map(|n| {
                let Some((f, line)) = self.at(n) else { return ParsedRow::default() };
                let file = &self.files[f];
                match file.parsed.entry(line) {
                    Some(e) => ParsedRow {
                        time: e.time_str().to_string(),
                        level: e.level_text().to_string(),
                        level_color: level_color(e.level),
                        marker: level_marker(e.level),
                        tag: e.tag().to_string(),
                        message: e.payload().to_string(),
                        source: file.name.clone(),
                    },
                    None => ParsedRow { source: file.name.clone(), ..ParsedRow::default() },
                }
            })
            .collect()
    }

    /// Row `n`'s text as stored, not copied (what Search matches).
    pub fn line_text(&self, n: usize) -> Option<log_core::text::Text> {
        let (f, line) = self.at(n)?;
        self.files[f].parsed.line(line)
    }

    /// Row `n`'s text as stored, and the name of its file.
    pub fn raw(&self, n: usize) -> Option<(String, String)> {
        let (f, line) = self.at(n)?;
        let file = &self.files[f];
        Some((file.parsed.line(line).map(|t| t.to_string()).unwrap_or_default(), file.name.clone()))
    }

    /// The first row whose clock is at or after `target` (ms since midnight),
    /// and its time cell; rows without a time are passed over (blocking).
    pub fn first_at_or_after(&self, target: u64) -> Option<(usize, String)> {
        const CHUNK: usize = 4096;
        let mut from = 0;
        while from < self.len() {
            let rows = self.parsed(from, CHUNK);
            if let Some(i) = rows.iter().position(|r| clock_ms(&r.time).is_some_and(|t| t >= target)) {
                return Some((from + i, rows[i].time.clone()));
            }
            from += rows.len().max(1);
        }
        None
    }

    /// What the Go to time field holds is a time this space has.
    pub fn has_time(&self, g: GoTo) -> Option<u64> {
        match (g, self.stats.first_ms, self.stats.last_ms) {
            (GoTo::At(t), Some(a), Some(b)) if t >= a && t <= b => Some(t),
            _ => None,
        }
    }

    /// Error / Warn counts in `buckets` stretches, `labels` clock labels, the
    /// first and last clock (one pass over every row).
    fn count(&self, buckets: usize, labels: usize) -> Stats {
        const CHUNK: usize = 4096;
        let n = self.len();
        let mut st = Stats { buckets: vec![Default::default(); buckets.max(1)], labels: vec![String::new(); labels], ..Stats::default() };
        let label_at: Vec<usize> = (0..labels).map(|i| if labels > 1 { i * n.saturating_sub(1) / (labels - 1) } else { 0 }).collect();
        let mut from = 0;
        while from < n {
            let rows = self.parsed(from, CHUNK);
            for (i, r) in rows.iter().enumerate() {
                let line = from + i;
                let b = &mut st.buckets[line * buckets.max(1) / n.max(1)];
                match r.marker {
                    Some(crate::file::ERROR_MARK) => {
                        st.errors += 1;
                        b.errors += 1;
                    }
                    Some(_) => {
                        st.warns += 1;
                        b.warns += 1;
                    }
                    None => b.others += 1,
                }
                if let Some(t) = clock_ms(&r.time) {
                    st.first_ms.get_or_insert(t);
                    st.last_ms = Some(t);
                }
                for (k, at) in label_at.iter().enumerate() {
                    if *at == line {
                        st.labels[k] = clock(&r.time);
                    }
                }
            }
            from += rows.len().max(1);
        }
        st
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct Dir(PathBuf);
    impl Dir {
        fn new(tag: &str) -> Self {
            let d = std::env::temp_dir().join(format!("log_nsh_space_{tag}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn file(&self, name: &str, text: &str) -> PathBuf {
            let p = self.0.join(name);
            std::fs::File::create(&p).unwrap().write_all(text.as_bytes()).unwrap();
            p
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn merges_files_by_timestamp() {
        let d = Dir::new("merge");
        let a = d.file("app.log", "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n");
        let b = d.file("gateway.log", "2026-12-08 10:00:03.000 WARN gw two\n2026-12-08 10:00:09.000 INFO gw four\n");
        let s = Space::open(space_name(&[a.clone(), b.clone()]), &[a, b], 4, 2).unwrap();
        assert!(s.name.starts_with("log_nsh_space_merge"), "{}", s.name);
        assert!(s.is_merged());
        let rows = s.parsed(0, 10);
        let msgs: Vec<_> = rows.iter().map(|r| (r.source.as_str(), r.message.as_str())).collect();
        assert_eq!(msgs, vec![("app.log", "api one"), ("gateway.log", "gw two"), ("app.log", "api three"), ("gateway.log", "gw four")]);
        assert_eq!((s.stats.errors, s.stats.warns), (1, 1));
        assert_eq!(s.first_at_or_after(clock_ms("10:00:04").unwrap()).map(|(n, _)| n), Some(2));
        assert_eq!(s.raw(1).map(|(_, f)| f), Some("gateway.log".to_string()));
    }

    #[test]
    fn names_a_space_by_its_files() {
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(space_name(&[p("/x/payments/app.log")]), "app.log");
        assert_eq!(space_name(&[p("/x/payments/app.log"), p("/x/payments/gw.log")]), "payments");
        assert_eq!(space_name(&[p("/x/a/app.log"), p("/x/b/gw.log")]), "app");
    }

    #[test]
    fn numbers_a_name_that_is_taken() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(numbered("payments", &t(&["api"])), "payments");
        assert_eq!(numbered("payments", &t(&["payments"])), "payments 2");
        assert_eq!(numbered("app.log", &t(&["app.log", "app 2.log"])), "app 3.log");
        assert_eq!(numbered("db.log.1.gz", &t(&["db.log.1.gz"])), "db 2.log.1.gz");
        assert_eq!(numbered(".env", &t(&[".env"])), ".env 2");
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(file_names(&[p("/a/app.log"), p("/b/app.log"), p("/b/gw.log")], &t(&["gw.log"])), t(&["app.log", "app 2.log", "gw 2.log"]));
    }

    #[test]
    fn shows_one_file_alone() {
        let d = Dir::new("alone");
        let a = d.file("app.log", "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n");
        let b = d.file("gateway.log", "2026-12-08 10:00:03.000 WARN gw two\n");
        let s = Space::open_named("pay".into(), &[a, b], &["mine.log".into()], 4, 2).unwrap();
        assert_eq!(s.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), vec!["mine.log", "gateway.log"]);
        let gw = s.alone(1).unwrap();
        assert!(!gw.is_merged());
        assert_eq!((gw.len(), gw.name.as_str(), gw.stats.warns, gw.stats.errors), (1, "gateway.log", 1, 0));
        assert!(Arc::ptr_eq(&gw, &s.alone(1).unwrap()), "made once");
        assert_eq!(s.alone(0).unwrap().parsed(0, 5).iter().map(|r| r.message.as_str()).collect::<Vec<_>>(), vec!["api one", "api three"]);
    }
}
