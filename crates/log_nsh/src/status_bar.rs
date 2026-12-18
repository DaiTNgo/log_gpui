//! The status bar under the left dock and the center.

use crate::kit::*;
use crate::palette_ui::key_label;
use crate::state::*;
use crate::time_delta::{SCAN_NOW, Span, selection_span, selection_span_quick};
use nsh_core::prelude::*;

/// The status bar of the tab shown: Settings and a Log Format have only the dock
/// icons and what the app says; the start page (no tab open) has them and says so, nothing more.
pub fn status_bar(w: Ws) -> View {
    let only_docks = computed(move || w.page.with(|p| matches!(p, Some(Page::Settings | Page::LogFormat(_) | Page::Command(_) | Page::Compare(_)))));
    let start = computed(move || w.page.with(|p| p.is_none()) && w.tabs.with(|v| v.is_empty()));
    view().flex_none().child(dynamic(move || {
        if only_docks.get() {
            // What the app says shows here too (Copy connection config on Settings › Agents).
            docks_bar(w).child(spacer()).child(toast_view(w))
        } else if start.get() {
            docks_bar(w)
                .child(vsep())
                .child(view().flex_row().items_center().gap(px(sp::SM)).ml(px(sp::SM)).child(dot(pal::GHOST.get(), size::DOT)).child(ui("No Log Space").text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get()))))
                // What the app says shows here too (a Log Space removed, with Undo; a file that could not open).
                .child(spacer())
                .child(toast_view(w))
        } else {
            log_status_bar(w)
        }
    }))
}

/// The status bar's own box: a `kit::small_bar` with a top line, on CHROME.
fn bar() -> View {
    small_bar(true).gap(px(sp::XS)).bg(rgb(pal::CHROME.get())).test_id("statusbar")
}

fn docks_bar(w: Ws) -> View {
    let Ws { left, .. } = w;
    let dock = |p: LeftPanel, path: &'static str, label: &'static str, id: &'static str| {
        bar_btn(path, label, id, move || left.get() == Some(p), move || left.set(if left.get() == Some(p) { None } else { Some(p) }))
    };
    bar()
        .child(dock(LeftPanel::Spaces, ic::SPACES, "Log Spaces", "dock-spaces"))
        .child(dock(LeftPanel::Devices, ic::DEVICES, "Devices", "dock-devices"))
        .child(dock(LeftPanel::Commands, ic::COMMANDS, "Commands", "dock-commands"))
}

/// What the status bar says of the Log Space shown, as text: the Live state
/// ("Live · prod-2", "Paused", "Reconnecting…"), "Static · 3 files", or "No
/// Log Space". Untracked (for the MCP Server's `get_state`).
pub fn state_label(w: Ws) -> String {
    untracked(|| {
        if let Some((_, _, info)) = crate::live::shown(w) {
            return crate::live::ui::state_text(&info).0;
        }
        w.file.with(|f| match f {
            Some(f) => format!("Static · {}", plural(f.space.files.len(), "file")),
            None => "No Log Space".to_string(),
        })
    })
}

