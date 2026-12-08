//! The UI model: everything the screens show and do, with no UI framework in
//! it (task 3.1 of migrate-to-native-shell; see `openspec/changes/
//! migrate-to-native-shell/ui-model-map.md`).
//!
//! * `cx`: `Cx` (what a command gets instead of GPUI's `Context`), `Effect`
//!   (events out), `Inbox` (closures back in), timers and background tasks.
//! * `text_field`, `viewport`, `scroll`, `clock`: plain replacements for
//!   `InputState`, `Bounds<Pixels>`, scroll handles and `Instant::now`.
//! * one directory per group (`workspace`, `view`, `query`, `histogram`,
//!   `focus`, `sources`, `settings`), owned by task 3.2 to 3.8.
//! * `testing` (feature `testing`): `TestApp` and `FakeLive`, the headless
//!   test harness.

pub mod app;
pub mod clock;
pub mod cx;
pub mod ports;
pub mod scroll;
pub mod text_field;
pub mod viewport;

pub mod focus;
pub mod histogram;
pub mod query;
pub mod settings;
pub mod sources;
pub mod view;
pub mod workspace;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use app::{AppModel, ConfirmAction, RefreshCounts};
pub use clock::{Clock, FakeClock, SystemClock};
pub use cx::{Apply, Cancel, Cx, Effect, GroupEffect, Inbox, InboxSender, ListId, PickRequest, Runtime, TaskHandle};
pub use scroll::{Align, RevealRequest, ScrollModel};
pub use text_field::{FieldEvent, FieldId, GroupField, TextField};
pub use viewport::{Point, Rect, Viewport};
