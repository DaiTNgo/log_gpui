//! The Terminal button and the floating Log Terminal panel of a Terminal Log
//! Space (openspec change `terminal-log-space`, decisions D2–D4).
//!
//! The button takes the place of Sources in the log tab's top bar and says
//! only "Terminal". The panel drops down from it over the top of the Main
//! View, in two sizes, and shows no output: the prompt and the line being
//! typed, how the command stands, its pending line, Stop, the pinned chips.
//! It stays open until the button or ⌃` closes it; a click in the Main View
//! or Esc only moves the keyboard focus.
//!
//! While a command runs the field is a raw one: what is typed goes to the
//! program as keys (`terminal::raw_text`, `raw_key`) and is kept nowhere.

use super::terminal as logic;
use crate::kit::*;
use crate::state::*;
use log_core::terminal::keys::SshTarget;
use log_core::terminal::{Phase, TerminalState};
use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::time::Duration;

/// The button's width: as Sources' (the room is shared).
pub const BUTTON_W: f32 = super::sources::BUTTON_W;
/// The normal panel's width and the height of its four rows.
const NORMAL_W: f32 = 560.0; // token-ok: the Log Terminal panel's own width
const ROW_H: f32 = 26.0; // token-ok: one row of the panel
/// Before the Main View's size is known (maximized).
const FALLBACK_MAIN: (f32, f32) = (900.0, 600.0); // token-ok: until the Main View has laid out
/// The blink.
const BLINK: Duration = Duration::from_millis(500);

/// The file that keeps the chosen size, app-wide.
const SIZE_FILE: &str = "log_terminal_size";

/// The panel's and the button's signals: one field of `Live`.
#[derive(Clone, Copy)]
pub struct TerminalUi {
    /// The panel is open (its button is the Terminal button).
    pub open: Signal<bool>,
    /// Maximized: as wide as the Main View, half its height. Kept app-wide.
    pub maximized: Signal<bool>,
    /// What is typed at the prompt.
    pub typed: Signal<String>,
    /// The field has the keyboard focus.
    pub focused: Signal<bool>,
    pub field: ElementRef,
    /// The Terminal button, where the panel hangs from.
    pub anchor: ElementRef,
    /// An `ssh` line named a host no Device has: the chip offers to save it.
    pub ssh_hint: Signal<Option<SshTarget>>,
    /// The Main View's size, for the maximized panel.
    pub main: Signal<(f32, f32)>,
    /// Moved on while the button blinks.
    pub blink: Signal<bool>,
    /// The program waits for input and the panel is collapsed.
    pub alert: Signal<bool>,
    /// What a Tab offered: where the word starts, and the names (a list under the prompt).
    pub comp: Signal<Option<(usize, Vec<String>)>>,
    /// The name picked in that list.
    pub sel: Signal<usize>,
    comp_gen: Signal<u64>,
}

impl TerminalUi {
    pub fn new() -> Self {
        let maximized = crate::config_file::read(SIZE_FILE).is_some_and(|t| t.trim() == "maximized");
        TerminalUi {
            open: signal(false),
            maximized: signal(maximized),
            typed: signal(String::new()),
            focused: signal(false),
            field: element_ref(),
            anchor: element_ref(),
            ssh_hint: signal(None),
            main: signal((0.0, 0.0)),
            blink: signal(false),
            alert: signal(false),
            comp: signal(None),
            sel: signal(0),
            comp_gen: signal(0),
        }
    }
}

impl Default for TerminalUi {
    fn default() -> Self {
        Self::new()
    }
}

// ----- opening, focus, size -----------------------------------------------------

/// The room of the Terminal button and of the Sources button beside it: a
/// Terminal Log Space has the first, and keeps the second only when it also
/// follows files. Any other tab keeps Sources' room, as before.
pub fn button_rooms(terminal: bool, has_files: bool) -> (f32, f32) {
    match (terminal, has_files) {
        (false, _) => (0.0, super::sources::BUTTON_W),
        (true, false) => (BUTTON_W, 0.0),
        (true, true) => (BUTTON_W, super::sources::BUTTON_W),
    }
}

