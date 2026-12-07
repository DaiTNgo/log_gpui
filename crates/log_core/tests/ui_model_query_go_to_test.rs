//! Go to Line on the view-model: the typed line becomes the current line
//! and nothing the user was looking for changes. Migrated from
//! `log_gpui/tests/go_to_test.rs`; the fixture stands in for the open view.
#![cfg(feature = "testing")]

use log_core::filter::FilterState;
use log_core::filter_index::ViewIndex;
use log_core::focus::LineRef;
use log_core::parser::text::read_timestamp;
use log_core::ui_model::query::go_to::{GoToSource, GoToTarget, LineFile, go_to_target};
use log_core::ui_model::query::State;

/// One file (or two) of `(time, line number)` rows, as the open view shows.
struct Fixture {
    files: Vec<(String, Vec<Option<f64>>)>,
    q: State<()>,
    current: Option<LineRef>,
    notice: Option<String>,
}

fn sample_lines(n: usize) -> Vec<Option<f64>> {
    vec![None; n]
}

/// 30 lines two minutes apart from 2026-10-20 10:00:00.
fn timed_lines() -> Vec<Option<f64>> {
    (0..30)
        .map(|i| read_timestamp(&format!("2026-10-20 10:{:02}:00", i * 2)))
        .collect()
}

impl Fixture {
    fn new(files: Vec<(&str, Vec<Option<f64>>)>) -> Self {
        Self {
            files: files.into_iter().map(|(n, l)| (n.to_string(), l)).collect(),
            q: State::new(FilterState::new(), ViewIndex::default()),
            current: None,
            notice: None,
        }
    }

    fn one(lines: Vec<Option<f64>>) -> Self {
        Self::new(vec![("a.log", lines)])
    }

    fn rows(&self) -> Vec<(usize, usize)> {
        self.files
            .iter()
            .enumerate()
            .flat_map(|(f, (_, lines))| (0..lines.len()).map(move |l| (f, l)))
            .collect()
    }

    fn open(&mut self) {
        let file = self.line_file(None);
        self.q.open_go_to(file);
    }

    /// `cmd-l`, type `text`, Enter.
    fn go_to_line(&mut self, text: &str) {
        self.open();
        self.commit(text);
    }

    fn commit(&mut self, text: &str) {
        match go_to_target(&*self, text) {
            Ok(GoToTarget::Line(file, target)) => {
                self.q.close_go_to();
                let line = LineRef { file_id: file.file_id.as_str().into(), line: target.line, generation: file.generation };
                self.set_current(line);
                if target.past_end {
                    self.q.go_to_past_end(&file, &mut self.notice);
                }
            }
            Ok(GoToTarget::Row(line)) => {
                self.q.close_go_to();
                self.set_current(line);
            }
            Err(e) => self.q.go_to_failed(e, text.to_string()),
        }
    }

    fn set_current(&mut self, line: LineRef) {
        self.current = Some(line);
        self.q.drop_go_to_notice(&mut self.notice);
    }

    fn bar_open(&self) -> bool {
        self.q.go_to.is_some()
    }

    fn line(&self) -> Option<usize> {
        self.current.as_ref().map(|l| l.line)
    }
}

impl GoToSource for Fixture {
    fn file_names(&self) -> Vec<(String, String)> {
        self.files.iter().map(|(n, _)| (n.clone(), n.clone())).collect()
    }

    fn line_file(&self, file_id: Option<&str>) -> Option<LineFile> {
        let (name, lines) = match file_id {
            Some(id) => self.files.iter().find(|(n, _)| n == id)?,
            None => self
                .current
                .as_ref()
                .and_then(|c| self.files.iter().find(|(n, _)| **n == *c.file_id))
                .or(self.files.first())?,
        };
        Some(LineFile { file_id: name.clone(), name: name.clone(), generation: 0, line_count: lines.len() })
    }

    fn timed_span(&self) -> Option<(usize, usize)> {
        let rows = self.rows();
        let timed = |r: &usize| self.own_time(*r).is_some();
        Some(((0..rows.len()).find(timed)?, (0..rows.len()).rev().find(timed)?))
    }

    fn own_time(&self, row: usize) -> Option<f64> {
        let (f, l) = *self.rows().get(row)?;
        self.files[f].1[l]
    }

    fn selected_row(&self) -> Option<usize> {
        None
    }

    fn first_row_at(&self, at: f64) -> Option<usize> {
        (0..self.rows().len()).find(|r| self.own_time(*r).is_some_and(|t| t >= at))
    }

