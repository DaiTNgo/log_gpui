//! The Commands tab of one Terminal Command, with two views as a Device's
//! tab: the form that edits it (a click in the Commands dock), and what it
//! printed when it ran from here (a double click, or Run). The form: its
//! name, its Set (which decides the Projects it is in), what it does and its
//! script; it saves as you type, into the Set's `commands.toml`. A built-in
//! opens to read. The result view: the command, the Device it ran on, where
//! it is, Run again and Stop, then each step and what it printed.
//!
//! The script is one step per line, as `run` in `commands.toml`: a line
//! starting with `/` is another Terminal Command, any other a shell command
//! on the Device. `{service}` is a value typed when it runs: the command
//! then takes `<service>`; on a Device with a Device Variable `service`, its
//! value is used and nothing is asked (`engine::spec_on`).

use super::dock::{check, small_btn};
use super::run::{self, Run, Status};
use super::*;
use crate::device::Kind as DevKind;
use crate::devices::Conn;
use crate::terminal::Kind;
use crate::kit::*;
use crate::start::tip;
use nsh_core::element::desktop::{MenuItem, popup_menu, popup_menu_at};
use nsh_core::keymap::When;
use nsh_core::element::input;

/// The Name field in the head: room for about 20 characters of `/name` at the title size.
const NAME_W: f32 = 190.0;
/// The form's measure: a line of script reads in one go.
const FORM_MAX_W: f32 = 760.0;
/// The form's side and bottom padding, wider than `sp::SECTION` so it sits in from the tab's edge.
const PAGE_PAD: f32 = 28.0;
/// A built-in's example box, and a result button: 11 pt across, between
/// `sp::LG` and `sp::XL`, kept as it was.
const BOX_PAD_X: f32 = 11.0;
/// The example box's padding down, between `sp::MD` and `sp::LG`, kept as it was.
const BOX_PAD_Y: f32 = 9.0;
/// The Script field shows about four lines before it grows.
const SCRIPT_MIN_H: f32 = 84.0;
/// "Run on": wide enough for a Device's name and its short address.
const PICK_W: f32 = 320.0;
/// The values field of "Run": room for a few `<value>`s.
const ARGS_W: f32 = 220.0;
/// The `{value}` column of the values list: room for a dozen characters.
const VAR_W: f32 = 96.0;
/// About the height of a line of the result (12.5 pt monospace), before it is measured.
const LINE_H: f32 = 18.0;
/// The Set menu: room for "this Project and …" under a Set's name.
const SET_MENU_W: f32 = 310.0;
/// The Set button's chevron, a notch under `size::ICON_XS`.
const CHEV: f32 = 9.0;

/// The values a script takes, in order: `{service}`, not `{args}` / `{1}` / `{device}`.
pub fn vars_of(script: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = script;
    while let Some(i) = rest.find('{') {
        rest = &rest[i + 1..];
        let Some(j) = rest.find('}') else { break };
        let v = &rest[..j];
        if !v.is_empty() && v.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') && v != "args" && v != "device" && v != "user" && !v.chars().all(|c| c.is_ascii_digit()) && !out.iter().any(|x| x == v) {
            out.push(v.to_string());
        }
        rest = &rest[j + 1..];
    }
    out
}

/// What the command takes, from its script; a script of `{1}` / `{args}` keeps what it had.
fn args_for(script: &str, had: &str) -> String {
    let v = vars_of(script);
    if v.is_empty() { if script.contains("{1}") || script.contains("{args}") { had.to_string() } else { String::new() } } else { v.iter().map(|x| format!("<{x}>")).collect::<Vec<_>>().join(" ") }
}

fn draft(w: Ws, page: &str) -> Option<Draft> {
    w.cmds.drafts.with(|m| m.get(page).cloned())
}

/// The command as the files hold it now (`None` once it is gone).
fn current(w: Ws, d: &Draft) -> Option<TermCmd> {
    match &d.file {
        None => model::builtins().into_iter().find(|c| c.name == d.name),
        Some(f) => sets(w).into_iter().find(|s| &s.file == f).and_then(|s| s.cmds.into_iter().find(|c| c.name == d.name)),
    }
}

/// Writes the draft of tab `page` to its file; with `rename`, a new usable name renames the tab.
fn save(w: Ws, page: &str, rename: bool) {
    let Some(mut d) = draft(w, page) else { return };
    let Some(file) = d.file.clone() else { return };
    // The name typed is checked on every save, so what is wrong with it stays
    // said until the name is mended, not only until the next key in another
    // field (ticket 24, row 1). Only `rename` takes it.
    let typed = d.name_q.trim().trim_start_matches('/').to_string();
    d.bad = if typed.is_empty() || !typed.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        "A name is letters, digits, - and _".to_string()
    } else if typed != d.name && (find(w, &typed).is_some() || model::builtins().iter().any(|b| b.name == typed)) {
        format!("/{typed} is already a command")
    } else {
        String::new()
    };
    let name = if rename && d.bad.is_empty() { typed } else { d.name.clone() };
    d.args = args_for(&d.script, &d.args);
    let text = CmdText { name: name.clone(), args: d.args.clone(), about: d.about.clone(), run: d.script.lines().map(str::to_string).collect(), key: d.key.clone(), types: d.types.clone(), ask: d.ask };
    if let Err(e) = store::put(&file, Some(&d.name), &text) {
        d.bad = e;
    }
    let old = d.name.clone();
    d.name = name.clone();
    if old != name {
        // The pin follows the name.
        if pinned(w, &old) {
            toggle_pin(w, &old);
            toggle_pin(w, &name);
        }
        let (op, np) = (Page::Command(page.to_string()), Page::Command(name.clone()));
        w.cmds.drafts.update(|m| {
            m.remove(page);
            m.insert(name.clone(), d);
        });
        w.cmds.runs.update(|m| {
            if let Some(r) = m.remove(page) {
                m.insert(name.clone(), r);
            }
        });
        w.pages.update(|v| {
            for p in v.iter_mut() {
                if *p == op {
                    *p = np.clone();
                }
            }
        });
        if w.page.with(|p| p.as_ref() == Some(&op)) {
            w.page.set(Some(np));
        }
    } else {
        w.cmds.drafts.update(|m| {
            m.insert(page.to_string(), d);
        });
    }
    terminal::reload_now(w);
}