/// Whether the tab shown is a Terminal Log Space (its panel and button are there).
pub fn is_here(w: Ws) -> bool {
    logic::shown(w).is_some()
}

/// Shows the panel; `focus`: the keyboard focus goes to its field.
pub fn show(w: Ws, focus: bool) {
    w.live.terminal.open.set(true);
    if focus {
        focus_field(w);
    }
}

fn focus_field(w: Ws) {
    let f = w.live.terminal.field;
    set_timeout(Duration::from_millis(30), move || f.focus());
}

/// ⌃`: collapsed → open with the focus; open without the focus → the focus;
/// open with the focus → collapsed.
pub fn toggle(w: Ws) {
    let t = w.live.terminal;
    if !t.open.get_untracked() {
        show(w, true);
    } else if !t.focused.get_untracked() {
        focus_field(w);
    } else {
        collapse(w);
    }
}

/// The button: opens a collapsed panel (with the focus), collapses an open one.
pub fn press_button(w: Ws) {
    let t = w.live.terminal;
    if t.open.get_untracked() {
        collapse(w);
    } else {
        show(w, true);
    }
}

fn collapse(w: Ws) {
    let t = w.live.terminal;
    t.open.set(false);
    t.focused.set(false);
}

/// Esc: the keyboard focus goes back to the Main View, the panel stays open.
pub fn escape(w: Ws) {
    let t = w.live.terminal;
    // An open list of a Tab closes first; the next Esc gives the focus back.
    if untracked(|| listed(w)).is_some_and(|v| !v.is_empty()) {
        t.comp.set(None);
        return;
    }
    // The field lets go of the keyboard: the window's keys are the Main View's again.
    w.live.terminal.field.blur();
    w.live.terminal.focused.set(false);
}

/// Normal ↔ maximized (⌃⇧` or the panel's button); kept app-wide.
pub fn toggle_size(w: Ws) {
    let t = w.live.terminal;
    let now = !t.maximized.get_untracked();
    t.maximized.set(now);
    crate::config_file::write(SIZE_FILE, if now { "maximized" } else { "normal" });
}

// ----- the words ----------------------------------------------------------------

/// `This Mac ~/app ›`.
pub fn prompt_text(state: &TerminalState) -> String {
    let here = crate::os_words::shown_device_here(crate::os_words::LOCAL_DEVICE);
    format!("{here} {} ›", log_core::terminal::source::tilde(&state.folder))
}

/// What the panel says of how the shell stands, besides the prompt.
pub fn status_text(state: &TerminalState) -> String {
    if state.full_screen {
        return "Full-screen program: use your own terminal · ⌃C or q to leave".to_string();
    }
    match state.phase {
        Phase::Stopped => "Shell stopped · Enter to start".to_string(),
        Phase::Starting => "Starting the shell…".to_string(),
        Phase::Idle => state.greeting.clone(),
        Phase::Running => format!("{} · running · {} lines", state.command, super::held::grouped(state.run_lines)),
    }
}

/// The note shown under the status: no marks, a kill.
pub fn note_text(state: &TerminalState) -> Option<String> {
    if state.no_marks {
        return Some("Your shell gives no command marks: each line runs on its own; `cd` is kept, `export` and aliases are not.".to_string());
    }
    Some(state.note.clone()).filter(|n| !n.is_empty())
}

// ----- the button ---------------------------------------------------------------

