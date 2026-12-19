//! Sources of a Live Log Space (`multi-device-live-space`): the list opened
//! from the log tab's top bar of every file it follows, grouped by the Device
//! it is on (this computer's files under their own group): each with a tick
//! (unticked, its rows leave the Main View and the Bottom View; it is read
//! all the same, and its rows come back when it is ticked), and for each
//! Device its connection state and its Clock Offset, moved by − and + in steps
//! of 100 ms. "Giờ như trong file" shows and orders the rows by the time in
//! the file, the offsets kept. "Add source…" opens the file picker with this
//! Log Space chosen. ⌘Z takes back the latest change of an offset; presses
//! that follow one another are one step.
//!
//! A source unticked is a value of the SOURCE column the Filter hides
//! (`FilterState::set_value`, Hide): the Filter is how the rows of a Log
//! Space are left out of both views, so one switch does both, and "Clear all"
//! shows every source again. The tick reads the Filter, so it never disagrees
//! with it.

use super::{FileInfo, Info, device_states_of, follow_other_in, read_space, tick_space, with_space};
use crate::kit::*;
use crate::os_words::shown_device_here;
use crate::state::*;
use log_core::filter::ValueState;
use log_core::live::SourceStatus;
use nsh_core::element::ElementRef;
use nsh_core::keymap::When;
use nsh_core::overlay::{Align, Placement};
use nsh_core::prelude::*;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// How long after a change of an offset the next press of − or + is the same Undo step.
const GROUP: Duration = Duration::from_millis(1500);
/// The panel's width, and how tall its list is before it scrolls.
const PANEL_W: f32 = 520.0; // token-ok: the Sources panel's width
const LIST_MAX_H: f32 = 340.0; // token-ok: the Sources list's tallest
/// The Sources button's width: one width whatever it says ("Sources", "Sources 2 of 3"), so nothing moves.
pub const BUTTON_W: f32 = 128.0; // token-ok: the Sources button's width

thread_local! {
    /// The Log Space and the time of the last change of an offset, to group the presses.
    static LAST: Cell<Option<(u64, Instant)>> = const { Cell::new(None) };
}

/// The Sources panel's signals (a field of [`super::Live`]).
#[derive(Clone, Copy)]
pub struct SourcesState {
    pub open: Signal<bool>,
    pub anchor: ElementRef,
}

impl SourcesState {
    pub fn new() -> Self {
        SourcesState { open: signal(false), anchor: element_ref() }
    }
}

impl Default for SourcesState {
    fn default() -> Self {
        Self::new()
    }
}

// ----- what the files say --------------------------------------------------------

/// The Devices a [`super::held::LiveSpace`] follows files on, once each, in
/// the order its files first name them.
pub fn devices_in(ls: &super::held::LiveSpace) -> Vec<String> {
    crate::live_sources::distinct(&ls.files.iter().map(|f| f.device.clone()).collect::<Vec<_>>())
}

/// A Device's group in the panel.
#[derive(Clone, PartialEq, Debug)]
struct Group {
    /// The Device's key, and as it is shown ("This Mac" for this computer).
    device: String,
    shown: String,
    /// Its connection: the words, and a color (0 ok, 1 on its way, 2 lost, 3 failed, 4 nothing to say).
    state: String,
    tone: u8,
    /// Its Clock Offset, in milliseconds.
    offset: i64,
    /// Its files: name and `device:path` / `device$ command`.
    files: Vec<(String, String)>,
    /// The running processes of its Logcats of apps, by the file's name:
    /// "3 processes: main 4127 · :remote 4190 · :sync 4201".
    processes: Vec<(String, String)>,
    /// The tooltip of a Logcat's row, by the file's name: every app, one per line,
    /// then its Advanced options.
    tips: Vec<(String, String)>,
    /// What to know about a Logcat's lines, under its row, by the file's name:
    /// that they have no dates (ordered by the time they arrived), that lines
    /// are left out on the device (`LogcatSpec::notes`).
    file_notes: Vec<(String, Vec<String>)>,
    /// What to know about its clock (an Android device's): under its row.
    notes: Vec<String>,
}

