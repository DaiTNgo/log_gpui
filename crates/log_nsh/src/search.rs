//! Search: what the view bar's field holds, the Matches it finds among every
//! row of the Log Space shown, moving between them, and how a matched stretch
//! of text is painted.
//!
//! Off, the field holds a Search Expression (`log_core::search_expr`: `&&`,
//! `||`, parentheses, quoted phrases), each Phrase in a color of its own
//! (`log_core::search_color`). With the Regex switch on, the whole field is
//! one regex, case-insensitive, in one color (ADR-0019). Search never hides
//! a row: the Parsed View paints the matched text and the ruler marks the
//! rows; the Matches are kept as a `RowSet` for the Focus Pane.
//!
//! While the field holds no valid Search, the Matches of the last valid one
//! stay and the field says why. A new Search is looked for 100 ms after the
//! last keystroke, on worker threads, and a scan made stale by newer text
//! stops between blocks of rows (ADR-0014).
//!
//! Focus Find (`focus_pane`) does the same work over the lines a Focus Tab
//! lists, and shares it from here: the [`Scanner`] (pause, scan off the UI
//! thread, a newer one stops the older, [`next_scan_step`]'s rules for wrong
//! text), [`wrap_step`] for ↑↓, [`position_text`] for the count, and the
//! keys of both fields ([`install`]).

use crate::kit::*;
use crate::layers::{Paint, Span, hit_spans, layer, render_layers};
use crate::space::Space;
use crate::state::*;
use log_core::row_set::RowSet;
use log_core::search_color::{CURRENT_MATCH_OPACITY, MATCH_OPACITY, phrase_hues, phrase_rgb};
use log_core::search_expr::{self, Matcher};
use nsh_core::element::ElementRef;
use nsh_core::prelude::*;
use regex::{Regex, RegexBuilder};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

/// Stretches of the view the ruler marks Matches in.
pub const MATCH_BUCKETS: usize = 144;
/// How long typing must pause before the Matches are looked for.
const PAUSE: Duration = Duration::from_millis(100);
/// How often a running scan publishes progress to its UI signal.
const PROGRESS_TICK: Duration = Duration::from_millis(120);
/// Rows scanned between two looks at whether the scan is still wanted.
const SCAN_BLOCK: usize = 65_536;

enum Engine {
    Expr(Matcher),
    Regex(Regex),
}

/// A Search ready to run on lines: a Search Expression or one regex, and the
/// color of each of its Phrases (one color for a regex).
pub struct Compiled {
    engine: Engine,
    pub colors: Vec<u32>,
    /// The text and whether it is a regex, it was compiled from.
    source: (String, bool),
}

/// A Search that paints, compared by what it was compiled from: Search
/// compiles it again for every Live batch, the rows it paints stay the same.
#[derive(Clone, Default)]
pub struct SameSearch(pub Option<Arc<Compiled>>);

impl PartialEq for SameSearch {
    fn eq(&self, o: &Self) -> bool {
        match (&self.0, &o.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || (a.source == b.source && a.colors == b.colors),
            (None, None) => true,
            _ => false,
        }
    }
}

/// Why the field holds no valid Search, and where in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bad {
    pub message: String,
    pub span: Range<usize>,
}

impl Compiled {
    /// `Ok(None)` for an empty field.
    pub fn compile(text: &str, regex: bool) -> Result<Option<Compiled>, Bad> {
        if text.trim().is_empty() {
            return Ok(None);
        }
        if regex {
            let re = RegexBuilder::new(text)
                .case_insensitive(true)
                .size_limit(1 << 20)
                .dfa_size_limit(4 << 20)
                .build()
                .map_err(|e| Bad { message: format!("Not a valid regex: {}", regex_reason(&e)), span: 0..text.len() })?;
            let colors = vec![phrase_rgb(phrase_hues(&[text])[0], crate::kit::pal::tone())];
            return Ok(Some(Compiled { engine: Engine::Regex(re), colors, source: (text.to_string(), true) }));
        }
        match search_expr::parse(text) {
            Ok(None) => Ok(None),
            Ok(Some(expr)) => {
                let m = Matcher::compile(&expr);
                let colors = phrase_hues(&m.phrase_keys()).into_iter().map(|h| phrase_rgb(h, crate::kit::pal::tone())).collect();
                Ok(Some(Compiled { engine: Engine::Expr(m), colors, source: (text.to_string(), false) }))
            }
            Err(e) => {
                let msg = e.message();
                let mut c = msg.chars();
                let msg = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
                Err(Bad { message: msg, span: e.span() })
            }
        }
    }

