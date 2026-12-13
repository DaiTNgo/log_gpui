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
//! then takes `<service>`.

use super::dock::{check, small_btn};
use super::run::{self, Run, Status};
use super::*;
use crate::devices::Conn;
use crate::terminal::Kind;
use crate::kit::*;
use crate::start::tip;
use nsh_core::element::desktop::{MenuItem, popup_menu, popup_menu_at};
use nsh_core::keymap::When;
use nsh_core::element::input;

/// The values a script takes, in order: `{service}`, not `{args}` / `{1}` / `{device}`.
pub fn vars_of(script: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = script;
    while let Some(i) = rest.find('{') {
        rest = &rest[i + 1..];
        let Some(j) = rest.find('}') else { break };
        let v = &rest[..j];
        if !v.is_empty() && v.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') && v != "args" && v != "device" && !v.chars().all(|c| c.is_ascii_digit()) && !out.iter().any(|x| x == v) {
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
        None => terminal::builtins().into_iter().find(|c| c.name == d.name),
        Some(f) => sets(w).into_iter().find(|s| &s.file == f).and_then(|s| s.cmds.into_iter().find(|c| c.name == d.name)),
    }
}

/// Writes the draft of tab `page` to its file; with `rename`, a new usable name renames the tab.
fn save(w: Ws, page: &str, rename: bool) {
    let Some(mut d) = draft(w, page) else { return };
    let Some(file) = d.file.clone() else { return };
    let typed = if rename { d.name_q.trim().trim_start_matches('/').to_string() } else { d.name.clone() };
    d.bad = if typed.is_empty() || !typed.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        "A name is letters, digits, - and _".to_string()
    } else if typed != d.name && (find(w, &typed).is_some() || terminal::builtins().iter().any(|b| b.name == typed)) {
        format!("/{typed} is already a command")
    } else {
        String::new()
    };
    let name = if d.bad.is_empty() { typed } else { d.name.clone() };
    d.args = args_for(&d.script, &d.args);
    let text = CmdText { name: name.clone(), args: d.args.clone(), about: d.about.clone(), run: d.script.lines().map(str::to_string).collect(), key: d.key.clone() };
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
        return view().flex_1().child(ui("This command is no longer open.").p(px(20.0)).text_color(rgb(pal::FAINT.get())));
    };
    let ro = d.file.is_none();
    let name_q = signal(d.name_q.clone());
    let page = name.clone();
    let p1 = page.clone();
    let name_field: View = if ro {
        view().w(px(190.0)).child(mono(format!("/{name}")).text_size(px(14.0)).font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT_TEXT.get())))
    } else {
        let (p2, p3, p4) = (page.clone(), page.clone(), page.clone());
        view().child(input()
            .w(px(190.0))
            .h(px(28.0))
            .font_family(MONO)
            .text_size(px(14.0))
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
        .h(px(44.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .px(px(16.0))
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
    let (pn, pa, ps, pq) = (page.clone(), page.clone(), page.clone(), page.clone());
    let mut body = view().w_full().max_w(px(760.0)).px(px(28.0)).pt(px(20.0)).pb(px(28.0)).child(dynamic(move || {
        w.term.loaded.with(|_| ());
        w.cmds.drafts.with(|_| ());
        if gone() {
            return view().mb(px(14.0)).child(ui("This command is gone from its file.").text_color(rgb(pal::FAINT.get())));
        }
        let Some(d) = untracked(|| draft(w, &pn)) else { return view() };
        let Some(c) = current(w, &d) else { return view() };
        note(w, &d, &c)
    }));
    if ro {
        let c = terminal::builtins().into_iter().find(|c| c.name == name).unwrap_or_else(|| terminal::builtins().remove(0));
        body = body
            .child(ui(c.about.clone()).whitespace_normal().text_color(rgb(pal::FG2.get())))
            .child(mono(if c.run.first().is_some_and(|r| !r.is_empty()) { format!("e.g. {}", c.run[0]) } else { "built into the app".to_string() }).mt(px(10.0)).px(px(11.0)).py(px(9.0)).rounded(px(6.0)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::DOCK.get())).text_color(rgb(pal::FAINT.get())));
    } else {
        body = body
            .child(
                input()
                    .w_full()
                    .h(px(28.0))
                    .text_size(px(12.5))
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
                    .min_h(px(84.0))
                    .mt(px(10.0))
                    .font_family(MONO)
                    .text_size(px(12.5))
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
            .child(ui("Sent to the Device each time it runs; nothing is installed there. One line per step; a line starting with / runs another command. Write {name} for a value that changes.").whitespace_normal().mt(px(6.0)).text_size(px(11.5)).text_color(rgb(pal::FAINT.get())))
            .child(dynamic(move || vars_view(&untracked(|| draft(w, &pq)).map(|d| d.name).unwrap_or_default(), &script.get())));
    }
    let pp = page.clone();
    body = body.child(dynamic(move || {
        let n = untracked(|| draft(w, &pp)).map(|d| d.name).unwrap_or_default();
        let on = w.cmds.pins.with(|p| p.contains(&n));
        view()
            .mt(px(16.0))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .test_id("cmd-pin")
            .on_press(move || toggle_pin(w, &n))
            .child(check(on))
            .child(ui("Pinned above the Terminal's prompt").text_color(rgb(pal::FG2.get())))
    }));
    body = body.child(view().flex_row().items_center().mt(px(8.0)).child(small_btn(ic::COMMANDS, "Commands dock", "cmd-dock", pal::MUTED.get(), move || show_dock(w))).child(ui("Open the Commands dock").ml(px(6.0)).text_size(px(12.0)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().on_press(move || show_dock(w))));
    view().flex_1().min_h(px(0.0)).child(scroll().flex_1().min_h(px(0.0)).child(body))
}

/// A button of the result view.
fn btn(label: impl Into<String>, id: &str, primary: bool, press: impl Fn() + 'static) -> View {
    view()
        .h(px(26.0))
        .px(px(11.0))
        .rounded(px(5.0))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .border_1()
        .border_color(rgb(if primary { pal::ACCENT.get() } else { pal::LINE.get() }))
        .bg(rgb(if primary { pal::ACCENT.get() } else { pal::BG.get() }))
        .cursor_pointer()
        .test_id(id)
        .on_press(press)
        .child(ui(label.into()).text_size(px(12.0)).font_weight(FontWeight(500)).text_color(rgb(if primary { pal::BG.get() } else { pal::FG2.get() })))
}

/// What the command printed when it last ran from here: its first line
/// (the command, its Device, where it is, Run again, Stop), "Run on" or the
/// values asked when they are, the Device's questions while it connects,
/// then each step's command line and what it printed. Not run yet: Run.
fn result_body(w: Ws, page: String) -> View {
    let selected = signal(String::new());
    let p0 = page.clone();
    let top = dynamic(move || {
        let run = w.cmds.runs.with(|m| m.get(&p0).cloned());
        let d = w.cmds.drafts.with(|m| m.get(&p0).cloned());
        let Some(d) = d else { return view() };
        result_head(w, &p0, &d, run.as_ref())
    });
    let p1 = page.clone();
    // The prompts: "Run on", the values asked. Built again only when they change.
    let prompt_state = computed(move || w.cmds.drafts.with(|m| m.get(&p1).map(|d| (d.picking, d.asking.is_some()))));
    let p2 = page.clone();
    let prompts = dynamic(move || {
        let Some((picking, asking)) = prompt_state.get() else { return view() };
        untracked(|| {
            if let Some(runs) = picking {
                return run_on(w, &p2, runs);
            }
            if asking {
                return ask_values(w, &p2);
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
                .mx(px(16.0))
                .mt(px(10.0))
                .p(px(12.0))
                .gap(px(8.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .test_id("cmd-res-connecting")
                .child(ui(format!("Connecting to {dev}…")).font_weight(FontWeight(600)))
                .child(crate::devices::tab::sign_in(w, dev.clone()))
                .child(view().flex_row().child(btn("Cancel", "cmd-res-cancel-connect", false, move || run::stop(w, &p))))
        }
        None => view(),
    });
    let p5 = page.clone();
    let lines = scroll()
        .flex_1()
        .min_h(px(0.0))
        .mt(px(8.0))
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
        .child(dynamic(move || {
            let run = w.cmds.runs.with(|m| m.get(&p5).cloned());
            let mut v = view().px(px(16.0)).py(px(8.0)).test_id("cmd-res-lines");
            let Some(run) = run else { return v };
            for (k, t) in run.lines {
                let (pre, color, weight) = match k {
                    Kind::You => ("$ ", pal::FG.get(), 600),
                    Kind::Err => ("  ", pal::ERROR.get(), 400),
                    Kind::Note => ("  ", pal::MUTED.get(), 400),
                    _ => ("  ", pal::FG.get(), 400),
                };
                v = v.child(
                    view()
                        .flex_row()
                        .mt(px(if k == Kind::You { 6.0 } else { 0.0 }))
                        .child(mono(pre).text_color(rgb(if k == Kind::You { pal::ACCENT.get() } else { pal::GHOST.get() })).font_weight(FontWeight(600)))
                        .child(crate::terminal::ansi_text(&t, color).whitespace_normal().flex_1().min_w(px(0.0)).font_weight(FontWeight(weight))),
                );
            }
            v
        }));
    view().flex_1().min_h(px(0.0)).test_id("cmd-result").child(top).child(prompts).child(sign_in).child(lines)
}

/// The first line of the result view.
fn result_head(w: Ws, page: &str, d: &Draft, run: Option<&Run>) -> View {
    let mut v = view().flex_none().flex_row().items_center().gap(px(10.0)).px(px(16.0)).pt(px(12.0)).child(mono(format!("/{}", d.name)).text_size(px(13.0)).font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT_TEXT.get())));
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
        .mx(px(16.0))
        .mt(px(10.0))
        .w(px(320.0))
        .p(px(4.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("cmd-pick")
        .child(ui(if runs { format!("Run /{} on", c.name) } else { "Run on".to_string() }).px(px(8.0)).py(px(4.0)).text_size(px(11.5)).text_color(rgb(pal::MUTED.get())));
    for d in devs {
        let on = w.dev.rt_of(&d.name).conn == Conn::On;
        let (p, n) = (page.to_string(), d.name.clone());
        m = m.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .test_id(&format!("cmd-pick-{}", d.name))
                .on_press(move || run::picked(w, &p, &n, false))
                .child(view().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(rgb(if on { pal::OK_TEXT.get() } else { pal::GHOST.get() })))
                .child(ui(d.name.clone()).flex_1().font_weight(FontWeight(500)))
                .child(ui(if on { "connected".to_string() } else { d.short() }).text_size(px(11.0)).text_color(rgb(pal::FAINT.get()))),
        );
    }
    let p = page.to_string();
    m.child(view().h(px(1.0)).mx(px(2.0)).my(px(4.0)).bg(rgb(pal::LINE_SOFT.get()))).child(
        view()
            .flex_row()
            .items_center()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(5.0))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER.get())))
            .test_id("cmd-pick-cancel")
            .on_press(move || run::cancel(w, &p))
            .child(ui("Cancel").flex_1().text_color(rgb(pal::FG2.get())))
            .child(ui("Esc").text_size(px(11.0)).text_color(rgb(pal::FAINT.get()))),
    )
}

/// The values the command takes, asked before it runs: Enter runs, Esc cancels.
fn ask_values(w: Ws, page: &str) -> View {
    let Some(d) = untracked(|| draft(w, page)) else { return view() };
    let Some(c) = current(w, &d) else { return view() };
    let typed = signal(d.asking.clone().unwrap_or_default());
    let names = terminal::arg_names(&c.args).join(" ");
    let (p1, p2, p3) = (page.to_string(), page.to_string(), page.to_string());
    let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
    on_key_with("escape", always, move |_| run::cancel(w, &p3));
    let field = element_ref();
    let f2 = field.clone();
    set_timeout(std::time::Duration::from_millis(30), move || f2.focus());
    view()
        .mx(px(16.0))
        .mt(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .test_id("cmd-res-ask")
        .child(mono(format!("/{} {}", c.name, c.args)).text_color(rgb(pal::PLACEHOLDER.get())))
        .child(
            input()
                .w(px(220.0))
                .h(px(26.0))
                .font_family(MONO)
                .text_size(px(12.5))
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
        .child(ui("Esc cancels").text_size(px(11.0)).text_color(rgb(pal::FAINT.get())))
}

/// A right click in the result: Copy (while text is selected), Copy all.
fn result_menu(w: Ws, page: &str, sel: String, at: Point<Points>) {
    let text = w.cmds.runs.with_untracked(|m| m.get(page).map(Run::text)).unwrap_or_default();
    let mut items = Vec::new();
    if !sel.is_empty() {
        items.push(MenuItem::new("Copy").on_select(move || {
            let _ = set_clipboard(sel.clone());
        }));
    }
    items.push(MenuItem::new("Copy all").on_select(move || {
        let _ = set_clipboard(text.clone());
    }));
    let _ = popup_menu_at(items, at);
}

/// The values the script takes, each typed when it runs.
fn vars_view(name: &str, script: &str) -> View {
    let vars = vars_of(script);
    let mut list = view().mt(px(14.0)).gap(px(7.0)).test_id("cmd-vars");
    for x in &vars {
        list = list.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(mono(format!("{{{x}}}")).min_w(px(96.0)).text_size(px(12.5)).text_color(rgb(pal::PLACEHOLDER.get())))
                .child(ui(format!("typed when it runs, e.g. /{} {}", name.trim_start_matches('/'), vars.iter().map(|v| if v == x { "api" } else { "…" }).collect::<Vec<_>>().join(" "))).text_color(rgb(pal::MUTED.get()))),
        );
    }
    list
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
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(13.0))
        .border_1()
        .border_color(rgb(if green { pal::OK_EDGE.get() } else { pal::LINE.get() }))
        .bg(rgb(if d.set_open { pal::ACCENT_SOFT.get() } else { pal::BG.get() }))
        .flex_row()
        .items_center()
        .gap(px(6.0))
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
        .child(ui(set_label).text_size(px(12.0)).text_color(rgb(if green { pal::OK_TEXT.get() } else { pal::FG2.get() })))
        .child(icon(ic::CHEV_DOWN, 9.0).text_color(rgb(pal::MUTED.get())));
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
    let switch = view()
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::HOVER.get())))
        .tooltip(tip(if result { "Edit the command".to_string() } else { "What it printed when it last ran from here".to_string() }))
        .test_id("cmd-view")
        .on_press(move || {
            w.cmds.drafts.update(|m| {
                if let Some(d) = m.get_mut(&ps) {
                    d.view = if d.view == CmdView::Edit { CmdView::Result } else { CmdView::Edit };
                }
            })
        })
        .child(icon(if result { ic::PEN } else { ic::PLAY }, 10.0).text_color(rgb(pal::MUTED.get())))
        .child(ui(if result { "Edit" } else { "Result" }).text_size(px(12.0)).text_color(rgb(pal::FG2.get())));
    let run_btn = if result {
        view()
    } else {
        view()
            .h(px(28.0))
            .px(px(12.0))
            .rounded(px(5.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .bg(rgb(if can { pal::ACCENT.get() } else { pal::ACCENT_OFF.get() }))
            .cursor_pointer()
            .tooltip(tip(try_tip))
            .test_id("cmd-try")
            .on_press(move || {
                if can {
                    run::run_here(w, &pr, false)
                }
            })
            .child(icon(ic::PLAY, 10.0).text_color(rgb(pal::BG.get())))
            .child(ui("Run").font_weight(FontWeight(500)).text_color(rgb(pal::BG.get())))
    };
    view()
        .flex_1()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(ui("Set").text_color(rgb(pal::MUTED.get())))
        .child(set_box)
        .child(ui(saved).text_size(px(11.5)).text_color(rgb(pal::FAINT.get())).test_id("cmd-saved"))
        .child(spacer())
        .child(run_btn)
        .child(switch)
        .child(
            view()
                .w(px(28.0))
                .h(px(28.0))
                .rounded(px(5.0))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .label("More")
                .tooltip(tip("More".to_string()))
                .test_id("cmd-more")
                .on_press(move || more_menu(w, &mc))
                .child(icon(ic::DOTS, 14.0).text_color(rgb(pal::MUTED.get()))),
        )
}

/// The Set menu of the tab: each Set used here, then + New Set….
fn set_options(w: Ws, c: &TermCmd, now: Option<&CmdSet>) -> View {
    let project = terminal::project_name(w);
    let mut m = view()
        .absolute()
        .left(px(0.0))
        .top(px(30.0))
        .w(px(310.0))
        .p(px(4.0))
        .rounded(px(8.0))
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
    m.child(view().h(px(1.0)).mx(px(2.0)).my(px(4.0)).bg(rgb(pal::LINE_SOFT.get()))).child(option("", "+ New Set…".to_string(), format!("give it a name; /{n} goes in it"), "cmd-set-new", move || {
        show_dock(w);
        w.cmds.add_for.set(Some(n.clone()));
        w.cmds.add_open.set(true);
    }))
}

fn option(mark: &'static str, label: String, sub: String, id: &str, press: impl Fn() + 'static) -> View {
    view()
        .flex_row()
        .items_start()
        .gap(px(8.0))
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(5.0))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::HOVER.get())))
        .test_id(id)
        .on_press(press)
        .child(ui(mark).w(px(12.0)).font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT.get())))
        .child(view().flex_1().min_w(px(0.0)).child(ui(label).font_weight(FontWeight(500))).child(ui(sub).truncate().text_size(px(11.0)).text_color(rgb(pal::FAINT.get()))))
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
    } else if !d.bad.is_empty() {
        Some((format!("{} · the name stays /{}", d.bad, d.name), true))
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
        Some((text, warn)) => view().mb(px(14.0)).px(px(12.0)).py(px(8.0)).rounded(px(6.0)).bg(rgb(if warn { pal::WARN_SOFT.get() } else { pal::ACCENT_WASH.get() })).test_id("cmd-note").child(ui(text).whitespace_normal().text_color(rgb(if warn { pal::WARN_INK.get() } else { pal::FG2.get() }))),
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
        assert_eq!(args_for("restart {service}", ""), "<service>");
        assert_eq!(args_for("curl -d order={1}", "<order>"), "<order>");
        assert_eq!(args_for("df -h", "<x>"), "");
    }
}
