//! The Parsed View: its grid of rows, the column headers above it and the overview ruler beside it.

use crate::file::ParsedRow;
use crate::kit::*;
use crate::search::{Compiled, painted, painted_colored};
use crate::state::*;
use nsh_core::prelude::*;
use std::sync::{Arc, Mutex};

pub const ROW_H: f32 = 22.0;
const BLOCK: usize = 64;

/// One aligned block of parsed rows of one space, so a screen of rows is one read, not one per row.
#[derive(Default)]
pub(crate) struct Cache {
    space: u64,
    start: usize,
    rows: Vec<ParsedRow>,
    valid: bool,
}

pub(crate) fn with_row<T>(cache: &Mutex<Cache>, sp: &SharedSpace, n: usize, f: impl FnOnce(&Cache, usize) -> T) -> T {
    let mut c = cache.lock().unwrap();
    let start = n / BLOCK * BLOCK;
    if !c.valid || c.start != start || c.space != sp.key() {
        c.space = sp.key();
        c.start = start;
        c.valid = true;
        c.rows = sp.space.parsed(start, BLOCK);
    }
    f(&c, n - start)
}

// ----- the Parsed View grid -------------------------------------------------

pub(crate) const COL_GUTTER: f32 = 80.0;
pub(crate) const COL_TIME: f32 = 196.0;
pub(crate) const COL_LEVEL: f32 = 62.0;
pub(crate) const COL_MODULE: f32 = 160.0;
pub(crate) const COL_SOURCE: f32 = 130.0;

/// The gutter: the Error / Warn triangle, then the row number, right-aligned.
pub(crate) fn gutter(n: usize, marker: Option<u32>, selected: bool) -> View {
    let tri = match marker {
        Some(c) => text("▲").text_size(px(7.0)).text_color(rgb(c)),
        None => text("").text_size(px(7.0)),
    };
    view()
        .w(px(COL_GUTTER))
        .h_full()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .pl(px(6.0))
        .pr(px(8.0))
        .bg(rgb(if selected { pal::SELECTED } else { pal::BG }))
        .border_r(px(1.0))
        .border_color(rgb(0xEEF0F3))
        .child(view().w(px(8.0)).items_center().child(tri))
        .child(mono(format!("{}", n + 1)).flex_1().text_right().text_size(px(11.0)).text_color(rgb(if selected { pal::ACCENT } else { pal::GHOST })))
}

pub(crate) fn cell(w: f32) -> View {
    view().w(px(w)).h_full().flex_none().justify_center().px(px(8.0)).overflow_hidden()
}

/// A row; `hl` is the Search whose Matches are painted in its cells.
pub(crate) fn parsed_row(n: usize, r: &ParsedRow, selected: bool, cols: Cols, merged: bool, hl: Option<&Compiled>) -> View {
    let mut row = view()
        .h(px(ROW_H))
        .flex_row()
        .items_center()
        .bg(rgb(if selected { pal::SELECTED } else { pal::BG }))
        .hover(|s| s.bg(rgb(pal::ROW_HOVER)))
        .child(gutter(n, r.marker, selected))
        .child(
            cell(COL_TIME)
                .bg(if selected { rgb(pal::SELECTED) } else { rgba(0) })
                .border_r(px(1.0))
                .border_color(rgb(pal::LINE))
                .child(painted(&r.time, pal::MUTED, hl, selected, &format!("hit-{n}-time")).truncate()),
        );
    if merged && cols.source {
        row = row.child(cell(COL_SOURCE).child(painted(&r.source, 0x7A3EB1, hl, selected, &format!("hit-{n}-source")).truncate()));
    }
    if cols.level {
        row = row.child(cell(COL_LEVEL).child(painted(&r.level, r.level_color, hl, selected, &format!("hit-{n}-level")).font_weight(FontWeight(if r.marker.is_some() { 600 } else { 400 }))));
    }
    if cols.module {
        row = row.child(cell(COL_MODULE).child(painted(&r.tag, 0x1D4FB0, hl, selected, &format!("hit-{n}-module")).truncate()));
    }
    if cols.message {
        row = row.child(view().flex_1().px(px(8.0)).overflow_hidden().child(painted_colored(&r.message, 12.0, hl, selected, &format!("hit-{n}"))));
    }
    row
}

