//! A small model for the query tests: the group's `State` with the rows it
//! reads (one file, a Static Log Space view), the open tab's Search, and the
//! few things the other groups would answer (a Focus Pane refresh and a jump
//! are only counted). Its commands are the same sequences as `AppModel`'s
//! `QueryPort` (`log_gpui::app::model::query`); at the join step these tests
//! can point at `TestApp<AppModel>` instead.
#![allow(dead_code)]

use log_core::filter::FilterState;
use log_core::filter_index::ViewIndex;
use log_core::highlight::HighlightRule;
use log_core::index::scan::Found;
use log_core::search::SearchState;
use log_core::search_history::SearchHistory;
use log_core::space_view::{ParsedFile, build_space_view};
use log_core::ui_model::query::filter::{FilterFound, find_longest_row};
use log_core::ui_model::query::highlight::{PaintFound, Painted};
use log_core::ui_model::query::scan::spawn_stream;
use log_core::ui_model::query::search::{self as core_search, SEARCH_DEBOUNCE, SearchFound};
use log_core::ui_model::query::State;
use log_core::ui_model::testing::TestModel;
use log_core::ui_model::Cx;
use log_core::view_data::ViewData;
use log_core::workspace::log_space::{ImportSource, LogSpace, LogSpaceKind};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub struct Rig {
    pub q: State<()>,
    pub view: ViewData,
    pub parsed: HashMap<String, ParsedFile>,
    pub no_timestamp: HashSet<String>,
    pub space: Option<LogSpace>,
    pub search: SearchState,
    pub history: SearchHistory,
    pub rules: Vec<HighlightRule>,
    pub rows_epoch: u64,
    pub applied_rows: usize,
    pub longest_row: usize,
    pub notice: Option<String>,
    /// Entries the view went to, in order (`goto_entry`).
    pub jumped: Vec<usize>,
    /// How often the Focus Pane was refreshed.
    pub focus_refreshes: usize,
    pub session_saves: usize,
    /// Search Scans started.
    pub scans: usize,
    /// Filter changes applied (`apply_filter_change`).
    pub filter_changes: usize,
}

impl TestModel for Rig {
    fn open(_dir: &Path, _cx: &mut Cx<Self>) -> Self {
        Rig {
            q: State::new(FilterState::new(), ViewIndex::default()),
            view: ViewData::default(),
            parsed: HashMap::new(),
            no_timestamp: HashSet::new(),
            space: None,
            search: SearchState::default(),
            history: SearchHistory::default(),
            rules: Vec::new(),
            rows_epoch: 0,
            applied_rows: 0,
            longest_row: 0,
            notice: None,
            jumped: Vec::new(),
            focus_refreshes: 0,
            session_saves: 0,
            scans: 0,
            filter_changes: 0,
        }
    }

    fn create_log_space(&mut self, _name: &str, _kind: LogSpaceKind, _files: &[ImportSource], _cx: &mut Cx<Self>) {
        unimplemented!("the query tests load their file with Rig::load")
    }

    fn set_warm_tab_budget_mb(&mut self, _mb: usize) {}
}

impl Rig {
    /// Show the file at `path` (read through its Line Index when `indexed`,
    /// else held in memory) in a Static Log Space view, as opening it would.
    pub fn load(&mut self, path: &Path, indexed: bool, cx: &mut Cx<Self>) {
        self.load_files(&[path.to_path_buf()], indexed, cx);
    }

    /// Show these files, in this order, in one Static Log Space view.
    pub fn load_files(&mut self, paths: &[std::path::PathBuf], indexed: bool, cx: &mut Cx<Self>) {
        let ids: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let mut space = LogSpace::new("s".into(), "Test".into(), LogSpaceKind::Static);
        space.add_imported_files(&ids).unwrap();
        for path in paths {
            let parsed = if indexed {
                ParsedFile::from_path(path).unwrap()
            } else {
                ParsedFile::from_text(&std::fs::read_to_string(path).unwrap())
            };
            self.parsed.insert(path.to_string_lossy().into_owned(), parsed);
        }
        let built = build_space_view(&space, &self.parsed);
        self.view = built.view;
        self.q.filter_index = built.index;
        self.no_timestamp = built.no_timestamp_files.into_iter().collect();
        self.space = Some(space);
        self.apply_filters_and_refresh(cx);
    }

