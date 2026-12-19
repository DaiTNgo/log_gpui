//! The Terminal button and the floating Log Terminal panel of a Terminal Log
//! Space (openspec change `terminal-log-space`, decisions D2–D4, as changed
//! 2026-12-19: the user types straight into the shell).
//!
//! The button takes the place of Sources in the log tab's top bar and says
//! only "Terminal". The panel drops down from it over the top of the Main
//! View, in two sizes. Its screen is a terminal (`nsh_base::Terminal`) that
//! shows what the shell draws at its prompt: the prompt and the line being
//! edited, with the shell's own editor, history and completion. What a
//! command prints is not drawn there: it is the log. Keys go straight to the
//! shell, while a command runs too. Below the screen: how the command stands,
//! its pending line, Stop and the size. The panel stays open until the
//! button or ⌃` closes it.

use super::terminal as logic;
use crate::kit::*;
use crate::state::*;
use log_core::terminal::keys::SshTarget;
use log_core::terminal::{DisplayCursor, Phase, TerminalState};
use nsh_base::{Terminal, TerminalApi, TerminalEvent, TerminalProps};
use nsh_core::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

thread_local! {
    /// The screen of the panel open now, to give it the keyboard focus.
    static SCREEN: RefCell<Option<ComponentRef<Terminal>>> = const { RefCell::new(None) };
}

/// The button's width: as Sources' (the room is shared).
pub const BUTTON_W: f32 = super::sources::BUTTON_W;
/// The normal panel's width, the rows of its screen and the height of a row of the screen and of the status row.
const NORMAL_W: f32 = 640.0; // token-ok: the Log Terminal panel's own width
const SCREEN_ROWS: f32 = 8.0; // token-ok: what the shell's prompt and its completion menu need
const LINE_H: f32 = 18.0; // token-ok: the Terminal's own row height
const ROW_H: f32 = 26.0; // token-ok: the status row of the panel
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
}

