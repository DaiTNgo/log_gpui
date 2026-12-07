//! Task 3.6: Focus Pane, Floating Panel, context sidebar. The group owns this whole directory.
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

/// Where a change of the current line came from, which decides what scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A click in the view: the view already shows the line, the pane follows.
    View,
    /// A click in the pane: the pane already shows the line, the view follows.
    Pane,
    /// Next/previous Match or Find result: both scroll to the line.
    Jump,
}
