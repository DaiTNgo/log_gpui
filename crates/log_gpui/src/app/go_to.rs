//! Logic and UI: the Go to bar above the view (Go to Line).
//!
//! Enter makes the typed line the current line of the open Focus Tab, as a
//! Search jump does; Escape closes the bar without moving. Nothing else
//! changes: Search, Filter and Time Range stay as they are, and the bar's
//! text is not remembered. The bar's state, how a text is read and the hint
//! are `log_core::ui_model::query::go_to`; the input and the bar are here.

use super::AppView;
use super::focus::Origin;
use crate::focus::LineRef;
use crate::workspace::working_set::ViewMode;
use gpui::{
    AppContext as _, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex};
use gpui_kit::assets::IconName;
use log_core::ui_model::query::go_to::{GoToSource, GoToTarget, go_to_target};
use std::sync::Arc;

pub use log_core::ui_model::query::go_to::{GoToState, LineFile};

/// What Go to reads of the open view, over the app's state.
struct ViewSource<'a>(&'a AppView);

impl GoToSource for ViewSource<'_> {
    fn file_names(&self) -> Vec<(String, String)> {
        self.0.raw_sections().iter().map(|s| (s.file_id.clone(), s.display_name.clone())).collect()
    }

    fn line_file(&self, file_id: Option<&str>) -> Option<LineFile> {
        self.0.line_file(file_id)
    }

    fn timed_span(&self) -> Option<(usize, usize)> {
        self.0.timed_span()
    }

    fn own_time(&self, row: usize) -> Option<f64> {
        self.0.rows().own_time(row)
    }

    fn selected_row(&self) -> Option<usize> {
        self.0.model.view.selected_row_pos.and_then(|pos| self.0.row_at(pos))
    }

    fn first_row_at(&self, at: f64) -> Option<usize> {
        crate::time_histogram::first_row_at(&self.0.model.query.filter_index.read(&self.0.model.workspace.view.rows), at, self.0.view_times_ascend())
    }

    fn line_ref_of_entry(&self, row: usize) -> Option<LineRef> {
        self.0.line_ref_of_entry(row)
    }
}