/// What Sources says about an Android device's clock: how far it is from
/// this computer's when over 1 s (the Clock Offset is not set for it), and
/// that its Logcat times have no year (Android 6 and older).
pub fn adb_notes(info: Option<&crate::device::AdbInfo>) -> Vec<String> {
    let Some(i) = info else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(ms) = i.clock_ahead_ms.filter(|ms| ms.abs() > 1000) {
        let secs = ms.unsigned_abs() / 1000;
        let (m, s) = (secs / 60, secs % 60);
        let span = if m > 0 { format!("{m} min {s} s") } else { format!("{s} s") };
        out.push(format!("This device's clock is {span} {} this computer's; the Clock Offset can make up for it", if ms > 0 { "ahead of" } else { "behind" }));
    }
    let major: u32 = i.android.split('.').next().and_then(|v| v.trim().parse().ok()).unwrap_or(99);
    if major < 7 {
        out.push("Logcat times have no year on this device: this year is taken".to_string());
    }
    out
}

/// Whether Android `release` (`6.0.1`, `16`) is 6 or older: no `-v uid` and
/// no year in Logcat times. Not read (a word, nothing): not old.
fn android_6_or_older(release: &str) -> bool {
    release.split('.').next().and_then(|v| v.trim().parse::<u32>().ok()).is_some_and(|major| major < 7)
}

/// What Sources says under a device of Android 6 or older that has a Logcat
/// of apps: its source cannot tell the uid of a line, so it keeps the lines
/// of the processes it finds in the process list, asked every 2 s.
pub fn old_android_app_note(info: Option<&crate::device::AdbInfo>, logcat_of_apps: bool) -> Option<String> {
    let i = info?;
    (logcat_of_apps && android_6_or_older(&i.android)).then(|| "On this Android version the first lines of a new process of the app may be missed".to_string())
}

/// The name of process `full` after the package, as Sources lists it: with
/// one app `main` for the process named as the package and `:remote` for
/// `<package>:remote`; with several apps (`main` would not say which) the
/// full name. A name that is not of the apps is shown as it is.
pub fn short_process_name(full: &str, packages: &[String]) -> String {
    let [one] = packages else { return full.to_string() };
    if full == one.as_str() {
        "main".to_string()
    } else if let Some(rest) = full.strip_prefix(one.as_str()).filter(|r| r.starts_with(':')) {
        rest.to_string()
    } else {
        full.to_string()
    }
}

/// "3 processes: main 4127 · :remote 4190 · :sync 4201" (singular "1 process:
/// main 4127"); None for no process.
pub fn processes_text(processes: &[(u32, String)], packages: &[String]) -> Option<String> {
    if processes.is_empty() {
        return None;
    }
    let list: Vec<String> = processes.iter().map(|(pid, name)| format!("{} {pid}", short_process_name(name, packages))).collect();
    let n = processes.len();
    Some(format!("{n} process{}: {}", if n == 1 { "" } else { "es" }, list.join(" · ")))
}

/// What the panel draws, made from what the Log Space shows: the same
/// value while only lines come, so the panel is not made again.
#[derive(Clone, PartialEq, Debug)]
struct Panel {
    id: u64,
    raw: bool,
    /// The Row Order is Time: the Clock Offset and "Giờ như trong file" show and apply only then
    /// (they are kept while hidden).
    time: bool,
    groups: Vec<Group>,
}

fn tone_of(s: &SourceStatus) -> u8 {
    match s {
        SourceStatus::Live => 0,
        SourceStatus::Connecting | SourceStatus::Reconnecting => 1,
        SourceStatus::Disconnected => 2,
        SourceStatus::NeedsSecret | SourceStatus::AuthFailed | SourceStatus::SignInRequired(_) | SourceStatus::Error(_) => 3,
        SourceStatus::WaitingForFile | SourceStatus::Exited(_) | SourceStatus::Gone | SourceStatus::Utf16 => 4,
    }
}