    pub fn is_match(&self, line: &str) -> bool {
        match &self.engine {
            Engine::Expr(m) => m.is_match(line),
            Engine::Regex(r) => r.is_match(line),
        }
    }

    /// The matched stretches of `s`, sorted and apart, each with the index of its color.
    pub fn ranges(&self, s: &str) -> Vec<(usize, usize, usize)> {
        match &self.engine {
            Engine::Expr(m) => m.find_phrase_ranges(s).into_iter().map(|r| (r.start, r.end, r.phrase)).collect(),
            Engine::Regex(r) => r.find_iter(s).filter(|m| !m.is_empty()).map(|m| (m.start(), m.end(), 0)).collect(),
        }
    }

    /// Whether this Search was compiled from `text` with the Regex switch at `regex`.
    pub fn compiled_from(&self, text: &str, regex: bool) -> bool {
        self.source.1 == regex && self.source.0 == text
    }

    pub(crate) fn color(&self, i: usize) -> u32 {
        self.colors.get(i).or(self.colors.first()).copied().unwrap_or(pal::FIND.get())
    }
}

/// The regex crate's error, last line only ("unclosed group").
fn regex_reason(e: &regex::Error) -> String {
    let s = e.to_string();
    let last = s.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or(&s).trim().to_string();
    last.strip_prefix("error: ").unwrap_or(&last).to_string()
}

/// The Matches in use: the Search that found them (it also paints), the
/// matching rows ascending, and which stretches of the ruler hold one.
#[derive(Clone, Default)]
pub struct Matches {
    pub space: u64,
    pub compiled: Option<Arc<Compiled>>,
    pub rows: Arc<RowSet>,
    pub marks: Arc<Vec<bool>>,
}

impl PartialEq for Matches {
    fn eq(&self, o: &Self) -> bool {
        let same_c = match (&self.compiled, &o.compiled) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        self.space == o.space && same_c && Arc::ptr_eq(&self.rows, &o.rows) && Arc::ptr_eq(&self.marks, &o.marks)
    }
}

/// Search's signals (one field of `Ws`).
#[derive(Clone, Copy)]
pub struct Search {
    /// The Matches in use. The Focus Pane lists `found.rows`.
    pub found: Signal<Matches>,
    /// Why the field's text is no valid Search (the Matches above stay).
    pub error: Signal<Option<Bad>>,
    /// A scan for the typed Search is running or waiting for the pause.
    pub pending: Signal<bool>,
    /// Current scan percentage (`Some(0..=100)`) for user-initiated scans.
    pub progress: Signal<Option<u8>>,
    /// The field has the keyboard focus: ↑↓ and ⇧Enter move between the Matches.
    pub focused: Signal<bool>,
    /// The field, for ⌘F.
    pub field: ElementRef,
    /// The scan of the newest Search typed: a newer one stops it. The
    /// window's own (the user's View); each Agent Tab's View has its own.
    pub run: crate::filter_hl::Latest,
}

impl Search {
    pub fn new() -> Self {
        Search {
            found: signal(Matches::default()),
            error: signal(None),
            pending: signal(false),
            progress: signal(None),
            focused: signal(false),
            field: element_ref(),
            run: crate::filter_hl::Latest::new(),
        }
    }
}

/// Every row of `space` the Search matches, or `None` once `cancel` says
/// to stop (asked between blocks of rows). The user's Search cancels when a
/// newer Search was typed; other callers (MCP `search_rows`) pass their own.
/// Runs off the UI thread.
pub fn scan(space: &Space, c: &Compiled, cancel: &dyn Fn() -> bool) -> Option<RowSet> {
    let n = space.len();
    let mut out = RowSet::new();
    let mut from = 0;
    let never = AtomicBool::new(false);
    while from < n {
        if cancel() {
            return None;
        }
        let to = (from + SCAN_BLOCK).min(n);
        let part = space.scan_rows(from..to, &never, &|_, _| {}, &|line| c.is_match(line))?;
        out.union_with(&part);
        from = to;
    }
    out.optimize();
    Some(out)
}

/// What a field does when its text or the lines it looks among change.
#[derive(Debug, PartialEq)]
pub(crate) enum ScanStep<C> {
    /// Nothing: the Matches and any scan under way stay.
    Keep,
    /// No Search: no Matches.
    Clear,
    /// Scan the lines for `C`.
    Scan(C),
}

