//! Task 3.3: Parsed View and Raw View. The group owns this whole directory.
//!
//! * `raw_view`: the Raw View's state and logic (`RawViewModel`).
//! * `raw_list`: the rows of the Raw View's list and the text selected in it.
//! * `selection`: jumps to the next Marker or Error row.
//! * `text_select`: selecting text across rows of the Parsed View.
//! * `marking`: the pieces of a selection a Marker paints.
//! * `selection_menu`: what a right-click offers.
//! * `cells`: what each cell of a Parsed View row shows and where it sits
//!   (the model-facing part of the canvas; the painter is the shell's).
//!
//! Variants the group needs are added to the enums below, never to the shared
//! ones in `cx.rs` / `text_field.rs`.

pub mod cells;
pub mod marking;
pub mod raw_list;
pub mod raw_view;
pub mod selection;
pub mod selection_menu;
pub mod text_select;

pub use raw_view::RawViewModel;

use crate::text_selection::TextSelection;
use crate::workspace::working_set::ViewMode;
use std::sync::Arc;
use std::time::Instant;

/// Text inputs of this group (`FieldId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {}

/// Lists of this group (`ListId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {}

/// Events out of this group (`Effect::Group`).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Collapse the selection of every Raw View editor (a view switch, a Marker painted).
    CollapseRawSelections,
}

/// The state of the Parsed View and the Raw View of the focused tab.
///
/// `X` is what a shell keeps beside the Raw View's state (see
/// [`RawViewModel`]); `T` is what the Selection Menu's targets paint with (the
/// color bar's target, which belongs to Filter, Search and Highlight).
pub struct ViewState<X = (), T = ()> {
    /// The row with the longest message, which sets the view's width. Found
    /// when the rows change, never while drawing.
    pub longest_row: usize,
    pub selected_row_pos: Option<usize>,
    /// The row the view last jumped to, flashed briefly so it can be found:
    /// (row position, jump count, when).
    pub row_flash: Option<(usize, u64, Instant)>,
    /// Text selected with the mouse in the Parsed View.
    pub text_selection: Option<TextSelection>,
    /// The mouse button is down and the selection follows the pointer.
    pub selecting: bool,
    /// Which way a drag past an edge scrolls: (horizontal, vertical).
    pub autoscroll_dir: (i32, i32),
    pub autoscroll_running: bool,
    /// What the last right-click landed on, for the Selection Menu.
    pub selection_menu: Option<selection_menu::SelectionTarget<T>>,
    /// Raw View or Parsed View of the focused tab.
    pub view_mode: ViewMode,
    pub raw: RawViewModel<X>,
    /// The row at the top of the Parsed View as the shell last saw it: its
    /// position, how far the view is scrolled into it, and its height.
    pub top_row_hint: Option<(usize, f32, f32)>,
    /// The scroll offset from the top the shell is to put the Parsed View at
    /// (a top row anchor restored), taken by the shell once it did.
    pub top_row_restore: Option<f32>,
}

impl<X, T> ViewState<X, T> {
    pub fn with_ext(raw_ext: X) -> Self {
        Self {
            longest_row: 0,
            selected_row_pos: None,
            row_flash: None,
            text_selection: None,
            selecting: false,
            autoscroll_dir: (0, 0),
            autoscroll_running: false,
            selection_menu: None,
            view_mode: ViewMode::default(),
            raw: RawViewModel::with_ext(raw_ext),
            top_row_hint: None,
            top_row_restore: None,
        }
    }

    /// A selection and its color bar belong to the view they were made in:
    /// switching view drops the Parsed View's and the list's.
    pub fn drop_selections(&mut self) {
        self.text_selection = None;
        self.selecting = false;
        self.raw.list_selection = None;
    }
}

impl<X: Default, T> Default for ViewState<X, T> {
    fn default() -> Self {
        Self::with_ext(X::default())
    }
}

/// One File Section as the Raw View shows it.
#[derive(Clone)]
pub struct RawSection {
    pub file_id: String,
    pub display_name: String,
    pub folder: Option<String>,
    pub lines: crate::raw_view::RawLines,
    /// Breaks of a live file, by position of the line they are drawn above.
    pub breaks: Arc<std::collections::BTreeMap<usize, Arc<crate::live::BreakMark>>>,
    /// A scratch file shown alone (its File View, or a Log Space holding
    /// just it) can be edited here.
    pub editable: bool,
    /// The file is a scratch file, edited here or in its own File View.
    pub scratch: bool,
}
