use crate::column_key::ColumnKey;
use crate::model::{FieldKey, LogEntry};
use crate::density::TextScale;
use crate::text_metrics::text_cells;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

pub const DEFAULT_GUTTER_WIDTH: f32 = 88.0;
pub const DEFAULT_TIMESTAMP_WIDTH: f32 = 120.0;
pub const DEFAULT_LEVEL_WIDTH: f32 = 68.0;
pub const DEFAULT_MODULE_WIDTH: f32 = 100.0;
pub const DEFAULT_SOURCE_WIDTH: f32 = 120.0;
pub const DEFAULT_LOG_NAME_WIDTH: f32 = 120.0;
pub const DEFAULT_STREAM_WIDTH: f32 = 72.0;
pub const DEFAULT_FIELD_WIDTH: f32 = 120.0;

pub const MIN_TIMESTAMP_WIDTH: f32 = 48.0;
pub const MIN_LEVEL_WIDTH: f32 = 36.0;
pub const MIN_MODULE_WIDTH: f32 = 48.0;
pub const MIN_SOURCE_WIDTH: f32 = 48.0;
pub const MIN_LOG_NAME_WIDTH: f32 = 48.0;
pub const MIN_STREAM_WIDTH: f32 = 48.0;
pub const MIN_FIELD_WIDTH: f32 = 48.0;

/// A column of the Parsed View other than the Gutter and MESSAGE. Saved as
/// its name (`Level`, `field:user`) so it can key a map in a session file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PinnableColumn {
    Timestamp,
    Level,
    Module,
    /// The Source Column of a Log Space: the name of each row's Source File.
    /// Shown only when the Log Space turns it on.
    Source,
    /// The Log Name Column of a Log Space: each row's Source File without
    /// its rotation suffix. Hidden unless the Log Space turns it on.
    LogName,
    /// The Stream Column of a Log Space with a Remote Command: `stdout` or
    /// `stderr`. Hidden unless turned on; it is never pinned.
    Stream,
    /// A Field Column: a field read from the line, shown after the fixed
    /// columns in the order of the Columns section.
    Field(FieldKey),
}

impl PinnableColumn {
    /// The column's name in a session file.
    pub fn save_name(self) -> String {
        match self {
            PinnableColumn::Timestamp => "Timestamp".into(),
            PinnableColumn::Level => "Level".into(),
            PinnableColumn::Module => "Module".into(),
            PinnableColumn::Source => "Source".into(),
            PinnableColumn::LogName => "LogName".into(),
            PinnableColumn::Stream => "Stream".into(),
            PinnableColumn::Field(k) => format!("field:{k}"),
        }
    }

    fn from_save_name(name: &str) -> Option<Self> {
        Some(match name {
            "Timestamp" => PinnableColumn::Timestamp,
            "Level" => PinnableColumn::Level,
            "Module" => PinnableColumn::Module,
            "Source" => PinnableColumn::Source,
            "LogName" => PinnableColumn::LogName,
            "Stream" => PinnableColumn::Stream,
            other => PinnableColumn::Field(FieldKey::new(other.strip_prefix("field:")?)),
        })
    }

    /// The built-in column it is, unless it is a Field Column.
    pub fn column_key(self) -> Option<ColumnKey> {
        Some(match self {
            PinnableColumn::Timestamp => ColumnKey::Timestamp,
            PinnableColumn::Level => ColumnKey::Level,
            PinnableColumn::Module => ColumnKey::Module,
            PinnableColumn::Source => ColumnKey::Source,
            PinnableColumn::LogName => ColumnKey::LogName,
            PinnableColumn::Stream => ColumnKey::Stream,
            PinnableColumn::Field(_) => return None,
        })
    }

    /// The column key Filter and Highlight Rules use for this column.
    pub fn key(self) -> &'static str {
        match self {
            PinnableColumn::Field(k) => k.as_str(),
            fixed => fixed.column_key().expect("a fixed column").key(),
        }
    }

    /// The column of a Filter or Highlight Rule column key, when it is one
    /// the Parsed View can show.
    pub fn from_key(key: &str) -> Option<Self> {
        let Some(builtin) = ColumnKey::parse(key) else {
            return Some(PinnableColumn::Field(FieldKey::new(key)));
        };
        Some(match builtin {
            ColumnKey::Timestamp => PinnableColumn::Timestamp,
            ColumnKey::Level => PinnableColumn::Level,
            ColumnKey::Module => PinnableColumn::Module,
            ColumnKey::Source => PinnableColumn::Source,
            ColumnKey::LogName => PinnableColumn::LogName,
            ColumnKey::Stream => PinnableColumn::Stream,
            ColumnKey::Message | ColumnKey::RequestId | ColumnKey::TraceId => return None,
        })
    }

    pub fn is_field(self) -> bool {
        matches!(self, PinnableColumn::Field(_))
    }

    /// A short id to tell the elements of one column from another's.
    pub fn element_name(self, prefix: &str) -> String {
        format!("{prefix}-{}", self.save_name())
    }
}

