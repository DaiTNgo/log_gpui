//! Filter and Highlight Rules of the shown Log Space: their conditions, and
//! what they give (the rows that pass the Filter, the paint of each row),
//! worked out off the UI thread on `log_core::filter` and `log_core::highlight`.
//!
//! The Filter never hides a row of the Parsed View: the rows that pass are kept
//! in [`FilterHl::passing`] for the Focus Pane. A Highlight Rule paints the
//! background of every row it matches.

use crate::hl_template::{FormatKey, SpaceHighlights};
use crate::hl_template_store::{self as templates, HighlightTemplateStore};
use crate::state::{TabView, Undo, Ws};
use log_core::column_key::ColumnKey;
use log_core::filter::{FilterPass, FilterState, parse_time_bound};
use log_core::filter_index::{ColumnIndex, ViewIndexRead};
use log_core::highlight::{HighlightRule, MESSAGE_COLUMN, paint_rows_cancellable};
use log_core::palette::{HighlightColor, Hue, Shade, Tone};
use log_core::rows::Rows;
use log_core::search_expr::{Matcher, parse};
use nsh_core::prelude::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The six hues of a new Highlight Rule's swatches, from the Highlight Palette.
pub const RULE_HUES: [Hue; 6] = [Hue::Orange, Hue::Amber, Hue::Green, Hue::Blue, Hue::Purple, Hue::Pink];

/// The names of [`RULE_HUES`], in their order (an agent picks a swatch by name).
pub const RULE_COLOR_NAMES: [&str; 6] = ["Orange", "Amber", "Green", "Blue", "Purple", "Pink"];

/// The six swatches of a new Highlight Rule for `tone`.
pub fn rule_colors_for(tone: Tone) -> [u32; 6] {
    RULE_HUES.map(|hue| HighlightColor::palette(hue, Shade::Medium).rgb(tone))
}

/// The six swatches of a new Highlight Rule in the Theme in use.
pub fn rule_colors() -> [u32; 6] {
    rule_colors_for(crate::kit::pal::tone())
}

/// How much of a rule's color a painted row shows: light enough that every
/// Syntax Color and level color on it still reads (4.5:1). A dark Theme's
/// light text needs a darker ground: less of the (pale) rule color.
pub const ROW_ALPHA: f32 = crate::kit::alpha::ROW_PAINT;
pub const ROW_ALPHA_DARK: f32 = crate::kit::alpha::ROW_PAINT_DARK;

/// The ground of a row a rule paints: its color, lighter. The swatches keep the full color.
pub fn row_ground(color: u32) -> u32 {
    row_ground_on(crate::kit::pal::BG.get(), color, crate::kit::pal::is_dark())
}

/// [`row_ground`] on a page of color `bg`.
pub fn row_ground_on(bg: u32, color: u32, dark: bool) -> u32 {
    crate::kit::pal::blend(bg, color, if dark { ROW_ALPHA_DARK } else { ROW_ALPHA })
}

/// A column the Filter can use, with its values and how many rows hold each.
#[derive(Clone, PartialEq, Debug)]
pub struct ColInfo {
    pub key: String,
    /// As the panel writes it: LEVEL, MODULE, SOURCE, or the field's name.
    pub name: String,
    /// (as shown, folded, rows).
    pub values: Vec<(String, String, usize)>,
    /// More values than a Filter can tick (log_core's `MAX_DISTINCT`).
    pub overflow: bool,
    /// Lines that hold the field: Columns lists Detected Fields by it (never shown).
    pub lines: usize,
}

impl ColInfo {
    fn of(c: &ColumnIndex) -> Self {
        // log_nsh has no Log Name Column: that one keeps the index's label.
        let name = match ColumnKey::parse(&c.key) {
            Some(k) if k != ColumnKey::LogName => k.header().to_string(),
            _ => c.label.clone(),
        };
        let mut values: Vec<_> = c.values.iter().filter(|v| v.count > 0).map(|v| (v.display.clone(), v.folded.clone(), v.count)).collect();
        values.sort_by(|a, b| b.2.cmp(&a.2));
        ColInfo { key: c.key.clone(), name, values, overflow: c.overflow, lines: c.covered() }
    }

    /// A Filter Value as the column shows it.
    pub fn display(&self, folded: &str) -> String {
        self.values.iter().find(|v| v.1 == folded).map_or_else(|| folded.to_string(), |v| v.0.clone())
    }
}

/// The rows that pass the Filter in one Log Space, for the Focus Pane.
#[derive(Clone, Debug)]
pub struct Passing {
    pub space: u64,
    seq: u64,
    pub rows: FilterPass,
}

impl PartialEq for Passing {
    fn eq(&self, o: &Self) -> bool {
        self.space == o.space && self.seq == o.seq
    }
}

impl Passing {
    /// The run that worked it out: the View's latest (`ViewRuns::pass_seq`)
    /// once that run is done.
    pub fn seq(&self) -> u64 {
        self.seq
    }
}

/// What a Highlight Rule tests.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum RuleKind {
    /// A value of one column (`LEVEL = ERROR`), on `log_core::highlight`.
    Column(HighlightRule),
    /// A Search Expression over the whole line (`timeout && payment`).
    Expr(String),
}

#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Rule {
    pub id: u64,
    pub kind: RuleKind,
    /// As the list writes it.
    pub text: String,
    /// One of [`rule_colors`].
    pub color: u32,
    pub on: bool,
    /// Pinned to the overview ruler (the Log Space's, as `on` is: worked out from its Highlight state, not kept in the rule).
    #[serde(default)]
    pub pinned: bool,
}

