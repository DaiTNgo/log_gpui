//! The Raw View's state and logic, with nothing of a UI framework in it.
//! Each file of the open Log Space is a collapsible File Section showing its
//! text line by line. Read-only files are one virtualized list (`raw_list`);
//! a scratch file shown alone is edited in an editor and saved by itself
//! after a pause.
//!
//! Raw View ignores Filter, so Search here looks at every line of every
//! section, only highlights, and never hides anything.
//!
//! `X` is what a shell keeps beside the model: the GPUI app keeps its editor
//! entities, its scroll handle and the list's bounds there; the model reads
//! none of it. `RawViewModel` derefs to it so a shell's fields read as before.

use super::RawSection;
use super::raw_list::{ListPointerUp, RawPos, RawSelection, drag_head};
use crate::raw_view::{RawLines, RawMatch, WidestLines, search_lines};
use crate::search_expr::Matcher;
use crate::space_view::split_lines;
use crate::text::Text;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Idle time after typing before a scratch file is written to disk.
pub const SCRATCH_SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

/// How long a jump's flash takes to fade.
pub const ROW_FLASH: Duration = Duration::from_millis(900);

/// Whether the sections of a tab are edited in the Raw View. A scratch file
/// is edited where it is the only file shown: its File View (`file_view`), or
/// a Log Space holding just it. Several files are one read-only list, each
/// with an Edit button opening its File View, so only one editor ever holds a
/// file's text.
pub fn sections_editable(scratch_space: bool, file_view: bool, files: usize) -> bool {
    scratch_space && (file_view || files == 1)
}

pub struct RawViewModel<X = ()> {
    /// Current text of each edited scratch file.
    pub texts: HashMap<String, String>,
    /// Scratch files edited since they were parsed.
    pub edited: HashSet<String>,
    /// Scratch files edited since they were written to disk.
    pub unsaved: HashSet<String>,
    pub save_gen: HashMap<String, u64>,
    pub matches: Vec<RawMatch>,
    pub current: usize,
    /// Whether long lines wrap in the editors (a scratch file being edited).
    pub soft_wrap: bool,
    /// A Match to bring into view on the next render: `(file_id, 0-based line)`.
    pub pending_reveal: Option<(String, usize)>,
    /// The imported line selected for copying: `(file_id, 0-based line)`.
    pub selected: Option<(String, usize)>,
    /// The count of the jump an editor last flashed (an older flash stops
    /// fading once a newer one starts).
    pub flash_count: u64,
    /// A look at whether the editors scrolled off their Syntax Color is due.
    pub syntax_check_pending: bool,
    /// The paint of the editors (Syntax Color, Matches, Markers) is out of
    /// date: the shell paints it again at its next frame.
    pub highlights_stale: bool,
    /// Selection each editor had when the view last re-rendered for it.
    pub last_selection: HashMap<String, Range<usize>>,
    /// The split lines of each edited scratch file, so rendering does not
    /// split the whole text again every frame.
    pub lines_cache: RefCell<HashMap<String, Arc<Vec<Text>>>>,
    /// The widest lines of each file in the list, kept so a render does not
    /// read and measure them again.
    pub widest: HashMap<String, WidestLines>,
    /// Text a live file received, to add to its editor at the next render.
    pub pending_appends: HashMap<String, String>,
    /// Live files whose editor must be built again (lines were inserted
    /// above, dropped or renumbered).
    pub stale: HashSet<String>,
    /// Follow wants every File Section at its last line on the next render.
    pub scroll_to_end: bool,
    /// Text selected in the list, and whether the mouse is dragging it.
    pub list_selection: Option<RawSelection>,
    pub list_selecting: bool,
    /// The line a jump last landed on in the list, flashed: `(file_id,
    /// 0-based line, when)`.
    pub list_flash: Option<(String, usize, Instant)>,
    /// What the shell keeps beside the model.
    pub ext: X,
}

impl<X> std::ops::Deref for RawViewModel<X> {
    type Target = X;
    fn deref(&self) -> &X {
        &self.ext
    }
}

impl<X> std::ops::DerefMut for RawViewModel<X> {
    fn deref_mut(&mut self) -> &mut X {
        &mut self.ext
    }
}

