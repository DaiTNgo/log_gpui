//! Building a `FilterIndex` from blocks of lines read in parallel (Indexing,
//! decision 7 of `line-offset-index`). A worker reads its block into a
//! `ChunkColumns`: the values of each column as ids of its own, with no
//! `LogEntry` kept. The block is then added in file order with
//! `FilterIndex::append_chunk`, which gives what `append` gives on the
//! entries of those lines.
//!
//! A worker does not know whether the lines at the top of its block that
//! have no time continue a line of an earlier block (Continuation Lines) or
//! start the file (Parent Lines): it reads them both ways, and the block is
//! settled when it is added.

use super::{ColumnIndex, FIXED, FilterIndex, MAX_DISTINCT, MISSING, Source, has_timestamp};
use crate::column_key::ColumnKey;
use crate::column::FieldMaxChars;
use crate::model::{FieldKey, LogEntry, Stream};
use crate::text_metrics::text_cells;
use crate::unicode_text;
use std::collections::{HashMap, HashSet};

/// What indexing needs to know of one line: its time, and the value of
/// every column it has. Borrowed from the line's text or from its entry.
#[derive(Debug, Clone, PartialEq)]
pub struct LineFacts<'a> {
    /// The line has a time of its own (it is not a Continuation Line).
    pub has_time: bool,
    /// That time, when it is a usable timestamp.
    pub timestamp: Option<f64>,
    pub level: crate::model::LogLevel,
    pub time_str: &'a str,
    pub level_text: &'a str,
    pub tag: &'a str,
    pub request_id: &'a str,
    pub trace_id: &'a str,
    pub source: Option<&'a str>,
    pub stream: Option<Stream>,
    /// The fields read with the line (a JSON key, a Log Format's), in order.
    pub fields: Vec<(FieldKey, &'a str)>,
    /// The Detected Fields read from the message, when the line is read as
    /// a Parent Line; a Continuation Line has none.
    pub extra: Vec<(FieldKey, &'a str)>,
    /// The `key=value` keys of the message.
    pub kv_keys: Vec<FieldKey>,
}

impl<'a> LineFacts<'a> {
    /// The facts of a parsed line. Its Detected Fields are those of its
    /// `extra`, read as if it were a Parent Line.
    pub fn of_entry(entry: &'a LogEntry) -> Self {
        let text = |r: std::ops::Range<usize>| entry.raw_line.get(r);
        Self {
            has_time: entry.has_time,
            timestamp: has_timestamp(entry).then_some(entry.timestamp),
            level: entry.level,
            time_str: entry.time_str(),
            level_text: entry.level_text(),
            tag: entry.tag(),
            request_id: entry.request_id.as_deref().unwrap_or(""),
            trace_id: entry.trace_id.as_deref().unwrap_or(""),
            source: entry.source.as_deref(),
            stream: entry.stream,
            fields: entry.spans.fields().filter_map(|(k, r)| Some((k, text(r)?))).collect(),
            extra: entry
                .extra
                .fields()
                .filter(|(k, _)| entry.spans.get(k.as_str()).is_none())
                .filter_map(|(k, r)| Some((k, text(r)?)))
                .collect(),
            kv_keys: crate::extract::kv_keys(entry),
        }
    }

    /// The text of field `key`: the line's own, else a Detected Field.
    fn field(&self, key: FieldKey, as_parent: bool) -> Option<&'a str> {
        let extra = if as_parent { &self.extra[..] } else { &[] };
        self.fields.iter().chain(extra).find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    fn value(&self, source: &Source, as_parent: bool) -> Option<&'a str> {
        let v = match source {
            Source::Key(k) if k.of_file() => return k.file_value(self.source),
            Source::Key(ColumnKey::Stream) => self.stream.map_or("", |s| s.as_str()),
            Source::Key(ColumnKey::Level) => self.level_text,
            Source::Key(ColumnKey::Module) => self.tag,
            Source::Key(ColumnKey::RequestId) => self.request_id,
            Source::Key(ColumnKey::TraceId) => self.trace_id,
            // Not kept by the index.
            Source::Key(_) => "",
            Source::Field(k) => self.field(*k, as_parent).unwrap_or(""),
        };
        if v.is_empty() { None } else { Some(v) }
    }
}

