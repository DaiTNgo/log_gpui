//! What a Live Log Space draws: Pause and Clear in the log tab's top bar,
//! the Breaks above and below the rows (with their buttons), a Break above a
//! row where a file was rotated or the connection came back, the Live state
//! in the status bar, and the ⋯ menu's Live items.

use super::held::{grouped, Top};
use super::{FileInfo, Info};
use crate::actions::{Item, Target};
use crate::device::Follow;
use crate::kit::*;
use crate::os_words::shown_device_here;
use crate::state::*;
use nsh_core::element::desktop::{popup_menu, MenuItem};
use nsh_core::prelude::*;

const PAUSE: &str = "M5.5 3.5v9 M10.5 3.5v9";
const PLAY: &str = "M5 3.5l7.5 4.5-7.5 4.5z";
const CLEAR: &str = "M8 2.5a5.5 5.5 0 1 1 0 11a5.5 5.5 0 0 1 0-11z M4.1 4.1l7.8 7.8";
const MORE: &str = "M8 13.5v-8 M4.5 9L8 5.5l3.5 3.5 M3 2.5h10";
const LOST: &str = "M2 8h4 M10 8h4 M6.5 4.5l3 7";
const BIN: &str = "M3 4.5h10 M6 4.5V3h4v1.5 M4.5 4.5l.7 8.5h5.6l.7-8.5";
/// A Break's icon, a little under `size::ICON` beside its 12 pt text.
const STRIP_ICON: f32 = 13.0;
/// The padding of a Break's buttons.
const ACT_PAD_X: f32 = 9.0; // token-ok: a Break's compact buttons

/// Pause (Resume) and Clear, at the right of the log tab's top bar: only while
/// the tab is live. Their room is kept on every log tab, so Search and Go to
/// time stay where they are between a Static and a Live tab (ticket 15).
pub fn top_buttons(w: Ws) -> View {
    let paused = paused_of(w);
    // Pause and Clear, then Sources (`super::sources`): the room for all of them is kept.
    view()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .ml(px(sp::LG))
        .w(move || {
            // A Terminal Log Space has its own button, in Sources' room; Sources gets room again when it follows files.
            let terminal = super::terminal_ui::is_here(w);
            let (term_w, sources_w) = super::terminal_ui::button_rooms(terminal, terminal && super::terminal::has_files(w));
            Length::from(px(2.0 * size::BTN + sp::XXS + 2.0 * sp::XS + term_w + sources_w))
        })
        .h(px(size::BTN))
        .child(view().flex_none().w(px(2.0 * size::BTN + sp::XXS)).h(px(size::BTN)).child(dynamic(move || {
            let Some(paused) = paused.get() else {
                return view();
            };
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::XXS))
                .child(icon_btn(
                    if paused { PLAY } else { PAUSE },
                    if paused {
                        "Resume — show the lines that waited"
                    } else {
                        "Pause — new lines wait, nothing is lost"
                    },
                    "live-pause",
                    move || paused,
                    move || super::toggle_pause(w),
                ))
                .child(icon_btn(
                    CLEAR,
                    "Clear — drop the lines received so far from this view; the file is unchanged",
                    "live-clear",
                    || false,
                    move || super::clear(w),
                ))
        })))
        .child(super::terminal_ui::button(w))
        .child(super::sources::button(w))
}

/// Whether the Live tab shown is paused (None: no Live tab shows). A memo, so what draws
/// only that is not made again for the rest of the Info a batch changes.
fn paused_of(w: Ws) -> Memo<Option<bool>> {
    computed(move || super::shown(w).map(|(_, _, i)| i.paused.is_some()))
}

/// A Break: a line across the view with its text and buttons.
fn strip(text_: String, glyph: &'static str, amber: bool, id: &str, acts: Vec<View>) -> View {
    let (bg, bc, fg, ic) = if amber {
        (
            pal::WARN_SOFT.get(),
            pal::WARN_EDGE.get(),
            pal::WARN_TEXT.get(),
            pal::WARN_DOT.get(),
        )
    } else {
        (
            pal::ACCENT_WASH.get(),
            pal::ACCENT_WASH_EDGE.get(),
            pal::FG2.get(),
            pal::ACCENT.get(),
        )
    };
    let mut v = view()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .min_h(px(size::SMALL_BAR_H))
        .px(px(sp::XL))
        .py(px(sp::TINY))
        .bg(rgb(bg))
        .border_t(px(1.0))
        .border_b(px(1.0))
        .border_color(rgb(bc))
        .test_id(id)
        .child(icon(glyph, STRIP_ICON).text_color(rgb(ic)))
        .child(
            text(text_)
                .flex_1()
                .min_w(px(0.0))
                .font_family(SANS)
                .text_size(px(font::MONO))
                .text_color(rgb(fg))
                .truncate(),
        );
    for a in acts {
        v = v.child(a);
    }
    v
}

