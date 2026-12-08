//! Task 3.5: Time Histogram. The group owns this whole directory.
//!
//! `HistogramModel` (`model`) is the view-model: axis, counts, zoom, drag,
//! hover, fold. `glue` runs its commands on a model with a `Cx`
//! (`HistogramHost`). Variants the group needs are added to the enums below,
//! never to the shared ones in `cx.rs` / `text_field.rs`.

mod glue;
mod model;

pub use glue::{HistogramHost, refresh};
pub use model::*;

/// Text inputs of this group (`FieldId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {}

/// Lists of this group (`ListId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {}

/// Events out of this group (`Effect::Group`).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {}
