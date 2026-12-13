//! Log Editor Workspace Domain: Projects and their Log Spaces, with no UI
//! framework in it.

pub mod correlation;
pub mod investigation;
pub mod log_space;
pub mod project;
pub mod session;
pub mod state;

pub use investigation::{CaseStatus, InvestigationCase, LogAnchor};
pub use log_space::{FileOrder, ImportSource, LogFile, LogSpace, LogSpaceKind, RemoteRef, RemoteTarget, ViewMode};
pub use project::{Project, ProjectColorAccent};
pub use correlation::{CorrelationHit, CorrelationResult, nearest_timestamp_index, search_across_files};
pub use session::{SessionManifest, SessionPersistence};
pub use state::{ContextSidebarState, ContextSection, FocusPaneState, LeftSidebarState, WorkspaceState};