/// Reads what was typed in New rule: `COLUMN = value` (or `COLUMN: value`)
/// for a column of the space, else a Search Expression over the line.
pub fn parse_rule(id: u64, typed: &str, color: u32, columns: &[ColInfo]) -> Result<Rule, String> {
    let t = typed.trim();
    if t.is_empty() {
        return Err("Type a column value (LEVEL = ERROR) or words to find".to_string());
    }
    let hc = HighlightColor::Custom(log_core::palette::format_hex(color));
    if let Some((left, right)) = t.split_once(['=', ':']) {
        let (left, right) = (left.trim(), right.trim().trim_matches('"'));
        let key = left.to_lowercase().replace(' ', "_");
        let known = key == MESSAGE_COLUMN || columns.iter().any(|c| c.key == key || c.name.eq_ignore_ascii_case(left));
        if known && !right.is_empty() {
            let key = columns.iter().find(|c| c.name.eq_ignore_ascii_case(left)).map_or(key, |c| c.key.clone());
            let (values, custom) = if key == MESSAGE_COLUMN { (vec![], vec![right.to_string()]) } else { (vec![right.to_string()], vec![]) };
            let rule = HighlightRule::new(id, &key, &values, &custom, hc).map_err(|e| format!("{e:?}"))?;
            let name = columns.iter().find(|c| c.key == key).map_or_else(|| key.to_uppercase(), |c| c.name.clone());
            return Ok(Rule { id, kind: RuleKind::Column(rule), text: format!("{name} = {right}"), color, on: true, pinned: false });
        }
    }
    match parse(t) {
        Ok(Some(_)) => Ok(Rule { id, kind: RuleKind::Expr(t.to_string()), text: t.to_string(), color, on: true, pinned: false }),
        Ok(None) => Err("Type a column value (LEVEL = ERROR) or words to find".to_string()),
        Err(e) => Err(e.message()),
    }
}

/// The paint of each row of one Log Space: a byte per row (0: none, else the
/// place of the color in `colors`, from 1).
#[derive(Clone, Debug)]
pub struct Paints {
    space: u64,
    seq: u64,
    rows: Arc<Vec<u8>>,
    colors: Vec<u32>,
    /// The id of the rule at each place of `colors` (the rules on, in list order).
    ids: Vec<u64>,
}

impl PartialEq for Paints {
    fn eq(&self, o: &Self) -> bool {
        self.space == o.space && self.seq == o.seq
    }
}

impl Paints {
    /// The byte of each row: the place of the rule that won it, from 1; 0 none.
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.rows
    }

    /// The color of the rule that won row `row`, if one did.
    pub(crate) fn color_at(&self, row: usize) -> Option<u32> {
        let place = *self.rows.get(row)?;
        self.colors.get((place as usize).checked_sub(1)?).copied()
    }

    /// The places (as the bytes of [`Paints::bytes`] say them) of the rules `ids`.
    pub(crate) fn places_of(&self, ids: &[u64]) -> Vec<u8> {
        self.ids.iter().enumerate().filter(|(_, id)| ids.contains(id)).map(|(i, _)| (i + 1).min(255) as u8).collect()
    }

    /// The background a rule paints row `n` of space `space` with.
    pub fn color(&self, space: u64, n: usize) -> Option<u32> {
        if self.space != space {
            return None;
        }
        let at = *self.rows.get(n)?;
        at.checked_sub(1).and_then(|i| self.colors.get(i as usize)).copied()
    }
}

/// The flag of one run of a work off the UI thread: set, the run stops.
#[derive(Clone, Default)]
struct Flag(Arc<AtomicBool>);

impl PartialEq for Flag {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

/// The latest run of a work (the Filter's rows, the paints, Focus Find):
/// starting one stops the one before, so a change made again while a run
/// is under way never leaves full scans queued behind each other.
#[derive(Clone, Copy)]
pub struct Latest(Signal<Flag>);

impl Latest {
    pub fn new() -> Self {
        Latest(signal(Flag::default()))
    }

    /// Stops the run under way, if any, and gives the new run's flag.
    pub fn start(self) -> Arc<AtomicBool> {
        self.0.with_untracked(|f| f.0.store(true, Ordering::Relaxed));
        let flag = Flag::default();
        let out = flag.0.clone();
        self.0.set(flag);
        out
    }