impl Serialize for PinnableColumn {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.save_name())
    }
}

impl<'de> Deserialize<'de> for PinnableColumn {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        PinnableColumn::from_save_name(&name)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown column {name}")))
    }
}

impl PinnableColumn {
    /// The fixed columns, in their order before the Field Columns.
    pub const ALL: [PinnableColumn; 6] = [
        PinnableColumn::Timestamp,
        PinnableColumn::Level,
        PinnableColumn::Module,
        PinnableColumn::Source,
        PinnableColumn::LogName,
        PinnableColumn::Stream,
    ];

    /// Whether the user can pin the column (the Stream Column cannot).
    #[inline]
    pub fn can_pin(self) -> bool {
        self != PinnableColumn::Stream
    }

    #[inline]
    pub fn is_pinnable(name: &str) -> bool {
        matches!(name.to_ascii_uppercase().as_str(), "TIMESTAMP" | "LEVEL" | "MODULE" | "SOURCE" | "LOG NAME")
    }

    #[inline]
    pub fn label(self) -> &'static str {
        match self {
            PinnableColumn::Field(k) => k.as_str(),
            fixed => fixed.column_key().expect("a fixed column").header(),
        }
    }

    /// Position among `ALL` of a fixed column.
    pub fn fixed_index(self) -> Option<usize> {
        Self::ALL.iter().position(|c| *c == self)
    }

    #[inline]
    pub fn is_compact(self) -> bool {
        matches!(self, PinnableColumn::Level)
    }

    /// Width in cells of the Column Header label, for estimating its width
    /// before the UI font is measured.
    #[inline]
    pub fn title_chars(&self) -> usize {
        match self {
            PinnableColumn::Timestamp => 9, // "TIMESTAMP"
            PinnableColumn::Level => 5,     // "LEVEL"
            PinnableColumn::Module => 6,    // "MODULE"
            PinnableColumn::Source => 6,    // "SOURCE"
            PinnableColumn::LogName => 8,   // "LOG NAME"
            PinnableColumn::Stream => 6,    // "STREAM", and "stdout" / "stderr"
            PinnableColumn::Field(k) => text_cells(k.as_str()),
        }
    }
}

/// The icons the core names; a UI picks the glyph for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Pin,
    PinOff,
}

/// Pin Toggle interaction states defined in CONTEXT.md and Issue 03.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PinToggleState {
    /// Icon hidden to keep the minimalist theme clean.
    UnpinnedIdle,
    /// Revealed with muted emphasis (`text_muted`) on Column Header hover.
    UnpinnedHover,
    /// Persistently visible with accent emphasis (`text_accent`).
    PinnedActive,
    /// Displays an unpin release affordance (`Icon::PinOff`).
    PinnedHover,
}

impl PinToggleState {
    #[inline]
    pub fn icon(self) -> Option<Icon> {
        match self {
            PinToggleState::UnpinnedIdle => None,
            PinToggleState::UnpinnedHover => Some(Icon::Pin),
            PinToggleState::PinnedActive => Some(Icon::Pin),
            PinToggleState::PinnedHover => Some(Icon::PinOff),
        }
    }

    #[inline]
    pub fn is_visible(self) -> bool {
        !matches!(self, PinToggleState::UnpinnedIdle)
    }
}

/// Tracks the widest value per structured field observed across log entries,
/// in monospace cells (`text_metrics::text_cells`). Saved in the Index Cache;
/// a cache written before widths were counted in cells holds character
/// counts, which only differ for wide or combining characters.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FieldMaxChars {
    pub timestamp: usize,
    pub level: usize,
    pub module: usize,
    #[serde(default)]
    pub source: usize,
    #[serde(default)]
    pub log_name: usize,
    #[serde(default)]
    pub stream: usize,
    /// Longest value of each field read from the lines.
    #[serde(default)]
    pub fields: HashMap<FieldKey, usize>,
}