impl<X: Default> Default for RawViewModel<X> {
    fn default() -> Self {
        Self::with_ext(X::default())
    }
}

impl<X: Default> RawViewModel<X> {
    pub fn new() -> Self {
        Self::default()
    }
}

impl<X> RawViewModel<X> {
    pub fn with_ext(ext: X) -> Self {
        Self {
            texts: HashMap::new(),
            edited: HashSet::new(),
            unsaved: HashSet::new(),
            save_gen: HashMap::new(),
            matches: Vec::new(),
            current: 0,
            soft_wrap: true,
            pending_reveal: None,
            scroll_to_end: false,
            selected: None,
            flash_count: 0,
            syntax_check_pending: false,
            highlights_stale: false,
            last_selection: HashMap::new(),
            lines_cache: Default::default(),
            widest: HashMap::new(),
            pending_appends: HashMap::new(),
            stale: HashSet::new(),
            list_selection: None,
            list_selecting: false,
            list_flash: None,
            ext,
        }
    }

    pub fn clear_search(&mut self) {
        self.matches.clear();
        self.current = 0;
    }

    /// `(current, total)` of the Raw View's Matches for the navigator.
    pub fn match_display(&self) -> (usize, usize) {
        if self.matches.is_empty() { (0, 0) } else { (self.current + 1, self.matches.len()) }
    }

    // ── Scratch text ────────────────────────────────────────────────────────

    /// The lines of a scratch file's typed text (split once, then kept), or
    /// `None` when nothing was typed in it.
    pub fn held_lines(&self, file_id: &str) -> Option<RawLines> {
        let text = self.texts.get(file_id)?;
        Some(RawLines::Held(
            self.lines_cache
                .borrow_mut()
                .entry(file_id.to_string())
                .or_insert_with(|| Arc::new(split_lines(text)))
                .clone(),
        ))
    }

    /// A scratch file's text changed in its editor. Returns the generation of
    /// this edit, for [`Self::save_is_due`].
    pub fn on_edited(&mut self, file_id: &str, text: String) -> u64 {
        self.texts.insert(file_id.to_string(), text);
        self.lines_cache.borrow_mut().remove(file_id);
        self.edited.insert(file_id.to_string());
        self.unsaved.insert(file_id.to_string());
        let generation = self.save_gen.entry(file_id.to_string()).or_insert(0);
        *generation += 1;
        *generation
    }

    /// Whether no edit came after generation `generation` of the file: its
    /// debounce ran out and it is time to write it.
    pub fn save_is_due(&self, file_id: &str, generation: u64) -> bool {
        self.save_gen.get(file_id) == Some(&generation)
    }

    /// The scratch files to write now, no longer marked unsaved.
    pub fn take_unsaved(&mut self) -> Vec<String> {
        self.unsaved.drain().collect()
    }

    /// Scratch files edited and written since they were parsed: to parse
    /// again. They are no longer marked edited.
    pub fn take_edited_saved(&mut self) -> Vec<String> {
        let ids: Vec<String> = self.edited.iter().filter(|id| !self.unsaved.contains(*id)).cloned().collect();
        for id in &ids {
            self.edited.remove(id);
        }
        ids
    }

    /// Let go of what the Raw View holds of a file: the text typed in it and
    /// what is cached of it. What is not saved yet (`unsaved`) stays marked.
    pub fn forget_state(&mut self, file_id: &str) {
        self.texts.remove(file_id);
        self.lines_cache.borrow_mut().remove(file_id);
        self.edited.remove(file_id);
        self.save_gen.remove(file_id);
    }

    // ── Search ──────────────────────────────────────────────────────────────

    /// Find the Matches on every line of every section, ignoring Filter.
    /// `reset` goes back to the first one.
    pub fn compute_matches(&mut self, sections: &[RawSection], matcher: Option<&Matcher>, reset: bool) {
        self.matches = match matcher {
            Some(matcher) => sections
                .iter()
                .enumerate()
                .flat_map(|(section, s)| {
                    search_lines(matcher, &s.lines).into_iter().map(move |line| RawMatch { section, line })
                })
                .collect(),
            None => Vec::new(),
        };
        if reset || self.current >= self.matches.len() {
            self.current = 0;
        }
    }