/// The step for what is typed (`Err`: not a valid Search). Wrong text keeps
/// the last valid Search, its Matches and its pending scan, while the lines
/// stay (`same_lines`); new lines (another Log Space, a Filter) are scanned
/// for the last valid Search (`last_valid`, `None` before any).
pub(crate) fn next_scan_step<C: Clone>(typed: Result<Option<C>, ()>, same_lines: bool, last_valid: Option<&Option<C>>) -> ScanStep<C> {
    match typed {
        Ok(None) => ScanStep::Clear,
        Ok(Some(c)) => ScanStep::Scan(c),
        Err(()) if same_lines => ScanStep::Keep,
        Err(()) => match last_valid {
            None => ScanStep::Keep,
            Some(None) => ScanStep::Clear,
            Some(Some(c)) => ScanStep::Scan(c.clone()),
        },
    }
}

/// The scan of a field's Matches, Search's (over every row of the Log
/// Space) and Focus Find's (over the lines the tab lists) alike: which step
/// a change takes ([`Scanner::next`]), and a scan that waits for typing to
/// pause, runs off the UI thread, and is stopped by a newer one
/// ([`Scanner::scan`]). `L` is what the scan looks among: it tells new
/// lines from the same ones.
pub(crate) struct Scanner<L> {
    run: crate::filter_hl::Latest,
    /// The lines last scanned among, and the last valid Search.
    seen: Rc<RefCell<(Option<L>, Option<Option<Arc<Compiled>>>)>>,
}

impl<L: PartialEq + Clone> Scanner<L> {
    pub fn new(run: crate::filter_hl::Latest) -> Self {
        Scanner { run, seen: Rc::default() }
    }

    /// Notes what is typed over `lines` and says what to do ([`next_scan_step`]).
    pub fn next(&self, typed: Result<Option<Arc<Compiled>>, ()>, lines: &L) -> ScanStep<Arc<Compiled>> {
        let mut seen = self.seen.borrow_mut();
        let same_lines = seen.0.as_ref() == Some(lines);
        seen.0 = Some(lines.clone());
        if let Ok(c) = &typed {
            seen.1 = Some(c.clone());
        }
        next_scan_step(typed, same_lines, seen.1.as_ref())
    }

    /// Stops the scan under way, if any.
    pub fn stop(&self) {
        self.run.stop();
    }

    /// Stops the scan under way and starts `work` after the pause ([`PAUSE`]):
    /// on a worker thread, it gives up with `None` once the flag it is given
    /// is set. Its result goes to `commit` (on the UI thread) unless a newer
    /// scan, or [`Scanner::stop`], came since. Call it under the owner the
    /// scan belongs to.
    #[allow(dead_code)]
    pub fn scan<R: Send + 'static>(&self, work: impl FnOnce(&AtomicBool) -> Option<R> + Send + 'static, commit: impl FnOnce(R) + 'static) {
        self.scan_with(PAUSE, None, move |stop, _| work(stop), commit);
    }

    /// Runs `work` after `delay`, polling `progress` on the UI thread while it runs.
    pub fn scan_with<R: Send + 'static>(
        &self,
        delay: Duration,
        progress: Option<Signal<Option<u8>>>,
        work: impl FnOnce(&AtomicBool, Arc<AtomicU8>) -> Option<R> + Send + 'static,
        commit: impl FnOnce(R) + 'static,
    ) {
        let cancel = self.run.start();
        let start = move || {
            // Typed again since: that scan runs instead.
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            spawn(async move {
                let stop = cancel.clone();
                let pct = Arc::new(AtomicU8::new(0));
                let pct_w = pct.clone();
                let mut job = blocking(move || work(&stop, pct_w));
                let res = loop {
                    tokio::select! {
                        r = &mut job => break r,
                        _ = timer(PROGRESS_TICK) => {
                            if cancel.load(Ordering::Relaxed) {
                                return;
                            }
                            if let Some(sig) = progress {
                                sig.set(Some(pct.load(Ordering::Relaxed)));
                            }
                        }
                    }
                };
                let Ok(Some(out)) = res else {
                    return;
                };
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                commit(out);
            });
        };
        if delay.is_zero() {
            start();
        } else {
            set_timeout(delay, start);
        }
    }
}

/// The index to go to from `from` (a row; `None`: none selected) among
/// `len` sorted rows, wrapping around; `None` with no row. `partition_point(r)`
/// is how many of the rows are before row `r`. The next one is the first
/// after `from`, the previous the last before it, whether or not `from`
/// is one of them.
pub fn wrap_step(len: usize, partition_point: impl Fn(usize) -> usize, from: Option<usize>, forward: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match from {
        Some(s) if forward => {
            let p = partition_point(s + 1);
            if p >= len { 0 } else { p }
        }
        Some(s) => {
            let p = partition_point(s);
            if p == 0 { len - 1 } else { p - 1 }
        }
        None if forward => 0,
        None => len - 1,
    })
}

/// What a count says while its scan has found nothing yet.
pub const SEARCHING: &str = "Searching…";

