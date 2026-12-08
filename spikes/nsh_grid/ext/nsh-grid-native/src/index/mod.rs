//! The repo's own Line Index files, compiled here by path: `src/index/` is
//! not a crate yet (its `mod.rs` depends on `model`, `parser` and
//! `filter_index`), so the spike includes the three files that only need
//! `std` (and `crate::live::local::FileId`, stubbed in `lib.rs`).
#[path = "../../../../../../crates/log_core/src/index/handles.rs"]
pub mod handles;
#[path = "../../../../../../crates/log_core/src/index/line_index.rs"]
pub mod line_index;
#[path = "../../../../../../crates/log_core/src/index/source.rs"]
pub mod source;