    pub fn write_file(dir: &Path, lines: &[String]) -> std::path::PathBuf {
        let path = dir.join("app.log");
        std::fs::write(&path, lines.join("\n")).unwrap();
        path
    }

    // ---- what the other groups would do

    fn refresh_focus(&mut self) {
        self.focus_refreshes += 1;
    }

    fn goto_entry(&mut self, entry: usize) {
        self.jumped.push(entry);
    }

    fn schedule_session_save(&mut self) {
        self.session_saves += 1;
    }

    // ---- Filter

    pub fn apply_filters_and_refresh(&mut self, cx: &mut Cx<Self>) {
        self.q.sync_view_index(&self.view, &self.parsed, self.space.as_ref(), &self.no_timestamp);
        self.rows_epoch += 1;
        self.supersede_search_scan();
        self.evaluate_filter_pass(cx);
        self.applied_rows = self.view.len();
        self.longest_row = find_longest_row(&self.view, &self.parsed);
        self.recompute_highlight_paints();
        self.start_paint_scan(cx);
        self.find_matches(false, cx);
        self.refresh_focus();
        self.schedule_session_save();
        cx.notify();
    }

    pub fn apply_filter_change(&mut self, cx: &mut Cx<Self>) {
        self.filter_changes += 1;
        self.evaluate_filter_pass(cx);
        self.refresh_focus();
        self.schedule_session_save();
        cx.notify();
    }

    fn evaluate_filter_pass(&mut self, cx: &mut Cx<Self>) {
        let Some(plan) = self.q.evaluate_filter_pass(&self.view, &self.parsed) else { return };
        let run = self.q.start_filter_scan(plan, &self.view, &self.parsed, 0);
        let generation = run.generation;
        spawn_stream(
            cx,
            move |send| run.run(send),
            move |m: &mut Rig, cx, found: Found| {
                match m.q.filter_scan_found(generation, found, &m.view, &m.parsed) {
                    FilterFound::Stale => {}
                    FilterFound::Failed | FilterFound::Progress | FilterFound::Done => {
                        m.refresh_focus();
                        cx.notify();
                    }
                }
            },
        );
    }

    /// The From/To inputs changed as the user types: the Filter follows once
    /// the typing pauses, and only when the bounds can be read and are new.
    pub fn on_time_inputs_typed(&mut self, from: &str, to: &str, cx: &mut Cx<Self>) {
        use log_core::ui_model::query::Typed;
        let Typed::Changed(generation) = self.q.typed_time_range(from, to, &self.view) else { return };
        let (from, to) = (from.to_string(), to.to_string());
        cx.after(SEARCH_DEBOUNCE, move |m: &mut Rig, cx| {
            if m.q.time_range_generation == generation && m.q.set_time_inputs(&from, &to) {
                m.apply_filter_change(cx);
            }
        })
        .detach();
    }

    // ---- Highlight

    pub fn recompute_highlight_paints(&mut self) {
        self.q.recompute_highlight_paints(&self.rules, &self.view, &self.parsed, 0);
    }

    pub fn start_paint_scan(&mut self, cx: &mut Cx<Self>) {
        let epoch = self.rows_epoch;
        let Some(run) = self.q.start_paint_scan(&self.view, &self.parsed, 0) else { return };
        let generation = run.generation;
        spawn_stream(
            cx,
            move |send| run.run(send),
            move |m: &mut Rig, cx, painted: Result<Painted, String>| {
                match m.q.paint_scan_found(generation, epoch, m.rows_epoch, painted) {
                    PaintFound::Stale => {}
                    PaintFound::Again => {
                        m.recompute_highlight_paints();
                        m.start_paint_scan(cx);
                    }
                    PaintFound::Progress | PaintFound::Done => cx.notify(),
                }
            },
        );
    }

    /// Rules changed: paint again, as the rule commands do.
    pub fn rules_changed(&mut self, cx: &mut Cx<Self>) {
        self.recompute_highlight_paints();
        self.start_paint_scan(cx);
        self.schedule_session_save();
        cx.notify();
    }

    // ---- Search

    pub fn supersede_search_scan(&mut self) {
        self.q.supersede_search_scan(&mut self.search);
    }

