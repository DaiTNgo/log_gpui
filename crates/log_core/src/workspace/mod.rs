//! Log Editor Workspace Domain: Projects and their Log Spaces, with no UI
//! framework in it.

pub mod log_space;
pub mod project;
pub mod session;
pub mod state;

pub use log_space::{FileOrder, ImportSource, LogFile, LogSpace, LogSpaceKind, RemoteRef, RemoteTarget, ViewMode};
pub use project::{Project, ProjectColorAccent};
pub use session::{SessionManifest, SessionPersistence};
pub use state::{ContextSidebarState, ContextSection, FocusPaneState, LeftSidebarState, WorkspaceState};