/// The Terminal button of a Terminal Log Space (nothing elsewhere), with the
/// panel hanging from it.
pub fn button(w: Ws) -> View {
    let t = w.live.terminal;
    let here = computed(move || is_here(w));
    view().flex_none().relative().w(move || Length::from(px(if here.get() { BUTTON_W } else { 0.0 }))).h(px(size::BTN)).child(dynamic(move || {
        if !here.get() {
            return view();
        }
        let alert = t.alert;
        view()
            .w(px(BUTTON_W))
            .h(px(size::BTN))
            .px(px(sp::MD))
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .bg(move || {
                if alert.get() {
                    // Waiting for input: amber and still with Reduce Motion, else blinking.
                    if amber(true, t.blink.get(), reduce_motion()) { rgb(pal::WARN_SOFT.get()) } else { no_ground() }
                } else {
                    soft_ground(t.open.get())
                }
            })
            .hover(|s| s.bg(rgb(pal::HOVER.get())))
            .label("Terminal — type commands here; their output is this Log Space")
            .test_id("live-terminal")
            .element_ref(&t.anchor)
            .on_press(move || press_button(w))
            .child(icon(ic::TERMINAL, size::ICON).text_color(rgb(pal::MUTED.get())))
            .child(ui("Terminal").text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())))
    }))
    .child(panel_holder(w))
}

/// Whether the button is amber now: it says the program waits for input
/// (`alert`) and either blinks (`blink_on` is the lit half) or, with Reduce
/// Motion, stays lit.
pub fn amber(alert: bool, blink_on: bool, reduce_motion: bool) -> bool {
    alert && (reduce_motion || blink_on)
}

/// Keeps `alert` and `blink` right: while the panel is collapsed and the
/// program waits for input the button blinks, or stays amber with Reduce
/// Motion. Looked at often only while a command runs.
pub fn install(w: Ws) {
    use crate::palette_ui::Command;
    let t = w.live.terminal;
    // The user's own: MCP neither lists nor runs them (`mcp::cmds`, task 5.3). ⌃` itself is `terminal.toggle`.
    w.palette.add(Command { log_only: true, ..Command::window("log_terminal.toggle", "Terminal", "Show / Hide the Log Terminal", toggle) });
    w.palette.add(Command { key: "ctrl+shift+`".into(), log_only: true, ..Command::window("log_terminal.maximize", "Terminal", "Normal / Maximized Log Terminal", toggle_size) });
    fn tick(w: Ws) {
        let t = w.live.terminal;
        let waiting = logic::shown(w).is_some_and(|(id, s)| logic::waits(id, &s)) && !t.open.get_untracked();
        if t.alert.get_untracked() != waiting {
            t.alert.set(waiting);
        }
        if waiting && !reduce_motion() {
            t.blink.set(!t.blink.get_untracked());
        } else if t.blink.get_untracked() {
            t.blink.set(false);
        }
        set_timeout(BLINK, move || tick(w));
    }
    tick(w);
    // Opening the panel ends the blink at once.
    effect(move || {
        if t.open.get() {
            untracked(|| {
                t.alert.set(false);
                t.blink.set(false);
            });
        }
    });
}

// ----- the panel ----------------------------------------------------------------

fn panel_holder(w: Ws) -> View {
    let t = w.live.terminal;
    view().absolute().child(when(move || t.open.get() && is_here(w), move || {
        let (mw, mh) = t.main.get();
        let (mw, mh) = if mw > 0.0 { (mw, mh) } else { FALLBACK_MAIN };
        let maximized = t.maximized.get();
        let (width, min_h) = if maximized { (mw, mh / 2.0) } else { (NORMAL_W, 4.0 * ROW_H + 2.0 * sp::MD) };
        overlay()
            .anchor(&t.anchor)
            .placement(Placement::Bottom)
            .align(Align::End)
            .offset(Points(4.0))
            .child(
                view()
                    .w(px(width))
                    .min_h(px(min_h))
                    .p(px(sp::MD))
                    .gap(px(sp::SM))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(rgb(pal::LINE.get()))
                    .bg(rgb(pal::BG.get()))
                    .test_id("log-terminal")
                    .child(keys(w))
                    .child(panel(w)),
            )
    }))
}

