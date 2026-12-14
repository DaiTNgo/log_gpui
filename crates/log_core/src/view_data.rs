//! What the open view shows, without a copy of its lines (openspec change
//! `line-offset-index`, task 4.3): each row is a line of one of its files,
//! as (file, position in that file's entries), and the entries stay in the
//! files' cache. What the view adds to a line (its Source File, its
//! Markers) is looked up per row.

use crate::index::view_rows::{ViewRows, unpack};
use crate::marker::TextMarker;
use crate::model::LogEntry;
use crate::rows::{RowRef, Rows};
use crate::index::file::IndexedFile;
use crate::space_view::ParsedFile;
use crate::workspace::log_space::LogFile;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// A file of the view.
#[derive(Debug, Clone, Default)]
pub(crate) struct ViewFile {
    file_id: Arc<str>,
    /// The name the Source Column shows (Log Space rows only).
    pub(crate) source: Option<Arc<str>>,
    /// The stored Markers, sorted by (Generations ago, line) (task 7.3).
    markers: BTreeMap<(u32, usize), Vec<TextMarker>>,
    /// The file's Generation when the Markers were looked up.
    generation: u32,
}

impl ViewFile {
    pub(crate) fn new(file_id: &str, source: Option<&str>) -> Self {
        Self { file_id: Arc::from(file_id), source: source.map(Arc::from), ..Self::default() }
    }

    /// Take the Markers of `file`.
    fn set_markers(&mut self, file: &LogFile) {
        self.generation = file.generation;
        self.markers.clear();
        for m in &file.markers {
            self.markers
                .entry((m.generations_ago, m.line))
                .or_default()
                .push(TextMarker { range: m.range.clone(), color: m.color.clone(), by: None });
        }
    }

    /// The Markers of line `line` of Generation `generation`.
    fn markers_of_line(&self, line: usize, generation: u32) -> &[TextMarker] {
        if self.markers.is_empty() {
            return &[];
        }
        let ago = self.generation.saturating_sub(generation);
        self.markers.get(&(ago, line)).map_or(&[], Vec::as_slice)
    }

    /// Whether the file has Markers.
    fn has_markers(&self) -> bool {
        !self.markers.is_empty()
    }
}

/// The rows of the open view.
#[derive(Debug, Clone, Default)]
pub struct ViewData {
    /// Each row as (file, position in the file's entries): a File View's
    /// are its file's positions, a Log Space's are packed in a list.
    pub rows: ViewRows,
    pub(crate) files: Vec<ViewFile>,
}

impl ViewData {
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The file and position of `row`.
    pub fn get(&self, row: usize) -> Option<(usize, usize)> {
        self.rows.get(row)
    }

    /// The position in `files` of the file `file_id`.
    fn file_index(&self, file_id: &str) -> Option<usize> {
        self.files.iter().position(|f| &*f.file_id == file_id)
    }

    /// Read the Markers of the view's files again from `files`.
    pub(crate) fn set_markers<'a>(&mut self, files: impl IntoIterator<Item = &'a LogFile>) {
        for file in files {
            if let Some(at) = self.file_index(&file.file_id) {
                self.files[at].set_markers(file);
            }
        }
    }

    /// The view with its files' entries, to read its rows.
    pub fn bind<'a>(&'a self, parsed: &'a HashMap<String, ParsedFile>) -> BoundRows<'a> {
        self.bind_files(|id| parsed.get(id).map(ParsedFile::file_entries))
    }

    /// The view with the lines `files` gives for each file id.
    fn bind_files<'a>(&'a self, files: impl Fn(&str) -> Option<FileEntries<'a>>) -> BoundRows<'a> {
        let entries = self.files.iter().map(|f| files(&f.file_id).unwrap_or(FileEntries::Empty)).collect();
        BoundRows { data: self, entries }
    }
}

/// Where a file's entries are: read again from the file through its Line
/// Index, or none (a file not read).
#[derive(Clone, Copy)]
pub enum FileEntries<'a> {
    Empty,
    Indexed(&'a IndexedFile),
}