    fn line_ref_of_entry(&self, row: usize) -> Option<LineRef> {
        let (f, l) = *self.rows().get(row)?;
        Some(LineRef { file_id: self.files[f].0.as_str().into(), line: l + 1, generation: 0 })
    }
}

#[test]
fn enter_lands_on_the_typed_line() {
    let mut app = Fixture::one(sample_lines(20));
    app.go_to_line("12");
    assert!(!app.bar_open(), "the bar closes after the jump");
    assert_eq!(app.line(), Some(12));
    assert!(app.notice.is_none());
}

#[test]
fn past_the_end_lands_on_the_last_line_with_a_note() {
    let mut app = Fixture::one(sample_lines(20));
    app.go_to_line("500");
    assert_eq!(app.line(), Some(20));
    let notice = app.notice.clone().expect("a note says the file is shorter");
    assert!(notice.contains("20 lines"), "{notice}");
}

#[test]
fn invalid_text_keeps_the_bar_open_and_does_not_move() {
    let mut app = Fixture::one(sample_lines(20));
    app.go_to_line("4");
    app.go_to_line("abc");
    assert!(app.bar_open(), "the bar stays open to fix the text");
    assert!(app.q.go_to.as_ref().unwrap().error.is_some());
    assert_eq!(app.line(), Some(4));
}

#[test]
fn the_error_goes_once_the_text_is_changed() {
    let mut app = Fixture::one(sample_lines(20));
    app.go_to_line("abc");
    let go_to = app.q.go_to.as_mut().unwrap();
    assert!(!go_to.text_changed("abc"));
    assert!(go_to.text_changed("ab"));
    assert!(go_to.error.is_none());
}

#[test]
fn escape_closes_without_moving() {
    let mut app = Fixture::one(sample_lines(20));
    app.go_to_line("4");
    app.open();
    assert!(app.bar_open());
    assert!(app.q.close_go_to());
    assert!(!app.bar_open());
    assert_eq!(app.line(), Some(4));
    app.open();
    assert!(app.bar_open(), "the bar opens again after Escape");
}

#[test]
fn a_jump_leaves_search_and_filter_alone() {
    let mut app = Fixture::one(sample_lines(20));
    let before = (app.q.filter_state.clone(), app.q.go_to.is_some());
    app.go_to_line("9");
    assert_eq!(app.line(), Some(9));
    assert_eq!(app.q.filter_state, before.0);
}

#[test]
fn the_past_end_note_goes_with_the_next_jump() {
    let mut app = Fixture::one(sample_lines(1500));
    app.go_to_line("99999");
    let notice = app.notice.clone().expect("a note says the file is shorter");
    assert!(notice.contains("1,500 lines"), "the count is grouped like the status bar: {notice}");
    app.go_to_line("3");
    assert!(app.notice.is_none(), "the old note is dropped");
}

#[test]
fn a_jump_keeps_a_notice_it_did_not_leave() {
    let mut app = Fixture::one(sample_lines(20));
    app.notice = Some("Open in full: stopped".into());
    app.go_to_line("5");
    assert_eq!(app.notice.as_deref(), Some("Open in full: stopped"));
}

#[test]
fn a_time_lands_on_the_first_row_at_or_after_it() {
    let mut app = Fixture::one(timed_lines());
    app.go_to_line("10:05");
    assert!(!app.bar_open());
    // 10:06 is line 4.
    assert_eq!(app.line(), Some(4));
}

#[test]
fn a_full_date_and_time_lands_too() {
    let mut app = Fixture::one(timed_lines());
    app.go_to_line("2026-10-20 10:20:00");
    assert_eq!(app.line(), Some(11));
}

#[test]
fn a_time_outside_the_view_says_what_it_spans() {
    let mut app = Fixture::one(timed_lines());
    app.go_to_line("11:30");
    assert!(app.bar_open(), "the bar stays open");
    let hint = app.q.go_to_hint(|| Some(("2026-10-20 10:00:00".into(), "2026-10-20 10:58:00".into())));
    assert_eq!(hint, "Outside the view: 2026-10-20 10:00:00 – 2026-10-20 10:58:00");
}

#[test]
fn the_hint_names_the_file_and_its_lines() {
    let mut app = Fixture::one(sample_lines(1500));
    app.open();
    assert_eq!(app.q.go_to_hint(|| None), "a.log · lines 1–1,500 · or a time");
}

#[test]
fn file_and_line_picks_the_file() {
    let mut app = Fixture::new(vec![("a.log", sample_lines(9)), ("b.log", sample_lines(9))]);
    app.go_to_line("b.log:5");
    let line = app.current.clone().expect("a current line");
    assert_eq!(line.line, 5);
    assert_eq!(&*line.file_id, "b.log");
}