/// What the panel holds: the prompt row (built once, so the field keeps the
/// keyboard focus while lines come), then what changes with the shell's state.
fn panel(w: Ws) -> View {
    view().gap(px(sp::SM)).child(prompt_row(w)).child(dynamic(move || body(w)))
}

/// The status, the notes and the chips: made again with every change of the shell's state.
fn body(w: Ws) -> View {
    let t = w.live.terminal;
    let Some((id, state)) = logic::shown(w) else { return view() };
    let running = state.phase == Phase::Running;
    let mut v = view().gap(px(sp::SM));
    // How the command stands and its pending line.
    let status = status_text(&state);
    if !status.is_empty() || !state.pending.is_empty() {
        let mut row = view().flex_row().items_center().gap(px(sp::MD)).min_h(px(ROW_H)).px(px(sp::SM));
        if !status.is_empty() {
            row = row.child(ui(status).text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())).test_id("log-terminal-status"));
        }
        if !state.pending.is_empty() {
            row = row.child(mono(state.pending.clone()).text_size(px(font::SM)).text_color(rgb(pal::WARN_TEXT.get())).test_id("log-terminal-pending"));
        }
        v = v.child(row);
    }
    if let Some(note) = note_text(&state) {
        v = v.child(ui(note).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get())).px(px(sp::SM)).test_id("log-terminal-note"));
    }
    if let Some(v_names) = listed(w).filter(|v| !v.is_empty()) {
        v = v.child(comp_list(w, v_names));
    }
    let hint = t.ssh_hint.get();
    let pins = logic::pins_of(w, id);
    v = v.child(chips_row(w, pins, hint, running));
    v
}

fn prompt_row(w: Ws) -> View {
    let t = w.live.terminal;
    let running = computed(move || logic::shown(w).is_some_and(|(_, s)| s.phase == Phase::Running));
    let prompt = computed(move || logic::shown(w).map(|(_, s)| prompt_text(&s)).unwrap_or_default());
    let tip = computed(move || logic::shown(w).map(|(_, s)| log_core::terminal::source::tilde(&s.folder)).unwrap_or_default());
    view()
        .h(px(crate::term_input::PROMPT_H))
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .child(
            mono(move || SharedString::from(prompt.get()))
                .flex_none()
                .font_weight(font::weight::bold())
                .text_color(rgb(pal::ACCENT_TEXT.get()))
                .tooltip(view().px(px(sp::MD)).py(px(sp::XS)).rounded(px(radius::MD)).bg(rgb(pal::FG.get())).child(ui(move || SharedString::from(tip.get())).text_size(px(font::SM)).text_color(rgb(pal::BG.get()))))
                .test_id("log-terminal-prompt"),
        )
        .child(
            crate::term_input::line_field(t.typed)
                .placeholder(move || if running.get() { "keys go to the running command".to_string() } else { "type a command".to_string() })
                .label("Log Terminal")
                .on_change(move |s: &str| {
                    // A command runs: what is typed goes to it as keys and is kept nowhere.
                    if running.get_untracked() {
                        logic::raw_text(w, s);
                        t.typed.set(String::new());
                    } else {
                        t.typed.set(s.to_string());
                    }
                })
                .on_submit(move |_: &str| logic::submit(w, &t.typed.get_untracked()))
                .on_focus(move || t.focused.set(true))
                .on_blur(move || t.focused.set(false))
                .element_ref(&t.field)
                .test_id("log-terminal-input"),
        )
        .child(when(move || running.get(), move || crate::term_input::stop_button("log-terminal-stop", move || logic::stop(w))))
        .child(
            box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
                .label("Normal or maximized size · ⌃⇧`")
                .tooltip(crate::start::tip("Normal or maximized size · ⌃⇧`"))
                .test_id("log-terminal-size")
                .on_press(move || toggle_size(w))
                .child(icon(ic::EXPAND, size::ICON_SM).text_color(rgb(pal::MUTED.get()))),
        )
}