/// Where the selection is among `len` hits: "2 of 5" (`at`: its index among
/// them), or how many there are: "5 matches", "1 match", "No matches"
/// (`one` and `many` name them).
pub fn position_text(at: Option<usize>, len: usize, one: &str, many: &str) -> String {
    match at {
        _ if len == 0 => format!("No {many}"),
        Some(i) => format!("{} of {}", spaced(i + 1), spaced(len)),
        None if len == 1 => format!("1 {one}"),
        None => format!("{} {many}", spaced(len)),
    }
}

/// Which of `buckets` even stretches of `len` rows hold a row of `rows`.
pub fn marks(rows: &RowSet, len: usize, buckets: usize) -> Vec<bool> {
    (0..buckets)
        .map(|b| {
            let (a, z) = (b * len / buckets, ((b + 1) * len / buckets).max(b * len / buckets + 1));
            rows.partition_point(z) > rows.partition_point(a)
        })
        .collect()
}

/// The keys of the field, and the Matches of the window's View
/// ([`start`]). Installed once, by the root component.
pub fn install(w: Ws) {
    let focused = w.search.focused;
    // ↑↓ and ⇧Enter while the field has the focus (a native input keeps its
    // keys from the views around it, so they are bindings that let the key
    // go on elsewhere); Enter is the field's submit. While the field's
    // Search History is open, its list takes them (`history`).
    use crate::history::{self, Which};
    let keys = KeyOptions { when: nsh_core::keymap::When::Always, pass_through: true, ..KeyOptions::default() };
    let find_focused = w.fp.find_focused;
    // Focus Find's field takes the same keys the same way (its ↑↓ buttons
    // and Enter are the bar's own).
    for (stroke, forward) in [("down", true), ("up", false), ("shift+enter", false)] {
        // ⇧Enter is kept from the field, which would submit it too.
        let keys = KeyOptions { pass_through: stroke != "shift+enter", ..keys };
        on_key_with(stroke, keys, move |_| {
            if focused.get() {
                if !history::is_open(w, Which::Search) {
                    let _ = step(&crate::cmd_ctx::Ctx::shown(w), forward);
                }
            } else if find_focused.get() && !history::is_open(w, Which::Find) {
                crate::focus_pane::find_step(w, forward);
            }
            // ⇧Enter writes the field's Search History entry (Focus Find's too).
            if stroke == "shift+enter" {
                if focused.get() {
                    history::note(w, Which::Search);
                } else if w.hist.find_focused.get() {
                    history::note(w, Which::Find);
                }
            }
        });
    }
    start(w.user_view(), w);
}