/// Id of a line that has a value in a column whose values are no longer
/// kept (the column overflowed).
const PRESENT: u16 = MISSING - 1;

/// How a worker reads a line of its block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    /// It has a time: a Parent Line.
    Parent,
    /// No time, below a line of the block that has one.
    Continuation,
    /// No time, above every line of the block that has one: settled when
    /// the block is added.
    Unsettled,
}

/// One column's values in a block.
#[derive(Debug)]
struct LocalColumn {
    source: Source,
    /// Where in the block the column first shows, as (line, place among
    /// the line's fields), when that holds however the block is settled.
    first: Option<(usize, usize)>,
    /// The same, when the Unsettled lines turn out to be Parent Lines.
    first_if_parents: Option<(usize, usize)>,
    /// Per line: an id into `spellings`, `MISSING` or `PRESENT`.
    ids: Vec<u16>,
    /// Each spelling met, with its folded form.
    spellings: Vec<(String, String)>,
    lookup: HashMap<String, u16>,
    /// The distinct folded values met in lines whose values the index keeps
    /// however the block is settled: past `MAX_DISTINCT` of them the column
    /// overflows in the index, so the block stops keeping spellings.
    folded: HashSet<String>,
    /// Per spelling: whether its folded value is in `folded`.
    counted: Vec<bool>,
    /// The distinct folded values met in Unsettled lines whose values the
    /// index keeps only when they settle as Parent Lines.
    folded_if_parents: HashSet<String>,
    /// Per spelling: whether its folded value is in `folded_if_parents`.
    counted_if_parents: Vec<bool>,
    /// The Unsettled lines hold more distinct values than the index keeps:
    /// the column overflows if they settle as Parent Lines, and their
    /// values are no longer kept (only whether they have one).
    overflow_if_parents: bool,
    /// The column overflowed already: only whether a line has a value.
    presence_only: bool,
}

impl LocalColumn {
    fn new(source: Source, rows_before: usize, presence_only: bool) -> Self {
        Self {
            source,
            first: None,
            first_if_parents: None,
            ids: vec![MISSING; rows_before],
            spellings: Vec::new(),
            lookup: HashMap::new(),
            folded: HashSet::new(),
            counted: Vec::new(),
            folded_if_parents: HashSet::new(),
            counted_if_parents: Vec::new(),
            overflow_if_parents: false,
            presence_only,
        }
    }

    /// Keep only whether lines have a value from now on.
    fn overflow(&mut self) {
        self.presence_only = true;
        self.spellings = Vec::new();
        self.lookup = HashMap::new();
        self.folded = HashSet::new();
        self.counted = Vec::new();
        self.folded_if_parents = HashSet::new();
        self.counted_if_parents = Vec::new();
    }

    /// The Unsettled lines overflow the column if they settle as Parent
    /// Lines: stop keeping their values.
    fn overflow_if_parents(&mut self) {
        self.overflow_if_parents = true;
        self.folded_if_parents = HashSet::new();
    }

    /// Record the value of the next line. `kept` tells whether the index
    /// keeps it however the block is settled (an Unsettled line's value in a
    /// column a Continuation Line inherits may be dropped).
    fn record(&mut self, value: Option<&str>, kept: bool) {
        let id = match value {
            None => MISSING,
            Some(_) if self.presence_only => PRESENT,
            Some(v) => match self.lookup.get(v) {
                Some(&id) => id,
                // Past the limit on Unsettled lines: no new spelling.
                None if !kept && self.overflow_if_parents => PRESENT,
                None if self.spellings.len() >= usize::from(PRESENT) => {
                    // More spellings than ids: the column overflows anyway,
                    // or would if the Unsettled lines are Parent Lines.
                    if kept {
                        self.overflow();
                    } else {
                        self.overflow_if_parents();
                    }
                    PRESENT
                }
                None => {
                    let id = self.spellings.len() as u16;
                    self.spellings.push((v.to_string(), unicode_text::fold(v)));
                    self.counted.push(false);
                    self.counted_if_parents.push(false);
                    self.lookup.insert(v.to_string(), id);
                    id
                }
            },
        };
        if id < PRESENT {
            let at = usize::from(id);
            let fits = if kept {
                self.counted[at] || self.count(id)
            } else {
                self.counted_if_parents[at] || self.count_if_parents(id)
            };
            if !fits {
                self.ids.push(PRESENT);
                return;
            }
        }
        self.ids.push(id);
    }