fn chips_row(w: Ws, pins: Vec<String>, hint: Option<SshTarget>, running: bool) -> View {
    let mut row = view().flex_row().flex_wrap().items_center().gap(px(sp::SM)).px(px(sp::SM)).label("Pinned commands").test_id("log-terminal-pins");
    for (i, line) in pins.into_iter().enumerate() {
        let (run, menu) = (line.clone(), line.clone());
        row = row.child(
            row_btn()
                .opacity(if running { alpha::DISABLED } else { 1.0 })
                .h(px(size::BTN_SM))
                .px(px(sp::MD))
                .rounded(px(radius::FULL))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .bg(rgb(pal::CHROME.get()))
                .tooltip(crate::start::tip(format!("Run {line} · right-click to unpin")))
                .test_id(&format!("log-terminal-pin-{i}"))
                .on_press(move || logic::run_pinned(w, &run))
                .on_context_menu(move |e: &ContextMenuEvent| {
                    let line = menu.clone();
                    let _ = popup_menu_at(vec![MenuItem::new("Unpin").on_select(move || logic::unpin(w, &line))], e.page_position);
                })
                .child(mono(line.clone()).text_size(px(font::SM)).text_color(rgb(pal::ACCENT_TEXT.get()))),
        );
    }
    // Pin what is typed.
    row = row.child(
        row_btn()
            .h(px(size::BTN_SM))
            .px(px(sp::MD))
            .rounded(px(radius::FULL))
            .border_1()
            .border_color(rgb(pal::LINE_SOFT.get()))
            .tooltip(crate::start::tip("Pin the line typed as a chip"))
            .test_id("log-terminal-pin-add")
            .on_press(move || {
                let line = w.live.terminal.typed.get_untracked();
                logic::pin(w, &line);
            })
            .child(ui("Pin").text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get()))),
    );
    if let Some(target) = hint {
        let host = target.host.clone();
        row = row.child(
            row_btn()
                .h(px(size::BTN_SM))
                .px(px(sp::MD))
                .rounded(px(radius::FULL))
                .border_1()
                .border_color(rgb(pal::ACCENT_BORDER.get()))
                .bg(rgb(pal::ACCENT_SOFT.get()))
                .tooltip(crate::start::tip("An SSH Device reads files with history, reconnects, and has its own Terminal"))
                .test_id("log-terminal-ssh-hint")
                .on_press(move || logic::save_ssh(w))
                .child(ui(format!("Save {host} as an SSH Device")).text_size(px(font::CAP)).text_color(rgb(pal::ACCENT_TEXT.get()))),
        );
        // × : not now (it is offered once per host).
        row = row.child(
            box_btn(size::BTN_SM, size::BTN_SM, radius::FULL)
                .label("Dismiss")
                .test_id("log-terminal-ssh-dismiss")
                .on_press(move || logic::dismiss_ssh(w))
                .child(icon(ic::CLOSE, size::ICON_XS).text_color(rgb(pal::MUTED.get()))),
        );
    }
    row
}

// ----- Tab completion -----------------------------------------------------------

/// The last word of the line `typed`, where it starts, and whether a
/// command's name goes there (the Device Terminal's rule, `term_shell::last_word`).
fn last_word(typed: &str) -> Option<(usize, String, bool)> {
    let (at, word, command) = crate::term_shell::last_word(&format!("!{typed}"))?;
    Some((at - 1, word, command))
}

/// `typed` with its last word (at `at`) put as `name` (`term_shell::put_word`).
fn put_word(typed: &str, at: usize, name: &str, whole: bool) -> String {
    let line = crate::term_shell::put_word(&format!("!{typed}"), at + 1, name, whole);
    line.strip_prefix('!').unwrap_or(&line).to_string()
}