    pub fn find_matches(&mut self, jump: bool, cx: &mut Cx<Self>) {
        let on_disk = core_search::reads_from_disk(&self.view, &self.parsed);
        if self.search.reparse() {
            self.search.current_match_idx = 0;
        }
        self.search.pending = false;
        if !on_disk || self.search.matcher.is_none() {
            core_search::find_matches_now(&mut self.search, &self.view, &self.parsed);
            if jump && let Some(entry) = self.search.current_match_pos() {
                self.goto_entry(entry);
            }
            return;
        }
        self.supersede_search_scan();
        let generation = self.q.search_generation;
        self.start_search_scan(generation, jump, cx);
    }

    fn start_search_scan(&mut self, generation: u64, jump: bool, cx: &mut Cx<Self>) {
        let epoch = self.rows_epoch;
        let Some(run) = self.q.start_search_scan(&mut self.search, &self.view, &self.parsed, generation, jump, 0) else { return };
        let rows = run.rows();
        self.scans += 1;
        spawn_stream(
            cx,
            move |send| run.run(send),
            move |m: &mut Rig, cx, found: Found| {
                let outcome = m.q.search_scan_found(&mut m.search, &m.view, &m.parsed, generation, epoch, m.rows_epoch, rows, found);
                match outcome {
                    SearchFound::Stale => {}
                    SearchFound::Again { jump } => m.start_search_scan(generation, jump, cx),
                    SearchFound::Progress => cx.notify(),
                    SearchFound::Fallback { jump } | SearchFound::Done { jump } => {
                        m.refresh_focus();
                        if jump && let Some(entry) = m.search.current_match_pos() {
                            m.goto_entry(entry);
                        }
                        cx.notify();
                    }
                }
            },
        );
    }

    pub fn run_search(&mut self, cx: &mut Cx<Self>) {
        self.supersede_search_scan();
        self.find_matches(true, cx);
        self.refresh_focus();
        self.schedule_session_save();
        cx.notify();
    }

    /// The text of the Search field changed, as the user types.
    pub fn search_text_changed(&mut self, cx: &mut Cx<Self>) {
        if !self.search.reparse() && self.search.parse_error.is_some() {
            cx.notify();
            return;
        }
        if self.search.matcher.is_none() {
            return self.run_search(cx);
        }
        self.search.pending = true;
        self.supersede_search_scan();
        let generation = self.q.search_generation;
        cx.after(SEARCH_DEBOUNCE, move |m: &mut Rig, cx| {
            if generation == m.q.search_generation {
                m.record_search_history();
            }
            m.start_search_scan(generation, true, cx);
        })
        .detach();
        cx.notify();
    }

    pub fn trigger_search_query(&mut self, q: &str, cx: &mut Cx<Self>) {
        self.search.query = q.to_string();
        self.search.is_open = true;
        self.run_search(cx);
    }

    /// Type `text` in the Search field, as the user would.
    pub fn type_search_query(&mut self, text: &str, cx: &mut Cx<Self>) {
        self.search.query = text.to_string();
        self.search.is_open = true;
        self.search_text_changed(cx);
    }

    pub fn record_search_history(&mut self) {
        let search = self.search.clone();
        if self.q.record_search_history(&search, Some(&mut self.history)) {
            self.schedule_session_save();
        }
    }

    /// Up or down in the Search field.
    pub fn step_search_history(&mut self, older: bool, cx: &mut Cx<Self>) -> bool {
        let query = self.search.query.clone();
        let Some(text) = self.q.step_search_history(&self.history, &query, older) else { return false };
        self.show_search_text(&text, cx);
        true
    }

    pub fn leave_search_history(&mut self, cx: &mut Cx<Self>) -> bool {
        let Some(typed) = self.q.leave_search_history() else { return false };
        self.show_search_text(&typed, cx);
        true
    }

    pub fn pick_search_history(&mut self, expression: &str, cx: &mut Cx<Self>) {
        self.q.pick_search_history();
        self.show_search_text(expression, cx);
    }

    fn show_search_text(&mut self, text: &str, cx: &mut Cx<Self>) {
        self.search.query = text.to_string();
        self.search.is_open = !text.trim().is_empty();
        self.search_text_changed(cx);
    }
}

/// `n` lines, some about a timeout, some followed by a stack line.
pub fn timeout_lines(n: usize, stack: bool) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..n {
        let what = if i % 7 == 0 { "request timeout" } else { "request done" };
        out.push(format!("2026-09-05 10:00:{:02} [INFO] [API] {what} {i}", i % 60));
        if stack && i % 5 == 0 {
            out.push(format!("    at handler {i}"));
        }
    }
    out
}