fn act(label: impl Into<SharedString>, id: &str, primary: bool, go: impl Fn() + 'static) -> View {
    view()
        .h(px(size::BTN_SM))
        .px(px(ACT_PAD_X))
        .flex_row()
        .items_center()
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(if primary {
            pal::ACCENT.get()
        } else {
            pal::SEP.get()
        }))
        .bg(rgb(if primary {
            pal::ACCENT.get()
        } else {
            pal::BG.get()
        }))
        .cursor_pointer()
        .test_id(id)
        .on_press(go)
        .child(
            ui(label.into())
                .text_size(px(font::MONO))
                .text_color(rgb(if primary {
                    pal::BG.get()
                } else {
                    pal::FG.get()
                })),
        )
}

/// Load more, with ▾ for another count than the Load More Step. Always the
/// last of a Break's buttons, so it stays at the strip's right end whatever
/// comes before it (ticket 17); while older lines are read it shows off.
fn load_more_button(w: Ws, info: &Info) -> View {
    let step = info.limits.step;
    let full = info.limits.full;
    view()
        .flex_row()
        .gap(px(sp::SM))
        .child(act(
            format!("Load more ({})", grouped(step)),
            "live-load-more",
            true,
            move || super::load_more(w, None),
        ))
        .child(act("▾", "live-load-more-menu", true, move || {
            let mut items = Vec::new();
            for n in [1_000usize, 10_000, 100_000] {
                let hint = if n == step { "  · Load More Step" } else { "" };
                items.push(
                    MenuItem::new(format!("{} lines{hint}", grouped(n)))
                        .on_select(move || super::load_more(w, Some(n))),
                );
            }
            items.push(
                MenuItem::new(format!("Everything up to {} lines", grouped(full)))
                    .on_select(move || super::load_more(w, Some(full))),
            );
            let _ = popup_menu(items);
        }))
}

/// The Break above a file's oldest line held, for each file that has one.
fn top_strip(w: Ws, info: &Info, f: &FileInfo) -> Option<View> {
    let label = f.label.clone();
    let device = f.device.clone();
    let remote_file = match &f.what {
        Follow::File(p) => Some(p.clone()),
        Follow::Command(_) | Follow::Tab(_) | Follow::UrlPattern(_) | Follow::Logcat(_) | Follow::Terminal => None,
    };
    // A browser keeps no older lines: what left the Live Window is gone, so there is nothing to Load more or Open in full.
    let browser = f.what.is_browser();
    // A file followed over adb has no Rotated Files, Load more or Open in full (Open a copy and Download read it whole).
    let adb = matches!(f.what, Follow::File(_)) && w.dev.get(&f.device).is_some_and(|d| d.kind == crate::device::Kind::Adb);
    let open_full = move |id: &str| {
        let (d, p) = (device.clone(), remote_file.clone());
        act("Open in full…", id, true, move || {
            if let Some(p) = &p {
                super::download(w, d.clone(), p.clone());
            }
        })
    };
    Some(match &f.top {
        Top::Start => return None,
        Top::Left if adb => strip(format!("{label} · older lines left the Live Window ({}); Open a copy or Download reads the whole file", grouped(info.limits.window)), ic::UP, false, "live-top", vec![]),
        Top::Limit if adb => strip(format!("{label} · holds {} lines, the Full Read Limit; Open a copy or Download reads the whole file", grouped(info.limits.full)), ic::UP, false, "live-top", vec![]),
        Top::Left if browser => strip(format!("{label} · older lines left the Live Window ({}) and are gone: a browser keeps none", grouped(info.limits.window)), ic::UP, false, "live-top", vec![]),
        Top::Left if f.held < info.limits.window => strip(format!("{label} · read from where the file ended when Live started; older lines are on {}", shown_device_here(&f.device)), ic::UP, false, "live-top", vec![load_more_button(w, info)]),
        Top::Left => strip(format!("{label} · older lines left the window (Live Window {})", grouped(info.limits.window)), ic::UP, false, "live-top", vec![load_more_button(w, info)]),
        Top::Loading { want, got } => strip(
            format!("{label} · reading {} older lines from {}… {} so far", grouped(*want), shown_device_here(&f.device), grouped(*got)),
            MORE,
            false,
            "live-top",
            vec![act("Cancel", "live-load-cancel", false, move || super::cancel_load(w)), load_more_button(w, info).opacity(alpha::DISABLED).pointer_events(PointerEvents::None)],
        ),
        Top::Extended => strip(
            format!("{label} · {} lines held, Extended — new lines no longer push these out", grouped(f.held)),
            ic::UP,
            false,
            "live-top",
            vec![act("Back to Live Window", "live-back-window", false, move || super::back_to_window(w)), load_more_button(w, info)],
        ),
        // The file of the oldest line held, which may be a Rotated File read
        // above the one followed; Load more reads on into the one before it.
        Top::Generation { top, next } => strip(
            format!("{label} · this is line 1 of {top} — {} ({}) is on {}", next.name, log_core::units::format_bytes(next.size), shown_device_here(&f.device)),
            ic::UP,
            false,
            "live-top",
            vec![load_more_button(w, info)],
        ),
        Top::Limit => strip(format!("{label} · holds {} lines, the Full Read Limit", grouped(info.limits.full)), ic::UP, false, "live-top", vec![open_full("live-open-full")]),
        Top::Cleared { at, freed } if browser => strip(format!("{label} cleared {at} — {} lines freed; new console lines come on", grouped(*freed)), BIN, false, "live-top", vec![]),
        Top::Cleared { at, freed } => strip(format!("{label} cleared {at} — {} lines freed; the file on {} is unchanged", grouped(*freed), shown_device_here(&f.device)), BIN, false, "live-top", vec![]),
    })
}