fn panel_of(id: u64, info: &Info, notes_of: impl Fn(&str, bool) -> Vec<String>) -> Panel {
    let states = device_states_of(info);
    let mut groups: Vec<Group> = Vec::new();
    for f in &info.files {
        if !groups.iter().any(|g| g.device == f.device) {
            let st = states.iter().find(|(d, _)| *d == f.device).map(|(_, s)| s.clone()).unwrap_or(SourceStatus::Connecting);
            let offset = info.offsets.iter().find(|(d, _)| *d == f.device).map_or(0, |(_, o)| *o);
            let with_apps = info.files.iter().any(|o| o.device == f.device && matches!(&o.what, crate::device::Follow::Logcat(s) if !s.apps().is_empty()));
            groups.push(Group { device: f.device.clone(), shown: shown_device_here(&f.device), state: st.label(), tone: tone_of(&st), offset, files: Vec::new(), processes: Vec::new(), tips: Vec::new(), file_notes: Vec::new(), notes: notes_of(&f.device, with_apps) });
        }
        if let Some(g) = groups.iter_mut().find(|g| g.device == f.device) {
            g.files.push((f.name.clone(), f.label.clone()));
            if let crate::device::Follow::Logcat(spec) = &f.what {
                g.tips.push((f.name.clone(), spec.tooltip(&f.device)));
                let notes = spec.notes();
                if !notes.is_empty() {
                    g.file_notes.push((f.name.clone(), notes));
                }
                if let Some(text) = processes_text(&f.processes, &spec.apps()) {
                    g.processes.push((f.name.clone(), text));
                }
            }
        }
    }
    Panel { id, raw: info.raw_time, time: info.order.is_none_or(|o| o.is_time()), groups }
}

/// The Log Space shown, as the panel draws it (None: no Live Log Space shows).
fn shown_panel(w: Ws) -> Option<Panel> {
    let notes = move |device: &str, with_apps: bool| match w.dev.get(device) {
        Some(d) if d.kind == crate::device::Kind::Adb => {
            let info = crate::device::remote().adb_info(&d);
            let mut notes = adb_notes(info.as_ref());
            notes.extend(old_android_app_note(info.as_ref(), with_apps));
            notes
        }
        _ => Vec::new(),
    };
    super::shown(w).map(|(id, _, info)| panel_of(id, &info, notes))
}

// ----- ticks ---------------------------------------------------------------------

/// Whether the source `name` is unticked in the view shown: its rows are hidden.
pub fn is_hidden(w: Ws, name: &str) -> bool {
    w.shown_view().filter.with(|f| f.value_state("source", name) == ValueState::Hide)
}

/// Ticks (`shown`) or unticks the source `name` in the view shown.
pub fn set_shown(w: Ws, name: &str, shown: bool) {
    let v = w.shown_view();
    let mut f = v.filter.get_untracked();
    f.set_value("source", name, if shown { ValueState::Off } else { ValueState::Hide });
    v.filter.set(f);
}

/// The Sources button's count: "2 of 3" while a source is unticked, else None.
fn count_text(w: Ws, files: &[FileInfo]) -> Option<String> {
    let total = files.len();
    let hidden = files.iter().filter(|f| is_hidden(w, &f.name)).count();
    crate::live_sources::sources_count_text(total - hidden, total)
}

// ----- the Clock Offset ----------------------------------------------------------

/// What Undo puts back: the offsets and the switch as they were.
fn clock_of(id: u64) -> Option<(BTreeMap<String, i64>, bool)> {
    read_space(id, |ls| (ls.clock_offsets.clone(), ls.raw_time))
}

/// The Log Space keeps its offsets and the switch, to have them when it opens again.
fn keep_clock(w: Ws, id: u64) {
    let Some((offsets, raw)) = clock_of(id) else { return };
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            e.clock_offsets = offsets;
            e.raw_time = raw;
        }
    });
}

