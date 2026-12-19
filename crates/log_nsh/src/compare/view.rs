//! The Compare tab: the top line that says where the two Runs part, the
//! two sides row by row (red where a line is on one side only or has another
//! LEVEL, yellow on the values of equal lines that differ), equal rows
//! folded, and the keys N / ⇧N / ⏎.

use super::{Outcome, Pane, Phase, Tab};
use crate::kit::*;
use crate::state::*;
use log_core::compare::{RowKind, Shown, differing_values, layout, place_of};
use log_core::model::LogLevel;
use nsh_core::element::list;
use nsh_core::prelude::*;
use std::sync::Arc;

/// How wide the Δt column of a side is.
const DT_W: f32 = 64.0; // token-ok: "+12.4 s" in the mono font
/// How wide the LEVEL column of a side is.
const LEVEL_W: f32 = 52.0; // token-ok: "VERBOSE" at the small size
/// The gap between the two sides.
const SIDE_GAP: f32 = 2.0; // token-ok: the thin line between the two sides

fn level_name(l: LogLevel) -> &'static str {
    match l {
        LogLevel::Verbose => "VERBOSE",
        LogLevel::Debug => "DEBUG",
        LogLevel::Info => "INFO",
        LogLevel::Warn => "WARN",
        LogLevel::Error => "ERROR",
        LogLevel::Fatal => "FATAL",
        LogLevel::Unknown => "",
    }
}

/// "+12.4 s": seconds from the start of a Run, as the top line and the rows write it.
fn plus(dt: Option<f64>) -> String {
    match dt {
        Some(s) => format!("+{}", crate::duration_fmt::format_duration((s * 1000.0).round() as i64, true)),
        None => String::new(),
    }
}

/// The page of Compare tab `id`.
pub fn page(w: Ws, id: u64) -> View {
    // The page is made again only when what it has worked out is replaced: moving the
    // chosen row or the folds changes only what reads those.
    let shell = computed(move || w.cmp.tabs.with(|m| m.get(&id).map(|t| (t.phase.clone(), t.outcome.clone()))).unwrap_or((Phase::Reading, None)));
    view().flex_1().min_h(px(0.0)).test_id(&format!("compare-page-{id}")).child(dynamic(move || {
        let (phase, outcome) = shell.get();
        match (phase, outcome) {
            (_, Some(o)) => body(w, id, o).into_element(),
            (Phase::Failed(why), None) => centered(why, true, "compare-failed").into_element(),
            (_, None) => centered("Reading the two Log Spaces…".to_string(), false, "compare-reading").into_element(),
        }
    }))
}

fn centered(text: String, bad: bool, test_id: &str) -> View {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .p(px(sp::XL))
        .child(ui(text).text_size(px(font::MD)).whitespace_normal().text_color(rgb(if bad { pal::ERROR.get() } else { pal::FAINT.get() })).test_id(test_id))
}

/// The tab once the two sides are worked out.
fn body(w: Ws, id: u64, o: Arc<Outcome>) -> View {
    let tab = computed(move || w.cmp.tabs.with(|m| m.get(&id).map(|t| (t.only_differences, t.open.clone())).unwrap_or_default()));
    let shown = {
        let o = o.clone();
        computed(move || {
            let (only, open) = tab.get();
            layout(&o.cmp, only, &open)
        })
    };
    let at = computed(move || w.cmp.tabs.with(|m| m.get(&id).and_then(|t| t.at)));

    on_key_with("n", KeyOptions::default(), move |_| super::step(w, id, true));
    on_key_with("shift+n", KeyOptions::default(), move |_| super::step(w, id, false));
    on_key_with("enter", KeyOptions::default(), move |_| super::open_line(w, id));

    let rows = {
        let o = o.clone();
        list(move || shown.with(|v| v.len()), move |ix| {
            let o = o.clone();
            let item = computed(move || shown.with(|v| v.get(ix.index()).cloned()));
            view().child(dynamic(move || match item.get() {
                Some(Shown::Row(r)) => row_view(w, id, o.clone(), r, at).into_element(),
                Some(Shown::Fold(range)) => fold_view(w, id, range).into_element(),
                None => view().into_element(),
            }))
        })
        .estimated_item_size(px(size::ROW_H))
        .element_ref(&w.cmp.list)
        .flex_1()
        .min_h(px(0.0))
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(toolbar(w, id, o.clone()))
        .child(headers(w, id, o.clone()))
        .child(rows)
        .child(legend())
}

// ----- the top: where the Runs part, and the controls ----------------------------------------

fn toolbar(w: Ws, id: u64, o: Arc<Outcome>) -> View {
    let n = o.cmp.differences.len();
    let says = match &o.summary {
        None => "The two runs are the same".to_string(),
        Some(s) => {
            let what = match s.kind {
                RowKind::LeftOnly => format!("only in {} #{}: {}", o.left.name, o.left.run_no, s.message),
                RowKind::RightOnly => format!("only in {} #{}: {}", o.right.name, o.right.run_no, s.message),
                RowKind::Level => match s.levels {
                    Some((a, b)) => format!("LEVEL {} → {}: {}", level_name(a), level_name(b), s.message),
                    None => s.message.clone(),
                },
                RowKind::Same => s.message.clone(),
            };
            match s.dt {
                Some(_) => format!("Differs from {} · {what}", plus(s.dt)),
                None => format!("Differs from the first line · {what}"),
            }
        }
    };
    let counter = computed(move || {
        let k = w.cmp.tabs.with(|m| m.get(&id).and_then(|t| t.difference));
        match (n, k) {
            (0, _) => String::new(),
            (n, Some(k)) => format!("{} / {n}", k + 1),
            (n, None) => format!("– / {n}"),
        }
    });
    let only = move || w.cmp.tabs.with(|m| m.get(&id).is_some_and(|t| t.only_differences));
    view()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .px(px(sp::XL))
        .py(px(sp::MD))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .child(view().flex_1().min_w(px(0.0)).child(ui(says).truncate().text_size(px(font::LG)).text_color(rgb(pal::FG.get())).test_id("compare-summary")))
        .child(mono(move || counter.get()).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())).test_id("compare-counter"))
        .child(action_btn_state("Previous Difference", "compare-prev", false, n > 0, move || super::step(w, id, false)))
        .child(action_btn_state("Next Difference", "compare-next", false, n > 0, move || super::step(w, id, true)))
        .child(soft_toggle("Only differences", "compare-only", only, move || w.cmp.update(id, |t: &mut Tab| t.only_differences = !t.only_differences)))
        .child(action_btn_state("Swap sides", "compare-swap", false, true, move || swap(w, id)))
}