/// The Breaks above the rows (the list's header): older lines, Load more, a cleared file.
pub fn top_break(w: Ws) -> View {
    view().flex_none().child(dynamic(move || {
        let Some((_, None, info)) = super::shown(w) else {
            return view();
        };
        let mut v = view().flex_none();
        for f in &info.files {
            if let Some(s) = top_strip(w, &info, f) {
                v = v.child(s);
            }
        }
        v
    }))
}

/// The Breaks below the rows (the list's footer): a lost connection, Paused.
pub fn bottom_break(w: Ws) -> View {
    view().flex_none().child(dynamic(move || {
        let Some((_, _, info)) = super::shown(w) else { return view() };
        let mut v = view().flex_none();
        for t in &info.trailing {
            v = v.child(strip(t.clone(), ic::CHEV_DOWN, false, "live-break-end", vec![]));
        }
        for f in &info.files {
            if let Some((at, tries, secs)) = &f.lost {
                // Why the last try failed, when the source said (reactive-overlay-close 04).
                let why = f.why.as_ref().map_or(String::new(), |y| format!(" ({y})"));
                v = v.child(strip(
                    format!("{} · connection lost {at} — trying again in {secs} s (try {tries}{why}); lines received so far are kept", shown_device_here(&f.device)),
                    LOST,
                    true,
                    "live-lost",
                    vec![act("Retry now", "live-retry", false, move || super::retry(w))],
                ));
            }
        }
        if let Some(at) = &info.paused {
            v = v.child(strip(
                format!("Paused {at} — {} new lines are waiting; the view, Filter and Bottom View do not change", grouped(info.waiting)),
                PAUSE,
                false,
                "live-paused",
                vec![act("Resume", "live-resume", true, move || super::resume(w))],
            ));
        }
        v
    }))
}

/// What the Break above row `n` of the merged view says (a rotated file, a
/// connection back), if there is one. A row keeps a memo of it: a Live batch
/// that does not change it does not draw the row again.
pub fn row_break_text(w: Ws, n: usize) -> Option<String> {
    w.live.info.with(|m| {
        let id = w
            .file
            .with(|f| f.as_ref().filter(|f| f.part.is_none()).map(|f| f.id))?;
        m.get(&id)?.breaks.get(&n).cloned()
    })
}

/// The Break above row `n` that says `t`.
pub fn break_of(n: usize, t: Option<String>) -> Option<View> {
    Some(strip(
        t?,
        ic::CHEV_DOWN,
        false,
        &format!("live-break-{n}"),
        vec![],
    ))
}

