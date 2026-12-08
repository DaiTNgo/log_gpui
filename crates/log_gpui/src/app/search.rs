//! Logic: search state, match navigation and row jumping. The Search
//! Expression belongs to the open Focus Tab. Finding the Matches (the Scan,
//! its generation, the history stepping) is
//! `log_core::ui_model::query::search`; the commands here also touch the
//! Focus Pane, the session and the GPUI inputs.

use super::AppView;
use super::focus::Origin;
use crate::index::scan::Found;
use crate::workspace::working_set::ViewMode;
use gpui::{Context, Window};
use log_core::ui_model::query::search::{self as core_search, SearchFound};

pub use core_search::SEARCH_DEBOUNCE;

impl AppView {
    /// Find the Matches of the open tab's Search Expression among every row
    /// now, reading the rows' texts as a Scan does (from the files that are
    /// read through their Line Index), on every core.
    pub(crate) fn find_matches_now(&mut self) {
        let m = &mut self.model;
        core_search::find_matches_now(m.focus.focus.search_mut(), &m.workspace.view, &m.workspace.parsed_files);
    }

    /// Find the Matches of the open tab's Search Expression again: here and
    /// now when every file of the view is held in memory, else by a Scan
    /// of the lines read from disk (task 6.2), the rows around the one
    /// shown first. `jump`: go to the current Match once they are found.
    pub(crate) fn find_matches(&mut self, jump: bool, cx: &mut Context<Self>) {
        let on_disk = core_search::reads_from_disk(&self.model.workspace.view, &self.model.workspace.parsed_files);
        let search = self.model.focus.focus.search_mut();
        if search.reparse() {
            search.current_match_idx = 0;
        }
        search.pending = false;
        if !on_disk || search.matcher.is_none() {
            self.find_matches_now();
            if jump && let Some(entry_ix) = self.model.focus.focus.search().current_match_pos() {
                self.goto_entry(entry_ix, Origin::Jump, cx);
            }
            return;
        }
        self.supersede_search_scan();
        let generation = self.model.query.search_generation;
        self.start_search_scan(generation, jump, cx);
    }