    pub fn current_match(&self) -> Option<RawMatch> {
        self.matches.get(self.current).copied()
    }

    /// Step to the next (or previous) Match, wrapping. `false` when there is
    /// none.
    pub fn step_match(&mut self, forward: bool) -> bool {
        let n = self.matches.len();
        if n == 0 {
            return false;
        }
        self.current = if forward { (self.current + 1) % n } else { (self.current + n - 1) % n };
        true
    }

    // ── The list ────────────────────────────────────────────────────────────

    /// The button went down in the list at `pos` (`None` outside any line).
    pub fn list_pointer_down(&mut self, pos: Option<RawPos>) {
        self.list_selection = pos.map(|p| RawSelection { anchor: p, head: p });
        self.list_selecting = self.list_selection.is_some();
    }

    /// The pointer moved to `pos` with the button down. `section_lines` gives
    /// the line count of a section.
    pub fn list_pointer_drag(&mut self, pos: RawPos, section_lines: impl Fn(usize) -> usize) {
        if !self.list_selecting {
            return;
        }
        let Some(anchor) = self.list_selection.map(|s| s.anchor) else { return };
        let head = drag_head(anchor, pos, section_lines(anchor.section));
        self.list_selection = Some(RawSelection { anchor, head });
    }

    /// The button was released: a drag leaves the selection (the Selection
    /// Menu paints it); a click clears it and says where it landed.
    pub fn list_pointer_up(&mut self) -> ListPointerUp {
        if !std::mem::take(&mut self.list_selecting) {
            return ListPointerUp::Nothing;
        }
        let Some(sel) = self.list_selection else { return ListPointerUp::Nothing };
        if !sel.is_empty() {
            return ListPointerUp::Dragged;
        }
        self.list_selection = None;
        ListPointerUp::Click(sel.anchor)
    }

    /// The text selected in the list, lines joined by `\n`.
    pub fn list_selected_text(&self, sections: &[RawSection]) -> Option<String> {
        let sel = self.list_selection.filter(|s| !s.is_empty())?;
        let section = sections.get(sel.anchor.section)?;
        let (start, end) = sel.ordered();
        let parts: Vec<String> = (start.line..=end.line)
            .map(|line| {
                let text = section.lines.get(line).unwrap_or_default();
                let range = sel.on_line(sel.anchor.section, line, text.len()).unwrap_or(0..0);
                text[range].to_string()
            })
            .collect();
        Some(parts.join("\n"))
    }

    /// The pieces the text selected in the list covers, for a Marker:
    /// `(1-based line, bytes, line text)`, and the file they are in.
    pub fn list_mark_pieces(&self, sections: &[RawSection]) -> Option<(String, Vec<(usize, Range<usize>, String)>)> {
        let sel = self.list_selection.filter(|s| !s.is_empty())?;
        let section = sections.get(sel.anchor.section)?;
        let (start, end) = sel.ordered();
        let pieces: Vec<(usize, Range<usize>, String)> = (start.line..=end.line)
            .filter_map(|line| {
                let text = section.lines.get(line)?.to_string();
                let range = sel.on_line(sel.anchor.section, line, text.len())?;
                Some((line + 1, range, text))
            })
            .collect();
        (!pieces.is_empty()).then(|| (section.file_id.clone(), pieces))
    }

    /// Flash line `line` (0-based) of the file, as a jump does.
    pub fn start_list_flash(&mut self, file_id: &str, line: usize, at: Instant) {
        self.list_flash = Some((file_id.to_string(), line, at));
    }

    /// Whether the list's flash that started at `started` is still the one
    /// running; clears it once it has faded.
    pub fn list_flash_running(&mut self, started: Instant, now: Instant) -> bool {
        if self.list_flash.as_ref().is_none_or(|(_, _, at)| *at != started) {
            return false;
        }
        if now.saturating_duration_since(started) >= ROW_FLASH {
            self.list_flash = None;
        }
        self.list_flash.is_some()
    }
}