fn set_field(w: Ws, page: &str, f: impl FnOnce(&mut Draft)) {
    w.cmds.drafts.update(|m| {
        if let Some(d) = m.get_mut(page) {
            f(d);
        }
    });
    save(w, page, false);
}

/// The fields keep their own text: the files read again do not build them anew
/// (the cursor stays). A new name is saved on Enter or when the field is left.
/// Under the name and the header, the view the tab is on: the form, or what
/// the command printed when it ran from here ([`result_body`]).
pub fn page(w: Ws, name: String) -> View {
    let Some(d) = untracked(|| draft(w, &name)) else {
        return view().flex_1().child(ui("This command is no longer open.").p(px(sp::XXXL)).text_color(rgb(pal::FAINT.get())));
    };
    let ro = d.file.is_none();
    let name_q = signal(d.name_q.clone());
    let page = name.clone();
    let p1 = page.clone();
    let name_field: View = if ro {
        view().w(px(NAME_W)).child(mono(format!("/{name}")).text_size(px(font::TITLE)).font_weight(font::weight::semibold()).text_color(rgb(pal::ACCENT_TEXT.get())))
    } else {
        let (p2, p3, p4) = (page.clone(), page.clone(), page.clone());
        view().child(input()
            .w(px(NAME_W))
            .h(px(size::SMALL_BAR_H))
            .font_family(crate::kit::mono_family())
            .text_size(px(font::TITLE))
            .label("Name")
            .value(name_q)
            .on_change(move |s: &str| {
                name_q.set(s.to_string());
                let s = s.to_string();
                w.cmds.drafts.update(|m| {
                    if let Some(d) = m.get_mut(&p2) {
                        d.name_q = s;
                    }
                });
            })
            .submit_behavior(nsh_core::SubmitBehavior::Submit)
            .on_submit(move |_: &str| save(w, &p3, true))
            .on_blur(move || save(w, &p4, true))
            .test_id("cmd-name")
            )
    };
    let head = view()
        .h(px(size::BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::LG))
        .px(px(sp::XXL))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(name_field)
        .child(dynamic(move || {
            w.term.loaded.with(|_| ());
            w.cmds.drafts.with(|_| ());
            let Some(d) = untracked(|| draft(w, &p1)) else { return view() };
            let Some(c) = current(w, &d) else { return view() };
            header(w, &p1, &d, &c)
        }));
    // Only which view shows: typing in the form does not build it anew.
    let pv = page.clone();
    let shown = computed(move || w.cmds.drafts.with(|m| m.get(&pv).map(|d| d.view).unwrap_or_default()));
    let pb = page.clone();
    let body = dynamic(move || match shown.get() {
        CmdView::Edit => untracked(|| edit_body(w, pb.clone())),
        CmdView::Result => untracked(|| result_body(w, pb.clone())),
    });
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG.get())).test_id("page-command").child(head).child(view().flex_1().min_h(px(0.0)).child(body))
}

/// The form: what it does, its script, its values, pinned.
fn edit_body(w: Ws, page: String) -> View {
    let Some(d) = draft(w, &page) else { return view() };
    let ro = d.file.is_none();
    let name = d.name.clone();
    let about = signal(d.about.clone());
    let script = signal(d.script.clone());
    let gone = {
        let page = page.clone();
        move || untracked(|| draft(w, &page)).and_then(|d| current(w, &d)).is_none()
    };
    let (pn, pa, ps, pq, pr) = (page.clone(), page.clone(), page.clone(), page.clone(), page.clone());
    let mut body = view().w_full().max_w(px(FORM_MAX_W)).px(px(PAGE_PAD)).pt(px(sp::XXXL)).pb(px(PAGE_PAD)).child(dynamic(move || {
        w.term.loaded.with(|_| ());
        w.cmds.drafts.with(|_| ());
        if gone() {
            return view().mb(px(sp::XL2)).child(ui("This command is gone from its file.").text_color(rgb(pal::FAINT.get())));
        }
        let Some(d) = untracked(|| draft(w, &pn)) else { return view() };
        let Some(c) = current(w, &d) else { return view() };
        note(w, &d, &c)
    }));
    if ro {
        let c = model::builtins().into_iter().find(|c| c.name == name).unwrap_or_else(|| model::builtins().remove(0));
        body = body
            .child(ui(c.about.clone()).whitespace_normal().text_color(rgb(pal::FG2.get())))
            .child(mono(if c.run.first().is_some_and(|r| !r.is_empty()) { format!("e.g. {}", c.run[0]) } else { "built into the app".to_string() }).mt(px(sp::LG)).px(px(BOX_PAD_X)).py(px(BOX_PAD_Y)).rounded(px(radius::MD)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::DOCK.get())).text_color(rgb(pal::FAINT.get())));
    } else {
        body = body
            .child(
                input()
                    .w_full()
                    .h(px(size::SMALL_BAR_H))
                    .text_size(px(font::MD))
                    .placeholder("What it does, shown in the / list")
                    .label("What it does")
                    .value(about)
                    .on_change(move |s: &str| {
                        about.set(s.to_string());
                        let s = s.to_string();
                        set_field(w, &pa, |d| d.about = s)
                    })
                    .test_id("cmd-about"),
            )
            .child(
                input()
                    .multiline(true)
                    .w_full()
                    .min_h(px(SCRIPT_MIN_H))
                    .mt(px(sp::LG))
                    .font_family(crate::kit::mono_family())
                    .text_size(px(font::MD))
                    .placeholder("Type the shell lines it runs, e.g. journalctl -u {service} -n 50")
                    .label("Script")
                    .value(script)
                    .on_change(move |s: &str| {
                        script.set(s.to_string());
                        let s = s.to_string();
                        set_field(w, &ps, |d| d.script = s)
                    })
                    .test_id("cmd-script"),
            )
            .child(ui("Sent to the Device each time it runs; nothing is installed there. One line per step; a line starting with / runs another command. Write {name} for a value that changes: typed when it runs, unless the Device has a Device Variable of that name.").whitespace_normal().mt(px(sp::SM)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())))
            .child(dynamic(move || shell_warnings(&script.get())))
            .child(dynamic(move || vars_view(&untracked(|| draft(w, &pq)).map(|d| d.name).unwrap_or_default(), &script.get(), &w.dev.list.get())))
            .child(run_rules(w, pr));
    }
    let pp = page.clone();
    body = body.child(dynamic(move || {
        let n = untracked(|| draft(w, &pp)).map(|d| d.name).unwrap_or_default();
        let on = w.cmds.pins.with(|p| p.contains(&n));
        view()
            .mt(px(sp::XXL))
            .flex_row()
            .items_center()
            .gap(px(sp::MD))
            .cursor_pointer()
            .test_id("cmd-pin")
            .on_press(move || toggle_pin(w, &n))
            .child(check(on))
            .child(ui("Pinned above the Terminal's prompt").text_color(rgb(pal::FG2.get())))
    }));
    body = body.child(view().flex_row().items_center().mt(px(sp::MD)).child(small_btn(ic::COMMANDS, "Commands dock", "cmd-dock", pal::MUTED.get(), move || show_dock(w))).child(ui("Open the Commands dock").ml(px(sp::SM)).text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().on_press(move || show_dock(w))));
    view().flex_1().min_h(px(0.0)).child(scroll().flex_1().min_h(px(0.0)).child(body))
}

