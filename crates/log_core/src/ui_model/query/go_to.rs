//! The Go to bar above the view (Go to Line). Moved from
//! `log_gpui::app::go_to`.
//!
//! Enter makes the typed line the current line of the open Focus Tab, as a
//! Search jump does; Escape closes the bar without moving. Nothing else
//! changes: Search, Filter and Time Range stay as they are, and the bar's
//! text is not remembered. The text field itself is the shell's; the model
//! gets its text with each command.

use super::State;
use crate::count::format_count;
use crate::focus::LineRef;
use crate::go_to::{self, GoToError};

/// The Go to bar while it is open.
#[derive(Debug, Clone, Default)]
pub struct GoToState {
    /// Why the last Enter did not jump, and the text it was pressed on.
    pub error: Option<(GoToError, String)>,
    /// The file a line number is read in, as found when the bar opened.
    pub file: Option<LineFile>,
}

/// Where a Go to lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoToTarget {
    /// A line of a file, possibly past its end.
    Line(LineFile, go_to::LineTarget),
    /// The row a time lands on.
    Row(LineRef),
}

/// The file Go to Line counts lines in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineFile {
    pub file_id: String,
    pub name: String,
    pub generation: u32,
    pub line_count: usize,
}

/// What Go to reads of the open view (the rows, the Raw sections, the
/// current line): the model implements it over its state, a test over a
/// fixture.
pub trait GoToSource {
    /// The files Go to Line knows by name: `(file id, display name)`.
    fn file_names(&self) -> Vec<(String, String)>;
    /// The file `file_id` (else the current line's, else the first of the
    /// view) for a Go to Line.
    fn line_file(&self, file_id: Option<&str>) -> Option<LineFile>;
    /// The rows of the first and the last time in the view.
    fn timed_span(&self) -> Option<(usize, usize)>;
    /// The time of a row.
    fn own_time(&self, row: usize) -> Option<f64>;
    /// The row selected in the view, if any.
    fn selected_row(&self) -> Option<usize>;
    /// The first row at or after `at` (times ascend in a Log Space, not
    /// always in a File View).
    fn first_row_at(&self, at: f64) -> Option<usize>;
    /// The line the row shows.
    fn line_ref_of_entry(&self, row: usize) -> Option<LineRef>;
}

/// Where the typed text lands: `file:line` in that file, a line number in
/// the file `line_file(None)` finds, else a time.
pub fn go_to_target(src: &impl GoToSource, text: &str) -> Result<GoToTarget, GoToError> {
    let files = src.file_names();
    let names: Vec<&str> = files.iter().map(|(_, name)| name.as_str()).collect();
    if let Some((ix, line)) = go_to::split_file_line(text, &names) {
        let file = src.line_file(Some(&files[ix].0)).ok_or(GoToError::NoLines)?;
        let target = go_to::resolve_line(file.line_count, go_to::parse_line(line)?)?;
        return Ok(GoToTarget::Line(file, target));
    }
    // Read again: a live file may have grown since the bar opened.
    let file = src.line_file(None).ok_or(GoToError::NoLines)?;
    match go_to::parse_line(text) {
        Ok(n) => return Ok(GoToTarget::Line(file.clone(), go_to::resolve_line(file.line_count, n)?)),
        Err(GoToError::NotALineNumber) => {}
        Err(e) => return Err(e),
    }
    let (first, last) = src.timed_span().ok_or(GoToError::NotALineNumber)?;
    let time_of = |row: usize| src.own_time(row).unwrap_or(0.0);
    let day_of = src.selected_row().and_then(|ix| src.own_time(ix)).unwrap_or(time_of(first));
    let at = go_to::parse_time(text, Some(day_of)).ok_or(GoToError::NotALineNumber)?;
    if at < time_of(first) || at > time_of(last) {
        return Err(GoToError::TimeOutside);
    }
    let ix = src.first_row_at(at).ok_or(GoToError::TimeOutside)?;
    src.line_ref_of_entry(ix).map(GoToTarget::Row).ok_or(GoToError::NoLines)
}

impl GoToState {
    /// The text beside the Go to field: the file and its lines, or why the
    /// last Enter did not jump. `span` is the time of the first and last
    /// timed row of the view, as shown, for a time outside it.
    pub fn hint(&self, span: Option<(String, String)>) -> String {
        match &self.error {
            Some((GoToError::TimeOutside, _)) => match span {
                Some((first, last)) => format!("Outside the view: {first} – {last}"),
                None => GoToError::TimeOutside.message().to_string(),
            },
            Some((error, _)) => error.message().to_string(),
            None => match &self.file {
                Some(f) if f.line_count > 0 => {
                    format!("{} · lines 1–{} · or a time", f.name, format_count(f.line_count))
                }
                Some(f) => format!("{} · no lines", f.name),
                None => "No file".into(),
            },
        }
    }

    /// The text of the field changed: the error goes once the text it was
    /// about is changed. Whether it went.
    pub fn text_changed(&mut self, text: &str) -> bool {
        if self.error.as_ref().is_some_and(|(_, at)| at != text) {
            self.error = None;
            return true;
        }
        false
    }
}

/// The note a Go to to a line past the end of its file leaves.
pub fn past_end_note(file: &LineFile) -> String {
    format!("{} has {} lines; went to the last one.", file.name, format_count(file.line_count))
}

impl<P> State<P> {
    /// Open the bar in Line mode on `file`; false when it was open (it
    /// keeps its error, learns the file, and the shell focuses and selects
    /// its text).
    pub fn open_go_to(&mut self, file: Option<LineFile>) -> bool {
        match self.go_to.as_mut() {
            Some(state) => {
                state.file = file;
                false
            }
            None => {
                self.go_to = Some(GoToState { error: None, file });
                true
            }
        }
    }

    /// Close the bar without moving; whether it was open.
    pub fn close_go_to(&mut self) -> bool {
        self.go_to.take().is_some()
    }

    /// Enter in the bar did not land: show why.
    pub fn go_to_failed(&mut self, error: GoToError, text: String) {
        if let Some(state) = self.go_to.as_mut() {
            state.error = Some((error, text));
        }
    }

    /// The text beside the Go to field; empty when the bar is closed.
    pub fn go_to_hint(&self, span: impl FnOnce() -> Option<(String, String)>) -> String {
        match &self.go_to {
            Some(state) => state.hint(if matches!(state.error, Some((GoToError::TimeOutside, _))) { span() } else { None }),
            None => String::new(),
        }
    }

    /// Drop the note a Go to left in `notice`, once the current line moves
    /// on. A notice from anything else stays.
    pub fn drop_go_to_notice(&mut self, notice: &mut Option<String>) {
        if let Some(note) = self.go_to_notice.take()
            && notice.as_ref() == Some(&note)
        {
            *notice = None;
        }
    }

    /// A Go to went past the end of its file: `notice` says so, and the
    /// model remembers the note to drop it later.
    pub fn go_to_past_end(&mut self, file: &LineFile, notice: &mut Option<String>) {
        let note = past_end_note(file);
        *notice = Some(note.clone());
        self.go_to_notice = Some(note);
    }
}
