//! Search: finding the Matches of the Search Expression (here and now, or by
//! a Scan on worker threads), and the Recent Search Expressions the arrow
//! keys step through. Moved from `log_gpui::app::search`. The Search
//! Expression itself belongs to the open Focus Tab (`SearchState`), so the
//! commands that change it take it as an argument.

use super::State;
use crate::index::scan::{Found, Matcher as ScanMatcher, scan_all, scan_in_steps};
use crate::search::SearchState;
use crate::search_history::SearchHistory;
use crate::space_view::ParsedFile;
use crate::view_data::ViewData;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How long the Search field stays still before the Matches are looked for.
pub const SEARCH_DEBOUNCE: Duration = Duration::from_millis(100);

/// A Scan for the Matches under way; dropping it stops it.
pub struct SearchScan {
    cancel: Arc<AtomicBool>,
    /// Go to the current Match once it is done (Search, not a refresh).
    pub jump: bool,
}

impl Drop for SearchScan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// What a Search Scan reads on its worker.
pub struct SearchScanRun {
    cancel: Arc<AtomicBool>,
    texts: Arc<crate::view_data::ViewTexts>,
    rows: usize,
    around: usize,
    matcher: Arc<ScanMatcher>,
}

impl SearchScanRun {
    /// Rows the Scan reads.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Look for the Matches among every row: the rows around the one shown
    /// first, handing each step to `send`.
    pub fn run(self, send: &dyn Fn(Found)) {
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
        let end = scan_in_steps(&*self.texts, 0..self.rows, self.around, &*self.matcher, workers, &self.cancel, |f| send(f));
        if !self.cancel.load(Ordering::Acquire) {
            send(end);
        }
    }
}

/// What `State::search_scan_found` tells its caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchFound {
    /// A Scan of another generation: nothing changed.
    Stale,
    /// The rows moved while it ran: start the Scan again (same `jump`).
    Again { jump: bool },
    /// Matches so far were taken in; more come.
    Progress,
    /// The rows could not all be read: search here (`find_matches_now`),
    /// then go to the current Match if `jump`, and refresh the pane.
    Fallback { jump: bool },
    /// Done: refresh the pane, go to the current Match if `jump`, save.
    Done { jump: bool },
}

/// Find the Matches of `search` among every row now, reading the rows'
/// texts as a Scan does (from the files that are read through their Line
/// Index), on every core.
pub fn find_matches_now(search: &mut SearchState, view: &ViewData, parsed: &HashMap<String, ParsedFile>) {
    let texts = view.texts(parsed);
    let rows = texts.len();
    search.update_matches_with(|matcher| {
        let matcher = matcher.clone();
        let find = move |first: usize, lines: &[&str]| -> Vec<u32> {
            lines.iter().enumerate().filter(|(_, l)| matcher.is_match(l)).map(|(i, _)| (first + i) as u32).collect()
        };
        scan_all(&texts, 0..rows, &find).lines.into_iter().map(|r| r as usize).collect()
    });
}

/// Whether some file of the view is read through its Line Index: the
/// Matches are then found by a Scan.
pub fn reads_from_disk(view: &ViewData, parsed: &HashMap<String, ParsedFile>) -> bool {
    view.files.iter().any(|f| parsed.get(&*f.file_id).is_some_and(|p| p.indexed.is_some()))
}

impl<P> State<P> {
    /// A scan under way is not needed any more: it stops, and what it would
    /// find is dropped.
    pub fn supersede_search_scan(&mut self, search: &mut SearchState) {
        self.search_generation += 1;
        self.search_scan = None;
        search.scanning = None;
    }

    /// Whether a Scan is looking for the Matches.
    pub fn search_scanning(&self) -> bool {
        self.search_scan.is_some()
    }

    /// Look for the Matches among every row with a Scan: on worker threads,
    /// the rows around the one shown first (`around`). `None` when
    /// `generation` is no longer the newest or there is nothing to look
    /// for. Run the result on a worker and feed its steps to
    /// `search_scan_found`.
    pub fn start_search_scan(
        &mut self,
        search: &mut SearchState,
        view: &ViewData,
        parsed: &HashMap<String, ParsedFile>,
        generation: u64,
        jump: bool,
        around: usize,
    ) -> Option<SearchScanRun> {
        if generation != self.search_generation {
            return None;
        }
        let matcher = search.matcher.clone()?;
        let texts = Arc::new(view.texts(parsed));
        let rows = texts.len();
        let matcher: Arc<ScanMatcher> = Arc::new(move |first: usize, lines: &[&str]| {
            lines.iter().enumerate().filter(|(_, l)| matcher.is_match(l)).map(|(i, _)| (first + i) as u32).collect()
        });
        let cancel = Arc::new(AtomicBool::new(false));
        self.search_scan = Some(SearchScan { cancel: cancel.clone(), jump });
        search.scanning = Some((0, rows));
        Some(SearchScanRun { cancel, texts, rows, around, matcher })
    }