/// "Connection Types" (the types ticked) and "Ask before running", saved as
/// they are ticked. Only types that can run commands are offered (SSH and
/// ADB), and the row shows only when two or more can.
/// Types from a hand-written file that name only types that cannot run
/// commands are said in the row's place, with Clear; the file keeps them
/// until then. ("Runs on" is the Devices of a Command Set, in the Commands
/// dock.) Built again only when they change, not on a keystroke.
fn run_rules(w: Ws, page: String) -> View {
    let p0 = page.clone();
    let state = computed(move || w.cmds.drafts.with(|m| m.get(&p0).map(|d| (d.types.clone(), d.ask))));
    view().child(dynamic(move || {
        let Some((types, ask)) = state.get() else { return view() };
        let offered = DevKind::command_kinds();
        let mut out = view().mt(px(sp::XXL));
        let mut above = false;
        if let Some(said) = model::nowhere_text(&types) {
            let p = page.clone();
            out = out.child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(sp::MD))
                    .test_id("cmd-nowhere")
                    .child(ui(said).text_size(px(font::SM)).text_color(rgb(pal::WARN_TEXT.get())))
                    .child(ui("Clear").text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().test_id("cmd-nowhere-clear").on_press(move || set_field(w, &p, |d| d.types.clear()))),
            );
            above = true;
        } else if offered.len() > 1 {
            let mut row = view().flex_row().flex_wrap().items_center().gap(px(sp::LG)).test_id("cmd-types").child(ui("Connection Types").text_color(rgb(pal::MUTED.get())));
            for k in offered {
                let p = page.clone();
                row = row.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(sp::SM))
                        .cursor_pointer()
                        .tooltip(tip(k.help().to_string()))
                        .test_id(&format!("cmd-type-{}", k.word()))
                        .on_press(move || {
                            set_field(w, &p, |d| {
                                match d.types.iter().position(|x| *x == k) {
                                    Some(i) => {
                                        d.types.remove(i);
                                    }
                                    None => d.types.push(k),
                                }
                                d.types.sort_by_key(|x| DevKind::ALL.iter().position(|y| y == x));
                            })
                        })
                        .child(check(types.contains(&k)))
                        .child(ui(k.label()).text_color(rgb(pal::FG2.get()))),
                );
            }
            let hint = if types.is_empty() { "None ticked: every type that runs commands" } else { "Not offered on a Device of another type" };
            out = out.child(row).child(ui(hint).mt(px(sp::SM)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
            above = true;
        }
        let p = page.clone();
        out.child(
            view()
                .mt(px(if above { sp::LG } else { 0.0 }))
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .cursor_pointer()
                .test_id("cmd-ask")
                .on_press(move || set_field(w, &p, |d| d.ask = !d.ask))
                .child(check(ask))
                .child(ui("Ask before running").text_color(rgb(pal::FG2.get())))
                .child(ui("Run asks first, here and in the Terminal; an agent cannot run it").text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
        )
    }))
}

/// A button of the result view.
fn btn(label: impl Into<String>, id: &str, primary: bool, press: impl Fn() + 'static) -> View {
    view()
        .h(px(size::ROW_H))
        .px(px(BOX_PAD_X))
        .rounded(px(radius::MD))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(sp::SM))
        .border_1()
        .border_color(rgb(if primary { pal::ACCENT.get() } else { pal::LINE.get() }))
        .bg(rgb(if primary { pal::ACCENT.get() } else { pal::BG.get() }))
        .cursor_pointer()
        .test_id(id)
        .on_press(press)
        .child(ui(label.into()).text_size(px(font::MONO)).font_weight(font::weight::medium()).text_color(rgb(if primary { pal::BG.get() } else { pal::FG2.get() })))
}