    /// Stops the run under way, if any.
    pub fn stop(self) {
        self.0.with_untracked(|f| f.0.store(true, Ordering::Relaxed));
    }
}

/// A new number for a work started (the passing rows, the paints, the
/// Focus Tabs' lines), of any View: never the same twice, so the result of
/// one View mirrored into the window never passes for another's.
pub(crate) fn next_work() -> u64 {
    static WORKS: AtomicU64 = AtomicU64::new(0);
    WORKS.fetch_add(1, Ordering::Relaxed) + 1
}

/// Whether a run's result may be written: its flag is not set (no newer run
/// started since) and it is the run counted last.
pub(crate) fn run_commits(cancel: &AtomicBool, current: u64, seq: u64) -> bool {
    !cancel.load(Ordering::Relaxed) && current == seq
}

/// The passing rows of run `seq` replace the ones shown: not stopped, and the last started.
fn pass_commits(cancel: &AtomicBool, pass_seq: u64, seq: u64) -> bool {
    run_commits(cancel, pass_seq, seq)
}

/// The paints of run `seq` replace `now`: not stopped, and newer than those shown.
fn paint_commits(cancel: &AtomicBool, now: Option<&Paints>, seq: u64) -> bool {
    !cancel.load(Ordering::Relaxed) && now.is_none_or(|p| p.seq < seq)
}

impl Default for Latest {
    fn default() -> Self {
        Self::new()
    }
}

/// Every signal of the Filter and Highlights panels; one field of [`Ws`].
#[derive(Clone, Copy)]
pub struct FilterHl {
    /// The Filter's conditions on columns (the Time Range is typed in
    /// `Ws::time_from` / `Ws::time_to`).
    pub filter: Signal<FilterState>,
    /// The columns with a row in the Filter panel, the ones expanded, and
    /// what is typed in each one's Find or add value field.
    pub shown: Signal<Vec<String>>,
    pub open: Signal<Vec<String>>,
    pub find: Signal<Vec<(String, String)>>,
    /// The "+ Filter by column" menu shows.
    pub adding: Signal<bool>,
    /// The Filter columns of the shown Log Space.
    pub columns: Signal<Vec<ColInfo>>,
    /// The rows that pass the Filter (None until worked out): what the Focus Pane lists.
    pub passing: Signal<Option<Passing>>,
    pub rules: Signal<Vec<Rule>>,
    pub paints: Signal<Option<Paints>>,
    /// New rule: its form shows, what is typed, the color picked, why it cannot be added.
    pub new_open: Signal<bool>,
    pub new_text: Signal<String>,
    pub new_color: Signal<u32>,
    pub new_err: Signal<String>,
    /// The rule whose condition is being edited in place, what its field
    /// holds, and why Enter could not take it.
    pub editing: Signal<Option<u64>>,
    pub edit_text: Signal<String>,
    pub edit_err: Signal<String>,
    /// The rule whose swatches show under it, to pick another color.
    pub recolor: Signal<Option<u64>>,
    /// Drop destination currently hovered during a rule drag: `(target_id, below)`.
    pub drop_over: Signal<Option<(u64, bool)>>,
    /// The rule row under the pointer: it shows its grip.
    pub hover: Signal<Option<u64>>,
    /// "Manage templates of ‹format›…": the format whose Highlight Templates
    /// Settings ▸ Log Formats is asked to show (Settings reads it, then sets it None).
    pub manage: Signal<Option<FormatKey>>,
    /// The name box of "Save as new template…": it shows, what is typed, and why it was not taken.
    pub save_open: Signal<bool>,
    pub save_name: Signal<String>,
    pub save_err: Signal<String>,
    /// "See differences" shows its panel.
    pub diff_open: Signal<bool>,
    /// What the last paste skipped ("1 line skipped"), empty when nothing.
    pub paste_note: Signal<String>,
    /// The work of the passing rows counted last (`next_work`), so an older
    /// result never replaces a newer one. The window's View's (`Ws::user_view`).
    pub(crate) pass_seq: Signal<u64>,
    /// The runs under way of the passing rows and of the paints.
    pub(crate) pass_run: Latest,
    pub(crate) paint_run: Latest,
}

impl FilterHl {
    pub fn new() -> Self {
        FilterHl {
            filter: signal(FilterState::default()),
            shown: signal(Vec::new()),
            open: signal(Vec::new()),
            find: signal(Vec::new()),
            adding: signal(false),
            columns: signal(Vec::new()),
            passing: signal(None),
            rules: signal(Vec::new()),
            paints: signal(None),
            new_open: signal(false),
            new_text: signal(String::new()),
            new_color: signal(rule_colors()[0]),
            new_err: signal(String::new()),
            editing: signal(None),
            edit_text: signal(String::new()),
            edit_err: signal(String::new()),
            recolor: signal(None),
            drop_over: signal(None),
            hover: signal(None),
            manage: signal(None),
            save_open: signal(false),
            save_name: signal(String::new()),
            save_err: signal(String::new()),
            diff_open: signal(false),
            paste_note: signal(String::new()),
            pass_seq: signal(0),
            pass_run: Latest::new(),
            paint_run: Latest::new(),
        }
    }

    /// Keeps New rule's color among the Theme's swatches, and works the
    /// window's View's Filter columns, passing rows and paints out
    /// ([`start_view`]). Called once, by the root component.
    pub fn start(self, w: Ws) {
        let fh = self;
        let theme_gen = w.theme.generation;
        effect(move || {
            let _ = theme_gen.get();
            let now = rule_colors();
            let cur = fh.new_color.get_untracked();
            if !now.contains(&cur) {
                let other = rule_colors_for(match crate::kit::pal::tone() {
                    Tone::Light => Tone::Dark,
                    Tone::Dark => Tone::Light,
                });
                let at = other.iter().position(|&c| c == cur).unwrap_or(0);
                fh.new_color.set(now[at]);
            }
        });
        // The window's list of rules is the one in force for the tab shown
        // (its Log Space's, or an Agent Tab's own): worked out again when the
        // tab, the Log Spaces, the Highlight Templates or the Theme change.
        effect(move || {
            let _ = w.theme.generation.get();
            let _ = w.groups.templates.get();
            let _ = w.shown.get();
            let _ = w.view_key_tracked();
            w.spaces.with(|_| ());
            untracked(|| crate::agent_group::sync_window_rules(w));
        });
        listen_to_templates(w);
        start_view(w.user_view(), w);
    }

    /// Adds the rule typed in New rule; says why when it cannot.
    pub fn add_rule(self, w: Ws) {
        let cols = self.columns.get_untracked();
        match self.push_rule(w, &self.new_text.get_untracked(), None, &cols) {
            Ok(_) => {
                self.new_text.set(String::new());
                self.new_err.set(String::new());
                self.new_open.set(false);
            }
            Err(e) => self.new_err.set(e),
        }
    }

    /// Adds the rule `typed` (as New rule reads it, against the Filter
    /// columns `cols` of the View it is made in) at the end of the list of
    /// the tab shown, in `color` (None: New rule's color, and the next rule
    /// gets the next one), with an Undo. Its id (unique app-wide), or why it
    /// cannot be read.
    pub fn push_rule(self, w: Ws, typed: &str, color: Option<u32>, cols: &[ColInfo]) -> Result<u64, String> {
        if w.highlights_of(w.shown.get_untracked()).is_none() {
            return Err("No Log Space shows, so there is no list to add the rule to".to_string());
        }
        let chosen = color.unwrap_or_else(|| self.new_color.get_untracked());
        // Outside the library's lock (`change_hl` holds it): the counter is the library's.
        // Read first, so a condition that does not read uses up no id.
        parse_rule(1, typed, chosen, cols)?;
        let id = templates::next_rule_id();
        let r = parse_rule(id, typed, chosen, cols)?;
        self.change_rules(w, "Added the Highlight Rule", |v| v.push(r));
        if color.is_none() {
            // The next rule gets the next color.
            let colors = rule_colors();
            let at = colors.iter().position(|c| *c == chosen).unwrap_or(0);
            self.new_color.set(colors[(at + 1) % colors.len()]);
        }
        Ok(id)
    }

