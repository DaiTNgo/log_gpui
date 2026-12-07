//! The docked Focus Pane: its height, the text selected in it, the Match
//! counter and the notices of copying and saving its lines.

use super::State;
use crate::search::SearchState;
use crate::text_selection::{TextPos, TextSelection};
use crate::workspace::state::{DEFAULT_FOCUS_PANE_HEIGHT, FocusPaneState};

/// Window height taken by everything outside the view and the Focus Pane
/// (title bar, tabs, toolbar, status bar).
pub const WINDOW_CHROME_HEIGHT: f32 = 170.0;

/// Height of the status bar the pane reaches down to.
pub const STATUS_BAR_HEIGHT: f32 = 24.0;

/// Height the pane gets in a window `viewport_height` tall, leaving the view
/// its minimum. Collapsed, it is `collapsed_height` (its strip of tabs).
pub fn focus_pane_height(pane: &FocusPaneState, viewport_height: f32, collapsed_height: f32) -> f32 {
    if !pane.visible {
        return collapsed_height;
    }
    FocusPaneState::clamp_height(pane.height, viewport_height - WINDOW_CHROME_HEIGHT)
}

pub fn start_resizing(pane: &mut FocusPaneState) {
    pane.is_resizing = true;
}

/// The handle was dragged to window y `y`: the pane reaches from there to the
/// status bar.
pub fn update_resize(pane: &mut FocusPaneState, y: f32, viewport_height: f32) {
    let height = viewport_height - STATUS_BAR_HEIGHT - y;
    pane.set_height(height, viewport_height - WINDOW_CHROME_HEIGHT);
}

/// Whether the resize ended now (the caller saves the session).
pub fn finish_resizing(pane: &mut FocusPaneState) -> bool {
    std::mem::take(&mut pane.is_resizing)
}

pub fn reset_height(pane: &mut FocusPaneState) {
    pane.height = DEFAULT_FOCUS_PANE_HEIGHT;
}

/// The Match counter beside the Search field. `display` is the current
/// Match and how many there are (the Raw View's or the open tab's);
/// `scanning` is how far a Scan is (scanned, total) while one runs.
pub fn match_counter_label(has_matcher: bool, display: (usize, usize), scanning: Option<(usize, usize)>) -> String {
    let label = SearchState::counter_label(has_matcher, display);
    match scanning {
        // The total so far, and how far the Scan is.
        Some((scanned, total)) if total > 0 => format!("{label} · {}%", scanned * 100 / total),
        _ => label,
    }
}

/// The notice after copying `count` lines of the pane.
pub fn copied_notice(count: usize) -> String {
    if count == 0 {
        "The Focus Pane lists no lines".to_string()
    } else {
        format!("Copied {} {}", crate::count::format_count(count), lines_word(count))
    }
}

/// The notice after saving `count` lines of the pane: where they went, or why
/// not.
pub fn saved_notice(count: usize, result: Result<&std::path::Path, String>) -> String {
    match result {
        Ok(path) => format!("Saved {} {} to {}", crate::count::format_count(count), lines_word(count), path.display()),
        Err(e) => format!("Could not save: {e}"),
    }
}

fn lines_word(count: usize) -> &'static str {
    if count == 1 { "line" } else { "lines" }
}

impl State {
    /// Whether there is anything to list: a Filter (`filtering`, Parsed View
    /// only) or a Search Expression in any Focus Tab. The pane is not shown
    /// without it.
    pub fn pane_has_something_to_list(&self, filtering: bool) -> bool {
        filtering || self.focus.tabs.iter().any(|t| t.search.matcher.is_some())
    }

    /// Note whether there is something to list now (`active`). A pane the user
    /// collapsed stays collapsed until the next time something appears: then
    /// it expands, and this returns true so the caller saves the session.
    pub fn note_pane_content(&mut self, active: bool, pane: &mut FocusPaneState) -> bool {
        let opened = active && !self.pane_has_content && !pane.visible;
        if opened {
            pane.visible = true;
        }
        self.pane_has_content = active;
        opened
    }

    /// A press in the pane. `pos` is what is under the pointer (`None`: no
    /// rows).
    pub fn start_pane_selection(&mut self, pos: Option<TextPos>) {
        match pos {
            Some(pos) => {
                self.pane_selection = Some(TextSelection::new(pos, pos));
                self.pane_selecting = true;
            }
            None => self.pane_selection = None,
        }
    }

    pub fn drag_pane_selection(&mut self, pos: Option<TextPos>) {
        if !self.pane_selecting {
            return;
        }
        if let (Some(pos), Some(sel)) = (pos, self.pane_selection.as_mut()) {
            sel.move_head(pos);
        }
    }

    /// The button went up: a drag leaves a selection; a plain click makes the
    /// row under the pointer the current line, which is returned. `None` when
    /// no press was in flight or a selection was made.
    pub fn finish_pane_selection(&mut self, pos: Option<TextPos>) -> PaneRelease {
        if !self.pane_selecting {
            return PaneRelease::Idle;
        }
        self.pane_selecting = false;
        match self.pane_selection {
            Some(sel) if !sel.is_empty() => PaneRelease::Selected,
            _ => {
                self.pane_selection = None;
                match pos {
                    Some(pos) => PaneRelease::Click { row: pos.row },
                    None => PaneRelease::Selected,
                }
            }
        }
    }

    /// The stored text of the pane's selection, one line per row listed.
    pub fn pane_selected_text<S: AsRef<str>>(&self, rows: impl Iterator<Item = S>) -> Option<String> {
        let sel = self.pane_selection.filter(|s| !s.is_empty())?;
        let texts: Vec<S> = rows.collect();
        Some(sel.copy_text(texts.iter().map(|t| t.as_ref()).enumerate()))
    }
}

/// What the button going up in the pane did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneRelease {
    /// No press was in flight.
    Idle,
    /// The press ended with some text selected (or nothing to click).
    Selected,
    /// A plain click: make this pane row the current line.
    Click { row: usize },
}
