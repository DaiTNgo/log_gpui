//! The Selection Menu, the one right-click menu on text in the Parsed View,
//! the Raw View list and a scratch editor. A right-click records what it
//! landed on (`SelectionTarget`); the menu's items act on that. What the menu
//! offers, and its labels, are decided here (`items`); a shell only draws them.

use super::cells::{Hit, TextCell, cell_text};
use super::marking::LinePiece;
use crate::model::LogEntry;
use crate::text_selection::{TextPos, TextSelection};
use crate::ui_model::viewport::Point;
use std::ops::Range;

/// Length a selected text is cut to in a label.
pub const LABEL_CHARS: usize = 24;

/// Where the menu was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuSource {
    Parsed,
    RawList,
    /// A scratch file's editor.
    Editor,
}

/// The value of a cell of the Parsed View the menu can filter or make a rule on.
#[derive(Debug, Clone, PartialEq)]
pub struct CellValue {
    /// Column key.
    pub column: String,
    /// The selected text, or the whole value of the cell.
    pub value: String,
    /// The value is the cell's whole value (a Filter Value), not a piece of
    /// it (a Custom Value).
    pub whole: bool,
}

/// What a right-click landed on. `T` is what paints or recolors a Marker
/// (the color bar's target, which belongs to Filter, Search and Highlight).
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionTarget<T> {
    pub source: MenuSource,
    /// Where the pointer was, for a color bar opened from the menu.
    pub at: Point,
    /// The selected text, for Copy.
    pub text: Option<String>,
    /// Paints the selection: `MarkSelection` or `RawMark`.
    pub mark: Option<T>,
    /// The text "Highlight everywhere" would highlight: the selection, in one
    /// line and not only whitespace.
    pub everywhere: Option<String>,
    /// The Marker under the pointer: `RecolorMarker` or `RawRecolor`.
    pub marker: Option<T>,
    /// Key of the Text Highlight under the pointer.
    pub highlight: Option<String>,
    /// The cell to filter on or make a rule from (Parsed View only).
    pub cell: Option<CellValue>,
    /// "Highlight rows where …" is offered (not on TIMESTAMP).
    pub rule: bool,
}

impl<T> SelectionTarget<T> {
    pub fn new(source: MenuSource, at: Point) -> Self {
        Self { source, at, text: None, mark: None, everywhere: None, marker: None, highlight: None, cell: None, rule: false }
    }
}

/// The cell value the menu offers for a cell holding `cell_text` at
/// `cell_range` of the line, with `selected` the bytes selected on that line
/// (if any). `None` when the selection leaves the cell, or the cell is
/// TIMESTAMP or the whole line.
pub fn cell_value(
    cell: TextCell,
    line: &str,
    cell_range: Range<usize>,
    selected: Option<Range<usize>>,
) -> Option<CellValue> {
    if matches!(cell, TextCell::Timestamp | TextCell::Raw) {
        return None;
    }
    let column = cell.column_key().to_string();
    let whole_text = line.get(cell_range.clone())?;
    match selected {
        Some(sel) => {
            if sel.start < cell_range.start || sel.end > cell_range.end {
                return None;
            }
            let text = line.get(sel)?;
            let value = text.trim();
            if value.is_empty() {
                return None;
            }
            let whole = value == whole_text.trim() && cell != TextCell::Message;
            Some(CellValue { column, value: value.to_string(), whole })
        }
        // MESSAGE is filtered by a piece of it, never by the whole message.
        None if cell == TextCell::Message => None,
        None => {
            let value = whole_text.trim();
            (!value.is_empty()).then(|| CellValue { column, value: value.to_string(), whole: true })
        }
    }
}

/// Whether a right-click at `pos` is inside the Parsed View's selection (a
/// click outside it drops the selection first).
pub fn click_inside_selection(sel: &TextSelection, pos: TextPos) -> bool {
    sel.range_in_row(pos.row, usize::MAX).is_some_and(|r| r.contains(&pos.byte))
        || sel.covers_row(pos.row) && sel.ordered().0.row != sel.ordered().1.row
}

/// The cell value, and whether "Highlight rows where …" is offered, for a
/// right-click on `hit` of the row `entry` (`entry_ix`). `pieces` are the
/// pieces of the selection, `has_selection` whether there is one, `source`
/// the entry's Source Column text.
pub fn cell_target(
    hit: Hit,
    entry: &LogEntry,
    entry_ix: usize,
    has_selection: bool,
    pieces: &[LinePiece],
    source: Option<&str>,
) -> (Option<CellValue>, bool) {
    let selected = match pieces {
        [piece] if has_selection && piece.entry_ix == entry_ix => Some(Some(piece.range.clone())),
        _ if has_selection => None,
        _ => Some(None),
    };
    let (mut cell, mut rule) = (None, false);
    match hit {
        Hit::Text { cell: text_cell, .. } => {
            rule = text_cell != TextCell::Timestamp && text_cell != TextCell::Raw;
            if let (Some(selected), Some((_, Some(range)))) = (selected, cell_text(entry, text_cell)) {
                cell = cell_value(text_cell, &entry.raw_line, range, selected);
            }
        }
        Hit::Source if !has_selection => {
            cell = source
                .filter(|s| !s.is_empty())
                .map(|s| CellValue { column: "source".to_string(), value: s.to_string(), whole: true });
            rule = cell.is_some();
        }
        _ => {}
    }
    if cell.is_none() {
        rule = false;
    }
    (cell, rule)
}

