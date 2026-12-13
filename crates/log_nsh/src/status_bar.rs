//! The status bar under the left dock and the center.

use crate::kit::*;
use crate::state::*;
use crate::time_delta::{SCAN_NOW, Span, selection_span, selection_span_quick};
use nsh_core::prelude::*;

/// The status bar of the tab shown: Settings and a Log Format have only the dock
/// icons; the start page (no tab open) has them and says so, nothing more.
pub fn status_bar(w: Ws) -> View {
    let only_docks = computed(move || w.page.with(|p| matches!(p, Some(Page::Settings | Page::LogFormat(_) | Page::Command(_)))));
    let start = computed(move || w.page.with(|p| p.is_none()) && w.tabs.with(|v| v.is_empty()));
    view().flex_none().child(dynamic(move || {
        if only_docks.get() {
            docks_bar(w)
        } else if start.get() {
            docks_bar(w)
                .child(vsep())
                .child(view().flex_row().items_center().gap(px(6.0)).ml(px(6.0)).child(dot(pal::GHOST.get(), 7.0)).child(ui("No Log Space").text_size(px(12.0)).text_color(rgb(pal::MUTED.get()))))
                // What the app says shows here too (a Log Space removed, with Undo; a file that could not open).
                .child(spacer())
                .child(toast_view(w))
        } else {
            log_status_bar(w)
        }
    }))
}