    /// Count the folded value of spelling `id` among those of the Unsettled
    /// lines; false when that makes more than `MAX_DISTINCT` (the column
    /// overflows if they settle as Parent Lines).
    fn count_if_parents(&mut self, id: u16) -> bool {
        if self.overflow_if_parents {
            return false;
        }
        self.counted_if_parents[usize::from(id)] = true;
        let folded = &self.spellings[usize::from(id)].1;
        if self.folded_if_parents.contains(folded) {
            return true;
        }
        if self.folded_if_parents.len() >= MAX_DISTINCT {
            self.overflow_if_parents();
            return false;
        }
        self.folded_if_parents.insert(folded.clone());
        true
    }

    /// Count the folded value of spelling `id` among those the index keeps;
    /// false when that makes more than `MAX_DISTINCT` (the column overflows).
    fn count(&mut self, id: u16) -> bool {
        self.counted[usize::from(id)] = true;
        let folded = &self.spellings[usize::from(id)].1;
        if self.folded.contains(folded) {
            return true;
        }
        if self.folded.len() >= MAX_DISTINCT {
            self.overflow();
            return false;
        }
        self.folded.insert(folded.clone());
        true
    }
}

/// The columns of one block of lines, read by a worker.
#[derive(Debug, Default)]
pub struct ChunkColumns {
    rows: usize,
    roles: Vec<Role>,
    seen_parent: bool,
    columns: Vec<LocalColumn>,
    field_at: HashMap<FieldKey, usize>,
    /// Columns that overflowed before the block was read.
    overflowed: Overflowed,
    kv: HashMap<FieldKey, usize>,
    kv_if_parents: HashMap<FieldKey, usize>,
    /// Lengths of every line, and of the fields of its Parent Lines.
    pub max_chars: FieldMaxChars,
    /// Lengths of the fields of the Unsettled lines.
    max_if_parents: FieldMaxChars,
    timestamps: Vec<f64>,
    min_entry: Option<(f64, String)>,
    max_entry: Option<(f64, String)>,
}

fn add_lengths<'a>(max: &mut FieldMaxChars, fields: impl Iterator<Item = &'a (FieldKey, &'a str)>) {
    for (key, text) in fields {
        let n = text_cells(text);
        let m = max.fields.entry(*key).or_default();
        *m = (*m).max(n);
    }
}

