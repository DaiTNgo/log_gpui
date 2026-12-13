//! The Log Space a tool reads (design, decision 6; task 3.3).

use crate::state::{SharedSpace, Ws};

/// The Log Space `space` (its id, from `get_state`) as read, or, with none,
/// what the log tab shows (a Log Space, or one of its files alone). Run on
/// the UI thread (in a bridge job); reads untracked. Never opens a tab.
///
/// Errors: the id is no Log Space; the Log Space is not read by any tab
/// (it must be opened first); no id and no log tab shows (a page such as
/// Settings does, or no tab is open).
#[allow(dead_code)] // Used by `rows` and `cmds`.
pub(crate) fn find_space(w: Ws, space: Option<u64>) -> Result<SharedSpace, String> {
    match space {
        Some(id) => {
            if w.spaces.with_untracked(|v| !v.iter().any(|e| e.id == id)) {
                return Err(format!("Log Space {id} not found: get_state lists the Log Spaces and their ids"));
            }
            w.loaded_space_untracked(id)
                .ok_or_else(|| format!("Log Space {id} is not loaded by any tab: open it in the app first"))
        }
        None => {
            let page = w.page.with_untracked(|p| p.as_ref().map(|p| p.label()));
            match (page, w.file.get_untracked()) {
                (None, Some(sp)) => Ok(sp),
                (Some(page), _) => Err(format!("No log tab is shown (the app shows {page}): give `space`, an id from get_state")),
                (None, None) => Err("No log tab is shown: give `space`, an id from get_state".to_string()),
            }
        }
    }
}
