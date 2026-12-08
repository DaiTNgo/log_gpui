//! Task 3.2: window, sidebar, Project, tabs. The group owns this whole directory.
//!
//! Plain, framework-free pieces of what `log_gpui::app` keeps in
//! `AppModel.workspace`:
//!
//! * `session`: the debounced save of the session.
//! * `sidebar`: the sidebar, its drawer, which Projects and Log Spaces are open.
//! * `projects`: the Project switcher, creating, removing, renaming.
//! * `rename`: the inline rename of a sidebar row.
//! * `loading`: local files read in the background (`FileLoad`, the queues).
//! * `new_space`: the New Log Space dialog.
//! * `status_bar`: the plain labels of the status bar.
//!
//! The rest of the group (tabs, Log Space CRUD) still lives in `log_gpui`
//! because it calls other groups' code that is not in the core yet; it moves
//! at the join step. Variants the group needs are added to the enums below,
//! never to the shared ones in `cx.rs` / `text_field.rs`.

pub mod loading;
pub mod new_space;
pub mod projects;
pub mod rename;
pub mod session;
pub mod sidebar;
pub mod status_bar;

/// Text inputs of this group (`FieldId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// The name of the New Log Space dialog.
    NewSpaceName,
    /// The Starting Time of a Remote File chosen for the New Log Space.
    NewSpaceStart,
}

/// Lists of this group (`ListId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {}

/// Events out of this group (`Effect::Group`).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Give back to the system the memory the allocator keeps after a read
    /// (the shell owns the allocator).
    ReleaseFreedMemory,
}