/// − or + on the Device `device` of the Live Log Space `id`: its Clock Offset
/// moves one step (100 ms), the rows are ordered again. The presses that follow
/// one another are one Undo step. `false` when it did not change (the limit, or no such space).
pub fn nudge(w: Ws, id: u64, device: &str, up: bool) -> bool {
    let Some(before) = clock_of(id) else { return false };
    let now = before.0.get(device).copied().unwrap_or(0);
    let to = crate::live_sources::step_offset(now, up);
    set_offset(w, id, device, to, before)
}

/// The Clock Offset of `device` becomes `ms` (kept within ±1 hour, in steps of 100 ms).
pub fn set_offset(w: Ws, id: u64, device: &str, ms: i64, before: (BTreeMap<String, i64>, bool)) -> bool {
    if !with_space(id, |ls| ls.set_clock_offset(device, ms)).unwrap_or(false) {
        return false;
    }
    keep_clock(w, id);
    // The rows are ordered again now, as a Log Format change does (rule 42).
    tick_space(w, id, true);
    let now = clock_of(id).map_or(0, |(o, _)| o.get(device).copied().unwrap_or(0));
    let text = format!("Clock Offset of {} in {}: {}", shown_device_here(device), w.name_of(id).unwrap_or_default(), crate::live_sources::offset_text(now));
    let again = LAST.with(|l| l.get()).is_some_and(|(i, at)| i == id && at.elapsed() < GROUP);
    LAST.with(|l| l.set(Some((id, Instant::now()))));
    let undo = Undo::Clock { id, offsets: before.0, raw: before.1 };
    if again {
        // The press joins the step before: ⌘Z takes back all of them.
        w.did_joined(text, undo, |u| matches!(u, Undo::Clock { id: i, .. } if *i == id));
    } else {
        w.did(text, undo);
    }
    true
}

/// "Giờ như trong file" on or off.
pub fn set_raw_time(w: Ws, id: u64, raw: bool) -> bool {
    let Some(before) = clock_of(id) else { return false };
    if !with_space(id, |ls| ls.set_raw_time(raw)).unwrap_or(false) {
        return false;
    }
    keep_clock(w, id);
    tick_space(w, id, true);
    LAST.with(|l| l.set(None));
    w.did(
        if raw { format!("{} shows the time in the files, as written", w.name_of(id).unwrap_or_default()) } else { format!("{} shows the time with each Device's Clock Offset", w.name_of(id).unwrap_or_default()) },
        Undo::Clock { id, offsets: before.0, raw: before.1 },
    );
    true
}

/// ⌘Z on a change of an offset (or of the switch): they are as they were.
pub fn put_clock_back(w: Ws, id: u64, offsets: BTreeMap<String, i64>, raw: bool) {
    let changed = with_space(id, |ls| {
        let mut devices: Vec<String> = ls.clock_offsets.keys().cloned().collect();
        devices.extend(offsets.keys().cloned());
        devices.sort();
        devices.dedup();
        let mut changed = false;
        for d in devices {
            changed |= ls.set_clock_offset(&d, offsets.get(&d).copied().unwrap_or(0));
        }
        changed |= ls.set_raw_time(raw);
        changed
    });
    if changed == Some(true) {
        keep_clock(w, id);
        tick_space(w, id, true);
    }
    LAST.with(|l| l.set(None));
}

// ----- the button and the panel --------------------------------------------------

