//! Task 3.8: Settings, Log Format editor, columns, Command Palette, keymap.
//! The group owns this whole directory.
//!
//! Plain Rust, no UI framework. What lives here is the logic the GPUI layer
//! (and later the nsh one) reads and calls:
//!
//! * `settings`: the pages of the Settings dialog, text zoom and density.
//! * `columns`: the Columns section, Detected Fields hint, Field Column order.
//! * `line_config`: which `key=value` fields are read; why a column is unread.
//! * `formats`, `format_editor`: the Log Format library and its editor.
//! * `keymap`: changing a Shortcut from the Keymap page.
//! * `keyboard`: the dialog stack (Escape) and the key router.
//! * `palette`: the Command Palette's list.
//!
//! The `State` of the group stays in `log_gpui::app::model::settings` until the
//! join step: its Log Format editor still holds GPUI inputs. Variants the group
//! needs are added to the enums below, never to the shared ones in `cx.rs` /
//! `text_field.rs`.

pub mod columns;
pub mod format_editor;
pub mod formats;
pub mod keyboard;
pub mod keymap;
pub mod line_config;
pub mod palette;
pub mod settings;

use crate::keymap::Command;

/// Text inputs of this group (`FieldId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// The name of the Log Format being edited.
    FormatName,
    /// Its template.
    FormatTemplate,
    /// Its file name globs.
    FormatGlobs,
    /// The control that waits for the key press of "Record shortcut".
    KeymapRecord,
}

/// Lists of this group (`ListId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {}

/// Events out of this group (`Effect::Group`).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Run `Command`, whose code belongs to another group and is not behind
    /// a port: the shell (or the join step) calls it.
    Run(Command),
    /// Close the topmost dialog as its Cancel would.
    CloseDialog(keyboard::DialogKind),
    /// Open the Settings dialog on the page in the state.
    OpenSettings,
    /// Open the color picker bar for the selection (⌘⇧H).
    ColorSelection,
}