impl AppView {
    /// Open the Go to bar in Line mode, or focus it again when it is open.
    pub fn open_go_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active_tab_is_log_file() || self.empty_canvas().is_some() {
            return;
        }
        let file = self.go_to_line_file();
        if !self.model.query.open_go_to(file) {
            if let Some((input, _)) = &self.filter_ui.go_to_input {
                input.update(cx, |input, cx| {
                    input.focus(window, cx);
                    input.select_all(window, cx);
                });
            }
            cx.notify();
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Line, file:line or time"));
        input.update(cx, |input, cx| input.focus(window, cx));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, input, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.commit_go_to(window, cx),
                InputEvent::Change => {
                    // The error goes once the text it was about is changed.
                    let text = input.read(cx).value().to_string();
                    let Some(state) = this.model.query.go_to.as_mut() else { return };
                    if state.text_changed(&text) {
                        cx.notify();
                    }
                }
                _ => {}
            },
        );
        self.filter_ui.go_to_input = Some((input, subscription));
        cx.notify();
    }

    /// Close the bar without moving; the keyboard goes back to the view.
    pub fn close_go_to(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.query.close_go_to() {
            self.filter_ui.go_to_input = None;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    /// Jump to the typed line, `file:line`, or the first row at or after a
    /// typed time. The bar stays open with an error when the text is none of
    /// them, or the time is outside the view.
    pub fn commit_go_to(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((input, _)) = &self.filter_ui.go_to_input else { return };
        if self.model.query.go_to.is_none() {
            return;
        }
        let text = input.read(cx).value().to_string();
        match go_to_target(&ViewSource(self), &text) {
            Ok(GoToTarget::Line(file, target)) => {
                self.close_go_to(window, cx);
                let line = LineRef {
                    file_id: Arc::from(file.file_id.as_str()),
                    line: target.line,
                    generation: file.generation,
                };
                // Moving the current line drops the note of an earlier Go to.
                self.set_current_line(line, Origin::Jump, cx);
                if target.past_end {
                    let m = &mut self.model;
                    m.query.go_to_past_end(&file, &mut m.workspace.notice);
                }
            }
            Ok(GoToTarget::Row(line)) => {
                self.close_go_to(window, cx);
                self.set_current_line(line, Origin::Jump, cx);
            }
            Err(error) => {
                self.model.query.go_to_failed(error, text);
                cx.notify();
            }
        }
    }

    /// Whether the rows' times ascend (no time last): a Log Space's are
    /// merged by time, a File View's may go back.
    pub(crate) fn view_times_ascend(&self) -> bool {
        matches!(self.active_target(), Some(crate::workspace::working_set::TabTarget::LogSpace { .. }))
    }

    /// The rows of the first and the last time in the view.
    fn timed_span(&self) -> Option<(usize, usize)> {
        let rows = self.rows();
        let timed = |r: &usize| rows.has_time(*r);
        let first = (0..rows.len()).find(timed)?;
        let last = (0..rows.len()).rev().find(timed)?;
        Some((first, last))
    }

    /// The text beside the Go to field: the file and its lines, or why the
    /// last Enter did not jump (with the view's time span for a time outside it).
    pub fn go_to_hint(&self) -> String {
        self.model.query.go_to_hint(|| {
            let (first, last) = self.timed_span()?;
            let time = |row: usize| self.rows().get(row).map_or(String::new(), |e| e.time_str().to_string());
            Some((time(first), time(last)))
        })
    }

    /// Drop the note a Go to left, once the current line moves on. A notice
    /// from anything else stays.
    pub(super) fn drop_go_to_notice(&mut self) {
        let m = &mut self.model;
        m.query.drop_go_to_notice(&mut m.workspace.notice);
    }

    /// The file a typed line number is read in: the current line's file,
    /// else the first file of the view. Its Generation is the current
    /// line's when it is in that file, else the newest one read.
    pub fn go_to_line_file(&self) -> Option<LineFile> {
        self.line_file(None)
    }

    /// The file `file_id` (else the current line's, else the first of the
    /// view) for a Go to Line.
    fn line_file(&self, file_id: Option<&str>) -> Option<LineFile> {
        let sections = self.raw_sections();
        let current = self.current_line();
        let section = match file_id {
            Some(id) => sections.iter().find(|s| s.file_id == id)?,
            None => current
                .as_ref()
                .and_then(|c| sections.iter().find(|s| *s.file_id == *c.file_id))
                .or(sections.first())?,
        };
        let rows = self.rows();
        // The numbers and Generations of the file's lines in the view.
        let lines = || {
            let file = self.model.workspace.view.file_index(&section.file_id).and_then(|f| rows.file(f));
            let len = file.map_or(0, |f| f.len());
            (0..len).filter_map(move |pos| file?.line_number(pos))
        };
        let generation = current
            .as_ref()
            .filter(|c| *c.file_id == *section.file_id)
            .map(|c| c.generation)
            .unwrap_or_else(|| lines().map(|(_, g)| g).max().unwrap_or(0));
        let line_count = match self.model.view.view_mode {
            ViewMode::Raw => section.lines.len(),
            ViewMode::Parsed => lines().filter(|(_, g)| *g == generation).map(|(n, _)| n).max().unwrap_or(0),
        };
        Some(LineFile {
            file_id: section.file_id.clone(),
            name: section.display_name.clone(),
            generation,
            line_count,
        })
    }

    /// The Go to bar, between the toolbar and the view, when it is open.
    pub(super) fn render_go_to_bar(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let state = self.model.query.go_to.as_ref()?;
        let (input, _) = self.filter_ui.go_to_input.as_ref()?;
        let theme = cx.theme();
        let hint = SharedString::from(self.go_to_hint());
        let hint_color = if state.error.is_some() { theme.danger } else { theme.muted_foreground };
        Some(
            h_flex()
                .w_full()
                .px_3()
                .py_1()
                .gap_2()
                .items_center()
                .border_b_1()
                .border_color(theme.border)
                .text_sm()
                .child(div().flex_shrink_0().text_color(theme.muted_foreground).child("Go to Line"))
                .child(
                    div().w(px(160.0)).child(
                        Input::new(input).small().h(px(26.0)),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_color(hint_color)
                        .child(hint),
                )
                .child(
                    Button::new("go-to-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(cx.listener(|this, _, window, cx| this.close_go_to(window, cx))),
                )
                .into_any_element(),
        )
    }
}
