//! Focus Find and its Recent Find expressions: the field remembers what was
//! found, and Up/Down in an empty field step through it. Moved from
//! `log_gpui/tests/find_history_test.rs` and the Focus Find part of
//! `focus_pane_notice_test.rs` (task 3.6). The model drives `State` the way
//! `AppModel` does: type, wait for the pause, record in the Project.

use log_core::search_history::SearchHistory;
use log_core::ui_model::focus::{FindEdit, State};

const ROWS: [&str; 3] = ["request ok", "db timeout", "cache miss"];

/// A pane that lists `ROWS`, with `State` and the Project's history.
struct Pane {
    state: State,
    history: SearchHistory,
}

impl Pane {
    fn new() -> Self {
        Self { state: State::new(), history: SearchHistory::default() }
    }

    /// What `AppModel::flush_focus_find` does with the state.
    fn flush(&mut self) {
        let Some(reset) = self.state.take_pending_find() else { return };
        if let Some((query, streak)) = self.state.find_history_to_record() {
            self.history.record(&query, streak);
        }
        self.state.focus.find_mut().compute_hits_with(ROWS.len(), |i| ROWS[i], reset);
    }

    /// Type `text` and let the typing pause (`find` of the GPUI test).
    fn type_and_pause(&mut self, text: &str) {
        match self.state.focus_find_typed(text) {
            FindEdit::FindNow => {}
            FindEdit::FindAfterPause { generation } => assert!(self.state.find_debounce_due(generation)),
        }
        self.flush();
    }

    /// `AppModel::show_find_text`: the text goes in the field and is found now.
    fn show(&mut self, text: &str) {
        self.state.focus_find_dirty = true;
        self.state.apply_focus_find_text(text);
        self.flush();
    }

    fn step(&mut self, older: bool) -> bool {
        match self.state.step_find_history(&self.history, older) {
            Some(text) => {
                self.show(&text);
                true
            }
            None => false,
        }
    }

    fn query(&self) -> &str {
        &self.state.focus.find().query
    }

    fn items(&self) -> &[String] {
        &self.history.items
    }
}

#[test]
fn a_pause_records_the_find_and_typing_on_replaces_it() {
    let mut p = Pane::new();
    p.type_and_pause("db");
    assert_eq!(p.items(), ["db"]);
    p.type_and_pause("db timeout");
    assert_eq!(p.items(), ["db timeout"], "one typing leaves one entry");
    p.type_and_pause("");
    p.type_and_pause("cache");
    assert_eq!(p.items(), ["cache", "db timeout"]);
}

#[test]
fn up_in_an_empty_field_steps_back_and_down_returns() {
    let mut p = Pane::new();
    p.type_and_pause("db");
    p.type_and_pause("");
    p.type_and_pause("cache");
    p.type_and_pause("");

    assert!(p.step(true));
    assert_eq!(p.query(), "cache");
    assert!(p.step(true));
    assert_eq!(p.query(), "db");
    assert!(p.step(false));
    assert_eq!(p.query(), "cache");
    assert!(p.step(false));
    assert_eq!(p.query(), "", "back at what was typed");
    assert_eq!(p.items(), ["cache", "db"], "stepping records nothing new");
}

#[test]
fn up_in_a_field_with_text_is_not_taken() {
    let mut p = Pane::new();
    p.type_and_pause("db");
    assert!(!p.step(true));
    assert_eq!(p.query(), "db");
}

#[test]
fn escape_while_stepping_goes_back_to_what_was_typed() {
    let mut p = Pane::new();
    p.type_and_pause("db");
    p.type_and_pause("");
    assert!(p.step(true));
    assert_eq!(p.query(), "db");
    let typed = p.state.leave_find_history().expect("it was stepping");
    p.show(&typed);
    assert_eq!(p.query(), "");
    assert_eq!(p.state.leave_find_history(), None, "not stepping any more");
}

#[test]
fn forgetting_and_picking() {
    let mut p = Pane::new();
    p.type_and_pause("db");
    p.type_and_pause("");
    p.type_and_pause("cache");
    p.history.remove("cache");
    assert_eq!(p.items(), ["db"]);
    p.state.pick_find_history();
    p.show("db");
    assert_eq!(p.query(), "db");
    assert_eq!(p.state.focus.find().label(), "1/1");
}

#[test]
fn focus_find_with_no_hits_says_no_matches() {
    let mut p = Pane::new();
    assert_eq!(p.state.focus.find().label(), "–");
    p.type_and_pause("nothing-here");
    assert_eq!(p.state.focus.find().label(), "No matches");
    p.type_and_pause("cache");
    assert_eq!(p.state.focus.find().label(), "1/1");
}

#[test]
fn only_the_last_edit_of_a_burst_finds_its_hits() {
    let mut s = State::new();
    let first = match s.focus_find_typed("d") {
        FindEdit::FindAfterPause { generation } => generation,
        other => panic!("{other:?}"),
    };
    let second = match s.focus_find_typed("db") {
        FindEdit::FindAfterPause { generation } => generation,
        other => panic!("{other:?}"),
    };
    assert!(!s.find_debounce_due(first), "a newer edit supersedes the first pause");
    assert!(s.find_debounce_due(second));
    // The hits are claimed once, whoever asks first.
    assert!(s.take_pending_find().is_some());
    assert!(s.take_pending_find().is_none());
}

#[test]
fn a_blank_field_finds_at_once_and_forgets_the_streak() {
    let mut s = State::new();
    s.find_history_streak = true;
    assert_eq!(s.focus_find_typed("   "), FindEdit::FindNow);
    assert!(!s.find_history_streak);
}

#[test]
fn an_expression_that_does_not_parse_is_not_remembered() {
    let mut s = State::new();
    // An unbalanced bracket: parse error, so nothing to remember.
    s.focus_find_typed("db &&");
    assert!(s.focus.find().parse_error.is_some() || !s.focus.find().is_active());
    assert_eq!(s.find_history_to_record(), None);
}