    /// Focus the search field and make sure the active query is surfaced
    /// (match navigator, ruler marks, highlight).
    pub fn activate_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.search_input.read(cx).value().to_string();
        let search = self.model.focus.focus.search_mut();
        search.query = text;
        search.is_open = true;
        self.search_input.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    /// Show the open tab's query in the search field. Called from `render`.
    pub fn sync_search_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.query.search_input_dirty {
            return;
        }
        self.model.query.search_input_dirty = false;
        let query = self.model.focus.focus.search().query.clone();
        self.search_input.update(cx, |state, cx| {
            state.set_value(gpui::SharedString::from(query), window, cx);
        });
    }

    /// A scan under way is not needed any more: it stops, and what it would
    /// find is dropped.
    pub fn supersede_search_scan(&mut self) {
        let m = &mut self.model;
        m.query.supersede_search_scan(m.focus.focus.search_mut());
    }

    pub fn run_search(&mut self, cx: &mut Context<Self>) {
        // Found here and now: a scan under way is not needed.
        self.supersede_search_scan();
        if self.model.view.view_mode == ViewMode::Raw {
            // Raw View ignores Filter: look at every line of every section.
            self.run_raw_search(cx);
            return;
        }
        self.find_matches(true, cx);
        self.refresh_focus();
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn jump_next_match(&mut self, cx: &mut Context<Self>) {
        if self.model.view.view_mode == ViewMode::Raw {
            self.raw_jump_next(cx);
            return;
        }
        if let Some(entry_ix) = self.model.focus.focus.search_mut().next_match() {
            self.goto_entry(entry_ix, Origin::Jump, cx);
        }
    }

    pub fn jump_prev_match(&mut self, cx: &mut Context<Self>) {
        if self.model.view.view_mode == ViewMode::Raw {
            self.raw_jump_prev(cx);
            return;
        }
        if let Some(entry_ix) = self.model.focus.focus.search_mut().prev_match() {
            self.goto_entry(entry_ix, Origin::Jump, cx);
        }
    }

    /// Jump to a specific search match by absolute entry index (used by the
    /// overview ruler click). Updates the current match so the navigator
    /// counter reflects the new position.
    pub fn jump_to_match_by_entry(&mut self, entry_ix: usize, cx: &mut Context<Self>) {
        let search = self.model.focus.focus.search_mut();
        if let Ok(match_idx) = search.matched_rows.binary_search(&entry_ix) {
            search.current_match_idx = match_idx;
        }
        self.jump_to_row(entry_ix, cx);
    }

    /// Select a row of the view and scroll to it. The view shows every entry,
    /// so a row position is the entry's position.
    pub fn jump_to_row(&mut self, vis_pos: usize, cx: &mut Context<Self>) {
        if vis_pos < self.model.workspace.view.len() {
            self.goto_entry(vis_pos, Origin::Jump, cx);
        }
    }

    /// A row of the view was clicked: select it; the pane follows.
    pub fn select_view_row(&mut self, vis_pos: usize, cx: &mut Context<Self>) {
        if vis_pos < self.model.workspace.view.len() {
            self.goto_entry(vis_pos, Origin::View, cx);
        }
    }

    pub fn trigger_search_query(&mut self, q: &str, cx: &mut Context<Self>) {
        let search = self.model.focus.focus.search_mut();
        search.query = q.to_string();
        search.is_open = true;
        self.run_search(cx);
    }

    /// The text of the Search field changed, as the user types. The Matches
    /// are found on a worker thread once the typing pauses (`SEARCH_DEBOUNCE`),
    /// and only for the last text: until then the Matches are those of the
    /// text before it, and the typed expression already highlights.
    pub fn search_text_changed(&mut self, cx: &mut Context<Self>) {
        if self.model.view.view_mode == ViewMode::Raw {
            return self.run_search(cx);
        }
        let search = self.model.focus.focus.search_mut();
        if !search.reparse() && search.parse_error.is_some() {
            // Half typed: the expression before it stays in use.
            cx.notify();
            return;
        }
        if search.matcher.is_none() {
            // Nothing to scan for: the Matches go at once.
            return self.run_search(cx);
        }
        search.pending = true;
        self.supersede_search_scan();
        let generation = self.model.query.search_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            this.update(cx, |this, cx| {
                // A pause in the typing: what was typed counts as searched.
                if generation == this.model.query.search_generation {
                    this.record_search_history(cx);
                }
                this.start_search_scan(generation, true, cx)
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Type `text` in the Search field, as the user would.
    pub fn type_search_query(&mut self, text: &str, cx: &mut Context<Self>) {
        let search = self.model.focus.focus.search_mut();
        search.query = text.to_string();
        search.is_open = true;
        self.search_text_changed(cx);
    }

    /// Look for the Matches among every row with a Scan: on worker threads,
    /// the rows around the one shown first. The Matches found so far show as
    /// they come, with how far the Scan is; Next and Previous go through
    /// them. Live lines can go on arriving meanwhile.
    fn start_search_scan(&mut self, generation: u64, jump: bool, cx: &mut Context<Self>) {
        let around = self.top_row_anchor().map_or(0, |a| a.row);
        let epoch = self.model.workspace.rows_epoch;
        let m = &mut self.model;
        let Some(run) = m.query.start_search_scan(m.focus.focus.search_mut(), &m.workspace.view, &m.workspace.parsed_files, generation, jump, around) else {
            return;
        };
        let rows = run.rows();
        self.model.workspace.refreshes.scans += 1;
        let (tx, updates) = async_channel::unbounded::<Found>();
        cx.background_executor()
            .spawn(async move {
                run.run(&|f| {
                    let _ = tx.try_send(f);
                });
            })
            .detach();
        cx.spawn(async move |this, cx| {
            while let Ok(found) = updates.recv().await {
                let done = found.done || found.error.is_some();
                let go_on = this
                    .update(cx, |this, cx| this.search_scan_found(generation, epoch, rows, found, cx))
                    .unwrap_or(false);
                if done || !go_on {
                    break;
                }
            }
        })
        .detach();
    }

    /// Whether a Scan is looking for the Matches.
    pub fn search_scanning(&self) -> bool {
        self.model.query.search_scanning()
    }

    /// What the Scan of `generation` found so far; whether to go on
    /// listening.
    fn search_scan_found(&mut self, generation: u64, epoch: u64, rows: usize, found: Found, cx: &mut Context<Self>) -> bool {
        let current_epoch = self.model.workspace.rows_epoch;
        let m = &mut self.model;
        let outcome = m.query.search_scan_found(m.focus.focus.search_mut(), &m.workspace.view, &m.workspace.parsed_files, generation, epoch, current_epoch, rows, found);
        match outcome {
            SearchFound::Stale => false,
            SearchFound::Again { jump } => {
                self.start_search_scan(generation, jump, cx);
                false
            }
            SearchFound::Progress => {
                cx.notify();
                true
            }
            SearchFound::Fallback { jump } => {
                if jump && let Some(entry_ix) = self.model.focus.focus.search().current_match_pos() {
                    self.goto_entry(entry_ix, Origin::Jump, cx);
                }
                self.refresh_focus();
                cx.notify();
                false
            }
            SearchFound::Done { jump } => {
                self.refresh_focus();
                if jump && let Some(entry_ix) = self.model.focus.focus.search().current_match_pos() {
                    self.goto_entry(entry_ix, Origin::Jump, cx);
                }
                self.schedule_session_save(cx);
                cx.notify();
                false
            }
        }
    }
}

// ── Recent Search Expressions ───────────────────────────────────────────────

impl AppView {
    /// The Recent Search Expressions of the active Project, newest first.
    pub fn search_history(&self) -> Vec<String> {
        self.active_project().map(|p| p.search_history.items.clone()).unwrap_or_default()
    }

    /// Remember the expression in the Search field when it parses; while the
    /// user goes on typing it, it replaces the one recorded at the last pause.
    pub fn record_search_history(&mut self, cx: &mut Context<Self>) {
        let search = self.model.focus.focus.search().clone();
        let mut history = self.active_project().map(|p| p.search_history.clone());
        if !self.model.query.record_search_history(&search, history.as_mut()) {
            return;
        }
        if let (Some(history), Some(project)) = (history, self.active_project_mut()) {
            project.search_history = history;
        }
        self.schedule_session_save(cx);
    }

    /// ↑ (`older`) or ↓ in the Search field: step through the Recent Search
    /// Expressions while the field is empty or already showing one. Returns
    /// whether the key was taken.
    pub fn step_search_history(&mut self, older: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let history = self.active_project().map(|p| p.search_history.clone()).unwrap_or_default();
        let query = self.model.focus.focus.search().query.clone();
        let Some(text) = self.model.query.step_search_history(&history, &query, older) else { return false };
        self.show_search_text(&text, window, cx);
        true
    }

    /// Escape while stepping through Recent Search Expressions: back to what
    /// was typed. Returns whether it was stepping.
    pub fn leave_search_history(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(typed) = self.model.query.leave_search_history() else { return false };
        self.show_search_text(&typed, window, cx);
        true
    }

    /// Search for a Recent Search Expression picked from the list.
    pub fn pick_search_history(&mut self, expression: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.model.query.pick_search_history();
        self.show_search_text(expression, window, cx);
        self.search_input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn remove_search_history(&mut self, expression: &str, cx: &mut Context<Self>) {
        if let Some(project) = self.active_project_mut() {
            project.search_history.remove(expression);
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Put `text` in the Search field and search for it, as typing would.
    fn show_search_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input.update(cx, |input, cx| input.set_value(gpui::SharedString::from(text.to_string()), window, cx));
        // set_value emits no Change: the query follows here.
        let search = self.active_search_mut();
        search.query = text.to_string();
        search.is_open = !text.trim().is_empty();
        self.search_text_changed(cx);
    }
}