/// Looks for the Matches of View `v` again whenever its field, its Regex
/// switch or its Log Space changes: the window's View (`install`) and each
/// Agent Tab's (`TabView::new`), under the View's owner. A newer Search of the
/// same View stops the scan of the one before; another View's never does.
pub fn start(v: TabView, w: Ws) {
    let TabView { query, regex, file, owner, found, search_error: error, pending, search_progress, runs, .. } = v;
    let last_done: Rc<RefCell<Option<(u64, u64, usize, (String, bool), Arc<RowSet>)>>> = Default::default();
    // The lines it looks among are the Log Space's (its key).
    let scanner: Scanner<u64> = Scanner::new(runs.search);
    effect(move || {
        // An Agent Tab shows: its own Search runs, and is mirrored in.
        if v.mirrored(w) {
            scanner.stop();
            return;
        }
        let text = query.get();
        let rx = regex.get();
        let compiled = Compiled::compile(&text, rx);
        // Only a Search that scans follows each Live batch (it scans the new rows). With no
        // Search it follows the build, which stays while a batch only adds rows. A wrong one
        // follows the Log Space: it is scanned for the last valid Search when another shows.
        let sp = match &compiled {
            Ok(None) => {
                w.build.get();
                file.get_untracked()
            }
            _ => file.get(),
        };
        let key = sp.as_ref().map_or(0, |s| s.key());
        let bad = compiled.as_ref().err().cloned();
        // Wrong text leaves the last valid Search, and its scan, as they are (while the Log Space stays).
        let step = scanner.next(compiled.map(|c| c.map(Arc::new)).map_err(|_| ()), &key);
        untracked(|| {
            error.set(bad);
            let c = match step {
                // The Matches of the last valid Search stay.
                ScanStep::Keep => return,
                ScanStep::Clear => {
                    scanner.stop();
                    *last_done.borrow_mut() = None;
                    pending.set(false);
                    search_progress.set(None);
                    found.set(Matches { space: key, ..Matches::default() });
                    return;
                }
                ScanStep::Scan(c) => c,
            };
            let Some(sp) = sp else {
                scanner.stop();
                *last_done.borrow_mut() = None;
                pending.set(false);
                search_progress.set(None);
                found.set(Matches { compiled: Some(c), ..Matches::default() });
                return;
            };
            let lineage = sp.space.lineage();
            let new_len = sp.space.len();
            let append_from = last_done.borrow().as_ref().and_then(|(k, lin, old_len, src, prev_rows)| {
                (*k == sp.key()
                    && *lin == lineage
                    && *src == c.source
                    && new_len > *old_len
                    && !pending.get_untracked())
                .then(|| (*old_len, prev_rows.clone()))
            });
            // The typed Search paints at once; its rows follow the scan.
            let mut m = found.get();
            if m.space != sp.key() {
                m = Matches { space: sp.key(), ..Matches::default() };
            }
            m.compiled = Some(c.clone());
            found.set(m);
            pending.set(true);
            if append_from.is_none() {
                search_progress.set(Some(0));
            } else {
                search_progress.set(None);
            }
            let last_done_commit = last_done.clone();
            owner.run(|| {
                let space = sp.space.clone();
                let c2 = c.clone();
                let is_append = append_from.is_some();
                scanner.scan_with(
                    if is_append { Duration::ZERO } else { PAUSE },
                    if is_append { None } else { Some(search_progress) },
                    move |stop, pct| {
                        if let Some((old_len, prev_rows)) = append_from {
                            let more = space.scan_rows(old_len..new_len, stop, &|_, _| {}, &|line| c2.is_match(line))?;
                            let mut merged = (*prev_rows).clone();
                            merged.union_with(&more);
                            merged.optimize();
                            let marks = marks(&merged, new_len, MATCH_BUCKETS);
                            Some((merged, marks))
                        } else {
                            let rows = space.scan_rows(
                                0..new_len,
                                stop,
                                &|done, total| {
                                    pct.store(((done * 100) / total.max(1)).min(99) as u8, Ordering::Relaxed);
                                },
                                &|line| c2.is_match(line),
                            )?;
                            let marks = marks(&rows, new_len, MATCH_BUCKETS);
                            Some((rows, marks))
                        }
                    },
                    move |(rows, marks)| {
                        crate::activity::record("search-run", format!("{} matches in {} rows", rows.len(), sp.space.len()));
                        let rows = Arc::new(rows);
                        *last_done_commit.borrow_mut() = Some((sp.key(), lineage, new_len, c.source.clone(), rows.clone()));
                        found.set(Matches { space: sp.key(), compiled: Some(c), rows, marks: Arc::new(marks) });
                        pending.set(false);
                        search_progress.set(None);
                    },
                );
            });
        });
    });
}

/// Selects the next (or previous) Match after the selected row of the View
/// of `cx`, wrapping around; on screen, the list scrolls to it. The row, or
/// `Null` with no Match.
pub fn step(cx: &crate::cmd_ctx::Ctx, forward: bool) -> Result<serde_json::Value, String> {
    let v = cx.tab_view()?;
    let m = v.found.get_untracked();
    let Some(i) = wrap_step(m.rows.len(), |r| m.rows.partition_point(r), v.selected.get_untracked(), forward) else { return Ok(serde_json::Value::Null) };
    let Some(row) = m.rows.get(i) else { return Ok(serde_json::Value::Null) };
    cx.show_line(row);
    Ok(serde_json::json!({ "row": row }))
}

/// Pure formatter behind [`position`], separating pending `"Searching…"`
/// feedback from stale counts even when prior matches are still present.
fn position_label(pending: bool, progress: Option<u8>, rows: &RowSet, selected: Option<usize>) -> String {
    if pending {
        if let Some(pct) = progress {
            return if pct > 0 && pct < 100 {
                format!("{SEARCHING} {pct}%")
            } else {
                SEARCHING.to_string()
            };
        }
        if rows.is_empty() {
            return SEARCHING.to_string();
        }
    }
    let at = selected.and_then(|s| rows.binary_search(&s).ok());
    position_text(at, rows.len(), "match", "matches")
}

/// Where the selection is among the Matches: "2 of 5", "5 matches" while the
/// selected row is none of them, "No matches"; `None` with no Search.
pub fn position(w: Ws) -> Option<String> {
    let Ws { search, selected, query, .. } = w;
    if query.with(|q| q.trim().is_empty()) {
        return None;
    }
    search.found.with(|m| {
        m.compiled.as_ref()?;
        Some(position_label(search.pending.get(), search.progress.get(), &m.rows, selected.get()))
    })
}

