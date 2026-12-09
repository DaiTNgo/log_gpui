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
}

/// What a Log Space of `paths` is called: the file's stem for one file, else
/// the folder they share (`payments`), else the first file's stem.
pub fn space_name(paths: &[PathBuf]) -> String {
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    match paths {
        [] => String::new(),
        [one] => stem(one),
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

impl Space {
    /// Opens and indexes every file (blocking: run it off the UI thread), merges
    /// them by timestamp and counts what the status bar shows. A file that
    /// cannot be read fails the whole open, naming it.
    pub fn open(name: String, paths: &[PathBuf], buckets: usize, labels: usize) -> io::Result<Self> {
        let mut space = LogSpace::new(name.clone(), name.clone(), LogSpaceKind::Static);
        let as_text: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        space.add_imported_files(&as_text).map_err(|_| io::Error::other("not a Static Log Space"))?;
        let mut parsed = HashMap::new();
        let mut files = Vec::new();
        for f in space.ordered_files() {
            let path = PathBuf::from(f.path.clone().unwrap_or_default());
            let p = ParsedFile::from_path(&path).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
            parsed.insert(f.file_id.clone(), p.clone());
            files.push(SpaceFile { name: f.display_name.clone(), path, parsed: p });
        }
        let built = build_space_view(&space, &parsed);
        let mut out = Self { name, files, view: built.view, parsed, index: built.index, stats: Stats::default() };
        out.stats = out.count(buckets, labels);
        Ok(out)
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
        assert_eq!(space_name(&[p("/x/payments/app.log")]), "app");
        assert_eq!(space_name(&[p("/x/payments/app.log"), p("/x/payments/gw.log")]), "payments");
        assert_eq!(space_name(&[p("/x/a/app.log"), p("/x/b/gw.log")]), "app");
    }
}