impl TerminalUi {
    pub fn new() -> Self {
        let maximized = crate::config_file::read(SIZE_FILE).is_some_and(|t| t.trim() == "maximized");
        TerminalUi {
            open: signal(false),
            maximized: signal(maximized),
            anchor: element_ref(),
            ssh_hint: signal(None),
            main: signal((0.0, 0.0)),
            blink: signal(false),
            alert: signal(false),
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

fn focus_field(_w: Ws) {
    set_timeout(Duration::from_millis(40), focus_now);
}

fn focus_now() {
    if let Some(api) = SCREEN.with(|s| s.borrow().clone()).and_then(|r| r.api::<TerminalApi>()) {
        api.focus();
    }
}

/// ⌃`: collapsed → open with the keyboard in the screen; open → collapsed.
pub fn toggle(w: Ws) {
    if w.live.terminal.open.get_untracked() {
        collapse(w);
    } else {
        show(w, true);
    }
}

/// The button: opens a collapsed panel (with the focus), collapses an open one.
pub fn press_button(w: Ws) {
    toggle(w);
}

fn collapse(w: Ws) {
    w.live.terminal.open.set(false);
}

/// Normal ↔ maximized (⌃⇧` or the panel's button); kept app-wide.
pub fn toggle_size(w: Ws) {
    let t = w.live.terminal;
    let now = !t.maximized.get_untracked();
    t.maximized.set(now);
    crate::config_file::write(SIZE_FILE, if now { "maximized" } else { "normal" });
}

// ----- the words ----------------------------------------------------------------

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
    // The Open picker is a dialog of its own: the panel gives way to it (and is there again after).
    view().absolute().child(when(move || t.open.get() && is_here(w) && !w.pk.open.get(), move || {
        // The width of what the Main View shows (its viewport), not of the rows
        // (the rows are as wide as the columns: wider than the window when the
        // log has wide columns, which made the maximized panel run off it).
        let viewport = w.hscroll_w.get();
        let mw = if viewport > 0.0 { viewport } else { FALLBACK_MAIN.0 };
        let maximized = t.maximized.get();
        let width = if maximized { mw } else { NORMAL_W };
        overlay()
            .anchor(&t.anchor)
            .placement(Placement::Bottom)
            .align(Align::End)
            .offset(Points(4.0))
            .child(
                view()
                    .w(px(width))
                    .p(px(sp::MD))
                    .gap(px(sp::SM))
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(rgb(pal::LINE.get()))
                    .bg(rgb(pal::BG.get()))
                    .test_id("log-terminal")
                    .child(panel(w)),
            )
    }))
}

/// What the panel holds: the screen (built once for a Log Space, so it keeps
/// the keyboard focus while the shell draws), then what changes with the
/// shell's state.
fn panel(w: Ws) -> View {
    let shown_id = computed(move || logic::shown(w).map(|(id, _)| id));
    view().gap(px(sp::SM)).child(dynamic(move || match shown_id.get() {
        Some(id) => screen(w, id),
        None => view(),
    })).child(dynamic(move || body(w)))
}

/// Takes what the shell drew since the reader last looked, and shows it.
fn pump_display(id: u64, screen: ComponentRef<Terminal>, cursor: &Cell<DisplayCursor>) {
    let Some(api) = screen.api::<TerminalApi>() else { return };
    let Some(link) = logic::link_of(id) else { return };
    let mut at = cursor.get();
    let bytes = link.read_display(&mut at);
    cursor.set(at);
    if !bytes.is_empty() {
        api.write_bytes(&bytes);
    }
}

/// The screen of the Terminal Log Space `id`.
fn screen(w: Ws, id: u64) -> View {
    let t = w.live.terminal;
    let tref = component_ref::<Terminal>();
    SCREEN.with(|s| *s.borrow_mut() = Some(tref.clone()));
    let cursor = Rc::new(Cell::new(DisplayCursor::default()));
    let pump: Rc<dyn Fn()> = {
        let (tref, cursor) = (tref.clone(), cursor.clone());
        Rc::new(move || pump_display(id, tref.clone(), &cursor))
    };
    // The shell drew something (its state moves a revision on): show it.
    {
        let pump = pump.clone();
        effect(move || {
            let _rev = logic::shown(w).map(|(_, s)| s.display_rev);
            let pump = pump.clone();
            untracked(move || pump());
        });
    }
    // What the shell drew is shown as it comes, not at the next tick of the
    // Live pump (that was ~150 ms between a key and its echo): a task awaits
    // the core's wake. It ends with the screen (its owner).
    if let Some(link) = logic::link_of(id) {
        let wake = link.display_wake();
        let pump = pump.clone();
        spawn(async move {
            while wake.recv().await.is_ok() {
                pump();
            }
        });
    }
    // The screen's API is there once it is mounted: what the shell drew before is written then.
    {
        let pump = pump.clone();
        set_timeout(Duration::from_millis(1), move || {
            pump();
            focus_now();
        });
    }
    // The cursor in the palette's text color, as the Device tab's Shell has.
    let cursor_style = nsh_core::element::Style::from(nsh_core::element::StyleRefinement::default().bg(rgba((pal::FG.get() << 8) | 0x99)));
    let term = Terminal::element(TerminalProps {
        font_family: Some(SharedString::from(MONO)).into(),
        font_size: Points(font::MD).into(),
        line_height: Points(LINE_H).into(),
        cursor_style: cursor_style.into(),
        ..Default::default()
    })
    .component_ref(&tref)
    .on_event(move |e: &TerminalEvent| match e {
        TerminalEvent::Data(s) => logic::keys(w, s),
        TerminalEvent::Resize(c, r) => logic::resize(w, *c, *r),
        _ => {}
    });
    view()
        .h(move || {
            let (_, mh) = t.main.get();
            let mh = if mh > 0.0 { mh } else { FALLBACK_MAIN.1 };
            Length::from(px(if t.maximized.get() { (mh / 2.0).max(SCREEN_ROWS * LINE_H) } else { SCREEN_ROWS * LINE_H }))
        })
        .px(px(sp::SM))
        .py(px(sp::XS))
        .rounded(px(radius::MD))
        .bg(rgb(pal::CHROME.get()))
        .label("Log Terminal — keys go to the shell; what a command prints is this Log Space")
        .test_id("log-terminal-screen")
        .child(term.flex_1())
}

/// The status, the pending line, Stop and the size; the notes and the SSH hint: made again with every change of the shell's state.
fn body(w: Ws) -> View {
    let t = w.live.terminal;
    let Some((_, state)) = logic::shown(w) else { return view() };
    let running = state.phase == Phase::Running;
    let mut v = view().gap(px(sp::SM));
    let status = status_text(&state);
    let mut row = view().flex_row().items_center().gap(px(sp::MD)).min_h(px(ROW_H)).px(px(sp::SM));
    row = row.child(ui(status).flex_1().truncate().text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())).test_id("log-terminal-status"));
    if !state.pending.is_empty() {
        row = row.child(mono(state.pending.clone()).text_size(px(font::SM)).text_color(rgb(pal::WARN_TEXT.get())).test_id("log-terminal-pending"));
    }
    if running {
        row = row.child(crate::term_input::stop_button("log-terminal-stop", move || logic::stop(w)));
    }
    row = row.child(
        box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
            .label("Normal or maximized size · ⌃⇧`")
            .tooltip(crate::start::tip("Normal or maximized size · ⌃⇧`"))
            .test_id("log-terminal-size")
            .on_press(move || toggle_size(w))
            .child(icon(ic::EXPAND, size::ICON_SM).text_color(rgb(pal::MUTED.get()))),
    );
    v = v.child(row);
    if let Some(note) = note_text(&state) {
        v = v.child(ui(note).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get())).px(px(sp::SM)).test_id("log-terminal-note"));
    }
    if let Some(target) = t.ssh_hint.get() {
        v = v.child(ssh_chip(w, target));
    }
    v
}

fn ssh_chip(w: Ws, target: SshTarget) -> View {
    let host = target.host.clone();
    view()
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .px(px(sp::SM))
        .child(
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
        )
        // × : not now (it is offered once per host).
        .child(
            box_btn(size::BTN_SM, size::BTN_SM, radius::FULL)
                .label("Dismiss")
                .test_id("log-terminal-ssh-dismiss")
                .on_press(move || logic::dismiss_ssh(w))
                .child(icon(ic::CLOSE, size::ICON_XS).text_color(rgb(pal::MUTED.get()))),
        )
}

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
        let mut s = TerminalState { phase: Phase::Stopped, folder: "/Users/me".into(), command: String::new(), pending: String::new(), full_screen: false, no_marks: false, run_lines: 0, process_id: None, note: String::new(), greeting: String::new(), display_rev: 0 };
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