/// "Sources" (with "2 of 3" while a source is unticked) in the log tab's top
/// bar, and the panel it opens under it. Only while the tab is a Live Log
/// Space: the room is kept on every tab (it is empty on a Static one).
pub fn button(w: Ws) -> View {
    let st = w.live.sources;
    // A Terminal Log Space has its own button; Sources shows beside it once it follows files too.
    let live = computed(move || super::shown(w).is_some() && (!super::terminal_ui::is_here(w) || super::terminal::has_files(w)));
    let count = computed(move || super::shown(w).and_then(|(_, _, info)| count_text(w, &info.files)));
    let room = computed(move || {
        let terminal = super::terminal_ui::is_here(w);
        super::terminal_ui::button_rooms(terminal, terminal && super::terminal::has_files(w)).1
    });
    view().flex_none().relative().w(move || Length::from(px(room.get()))).h(px(size::BTN)).child(dynamic(move || {
        if !live.get() {
            return view();
        }
        let count = count.get();
        let hidden = count.is_some();
        let label = match &count {
            Some(c) => format!("Sources — {c} shown: the rest is read but not shown"),
            None => "Sources — the files this Log Space follows, their Devices, Clock Offsets and ticks".to_string(),
        };
        view()
            .w(px(BUTTON_W))
            .h(px(size::BTN))
            .px(px(sp::MD))
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .bg(move || soft_ground(st.open.get()))
            .hover(|s| s.bg(rgb(pal::HOVER.get())))
            .label(label)
            .test_id("live-sources")
            .element_ref(&st.anchor)
            .on_press(move || st.open.set(!st.open.get_untracked()))
            .child(icon(ic::FILE, size::ICON).text_color(rgb(if hidden { pal::ACCENT.get() } else { pal::MUTED.get() })))
            .child(ui("Sources").text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())))
            .child(match count {
                Some(c) => ui(c).text_size(px(font::CAP)).text_color(rgb(pal::ACCENT.get())).test_id("live-sources-count"),
                None => ui("").text_size(px(font::CAP)),
            })
    }))
    .child(panel_holder(w))
}

/// The panel, an overlay on the button: out of the flow, so it takes no room.
fn panel_holder(w: Ws) -> View {
    let st = w.live.sources;
    view().absolute().child(when(move || st.open.get() && super::shown(w).is_some(), move || {
        let keys = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", keys, move |_| st.open.set(false));
        let data = computed(move || shown_panel(w));
        overlay()
            .anchor(&st.anchor)
            .placement(Placement::Bottom)
            .align(Align::End)
            .offset(Points(4.0))
            .on_press_outside(move |_: &Point<Points>| st.open.set(false))
            .on_cancel(move || st.open.set(false))
            .child(
                view()
                    .w(px(PANEL_W))
                    .py(px(sp::XS))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(rgb(pal::LINE.get()))
                    .bg(rgb(pal::BG.get()))
                    .test_id("live-sources-panel")
                    .child(dynamic(move || match data.get() {
                        Some(p) => body(w, p),
                        None => view(),
                    })),
            )
    }))
}

/// The panel: Sources and their groups, "Giờ như trong file", "Add source…".
fn body(w: Ws, p: Panel) -> View {
    let id = p.id;
    let mut list = view();
    for g in p.groups.clone() {
        list = list.child(group(w, id, g, p.raw, p.time));
    }
    let (raw, time) = (p.raw, p.time);
    let mut panel = view()
        .child(view().px(px(sp::LG)).pt(px(sp::SM)).pb(px(sp::XS)).child(ui("Sources").text_size(px(font::MD)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get()))))
        .child(scroll().max_h(px(LIST_MAX_H)).child(list))
        .child(view().h(px(1.0)).my(px(sp::XS)).bg(rgb(pal::LINE_SOFT.get())));
    // "Giờ như trong file": the rows as written, the offsets kept. Only in Time, where the offsets apply.
    if time {
        panel = panel.child(
            row_btn()
                .h(px(size::ROW_H))
                .px(px(sp::LG))
                .gap(px(sp::MD))
                .hover(|s| s.bg(rgb(pal::ROW_HOVER.get())))
                .label("Giờ như trong file — show and order the rows by the time in the files; the Clock Offsets are kept")
                .test_id("live-sources-raw")
                .on_press(move || {
                    set_raw_time(w, id, !raw);
                })
                .child(switch(raw))
                .child(ui("Giờ như trong file").text_size(px(font::MONO)).text_color(rgb(pal::FG.get()))),
        );
    }
    panel
        .child(
            row_btn()
                .h(px(size::ROW_H))
                .px(px(sp::LG))
                .gap(px(sp::MD))
                .hover(|s| s.bg(rgb(pal::ROW_HOVER.get())))
                .test_id("live-sources-add")
                .on_press(move || {
                    w.live.sources.open.set(false);
                    follow_other_in(w, id);
                })
                .child(icon(ic::PLUS, size::ICON).text_color(rgb(pal::ACCENT.get())))
                .child(ui("Add source…").text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get()))),
        )
}

