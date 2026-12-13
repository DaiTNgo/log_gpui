//! Warm Tabs (memory-budget, group 6): the files of a tab the user left
//! keep their Line Index while every such file fits in the Warm Tab Budget,
//! so choosing the tab again shows it at once. Past the budget the files
//! left longest ago go first, and their tabs are Dormant.
//!
//! A file is warm, not a tab: a file can be shown by a Log Space and by its
//! File View, and what is kept (`AppView::parsed_files`) is by `file_id`.

/// Default Warm Tab Budget, in MB.
pub(crate) const DEFAULT_WARM_TAB_BUDGET_MB: u32 = 512;

