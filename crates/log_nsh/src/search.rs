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
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Stretches of the view the ruler marks Matches in.
pub const MATCH_BUCKETS: usize = 144;
/// How long typing must pause before the Matches are looked for.
const PAUSE: Duration = Duration::from_millis(100);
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
        Search { found: signal(Matches::default()), error: signal(None), pending: signal(false), focused: signal(false), field: element_ref(), run: crate::filter_hl::Latest::new() }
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
    while from < n {
        if cancel() {
            return None;
        }
        let to = (from + SCAN_BLOCK).min(n);
        out.extend(log_core::par::filter_range(from..to, |i| space.line_text(i).is_some_and(|t| c.is_match(&t))));
        from = to;
    }
    out.optimize();
    Some(out)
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
    for (stroke, forward) in [("down", true), ("up", false), ("shift+enter", false)] {
        // ⇧Enter is kept from the field, which would submit it too.
        let keys = KeyOptions { pass_through: stroke != "shift+enter", ..keys };
        on_key_with(stroke, keys, move |_| {
            if focused.get() && !history::is_open(w, Which::Search) {
                let _ = step(&crate::cmd_ctx::Ctx::shown(w), forward);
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
    let TabView { query, regex, file, owner, found, search_error: error, pending, runs, .. } = v;
    effect(move || {
        // An Agent Tab shows: its own Search runs, and is mirrored in.
        if v.mirrored(w) {
            runs.search.stop();
            return;
        }
        let text = query.get();
        let rx = regex.get();
        let compiled = Compiled::compile(&text, rx);
        // Only a Search that scans follows each Live batch (it scans the new rows). With no
        // Search it follows the build, which stays while a batch only adds rows; a wrong one
        // leaves the last valid Search as it is and needs no space.
        let sp = match &compiled {
            Ok(Some(_)) => file.get(),
            Ok(None) => {
                w.build.get();
                file.get_untracked()
            }
            Err(_) => None,
        };
        // Wrong text leaves the last valid Search, and its scan, as they are.
        let cancel = if compiled.is_err() { None } else { Some(runs.search.start()) };
        untracked(|| match compiled {
            // The Matches of the last valid Search stay.
            Err(bad) => error.set(Some(bad)),
            Ok(None) => {
                error.set(None);
                pending.set(false);
                found.set(Matches { space: sp.as_ref().map_or(0, |s| s.key()), ..Matches::default() });
            }
            Ok(Some(c)) => {
                error.set(None);
                let c = Arc::new(c);
                let Some(sp) = sp else {
                    found.set(Matches { compiled: Some(c), ..Matches::default() });
                    return;
                };
                // The typed Search paints at once; its rows follow the scan.
                let mut m = found.get();
                if m.space != sp.key() {
                    m = Matches { space: sp.key(), ..Matches::default() };
                }
                m.compiled = Some(c.clone());
                found.set(m);
                pending.set(true);
                let Some(cancel) = cancel else { return };
                owner.run(|| {
                    set_timeout(PAUSE, move || {
                        if cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        spawn(async move {
                            let space = sp.space.clone();
                            let c2 = c.clone();
                            let stop = cancel.clone();
                            let Ok(Some((rows, marks))) = blocking(move || {
                                let rows = scan(&space, &c2, &|| stop.load(Ordering::Relaxed))?;
                                let marks = marks(&rows, space.len(), MATCH_BUCKETS);
                                Some((rows, marks))
                            })
                            .await
                            else {
                                return;
                            };
                            if cancel.load(Ordering::Relaxed) {
                                return;
                            }
                            crate::activity::record("search-run", format!("{} matches in {} rows", rows.len(), sp.space.len()));
                            found.set(Matches { space: sp.key(), compiled: Some(c), rows: Arc::new(rows), marks: Arc::new(marks) });
                            pending.set(false);
                        });
                    });
                });
            }
        });
    });
}

/// Selects the next (or previous) Match after the selected row of the View
/// of `cx`, wrapping around; on screen, the list scrolls to it. The row, or
/// `Null` with no Match.
pub fn step(cx: &crate::cmd_ctx::Ctx, forward: bool) -> Result<serde_json::Value, String> {
    let v = cx.tab_view()?;
    let m = v.found.get_untracked();
    let len = m.rows.len();
    if len == 0 {
        return Ok(serde_json::Value::Null);
    }
    let i = match v.selected.get_untracked() {
        Some(s) if forward => {
            let p = m.rows.partition_point(s + 1);
            if p >= len { 0 } else { p }
        }
        Some(s) => {
            let p = m.rows.partition_point(s);
            if p == 0 { len - 1 } else { p - 1 }
        }
        None if forward => 0,
        None => len - 1,
    };
    let Some(row) = m.rows.get(i) else { return Ok(serde_json::Value::Null) };
    cx.show_line(row);
    Ok(serde_json::json!({ "row": row }))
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
        if search.pending.get() && m.rows.is_empty() {
            return Some("Searching…".to_string());
        }
        let len = m.rows.len();
        Some(match selected.get().and_then(|s| m.rows.binary_search(&s).ok()) {
            _ if len == 0 => "No matches".to_string(),
            Some(i) => format!("{} of {}", spaced(i + 1), spaced(len)),
            None if len == 1 => "1 match".to_string(),
            None => format!("{} matches", spaced(len)),
        })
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
    let (mut kh, mut kf) = (0usize, 0usize);
    render_layers(s, mono("").text_color(rgb(color)), 0..s.len(), &[syn, &hits, &found, marks], |on| {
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
    })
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
