//! Task 3.6: Focus Pane, Floating Panel, context sidebar. The group owns this whole directory.
//!
//! `State` is the state of the group. Its commands that need nothing from
//! another group live here as methods (`panels`, `context`, `find`, `pane`);
//! what needs the rows of the open view is on `AppModel` in `log_gpui` (the
//! model moves to this crate at the join step). Variants the group needs are
//! added to the enums below, never to the shared ones in `cx.rs` /
//! `text_field.rs`.

pub mod context;
pub mod export;
pub mod find;
pub mod pane;
pub mod panels;

pub use context::InspectorField;
pub use export::focus_pane_export;
pub use find::FindEdit;
pub use pane::PaneRelease;
pub use panels::{FloatingPanelState, PanelEdge, PanelGesture, PanelKind};

use crate::focus::{FocusRow, FocusTabs};
use crate::text_selection::TextSelection;
use crate::workspace::state::ContextSidebarState;
use std::collections::HashMap;
use std::sync::Arc;

/// Text inputs of this group (`FieldId::Group`). Focus Find is the shared
/// `FieldId::FocusFind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {}

/// Lists of this group (`ListId::Group`). The pane's rows are the shared
/// `ListId::FocusPane`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {}

/// Events out of this group (`Effect::Group`).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Scroll the Raw View to a line of a File Section, opening the section
    /// when it is folded (`reveal_raw_line`, owned by the Raw View).
    RevealRawLine { section: usize, line: usize },
    /// Flash a line of the Raw View so the eye finds where a jump landed.
    FlashRawLine { file_id: String, line: usize },
    /// Write the lines of the pane to a `.log` file the user picks; the shell
    /// answers with `pane::saved_notice`.
    SaveLines { file_name: String, text: String, count: usize },
}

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

pub struct State {
    /// The Focus Tabs of the open view; the open tab holds the Search.
    pub focus: FocusTabs,
    /// The lines the open Focus Tab lists.
    pub focus_rows: Arc<Vec<FocusRow>>,
    /// The row of `focus_rows` with the longest text (sets the pane's width).
    pub focus_longest: usize,
    /// Focus Find's field must be rewritten from the open tab.
    pub focus_find_dirty: bool,
    /// Bumped by each edit of Focus Find's text; a pause in the typing only
    /// finds the hits of the last one.
    pub focus_find_generation: u64,
    /// The typed text replaced the matcher since the hits were last found.
    pub focus_find_reset: bool,
    /// Focus Find's hits are not those of the typed text yet.
    pub focus_find_pending: bool,
    /// Text selected with the mouse in the Focus Pane (rows are pane rows).
    pub pane_selection: Option<TextSelection>,
    pub pane_selecting: bool,
    /// Whether a Filter or Search Expression was in effect at the last render.
    pub pane_has_content: bool,
    /// The Recent Find expression ↑/↓ shows in the Focus Find field, and the
    /// text typed before stepping into them.
    pub find_history_at: Option<(usize, String)>,
    /// The Find expression being typed was already recorded once (a pause).
    pub find_history_streak: bool,
    /// What `inspector_editor` currently holds (`None`: no line selected).
    pub inspector_text: Option<String>,
    pub floating_panels: HashMap<PanelKind, FloatingPanelState>,
    pub panel_gesture: Option<PanelGesture>,
    pub context_sidebar: ContextSidebarState,
    /// The Focus Window (the pane in its own OS window) is open. The shell
    /// writes it; the model reads it to bring the window forward.
    pub window_open: bool,
}

impl State {
    pub fn new() -> Self {
        Self {
            focus: FocusTabs::new(),
            focus_rows: Arc::new(Vec::new()),
            focus_longest: 0,
            focus_find_dirty: true,
            focus_find_generation: 0,
            focus_find_reset: false,
            focus_find_pending: false,
            pane_selection: None,
            pane_selecting: false,
            pane_has_content: false,
            find_history_at: None,
            find_history_streak: false,
            inspector_text: None,
            floating_panels: HashMap::from([(PanelKind::Filter, FloatingPanelState::default_for(PanelKind::Filter))]),
            panel_gesture: None,
            context_sidebar: ContextSidebarState::new(),
            window_open: false,
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}