/// The color behind a Match: stronger on the selected row.
pub fn hit_bg(color: u32, current: bool) -> u32 {
    pal::tint(color, if current { CURRENT_MATCH_OPACITY } else { MATCH_OPACITY })
}

/// What a Focus Tab paints over Search's Matches: its Find's finds, each in
/// its Phrase's color as Search's Matches are (stronger on the find ↑↓ stands
/// on). The Main View has none (`Finds::default()`).
#[derive(Clone, Copy, Default)]
pub struct Finds<'a> {
    pub find: Option<&'a Compiled>,
    /// The cell holds the find ↑↓ stands on.
    pub here: bool,
    /// The Focus Tab's names for the painted stretches in a build for tests:
    /// `<id>-hit-k` for Search's and `<id>-find-k` for Find's (the Main View's
    /// is `<id>-k`).
    pub named: bool,
}

/// A cell's text in `color` with its Matches painted behind, and Markers
/// and Text Highlights (`marks`: bytes of `s`, colors) behind the text;
/// `id` names the painted stretches (`<id>-0`, `<id>-1`, ...) for tests:
/// made only in a build for tests, and only when there is a Match.
pub fn painted_marked(s: &str, color: u32, hl: Option<&Compiled>, current: bool, id: impl FnOnce() -> String, marks: &[(Range<usize>, u32)], finds: Finds) -> Text {
    painted_spans(s, &[], marks, color, hl, current, id, finds)
}

/// A message cell: its Syntax Color (`syn`, the row's kept spans, none
/// when Settings switched it off), its Matches, and Markers and Text
/// Highlights (`marks`: bytes of `s`, colors) behind the text; a Match
/// paints over a Marker.
#[allow(clippy::too_many_arguments)]
pub fn painted_message(s: &str, size: f32, syn: &[Span], hl: Option<&Compiled>, current: bool, id: impl FnOnce() -> String, marks: &[(Range<usize>, u32)], finds: Finds) -> Text {
    painted_spans(s, syn, marks, pal::SYN_TEXT.get(), hl, current, id, finds).text_size(px(size))
}

/// The one painter of a cell's text, in both views: Syntax Color, Search's
/// Matches, Find's finds (over Search's), Markers and Text Highlights behind.
/// Each Match is in its Phrase's color, stronger on the current line (`current`);
/// each find likewise, stronger on the one stood on (`finds.here`).
#[allow(clippy::too_many_arguments)]
fn painted_spans(s: &str, syn: &[Span], marks: &[Span], color: u32, hl: Option<&Compiled>, current: bool, id: impl FnOnce() -> String, finds: Finds) -> Text {
    let hits = hl.map(|c| hit_spans(&c.ranges(s), |i| c.color(i))).unwrap_or_default();
    let found = finds.find.map(|c| hit_spans(&c.ranges(s), |i| c.color(i))).unwrap_or_default();
    let id = (!(hits.is_empty() && found.is_empty()) && crate::probe::row_ids()).then(id);
    let mut paint = painter(id, current, finds);
    render_layers(s, mono("").text_color(rgb(color)), 0..s.len(), &[syn, &hits, &found, marks], &mut paint)
}

/// How each stretch of a cell is drawn from its layers (Syntax Color, a
/// Match, a find, a Marker), numbering the Matches and finds for tests.
fn painter(id: Option<String>, current: bool, finds: Finds) -> impl FnMut(&[Option<u32>]) -> Paint {
    let (mut kh, mut kf) = (0usize, 0usize);
    move |on| {
        let (fg, hit, find, mark) = (on[0], on[1], on[2], on[3]);
        let (bg, name) = if let Some(c) = find {
            kf += 1;
            (Some(hit_bg(c, finds.here)), Some(("find", kf - 1)))
        } else if let Some(c) = hit {
            kh += 1;
            (Some(hit_bg(c, current)), Some(("hit", kh - 1)))
        } else {
            (mark, None)
        };
        let id = name.and_then(|(what, k)| id.as_ref().map(|id| if finds.named { format!("{id}-{what}-{k}") } else { format!("{id}-{k}") }));
        Paint { fg, bg, hit: name.is_some(), id }
    }
}

/// Bytes of a MESSAGE longer than this are drawn in pieces (`painted_pieces`).
pub const PIECES_AFTER: usize = 512;
/// The bytes of one piece (cut at a character's start).
pub const PIECE: usize = 512;

/// `s` cut into stretches of about `piece` bytes, each starting and ending
/// on a character's boundary.
pub fn pieces_of(s: &str, piece: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut a = 0;
    while a < s.len() {
        let mut b = (a + piece.max(1)).min(s.len());
        while !s.is_char_boundary(b) {
            b += 1;
        }
        out.push(a..b);
        a = b;
    }
    out
}