/// A Device's header (its name, its connection, − offset +) and its sources.
fn group(w: Ws, id: u64, g: Group, raw: bool, time: bool) -> View {
    let key = g.device.clone();
    let tone = match g.tone {
        0 => pal::OK_DOT.get(),
        1 | 2 => pal::WARN_DOT.get(),
        3 => pal::ERROR.get(),
        _ => pal::GHOST.get(),
    };
    let (down_key, up_key) = (key.clone(), key.clone());
    let step = |label: &'static str, id_: String, tip: &'static str, up: bool, k: String, off: bool| {
        box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
            .opacity(if off { alpha::DISABLED } else { 1.0 })
            .hover(|s| s.bg(rgb(pal::HOVER.get())))
            .label(tip)
            .test_id(&id_)
            .on_press(move || {
                nudge(w, id, &k, up);
            })
            .child(ui(label).text_size(px(font::MD)).text_color(rgb(pal::FG2.get())))
    };
    let at_min = g.offset <= -crate::live_sources::MAX_MS;
    let at_max = g.offset >= crate::live_sources::MAX_MS;
    let value = crate::live_sources::offset_text(g.offset);
    let mut head = view()
        .h(px(size::ROW_H))
        .px(px(sp::LG))
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .bg(rgb(pal::DOCK.get()))
        .child(dot(tone, size::DOT))
        .child(ui(g.shown.clone()).font_weight(font::weight::semibold()).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())))
        .child(ui(g.state.clone()).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())).test_id(&format!("live-sources-state-{}", g.device)));
    // The offset of the Device: its rows are shown with it (not while "Giờ như trong file" is on).
    // It shows in Time only: elsewhere it is kept, and does nothing (row-order).
    if time {
        head = head
            .child(ui("Clock").text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
            .child(step("−", format!("live-sources-minus-{}", g.device), "Clock Offset − 100 ms: this Device's times show 100 ms earlier", false, down_key, at_min))
            .child(
                view()
                    .w(px(56.0)) // token-ok: room for "+3600.00s"
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .opacity(if raw && g.offset != 0 { alpha::DIM } else { 1.0 })
                    .test_id(&format!("live-sources-offset-{}", g.device))
                    .child(mono(value).text_color(rgb(if g.offset != 0 { pal::ACCENT_TEXT.get() } else { pal::MUTED.get() }))),
            )
            .child(step("+", format!("live-sources-plus-{}", g.device), "Clock Offset + 100 ms: this Device's times show 100 ms later", true, up_key, at_max));
    }
    let mut v = view().pb(px(sp::XS)).test_id(&format!("live-sources-device-{}", g.device)).child(head);
    for (k, note) in g.notes.iter().enumerate() {
        v = v.child(view().px(px(sp::LG)).py(px(sp::XXS)).test_id(&format!("live-sources-note-{}-{k}", g.device)).child(text(note.clone()).font_family(SANS).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get()))));
    }
    for (name, label) in g.files {
        let (n_box, n_press) = (name.clone(), name.clone());
        let running = g.processes.iter().find(|(f, _)| *f == name).map(|(_, t)| t.clone());
        let tip_text = g.tips.iter().find(|(f, _)| *f == name).map(|(_, t)| t.clone());
        let file_notes = g.file_notes.iter().find(|(f, _)| *f == name).map(|(_, n)| n.clone()).unwrap_or_default();
        let mut row = row_btn()
                .h(px(size::ROW_H))
                .px(px(sp::LG))
                .gap(px(sp::MD))
                .hover(|s| s.bg(rgb(pal::ROW_HOVER.get())))
                .label(format!("{name} — {label}"))
                .test_id(&format!("live-source-{name}"))
                .on_press(move || {
                    let ticked = !is_hidden(w, &n_press);
                    set_shown(w, &n_press, !ticked);
                })
                .child(dynamic(move || checkbox(!is_hidden(w, &n_box), size::ICON, pal::ACCENT.get(), ic::CHECK)))
                .child(mono(name.clone()).flex_none().text_size(px(font::MONO)).text_color(rgb(pal::FG.get())))
                .child(mono(label).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())));
        if let Some(t) = tip_text {
            row = row.tooltip(crate::start::tip(t));
        }
        v = v.child(row);
        // The processes of a Logcat of apps, under it: they start and die while it is read.
        if let Some(procs) = running {
            v = v.child(view().pr(px(sp::LG)).pl(px(sp::LG + size::ICON + sp::MD)).py(px(sp::XXS)).test_id(&format!("live-source-processes-{name}")).child(text(procs).font_family(SANS).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get()))));
        }
        // What its lines lack or what the device left out of them.
        for (k, note) in file_notes.into_iter().enumerate() {
            v = v.child(view().pr(px(sp::LG)).pl(px(sp::LG + size::ICON + sp::MD)).py(px(sp::XXS)).test_id(&format!("live-source-note-{name}-{k}")).child(text(note).font_family(SANS).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get()))));
        }
    }
    v
}