    /// Pins rule `id` to the overview ruler in the tab shown, or lets it go. The
    /// pin is the Log Space's, like the switch: the list never leaves its Template
    /// for it and it has no Undo. A fourth pin is refused with a note.
    pub fn pin_rule(self, w: Ws, id: u64) {
        let view = w.shown.get_untracked();
        let Some(mut h) = w.highlights_of(view) else { return };
        let pin = !h.is_pinned(id);
        match h.set_pinned(id, pin) {
            Ok(false) => {}
            Ok(true) => {
                let _ = w.set_highlights_of(view, h);
            }
            Err(full) => w.say(full.message()),
        }
    }

    /// Switches rule `id` on or off in the tab shown. The switch is the Log
    /// Space's: the list never leaves its Template for it, and it has no Undo.
    pub fn flip_rule(self, w: Ws, id: u64) {
        let view = w.shown.get_untracked();
        let Some(mut h) = w.highlights_of(view) else { return };
        h.flip(id);
        let _ = w.set_highlights_of(view, h);
    }

    /// Changes the rules of the tab shown with `f` (as the panel sees them),
    /// through [`SpaceHighlights::edit`]: a list that follows a Template is
    /// copied first and leaves it (●). One Undo step of that tab.
    pub fn change_rules(self, w: Ws, toast: &str, f: impl FnOnce(&mut Vec<Rule>)) {
        self.change_hl(w, toast, |s, h| h.edit(s, crate::kit::pal::tone(), f));
    }

    /// Changes the Highlight state of the tab shown with `f` (which says
    /// whether it changed anything), with an Undo step that puts it back as
    /// it was. Whether it changed.
    pub fn change_hl(self, w: Ws, toast: &str, f: impl FnOnce(&HighlightTemplateStore, &mut SpaceHighlights) -> bool) -> bool {
        let view = w.shown.get_untracked();
        let Some(before) = w.highlights_of(view) else { return false };
        let mut h = before.clone();
        if !templates::with(|s| f(s, &mut h)) || h == before {
            return false;
        }
        let space = w.user_space().unwrap_or(0);
        if w.set_highlights_of(view, h).is_err() {
            return false;
        }
        self.paste_note.set(String::new());
        w.did(toast.to_string(), Undo::ViewHighlights { view, space, before: Box::new(before) });
        true
    }

    /// Removes a rule (the ×), with an Undo.
    pub fn remove_rule(self, w: Ws, id: u64) {
        if self.editing.get_untracked() == Some(id) {
            self.editing.set(None);
        }
        if self.recolor.get_untracked() == Some(id) {
            self.recolor.set(None);
        }
        self.change_rules(w, "Removed the Highlight Rule", |v| v.retain(|r| r.id != id));
    }

    /// Puts rule `id` at place `to` of the list (the rule on top wins), with an Undo.
    pub fn move_rule(self, w: Ws, id: u64, to: usize) {
        self.change_rules(w, "Moved the Highlight Rule", |v| {
            if let Some(from) = v.iter().position(|r| r.id == id) {
                let r = v.remove(from);
                v.insert(to.min(v.len()), r);
            }
        });
    }

    /// Paints rule `id` with `color` from now on, with an Undo.
    pub fn set_rule_color(self, w: Ws, id: u64, color: u32) {
        self.recolor.set(None);
        self.change_rules(w, "Changed the Highlight Rule's color", |v| {
            if let Some(r) = v.iter_mut().find(|r| r.id == id) {
                r.color = color;
                if let RuleKind::Column(h) = &mut r.kind {
                    h.color = HighlightColor::Custom(log_core::palette::format_hex(color));
                }
            }
        });
    }

    /// A double click on a rule's condition: its field, holding it.
    pub fn start_edit(self, id: u64) {
        let Some(text) = self.rules.with_untracked(|v| v.iter().find(|r| r.id == id).map(|r| r.text.clone())) else { return };
        self.recolor.set(None);
        self.edit_text.set(text);
        self.edit_err.set(String::new());
        self.editing.set(Some(id));
    }

    /// Esc, or a press elsewhere: the rule stays as it was.
    pub fn cancel_edit(self) {
        self.editing.set(None);
        self.edit_err.set(String::new());
    }

    /// Enter in the field: the condition typed replaces the rule's, which
    /// keeps its place, color and switch (with an Undo). One that cannot be
    /// read leaves the field open and says why; an empty one removes nothing.
    pub fn commit_edit(self, w: Ws) {
        let Some(id) = self.editing.get_untracked() else { return };
        if !self.rules.with_untracked(|v| v.iter().any(|r| r.id == id)) {
            return self.cancel_edit();
        }
        let cols = self.columns.get_untracked();
        match self.edit_rule(w, id, &self.edit_text.get_untracked(), &cols) {
            Ok(()) => self.cancel_edit(),
            Err(e) => self.edit_err.set(e),
        }
    }

    /// Rule `id` takes the condition `typed` (read against the Filter
    /// columns `cols`), keeping its place, color and switch, with an Undo.
    /// Why not, when it cannot be read or there is no such rule.
    pub fn edit_rule(self, w: Ws, id: u64, typed: &str, cols: &[ColInfo]) -> Result<(), String> {
        let old = self.rules.with_untracked(|v| v.iter().find(|r| r.id == id).cloned()).ok_or_else(|| format!("there is no Highlight Rule {id}"))?;
        let mut r = parse_rule(id, typed, old.color, cols)?;
        r.on = old.on;
        self.change_rules(w, "Edited the Highlight Rule", |v| {
            if let Some(x) = v.iter_mut().find(|x| x.id == id) {
                *x = r;
            }
        });
        Ok(())
    }

