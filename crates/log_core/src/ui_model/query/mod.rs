//! Task 3.4: Filter, Search, Highlight, Go To. The group owns this whole directory.
//!
//! `State` is the state moved out of `AppView` (field names unchanged, so
//! `model.query.filter_state` reads as before). It is generic over `P`, the
//! shell's position type (the color bar's corner: a pixel point in the GPUI
//! app); everything else in it is plain data.
//!
//! The logic that needs only this state and the rows is a method of `State`
//! (or a free function over explicit inputs); the commands that also touch
//! other groups are on `AppModel` (`log_gpui::app::model::query`) and reach
//! them through the ports. Variants the group needs are added to the enums
//! below, never to the shared ones in `cx.rs` / `text_field.rs`.

pub mod color;
pub mod filter;
pub mod go_to;
pub mod highlight;
pub mod phrase;
pub mod scan;
pub mod search;
pub mod text_paint;

use crate::filter::{FilterPass, FilterState};
use crate::filter_index::ViewIndex;
use crate::highlight::{RowPaints, TextRule};
use crate::text_highlight::HighlightMatcher;
use crate::value_color::ValueColors;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub use color::{ColorBar, ColorTarget, MarkScope};
pub use filter::{FilterFound, FilterPanel, FilterScan, FilterScanRun, TextPlan, Typed};
pub use go_to::{GoToSource, GoToState, GoToTarget, LineFile};
pub use highlight::{PaintFound, PaintScan, PaintScanRun, Painted, RuleForm};
pub use search::{SEARCH_DEBOUNCE, SearchFound, SearchScan, SearchScanRun};
pub use text_paint::ValueSample;

/// Text inputs of this group (`FieldId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {}

/// Lists of this group (`ListId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {}

/// Events out of this group (`Effect::Group`).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {}

pub struct State<P> {
    pub filter_state: FilterState,
    /// The Filter section of the context sidebar: which list is open.
    pub filter_panel: FilterPanel,
    /// The open view's Filter columns and times: its files' own index
    /// (lean-view-memory), read with `filter_index.read(&view.rows)`.
    pub filter_index: ViewIndex,
    /// The Filter result: the entries that pass it, ascending. The view shows
    /// every entry; Filter only narrows the Focus Pane.
    pub filter_pass: FilterPass,
    /// The search field must be rewritten from the tab's query (set when a
    /// tab's session is restored); done at render time, where a window exists.
    pub search_input_dirty: bool,
    /// The Recent Search Expression up/down shows in the Search field, and
    /// the text typed before stepping into them.
    pub search_history_at: Option<(usize, String)>,
    /// The expression being typed was already recorded once (a pause).
    pub search_history_streak: bool,
    /// The Highlight Rule paint of each entry of the open view.
    pub highlight_paints: Arc<RowPaints>,
    /// How many shown rows each Highlight Rule matches, by rule id.
    pub rule_counts: HashMap<u64, usize>,
    /// The floating bar of colors (or the palette of a rule).
    pub color_bar: Option<ColorBar<P>>,
    /// The count running for the bar's "Everywhere", and what it was for.
    pub bar_count: Option<(ColorTarget, Arc<AtomicBool>)>,
    /// The Text Highlights of the active project, ready to paint this frame.
    pub th_matcher: Arc<HighlightMatcher>,
    /// Value Colors for this frame; `None` while they are off.
    pub value_colors: Option<Arc<ValueColors>>,
    /// The sample telling which Field Columns get a Value Color.
    pub value_sample: ValueSample,
    /// The "+ Add rule" form of the Highlights section.
    pub rule_form: Option<RuleForm>,
    pub rule_search_scope: Option<String>,
    /// The newest Search scan asked for: an older one that finishes is
    /// dropped.
    pub search_generation: u64,
    /// The Scan looking for the Matches of the Search Expression typed last.
    pub search_scan: Option<SearchScan>,
    /// The Scan checking the Filter conditions that need the rows' text.
    pub filter_scan: Option<FilterScan>,
    /// The Scan painting the rows a Highlight Rule needs the text of.
    pub paint_scan: Option<PaintScan>,
    /// The rules needing the text, and the rows left for that Scan.
    pub paint_scan_wanted: Option<(Vec<TextRule>, Vec<(usize, u8)>)>,
    /// How far it is: rows read, of those to read.
    pub filter_scanning: Option<(usize, usize)>,
    /// The newest Time Range edit waiting for its debounce.
    pub time_range_generation: u64,
    /// The Go to bar above the view, when open.
    pub go_to: Option<GoToState>,
    /// The note the last Go to left in `notice`, dropped when the line moves on.
    pub go_to_notice: Option<String>,
}

impl<P> State<P> {
    /// The state of a view with nothing filtered, searched or painted.
    pub fn new(filter_state: FilterState, filter_index: ViewIndex) -> Self {
        Self {
            filter_state,
            filter_panel: FilterPanel::default(),
            filter_index,
            filter_pass: Default::default(),
            search_input_dirty: true,
            search_history_at: None,
            search_history_streak: false,
            highlight_paints: Arc::default(),
            rule_counts: HashMap::new(),
            color_bar: None,
            bar_count: None,
            th_matcher: Arc::default(),
            value_colors: None,
            value_sample: Default::default(),
            rule_form: None,
            rule_search_scope: None,
            search_generation: 0,
            search_scan: None,
            filter_scan: None,
            paint_scan: None,
            paint_scan_wanted: None,
            filter_scanning: None,
            time_range_generation: 0,
            go_to: None,
            go_to_notice: None,
        }
    }
}
