//! The Inspector: the current line exactly as stored, in full. It sits where
//! `panels` puts it (a tab of the Bottom View by default); its tab says the
//! file, the line and the file's whole path.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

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
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG)).test_id("inspector").child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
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