impl ChunkColumns {
    /// A block read knowing which columns overflowed already (their values
    /// are not kept).
    pub fn new(overflowed: Overflowed) -> Self {
        let columns = FIXED
            .iter()
            .map(|s| LocalColumn::new(s.clone(), 0, overflowed.0.contains(s)))
            .collect();
        Self { columns, overflowed, ..Self::default() }
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    fn field_column(&mut self, key: FieldKey) -> &mut LocalColumn {
        let at = match self.field_at.get(&key) {
            Some(&at) => at,
            None => {
                let source = Source::Field(key);
                let presence_only = self.overflowed.0.contains(&source);
                self.columns.push(LocalColumn::new(source, self.rows, presence_only));
                self.field_at.insert(key, self.columns.len() - 1);
                self.columns.len() - 1
            }
        };
        &mut self.columns[at]
    }

    /// Add the next line of the block.
    pub fn push(&mut self, facts: &LineFacts) {
        let row = self.rows;
        let role = if facts.has_time {
            Role::Parent
        } else if self.seen_parent {
            Role::Continuation
        } else {
            Role::Unsettled
        };
        self.roles.push(role);
        self.seen_parent |= role == Role::Parent;

        // A Continuation Line is all message: its values are its Parent
        // Line's, only its Stream is its own, and it has no field.
        if role == Role::Continuation {
            for col in &mut self.columns {
                let value = if col.source.inherits() { None } else { facts.value(&col.source, false) };
                col.record(value, true);
            }
            if let Some(stream) = facts.stream {
                self.max_chars.stream = self.max_chars.stream.max(stream.as_str().len());
            }
            self.timestamps.push(f64::NAN);
            self.rows += 1;
            return;
        }
        let settled = role == Role::Parent;

        // The fixed columns.
        for col in &mut self.columns {
            if let Source::Key(_) = col.source {
                let kept = settled || !col.source.inherits();
                col.record(facts.value(&col.source, true), kept);
            }
        }
        // Each field into its column, where it first shows (`entry.fields()`
        // order); the first of a name is its value.
        let places = facts.fields.iter().chain(&facts.extra).enumerate();
        for (place, (key, value)) in places {
            let col = self.field_column(*key);
            let first = if settled { &mut col.first } else { &mut col.first_if_parents };
            first.get_or_insert((row, place));
            if col.ids.len() == row {
                col.record(Some(*value).filter(|v| !v.is_empty()), settled);
            }
        }
        // The field columns this line has no value in.
        for col in &mut self.columns {
            if col.ids.len() == row {
                col.record(None, settled);
            }
        }
        let kv = if settled { &mut self.kv } else { &mut self.kv_if_parents };
        for key in &facts.kv_keys {
            *kv.entry(*key).or_default() += 1;
        }
        let max = if settled { &mut self.max_chars } else { &mut self.max_if_parents };
        max.timestamp = max.timestamp.max(text_cells(facts.time_str));
        max.level = max.level.max(text_cells(facts.level_text));
        max.module = max.module.max(text_cells(facts.tag));
        if let Some(source) = facts.source {
            max.source = max.source.max(text_cells(source));
            max.log_name = max.log_name.max(text_cells(&crate::rotation_name::log_name(source)));
        }
        if let Some(stream) = facts.stream {
            self.max_chars.stream = self.max_chars.stream.max(stream.as_str().len());
        }
        add_lengths(if settled { &mut self.max_chars } else { &mut self.max_if_parents }, facts.fields.iter().chain(&facts.extra));

        match facts.timestamp {
            Some(ts) => {
                self.timestamps.push(ts);
                // Rising times replace the latest on every line: its text is
                // copied into the String it has.
                let keep = |entry: &mut Option<(f64, String)>| {
                    let (t, text) = entry.get_or_insert_with(|| (ts, String::new()));
                    *t = ts;
                    text.clear();
                    text.push_str(facts.time_str);
                };
                if self.min_entry.as_ref().is_none_or(|(t, _)| ts < *t) {
                    keep(&mut self.min_entry);
                }
                if self.max_entry.as_ref().is_none_or(|(t, _)| ts > *t) {
                    keep(&mut self.max_entry);
                }
            }
            None => self.timestamps.push(f64::NAN),
        }
        self.rows += 1;
    }

    /// The Unsettled lines settled: whether they are Parent Lines.
    fn parents_on_top(&self, continues: bool) -> bool {
        !continues && self.roles.contains(&Role::Unsettled)
    }
}

impl ColumnIndex {
    /// Add the lines of a block: `local` its values in this column (`None`
    /// when no line of it has the column), `cont` whether each line is a
    /// Continuation Line, `parent_rows` the row of each line's Parent Line
    /// (its own row for a Parent Line) and `parents_on_top` whether the
    /// Unsettled lines at the block's top settled as Parent Lines.
    fn push_chunk(&mut self, local: Option<&LocalColumn>, cont: &[bool], parent_rows: &[usize], parents_on_top: bool) {
        // The block found more distinct values than the index keeps, in
        // lines the index keeps as settled.
        let overflowed = local.is_some_and(|l| l.presence_only || (parents_on_top && l.overflow_if_parents));
        if overflowed && !self.overflow {
            self.mark_overflow();
        }
        let ids = local.map(|l| &l.ids[..]);
        let mut remap: Vec<Option<u16>> = vec![None; local.map_or(0, |l| l.spellings.len())];
        let mut uses: Vec<usize> = vec![0; remap.len()];
        for (j, &is_cont) in cont.iter().enumerate() {
            let id = ids.map_or(MISSING, |ids| ids[j]);
            self.rows += 1;
            if !is_cont && id != MISSING {
                self.covered += 1;
            }
            if self.overflow {
                continue;
            }
            if is_cont && self.source.inherits() {
                let inherited = self.row_ids.get(parent_rows[j]).unwrap_or(MISSING);
                self.row_ids.push(inherited);
                continue;
            }
            if id == MISSING {
                self.row_ids.push(MISSING);
                continue;
            }
            debug_assert_ne!(id, PRESENT, "a column read for presence only has overflowed");
            let global = match remap[id as usize] {
                Some(global) => global,
                None => {
                    let (raw, folded) = &local.expect("ids come from a local column").spellings[id as usize];
                    let global = match self.spellings.get(raw) {
                        Some(&(global, _)) => global,
                        None => {
                            let global = match self.folded_ids.get(folded) {
                                Some(&global) => global,
                                None => {
                                    if self.values.len() >= super::MAX_DISTINCT {
                                        self.mark_overflow();
                                        continue;
                                    }
                                    let global = self.values.len() as u16;
                                    self.values.push(super::ColumnValue {
                                        display: raw.clone(),
                                        folded: folded.clone(),
                                        count: 0,
                                    });
                                    self.folded_ids.insert(folded.clone(), global);
                                    global
                                }
                            };
                            self.spellings.insert(raw.clone(), (global, 0));
                            global
                        }
                    };
                    remap[id as usize] = Some(global);
                    global
                }
            };
            self.values[global as usize].count += 1;
            uses[id as usize] += 1;
            self.row_ids.push(global);
        }
        if self.overflow {
            return;
        }
        if let Some(local) = local {
            for (id, n) in uses.into_iter().enumerate().filter(|(_, n)| *n > 0) {
                if let Some(entry) = self.spellings.get_mut(&local.spellings[id].0) {
                    entry.1 += n;
                }
            }
        }
    }
}

/// The columns that overflowed: a worker reading the next block keeps only
/// whether its lines have a value in them.
#[derive(Debug, Clone, Default)]
pub struct Overflowed(HashSet<Source>);

impl FilterIndex {
    pub fn overflowed(&self) -> Overflowed {
        Overflowed(self.columns.iter().filter(|c| c.overflow).map(|c| c.source.clone()).collect())
    }