/// What the command printed when it last ran from here: its first line
/// (the command, its Device, where it is, Run again, Stop), "Run on" or the
/// values asked when they are, the Device's questions while it connects,
/// then each step's command line and what it printed. Not run yet, or
/// cancelled before it ran ("did not run", the Terminal's "Did not run /x"
/// as its last line): Run.
fn result_body(w: Ws, page: String) -> View {
    let selected = signal(String::new());
    let p0 = page.clone();
    // The head reads the Device and the status, not the lines: the run without
    // them is what it follows, so an output line does not make it again.
    let p00 = page.clone();
    let state = computed(move || w.cmds.runs.with(|m| m.get(&p00).map(|r| Run { dev: r.dev.clone(), status: r.status.clone(), lines: Vec::new(), id: 0 })));
    let top = dynamic(move || {
        let run = state.get();
        let d = w.cmds.drafts.with(|m| m.get(&p0).cloned());
        let Some(d) = d else { return view() };
        result_head(w, &p0, &d, run.as_ref())
    });
    let p1 = page.clone();
    // The prompts: "Run on", the values asked, "Run /name on prod-2?".
    // Built again only when they change.
    let prompt_state = computed(move || w.cmds.drafts.with(|m| m.get(&p1).map(|d| (d.picking, d.asking.is_some(), d.confirm.is_some()))));
    let p2 = page.clone();
    let prompts = dynamic(move || {
        let Some((picking, asking, confirm)) = prompt_state.get() else { return view() };
        untracked(|| {
            if let Some(runs) = picking {
                return run_on(w, &p2, runs);
            }
            if asking {
                return ask_values(w, &p2);
            }
            if confirm {
                return confirm_run(w, &p2);
            }
            view()
        })
    });
    let p3 = page.clone();
    let connecting = computed(move || w.cmds.runs.with(|m| m.get(&p3).filter(|r| r.status == Status::Connecting).map(|r| r.dev.clone())));
    let p4 = page.clone();
    let sign_in = dynamic(move || match connecting.get() {
        Some(dev) => {
            let p = p4.clone();
            view()
                .mx(px(sp::XXL))
                .mt(px(sp::LG))
                .p(px(sp::XL))
                .gap(px(sp::MD))
                .rounded(px(radius::XL))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .bg(rgb(pal::BG.get()))
                .test_id("cmd-res-connecting")
                .child(ui(format!("Connecting to {dev}…")).font_weight(font::weight::semibold()))
                .child(crate::devices::tab::sign_in(w, dev.clone()))
                .child(view().flex_row().child(btn("Cancel", "cmd-res-cancel-connect", false, move || run::stop(w, &p))))
        }
        None => view(),
    });
    // A virtual list, a row per line (as the Terminal's): only the lines in
    // sight are made, and a line added draws its own row (each row's line is a
    // memo: the rows whose line did not change are not drawn again).
    let (p5, p6) = (page.clone(), page.clone());
    let rows = nsh_core::element::list(move || w.cmds.runs.with(|m| m.get(&p5).map_or(0, |r| r.lines.len())), move |at| {
        let p = p6.clone();
        let line = computed(move || w.cmds.runs.with(|m| m.get(&p).and_then(|r| r.lines.get(at.index()).cloned())));
        view().child(dynamic(move || match line.get() {
            Some((k, t)) => result_line(k, &t),
            None => view(),
        }))
    })
    .estimated_item_size(px(LINE_H))
    .content_padding_x(px(sp::XXL))
    .content_padding_top(px(sp::MD))
    .content_padding_bottom(px(sp::MD))
    .size_full()
    .test_id("cmd-res-lines");
    let lines = view()
        .flex_1()
        .min_h(px(0.0))
        .mt(px(sp::MD))
        .bg(rgb(pal::CONSOLE.get()))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .selectable(true)
        .on_text_selection_change(move |e: &TextSelectionEvent| selected.set(e.text.to_string()))
        .on_context_menu({
            let p = page.clone();
            move |e: &ContextMenuEvent| result_menu(w, &p, selected.get_untracked(), e.page_position)
        })
        .label("Result — right-click: Copy, Copy all")
        .test_id("cmd-res-console")
        .child(rows);
    // "Run on", the values asked, the question before it runs and the Device's questions lie over the
    // console's top: the last run's output does not drop and jump back
    // (ticket 24, row 2).
    let overlays = view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).child(prompts).child(sign_in);
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("cmd-result")
        .child(top)
        .child(view().flex_1().min_h(px(0.0)).relative().child(lines).child(overlays))
}

/// One line of what the command printed.
fn result_line(k: Kind, t: &str) -> View {
    let (pre, color, weight) = match k {
        Kind::You => ("$ ", pal::FG.get(), font::weight::semibold()),
        Kind::Err => ("  ", pal::ERROR.get(), font::weight::normal()),
        Kind::Note => ("  ", pal::MUTED.get(), font::weight::normal()),
        _ => ("  ", pal::FG.get(), font::weight::normal()),
    };
    view()
        .flex_row()
        .mt(px(if k == Kind::You { sp::SM } else { 0.0 }))
        .child(mono(pre).text_color(rgb(if k == Kind::You { pal::ACCENT.get() } else { pal::GHOST.get() })).font_weight(font::weight::semibold()))
        .child(crate::terminal::ansi_text(t, color).whitespace_normal().flex_1().min_w(px(0.0)).font_weight(weight))
}

/// The first line of the result view.
fn result_head(w: Ws, page: &str, d: &Draft, run: Option<&Run>) -> View {
    let mut v = view().flex_none().flex_row().items_center().gap(px(sp::LG)).px(px(sp::XXL)).pt(px(sp::XL)).child(mono(format!("/{}", d.name)).text_size(px(font::LG)).font_weight(font::weight::semibold()).text_color(rgb(pal::ACCENT_TEXT.get())));
    let Some(run) = run else {
        let p = page.to_string();
        return v
            .child(ui("Not run yet").text_color(rgb(pal::FAINT.get())).test_id("cmd-res-status"))
            .child(spacer())
            .child(btn("Run", "cmd-res-run", true, move || run::run_here(w, &p, false)));
    };
    let dev = if run.dev.is_empty() { d.dev.clone().unwrap_or_default() } else { run.dev.clone() };
    if !dev.is_empty() {
        let p = page.to_string();
        v = v.child(
            ui(format!("on {dev}"))
                .text_color(rgb(pal::ACCENT.get()))
                .cursor_pointer()
                .tooltip(tip("Run it on another Device".to_string()))
                .test_id("cmd-res-dev")
                .on_press(move || run::change_device(w, &p)),
        );
    }
    let color = match run.status {
        Status::Done => pal::OK_TEXT.get(),
        Status::Failed(_) => pal::ERROR.get(),
        _ => pal::MUTED.get(),
    };
    v = v.child(ui(run.status_text()).text_color(rgb(color)).test_id("cmd-res-status")).child(spacer());
    let p = page.to_string();
    if run.running() {
        v = v.child(btn("Stop", "cmd-res-stop", false, move || run::stop(w, &p)));
    } else if run.status == Status::Cancelled {
        // Not run: Run asks again (the Device kept), as before it was cancelled.
        v = v.child(btn("Run", "cmd-res-run", true, move || run::run_here(w, &p, false)));
    } else {
        v = v.child(btn("Run again", "cmd-res-again", true, move || run::run_here(w, &p, true)));
    }
    v
}

