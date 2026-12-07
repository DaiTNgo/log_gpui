//! Focus Find: what happens to its text as it is typed (parsed at once, hits
//! found once the typing pauses) and the Recent Find expressions the field
//! steps through. State changes only; the model that owns the rows finds the
//! hits and the shell owns the timer.

use super::State;
use crate::search_history::SearchHistory;

/// What typing in Focus Find asks the caller to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindEdit {
    /// The text is blank: the hits go at once.
    FindNow,
    /// Find the hits when the typing pauses, if `generation` is still the
    /// newest edit (`State::find_debounce_due`).
    FindAfterPause { generation: u64 },
}

impl State {
    /// The Focus Find field's text changed by typing (not by stepping through
    /// the history).
    pub fn focus_find_typed(&mut self, text: &str) -> FindEdit {
        self.find_history_at = None;
        if text.trim().is_empty() {
            self.find_history_streak = false;
        }
        self.apply_focus_find_text(text)
    }

    /// Parse `text` as the open tab's Find expression and say when its hits
    /// are found.
    pub fn apply_focus_find_text(&mut self, text: &str) -> FindEdit {
        let replaced = self.focus.find_mut().set_text(text);
        self.focus_find_reset |= replaced;
        self.focus_find_generation += 1;
        if text.trim().is_empty() {
            return FindEdit::FindNow;
        }
        self.focus_find_pending = true;
        FindEdit::FindAfterPause { generation: self.focus_find_generation }
    }

    /// Whether the pause after the edit numbered `generation` ended with no
    /// newer edit.
    pub fn find_debounce_due(&self, generation: u64) -> bool {
        generation == self.focus_find_generation
    }

    /// Claim the work of finding the hits of the typed text. `None` when they
    /// are found already; otherwise whether the matcher was replaced since
    /// (the hits start over).
    pub fn take_pending_find(&mut self) -> Option<bool> {
        if !std::mem::take(&mut self.focus_find_pending) && !self.focus_find_reset {
            return None;
        }
        Some(std::mem::take(&mut self.focus_find_reset))
    }

    /// The Focus Find expression to remember when it parses; while the user
    /// goes on typing it, it replaces the one recorded at the last pause. Not
    /// while stepping through the history. Returns the expression and whether
    /// it replaces the newest entry; the caller records it in the Project.
    pub fn find_history_to_record(&mut self) -> Option<(String, bool)> {
        let find = self.focus.find();
        if find.query.trim().is_empty() || !find.is_active() || find.parse_error.is_some() || self.find_history_at.is_some()
        {
            return None;
        }
        let query = find.query.clone();
        let streak = self.find_history_streak;
        self.find_history_streak = true;
        Some((query, streak))
    }

    /// Up (`older`) or Down in the Focus Find field: step through the Recent
    /// Find expressions while the field is empty or already showing one.
    /// Returns the text to show, or `None` when the key is not taken.
    pub fn step_find_history(&mut self, history: &SearchHistory, older: bool) -> Option<String> {
        let stepping = self.find_history_at.is_some();
        if !stepping && !self.focus.find().query.is_empty() {
            return None;
        }
        let at = self.find_history_at.as_ref().map(|(i, _)| *i);
        let typed =
            self.find_history_at.as_ref().map_or_else(|| self.focus.find().query.clone(), |(_, t)| t.clone());
        let next = history.step(at, older);
        let text = match next {
            Some(i) => history.items[i].clone(),
            None if stepping => typed.clone(),
            None => return None,
        };
        self.find_history_at = next.map(|i| (i, typed));
        Some(text)
    }

    /// Escape while stepping through Recent Find expressions: back to what
    /// was typed (returned). `None` when it was not stepping.
    pub fn leave_find_history(&mut self) -> Option<String> {
        self.find_history_at.take().map(|(_, typed)| typed)
    }

    /// A Recent Find expression was picked from the list.
    pub fn pick_find_history(&mut self) {
        self.find_history_at = None;
    }
}