fn docks_bar(w: Ws) -> View {
    let Ws { left, .. } = w;
    let dock = |p: LeftPanel, path: &'static str, label: &'static str, id: &'static str| {
        icon_btn(path, label, id, move || left.get() == Some(p), move || left.set(if left.get() == Some(p) { None } else { Some(p) }))
    };
    view()
        .h(px(28.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .bg(rgb(pal::CHROME.get()))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("statusbar")
        .child(dock(LeftPanel::Spaces, ic::SPACES, "Log Spaces", "dock-spaces"))
        .child(dock(LeftPanel::Devices, ic::DEVICES, "Devices", "dock-devices"))
        .child(dock(LeftPanel::Commands, ic::COMMANDS, "Commands", "dock-commands"))
}

fn log_status_bar(w: Ws) -> View {
        let Ws { file, stats, selected, left, side, focus_open, .. } = w;
    let line_count = move || w.line_count();
    let sel = selection_delta(w);
    let dock = |p: LeftPanel, path: &'static str, label: &'static str, id: &'static str| {
        icon_btn(path, label, id, move || left.get() == Some(p), move || left.set(if left.get() == Some(p) { None } else { Some(p) }))
    };
    let counts = move |error: bool| {
        view()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .px(px(6.0))
            .py(px(2.0))
            .rounded(px(4.0))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER.get())))
            .label(if error { "Errors — go to the next one" } else { "Warnings — go to the next one" })
            .on_press(move || crate::palette_ui::jump_marked(w, if error { crate::file::ERROR_MARK } else { crate::file::WARN_MARK }, true))
            .test_id(if error { "errors" } else { "warnings" })
            .child(view().w(px(7.0)).h(px(7.0)).rounded(px(if error { 1.0 } else { 4.0 })).bg(rgb(if error { pal::ERROR.get() } else { pal::WARN_DOT.get() })))
            .child(
                ui(move || SharedString::from(stats.with(|s| s.as_ref().map_or("–".to_string(), |s| fmt_count(if error { s.errors } else { s.warns })))))
                    .text_size(px(12.0))
                    .text_color(rgb(pal::FG2.get())),
            )
    };
    view()
        .h(px(28.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .bg(rgb(pal::CHROME.get()))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("statusbar")
        .child(dock(LeftPanel::Spaces, ic::SPACES, "Log Spaces", "dock-spaces"))
        .child(dock(LeftPanel::Devices, ic::DEVICES, "Devices", "dock-devices"))
        .child(dock(LeftPanel::Commands, ic::COMMANDS, "Commands", "dock-commands"))
        .child(vsep())
        .child(counts(true))
        .child(counts(false))
        .child(vsep())
        // A Live Log Space says how it reads (Live · prod-2, Paused, Reconnecting).
        .child(dynamic(move || if crate::live::shown(w).is_some() { crate::live::ui::status_chips(w) } else { view().flex_row().items_center().gap(px(6.0)).ml(px(6.0)).child(dot(pal::GHOST.get(), 7.0)).child(
            ui(move || {
                SharedString::from(file.with(|f| match f {
                    Some(f) => format!("Static · {} file{}", f.space.files.len(), if f.space.files.len() == 1 { "" } else { "s" }),
                    None => "No Log Space".to_string(),
                }))
            })
            .text_size(px(12.0))
            .text_color(rgb(pal::FG2.get())),
        ) }))
        .child(crate::right_dock::filter_chip(w))
        .child(spacer())
        .child(toast_view(w))
        // Where the selection is among the Matches of Search.
        .child(when(move || crate::search::position(w).is_some(), move || {
            mono(move || SharedString::from(crate::search::position(w).unwrap_or_default())).mr(px(12.0)).text_size(px(11.5)).text_color(rgb(pal::ACCENT.get())).test_id("match-pos")
        }))
        .child(
            mono(move || {
                // A Line Selection of two lines or more: how many, and the Δt between them.
                SharedString::from(match (sel.get(), selected.get()) {
                    (Some((count, Some(span))), _) => format!("{} lines · Δt {}", spaced(count), span.text()),
                    (Some((count, None)), _) => format!("{} lines", spaced(count)),
                    (None, Some(n)) => format!("{} of {}", spaced(n + 1), spaced(line_count())),
                    (None, None) => format!("{} lines", spaced(line_count())),
                })
            })
            .text_size(px(11.5))
            .text_color(rgb(pal::MUTED.get()))
            .test_id("info"),
        )
        // The Log Format of the shown space, like a language picker: opens its editor.
        .child(
            view()
                .ml(px(12.0))
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .label("The Log Format this Log Space reads with")
                .test_id("log-format")
                .on_press(move || crate::log_format_ui::open_space_format(w))
                .child(ui(move || SharedString::from(crate::log_format_ui::space_format(w).unwrap_or_else(|| "Auto-detect".to_string()))).text_size(px(12.0)).text_color(rgb(pal::FG2.get()))),
        )
        // Follow on a Live Log Space, after the Log Format.
        .child(crate::live::ui::follow_chip(w))
        .child(vsep())
        // The Bottom View (⌘J), highlighted while it shows.
        .child(icon_btn(BOTTOM_VIEW, "Bottom View  ⌘J — Focus, Bookmarks, Terminal, Inspector", "bottom-view", move || focus_open.get(), move || crate::bottom::toggle(w)))
        // Only while the right dock is hidden: when it shows, its footer's hide button sits in this corner.
        .child(when(move || !side.get(), move || icon_btn(ic::RIGHT_DOCK, "Show the right dock: Filter, Highlights, Columns  ⌘⌥B", "dock-right", || false, move || side.set(true))))
}

/// The Line Selection while it has two lines or more: how many, and the
/// span between its earliest and latest timestamps (None without any, or
/// while a big selection is read in the background).
fn selection_delta(w: Ws) -> Signal<Option<(usize, Option<Span>)>> {
    let sel = signal(None);
    let seq = signal(0u64);
    effect(move || {
        let rows = w.marks.lines.get();
        let sp = w.file.get();
        untracked(|| {
            let g = seq.get() + 1;
            seq.set(g);
            let Some(sp) = sp.filter(|_| rows.len() >= 2) else { return sel.set(None) };
            let count = rows.len();
            if count <= SCAN_NOW {
                return sel.set(Some((count, selection_span(&sp.space, &rows))));
            }
            // A run of lines of one file: its ends are enough; else read it all, in the background.
            if let Some(span) = selection_span_quick(&sp.space, &rows) {
                return sel.set(Some((count, span)));
            }
            sel.set(Some((count, None)));
            spawn(async move {
                let space = sp.space.clone();
                let Ok(span) = blocking(move || selection_span(&space, &rows)).await else { return };
                if seq.try_get() == Some(g) {
                    sel.try_set(Some((count, span)));
                }
            });
        });
    });
    sel
}

const BOTTOM_VIEW: &str = "M2 3h12v10H2z M2 9.5h12";

/// The note the app says (with Undo, or another button), at the right of the status bar.
fn toast_view(w: Ws) -> impl IntoElement {
    let Ws { toast, .. } = w;
    let undo = move || w.undo();
    let button = move || toast.with(|t| t.as_ref().and_then(|t| t.button.clone()));
    when(move || toast.with(|t| t.is_some()), move || {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .mr(px(12.0))
        .test_id("toast")
        .child(ui(move || SharedString::from(toast.with(|t| t.as_ref().map(|t| t.text.clone()).unwrap_or_default()))).text_size(px(12.0)).text_color(rgb(pal::FG2.get())))
        .child(when(move || button() == Some(ToastButton::Undo), move || {
            view()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .test_id("undo")
                .on_press(undo)
                .flex_row()
                .gap(px(5.0))
                .child(ui("Undo").text_size(px(12.0)).text_color(rgb(pal::ACCENT.get())).font_weight(FontWeight(600)))
                .child(ui("⌘Z").text_size(px(11.0)).text_color(rgb(pal::FAINT.get())))
        }))
        .child(when(move || matches!(button(), Some(ToastButton::Act(_))), move || {
            view()
                .px(px(6.0))
                .py(px(1.0))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .test_id("toast-action")
                .on_press(move || w.toast_act())
                .child(ui(move || SharedString::from(match button() { Some(ToastButton::Act(a)) => a.label(), _ => "" })).text_size(px(12.0)).text_color(rgb(pal::ACCENT.get())).font_weight(FontWeight(600)))
        }))
})
}