/// "Run on": the Devices the command can run on, connected ones first. Esc cancels.
fn run_on(w: Ws, page: &str, runs: bool) -> View {
    let Some(c) = untracked(|| draft(w, page)).and_then(|d| current(w, &d)) else { return view() };
    let devs = run::devices_for(w, &c).unwrap_or_default();
    let p = page.to_string();
    let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
    on_key_with("escape", always, move |_| run::cancel(w, &p));
    let mut m = view()
        .mx(px(sp::XXL))
        .mt(px(sp::LG))
        .w(px(PICK_W))
        .p(px(sp::XS))
        .rounded(px(radius::XL))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("cmd-pick")
        .child(ui(if runs { format!("Run /{} on", c.name) } else { "Run on".to_string() }).px(px(sp::MD)).py(px(sp::XS)).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())));
    for d in devs {
        let on = w.dev.rt_of(&d.name).conn == Conn::On;
        let (p, n) = (page.to_string(), d.name.clone());
        m = m.child(
            row_btn()
                .gap(px(sp::MD))
                .px(px(sp::MD))
                .py(px(sp::SM))
                .rounded(px(radius::MD))
                .test_id(&format!("cmd-pick-{}", d.name))
                .on_press(move || run::picked(w, &p, &n, false))
                .child(dot(if on { pal::OK_TEXT.get() } else { pal::GHOST.get() }, size::DOT))
                .child(ui(d.name.clone()).flex_1().font_weight(font::weight::medium()))
                .child(ui(if on { "connected".to_string() } else { d.short() }).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
        );
    }
    let p = page.to_string();
    m.child(view().h(px(1.0)).mx(px(sp::XXS)).my(px(sp::XS)).bg(rgb(pal::LINE_SOFT.get()))).child(
        row_btn()
            .px(px(sp::MD))
            .py(px(sp::SM))
            .rounded(px(radius::MD))
            .test_id("cmd-pick-cancel")
            .on_press(move || run::cancel(w, &p))
            .child(ui("Cancel").flex_1().text_color(rgb(pal::FG2.get())))
            .child(ui("Esc").text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
    )
}

/// The values the command takes, asked before it runs: Enter runs, Esc cancels.
fn ask_values(w: Ws, page: &str) -> View {
    let Some(d) = untracked(|| draft(w, page)) else { return view() };
    let Some(c) = current(w, &d) else { return view() };
    let typed = signal(d.asking.clone().unwrap_or_default());
    // Only what the chosen Device does not fill itself (its Device Variables).
    let spec = engine::spec_on(&c.args, d.dev.as_deref().and_then(|n| untracked(|| w.dev.get(n))).as_ref());
    let names = engine::arg_names(&spec).join(" ");
    // A value asked here that other Devices fill themselves: say which (commands-review 11).
    let elsewhere = engine::filled_by(&spec, &untracked(|| w.dev.list.get())).into_iter().map(|(v, by)| format!("{v} filled on {}", by.join(", "))).collect::<Vec<_>>().join(" · ");
    let (p1, p2, p3) = (page.to_string(), page.to_string(), page.to_string());
    let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
    on_key_with("escape", always, move |_| run::cancel(w, &p3));
    let field = element_ref();
    let f2 = field.clone();
    set_timeout(std::time::Duration::from_millis(30), move || f2.focus());
    view()
        .mx(px(sp::XXL))
        .mt(px(sp::LG))
        .self_start()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        // A card of its own, as "Run on": it lies over the console.
        .p(px(sp::XS))
        .rounded(px(radius::XL))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("cmd-res-ask")
        .child(mono(format!("/{} {spec}", c.name)).text_color(rgb(pal::PLACEHOLDER.get())))
        .child(
            input()
                .w(px(ARGS_W))
                .h(px(size::ROW_H))
                .font_family(crate::kit::mono_family())
                .text_size(px(font::MD))
                .placeholder(names.clone())
                .label(names)
                .value(typed)
                .on_change(move |s: &str| typed.set(s.to_string()))
                .submit_behavior(nsh_core::SubmitBehavior::Submit)
                .on_submit(move |_: &str| run::submit_args(w, &p1, &typed.get_untracked()))
                .element_ref(&field)
                .test_id("cmd-res-args"),
        )
        .child(btn("Run", "cmd-res-args-run", true, move || run::submit_args(w, &p2, &typed.get_untracked())))
        .child(ui("Esc cancels").text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
        .child(if elsewhere.is_empty() { view() } else { view().pr(px(sp::MD)).test_id("cmd-res-ask-elsewhere").child(ui(elsewhere).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))) })
}