/// A long MESSAGE as `painted_message` draws it, but as one text per
/// stretch of `PIECE` bytes (each with its place in `s`), side by side.
/// The renderer draws each text into a picture as wide as the text: one
/// picture of a line 100,000 points wide costs tens of MB a row, while the
/// pieces out of sight are not drawn at all. Matches and finds are looked
/// for in the whole of `s`, so one across two pieces is painted in both;
/// nothing of the text is left out.
#[allow(clippy::too_many_arguments)]
pub fn painted_pieces(s: &str, size: f32, syn: &[Span], hl: Option<&Compiled>, current: bool, id: impl FnOnce() -> String, marks: &[(Range<usize>, u32)], finds: Finds) -> Vec<(Range<usize>, Text)> {
    let hits = hl.map(|c| hit_spans(&c.ranges(s), |i| c.color(i))).unwrap_or_default();
    let found = finds.find.map(|c| hit_spans(&c.ranges(s), |i| c.color(i))).unwrap_or_default();
    let id = (!(hits.is_empty() && found.is_empty()) && crate::probe::row_ids()).then(id);
    let mut paint = painter(id, current, finds);
    pieces_of(s, PIECE)
        .into_iter()
        .map(|r| {
            let t = render_layers(s, mono("").text_color(rgb(pal::SYN_TEXT.get())), r.clone(), &[syn, &hits, &found, marks], &mut paint).text_size(px(size));
            (r, t)
        })
        .collect()
}