/// What the TIMESTAMP cell of row `r` shows when its Device has a Clock
/// Offset (multi-device-live-space): the time in the file plus the offset,
/// and the offset beside it (`10:42:07.180 +1.20s`). `None`: the cell shows the
/// file's text as it is (no offset, "Giờ như trong file" is on, a row with no
/// time, or the Log Space shown is not a Live one). Not tracked: an offset
/// changed builds the Log Space again, which draws the rows again.
pub fn shifted_time(w: Ws, r: &crate::file::ParsedRow) -> Option<String> {
    let id = w.file.with_untracked(|f| f.as_ref().map(|f| f.id))?;
    let ms = w.live.info.with_untracked(|m| {
        let i = m.get(&id)?;
        // Most Log Spaces have no offset: nothing more is looked at.
        if i.files.iter().all(|f| f.offset_ms == 0) {
            return None;
        }
        i.files.iter().find(|f| f.name.as_str() == &*r.source).map(|f| f.offset_ms)
    })?;
    let text = r.time.text(&r.raw);
    if ms == 0 || text.is_empty() {
        return None;
    }
    // The Clock Offset applies only in the Row Order Time: in any other the cell shows the file's own time.
    if !time_order_shown(w) {
        return None;
    }
    crate::live_sources::shown_time(text, ms)
}

/// Whether the rows of the Log Space shown are ordered by time (Row Order Time), which is
/// when Clock Offsets and "Giờ như trong file" apply. Not tracked.
fn time_order_shown(w: Ws) -> bool {
    w.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.space.row_order().is_time()))
}

/// The name of the process a Logcat line came from: its `pid` looked up in
/// the processes its source last listed (`SourceEvent::Processes`). None for a
/// line of another source, no `pid`, or a process not running (any more).
/// Only said, never written into the line or a cell (ADR-0007).
pub fn process_name(info: &Info, source: &str, pid: &str) -> Option<String> {
    let pid: u32 = pid.trim().parse().ok()?;
    let f = info.files.iter().find(|f| f.name == source)?;
    f.processes.iter().find(|(p, _)| *p == pid).map(|(_, name)| name.clone())
}

/// [`process_name`] of row `r` of the Log Space shown, for the `pid` cell's
/// tooltip and the Inspector. Not tracked: it is read when the row is drawn.
pub fn process_name_of_row(w: Ws, r: &crate::file::ParsedRow) -> Option<String> {
    let id = w.file.with_untracked(|f| f.as_ref().map(|f| f.id))?;
    let pid = r.field("pid").0;
    if pid.is_empty() {
        return None;
    }
    w.live.info.with_untracked(|m| process_name(m.get(&id)?, &r.source, pid))
}

/// How many more characters the TIMESTAMP column needs for the offsets in
/// the Log Space shown (0 when it has none in force).
pub fn time_extra_chars(w: Ws) -> usize {
    let any = w.file.with_untracked(|f| f.as_ref().map(|f| f.id)).is_some_and(|id| {
        w.live.info.with_untracked(|m| m.get(&id).is_some_and(|i| i.files.iter().any(|f| f.offset_ms != 0)))
    });
    // Outside Time no offset is shown beside a time.
    if any && time_order_shown(w) { crate::live_sources::SUFFIX_CHARS } else { 0 }
}

/// The Live state in the status bar: the connection (Follow is [`follow_chip`]).
pub fn status_chips(w: Ws) -> View {
    // The text and color it draws, as a memo: the rest of the Info does not make it again.
    let state = computed(move || super::shown(w).map(|(_, _, info)| state_text(&info)));
    view()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .ml(px(sp::SM))
        .child(dynamic(move || {
            let Some((text_, color)) = state.get() else {
                return view();
            };
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .child(dot(color, 7.0))
                .child(
                    ui(text_)
                        .text_size(px(font::MONO))
                        .text_color(rgb(pal::FG2.get()))
                        .test_id("live-state"),
                )
        }))
        .child(watch_button(w))
}

/// Watch for the tab shown (live-tab-watch): on, the tab reads on while
/// another shows. Only on a tab that can have it (a Live Log Space with a
/// Remote Command reads anyway, and has none).
fn watch_button(w: Ws) -> View {
    let can = computed(move || {
        w.shown_tab_tracked()
            .and_then(|i| w.tabs.with(|v| v.get(i).copied()))
            .is_some_and(|t| super::can_watch(w, &t))
    });
    view().flex_row().items_center().child(when(
        move || can.get(),
        move || {
            bar_btn(
                ic::EYE,
                move || {
                    SharedString::from(if super::watch::shown_watched(w) {
                        "Watch is on — this tab reads on while you look at another. Turn off"
                    } else {
                        "Watch — keep reading this tab while you look at another (3 at most)"
                    })
                },
                "live-watch",
                move || super::watch::shown_watched(w),
                move || super::watch::toggle_watch_shown(w),
            )
        },
    ))
}

