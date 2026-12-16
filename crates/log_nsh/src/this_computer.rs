//! This Computer in the Devices dock (change `this-computer`): a built-in
//! row, not a saved Device (no Settings, no tab, no Connect). A click or a
//! double click opens the Open picker at its section with Follow on; its
//! right click menu has one item, "Follow output of a program…", which is
//! also in the picker's this-computer section.
//!
//! "Follow output of a program…" is a small card: the path of a log file,
//! the command to run in the user's own terminal so the program's output
//! goes to that file, a hint about buffered output, and Follow, which follows
//! the file at once even when it is not there yet (the source waits for it).
//! The app runs nothing. The words and rules are in [`crate::program_log`].

use crate::kit::*;
use crate::picker::Platform;
use crate::program_log;
use crate::state::*;
use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::cell::Cell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Width of the card.
const CARD_W: f32 = 520.0; // token-ok: one-of-a-kind card width
/// The card's padding.
const CARD_PAD: f32 = 18.0; // token-ok: the card's own padding
/// Gap between the window top and the card (one-of-a-kind).
const BACKDROP_TOP: f32 = 120.0; // token-ok: card sits in the upper third

/// How long after the picker opened from the dock a press on its backdrop is
/// the second click of a double click, not a press outside: the system's
/// double-click time.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

thread_local! {
    /// When the picker was opened from the This Computer row.
    static PICKER_FROM_DOCK: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Whether the picker opened from the This Computer row a moment ago: the
/// second press of a double click lands on its backdrop, and must not close it.
pub fn just_opened() -> bool {
    PICKER_FROM_DOCK.with(|c| c.get()).is_some_and(|at| at.elapsed() < DOUBLE_CLICK)
}

/// The "Follow output of a program…" card: open, the path typed, and the
/// Live Log Space the file joins (None: a new one).
#[derive(Clone, Copy)]
pub struct Prog {
    pub open: Signal<bool>,
    pub path: Signal<String>,
    pub into: Signal<Option<u64>>,
}

impl Prog {
    pub fn new() -> Self {
        Prog { open: signal(false), path: signal(String::new()), into: signal(None) }
    }
}

impl Default for Prog {
    fn default() -> Self {
        Self::new()
    }
}

/// A click or a double click on the row: the Open picker at this computer's
/// section, with Follow on. No tab opens.
pub fn click(w: Ws) {
    if w.pk.open.get_untracked() {
        return;
    }
    w.open_picker();
    w.pk.opt.follow_local.set(true);
    w.pk.opt.here.set(true);
    PICKER_FROM_DOCK.with(|c| c.set(Some(Instant::now())));
}

/// The row's right click menu: "Follow output of a program…" and nothing else.
pub fn row_menu(w: Ws, at: Point<Points>) {
    let items = vec![MenuItem::new("Follow output of a program…").on_select(move || open_dialog(w))];
    let _ = popup_menu_at(items, at);
}

/// The Project's folder for the shown Log Space (or the folder the app
/// started in), where the default log file goes.
fn project(w: Ws) -> Option<PathBuf> {
    let first = w.file.with_untracked(|f| f.as_ref().and_then(|f| f.space.files.first().map(|x| x.path.clone())));
    program_log::project_root(first.as_deref(), std::env::current_dir().ok().as_deref())
}

/// "Follow output of a program…": the card, with the default path. From the
/// picker, the Live Log Space it had picked (if any) is where the file goes.
pub fn open_dialog(w: Ws) {
    let into = if w.pk.open.get_untracked() { crate::picker_ui::follow_dest(w) } else { None };
    w.close_picker();
    let p = w.dev.prog;
    p.path.set(program_log::default_path(project(w).as_deref()));
    p.into.set(into);
    p.open.set(true);
}

fn close(w: Ws) {
    w.dev.prog.open.set(false);
}

/// Follow: the file typed is followed as a Local Live File, whether it is
/// there yet or not. Bypasses what the picker lists (`pk_targets` takes only
/// files that exist).
fn follow(w: Ws) {
    let p = w.dev.prog;
    let typed = p.path.get_untracked();
    let Some(path) = program_log::followed_path(&typed) else {
        w.say(if typed.trim().is_empty() { "Type the file to follow".to_string() } else { "Type the full path of the file, such as ~/logs/program.log".to_string() });
        return;
    };
    let into = p.into.get_untracked();
    close(w);
    crate::picker_ui::follow_paths(w, vec![path], into);
}

/// The sample command as it reads now, for this platform.
fn command_text(path: &str) -> String {
    program_log::sample_command(Platform::current(), path)
}

/// Copy: the sample command on the clipboard.
fn copy(w: Ws) {
    let c = command_text(&w.dev.prog.path.get_untracked());
    let _ = set_clipboard_text(c);
    w.say("Copied the command".to_string());
}

pub fn overlay(w: Ws) -> impl IntoElement {
    let p = w.dev.prog;
    when(move || p.open.get(), move || {
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| close(w));
        let command = computed(move || command_text(&p.path.get()));
        let label = |t: &'static str| ui(t).text_size(px(font::CAP)).font_weight(weight::semibold()).text_color(rgb(pal::MUTED.get()));
        let card = dialog_surface(CARD_W)
            .p(px(CARD_PAD))
            .gap(px(sp::LG))
            .label("Follow output of a program")
            .test_id("prog-dialog")
            .on_press(|| {})
            .child(ui("Follow output of a program").text_size(px(font::TITLE)).font_weight(weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(text("The app runs nothing. Run your program in your own terminal with the command below, and the app follows the file it writes.").font_family(SANS).text_size(px(font::MD)).text_color(rgb(pal::MUTED.get())))
            .child(label("Log file"))
            .child(
                input()
                    .h(px(size::SMALL_BAR_H))
                    .px(px(sp::MD))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(pal::ACCENT_BORDER.get()))
                    .font_family(MONO)
                    .text_size(px(font::MONO))
                    .label("Log file")
                    .value(p.path)
                    .on_change(move |s: &str| p.path.set(s.to_string()))
                    .on_submit(move |_: &str| follow(w))
                    .auto_focus(true)
                    .test_id("prog-path"),
            )
            .child(label("Run this in your terminal"))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(sp::MD))
                    .p(px(sp::MD))
                    .rounded(px(radius::MD))
                    .bg(rgb(pal::CHROME.get()))
                    .child(text(move || SharedString::from(command.get())).font_family(MONO).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())).flex_1().min_w(px(0.0)).test_id("prog-command"))
                    .child(crate::devices::tab::button("Copy", "prog-copy", false, move || copy(w))),
            )
            .child(text(program_log::BUFFER_HINT).font_family(SANS).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get())).test_id("prog-hint"))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::MD))
                    .pt(px(sp::XS))
                    .child(spacer())
                    .child(crate::devices::tab::button("Cancel", "prog-cancel", false, move || close(w)))
                    .child(crate::devices::tab::button("Follow", "prog-follow", true, move || follow(w))),
            );
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(BACKDROP_TOP))
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(pal::BACKDROP.get())).test_id("prog-backdrop").on_press(move || close(w)))
            .child(card)
    })
}