impl FieldMaxChars {
    pub fn new() -> Self {
        Self {
            timestamp: 0,
            level: 0,
            module: 0,
            source: 0,
            log_name: 0,
            stream: 0,
            fields: HashMap::new(),
        }
    }

    /// Longest value seen in `col`.
    pub fn of(&self, col: PinnableColumn) -> usize {
        match col {
            PinnableColumn::Timestamp => self.timestamp,
            PinnableColumn::Level => self.level,
            PinnableColumn::Module => self.module,
            PinnableColumn::Source => self.source,
            PinnableColumn::LogName => self.log_name,
            PinnableColumn::Stream => self.stream,
            PinnableColumn::Field(k) => self.fields.get(&k).copied().unwrap_or(0),
        }
    }

    /// Take the longer of each length in `other`.
    pub fn merge(&mut self, other: &FieldMaxChars) {
        self.timestamp = self.timestamp.max(other.timestamp);
        self.level = self.level.max(other.level);
        self.module = self.module.max(other.module);
        self.source = self.source.max(other.source);
        self.log_name = self.log_name.max(other.log_name);
        self.stream = self.stream.max(other.stream);
        for (k, n) in &other.fields {
            let m = self.fields.entry(*k).or_default();
            *m = (*m).max(*n);
        }
    }

    /// Updates running maximums with a single log entry in O(1).
    #[inline]
    pub fn record_entry(&mut self, entry: &LogEntry) {
        self.record_row(entry, entry.source.as_deref());
    }

    /// `record_entry` for a row whose Source File is named `source`.
    pub fn record_row(&mut self, entry: &LogEntry, source: Option<&str>) {
        self.timestamp = self.timestamp.max(text_cells(entry.time_str()));
        self.level = self.level.max(text_cells(entry.level_text()));
        self.module = self.module.max(text_cells(entry.tag()));
        if let Some(source) = source {
            self.source = self.source.max(text_cells(source));
            self.log_name = self.log_name.max(text_cells(&crate::rotation_name::log_name(source)));
        }
        if let Some(stream) = entry.stream {
            self.stream = self.stream.max(stream.as_str().len());
        }
        if entry.parent.is_none() {
            for (key, text) in entry.fields() {
                let n = text_cells(text);
                match self.fields.get_mut(&key) {
                    Some(m) => *m = (*m).max(n),
                    None => {
                        self.fields.insert(key, n);
                    }
                }
            }
        }
    }

    /// Scans a slice of log entries in a single O(N) pass, O(1) per entry.
    pub fn scan_entries<R: crate::rows::Rows + ?Sized>(rows: &R) -> Self {
        let mut max_chars = Self::new();
        for row in 0..rows.len() {
            if let Some(entry) = rows.get(row) {
                max_chars.record_row(&entry, rows.source(row));
            }
        }
        max_chars
    }
}

/// Computes dynamic column width based on ADR 0003:
/// Width = max(min_width, (max_chars * W_char) + padding, header width)
/// where W_char is the measured advance of the monospace font (0.6 * font_size
/// until measured, see `ui::mono`). The header width is the Column Header
/// label in the UI font plus the header's own padding, so headers never
/// truncate, even over a column with no values.
#[inline]
pub fn compute_column_width(
    col: PinnableColumn,
    max_chars: usize,
    font_size: f32,
    min_width: f32,
) -> f32 {
    let char_width = crate::text_metrics::char_width(font_size);
    let padding = match col {
        PinnableColumn::Timestamp => 16.0,
        PinnableColumn::Level => 24.0,
        PinnableColumn::Module => 16.0,
        PinnableColumn::Source => 16.0,
        PinnableColumn::LogName => 16.0,
        PinnableColumn::Stream => 16.0,
        PinnableColumn::Field(_) => 16.0,
    };
    let content_width = (max_chars as f32) * char_width + padding;
    content_width.max(header_width(col)).max(min_width)
}

/// The narrowest a column shows its whole Column Header label: the label,
/// the header's side padding (`px_1` compact, else `px_2`) and a little room
/// for rounding.
#[inline]
pub fn header_width(col: PinnableColumn) -> f32 {
    let side_padding = if col.is_compact() { 8.0 } else { 16.0 };
    crate::text_metrics::header_label_width(col) + side_padding + 2.0 + coverage_room(col)
}