/// Follow, at the right of the status bar after the Log Format (design 01b):
/// "Following" at the newest line, else "Follow ↓ 12 new" to go back there;
/// nothing while paused or on a Static Log Space.
pub fn follow_chip(w: Ws) -> View {
    let paused = paused_of(w);
    view().flex_row().items_center().child(dynamic(move || {
        if paused.get() != Some(false) {
            return view();
        }
        let unseen = w.live.unseen.get();
        let chip = if w.live.at_end.get() {
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                .px(px(sp::SM))
                .py(px(1.0))
                .rounded(px(radius::MD))
                .bg(rgb(pal::OK_SOFT.get()))
                .test_id("live-following")
                .child(
                    ui("Following")
                        .text_size(px(font::MONO))
                        .text_color(rgb(pal::OK_TEXT.get())),
                )
        } else {
            row_btn()
                .px(px(sp::SM))
                .py(px(1.0))
                .rounded(px(radius::MD))
                .test_id("live-follow")
                .label("Follow: back to the newest line")
                .on_press(move || super::follow_end(w))
                .child(
                    ui(if unseen > 0 {
                        format!("Follow ↓ {} new", grouped(unseen))
                    } else {
                        "Follow ↓".to_string()
                    })
                    .text_size(px(font::MONO))
                    .text_color(rgb(pal::ACCENT.get())),
                )
        };
        view().flex_row().items_center().child(vsep()).child(chip)
    }))
}