/// The names a Tab offered that the last word, as typed now, still starts;
/// `None` when no list is open or that word is another.
pub fn listed(w: Ws) -> Option<Vec<String>> {
    let t = w.live.terminal;
    let (at, names) = t.comp.get()?;
    let (now, word, _) = last_word(&t.typed.get())?;
    if now != at {
        return None;
    }
    Some(names.into_iter().filter(|n| n.starts_with(&word)).collect())
}

/// Puts `name` as the last word of the line, the list closed.
fn take_name(w: Ws, name: &str) {
    let t = w.live.terminal;
    let q = t.typed.get_untracked();
    if let Some((at, _, _)) = last_word(&q) {
        t.typed.set(put_word(&q, at, name, true));
    }
    t.comp.set(None);
    t.sel.set(0);
}

/// Tab at the prompt: the shell's folder says what the last word completes
/// to (a command's name where one goes, else a file's). One name is put in
/// the line; several put what they share and open a list; a Tab on a list
/// takes the one picked. An answer that comes late (after another Tab or a
/// change of the line) is dropped.
pub fn complete(w: Ws) {
    let t = w.live.terminal;
    if let Some(v) = untracked(|| listed(w)).filter(|v| !v.is_empty()) {
        return take_name(w, &v[t.sel.get_untracked().min(v.len() - 1)]);
    }
    let q = t.typed.get_untracked();
    let Some((at, word, command)) = last_word(&q) else { return };
    let Some((_, state)) = logic::shown(w) else { return };
    if state.phase == Phase::Running {
        return;
    }
    let folder = if state.folder.is_empty() { logic::home().to_string_lossy().into_owned() } else { state.folder.clone() };
    t.comp_gen.update(|g| *g += 1);
    let asked_gen = t.comp_gen.get_untracked();
    w.root.run(|| {
        spawn(async move {
            let got = crate::term_shell::complete_local(folder, command, word.clone()).await;
            if t.comp_gen.get_untracked() != asked_gen || t.typed.get_untracked() != q {
                return;
            }
            let Some((names, home)) = got else { return };
            let names: Vec<String> = names.iter().map(|n| crate::term_shell::tilde(n, &word, home.as_deref())).collect();
            match names.as_slice() {
                [] => {}
                [one] => t.typed.set(put_word(&q, at, one, true)),
                _ => {
                    let shared = crate::term_shell::common(&names);
                    if shared.chars().count() > word.chars().count() {
                        t.typed.set(put_word(&q, at, &shared, false));
                    }
                    t.sel.set(0);
                    t.comp.set(Some((at, names)));
                }
            }
        });
    });
}

/// ↑ ↓ on an open list move the pick; else they walk the lines typed before.
fn arrow(w: Ws, down: bool) {
    let t = w.live.terminal;
    if let Some(v) = untracked(|| listed(w)).filter(|v| !v.is_empty()) {
        let s = t.sel.get_untracked();
        t.sel.set(if down { (s + 1).min(v.len() - 1) } else { s.saturating_sub(1) });
        return;
    }
    logic::recall(w, down);
}

/// The names of an open list, the one picked marked; a press takes one.
fn comp_list(w: Ws, names: Vec<String>) -> View {
    let t = w.live.terminal;
    let at = t.sel.get().min(names.len().saturating_sub(1));
    let mut list = view().flex_row().flex_wrap().gap(px(sp::XS)).px(px(sp::SM)).test_id("log-terminal-complete");
    for (i, n) in names.into_iter().enumerate() {
        let name = n.clone();
        list = list.child(
            row_btn()
                .h(px(size::BTN_SM))
                .px(px(sp::MD))
                .rounded(px(radius::MD))
                .bg(rgb(if i == at { pal::ACCENT_SOFT.get() } else { pal::CHROME.get() }))
                .test_id(&format!("log-terminal-comp-{i}"))
                .on_press(move || take_name(w, &name))
                .child(mono(n).text_size(px(font::SM)).text_color(rgb(pal::FG2.get()))),
        );
    }
    list
}