/// Room a Field Column's header keeps for its Coverage (`99%`) and the Pin
/// Toggle beside it.
fn coverage_room(col: PinnableColumn) -> f32 {
    if col.is_field() { crate::text_metrics::header_text_width("99%") + 22.0 } else { 0.0 }
}

/// Which columns the Focus Pane lays out, apart from the Canvas's.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PaneColumns {
    /// Fixed columns (TIMESTAMP, LEVEL, MODULE) hidden.
    pub hidden: BTreeSet<PinnableColumn>,
    /// The Field Columns shown. Their order is fixed by source (a Log
    /// Format's fields, then Detected Fields), not chosen by the user.
    pub fields: Vec<FieldKey>,
    pub source: bool,
    #[serde(default)]
    pub log_name: bool,
    pub stream: bool,
}

/// The text size the default column widths are chosen for (Compact).
fn default_fitted_font() -> f32 {
    crate::density::Density::Compact.font_size()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnLayoutState {
    pub pinned_columns: BTreeSet<PinnableColumn>,
    pub ordered_pinned: Vec<PinnableColumn>,
    pub widths: HashMap<PinnableColumn, f32>,
    pub min_widths: HashMap<PinnableColumn, f32>,
    pub max_chars: FieldMaxChars,
    /// The text size `widths` were laid out for: a column with nothing
    /// measured yet keeps its width in proportion when the size changes.
    #[serde(default = "default_fitted_font")]
    pub fitted_font: f32,
    pub gutter_width: f32,
    /// Whether the Source Column is shown (a pinned Source Column that is
    /// hidden keeps its pin and is simply not laid out).
    #[serde(default)]
    pub source_visible: bool,
    /// Whether the Log Name Column is shown.
    #[serde(default)]
    pub log_name_visible: bool,
    /// Whether the Stream Column is shown.
    #[serde(default)]
    pub stream_visible: bool,
    /// Fixed columns the user hid (TIMESTAMP, LEVEL, MODULE). Set from the
    /// Project's Columns section.
    #[serde(default)]
    pub hidden: BTreeSet<PinnableColumn>,
    /// The Field Columns laid out, in the order the Columns section gives:
    /// the ones turned on that have a value in the view. Set from the
    /// Project and the view's rows.
    #[serde(default)]
    pub fields: Vec<FieldKey>,
    /// The columns of the Focus Pane, which has its own switches: the
    /// fields above are not read for it.
    #[serde(default)]
    pub pane: PaneColumns,
    pub is_resizing: Option<(PinnableColumn, f32)>,
    pub resize_start_x: Option<f32>,
    pub hovered_header: Option<PinnableColumn>,
    pub hovered_toggle: Option<PinnableColumn>,
}

impl Default for ColumnLayoutState {
    fn default() -> Self {
        Self::new()
    }
}

impl ColumnLayoutState {
    pub fn new() -> Self {
        let mut widths = HashMap::new();
        widths.insert(PinnableColumn::Timestamp, DEFAULT_TIMESTAMP_WIDTH);
        widths.insert(PinnableColumn::Level, DEFAULT_LEVEL_WIDTH);
        widths.insert(PinnableColumn::Module, DEFAULT_MODULE_WIDTH);
        widths.insert(PinnableColumn::Source, DEFAULT_SOURCE_WIDTH);
        widths.insert(PinnableColumn::LogName, DEFAULT_LOG_NAME_WIDTH);
        widths.insert(PinnableColumn::Stream, DEFAULT_STREAM_WIDTH);

        let mut min_widths = HashMap::new();
        min_widths.insert(PinnableColumn::Timestamp, MIN_TIMESTAMP_WIDTH);
        min_widths.insert(PinnableColumn::Level, MIN_LEVEL_WIDTH);
        min_widths.insert(PinnableColumn::Module, MIN_MODULE_WIDTH);
        min_widths.insert(PinnableColumn::Source, MIN_SOURCE_WIDTH);
        min_widths.insert(PinnableColumn::LogName, MIN_LOG_NAME_WIDTH);
        min_widths.insert(PinnableColumn::Stream, MIN_STREAM_WIDTH);

        Self {
            pinned_columns: BTreeSet::new(),
            ordered_pinned: Vec::new(),
            widths,
            min_widths,
            max_chars: FieldMaxChars::new(),
            fitted_font: default_fitted_font(),
            gutter_width: DEFAULT_GUTTER_WIDTH,
            source_visible: false,
            log_name_visible: false,
            stream_visible: false,
            hidden: BTreeSet::new(),
            fields: Vec::new(),
            pane: PaneColumns::default(),
            is_resizing: None,
            resize_start_x: None,
            hovered_header: None,
            hovered_toggle: None,
        }
    }

    /// The Gutter is permanently anchored by domain rule.
    #[inline]
    pub fn is_gutter_anchored(&self) -> bool {
        true
    }

    #[inline]
    pub fn gutter_width(&self) -> f32 {
        self.gutter_width
    }

    #[inline]
    pub fn is_pinned(&self, col: PinnableColumn) -> bool {
        self.pinned_columns.contains(&col)
    }

    pub fn pin(&mut self, col: PinnableColumn) -> bool {
        if !col.can_pin() {
            return false;
        }
        let inserted = self.pinned_columns.insert(col);
        if inserted {
            self.sync_ordered_pinned();
        }
        inserted
    }

    pub fn unpin(&mut self, col: PinnableColumn) -> bool {
        let removed = self.pinned_columns.remove(&col);
        if removed {
            self.sync_ordered_pinned();
        }
        removed
    }

    pub fn toggle_pin(&mut self, col: PinnableColumn) -> bool {
        if !col.can_pin() {
            return false;
        }
        if self.pinned_columns.contains(&col) {
            self.pinned_columns.remove(&col);
            self.sync_ordered_pinned();
            false
        } else {
            self.pinned_columns.insert(col);
            self.sync_ordered_pinned();
            true
        }
    }

    pub fn unpin_all(&mut self) {
        self.pinned_columns.clear();
        self.ordered_pinned.clear();
    }

    /// Pinned columns keep the view's column order, whatever order they
    /// were pinned in.
    fn sync_ordered_pinned(&mut self) {
        self.ordered_pinned = self
            .columns()
            .into_iter()
            .filter(|c| self.pinned_columns.contains(c))
            .collect();
    }

    /// Whether the column takes part in the layout: a fixed column the user
    /// has not hidden, a Source or Stream Column turned on, a Field Column
    /// of the view.
    #[inline]
    pub fn is_laid_out(&self, col: PinnableColumn) -> bool {
        match col {
            PinnableColumn::Source => self.source_visible,
            PinnableColumn::LogName => self.log_name_visible,
            PinnableColumn::Stream => self.stream_visible,
            PinnableColumn::Field(k) => self.fields.contains(&k),
            fixed => !self.hidden.contains(&fixed),
        }
    }

    /// The columns laid out, in the view's order: TIMESTAMP, LEVEL, MODULE,
    /// Source, Log Name, Stream, then the Field Columns.
    pub fn columns(&self) -> Vec<PinnableColumn> {
        PinnableColumn::ALL
            .iter()
            .copied()
            .chain(self.fields.iter().map(|k| PinnableColumn::Field(*k)))
            .filter(|c| self.is_laid_out(*c))
            .collect()
    }

    /// Set the fixed columns the user hid and the Field Columns to lay out,
    /// in order. A new Field Column is fitted to its values.
    pub fn set_view_columns(
        &mut self,
        hidden: BTreeSet<PinnableColumn>,
        fields: Vec<FieldKey>,
        density: impl Into<TextScale>,
    ) {
        let density: TextScale = density.into();
        for key in &fields {
            if !self.widths.contains_key(&PinnableColumn::Field(*key)) {
                self.auto_fit(PinnableColumn::Field(*key), density);
            }
        }
        self.hidden = hidden;
        self.fields = fields;
        self.sync_ordered_pinned();
    }

    /// Set the columns the Focus Pane lays out. A new Field Column is
    /// fitted to its values, Source and Stream to their names.
    pub fn set_pane_columns(&mut self, pane: PaneColumns, density: impl Into<TextScale>) {
        let density: TextScale = density.into();
        for key in &pane.fields {
            if !self.widths.contains_key(&PinnableColumn::Field(*key)) {
                self.auto_fit(PinnableColumn::Field(*key), density);
            }
        }
        if pane.source && !self.pane.source {
            self.auto_fit(PinnableColumn::Source, density);
        }
        if pane.log_name && !self.pane.log_name {
            self.auto_fit(PinnableColumn::LogName, density);
        }
        if pane.stream && !self.pane.stream {
            self.max_chars.stream = self.max_chars.stream.max(6);
            self.auto_fit(PinnableColumn::Stream, density);
        }
        self.pane = pane;
    }

    /// The columns the Focus Pane lays out, in the Canvas's order. None is
    /// pinned: the pane scrolls as one.
    pub fn pane_columns(&self) -> Vec<PinnableColumn> {
        PinnableColumn::ALL
            .iter()
            .copied()
            .chain(self.pane.fields.iter().map(|k| PinnableColumn::Field(*k)))
            .filter(|c| match c {
                PinnableColumn::Source => self.pane.source,
                PinnableColumn::LogName => self.pane.log_name,
                PinnableColumn::Stream => self.pane.stream,
                PinnableColumn::Field(_) => true,
                fixed => !self.pane.hidden.contains(fixed),
            })
            .collect()
    }

    /// This layout as the Focus Pane draws it: its columns, none pinned.
    pub fn as_pane(&self) -> ColumnLayoutState {
        let mut layout = self.clone();
        layout.unpin_all();
        layout.hidden = self.pane.hidden.clone();
        layout.fields = self.pane.fields.clone();
        layout.source_visible = self.pane.source;
        layout.log_name_visible = self.pane.log_name;
        layout.stream_visible = self.pane.stream;
        layout
    }

    /// The text of a column's Column Header: its name.
    pub fn header_text(&self, col: PinnableColumn) -> &str {
        col.label()
    }

    /// Show or hide the Stream Column.
    pub fn set_stream_visible(&mut self, visible: bool) {
        self.stream_visible = visible;
        self.sync_ordered_pinned();
    }

    /// Show or hide the Source Column.
    pub fn set_source_visible(&mut self, visible: bool) {
        self.source_visible = visible;
        self.sync_ordered_pinned();
    }

    /// Show or hide the Log Name Column (a pinned one that is hidden keeps
    /// its pin).
    pub fn set_log_name_visible(&mut self, visible: bool) {
        self.log_name_visible = visible;
        self.sync_ordered_pinned();
    }

    /// Returns pinned columns in natural schema order (`TIMESTAMP` -> `LEVEL` -> `MODULE`).
    #[inline]
    pub fn pinned_columns(&self) -> &[PinnableColumn] {
        &self.ordered_pinned
    }

    /// Read-only access to all column widths keyed by column.
    #[inline]
    pub fn widths(&self) -> &HashMap<PinnableColumn, f32> {
        &self.widths
    }

    /// Reset all column widths back to their defaults, discarding manual
    /// adjustments and dynamic sizing (used when restoring a saved view).
    pub fn reset_widths_to_defaults(&mut self) {
        self.widths.retain(|c, _| c.is_field());
        // The defaults are for the Compact size; scaled to the size in use.
        let ratio = self.fitted_font / default_fitted_font();
        self.widths.insert(PinnableColumn::Timestamp, DEFAULT_TIMESTAMP_WIDTH * ratio);
        self.widths.insert(PinnableColumn::Level, DEFAULT_LEVEL_WIDTH * ratio);
        self.widths.insert(PinnableColumn::Module, DEFAULT_MODULE_WIDTH * ratio);
        self.widths.insert(PinnableColumn::Source, DEFAULT_SOURCE_WIDTH * ratio);
        self.widths.insert(PinnableColumn::LogName, DEFAULT_LOG_NAME_WIDTH * ratio);
        self.widths.insert(PinnableColumn::Stream, DEFAULT_STREAM_WIDTH * ratio);
    }

    /// Returns unpinned columns in natural schema order.
    pub fn unpinned_columns(&self) -> Vec<PinnableColumn> {
        self.columns().into_iter().filter(|col| !self.is_pinned(*col)).collect()
    }

    /// Sum of the widths of all currently pinned columns.
    #[inline]
    pub fn pinned_width(&self) -> f32 {
        self.pinned_columns()
            .iter()
            .map(|col| self.width(*col))
            .sum()
    }

    /// Total width of the anchored section (Gutter + all pinned columns).
    #[inline]
    pub fn sticky_partition_width(&self) -> f32 {
        self.gutter_width + self.pinned_width()
    }
    /// Whether the partition divider's elevation shadow is active (scroll_x > 0).
    #[inline]
    pub fn is_partition_divider_active(scroll_x: f32) -> bool {
        scroll_x > 0.0
    }

    /// Position of the vertical Partition Divider at the right boundary of the sticky partition.
    #[inline]
    pub fn partition_divider_offset(&self) -> f32 {
        self.sticky_partition_width()
    }

    /// Natural schema position of a column at scroll_x = 0.
    #[inline]
    pub fn natural_column_left(&self, col: PinnableColumn) -> f32 {
        let mut left = self.gutter_width;
        for earlier in self.columns() {
            if earlier == col {
                break;
            }
            left += self.width(earlier);
        }
        left
    }

    /// Natural schema position of the MESSAGE column at scroll_x = 0.
    #[inline]
    pub fn natural_message_left(&self) -> f32 {
        self.columns().into_iter().map(|c| self.width(c)).sum::<f32>() + self.gutter_width
    }

    /// Target anchored position of a column when sticky. Returns None if not pinned.
    pub fn sticky_column_left(&self, col: PinnableColumn) -> Option<f32> {
        if !self.is_pinned(col) {
            return None;
        }
        let mut offset = self.gutter_width;
        for pinned in self.pinned_columns() {
            if *pinned == col {
                return Some(offset);
            }
            offset += self.width(*pinned);
        }
        None
    }

    /// Computes the net screen position for a column, implementing true sticky positioning:
    /// (natural_left - scroll_x).max(sticky_target).
    #[inline]
    pub fn column_screen_position(&self, col: PinnableColumn, scroll_x: f32) -> f32 {
        let natural = self.natural_column_left(col);
        if let Some(sticky_target) = self.sticky_column_left(col) {
            (natural - scroll_x).max(sticky_target)
        } else {
            natural - scroll_x
        }
    }

    /// Computes the net screen position for the MESSAGE column given horizontal scroll offset.
    #[inline]
    pub fn message_screen_position(&self, scroll_x: f32) -> f32 {
        self.natural_message_left() - scroll_x
    }

    pub fn set_header_hovered(&mut self, col: PinnableColumn, hovered: bool) {
        if hovered {
            self.hovered_header = Some(col);
        } else if self.hovered_header == Some(col) {
            self.hovered_header = None;
        }
    }

    pub fn set_toggle_hovered(&mut self, col: PinnableColumn, hovered: bool) {
        if hovered {
            self.hovered_toggle = Some(col);
        } else if self.hovered_toggle == Some(col) {
            self.hovered_toggle = None;
        }
    }

    pub fn pin_toggle_state(&self, col: PinnableColumn) -> PinToggleState {
        let is_header_hovered = self.hovered_header == Some(col);
        let is_toggle_hovered = self.hovered_toggle == Some(col);
        self.pin_toggle_state_with(col, is_header_hovered, is_toggle_hovered)
    }

    pub fn pin_toggle_state_with(
        &self,
        col: PinnableColumn,
        header_hovered: bool,
        toggle_hovered: bool,
    ) -> PinToggleState {
        if !col.can_pin() {
            return PinToggleState::UnpinnedIdle;
        }
        if self.is_pinned(col) {
            if toggle_hovered {
                PinToggleState::PinnedHover
            } else {
                PinToggleState::PinnedActive
            }
        } else {
            if header_hovered || toggle_hovered {
                PinToggleState::UnpinnedHover
            } else {
                PinToggleState::UnpinnedIdle
            }
        }
    }

    #[inline]
    pub fn width(&self, col: PinnableColumn) -> f32 {
        self.widths.get(&col).copied().unwrap_or(match col {
            PinnableColumn::Timestamp => DEFAULT_TIMESTAMP_WIDTH,
            PinnableColumn::Level => DEFAULT_LEVEL_WIDTH,
            PinnableColumn::Module => DEFAULT_MODULE_WIDTH,
            PinnableColumn::Source => DEFAULT_SOURCE_WIDTH,
            PinnableColumn::LogName => DEFAULT_LOG_NAME_WIDTH,
            PinnableColumn::Stream => DEFAULT_STREAM_WIDTH,
            PinnableColumn::Field(_) => DEFAULT_FIELD_WIDTH,
        })
    }

    #[inline]
    pub fn min_width(&self, col: PinnableColumn) -> f32 {
        self.min_widths.get(&col).copied().unwrap_or(match col {
            PinnableColumn::Timestamp => MIN_TIMESTAMP_WIDTH,
            PinnableColumn::Level => MIN_LEVEL_WIDTH,
            PinnableColumn::Module => MIN_MODULE_WIDTH,
            PinnableColumn::Source => MIN_SOURCE_WIDTH,
            PinnableColumn::LogName => MIN_LOG_NAME_WIDTH,
            PinnableColumn::Stream => MIN_STREAM_WIDTH,
            PinnableColumn::Field(_) => MIN_FIELD_WIDTH,
        })
    }

    /// Sets manual column width with safety floor clamping.
    #[inline]
    pub fn set_width(&mut self, col: PinnableColumn, width: f32) {
        let floor = self.min_width(col);
        self.widths.insert(col, width.max(floor));
    }

    #[inline]
    pub fn is_resizing_column(&self, col: PinnableColumn) -> bool {
        matches!(self.is_resizing, Some((c, _)) if c == col)
    }

    pub fn start_resizing(&mut self, col: PinnableColumn, start_x: f32) {
        let initial_width = self.width(col);
        self.is_resizing = Some((col, initial_width));
        self.resize_start_x = Some(start_x);
    }

    pub fn update_resizing(&mut self, current_x: f32) {
        if let (Some((col, initial_width)), Some(start_x)) = (self.is_resizing, self.resize_start_x) {
            let delta = current_x - start_x;
            let new_width = initial_width + delta;
            self.set_width(col, new_width);
        }
    }

    pub fn finish_resizing(&mut self) {
        self.is_resizing = None;
        self.resize_start_x = None;
    }

    /// Updates dynamic column widths based on maximum characters observed in ingested entries.
    pub fn update_from_entries<R: crate::rows::Rows + ?Sized>(&mut self, entries: &R, density: impl Into<TextScale>) {
        let density: TextScale = density.into();
        self.max_chars = FieldMaxChars::scan_entries(entries);
        self.recompute_widths(density);
    }

    /// The text size changed (Density or zoom): measured columns are fitted
    /// again, and a column with nothing measured yet keeps its width in
    /// proportion to the new size.
    pub fn update_density(&mut self, density: impl Into<TextScale>) {
        let density: TextScale = density.into();
        let ratio = density.font_size() / self.fitted_font;
        let fields = self.fields.iter().map(|k| PinnableColumn::Field(*k));
        for col in PinnableColumn::ALL.into_iter().chain(fields.collect::<Vec<_>>()) {
            if self.max_chars.of(col) > 0 {
                self.auto_fit(col, density);
            } else if let Some(width) = self.widths.get(&col).copied() {
                self.set_width(col, width * ratio);
            }
        }
        self.fitted_font = density.font_size();
    }

    /// Recalculates dynamic widths from recorded max_chars for a given density.
    pub fn recompute_widths(&mut self, density: impl Into<TextScale>) {
        let density: TextScale = density.into();
        let fields = self.fields.iter().map(|k| PinnableColumn::Field(*k));
        for col in PinnableColumn::ALL.into_iter().chain(fields.collect::<Vec<_>>()) {
            self.auto_fit(col, density);
        }
        self.fitted_font = density.font_size();
    }

    /// Auto-fits a specific column back to its optimal dynamic width for the given density.
    pub fn auto_fit(&mut self, col: PinnableColumn, density: impl Into<TextScale>) {
        let density: TextScale = density.into();
        let count = self.max_chars.of(col);
        let min = self.min_width(col);
        self.widths.insert(col, compute_column_width(col, count, density.font_size(), min));
    }

    /// Computes the sticky offset needed for the Gutter inside a horizontally scrolled row
    /// so that the Gutter stays stationary at screen coordinate x = 0.
    #[inline]
    pub fn gutter_sticky_offset(&self, scroll_x: f32) -> f32 {
        scroll_x
    }

    /// Computes the net screen position of the Gutter given horizontal scroll offset.
    /// Invariant: (-scroll_x) + gutter_sticky_offset(scroll_x) == 0.0
    #[inline]
    pub fn screen_gutter_offset(&self, scroll_x: f32) -> f32 {
        -scroll_x + self.gutter_sticky_offset(scroll_x)
    }

    /// Computes the horizontal shift applied to unpinned columns and payload content.
    #[inline]
    pub fn columns_scroll_offset(&self, scroll_x: f32) -> f32 {
        -scroll_x
    }
}