/// The text "Highlight everywhere" would use for the pieces of a Raw View
/// mark target: only one piece, and text worth highlighting.
pub fn everywhere_of_pieces(pieces: &[(usize, Range<usize>, String)]) -> Option<String> {
    let [(_, range, line)] = pieces else { return None };
    line.get(range.clone()).map(str::to_string).filter(|t| crate::text_highlight::can_highlight(t))
}

/// The text cut in the middle when it is long.
pub fn short_text(text: &str, max_chars: usize) -> String {
    let n = text.chars().count();
    if n <= max_chars {
        return text.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let head: String = text.chars().take(keep.div_ceil(2)).collect();
    let tail: String = text.chars().skip(n - keep / 2).collect();
    format!("{head}…{tail}")
}

/// The condition the filter items name: `level = error`, `message contains “time”`.
pub fn condition_label(cell: &CellValue, custom: bool) -> String {
    let column = crate::columns::default_name(&cell.column).to_lowercase();
    let value = short_text(&cell.value, LABEL_CHARS);
    if custom { format!("{column} contains “{value}”") } else { format!("{column} = {value}") }
}

/// One entry of the menu, in the order shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    Separator,
    Copy,
    /// A row of colors painting the selection with a Marker.
    MarkHere,
    /// A row of colors adding a Text Highlight of the selected text.
    HighlightEverywhere,
    /// "Color…": the color bar for the selection.
    ColorBar,
    ShowOnly { label: String },
    Hide { label: String },
    HighlightRows { label: String },
    ChangeMarkerColor,
    RemoveMarker,
    ChangeHighlightColor,
    RemoveHighlight,
}

impl MenuItem {
    /// The text on the item (colors rows and separators have their own).
    pub fn label(&self) -> String {
        match self {
            MenuItem::Separator => String::new(),
            MenuItem::Copy => "Copy".into(),
            MenuItem::MarkHere => "Mark here".into(),
            MenuItem::HighlightEverywhere => "Highlight everywhere".into(),
            MenuItem::ColorBar => "Color…".into(),
            MenuItem::ShowOnly { label } => format!("Show only {label}"),
            MenuItem::Hide { label } => format!("Hide {label}"),
            MenuItem::HighlightRows { label } => format!("Highlight rows where {label}…"),
            MenuItem::ChangeMarkerColor => "Change marker color…".into(),
            MenuItem::RemoveMarker => "Remove marker".into(),
            MenuItem::ChangeHighlightColor => "Change highlight color…".into(),
            MenuItem::RemoveHighlight => "Remove highlight".into(),
        }
    }
}

/// What the menu offers for `target`. `filter_custom` is whether the cell's
/// value would filter as a Custom Value (the Filter's column data decides it;
/// `None` when the target has no cell).
pub fn items<T>(target: &SelectionTarget<T>, filter_custom: Option<bool>) -> Vec<MenuItem> {
    let mut out: Vec<MenuItem> = Vec::new();
    let mut group = false;
    let separate = |out: &mut Vec<MenuItem>, group: &mut bool| {
        if *group {
            out.push(MenuItem::Separator);
        }
        *group = true;
    };
    if target.text.is_some() {
        out.push(MenuItem::Copy);
        group = true;
    }
    if target.mark.is_some() {
        separate(&mut out, &mut group);
        out.push(MenuItem::MarkHere);
        if target.everywhere.is_some() {
            out.push(MenuItem::HighlightEverywhere);
        }
        out.push(MenuItem::ColorBar);
    }
    if let (Some(cell), Some(custom)) = (target.cell.as_ref(), filter_custom)
        && target.source == MenuSource::Parsed
    {
        separate(&mut out, &mut group);
        let label = condition_label(cell, custom);
        out.push(MenuItem::ShowOnly { label: label.clone() });
        out.push(MenuItem::Hide { label: label.clone() });
        if target.rule {
            out.push(MenuItem::HighlightRows { label });
        }
    }
    if target.marker.is_some() {
        separate(&mut out, &mut group);
        out.push(MenuItem::ChangeMarkerColor);
        out.push(MenuItem::RemoveMarker);
    }
    if target.highlight.is_some() {
        separate(&mut out, &mut group);
        out.push(MenuItem::ChangeHighlightColor);
        out.push(MenuItem::RemoveHighlight);
    }
    out
}