impl<'a> FileEntries<'a> {
    /// The entry at `pos`.
    fn get(&self, pos: usize) -> Option<RowRef<'a>> {
        match self {
            FileEntries::Empty => None,
            FileEntries::Indexed(file) => file.entry(pos).map(RowRef::Shared),
        }
    }

    /// The entry at `pos` if nothing has to be read for it.
    fn cached(&self, pos: usize) -> Option<RowRef<'a>> {
        match self {
            FileEntries::Empty => None,
            FileEntries::Indexed(file) => file.cached_entry(pos).map(RowRef::Shared),
        }
    }

    // What the view asks of a line without reading it: from its `LineMeta`.

    /// The line's number in its file and its Generation.
    fn line_number(&self, pos: usize) -> Option<(usize, u32)> {
        match self {
            FileEntries::Empty => None,
            FileEntries::Indexed(file) => file.line_number(pos),
        }
    }

    /// Whether the line is a Continuation Line.
    fn continues(&self, pos: usize) -> bool {
        match self {
            FileEntries::Empty => false,
            FileEntries::Indexed(file) => file.meta(pos).is_some_and(|m| m.parent_dist > 0),
        }
    }
}

/// The rows of a view, readable: the view and its files' entries.
pub struct BoundRows<'a> {
    data: &'a ViewData,
    entries: Vec<FileEntries<'a>>,
}

impl<'a> BoundRows<'a> {
    /// The entry of a packed row.
    fn entry_of(&self, packed: u64) -> Option<RowRef<'a>> {
        let (file, pos) = unpack(packed);
        self.entries.get(file)?.get(pos)
    }

    /// The lines of the view's file at `file`.
    fn file(&self, file: usize) -> Option<FileEntries<'a>> {
        self.entries.get(file).copied()
    }

    /// The file of `row` and its position there.
    fn at(&self, row: usize) -> Option<(FileEntries<'a>, usize)> {
        let (file, pos) = self.data.get(row)?;
        Some((self.file(file)?, pos))
    }

    /// The number of `row`'s line in its file, and its Generation.
    fn line_number(&self, row: usize) -> Option<(usize, u32)> {
        self.at(row).and_then(|(f, pos)| f.line_number(pos))
    }

    /// Whether `row` is a Continuation Line.
    fn continues(&self, row: usize) -> bool {
        self.at(row).is_some_and(|(f, pos)| f.continues(pos))
    }

    // The `Rows` methods, for references that outlive this value (it is
    // made for each read).

    fn len(&self) -> usize {
        self.data.rows.len()
    }

    fn get(&self, row: usize) -> Option<RowRef<'a>> {
        self.entry_of(self.data.rows.packed(row)?)
    }

    /// The entry of `row` if nothing has to be read for it.
    fn cached(&self, row: usize) -> Option<RowRef<'a>> {
        let (file, pos) = self.data.get(row)?;
        self.file(file)?.cached(pos)
    }

    fn file_id(&self, row: usize) -> Option<&'a str> {
        let data: &'a ViewData = self.data;
        let (file, _) = data.get(row)?;
        data.files.get(file).map(|f| &*f.file_id)
    }

    pub(crate) fn source(&self, row: usize) -> Option<&'a str> {
        let data: &'a ViewData = self.data;
        let (file, _) = data.get(row)?;
        data.files.get(file)?.source.as_deref()
    }

    fn markers(&self, row: usize) -> &'a [TextMarker] {
        let data: &'a ViewData = self.data;
        let Some((file, _)) = data.get(row) else { return &[] };
        let Some(f) = data.files.get(file) else { return &[] };
        if !f.has_markers() {
            return &[];
        }
        // From the line's number: nothing is read.
        match self.line_number(row) {
            Some((line, generation)) => f.markers_of_line(line, generation),
            None => &[],
        }
    }
}

impl Rows for BoundRows<'_> {
    fn len(&self) -> usize {
        BoundRows::len(self)
    }

    fn get(&self, row: usize) -> Option<RowRef<'_>> {
        BoundRows::get(self, row)
    }

    fn cached(&self, row: usize) -> Option<RowRef<'_>> {
        BoundRows::cached(self, row)
    }

    fn file_id(&self, row: usize) -> Option<&str> {
        BoundRows::file_id(self, row)
    }

    fn source(&self, row: usize) -> Option<&str> {
        BoundRows::source(self, row)
    }

    fn markers(&self, row: usize) -> &[TextMarker] {
        BoundRows::markers(self, row)
    }

    fn continues(&self, row: usize) -> bool {
        BoundRows::continues(self, row)
    }
}

/// Copies of the rows of `rows` with what the view adds to them set on
/// them: the form the view had before it stopped copying its lines (tests
/// compare with it).
pub(crate) fn materialize<R: Rows + ?Sized>(rows: &R) -> Vec<LogEntry> {
    (0..rows.len())
        .filter_map(|r| {
            let mut entry = (*rows.get(r)?).clone();
            entry.file_id = rows.file_id(r).map(Arc::from);
            entry.source = rows.source(r).map(Arc::from);
            entry.markers = rows.markers(r).to_vec();
            Some(entry)
        })
        .collect()
}
