//! What the live files of the app share about their lines, which are read
//! through a Line Index (a local file where it is, a Remote File or Remote
//! Command through its Remote Cache, a Remote Copy through its folder): the
//! Breaks drawn between them, how many a Remote File holds, and how its
//! numbers read before they are known.
//!
//! Line numbers: a Remote File shows its last lines first and learns the
//! real number of lines later (`TotalLines`), so until then its lines carry
//! provisional numbers from `PROVISIONAL_BASE` up; the Gutter shows none for
//! them.

use super::source::BreakKind;

/// A mark drawn between two rows where the lines of a file are not
/// continuous. Not a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakMark {
    kind: BreakKind,
    /// Reason, file name and time, e.g. `app.log rotated 10:02:11`.
    label: String,
}