    /// What the Scan of `generation` found so far. `epoch` is the rows'
    /// epoch it started on, `current_epoch` the one now; `rows` how many rows
    /// it read.
    #[allow(clippy::too_many_arguments)]
    pub fn search_scan_found(
        &mut self,
        search: &mut SearchState,
        view: &ViewData,
        parsed: &HashMap<String, ParsedFile>,
        generation: u64,
        epoch: u64,
        current_epoch: u64,
        rows: usize,
        found: Found,
    ) -> SearchFound {
        if generation != self.search_generation {
            return SearchFound::Stale;
        }
        if epoch != current_epoch {
            // Rows left or moved while it ran: look again.
            let jump = self.search_scan.take().is_some_and(|s| s.jump);
            return SearchFound::Again { jump };
        }
        let matches: Vec<usize> = found.lines.iter().map(|&r| r as usize).collect();
        if !found.done {
            search.scanning = Some((found.scanned, found.total));
            if found.error.is_none() {
                search.matched_rows = Arc::new(matches);
                if search.current_match_idx >= search.matched_rows.len() {
                    search.current_match_idx = 0;
                }
                return SearchFound::Progress;
            }
            // The rows could not all be read: they are searched here.
            let jump = self.search_scan.take().is_some_and(|s| s.jump);
            search.scanning = None;
            find_matches_now(search, view, parsed);
            return SearchFound::Fallback { jump };
        }
        let jump = self.search_scan.take().is_some_and(|s| s.jump);
        search.scanning = None;
        // Rows that arrived after the Scan started are searched here.
        search.set_scanned_matches(matches, &view.bind(parsed), rows);
        SearchFound::Done { jump }
    }

    // ── Recent Search Expressions ───────────────────────────────────────

    /// Remember the expression in the Search field when it parses; while the
    /// user goes on typing it, it replaces the one recorded at the last
    /// pause. `history` is the active Project's, if there is one. False
    /// when the expression does not parse (nothing happens); true when the
    /// streak went on, whether or not there was a Project to record in.
    pub fn record_search_history(&mut self, search: &SearchState, history: Option<&mut SearchHistory>) -> bool {
        if search.matcher.is_none() || search.parse_error.is_some() {
            return false;
        }
        if let Some(history) = history {
            history.record(&search.query, self.search_history_streak);
        }
        self.search_history_streak = true;
        true
    }

    /// Up (`older`) or down in the Search field: step through the Recent
    /// Search Expressions while the field is empty or already showing one.
    /// The text to show in the field, or `None` when the key was not taken.
    pub fn step_search_history(&mut self, history: &SearchHistory, query: &str, older: bool) -> Option<String> {
        let stepping = self.search_history_at.is_some();
        if !stepping && !query.is_empty() {
            return None;
        }
        let at = self.search_history_at.as_ref().map(|(i, _)| *i);
        let typed = self.search_history_at.as_ref().map_or_else(|| query.to_string(), |(_, t)| t.clone());
        let next = history.step(at, older);
        let text = match next {
            Some(i) => history.items[i].clone(),
            None if stepping => typed.clone(),
            None => return None,
        };
        self.search_history_at = next.map(|i| (i, typed));
        Some(text)
    }

    /// Escape while stepping through Recent Search Expressions: the text to
    /// go back to (what was typed), or `None` when it was not stepping.
    pub fn leave_search_history(&mut self) -> Option<String> {
        self.search_history_at.take().map(|(_, typed)| typed)
    }

    /// A Recent Search Expression was picked from the list: stepping ends.
    pub fn pick_search_history(&mut self) {
        self.search_history_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debounce_is_a_tenth_of_a_second() {
        assert_eq!(SEARCH_DEBOUNCE, Duration::from_millis(100));
    }
}
