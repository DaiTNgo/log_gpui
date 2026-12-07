//! Task 3.3: Parsed View and Raw View. The group owns this whole directory.
//!
//! Its `State` moves here from `log_gpui::app::model` once every type it
//! holds lives in `log_core`. Variants the group needs are added to the
//! enums below, never to the shared ones in `cx.rs` / `text_field.rs`.

/// Text inputs of this group (`FieldId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {}

/// Lists of this group (`ListId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {}

/// Events out of this group (`Effect::Group`).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {}

use std::sync::Arc;

/// One File Section as the Raw View shows it.
#[derive(Clone)]
pub struct RawSection {
    pub file_id: String,
    pub display_name: String,
    pub folder: Option<String>,
    pub lines: crate::raw_view::RawLines,
    /// Breaks of a live file, by position of the line they are drawn above.
    pub breaks: Arc<std::collections::BTreeMap<usize, Arc<crate::live::BreakMark>>>,
    /// A scratch file shown alone (its File View, or a Log Space holding
    /// just it) can be edited here.
    pub editable: bool,
    /// The file is a scratch file, edited here or in its own File View.
    pub scratch: bool,
}