// ----- keys ---------------------------------------------------------------------

/// The keys of the field, bound while it has the keyboard focus: ↑ ↓ history
/// at the prompt; while a command runs, every key goes to the program
/// (Esc, ⌘-shortcuts and ⌃` stay the app's); Esc gives the focus back.
pub fn keys(w: Ws) -> View {
    let t = w.live.terminal;
    let running = computed(move || logic::shown(w).is_some_and(|(_, s)| s.phase == Phase::Running));
    let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
    let focused = computed(move || t.focused.get() && is_here(w));
    view()
        .child(when(move || focused.get(), move || {
            on_key_with("escape", always, move |_| escape(w));
            view()
        }))
        // At the prompt: ↑ ↓ walk the lines typed before.
        .child(when(move || focused.get() && !running.get(), move || {
            on_key_with("up", always, move |_| arrow(w, false));
            on_key_with("down", always, move |_| arrow(w, true));
            on_key_with("tab", always, move |_| complete(w));
            view()
        }))
        // A command runs: the keys a terminal sends.
        .child(when(move || focused.get() && running.get(), move || {
            for key in RAW_KEYS {
                let name = *key;
                on_key_with(name, always, move |_| logic::raw_key(w, name));
            }
            if apple_keys() {
                for c in b'a'..=b'z' {
                    let key: &'static str = Box::leak(format!("ctrl+{}", c as char).into_boxed_str());
                    on_key_with(key, always, move |_| logic::raw_key(w, key));
                }
            } else {
                // Where Ctrl is the app's modifier, only ⌃C and ⌃D are the program's (⌃C also copies a selection).
                for key in ["ctrl+c", "ctrl+d"] {
                    on_key_with(key, KeyOptions { when: When::Always, pass_through: key == "ctrl+c", ..KeyOptions::default() }, move |_| logic::raw_key(w, key));
                }
            }
            view()
        }))
}

/// Keys with a meaning to a program that the field does not type itself.
const RAW_KEYS: &[&str] = &["backspace", "tab", "shift+tab", "up", "down", "left", "right", "home", "end", "delete", "pageup", "pagedown"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_blinks_and_with_reduce_motion_stays_amber() {
        // Nothing waits: never amber.
        assert!(!amber(false, true, false) && !amber(false, true, true));
        // Waiting: lit on one half of the blink, dark on the other.
        assert!(amber(true, true, false) && !amber(true, false, false));
        // Reduce Motion: amber and still, whatever half it is.
        assert!(amber(true, false, true) && amber(true, true, true));
    }

    #[test]
    fn the_words_of_the_panel_follow_the_shell() {
        let mut s = TerminalState { phase: Phase::Stopped, folder: "/Users/me".into(), command: String::new(), pending: String::new(), full_screen: false, no_marks: false, run_lines: 0, process_id: None, note: String::new(), greeting: String::new() };
        assert_eq!(status_text(&s), "Shell stopped · Enter to start");
        s.phase = Phase::Starting;
        assert_eq!(status_text(&s), "Starting the shell…");
        s.phase = Phase::Running;
        s.command = "npm run dev".into();
        s.run_lines = 1200;
        assert_eq!(status_text(&s), "npm run dev · running · 1,200 lines");
        s.full_screen = true;
        assert!(status_text(&s).starts_with("Full-screen program"), "{}", status_text(&s));
        s.full_screen = false;
        assert_eq!(note_text(&s), None);
        s.no_marks = true;
        assert!(note_text(&s).unwrap().contains("no command marks"), "{:?}", note_text(&s));
        s.no_marks = false;
        s.note = "Stopped by force and started again".into();
        assert_eq!(note_text(&s).as_deref(), Some("Stopped by force and started again"));
    }
}