/// "Run /restart on prod-2?" before a command that asks runs, with why it
/// asks and what it runs: Run runs it, Cancel runs nothing. Its Run takes
/// the keyboard focus, and Enter (runs) and Esc (cancels) answer only while
/// it has it: a key pressed elsewhere (a field, a popup, Find) never does.
/// A click on the card gives it the focus again.
fn confirm_run(w: Ws, page: &str) -> View {
    let Some(d) = untracked(|| draft(w, page)) else { return view() };
    let args = d.confirm.clone().unwrap_or_default();
    let what = if args.is_empty() { format!("/{}", d.name) } else { format!("/{} {args}", d.name) };
    let on = d.dev.clone().unwrap_or_default();
    let why = run::why_asked(w, &what, untracked(|| w.dev.get(&on)).as_ref());
    let (p1, p2, p3, p4) = (page.to_string(), page.to_string(), page.to_string(), page.to_string());
    let run_ref = element_ref();
    let focused = signal(false);
    set_timeout(std::time::Duration::from_millis(30), move || run_ref.focus());
    // The keys of the question, only while its Run has the focus.
    let keys = when(move || focused.get(), move || {
        let (p3, p4) = (p3.clone(), p4.clone());
        on_key_with("escape", KeyOptions::default(), move |_| {
            run_ref.blur();
            run::cancel(w, &p3);
        });
        // Before the focused Run's own press (the same answer).
        on_key_with("enter", KeyOptions { for_focus: true, ..KeyOptions::default() }, move |_| {
            run_ref.blur();
            run::confirmed(w, &p4);
        });
        view()
    });
    let card = view()
        .mx(px(sp::XXL))
        .mt(px(sp::LG))
        .self_start()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        // A card of its own, as "Run on": it lies over the console.
        .p(px(sp::XS))
        .pl(px(sp::LG))
        .rounded(px(radius::XL))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("cmd-res-confirm")
        .focusable(false)
        .on_press(move || run_ref.focus())
        .child(
            view()
                .min_w(px(0.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(sp::SM))
                        .child(ui("Run").font_weight(font::weight::medium()))
                        .child(mono(what).min_w(px(0.0)).truncate().font_weight(font::weight::semibold()).text_color(rgb(pal::ACCENT_TEXT.get())))
                        .child(ui(format!("on {on}?")).flex_none().font_weight(font::weight::medium())),
                )
                // Why it asks and what runs: one line, cut at its end.
                .child(ui(why).truncate().text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())).test_id("cmd-res-confirm-why")),
        )
        .child(
            btn("Run", "cmd-res-confirm-run", true, move || {
                run_ref.blur();
                run::confirmed(w, &p1)
            })
            .focusable(true)
            .element_ref(&run_ref)
            .on_focus(move || focused.set(true))
            .on_blur(move || focused.set(false)),
        )
        .child(btn("Cancel", "cmd-res-confirm-cancel", false, move || run::cancel(w, &p2)).focusable(false))
        // Says whether the keys answer it now; the buttons stay where they are.
        .child(ui(move || SharedString::from(if focused.get() { "Enter runs · Esc cancels" } else { "Waiting for an answer" })).flex_none().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())).test_id("cmd-res-confirm-hint"));
    view().self_start().child(card).child(keys)
}

/// A right click in the result: Copy (while text is selected), Copy all.
fn result_menu(w: Ws, page: &str, sel: String, at: Point<Points>) {
    let text = w.cmds.runs.with_untracked(|m| m.get(page).map(Run::text)).unwrap_or_default();
    let mut items = Vec::new();
    if !sel.is_empty() {
        items.push(MenuItem::new("Copy").on_select(move || {
            let _ = set_clipboard_text(sel.clone());
        }));
    }
    items.push(MenuItem::new("Copy all").on_select(move || {
        let _ = set_clipboard_text(text.clone());
    }));
    let _ = popup_menu_at(items, at);
}

/// A line for each step that puts a value where a shell runs it as a
/// command (`sh -c {1}`, `sudo {service}`): "{1} goes after `sh -c`: a value
/// typed there runs as a command", with its line when the script has more
/// than one. Only said to the author: the command still saves and runs
/// (commands-review 17).
fn shell_warnings(script: &str) -> View {
    let spec = args_for(script, "");
    let steps = script.lines().filter(|l| !l.trim().is_empty()).count();
    let mut list = view().test_id("cmd-shell-warn");
    for (i, line) in script.lines().enumerate() {
        let Some(warn) = engine::shell_runs_value(line, &spec) else { continue };
        let said = if steps > 1 { format!("Line {}: {warn}", i + 1) } else { warn };
        list = list.child(view().mt(px(sp::SM)).test_id(&format!("cmd-shell-warn-{i}")).child(ui(said).whitespace_normal().text_size(px(font::SM)).text_color(rgb(pal::WARN_TEXT.get()))));
    }
    list
}

/// The values the script takes, each typed when it runs; one that saved
/// Devices fill themselves (a Device Variable of that name) says on which,
/// as no Device is chosen in the form (commands-review 11).
fn vars_view(name: &str, script: &str, devs: &[crate::device::Device]) -> View {
    let vars = vars_of(script);
    let mut list = view().mt(px(sp::XL2)).gap(px(sp::MD)).test_id("cmd-vars");
    for x in &vars {
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::LG))
                .test_id(&format!("cmd-var-{x}"))
                .child(mono(format!("{{{x}}}")).min_w(px(VAR_W)).text_size(px(font::MD)).text_color(rgb(pal::PLACEHOLDER.get())))
                .child(ui(var_text(name, x, &vars, devs)).text_color(rgb(pal::MUTED.get()))),
        );
    }
    list
}

/// What the form says of the value `x`: typed when it runs (with an
/// example), or which saved Devices fill it and that it is asked elsewhere.
fn var_text(name: &str, x: &str, vars: &[String], devs: &[crate::device::Device]) -> String {
    let by: Vec<&str> = devs.iter().filter(|d| d.fills(x)).map(|d| d.name.as_str()).collect();
    if by.is_empty() {
        return format!("typed when it runs, e.g. /{} {}", name.trim_start_matches('/'), vars.iter().map(|v| if v == x { "api" } else { "…" }).collect::<Vec<_>>().join(" "));
    }
    if by.len() == devs.len() {
        return format!("filled on {}: every saved Device has it", by.join(", "));
    }
    format!("filled on {}; asked elsewhere", by.join(", "))
}