/// The column headers above the grid.
pub(crate) fn column_header(cols: Cols, merged: bool) -> View {
    let head = |name: &'static str, tag: &'static str, w: Option<f32>| {
        let v = view()
            .h_full()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .px(px(8.0))
            .border_r(px(1.0))
            .border_color(rgb(pal::CELL_LINE))
            .child(cap(name))
            .child(text(tag).font_family(SANS).text_size(px(10.0)).text_color(rgb(pal::FAINT)));
        match w {
            Some(w) => v.w(px(w)).flex_none(),
            None => v.flex_1(),
        }
    };
    let mut h = view()
        .h(px(26.0))
        .flex_none()
        .flex_row()
        .bg(rgb(pal::DOCK))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE))
        .test_id("columns")
        .child(view().w(px(COL_GUTTER)).flex_none())
        .child(head("TIMESTAMP", "pinned", Some(COL_TIME)).border_color(rgb(pal::LINE)));
    if merged && cols.source {
        h = h.child(head("SOURCE", "", Some(COL_SOURCE)));
    }
    if cols.level {
        h = h.child(head("LEVEL", "", Some(COL_LEVEL)));
    }
    if cols.module {
        h = h.child(head("MODULE", "", Some(COL_MODULE)));
    }
    if cols.message {
        h = h.child(head("MESSAGE", "", None));
    }
    h
}

/// The Parsed View: every row of the space shown, read a block at a time.
pub fn grid(w: Ws) -> impl IntoElement {
    let Ws { file, selected, cols, list, search, fh, .. } = w;
    let line_count = move || w.line_count();
    let cache = Arc::new(Mutex::new(Cache::default()));
    virtual_list(line_count, move |at| {
        let cache = cache.clone();
        view().h(px(ROW_H)).on_press(move || selected.set(Some(at.index()))).child(dynamic(move || {
            let n = at.index();
            let Some(sp) = file.get() else { return view().h(px(ROW_H)) };
            let sel = selected.get() == Some(n);
            let c = cols.get();
            let m = sp.space.is_merged();
            let hl = search.found.with(|f| f.compiled.clone());
            // A Highlight Rule that matches the row paints its background.
            let paint = fh.paints.with(|p| p.as_ref().and_then(|p| p.color(sp.key(), n)));
            let row = with_row(&cache, &sp, n, |cache, i| match cache.rows.get(i) {
                Some(r) => parsed_row(n, r, sel, c, m, hl.as_deref()),
                None => view().h(px(ROW_H)),
            });
            match paint {
                Some(c) if !sel => row.bg(rgb(c)).test_id(&format!("row-{n}")),
                _ => row.test_id(&format!("row-{n}")),
            }
        }))
    })
    .estimated_item_size(px(ROW_H))
    .size_full()
    .element_ref(&list)
    .test_id("grid")
}

/// The overview ruler: where the errors and warnings are in the whole file, and the Matches of Search.
pub fn ruler(w: Ws) -> impl IntoElement {
    let Ws { stats, search, .. } = w;
    dynamic(move || {
        let mut r = view().w(px(14.0)).h_full().flex_none().relative().bg(rgb(pal::RULER)).border_l(px(1.0)).border_color(rgb(pal::LINE_SOFT)).test_id("ruler");
        if let Some(s) = stats.get() {
            let n = s.buckets.len().max(1) as f32;
            for (i, b) in s.buckets.iter().enumerate() {
                let top = relative(i as f32 / n);
                if b.errors > 0 {
                    r = r.child(view().absolute().left(px(2.0)).w(px(9.0)).h(px(2.0)).top(top).rounded(px(1.0)).bg(rgb(pal::ERROR)));
                } else if b.warns > 0 {
                    r = r.child(view().absolute().left(px(6.0)).w(px(5.0)).h(px(2.0)).top(top).rounded(px(1.0)).bg(rgb(pal::WARN)));
                }
            }
        }
        // The Matches, over the errors: a short amber tick at the left edge.
        let marks = search.found.with(|m| m.marks.clone());
        let n = marks.len().max(1) as f32;
        for (i, _) in marks.iter().enumerate().filter(|(_, on)| **on) {
            r = r.child(view().absolute().left(px(1.0)).w(px(6.0)).h(px(3.0)).top(relative(i as f32 / n)).rounded(px(1.0)).bg(rgb(0xD08A12)).test_id("ruler-match"));
        }
        r
    })
}
