//! Task 3.4: Filter, Search, Highlight, Go To.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::query` with the
//! group's task); the group moves this struct with them.

use super::super::*;
use super::{AppModel, Cx};
use crate::highlight::HighlightRule;
use crate::palette::HighlightColor;
use crate::text_highlight::TextHighlight;
use std::sync::Arc;
use log_core::ui_model::ports::*;

pub struct State {
    pub filter_state: FilterState,
    /// The open view's Filter columns and times: its files' own index
    /// (lean-view-memory), read with `filter_index.read(&view.rows)`.
    pub filter_index: crate::filter_index::ViewIndex,
    /// The Filter result: the entries that pass it, ascending. The view shows
    /// every entry; Filter only narrows the Focus Pane.
    pub filter_pass: crate::filter::FilterPass,
    /// The search field must be rewritten from the tab's query (set when a
    /// tab's session is restored); done at render time, where a window exists.
    pub search_input_dirty: bool,
    /// The Recent Search Expression ↑/↓ shows in the Search field, and the
    /// text typed before stepping into them.
    pub search_history_at: Option<(usize, String)>,
    /// The expression being typed was already recorded once (a pause).
    pub search_history_streak: bool,
    /// The Highlight Rule paint of each entry of the open view.
    pub highlight_paints: Arc<crate::highlight::RowPaints>,
    /// How many shown rows each Highlight Rule matches, by rule id.
    pub rule_counts: HashMap<u64, usize>,
    /// The floating bar of colors (or the palette of a rule).
    pub color_bar: Option<color::ColorBar>,
    /// The count running for the bar's "Everywhere", and what it was for.
    pub bar_count: Option<(color::ColorTarget, Arc<std::sync::atomic::AtomicBool>)>,
    /// The Text Highlights of the active project, ready to paint this frame.
    pub th_matcher: Arc<crate::text_highlight::HighlightMatcher>,
    /// Value Colors for this frame; `None` while they are off.
    pub value_colors: Option<Arc<crate::value_color::ValueColors>>,
    /// The sample telling which Field Columns get a Value Color.
    pub value_sample: text_paint::ValueSample,
    /// The "+ Add rule" form of the Highlights section.
    pub rule_form: Option<highlights::RuleForm>,
    pub rule_search_scope: Option<String>,
    /// The newest Search scan asked for: an older one that finishes is
    /// dropped.
    pub search_generation: u64,
    /// The texts of the rows the Search scan reads, kept between scans.
    /// The Scan looking for the Matches of the Search Expression typed last.
    pub(crate) search_scan: Option<search::SearchScan>,
    /// The Scan checking the Filter conditions that need the rows' text.
    pub(crate) filter_scan: Option<filter::FilterScan>,
    /// The Scan painting the rows a Highlight Rule needs the text of.
    pub(crate) paint_scan: Option<highlights::PaintScan>,
    /// The rules needing the text, and the rows left for that Scan.
    pub(crate) paint_scan_wanted: Option<(Vec<crate::highlight::TextRule>, Vec<(usize, u8)>)>,
    /// How far it is: rows read, of those to read.
    pub filter_scanning: Option<(usize, usize)>,
    /// The newest Time Range edit waiting for its debounce.
    pub time_range_generation: u64,
    /// The Go to bar above the view, when open.
    pub go_to: Option<go_to::GoToState>,
    /// The note the last Go to left in `notice`, dropped when the line moves on.
    pub go_to_notice: Option<String>,
}

// ---- QueryPort (frozen in P0.4; task 3.4 fills in the stubs)

#[allow(unused_variables)]
impl QueryPort for AppModel {
    fn apply_filters_and_refresh(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::apply_filters_and_refresh")
    }

    fn apply_filter_change(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::apply_filter_change")
    }

    fn apply_rows_appended(&mut self, from: usize, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::apply_rows_appended")
    }

    fn sync_view_index(&mut self)  {
        unimplemented!("owned by task 3.4: QueryPort::sync_view_index")
    }

    fn rebuild_space_index(&mut self)  {
        unimplemented!("owned by task 3.4: QueryPort::rebuild_space_index")
    }

    fn jump_to_row(&mut self, vis_pos: usize, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::jump_to_row")
    }

    fn jump_next_match(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::jump_next_match")
    }

    fn jump_prev_match(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::jump_prev_match")
    }

    fn search_text_changed(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::search_text_changed")
    }

    fn find_matches(&mut self, jump: bool, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::find_matches")
    }

    fn supersede_search_scan(&mut self)  {
        unimplemented!("owned by task 3.4: QueryPort::supersede_search_scan")
    }

    fn record_search_history(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::record_search_history")
    }

    fn activate_search(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::activate_search")
    }

    fn text_highlights(&self) -> &[TextHighlight] {
        unimplemented!("owned by task 3.4: QueryPort::text_highlights")
    }

    fn highlight_rules(&self) -> &[HighlightRule] {
        unimplemented!("owned by task 3.4: QueryPort::highlight_rules")
    }

    fn add_text_highlight(&mut self, text: &str, color: HighlightColor, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::add_text_highlight")
    }

    fn apply_bar_color(&mut self, color: HighlightColor, everywhere: bool, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::apply_bar_color")
    }

    fn drop_go_to_notice(&mut self)  {
        unimplemented!("owned by task 3.4: QueryPort::drop_go_to_notice")
    }

    fn open_go_to_line(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.4: QueryPort::open_go_to_line")
    }

    fn rule_form_add_custom(&mut self, text: &str, cx: &mut Cx) -> bool {
        unimplemented!("owned by task 3.4: QueryPort::rule_form_add_custom")
    }
}