    /// Changes the Filter's conditions.
    pub fn edit(self, f: impl FnOnce(&mut FilterState)) {
        let mut s = self.filter.get_untracked();
        f(&mut s);
        self.filter.set(s);
    }

    pub fn find_of(self, key: &str) -> String {
        self.find.with(|v| v.iter().find(|(k, _)| k == key).map(|(_, q)| q.clone()).unwrap_or_default())
    }

    pub fn set_find(self, key: &str, q: String) {
        let mut v = self.find.get_untracked();
        v.retain(|(k, _)| k != key);
        v.push((key.to_string(), q));
        self.find.set(v);
    }

    /// The Filter is paused: its conditions are kept, every line goes to the Focus Pane.
    pub fn paused(self) -> bool {
        self.filter.with(|f| f.paused)
    }

    pub fn set_paused(self, on: bool) {
        let mut s = self.filter.get_untracked();
        s.paused = on;
        self.filter.set(s);
    }

    /// "Clear all": no value ticked, no Custom Value, every column back to
    /// Show only, no Time Range, not paused. The columns stay in the panel,
    /// folded. ⌘Z puts the Filter back as it was.
    pub fn clear_all(self, w: Ws) {
        clear_filter(w, w.shown_view());
    }

    /// The × of the Time Range: empties From and To (typed, or set from the
    /// histogram), with an Undo.
    pub fn clear_time(self, w: Ws) {
        clear_time_range(w, w.shown_view());
    }

    /// How many conditions are on: columns with one, and the Time Range.
    pub fn active(self, w: Ws) -> usize {
        let time = !w.time_from.get().trim().is_empty() || !w.time_to.get().trim().is_empty();
        self.filter.with(|f| f.columns.iter().filter(|c| c.is_active()).count()) + time as usize
    }

    /// The Filter in words: `LEVEL is error or warn · from 10:00`.
    pub fn describe(self, w: Ws) -> String {
        let cols = self.columns.get();
        let mut parts: Vec<String> = self.filter.with(|f| {
            f.columns
                .iter()
                .filter(|c| c.is_active())
                .map(|c| {
                    let info = cols.iter().find(|i| i.key == c.condition.column);
                    let name = info.map_or_else(|| c.condition.column.to_uppercase(), |i| i.name.clone());
                    let (shown, hidden) = c.items(|v| info.map_or_else(|| v.to_string(), |i| i.display(v)));
                    let mut said = Vec::new();
                    if !shown.is_empty() {
                        said.push(format!("is {}", shown.join(" or ")));
                    }
                    if !hidden.is_empty() {
                        said.push(format!("not {}", hidden.join(", ")));
                    }
                    format!("{name} {}", said.join(", "))
                })
                .collect()
        });
        let (from, to) = (w.time_from.get(), w.time_to.get());
        let (from, to) = (from.trim(), to.trim());
        if !from.is_empty() || !to.is_empty() {
            let mut t = String::new();
            if !from.is_empty() {
                t.push_str(&format!("from {from}"));
            }
            if !to.is_empty() {
                if !t.is_empty() {
                    t.push(' ');
                }
                t.push_str(&format!("to {to}"));
            }
            parts.push(t);
        }
        parts.join(" · ")
    }
}

impl Default for FilterHl {
    fn default() -> Self {
        Self::new()
    }
}

/// "Clear all" of View `v` (shown or not; see [`FilterHl::clear_all`]).
/// On screen the panel's columns fold, with the status bar's note and Undo.
pub fn clear_filter(w: Ws, v: TabView) {
    let before = undo_point(w, v);
    v.filter.set(FilterState::default());
    v.time_from.set(String::new());
    v.time_to.set(String::new());
    if v.on_screen(w) {
        w.fh.open.set(Vec::new());
        w.did("Cleared the Filter".to_string(), before);
    }
}

/// The Time Range's × in View `v` (shown or not): From and To emptied. On
/// screen with an Undo.
pub fn clear_time_range(w: Ws, v: TabView) {
    let before = undo_point(w, v);
    v.time_from.set(String::new());
    v.time_to.set(String::new());
    if v.on_screen(w) {
        w.did("Cleared the Time Range".to_string(), before);
    }
}

/// What Undo puts back after "Clear all" or the Time Range's × in View `v`.
fn undo_point(w: Ws, v: TabView) -> crate::state::Undo {
    crate::state::Undo::Filter {
        at: w.view_key(),
        filter: v.filter.get_untracked(),
        from: v.time_from.get_untracked(),
        to: v.time_to.get_untracked(),
    }
}

/// Works the Filter columns, the passing rows and the paints of View `v`
/// out again whenever its Log Space, its Filter or the Project's Highlight
/// Rules change: the window's View (`FilterHl::start`) and each Agent Tab's
/// (`TabView::new`), under the View's owner. A run stops only the run of the
/// same View before it.
pub fn start_view(v: TabView, w: Ws) {
    let TabView { file, filter, time_from, time_to, filter_columns, columns, passing, paints, runs, .. } = v;
    // The columns of the space shown; its first rows in the panel.
    effect(move || {
        // An Agent Tab shows: its own are worked out, and mirrored in.
        if v.mirrored(w) {
            return;
        }
        let Some(sp) = file.get() else {
            columns.set(Vec::new());
            return;
        };
        let id = sp.key();
        spawn(async move {
            let space = sp.space.clone();
            let Ok(cols) = blocking(move || space.with_rows(|_, idx| idx.columns_in_use().filter(|c| c.key != "stream").map(ColInfo::of).collect::<Vec<_>>())).await else { return };
            if v.mirrored_now(w) || file.with_untracked(|f| f.as_ref().map(|f| f.key())) != Some(id) {
                return;
            }
            if filter_columns.get_untracked().is_empty() {
                let first: Vec<String> = ["source", "level", "module"].iter().filter(|k| cols.iter().any(|c| &c.key == *k)).filter(|k| **k != "source" || sp.space.is_merged()).map(|k| k.to_string()).collect();
                filter_columns.set(first);
            }
            columns.set(cols);
        });
    });
    // The rows that pass.
    effect(move || {
        // A Filter changed again stops the run of the one before.
        let cancel = runs.pass.start();
        if v.mirrored(w) {
            return;
        }
        let Some(sp) = file.get() else {
            passing.set(None);
            return;
        };
        let mut f = filter.get();
        // `set_time_range` un-pauses (an edit of the user's); here it only reads.
        let paused = f.paused;
        f.set_time_range(&time_from.get(), &time_to.get());
        f.paused = paused;
        let seq = next_work();
        runs.pass_seq.set(seq);
        let (id, space) = (sp.key(), sp.space);
        spawn(async move {
            let stop = cancel.clone();
            let Ok(Some(rows)) = blocking(move || {
                let n = space.len();
                if !f.is_applied() {
                    return Some(FilterPass::All { rows: n });
                }
                space.with_rows(|rows, idx| {
                    let newest = idx.time_span().map(|(_, last)| last);
                    let range = (resolve(&f.time_range.from, newest), resolve(&f.time_range.to, newest));
                    f.set_time_range(&range.0, &range.1);
                    f.evaluate_cancellable(idx, rows, &stop).map(FilterPass::from)
                })
            })
            .await
            else {
                return;
            };
            // A run stopped since (a newer Filter, another Log Space) never writes.
            if pass_commits(&cancel, runs.pass_seq.get_untracked(), seq) {
                passing.set(Some(Passing { space: id, seq, rows }));
            }
        });
    });
    // The paint of each row.
    effect(move || {
        // Rules changed again stop the run of the ones before.
        let cancel = runs.paint.start();
        if v.mirrored(w) {
            return;
        }
        let Some(sp) = file.get() else {
            paints.set(None);
            return;
        };
        // The user's View paints with the window's list (the Log Space's rules in force); an Agent Tab with its own (`TabView::rules_in_force`).
        let rules: Vec<Rule> = v.rules_in_force(w).into_iter().filter(|r| r.on).collect();
        let seq = next_work();
        let (id, space) = (sp.key(), sp.space);
        if rules.is_empty() {
            paints.set(Some(Paints { space: id, seq, rows: Arc::new(Vec::new()), colors: Vec::new(), ids: Vec::new() }));
            return;
        }
        spawn(async move {
            let colors: Vec<u32> = rules.iter().map(|r| r.color).collect();
            let ids: Vec<u64> = rules.iter().map(|r| r.id).collect();
            let stop = cancel.clone();
            let Ok(Some(rows)) = blocking(move || space.with_rows(|rows, idx| paint(&rules, rows, idx, &stop))).await else { return };
            // A run stopped since (rules changed, another Log Space) never writes.
            if paints.with_untracked(|p| paint_commits(&cancel, p.as_ref(), seq)) {
                paints.set(Some(Paints { space: id, seq, rows: Arc::new(rows), colors, ids }));
            }
        });
    });
}

thread_local! {
    /// The window the Highlight Template library tells about its changes (the UI thread's).
    static TEMPLATE_WINDOW: std::cell::Cell<Option<Ws>> = const { std::cell::Cell::new(None) };
}

/// Every change to the Highlight Template library (`hl_template_store`) makes
/// the window work the list of rules of the tab shown out again, and the Agent
/// Tabs that follow a Template theirs ([`Ws::agent_templates_changed`]); the
/// Log Spaces not shown do it when they are shown (their list is worked out
/// from the library then). A Template just deleted is passed by whoever
/// deleted it ([`crate::hl_ui::delete_template`]), which also turns the Log
/// Spaces that followed it into own lists.
fn listen_to_templates(w: Ws) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    TEMPLATE_WINDOW.with(|c| c.set(Some(w)));
    ONCE.call_once(|| {
        templates::subscribe(|_change| {
            if let Some(w) = TEMPLATE_WINDOW.with(|c| c.get()) {
                w.agent_templates_changed(None);
            }
        });
    });
}