/// "Live · prod-2" (its Devices: both names up to two, "Live · prod-1, prod-2", else "Live · 3 Devices"; "Live · prod-2 · 3/4" while some files are not live), "Paused · 1,204 waiting", "Reconnecting prod-2 · try 3 in 4 s", and its dot's color.
pub fn state_text(info: &Info) -> (String, u32) {
    // Only the Devices that dropped: the files of the others read on.
    let lost = super::lost_devices(info);
    if !lost.is_empty() {
        let text = match lost.as_slice() {
            [(device, tries, secs)] => format!(
                "Reconnecting {} · try {tries} in {secs} s",
                shown_device_here(device)
            ),
            many => format!(
                "Reconnecting {}",
                many.iter()
                    .map(|(d, _, _)| shown_device_here(d))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        return (text, pal::WARN_DOT.get());
    }
    if info.paused.is_some() {
        return (
            format!("Paused · {} waiting", grouped(info.waiting)),
            pal::WARN_DOT.get(),
        );
    }
    let total = info.files.len();
    let live = info.files.iter().filter(|f| f.live).count();
    if live == 0 {
        let s = info
            .files
            .first()
            .map(|f| f.status.clone())
            .unwrap_or_default();
        return (s, pal::GHOST.get());
    }
    // The Devices the files are on, as shown (this computer's files are one
    // of them, under its own word: "This Mac"): their names up to two, else how many.
    let devices: Vec<String> = info
        .files
        .iter()
        .map(|f| shown_device_here(&f.device))
        .collect();
    (
        crate::live_sources::live_text(&devices, live, total),
        pal::OK_DOT.get(),
    )
}

/// The ⋯ menu of a Live Log Space (or one of its files), in the sidebar's
/// order: on the space's row, its sources (Follow other files…, Reconnect
/// while a file is lost, Open Device, and for each Live Glob Edit glob… and
/// Stop watching or Resume watching); then Edit… (a Remote File added by its
/// path; a file a Live Glob brought has its glob's items instead), Download
/// (Remote File) or Save output (Remote Command), Download remote files…, Open in new Log Space,
/// Copy path / Copy command; then Rename… and Remove from Log Space (a file
/// of several) or Remove Log Space (Undo, no question). Pause, Clear and
/// Load more are not here: they are in the top bar, the view and the Command
/// Palette, and act on the space shown. Every item acts on the row's space,
/// shown or not. Items that do not apply are left out.
pub fn menu_items(w: Ws, t: Target) -> Option<Vec<Item>> {
    let id = match t {
        Target::Space(id) | Target::File(id, _) => id,
    };
    let info = w.live.info.with(|m| m.get(&id).cloned())?;
    let one = match t {
        Target::File(_, i) => info.files.get(i).cloned(),
        Target::Space(_) if info.files.len() == 1 => info.files.first().cloned(),
        Target::Space(_) => None,
    };
    let file_ix = match t {
        Target::File(_, i) => i,
        _ => 0,
    };
    let mut out: Vec<Item> = Vec::new();
    // Where its lines come from: only on the space's row.
    if let Target::Space(_) = t {
        out.push(Item {
            sub: None,
            label: "Follow other files…",
            sep: false,
            run: Box::new(move || super::follow_other_in(w, id)),
        });
        if super::waits_to_reconnect(&info) {
            out.push(Item {
                sub: None,
                label: "Reconnect",
                sep: false,
                run: Box::new(move || super::retry_space(w, id)),
            });
        }
        // The saved Devices its files are on (this computer's files are none): one
        // is opened by the item, several by a submenu of them.
        let devices: Vec<String> = crate::live_sources::distinct(
            &info.files.iter().map(|f| f.device.clone()).collect::<Vec<_>>(),
        )
        .into_iter()
        .filter(|d| !d.is_empty() && w.dev.get(d).is_some())
        .collect();
        match devices.as_slice() {
            [] => {}
            [d] => {
                let d = d.clone();
                out.push(Item {
                    sub: None,
                    label: "Open Device",
                    sep: false,
                    run: Box::new(move || crate::devices::open(w, &d)),
                });
            }
            many => {
                let sub: Vec<MenuItem> = many
                    .iter()
                    .map(|d| {
                        let n = d.clone();
                        MenuItem::new(d.clone()).on_select(move || crate::devices::open(w, &n))
                    })
                    .collect();
                out.push(Item {
                    sub: Some(sub),
                    label: "Open Device",
                    sep: false,
                    run: Box::new(|| {}),
                });
            }
        }
        // Its Live Globs: Edit glob…, and Stop watching or Resume watching.
        out.extend(glob_items(w, id, super::edit::globs(w, id)));
    }
    let mut sep = !out.is_empty();
    match one.as_ref().map(|f| f.what.clone()) {
        Some(Follow::File(p)) => {
            let d = one.as_ref().map(|f| f.device.clone()).unwrap_or_default();
            // Added by its path: Edit… changes it in place. Brought by a Live
            // Glob: its glob's items (on the space's row they are there already).
            if super::edit::kept_file(w, id, &d, &p).is_some() {
                out.push(Item {
                    sub: None,
                    label: "Edit…",
                    sep,
                    run: Box::new(move || super::edit::edit_file(w, id, file_ix)),
                });
                sep = false;
            } else if let Target::File(..) = t {
                let mut globs = glob_items(w, id, super::edit::globs_of_file(w, id, &d, &p));
                if let Some(first) = globs.first_mut() {
                    first.sep = sep;
                    sep = false;
                }
                out.extend(globs);
            }
            out.push(Item {
                sub: None,
                label: "Download",
                sep,
                run: Box::new(move || super::download(w, d.clone(), p.clone())),
            });
            sep = false;
        }
        // A command's output, or a browser's console lines, held now; a Logcat changes its buffers and app in place.
        Some(Follow::Command(_) | Follow::Tab(_) | Follow::UrlPattern(_) | Follow::Logcat(_) | Follow::Terminal) => {
            if matches!(one.as_ref().map(|f| &f.what), Some(Follow::Logcat(_))) {
                out.push(Item {
                    sub: None,
                    label: "Edit…",
                    sep,
                    run: Box::new(move || super::logcat_edit::edit(w, id, file_ix)),
                });
                sep = false;
            }
            out.push(Item {
                sub: None,
                label: "Save output as .log…",
                sep,
                run: Box::new(move || super::save_output(w, id, file_ix)),
            });
            sep = false;
        }
        None => {}
    }
    // A space of several files: every remote file downloaded at once.
    if matches!(t, Target::Space(_)) && info.files.len() > 1 {
        let files: Vec<(String, String)> = info
            .files
            .iter()
            .filter_map(|f| {
                if let Follow::File(p) = &f.what {
                    Some((f.device.clone(), p.clone()))
                } else {
                    None
                }
            })
            .collect();
        if !files.is_empty() {
            out.push(Item {
                sub: None,
                label: "Download remote files…",
                sep,
                run: Box::new(move || {
                    for (d, p) in &files {
                        super::download(w, d.clone(), p.clone());
                    }
                }),
            });
            sep = false;
        }
    }
    // One file of several: the same file followed alone, in a Log Space of its own.
    // (Not the Log Terminal: a Log Space has exactly one, and "Terminal…" makes a new Log Space.)
    if let (Target::File(..), true, Some(f)) = (
        t,
        info.files.len() > 1,
        one.as_ref().filter(|f| !f.what.is_browser() && f.what != Follow::Terminal),
    ) {
        let (d, what, name) = (f.device.clone(), f.what.clone(), f.name.clone());
        let key = match &what {
            Follow::File(p) => super::held::key_of_path(p),
            Follow::Command(c) => super::command_name(c),
            Follow::Tab(_) | Follow::UrlPattern(_) => super::held::BROWSER_KEY.to_string(),
            Follow::Logcat(_) => super::held::LOGCAT_KEY.to_string(),
            Follow::Terminal => super::held::TERMINAL_KEY.to_string(),
        };
        out.push(Item {
            sub: None,
            label: "Open in new Log Space",
            sep,
            run: Box::new(move || {
                // The file keeps the Log Format it reads alone with here, by its name (ADR-0029).
                let kept = super::source_format(id, &key);
                let new = super::follow_with(
                    w,
                    &d,
                    vec![(what.clone(), None)],
                    None,
                    Some(name.clone()),
                    true,
                );
                if let (Some(new), Some(choice)) = (new, kept) {
                    super::set_source_format(w, new, &key, choice);
                }
            }),
        });
        sep = false;
    }
    // Log Format ▸, as on a Static Log Space's rows: the Log Space's of several files, else the file's own.
    let formats = match (t, info.files.len() > 1) {
        (Target::Space(id), true) => Some(crate::log_format_ui::space_format_items(w, id)),
        // A file of several: the format it reads alone with in this Log Space (ADR-0029).
        (Target::File(id, i), true) => Some(crate::log_format_ui::source_format_items(w, id, i)),
        _ => one.as_ref().map(|f| {
            let key = match &f.what {
                Follow::File(p) => p.rsplit(['/', '\\']).next().unwrap_or(p).to_string(),
                Follow::Command(c) => super::command_name(c),
                Follow::Tab(_) | Follow::UrlPattern(_) => "browser-console".to_string(),
                Follow::Logcat(_) => super::held::LOGCAT_KEY.to_string(),
                Follow::Terminal => super::held::TERMINAL_KEY.to_string(),
            };
            crate::log_format_ui::file_format_items(w, std::path::Path::new(&key))
        }),
    };
    // Log Format comes after Copy path; with no Copy path (a space of several files) it opens the group.
    let formats_sep = sep && one.is_none();
    // The Log Terminal has no path or command to copy: what runs in it is typed.
    if let Some(f) = one.filter(|f| f.what != Follow::Terminal) {
        let (label, is_cmd, is_browser) = (
            f.label.clone(),
            matches!(f.what, Follow::Command(_) | Follow::Logcat(_)),
            f.what.is_browser(),
        );
        out.push(Item {
            sub: None,
            label: if is_cmd {
                "Copy command"
            } else if is_browser {
                "Copy URL"
            } else {
                "Copy path"
            },
            sep,
            run: Box::new(move || {
                let text_ = match &f.what {
                    Follow::Command(c) => c.clone(),
                    Follow::Tab(url) => url.clone(),
                    Follow::UrlPattern(p) => p.clone(),
                    Follow::Logcat(spec) => log_core::remote::PresetFields::Logcat { buffers: spec.buffers_arg(), lines: 1000, advanced: spec.advanced.clone() }.first_command().unwrap_or_default(),
                    Follow::File(_) | Follow::Terminal => label.clone(),
                };
                let _ = set_clipboard_text(text_.clone());
                w.say(format!("Copied {text_}"));
            }),
        });
    }
    if let Some(sub) = formats {
        out.push(Item {
            sub: Some(sub),
            label: "Log Format",
            sep: formats_sep,
            run: Box::new(|| {}),
        });
    }
    // Order ▸ and Sort files by ▸: on the space's row, when it follows several files.
    if matches!(t, Target::Space(_)) {
        out.extend(crate::actions::order_items(w, id, info.files.len()));
        // Every line the Live Window holds, in the order shown, as one file.
        out.push(Item { sub: None, label: "Copy as one file", sep: false, run: Box::new(move || crate::copy_one_file::copy_as_one_file(w, id)) });
    }
    let rename_t = match t {
        Target::File(id, i) if info.files.len() > 1 => Target::File(id, i),
        _ => Target::Space(id),
    };
    let sep = !out.is_empty();
    out.push(Item {
        sub: None,
        label: "Rename…",
        sep,
        run: Box::new(move || crate::space_ask::rename(w, rename_t)),
    });
    match t {
        Target::File(id, i) if info.files.len() > 1 => out.push(Item {
            sub: None,
            label: "Remove from Log Space",
            sep: false,
            run: Box::new(move || {
                super::remove_file(w, id, i);
            }),
        }),
        _ => out.push(Item {
            sub: None,
            label: "Remove Log Space",
            sep: false,
            run: Box::new(move || w.remove_space(id)),
        }),
    }
    Some(out)
}

/// Edit glob… and Stop watching or Resume watching, for the Live Globs
/// `globs` of the Live Log Space `id`: one glob's items as they are; with
/// several, each item is a submenu of the globs it applies to.
pub(crate) fn glob_items(w: Ws, id: u64, globs: Vec<super::edit::GlobSpec>) -> Vec<Item> {
    use super::edit::{edit_glob, set_glob_stopped};
    let mut out = Vec::new();
    match globs.as_slice() {
        [] => {}
        [g] => {
            let (a, b, stopped) = (g.clone(), g.clone(), g.stopped);
            out.push(Item {
                sub: None,
                label: "Edit glob…",
                sep: false,
                run: Box::new(move || edit_glob(w, id, &a)),
            });
            out.push(Item {
                sub: None,
                label: if stopped {
                    "Resume watching"
                } else {
                    "Stop watching"
                },
                sep: false,
                run: Box::new(move || set_glob_stopped(w, id, &b, !stopped)),
            });
        }
        many => {
            let edit: Vec<MenuItem> = many
                .iter()
                .map(|g| {
                    let g = g.clone();
                    MenuItem::new(g.pat()).on_select(move || edit_glob(w, id, &g))
                })
                .collect();
            out.push(Item {
                sub: Some(edit),
                label: "Edit glob",
                sep: false,
                run: Box::new(|| {}),
            });
            for (stop, label) in [(true, "Stop watching"), (false, "Resume watching")] {
                let sub: Vec<MenuItem> = many
                    .iter()
                    .filter(|g| g.stopped != stop)
                    .map(|g| {
                        let g = g.clone();
                        MenuItem::new(g.pat()).on_select(move || set_glob_stopped(w, id, &g, stop))
                    })
                    .collect();
                if !sub.is_empty() {
                    out.push(Item {
                        sub: Some(sub),
                        label,
                        sep: false,
                        run: Box::new(|| {}),
                    });
                }
            }
        }
    }
    out
}

/// The sign-in card: its width and padding, and its place under the window's top.
const CARD_W: f32 = 420.0; // token-ok: the sign-in card's width
const CARD_PAD: f32 = 18.0; // token-ok: the sign-in card's padding
const CARD_TOP: f32 = 120.0; // token-ok: the card sits in the upper third

/// The dialog a Live Log Space opens when its Device asks the user something
/// while connecting (a password, a passphrase, a host key to trust, a
/// one-time code). Over the window, whichever tab is shown; Esc cancels.
pub fn sign_in_overlay(w: Ws) -> impl IntoElement {
    let devs = w.dev;
    let signin = w.live.signin;
    let asking = move || {
        signin.get().is_some_and(|n| {
            let rt = devs.rt_of(&n.device);
            rt.conn == crate::devices::Conn::Connecting
                && (rt.ask.is_some() || rt.host_key.is_some())
        })
    };
    when(asking, move || {
        let Some(name) = signin.get_untracked().map(|s| s.device) else {
            return view();
        };
        let always = KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..KeyOptions::default()
        };
        let n = name.clone();
        on_key_with("escape", always, move |_| {
            if devs.rt_of(&n).host_key.is_some() {
                crate::devices::trust(w, &n, false);
            } else {
                crate::devices::answer(w, &n, None);
            }
        });
        let n = name.clone();
        let cancel = crate::devices::tab::button("Cancel", "signin-cancel", false, move || {
            if devs.rt_of(&n).host_key.is_some() {
                crate::devices::trust(w, &n, false);
            } else {
                crate::devices::answer(w, &n, None);
            }
        });
        let card = dialog_surface(CARD_W)
            .p(px(CARD_PAD))
            .gap(px(sp::XL))
            .test_id("live-sign-in")
            .on_press(|| {})
            .child(
                ui(format!("Connect to {name}"))
                    .text_size(px(font::TITLE))
                    .font_weight(weight::semibold())
                    .text_color(rgb(pal::FG.get())),
            )
            .child(
                ui("This Log Space reads a file on this Device and cannot until you sign in.")
                    .text_size(px(font::MONO))
                    .text_color(rgb(pal::MUTED.get())),
            )
            .child(crate::devices::tab::sign_in(w, name))
            .child(view().flex_row().child(spacer()).child(cancel));
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(CARD_TOP))
            .child(
                view()
                    .absolute()
                    .top(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .bottom(px(0.0))
                    .bg(rgba(pal::BACKDROP.get()))
                    .test_id("live-sign-in-backdrop"),
            )
            .child(card)
    })
}