#[cfg(test)]
mod adb_note_tests {
    use super::adb_notes;
    use crate::device::AdbInfo;

    #[test]
    fn a_clock_over_a_second_away_and_an_old_android_are_said() {
        let i = |android: &str, ms: Option<i64>| AdbInfo { android: android.into(), clock_ahead_ms: ms, reach: "USB".into(), v2: true };
        assert!(adb_notes(None).is_empty());
        assert!(adb_notes(Some(&i("16", Some(900)))).is_empty());
        assert_eq!(adb_notes(Some(&i("16", Some(-192_400)))), vec!["This device's clock is 3 min 12 s behind this computer's; the Clock Offset can make up for it".to_string()]);
        assert_eq!(adb_notes(Some(&i("6.0.1", None))), vec!["Logcat times have no year on this device: this year is taken".to_string()]);
    }
}

#[cfg(test)]
mod process_text_tests {
    use super::{old_android_app_note, processes_text, short_process_name};
    use crate::device::AdbInfo;

    fn pkgs(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_process_is_named_after_the_package() {
        let one = pkgs(&["com.example.maps"]);
        assert_eq!(short_process_name("com.example.maps", &one), "main");
        assert_eq!(short_process_name("com.example.maps:remote", &one), ":remote");
        // Another app's process, or a name that only starts like the package: as it is.
        assert_eq!(short_process_name("com.example.mapsplus", &one), "com.example.mapsplus");
        assert_eq!(short_process_name("com.other", &one), "com.other");
        // Several apps: `main` would not say whose.
        let two = pkgs(&["com.example.maps", "com.example.mail"]);
        assert_eq!(short_process_name("com.example.maps", &two), "com.example.maps");
        assert_eq!(short_process_name("com.example.mail:sync", &two), "com.example.mail:sync");
    }

    #[test]
    fn the_running_processes_are_listed_with_their_pids() {
        let one = pkgs(&["com.example.maps"]);
        let three = vec![(4127, "com.example.maps".to_string()), (4190, "com.example.maps:remote".to_string()), (4201, "com.example.maps:sync".to_string())];
        assert_eq!(processes_text(&three, &one).as_deref(), Some("3 processes: main 4127 · :remote 4190 · :sync 4201"));
        assert_eq!(processes_text(&three[..1], &one).as_deref(), Some("1 process: main 4127"));
        assert_eq!(processes_text(&[], &one), None);
        let two = pkgs(&["com.example.maps", "com.example.mail"]);
        let mixed = vec![(4127, "com.example.maps".to_string()), (5100, "com.example.mail:sync".to_string())];
        assert_eq!(processes_text(&mixed, &two).as_deref(), Some("2 processes: com.example.maps 4127 · com.example.mail:sync 5100"));
    }

    #[test]
    fn android_6_and_older_say_the_first_lines_of_a_new_process_may_be_missed() {
        let i = |android: &str| AdbInfo { android: android.into(), clock_ahead_ms: None, reach: "USB".into(), v2: true };
        let said = "On this Android version the first lines of a new process of the app may be missed";
        assert_eq!(old_android_app_note(Some(&i("6.0.1")), true).as_deref(), Some(said));
        assert_eq!(old_android_app_note(Some(&i("5.1")), true).as_deref(), Some(said));
        assert_eq!(old_android_app_note(Some(&i("6.0.1")), false), None, "no app, no note");
        assert_eq!(old_android_app_note(Some(&i("7.0")), true), None);
        assert_eq!(old_android_app_note(Some(&i("16")), true), None);
        assert_eq!(old_android_app_note(None, true), None);
    }
}

#[cfg(test)]
mod logcat_note_tests {
    use super::panel_of;
    use crate::device::{Follow, LogcatSpec};
    use crate::live::held::Top;
    use crate::live::{FileInfo, Info};
    use log_core::adb::advanced::{LogcatAdvanced, LogcatLayout};
    use log_core::live::SourceStatus;