/// The Set button and menu, the saved note, Run (on the form), the switch
/// between the form and the result, ⋯ (they follow the files).
fn header(w: Ws, page: &str, d: &Draft, c: &TermCmd) -> View {
    let ro = d.file.is_none();
    let loaded = w.term.loaded.get_untracked();
    let set = loaded.set_of(&c.from).cloned();
    let why = why_not(w, set.as_ref(), c);
    let can = why.is_none();
    let p3 = page.to_string();
    let set_label = match &set {
        None => "Built in".to_string(),
        Some(s) => s.label(),
    };
    let saved = match &set {
        None => String::new(),
        Some(s) => match s.kind {
            SetKind::Mine => "in every Project · saved as you type".to_string(),
            SetKind::Project => format!("in {} · saved as you type", terminal::project_name(w)),
            SetKind::Named => format!("in {} · saved as you type", s.projects.iter().map(|x| x.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect::<Vec<_>>().join(", ")),
        },
    };
    let green = set.as_ref().is_some_and(|s| s.kind == SetKind::Project);
    let set_btn = view()
        .h(px(size::ROW_H))
        .px(px(sp::LG))
        .rounded(px(radius::FULL))
        .border_1()
        .border_color(rgb(if green { pal::OK_EDGE.get() } else { pal::LINE.get() }))
        .bg(rgb(if d.set_open { pal::ACCENT_SOFT.get() } else { pal::BG.get() }))
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .cursor_pointer()
        .tooltip(tip("The Set decides which Projects this command is in".to_string()))
        .test_id("cmd-set")
        .on_press(move || {
            if !ro {
                w.cmds.drafts.update(|m| {
                    if let Some(d) = m.get_mut(&p3) {
                        d.set_open = !d.set_open;
                    }
                });
            }
        })
        .child(ui(set_label).text_size(px(font::MONO)).text_color(rgb(if green { pal::OK_TEXT.get() } else { pal::FG2.get() })))
        .child(icon(ic::CHEV_DOWN, CHEV).text_color(rgb(pal::MUTED.get())));
    let mut set_box = view().relative().child(set_btn);
    if d.set_open && !ro {
        set_box = set_box.child(set_options(w, c, set.as_ref()));
    }
    let try_tip = match &why {
        Some(y) => y.clone(),
        None => match &d.dev {
            Some(n) => format!("Runs on {n} and shows what it prints"),
            None => "Runs on a Device you choose and shows what it prints".to_string(),
        },
    };
    let mc = c.clone();
    let (pr, ps) = (page.to_string(), page.to_string());
    let result = d.view == CmdView::Result;
    let switch = row_btn()
        .h(px(size::SMALL_BAR_H))
        .px(px(sp::LG))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .gap(px(sp::SM))
        .tooltip(tip(if result { "Edit the command".to_string() } else { "What it printed when it last ran from here".to_string() }))
        .test_id("cmd-view")
        .on_press(move || {
            w.cmds.drafts.update(|m| {
                if let Some(d) = m.get_mut(&ps) {
                    d.view = if d.view == CmdView::Edit { CmdView::Result } else { CmdView::Edit };
                }
            })
        })
        .child(icon(if result { ic::PEN } else { ic::PLAY }, size::ICON_XS).text_color(rgb(pal::MUTED.get())))
        .child(ui(if result { "Edit" } else { "Result" }).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())));
    let run_btn = if result {
        view()
    } else {
        view()
            .h(px(size::SMALL_BAR_H))
            .px(px(sp::XL))
            .rounded(px(radius::MD))
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .bg(rgb(if can { pal::ACCENT.get() } else { pal::ACCENT_OFF.get() }))
            .cursor_pointer()
            .tooltip(tip(try_tip))
            .test_id("cmd-try")
            .on_press(move || {
                if can {
                    run::run_here(w, &pr, false)
                }
            })
            .child(icon(ic::PLAY, size::ICON_XS).text_color(rgb(pal::BG.get())))
            .child(ui("Run").font_weight(font::weight::medium()).text_color(rgb(pal::BG.get())))
    };
    view()
        .flex_1()
        .flex_row()
        .items_center()
        .gap(px(sp::LG))
        .child(ui("Set").text_color(rgb(pal::MUTED.get())))
        .child(set_box)
        // A bad name is said here, beside the name, in place of where it is
        // saved: in the head, so the form below does not move (ticket 24, row 1).
        .child(if d.bad.is_empty() {
            ui(saved).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("cmd-saved")
        } else {
            let bad = format!("{} · the name stays /{}", d.bad, d.name);
            ui(bad.clone()).flex_shrink(1.0).min_w(px(0.0)).truncate().text_size(px(font::SM)).text_color(rgb(pal::ERROR.get())).tooltip(tip(bad)).test_id("cmd-bad")
        })
        .child(spacer())
        .child(run_btn)
        .child(switch)
        .child(
            box_btn(size::SMALL_BAR_H, size::SMALL_BAR_H, radius::MD)
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .label("More")
                .tooltip(tip("More".to_string()))
                .test_id("cmd-more")
                .on_press(move || more_menu(w, &mc))
                .child(icon(ic::DOTS, size::ICON).text_color(rgb(pal::MUTED.get()))),
        )
}