fn log_status_bar(w: Ws) -> View {
        let Ws { file, stats, selected, left, side, focus_open, .. } = w;
    let line_count = move || w.line_count();
    let sel = selection_delta(w);
    // Whether the tab is live, as a memo: the state text below is made again when that
    // changes, not on every change of what `shown` carries (a Live batch's Info).
    let live = computed(move || crate::live::shown(w).is_some());
    let dock = |p: LeftPanel, path: &'static str, label: &'static str, id: &'static str| {
        bar_btn(path, label, id, move || left.get() == Some(p), move || left.set(if left.get() == Some(p) { None } else { Some(p) }))
    };
    let counts = move |error: bool| {
        row_btn()
            .gap(px(sp::SM))
            .px(px(sp::SM))
            .py(px(sp::XXS))
            .rounded(px(radius::MD))
            .label(if error { "Errors — go to the next one" } else { "Warnings — go to the next one" })
            .on_press(move || {
                let _ = crate::palette_ui::jump_marked(&crate::cmd_ctx::Ctx::shown(w), if error { crate::file::ERROR_MARK } else { crate::file::WARN_MARK }, true);
            })
            .test_id(if error { "errors" } else { "warnings" })
            .child(view().w(px(size::DOT)).h(px(size::DOT)).rounded(px(if error { 1.0 } else { radius::FULL })).bg(rgb(if error { pal::ERROR.get() } else { pal::WARN_DOT.get() })))
            .child(
                ui(move || SharedString::from(stats.with(|s| s.as_ref().map_or("–".to_string(), |s| fmt_count(if error { s.errors } else { s.warns })))))
                    .text_size(px(font::MONO))
                    .text_color(rgb(pal::FG2.get())),
            )
    };
    bar()
        .child(dock(LeftPanel::Spaces, ic::SPACES, "Log Spaces", "dock-spaces"))
        .child(dock(LeftPanel::Devices, ic::DEVICES, "Devices", "dock-devices"))
        .child(dock(LeftPanel::Commands, ic::COMMANDS, "Commands", "dock-commands"))
        .child(vsep())
        .child(counts(true))
        .child(counts(false))
        .child(vsep())
        // The Filter chip before the state text: "Reconnecting … in 4 s" ticks
        // and must not push it (ticket 14, row 3).
        .child(crate::right_dock::filter_chip(w))
        // A Live Log Space says how it reads (Live · prod-2, Paused, Reconnecting).
        .child(dynamic(move || if live.get() { crate::live::ui::status_chips(w) } else { view().flex_row().items_center().gap(px(sp::SM)).ml(px(sp::SM)).child(dot(pal::GHOST.get(), size::DOT)).child(
            ui(move || {
                SharedString::from(file.with(|f| match f {
                    Some(f) => format!("Static · {}", plural(f.space.files.len(), "file")),
                    None => "No Log Space".to_string(),
                }))
            })
            .text_size(px(font::MONO))
            .text_color(rgb(pal::FG2.get())),
        ) }))
        .child(spacer())
        .child(toast_view(w))
        // Where the selection is among the Matches of Search.
        .child(when(move || crate::search::position(w).is_some(), move || {
            mono(move || SharedString::from(crate::search::position(w).unwrap_or_default())).mr(px(sp::XL)).text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())).test_id("match-pos")
        }))
        // The line info is right-aligned in a box of at least `INFO_MIN_W`, so
        // what is left of it (the match position, the toast) stays put as the
        // numbers grow or the mode changes (ticket 14, row 4).
        .child(view().min_w(px(INFO_MIN_W)).flex_none().flex_row().justify_end().test_id("info-slot").child(
            mono(move || {
                // A Line Selection of two lines or more: how many, and the Δt between them.
                SharedString::from(match (sel.get(), selected.get()) {
                    (Some((count, Some(span))), _) => format!("{} lines · Δt {}", spaced(count), span.text()),
                    (Some((count, None)), _) => format!("{} lines", spaced(count)),
                    (None, Some(n)) => format!("{} of {}", spaced(n + 1), spaced(line_count())),
                    (None, None) => format!("{} lines", spaced(line_count())),
                })
            })
            .text_size(px(font::SM))
            .text_color(rgb(pal::MUTED.get()))
            .test_id("info"),
        ))
        // The Log Format of the shown space, like a language picker: opens a menu of formats, with Log Format settings… at its end.
        .child(
            pressable()
                .ml(px(sp::XL))
                .px(px(sp::MD))
                .py(px(sp::XXS))
                .rounded(px(radius::MD))
                .label("The Log Format this Log Space reads with")
                .test_id("log-format")
                .on_press(move || crate::log_format_ui::choose_shown_format(w))
                .child(ui(move || SharedString::from(crate::log_format_ui::space_format(w).unwrap_or_else(|| "Auto-detect".to_string()))).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get()))),
        )
        // Follow on a Live Log Space, after the Log Format, in a slot of its
        // own that is there on every tab (empty on a Static one or while
        // paused): "Following", "Follow ↓ 1,204 new" or nothing move nothing
        // else (ticket 14, row 1).
        .child(view().min_w(px(FOLLOW_SLOT_W)).flex_none().flex_row().items_center().test_id("follow-slot").child(crate::live::ui::follow_chip(w)))
        .child(vsep())
        // The Bottom View (⌘J), highlighted while it shows.
        .child(bar_btn(BOTTOM_VIEW, format!("Bottom View  {} — Focus, Bookmarks, Terminal, Inspector", key_label("mod+j")), "bottom-view", move || focus_open.get(), move || crate::bottom::toggle(w)))
        // Only while the right dock is hidden: when it shows, its footer's hide button sits in this corner.
        .child(when(move || !side.get(), move || bar_btn(ic::RIGHT_DOCK, format!("Show the right dock: Filter, Highlights, Columns  {}", key_label("mod+alt+b")), "dock-right", || false, move || side.set(true))))
}