/// The field's text as stretches: each Phrase on its color, the operators
/// grey, and the wrong part with a red wavy underline. The text itself is
/// transparent: the input draws it on top. `compiled` is the Search in use
/// (`Matches::compiled`), already compiled from the field by `install`: it
/// colors the Phrases only while it was compiled from this very text, so a
/// keystroke never compiles the Search a second time.
pub fn field_segments(text: &str, regex: bool, bad: Option<&Bad>, compiled: Option<&Compiled>) -> Vec<(Range<usize>, Option<u32>, bool)> {
    let mut colored: Vec<Span> = Vec::new();
    if bad.is_none() {
        if let Some(c) = compiled.filter(|c| c.compiled_from(text, regex)) {
            if regex {
                colored.push((0..text.len(), c.color(0)));
            } else {
                let keys: Vec<String> = search_expr::phrase_spans(text).into_iter().map(|(_, k)| k).collect();
                let mut distinct: Vec<&str> = Vec::new();
                for k in &keys {
                    if !distinct.contains(&k.as_str()) {
                        distinct.push(k);
                    }
                }
                for (r, k) in search_expr::phrase_spans(text) {
                    let i = distinct.iter().position(|d| *d == k).unwrap_or(0);
                    colored.push((r, c.color(i)));
                }
            }
        }
    }
    let wrong: Vec<Span> = bad.map(|b| if b.span.is_empty() || b.span.end > text.len() { 0..text.len() } else { b.span.clone() }).map(|r| (r, 0)).into_iter().collect();
    layer(text, 0..text.len(), &[&colored, &wrong])
        .into_iter()
        .map(|g| (g.range, g.on[0].map(|c| pal::tint(c, MATCH_OPACITY)), g.on[1].is_some()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_message_is_cut_into_pieces_on_character_boundaries() {
        assert!(pieces_of("", 4).is_empty());
        assert_eq!(pieces_of("abcdefghij", 4), vec![0..4, 4..8, 8..10]);
        // "é" is two bytes: no piece ends inside it, and together they are the whole text.
        let s = "aaaé".repeat(3);
        let p = pieces_of(&s, 4);
        assert!(p.iter().all(|r| s.is_char_boundary(r.start) && s.is_char_boundary(r.end)));
        assert_eq!(p.iter().map(|r| &s[r.clone()]).collect::<String>(), s);
        assert_eq!(p.first().map(|r| r.start), Some(0));
        assert_eq!(p.last().map(|r| r.end), Some(s.len()));
    }

    #[test]
    fn compiles_expressions_and_regexes() {
        let c = Compiled::compile("payment && (timeout || refused)", false).unwrap().unwrap();
        assert!(c.is_match("PAYMENT timeout"));
        assert!(!c.is_match("payment ok"));
        assert_eq!(c.colors.len(), 3, "one color per Phrase");
        assert!(Compiled::compile("  ", false).unwrap().is_none());
        let bad = Compiled::compile("payment &&", false).err().unwrap();
        assert_eq!(bad.message, "Missing term");

        let r = Compiled::compile(r"5\d\d|REFUSED", true).unwrap().unwrap();
        assert!(r.is_match("code 503") && r.is_match("refused"));
        assert_eq!(r.ranges("a 503 b"), vec![(2, 5, 0)]);
        let bad = Compiled::compile("time(out", true).err().unwrap();
        assert_eq!(bad.message, "Not a valid regex: unclosed group");
    }

    #[test]
    fn scan_finds_rows_and_stops_when_cancelled() {
        let sp = crate::grid::tests::space_of("search_scan", 30);
        let c = Compiled::compile(r"line 1\d*$", true).unwrap().unwrap();
        let rows = scan(&sp.space, &c, &|| false).expect("not cancelled");
        // "line 1", "line 10".."line 19".
        assert_eq!(rows.len(), 11);
        assert!(scan(&sp.space, &c, &|| true).is_none());
    }

    #[test]
    fn steps_wrap_around_the_matches() {
        let rows = [2usize, 5, 9];
        let before = |r: usize| rows.partition_point(|&x| x < r);
        let go = |from, forward| wrap_step(rows.len(), before, from, forward);
        assert_eq!(go(Some(5), true), Some(2));
        assert_eq!(go(Some(9), true), Some(0), "past the last: the first");
        assert_eq!(go(Some(6), true), Some(2), "from a row that is none of them");
        assert_eq!(go(Some(5), false), Some(0));
        assert_eq!(go(Some(2), false), Some(2), "before the first: the last");
        assert_eq!(go(Some(6), false), Some(1));
        assert_eq!(go(None, true), Some(0));
        assert_eq!(go(None, false), Some(2));
        assert_eq!(wrap_step(0, before, Some(1), true), None);
    }

    #[test]
    fn the_count_says_where_the_selection_is() {
        assert_eq!(position_text(Some(1), 5, "match", "matches"), "2 of 5");
        assert_eq!(position_text(None, 5, "match", "matches"), "5 matches");
        assert_eq!(position_text(None, 1, "find", "finds"), "1 find");
        assert_eq!(position_text(None, 0, "match", "matches"), "No matches");
    }

    #[test]
    fn marks_the_stretches_that_hold_a_match() {
        let mut rows = RowSet::new();
        rows.extend([0usize, 95]);
        let m = marks(&rows, 100, 10);
        assert_eq!(m, vec![true, false, false, false, false, false, false, false, false, true]);
    }

    #[test]
    fn the_wrong_part_of_the_field_is_underlined() {
        let c = Compiled::compile("a || b", false).unwrap().unwrap();
        let segs = field_segments("a || b", false, None, Some(&c));
        assert!(segs.iter().filter(|s| s.1.is_some()).count() == 2 && segs.iter().all(|s| !s.2));
        let bad = Compiled::compile("a ||", false).err().unwrap();
        let segs = field_segments("a ||", false, Some(&bad), Some(&c));
        assert!(segs.iter().any(|s| s.2) && segs.iter().all(|s| s.1.is_none()));
    }

    #[test]
    fn searching_label_overrides_stale_matches_with_progress() {
        let mut prior = RowSet::new();
        prior.extend([2usize, 5, 9]);
        // User scan starting at 0% overrides prior match count.
        assert_eq!(position_label(true, Some(0), &prior, None), SEARCHING);
        // Live intermediate percentage updates cleanly.
        assert_eq!(position_label(true, Some(42), &prior, None), "Searching… 42%");
        // Background silent Live append keeps prior match count visible.
        assert_eq!(position_label(false, None, &prior, None), "3 matches");
        assert_eq!(position_label(true, None, &prior, Some(5)), "2 of 3");
        // Empty prior rows still show Searching….
        assert_eq!(position_label(true, None, &RowSet::new(), None), SEARCHING);
    }

    #[test]
    fn the_field_reuses_the_compiled_search_only_for_its_own_text() {
        let c = Compiled::compile("a || b", false).unwrap().unwrap();
        let colored = |segs: Vec<(Range<usize>, Option<u32>, bool)>| segs.iter().filter(|s| s.1.is_some()).count();
        assert_eq!(colored(field_segments("a || b", false, None, Some(&c))), 2);
        // Typed ahead of the Search in use, or the Regex switch flipped: no
        // colors until `install` compiles the new text.
        assert_eq!(colored(field_segments("a || bc", false, None, Some(&c))), 0);
        assert_eq!(colored(field_segments("a || b", true, None, Some(&c))), 0);
        assert_eq!(colored(field_segments("a || b", false, None, None)), 0);
        let r = Compiled::compile("a || b", true).unwrap().unwrap();
        let segs = field_segments("a || b", true, None, Some(&r));
        assert_eq!(colored(segs.clone()), 1);
        assert_eq!(segs[0].0, 0..6);
    }
}