/// The Set menu of the tab: each Set used here, then + New Set….
fn set_options(w: Ws, c: &TermCmd, now: Option<&CmdSet>) -> View {
    let project = terminal::project_name(w);
    let mut m = view()
        .absolute()
        .left(px(0.0))
        .top(px(size::ROW_H + sp::XS))
        .w(px(SET_MENU_W))
        .p(px(sp::XS))
        .rounded(px(radius::XL))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("cmd-set-menu");
    for s in sets(w).into_iter().filter(|s| s.here || now.is_some_and(|n| n.file == s.file)) {
        let on = now.is_some_and(|n| n.file == s.file);
        let mut sub = match s.kind {
            SetKind::Mine => "every Project".to_string(),
            SetKind::Project => "this Project".to_string(),
            SetKind::Named => {
                let others: Vec<String> = s.projects.iter().filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string())).filter(|n| *n != project).collect();
                if others.is_empty() { "this Project".to_string() } else { format!("this Project and {}", others.join(", ")) }
            }
        };
        if !s.devices.is_empty() {
            sub.push_str(&format!(" · on {}", s.scope()));
        }
        let (x, f) = (c.clone(), s.file.clone());
        m = m.child(option(if on { "✓" } else { "" }, s.label(), sub, &format!("cmd-set-{}", s.name), move || move_into(w, &x, &f)));
    }
    let n = c.name.clone();
    m.child(view().h(px(1.0)).mx(px(sp::XXS)).my(px(sp::XS)).bg(rgb(pal::LINE_SOFT.get()))).child(option("", "+ New Set…".to_string(), format!("give it a name; /{n} goes in it"), "cmd-set-new", move || {
        show_dock(w);
        w.cmds.add_for.set(Some(n.clone()));
        w.cmds.add_open.set(true);
    }))
}

fn option(mark: &'static str, label: String, sub: String, id: &str, press: impl Fn() + 'static) -> View {
    pressable()
        .flex_row()
        .items_start()
        .gap(px(sp::MD))
        .px(px(sp::MD))
        .py(px(sp::SM))
        .rounded(px(radius::MD))
        .test_id(id)
        .on_press(press)
        .child(ui(mark).w(px(size::ICON_SM)).font_weight(font::weight::semibold()).text_color(rgb(pal::ACCENT.get())))
        .child(view().flex_1().min_w(px(0.0)).child(ui(label).font_weight(font::weight::medium())).child(ui(sub).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))))
}

/// ⋯: Pinned above the prompt, Shortcut…, then Make a copy (a built-in) or Delete.
fn more_menu(w: Ws, c: &TermCmd) {
    let (a, b) = (c.clone(), c.clone());
    let key = if c.key.is_empty() { "none".to_string() } else { crate::palette_ui::key_label(&c.key) };
    let mut items = vec![
        MenuItem::new("Pinned above the prompt").checked(pinned(w, &c.name)).on_select(move || toggle_pin(w, &a.name)),
        MenuItem::new(format!("Shortcut…  {key}")).on_select(move || {
            w.palette.jump.set(Some(crate::palette_ui::SettingsJump::Search(format!("/{}", b.name))));
            crate::settings::open(w, crate::prefs::SetPage::Keymap);
        }),
        MenuItem::separator(),
    ];
    let d = c.clone();
    if c.from == Source::Built {
        items.push(MenuItem::new("Make a copy").on_select(move || copy(w, &d)));
    } else {
        items.push(MenuItem::new("Delete").on_select(move || delete(w, &d)));
    }
    let _ = popup_menu(items);
}

/// Why it does not run here, or that it cannot change.
fn note(w: Ws, d: &Draft, c: &TermCmd) -> View {
    let loaded = w.term.loaded.get_untracked();
    let set = loaded.set_of(&c.from).cloned();
    let project = terminal::project_name(w);
    let note = if d.file.is_none() {
        Some(("Built into the app. Make a copy (⋯) to change it.".to_string(), false))
    } else if let Some(by) = loaded.hidden_by(c) {
        Some((format!("Hidden in {project} by the {by}'s /{}. Rename this one to use both.", c.name), true))
    } else if let Some(s) = set.as_ref().filter(|s| !s.here) {
        Some((format!("{} is not in {project}. Add it with + Add Set in the Commands dock.", s.label()), true))
    } else if let Some(s) = set.as_ref().filter(|s| !s.devices.is_empty() && run::devices_for(w, c).is_err()) {
        Some((format!("{} runs only on {}: no such Device is saved. Change it in the Set menu of the Commands dock.", s.label(), s.scope()), true))
    } else {
        None
    };
    match note {
        Some((text, warn)) => view().mb(px(sp::XL2)).px(px(sp::XL)).py(px(sp::MD)).rounded(px(radius::MD)).bg(rgb(if warn { pal::WARN_SOFT.get() } else { pal::ACCENT_WASH.get() })).test_id("cmd-note").child(ui(text).whitespace_normal().text_color(rgb(if warn { pal::WARN_INK.get() } else { pal::FG2.get() }))),
        None => view(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_takes_its_named_values() {
        assert_eq!(vars_of("sudo systemctl restart {service}\nsystemctl status {service} | head -{n}"), vec!["service", "n"]);
        assert!(vars_of("echo {1} {args} {device}").is_empty());
        // `{user}` is the Device's, as `{device}`: never asked.
        assert!(vars_of("ssh {user}@{device} uptime").is_empty());
        assert_eq!(args_for("chown {user} {path}", ""), "<path>");
        assert_eq!(args_for("restart {service}", ""), "<service>");
        assert_eq!(args_for("curl -d order={1}", "<order>"), "<order>");
        assert_eq!(args_for("df -h", "<x>"), "");
    }

    #[test]
    fn the_form_says_which_devices_fill_a_value() {
        use crate::device::Device;
        let with = |n: &str| {
            let mut d = Device::new(n, DevKind::Ssh);
            d.variables = vec![("log_dir".into(), "/srv/logs".into())];
            d
        };
        let vars = vec!["service".to_string(), "log_dir".to_string()];
        let devs = vec![with("prod-1"), with("prod-2"), Device::new("lab", DevKind::Ssh)];
        assert_eq!(var_text("tail", "log_dir", &vars, &devs), "filled on prod-1, prod-2; asked elsewhere");
        assert_eq!(var_text("tail", "service", &vars, &devs), "typed when it runs, e.g. /tail api …");
        assert_eq!(var_text("tail", "log_dir", &vars, &devs[..2]), "filled on prod-1, prod-2: every saved Device has it");
        assert_eq!(var_text("tail", "log_dir", &vars, &[]), "typed when it runs, e.g. /tail … api");
    }
}