    /// Add a block of lines read into `chunk`, in file order. `continues`
    /// tells whether a line above the block has a time of its own, so the
    /// lines at its top without one are Continuation Lines.
    pub fn append_chunk(&mut self, chunk: ChunkColumns, continues: bool) {
        let n = chunk.rows;
        if n == 0 {
            return;
        }
        if self.columns.is_empty() && self.rows == 0 {
            self.init_fixed_columns();
        }
        let parents_on_top = chunk.parents_on_top(continues);
        let start = self.rows;
        let mut cont = Vec::with_capacity(n);
        let mut parent_rows = Vec::with_capacity(n);
        for (j, role) in chunk.roles.iter().enumerate() {
            let is_cont = match role {
                Role::Parent => false,
                Role::Continuation => true,
                Role::Unsettled => !parents_on_top,
            };
            if !is_cont {
                self.parent_row = start + j;
                self.parent_lines += 1;
            }
            cont.push(is_cont);
            parent_rows.push(self.parent_row);
        }
        let mut add_kv = |kv: HashMap<FieldKey, usize>| {
            for (key, count) in kv {
                *self.kv_counts.entry(key).or_default() += count;
            }
        };
        add_kv(chunk.kv);
        if parents_on_top {
            add_kv(chunk.kv_if_parents);
        }

        // New field columns, in the order their first line shows them.
        let mut fresh: Vec<((usize, usize), usize)> = Vec::new();
        for (at, col) in chunk.columns.iter().enumerate() {
            let Source::Field(key) = col.source else { continue };
            let first = match (col.first, col.first_if_parents.filter(|_| parents_on_top)) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            if let Some(first) = first {
                if !self.field_cols.contains(&key) {
                    fresh.push((first, at));
                }
            }
        }
        fresh.sort();
        for (_, at) in fresh {
            let source = chunk.columns[at].source.clone();
            if let Source::Field(key) = source {
                self.field_cols.insert(key);
            }
            self.columns.push(std::sync::Arc::new(ColumnIndex::new(source, start)));
        }

        let local_of: HashMap<&Source, usize> =
            chunk.columns.iter().enumerate().map(|(at, c)| (&c.source, at)).collect();
        for col in self.columns.iter_mut().map(std::sync::Arc::make_mut) {
            let local = local_of.get(&col.source).map(|&at| &chunk.columns[at]);
            col.push_chunk(local, &cont, &parent_rows, parents_on_top);
        }

        // No time is kept per row: a file's index reads them from its
        // `LineMeta` (lean-view-memory, decision 8).
        for (j, ts) in chunk.timestamps.iter().enumerate() {
            if !ts.is_nan() {
                self.timed_lines += 1;
                if self.first_ts.is_none() {
                    self.first_ts = Some(*ts);
                    self.first_ts_row = Some(start + j);
                }
            }
        }
        if let Some((ts, text)) = chunk.min_entry {
            if self.min_entry.as_ref().is_none_or(|(t, _)| ts < *t) {
                self.min_entry = Some((ts, text));
            }
        }
        if let Some((ts, text)) = chunk.max_entry {
            if self.max_entry.as_ref().is_none_or(|(t, _)| ts > *t) {
                self.max_entry = Some((ts, text));
            }
        }
        self.rows += n;
        for col in self.columns.iter_mut().map(std::sync::Arc::make_mut) {
            col.finalize_display();
        }
    }
}

impl ChunkColumns {
    /// The longest texts of the block, once it is settled.
    pub fn settled_max_chars(&self, continues: bool) -> FieldMaxChars {
        let mut max = self.max_chars.clone();
        if self.parents_on_top(continues) {
            max.merge(&self.max_if_parents);
        }
        max
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LogLevel;

    fn facts<'a>(has_time: bool, fields: Vec<(FieldKey, &'a str)>) -> LineFacts<'a> {
        LineFacts {
            has_time,
            timestamp: has_time.then_some(1e9),
            level: LogLevel::Info,
            time_str: if has_time { "2026-09-05 00:00:00" } else { "" },
            level_text: if has_time { "INFO" } else { "" },
            tag: "",
            request_id: "",
            trace_id: "",
            source: None,
            stream: None,
            fields,
            extra: Vec::new(),
            kv_keys: Vec::new(),
        }
    }

    fn column<'a>(index: &'a FilterIndex, key: FieldKey) -> &'a ColumnIndex {
        index.columns.iter().find(|c| c.field() == Some(key)).expect("a column")
    }

    /// A column turns presence-only in the block as soon as it holds more
    /// distinct values than the index keeps, instead of collecting spellings.
    #[test]
    fn a_column_past_the_distinct_limit_keeps_presence_only_at_once() {
        let user = FieldKey::new("user");
        let names: Vec<String> = (0..MAX_DISTINCT + 500).map(|i| format!("u{i}")).collect();
        let mut chunk = ChunkColumns::new(Overflowed::default());
        for (i, name) in names.iter().enumerate() {
            chunk.push(&facts(true, vec![(user, name)]));
            let col = &chunk.columns[chunk.field_at[&user]];
            assert_eq!(col.presence_only, i >= MAX_DISTINCT, "line {i}");
            assert!(col.spellings.len() <= MAX_DISTINCT, "line {i}");
        }
        chunk.push(&facts(true, Vec::new()));
        let mut index = FilterIndex::default();
        index.append_chunk(chunk, false);
        let col = column(&index, user);
        assert!(col.overflow);
        assert_eq!(col.covered(), names.len(), "every line with a value counts");
        assert!(index.overflowed().0.contains(&Source::Field(user)));
    }

    /// Spellings that fold alike are one value: twice the limit of them in
    /// two letter cases do not overflow.
    #[test]
    fn spellings_that_fold_alike_do_not_overflow() {
        let user = FieldKey::new("user");
        let names: Vec<String> =
            (0..MAX_DISTINCT).flat_map(|i| [format!("u{i}"), format!("U{i}")]).collect();
        let mut chunk = ChunkColumns::new(Overflowed::default());
        for name in &names {
            chunk.push(&facts(true, vec![(user, name)]));
        }
        let mut index = FilterIndex::default();
        index.append_chunk(chunk, false);
        let col = column(&index, user);
        assert!(!col.overflow);
        assert_eq!(col.values.len(), MAX_DISTINCT);
    }

    /// Values of Unsettled lines that may turn out to be Continuation Lines
    /// do not count toward the limit.
    #[test]
    fn unsettled_values_do_not_overflow_a_column() {
        let user = FieldKey::new("user");
        let names: Vec<String> = (0..MAX_DISTINCT + 10).map(|i| format!("u{i}")).collect();
        let mut chunk = ChunkColumns::new(Overflowed::default());
        for name in &names {
            chunk.push(&facts(false, vec![(user, name)]));
        }
        assert!(!chunk.columns[chunk.field_at[&user]].presence_only);
    }

    /// A block whose Unsettled lines at the top hold more distinct values
    /// (and spellings) than the index keeps: the column overflows only if
    /// they settle as Parent Lines, not when they continue the block above.
    #[test]
    fn unsettled_only_overflow_does_not_overflow_when_they_continue() {
        let user = FieldKey::new("user");
        // More than there are spelling ids, so the block cannot keep them all.
        let names: Vec<String> = (0..usize::from(PRESENT) + 10).map(|i| format!("u{i}")).collect();
        let block = || {
            let mut chunk = ChunkColumns::new(Overflowed::default());
            for name in &names {
                chunk.push(&facts(false, vec![(user, name)]));
            }
            chunk.push(&facts(true, vec![(user, "b")]));
            chunk.push(&facts(true, vec![(user, "c")]));
            let col = &chunk.columns[chunk.field_at[&user]];
            assert!(!col.presence_only);
            assert!(col.overflow_if_parents);
            assert!(col.spellings.len() <= MAX_DISTINCT + 3, "spellings stop at the limit");
            chunk
        };

        // Continuation Lines of the block above: their values are dropped.
        let mut index = FilterIndex::default();
        let mut first = ChunkColumns::new(Overflowed::default());
        first.push(&facts(true, vec![(user, "a")]));
        index.append_chunk(first, false);
        index.append_chunk(block(), true);
        let col = column(&index, user);
        assert!(!col.overflow, "only Unsettled lines overflowed");
        let shown: Vec<_> = col.values.iter().map(|v| v.display.as_str()).collect();
        assert_eq!(shown, ["a", "b", "c"]);
        let rows = 1 + names.len() + 2;
        let value_of = |r| col.id_of_row(r).map(|id| col.values[id as usize].display.clone());
        assert_eq!(value_of(1), Some("a".into()), "a Continuation Line inherits");
        assert_eq!(value_of(rows - 1), Some("c".into()));
        assert!(!index.overflowed().0.contains(&Source::Field(user)));

        // Parent Lines starting the file: the column overflows.
        let mut index = FilterIndex::default();
        index.append_chunk(block(), false);
        let col = column(&index, user);
        assert!(col.overflow);
        assert_eq!(col.covered(), names.len() + 2);
    }

    /// A line's fields go to their columns directly: the first of a name is
    /// its value, an empty one is none, and columns it lacks get none.
    #[test]
    fn fields_are_recorded_into_their_columns() {
        let (a, b, c) = (FieldKey::new("fa"), FieldKey::new("fb"), FieldKey::new("fc"));
        let mut chunk = ChunkColumns::new(Overflowed::default());
        chunk.push(&facts(true, vec![(a, "1"), (b, ""), (a, "2")]));
        chunk.push(&facts(true, vec![(c, "3")]));
        chunk.push(&facts(true, vec![(b, "4"), (a, "1")]));
        let mut index = FilterIndex::default();
        index.append_chunk(chunk, false);
        let shown = |key| {
            let col = column(&index, key);
            (0..3).map(|r| col.id_of_row(r).filter(|&id| id != MISSING).map(|id| col.values[id as usize].display.clone())).collect::<Vec<_>>()
        };
        assert_eq!(shown(a), [Some("1".into()), None, Some("1".into())]);
        assert_eq!(shown(b), [None, None, Some("4".into())]);
        assert_eq!(shown(c), [None, Some("3".into()), None]);
    }
}
