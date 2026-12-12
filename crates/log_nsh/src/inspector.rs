//! The Inspector: the current line exactly as stored, in full. It sits where
//! `panels` puts it (a tab of the Bottom View by default); its tab says the
//! file, the line and the file's whole path. Above the text, the Time band
//! says how long since the lines it is measured from (`time_delta`); it is
//! not part of the text, so selecting all and copying copies the line only.

use crate::kit::*;
use crate::marks::FpTab;
use crate::state::*;
use crate::time_delta::{LOOK_BACK, Looked, Origin, Since, band, look};
use nsh_core::prelude::*;
use std::time::Duration;

/// How long after the current line changes the looks back start: a key
/// held down moves on before they would.
const LOOK_AFTER: Duration = Duration::from_millis(120);

/// "api.log · line 1 204": the file of the selected row (or of a one-file space) and its line.
pub fn where_text(w: Ws) -> Text {
    let Ws { file, selected, .. } = w;
    mono(move || {
        let src = match w.selected_text() {
            Some((_, _, src)) => src,
            None => file.with(|f| f.as_ref().and_then(|f| (f.space.files.len() == 1).then(|| f.space.files[0].name.clone())).unwrap_or_default()),
        };
        let line = selected.get().map_or(String::new(), |n| format!("line {}", spaced(n + 1)));
        SharedString::from(match (src.is_empty(), line.is_empty()) {
            (false, false) => format!("{src} · {line}"),
            (true, _) => line,
            (false, true) => src,
        })
    })
}

/// "~/shop/logs/api.log": the whole path of the file the Inspector shows from
/// (a Live Log Space's file says its Device, "prod-2:/var/log/api.log").
pub fn path_text(w: Ws) -> Text {
    mono(move || {
        let path = w.file.with(|f| {
            let f = f.as_ref()?;
            let i = match w.selected.get() {
                Some(n) => f.space.at(n)?.0,
                None if f.space.files.len() == 1 => 0,
                None => return None,
            };
            f.space.files.get(i).map(|sf| crate::picker::tilde(&sf.path))
        });
        SharedString::from(path.unwrap_or_default())
    })
    .test_id("inspector-path")
}

/// The line shown, in full; its text can be selected, to paint it.
pub fn body(w: Ws) -> View {
    let selected_text = move || w.selected_text();
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG)).test_id("inspector").child(time_band(w)).child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
        let body = view().flex_row().pt(px(10.0)).pb(px(10.0)).pr(px(14.0));
        match selected_text() {
            Some((n, line, _)) => body
                .child(mono(spaced(n + 1)).w(px(64.0)).pr(px(10.0)).text_right().text_size(px(11.0)).text_color(rgb(pal::GHOST)))
                // Its text can be selected, to paint it: M, H, or a right click.
                .child(
                    view()
                        .flex_1()
                        .selectable(true)
                        // Over two lines it offers Copy only: a Marker stays in one line.
                        .selection_menu(move || w.text_menu())
                        .on_text_selection_change({
                            let line = line.clone();
                            move |e: &TextSelectionEvent| w.text_selected(n, "inspector", &line, crate::marks::CellAt::At(0), &e.text, e.start)
                        })
                        .test_id("inspector-text")
                        .child(crate::marks::painted(&line, 12.5, &w.paint_of(n, &line)).whitespace_normal()),
                ),
            None => body.pl(px(64.0)).child(text("Click a line to see all of its text here.").font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::FAINT))),
        }
    })))
}

/// The Time band of the current line: one row per line it is measured from,
/// each a press away (it becomes the current line). The looks back for the
/// same MODULE and the same file run in the background, only while the
/// Inspector is in sight, a moment after the current line last changed; a
/// look for a line no longer current is dropped.
fn time_band(w: Ws) -> View {
    // What the looks back found, and for which view and row.
    let looked: Signal<Option<(SharedSpace, usize, Looked)>> = signal(None);
    let seq = signal(0u64);
    effect(move || {
        let sp = w.file.get();
        let n = w.selected.get();
        let seen = crate::bottom::in_sight(w, FpTab::Inspector);
        untracked(|| {
            let g = seq.get() + 1;
            seq.set(g);
            let (Some(sp), Some(n), true) = (sp, n, seen) else { return };
            if looked.with(|l| l.as_ref().is_some_and(|(s, r, _)| *s == sp && *r == n)) {
                return;
            }
            set_timeout(LOOK_AFTER, move || {
                if seq.try_get() != Some(g) {
                    return;
                }
                spawn(async move {
                    let space = sp.space.clone();
                    let Ok(found) = blocking(move || look(&space, n, LOOK_BACK)).await else { return };
                    if seq.try_get() == Some(g) {
                        looked.try_set(Some((sp, n, found)));
                    }
                });
            });
        });
    });
    view().flex_none().child(dynamic(move || {
        let (Some(sp), Some(n)) = (w.file.get(), w.selected.get()) else { return view() };
        // Live: since the last Break above (Breaks are drawn on the merged view only).
        let origin = match crate::live::shown(w) {
            Some((_, None, info)) => Origin::Break(info.breaks.range(..=n).next_back().map(|(r, _)| *r)),
            Some(_) => Origin::Break(None),
            None => Origin::First,
        };
        let found = looked.with(|l| l.as_ref().filter(|(s, r, _)| *s == sp && *r == n).map(|(_, _, l)| *l));
        let rows = band(&sp.space, n, origin, found);
        if rows.is_empty() {
            return view();
        }
        rows.into_iter().fold(
            view().flex_none().gap(px(1.0)).px(px(8.0)).py(px(5.0)).bg(rgb(pal::CHROME)).border_b(px(1.0)).border_color(rgb(pal::LINE)).test_id("time-band"),
            |v, s| v.child(band_row(w, s)),
        )
    }))
}

/// "Since previous DB line   +1.2 s": pressed, its line becomes the current line.
fn band_row(w: Ws, s: Since) -> View {
    let to = s.mark.row();
    let id = s.kind.test_id();
    let row = view()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .px(px(6.0))
        .py(px(1.0))
        .rounded(px(4.0))
        .test_id(id)
        .child(ui(s.label).flex_1().min_w(px(0.0)).truncate().font_family(SANS).text_size(px(11.5)).text_color(rgb(pal::MUTED)))
        .child(mono(s.mark.text()).text_size(px(11.5)).text_color(rgb(if to.is_some() { pal::FG2 } else { pal::FAINT })).test_id(&format!("{id}-value")));
    match to {
        Some(to) => row.cursor_pointer().hover(|st| st.bg(rgb(pal::HOVER))).label("Go to the line it is measured from").on_press(move || w.show_line(to)),
        None => row,
    }
}