/// Swap sides: the two sides change places and the comparison is made again.
fn swap(w: Ws, id: u64) {
    w.cmp.specs.update(|v| {
        if let Some(s) = v.iter_mut().find(|s| s.id == id) {
            std::mem::swap(&mut s.left, &mut s.right);
        }
    });
    w.cmp.update(id, |t| {
        t.difference = None;
        t.at = None;
        t.open.clear();
    });
    super::compute(w, id, true);
}

/// The head of each side: its Log Space and Run, the cut notice, and "New lines · Update".
fn headers(w: Ws, id: u64, o: Arc<Outcome>) -> View {
    view().flex_none().flex_row().gap(px(SIDE_GAP)).child(header(w, id, o.clone(), Pane::Left)).child(header(w, id, o, Pane::Right))
}

fn header(w: Ws, id: u64, o: Arc<Outcome>, pane: Pane) -> View {
    let tag = if pane == Pane::Left { "left" } else { "right" };
    let b = o.built(pane);
    let mut parts = vec![b.name.clone(), format!("Run #{}", b.run_no)];
    if !b.run.start_text.is_empty() {
        parts.push(b.run.start_text.clone());
    }
    parts.push(plural(b.side.lines.len(), "line"));
    let mut head = view()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(sp::XS))
        .px(px(sp::XL))
        .py(px(sp::SM))
        .bg(rgb(pal::CHROME.get()))
        .test_id(&format!("compare-head-{tag}"))
        .child(ui(parts.join(" · ")).truncate().text_size(px(font::MD)).font_weight(font::weight::medium()).text_color(rgb(pal::FG2.get())));
    if b.side.truncated {
        head = head.child(ui("Cut at 10,000 lines — narrow the Filter").text_size(px(font::SM)).text_color(rgb(pal::WARN_TEXT.get())).test_id(&format!("compare-cut-{tag}")));
    }
    let o2 = o.clone();
    head.child(dynamic(move || {
        if super::has_new_lines(w, &o2, pane) {
            text_btn("New lines · Update", format!("compare-update-{tag}"), move || super::compute(w, id, true)).into_element()
        } else {
            view().into_element()
        }
    }))
}

// ----- the rows ------------------------------------------------------------------------------

/// One row: the two halves.
fn row_view(w: Ws, id: u64, o: Arc<Outcome>, r: usize, at: Memo<Option<(usize, Pane)>>) -> View {
    let row = o.cmp.rows[r];
    // The values of equal lines that differ (yellow); none on a row that is a difference already.
    let values = match (row.kind, row.left, row.right) {
        (RowKind::Same, Some(l), Some(rr)) => differing_values(&o.left.side.lines[l].message, &o.right.side.lines[rr].message),
        _ => (Vec::new(), Vec::new()),
    };
    view()
        .flex_row()
        .gap(px(SIDE_GAP))
        .h(px(size::ROW_H))
        .child(half(w, id, &o, r, Pane::Left, row.left, row.kind, values.0, at))
        .child(half(w, id, &o, r, Pane::Right, row.right, row.kind, values.1, at))
}

