//! Task 3.7: Live, Remote, Remote Picker, Server dialog, Quick Connect, SSH import. The group owns this whole directory.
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