    fn file(spec: LogcatSpec) -> FileInfo {
        FileInfo {
            name: "logcat".into(),
            device: "pixel-7".into(),
            label: spec.name("pixel-7"),
            what: Follow::Logcat(spec),
            live: true,
            status: "Live".into(),
            state: SourceStatus::Live,
            top: Top::Start,
            lost: None,
            why: None,
            held: 0,
            errors: 0,
            offset_ms: 0,
            arrival: false,
            processes: Vec::new(),
            terminal: None,
        }
    }

    fn group_of(spec: LogcatSpec) -> super::Group {
        let info = Info { files: vec![file(spec)], ..Default::default() };
        panel_of(1, &info, |_, _| Vec::new()).groups.remove(0)
    }

    #[test]
    fn a_plain_logcat_has_no_notes_and_its_old_name_and_tooltip() {
        let g = group_of(LogcatSpec::default());
        assert!(g.file_notes.is_empty());
        assert_eq!(g.files, vec![("logcat".to_string(), "pixel-7:logcat".to_string())]);
        assert_eq!(g.tips, vec![("logcat".to_string(), "pixel-7: every app".to_string())]);
    }

    #[test]
    fn the_device_filter_is_said_and_its_options_are_in_the_tooltip() {
        let g = group_of(LogcatSpec { advanced: LogcatAdvanced { device_filter: "OkHttp:D *:S".into(), ..Default::default() }, ..Default::default() });
        assert_eq!(g.files[0].1, "pixel-7:logcat · advanced");
        assert_eq!(g.file_notes, vec![("logcat".to_string(), vec!["filtered on the device: lines left out there cannot be shown".to_string()])]);
        assert!(g.tips[0].1.contains("filter on device: OkHttp:D *:S"), "{}", g.tips[0].1);
    }

    #[test]
    fn a_layout_without_dates_says_its_lines_are_ordered_by_arrival() {
        let g = group_of(LogcatSpec { advanced: LogcatAdvanced { layout: LogcatLayout::Brief, ..Default::default() }, ..Default::default() });
        assert_eq!(g.file_notes[0].1, vec!["no dates on these lines: ordered by the time they arrived".to_string()]);
        assert!(g.tips[0].1.contains("layout: brief"), "{}", g.tips[0].1);
    }
}
