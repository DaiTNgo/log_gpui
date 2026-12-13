//! The Columns section of a Project: which columns the Focus Pane shows.
//! Columns are named by their column key (`level`, `source`, a field name),
//! the same key Filter and Highlight Rules use. The order is not stored: the
//! Focus Pane lays them out by source (built-in, from Log Format, Detected).
//! Column Labels and Field orders saved by older versions are ignored when
//! read and dropped on the next save.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::column_key::ColumnKey;

/// The fixed columns the Columns section lists in its *Built-in* group, by
/// key, with the name their Column Header shows.
pub const BUILT_IN: [(&str, &str); 7] = {
    const fn pair(k: ColumnKey) -> (&'static str, &'static str) {
        (k.key(), k.header())
    }
    [
        pair(ColumnKey::Timestamp),
        pair(ColumnKey::Level),
        pair(ColumnKey::Module),
        pair(ColumnKey::Source),
        pair(ColumnKey::LogName),
        pair(ColumnKey::Stream),
        pair(ColumnKey::Message),
    ]
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnSettings {
    /// What the user chose for the Focus Pane in the Columns section, by
    /// column key. A column without a choice follows its default: the fixed
    /// columns and a Log Format's fields are on, Detected Fields are off.
    #[serde(default)]
    pane: BTreeMap<String, bool>,
}

