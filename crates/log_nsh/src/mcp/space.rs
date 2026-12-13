//! Which Log Space a tool reads (task 3.3). TEMPORARY copy written beside
//! `rows.rs`; the one of the server's agent replaces it on merge.

use crate::state::{SharedSpace, Ws};
use nsh_core::prelude::*;

/// The Log Space `space` (an id from `get_state`), or the one of the log tab
/// shown when `None`, as read (the whole Log Space, even when its tab shows
/// one file alone). Runs on the UI thread; reads untracked.
pub(crate) fn find_space(w: Ws, space: Option<u64>) -> Result<SharedSpace, String> {
    untracked(|| {
        let id = match space {
            Some(id) => id,
            None => {
                let shown = if w.page.with(|p| p.is_none()) { w.file.with(|f| f.as_ref().map(|f| f.id)) } else { None };
                shown.ok_or_else(|| "No log tab is shown: give `space` (a Log Space id from get_state)".to_string())?
            }
        };
        if !w.spaces.with(|v| v.iter().any(|e| e.id == id)) {
            return Err(format!("No Log Space with id {id}"));
        }
        w.loaded_space(id).ok_or_else(|| format!("Log Space {id} is not loaded by any tab: open it in the app first"))
    })
}