/// `-15m` / `-30s` / `-2h` back from `newest` (seconds), as a number of
/// seconds `parse_time_bound` reads; anything else as typed.
pub(crate) fn resolve(typed: &str, newest: Option<f64>) -> String {
    match relative(typed) {
        Some(back) => newest.map_or(String::new(), |n| format!("{:.3}", n - back)),
        None => typed.trim().to_string(),
    }
}

/// Seconds a `-15m` form goes back, if it is one.
fn relative(typed: &str) -> Option<f64> {
    let back = typed.trim().strip_prefix('-')?.trim();
    let unit = back.chars().last()?;
    let step = match unit {
        's' => 1.0,
        'm' => 60.0,
        'h' => 3600.0,
        'd' => 86400.0,
        _ => return None,
    };
    back[..back.len() - 1].trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0).map(|n| n * step)
}

/// Whether a Time field holds a time it reads (empty is fine: no bound).
pub fn time_ok(typed: &str) -> bool {
    let t = typed.trim();
    t.is_empty() || relative(t).is_some() || parse_time_bound(t, 0.0).is_ok()
}

/// The byte of each row: the first rule in the list that matches it, from 1.
/// The rows are painted in parts across the cores; `None` once `cancel` is
/// set (the rules changed again).
fn paint<R: Rows + ?Sized>(rules: &[Rule], rows: &R, idx: &ViewIndexRead, cancel: &AtomicBool) -> Option<Vec<u8>> {
    let n = rows.len();
    // Column rules go through log_core's paint (by value ids where the index keeps them).
    let col: Vec<(usize, HighlightRule)> = rules
        .iter()
        .enumerate()
        .filter_map(|(i, r)| match &r.kind {
            RuleKind::Column(h) => Some((i, h.clone())),
            _ => None,
        })
        .collect();
    let col_rules: Vec<HighlightRule> = col.iter().map(|(_, h)| h.clone()).collect();
    let by_col = paint_rows_cancellable(&col_rules, rows, Some(idx), 0, cancel)?;
    let exprs: Vec<(usize, Matcher)> = rules
        .iter()
        .enumerate()
        .filter_map(|(i, r)| match &r.kind {
            RuleKind::Expr(t) => parse(t).ok().flatten().map(|e| (i, Matcher::compile(&e))),
            _ => None,
        })
        .collect();
    let byte = |row: usize| {
        let c = by_col.get(row).map(|p| col[p.rule].0);
        let first_expr = c.unwrap_or(usize::MAX);
        let e = if exprs.iter().any(|(i, _)| *i < first_expr) {
            rows.get(row).and_then(|entry| exprs.iter().take_while(|(i, _)| *i < first_expr).find(|(_, m)| m.is_match(&entry.raw_line)).map(|(i, _)| *i))
        } else {
            None
        };
        e.or(c).map_or(0, |i| (i + 1).min(255) as u8)
    };
    let parts = log_core::par::map_parts(0..n, cancel, |part| part.map(byte).collect::<Vec<u8>>())?;
    Some(parts.concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cols() -> Vec<ColInfo> {
        vec![ColInfo { key: "level".into(), name: "LEVEL".into(), values: vec![("ERROR".into(), "error".into(), 1)], overflow: false, lines: 1 }]
    }

    #[test]
    fn a_stopped_filter_run_never_writes_its_rows() {
        let run = AtomicBool::new(false);
        assert!(pass_commits(&run, 3, 3));
        assert!(!pass_commits(&run, 4, 3), "a newer Filter was started");
        // Stopped by another Log Space (or no Log Space), with no newer count.
        run.store(true, Ordering::Relaxed);
        assert!(!pass_commits(&run, 3, 3));
    }

    #[test]
    fn a_stopped_paint_run_never_writes_its_paints() {
        let now = |space, seq| Paints { space, seq, rows: Arc::new(vec![1]), colors: vec![0xff0000], ids: vec![1] };
        let run = AtomicBool::new(false);
        assert!(paint_commits(&run, None, 2));
        assert!(paint_commits(&run, Some(&now(1, 1)), 2));
        assert!(!paint_commits(&run, Some(&now(2, 3)), 2), "newer paints shown");
        // The slow run of Log Space 1, stopped when Log Space 2 opened and
        // painted first: it never replaces Log Space 2's paints.
        run.store(true, Ordering::Relaxed);
        assert!(!paint_commits(&run, Some(&now(2, 1)), 2));
        assert!(!paint_commits(&run, None, 2));
    }

    /// How long the paint of every row takes (the rule that won each row: what the
    /// ruler's Highlight lane and the Ruler Lens count), and what counting it costs,
    /// on a large file; 20 rules on a column (a rule for each module) and 5 on the
    /// whole line (Search Expressions). Probe for the openspec change
    /// `ruler-density-and-lens`, task 1.1:
    /// `LOG_PROBE_LINES=5000000 cargo test --release --lib filter_hl::tests::probe_paint -- --ignored --nocapture`
    ///
    /// The file is made for the run, in the system's temp folder, and removed after.
    /// With `LOG_PROBE_KEEP=logs/big-5m.log` it is made there instead (a relative path
    /// is from the repository root), kept, and read again by the next run, so the same
    /// file can be opened in the app (`/logs/big-*` is in `.gitignore`).
    #[test]
    #[ignore]
    fn probe_paint_of_a_large_file() {
        use std::io::Write;
        use std::time::Instant;
        let lines: usize = std::env::var("LOG_PROBE_LINES").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
        let keep = std::env::var("LOG_PROBE_KEEP").ok().filter(|v| !v.is_empty()).map(|v| {
            let v = std::path::PathBuf::from(v);
            if v.is_absolute() { v } else { std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(v) }
        });
        let dir = std::env::temp_dir().join(format!("log_nsh_paint_probe_{}", std::process::id()));
        let p = match &keep {
            Some(k) => {
                std::fs::create_dir_all(k.parent().unwrap()).unwrap();
                k.clone()
            }
            None => {
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).unwrap();
                dir.join("big.log")
            }
        };
        if keep.is_some() && p.exists() {
            println!("{} is kept from an earlier run: read again, not made", p.display());
        } else {
            // Made beside the name, then renamed: a run stopped half way leaves no file that looks whole.
            let part = p.with_extension("log.part");
            let mut w = std::io::BufWriter::new(std::fs::File::create(&part).unwrap());
            for i in 0..lines {
                let (s, ms) = (i / 1000, i % 1000);
                let level = match i % 97 {
                    0 => "ERROR",
                    1..=3 => "WARN",
                    _ => "INFO",
                };
                writeln!(
                    w,
                    r#"{{"time":"2026-12-08T{:02}:{:02}:{:02}.{ms:03}Z","level":"{level}","module":"m{:02}","msg":"request id={i} took {}ms user=u{} path=/api/v1/orders/{} payment timeout={}"}}"#,
                    s / 3600 % 24,
                    s / 60 % 60,
                    s % 60,
                    i % 20,
                    i % 250,
                    i % 50,
                    i % 1000,
                    i % 3
                )
                .unwrap();
            }
            w.flush().unwrap();
            drop(w);
            std::fs::rename(&part, &p).unwrap();
            println!("{} made: {lines} lines, {} MB", p.display(), std::fs::metadata(&p).unwrap().len() >> 20);
        }
        let t = Instant::now();
        let space = crate::space::Space::open("paint".into(), std::slice::from_ref(&p), 600, 6).unwrap();
        println!("{} rows opened in {:.2?}", space.len(), t.elapsed());
        assert_eq!(space.len(), lines, "{} holds another number of lines than LOG_PROBE_LINES: delete it to make it again", p.display());
        let cols = space.with_rows(|_, idx| idx.columns_in_use().filter(|c| c.key != "stream").map(ColInfo::of).collect::<Vec<_>>());
        println!("columns: {:?}", cols.iter().map(|c| format!("{}({} values)", c.key, c.values.len())).collect::<Vec<_>>());
        let colors = rule_colors_for(Tone::Light);
        let by_column: Vec<Rule> = (0..20).filter_map(|i| parse_rule(i as u64 + 1, &format!("MODULE = m{i:02}"), colors[i % 6], &cols).ok()).collect();
        let by_line: Vec<Rule> = ["timeout=1 && payment", "id=99", "ERROR || WARN", "orders/7 && took", "user=u3"]
            .iter()
            .enumerate()
            .map(|(i, t)| parse_rule(i as u64 + 100, t, colors[i % 6], &cols).unwrap())
            .collect();
        let real = by_column.iter().filter(|r| matches!(r.kind, RuleKind::Column(_))).count();
        println!("rules: {} made on a column, {real} of them read as a rule on a column; {} on the line", by_column.len(), by_line.len());
        assert_eq!(real, 20, "the probe needs 20 rules on a column; the file has the columns {:?}", cols.iter().map(|c| c.key.clone()).collect::<Vec<_>>());
        for (name, rules) in [("20 column rules", by_column), ("5 line rules", by_line)] {
            if rules.is_empty() {
                println!("{name}: no rules could be made");
                continue;
            }
            let stop = AtomicBool::new(false);
            let t = Instant::now();
            let bytes = space.with_rows(|rows, idx| paint(&rules, rows, idx, &stop)).unwrap();
            let took = t.elapsed();
            let painted = bytes.iter().filter(|b| **b != 0).count();
            println!("{name}: paint of {} rows {took:.2?} ({painted} rows painted)", bytes.len());
            // What the ruler then does with the bytes: pinned places 1..=3, 400 stretches (a 800 px ruler).
            let t = Instant::now();
            let steps = crate::ruler::count_pinned(&bytes, &[1, 2, 3], 0..bytes.len(), 400);
            println!("  Highlight lane (3 pinned, 400 stretches): {:.2?} (fullest {})", t.elapsed(), steps.iter().max().unwrap());
            // The Lens' Wide picture over 6 % of the rows, and a Narrow one.
            let window = (bytes.len() / 2)..(bytes.len() / 2 + bytes.len() / 16);
            let t = Instant::now();
            let _ = crate::ruler::count_pinned(&bytes, &[1, 2, 3], window.clone(), crate::ruler::LENS_STRETCHES);
            println!("  Lens wide window of {} rows: {:.2?}", window.len(), t.elapsed());
        }
        // The Level lane and the status bar counts of a Filter letting every row through (the worst case).
        let t = Instant::now();
        let (by, all) = crate::ruler::count_levels(0..space.len(), space.len(), 400, |r| space.level_at(r));
        println!("count_levels over every row, 400 stretches: {:.2?} ({} errors, {} warns, {} stretches)", t.elapsed(), all[0], all[1], by.len());
        let t = Instant::now();
        let b = space.level_stretches(400);
        println!("level_stretches (no Filter), 400 stretches: {:.2?} ({} stretches)", t.elapsed(), b.len());
        if keep.is_none() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn reads_a_column_rule_or_an_expression() {
        let colors = rule_colors_for(Tone::Light);
        let r = parse_rule(1, "LEVEL = ERROR", colors[0], &cols()).unwrap();
        assert!(matches!(r.kind, RuleKind::Column(ref h) if h.condition.column == "level" && h.condition.values == vec!["error".to_string()]));
        assert_eq!(r.text, "LEVEL = ERROR");
        let r = parse_rule(2, "timeout && payment", colors[1], &cols()).unwrap();
        assert_eq!(r.kind, RuleKind::Expr("timeout && payment".into()));
        assert!(parse_rule(3, "  ", colors[1], &cols()).is_err());
        assert!(parse_rule(3, "(open", colors[1], &cols()).is_err());
    }

    #[test]
    fn reads_relative_times() {
        assert_eq!(relative("-15m"), Some(900.0));
        assert_eq!(resolve("-15m", Some(1000.0)), "100.000");
        assert!(time_ok("10:30") && time_ok("2026-12-08 10:30:00") && time_ok("-15m") && time_ok(""));
        assert!(!time_ok("soon"));
    }

    #[test]
    fn rule_swatches_follow_theme_tone_and_keep_contrast() {
        use log_core::color_math::contrast_ratio;
        let light = rule_colors_for(Tone::Light);
        let dark = rule_colors_for(Tone::Dark);
        assert_ne!(light, dark);
        for (l, d) in light.into_iter().zip(dark) {
            assert_ne!(l, d);
        }
        for e in log_core::zed_theme::Catalog::load(None).themes {
            let t = &e.tokens;
            let tone = if t.dark { Tone::Dark } else { Tone::Light };
            for c in rule_colors_for(tone) {
                let g = row_ground_on(t.BG, c, t.dark);
                let r = contrast_ratio(t.FG, g);
                assert!(r >= 4.5, "{}: FG #{:06X} on rule ground #{g:06X} (swatch #{c:06X}) = {r:.2}", e.name, t.FG);
            }
        }
    }

    #[test]
    fn a_painted_row_reads_in_every_theme() {
        use log_core::color_math::contrast_ratio;
        for e in log_core::zed_theme::Catalog::load(None).themes {
            let t = &e.tokens;
            let tone = if t.dark { Tone::Dark } else { Tone::Light };
            for c in rule_colors_for(tone) {
                let g = row_ground_on(t.BG, c, t.dark);
                for (name, ink) in [("FG", t.FG), ("ERROR", t.LV_ERROR), ("WARN", t.LV_WARN), ("STRING", t.SYN_STRING), ("KEY", t.SYN_KEY)] {
                    let r = contrast_ratio(ink, g);
                    assert!(r >= 3.0, "{}: {name} #{ink:06X} on rule ground #{g:06X} = {r:.2}", e.name);
                }
                assert!(contrast_ratio(t.FG, g) >= 4.5, "{}: text on #{g:06X}", e.name);
            }
        }
    }

}