#[allow(clippy::too_many_arguments)]
fn half(w: Ws, id: u64, o: &Outcome, r: usize, pane: Pane, line: Option<usize>, kind: RowKind, values: Vec<std::ops::Range<usize>>, at: Memo<Option<(usize, Pane)>>) -> View {
    let tag = if pane == Pane::Left { "left" } else { "right" };
    let selected = move || at.get() == Some((r, pane));
    let border = move || rgb(if selected() { pal::ACCENT_RING.get() } else { pal::BG.get() });
    let mut cell = view()
        .flex_1()
        .min_w(px(0.0))
        .h(px(size::ROW_H))
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .px(px(sp::MD))
        .border_1()
        .border_color(border)
        .overflow_hidden()
        .test_id(&format!("compare-{tag}-{r}"))
        .on_press(move || {
            w.cmp.update(id, |t| {
                t.at = Some((r, pane));
            });
            // Choosing a row of a difference makes it the one N and ⇧N go on from.
            if let Some(o) = w.cmp.tab(id).outcome {
                let d = o.cmp.difference_of(r);
                w.cmp.update(id, |t| t.difference = d);
            }
        });
    let Some(i) = line else {
        // Nothing on this side: a blank, grey where the other side has the line.
        return cell.bg(rgb(pal::CHROME.get()));
    };
    let b = o.built(pane);
    let l = &b.side.lines[i];
    let differs = kind.is_difference();
    cell = cell.bg(rgb(if differs { pal::ERROR_SOFT.get() } else { pal::BG.get() }));
    cell = cell
        .child(mono(plus(l.dt)).w(px(DT_W)).flex_none().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())))
        .child(mono(level_name(l.level)).w(px(LEVEL_W)).flex_none().text_size(px(font::SM)).text_color(rgb(crate::file::level_color(l.level))));
    cell = cell.child(message(&l.message, &values));
    if !b.side.lines[i].source.is_empty() {
        cell = cell.child(ui(l.source.clone()).flex_none().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
    }
    // The chosen cell offers Open Line.
    cell.child(dynamic(move || {
        if selected() {
            text_btn("Open Line", format!("compare-open-{tag}-{r}"), move || super::open_line(w, id)).into_element()
        } else {
            view().into_element()
        }
    }))
}

/// A message, with the values that differ on a yellow ground.
fn message(text: &str, values: &[std::ops::Range<usize>]) -> View {
    let mut row = view().flex_1().min_w(px(0.0)).flex_row().overflow_hidden();
    let plain = |s: &str| mono(s.to_string()).flex_none().text_size(px(font::MD)).text_color(rgb(pal::FG.get()));
    if values.is_empty() {
        return view().flex_1().min_w(px(0.0)).overflow_hidden().child(mono(text.to_string()).text_size(px(font::MD)).text_color(rgb(pal::FG.get())).truncate());
    }
    let mut at = 0;
    for v in values {
        if v.start < at || v.end > text.len() || !text.is_char_boundary(v.start) || !text.is_char_boundary(v.end) {
            continue;
        }
        if v.start > at {
            row = row.child(plain(&text[at..v.start]));
        }
        row = row.child(plain(&text[v.clone()]).bg(rgb(pal::WARN_SOFT.get())));
        at = v.end;
    }
    if at < text.len() {
        row = row.child(plain(&text[at..]));
    }
    row
}

/// Equal rows folded into one line: a press opens them.
fn fold_view(w: Ws, id: u64, range: std::ops::Range<usize>) -> View {
    let start = range.start;
    row_btn()
        .h(px(size::ROW_H))
        .px(px(sp::XL))
        .gap(px(sp::SM))
        .bg(rgb(pal::CHROME.get()))
        .test_id(&format!("compare-fold-{start}"))
        .on_press(move || {
            w.cmp.update(id, |t| {
                t.open.insert(start);
            })
        })
        .child(icon(ic::CHEV_RIGHT, size::ICON_XS).text_color(rgb(pal::MUTED.get())))
        .child(ui(format!("{} equal rows", range.len())).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
}

/// What the colors mean, and the keys.
fn legend() -> View {
    view()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::LG))
        .px(px(sp::XL))
        .py(px(sp::SM))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("compare-legend")
        .child(chip("On one side only, or another LEVEL", pal::ERROR.get(), pal::ERROR_SOFT.get()))
        .child(chip("Same line, other values", pal::WARN_TEXT.get(), pal::WARN_SOFT.get()))
        .child(spacer())
        .child(key_cap("N"))
        .child(ui("next").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
        .child(key_cap("⇧N"))
        .child(ui("previous").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
        .child(key_cap("⏎"))
        .child(ui("Open Line").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
}

// ----- scrolling -----------------------------------------------------------------------------

/// Brings row `row` of the comparison into view (its place in the rows shown: folds and
/// left-out rows count as one line or none).
pub fn scroll_to_row(w: Ws, id: u64, row: usize) {
    let tab = w.cmp.tab(id);
    let Some(o) = tab.outcome else { return };
    let shown = layout(&o.cmp, tab.only_differences, &tab.open);
    if let Some(at) = place_of(&shown, row) {
        w.cmp.list.scroll_to_index(at as u32, percentage(0.3), px(0.0), false);
    }
}