/// The Line Selection while it has two lines or more: how many, and the
/// span between its earliest and latest timestamps (None without any, or
/// while a big selection is read in the background).
fn selection_delta(w: Ws) -> Signal<Option<(usize, Option<Span>)>> {
    let sel = signal(None);
    let seq = signal(0u64);
    effect(move || {
        let rows = w.marks.lines.get();
        // The build, not the file: the lines selected stay as they are while a Live batch adds rows at the end.
        w.build.get();
        untracked(|| {
            let sp = w.file.get();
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

/// The advance of one cell of the line info's text (`font::SM` monospace),
/// scaled from the 12 pt cell of `font::MONO_CHAR_W`.
const INFO_CHAR_W: f32 = font::SM * (font::MONO_CHAR_W / font::MONO);
/// The line info's least width: 24 cells, room for "999 999 of 9 999 999"
/// and "12 345 lines · Δt 12.3 s". One of a kind.
const INFO_MIN_W: f32 = 24.0 * INFO_CHAR_W;
/// The Follow slot's least width: its separator and a chip that says
/// "Follow ↓ 99,999 new". One of a kind.
const FOLLOW_SLOT_W: f32 = 140.0;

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
        .gap(px(sp::MD))
        .mr(px(sp::XL))
        // The note gives way first when the bar is tight, so the reserved
        // slots after it (line info, Follow) never push the buttons at the
        // right end under the right dock's footer.
        .min_w(px(0.0))
        .flex_shrink(1.0)
        .overflow_hidden()
        .test_id("toast")
        .child(ui(move || SharedString::from(toast.with(|t| t.as_ref().map(|t| t.text.clone()).unwrap_or_default()))).truncate().min_w(px(0.0)).flex_shrink(1.0).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())))
        .child(when(move || button() == Some(ToastButton::Undo), move || {
            pressable()
                .px(px(sp::SM))
                .py(px(1.0))
                .rounded(px(radius::MD))
                .test_id("undo")
                .on_press(undo)
                .flex_row()
                .gap(px(sp::SM))
                .child(ui("Undo").text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get())).font_weight(font::weight::semibold()))
                .child(ui(key_label("mod+z")).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
        }))
        .child(when(move || matches!(button(), Some(ToastButton::Act(_))), move || {
            pressable()
                .px(px(sp::SM))
                .py(px(1.0))
                .rounded(px(radius::MD))
                .test_id("toast-action")
                .on_press(move || w.toast_act())
                .child(ui(move || SharedString::from(match button() { Some(ToastButton::Act(a)) => a.label(), _ => "" })).text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get())).font_weight(font::weight::semibold()))
        }))
})
}
