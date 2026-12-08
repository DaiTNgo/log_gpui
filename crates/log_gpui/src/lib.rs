//! The gpui app. The log viewer's core (Line Index, parsers, Filter, Search,
//! Remote, Live, workspace state) is the `log_core` crate; its modules are
//! re-exported here under their old paths.

pub mod app;
pub mod keymap;
pub mod rope;
pub mod theme;
pub mod ui;

pub use log_core::text::{self, Text};
pub use log_core::{
    archive,
    archive_cache,
    column,
    columns,
    count,
    density,
    extract,
    filter,
    filter_index,
    focus,
    go_to,
    highlight,
    index,
    live,
    local_path,
    log_format,
    marker,
    model,
    palette,
    par,
    parser,
    pattern_field,
    raw_view,
    remote,
    row_set,
    rotation_name,
    rows,
    sample,
    search,
    search_color,
    search_expr,
    search_history,
    space_view,
    syntax_color,
    text_highlight,
    text_metrics,
    text_selection,
    time_histogram,
    timeline,
    unicode_text,
    value_color,
    view_data,
    warm,
    workspace,
};
