//! The Commands tab: edits one Terminal Command (✎ in the Commands dock).
//! Its name, its Set (which decides the Projects it is in), what it does and
//! its script; it saves as you type, into the Set's `commands.toml`. Running
//! stays in the Terminal ("Run on prod-2"). A built-in opens to read.
//!
//! The script is one step per line, as `run` in `commands.toml`: a line
//! starting with `/` is another Terminal Command, any other a shell command
//! on the Device. `{service}` is a value typed when it runs: the command
//! then takes `<service>`.

use super::dock::{check, small_btn};
use super::*;
use crate::kit::*;
use crate::start::tip;
use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::element::input;

const GREEN: u32 = 0x1F7A4D;
const PURPLE: u32 = 0x7A4FD6;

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
pub fn page(w: Ws, name: String) -> View {
    let Some(d) = untracked(|| draft(w, &name)) else {
        return view().flex_1().child(ui("This command is no longer open.").p(px(20.0)).text_color(rgb(pal::FAINT)));
    };
    let ro = d.file.is_none();
    let name_q = signal(d.name_q.clone());
    let about = signal(d.about.clone());
    let script = signal(d.script.clone());
    let page = name.clone();
    let gone = {
        let page = page.clone();
        move || untracked(|| draft(w, &page)).and_then(|d| current(w, &d)).is_none()
    };
    let p1 = page.clone();
    let name_field: View = if ro {
        view().w(px(190.0)).child(mono(format!("/{name}")).text_size(px(14.0)).font_weight(FontWeight(600)).text_color(rgb(0x1D4FB0)))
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
        .border_color(rgb(pal::LINE_SOFT))
        .child(name_field)
        .child(dynamic(move || {
            w.term.loaded.with(|_| ());
            w.cmds.drafts.with(|_| ());
            let Some(d) = untracked(|| draft(w, &p1)) else { return view() };
            let Some(c) = current(w, &d) else { return view() };
            header(w, &p1, &d, &c)
        }));
    let (pn, pa, ps) = (page.clone(), page.clone(), page.clone());
    let mut body = view().w_full().max_w(px(760.0)).px(px(28.0)).pt(px(20.0)).pb(px(28.0)).child(dynamic(move || {
        w.term.loaded.with(|_| ());
        w.cmds.drafts.with(|_| ());
        if gone() {
            return view().mb(px(14.0)).child(ui("This command is gone from its file.").text_color(rgb(pal::FAINT)));
        }
        let Some(d) = untracked(|| draft(w, &pn)) else { return view() };
        let Some(c) = current(w, &d) else { return view() };
        note(w, &d, &c)
    }));
    if ro {
        let c = terminal::builtins().into_iter().find(|c| c.name == name).unwrap_or_else(|| terminal::builtins().remove(0));
        body = body
            .child(ui(c.about.clone()).whitespace_normal().text_color(rgb(pal::FG2)))
            .child(mono(if c.run.first().is_some_and(|r| !r.is_empty()) { format!("e.g. {}", c.run[0]) } else { "built into the app".to_string() }).mt(px(10.0)).px(px(11.0)).py(px(9.0)).rounded(px(6.0)).border_1().border_color(rgb(pal::LINE)).bg(rgb(pal::DOCK)).text_color(rgb(pal::FAINT)));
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
            .child(ui("Sent to the Device each time it runs; nothing is installed there. One line per step; a line starting with / runs another command. Write {name} for a value that changes.").whitespace_normal().mt(px(6.0)).text_size(px(11.5)).text_color(rgb(pal::FAINT)))
            .child(dynamic(move || vars_view(&untracked(|| name_q.get()), &script.get())));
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
            .child(ui("Pinned above the Terminal's prompt").text_color(rgb(pal::FG2)))
    }));
    body = body.child(view().flex_row().items_center().mt(px(8.0)).child(small_btn(ic::COMMANDS, "Commands dock", "cmd-dock", pal::MUTED, move || show_dock(w))).child(ui("Open the Commands dock").ml(px(6.0)).text_size(px(12.0)).text_color(rgb(pal::ACCENT)).cursor_pointer().on_press(move || show_dock(w))));
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG)).test_id("page-command").child(head).child(scroll().flex_1().min_h(px(0.0)).child(body))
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
                .child(mono(format!("{{{x}}}")).min_w(px(96.0)).text_size(px(12.5)).text_color(rgb(PURPLE)))
                .child(ui(format!("typed when it runs, e.g. /{} {}", name.trim_start_matches('/'), vars.iter().map(|v| if v == x { "api" } else { "…" }).collect::<Vec<_>>().join(" "))).text_color(rgb(pal::MUTED))),
        );
    }
    list
}

/// The Set button and menu, the saved note, Run on, ⋯ (they follow the files).
fn header(w: Ws, page: &str, d: &Draft, c: &TermCmd) -> View {
    let ro = d.file.is_none();
    let loaded = w.term.loaded.get_untracked();
    let set = loaded.set_of(&c.from).cloned();
    let dev = target(w);
    let dn = dev.as_ref().map_or("this Device".to_string(), |d| d.name.clone());
    let why = why_not(w, set.as_ref(), c);
    let can = why.is_none() && live_open(w);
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
        .border_color(rgb(if green { 0x9FD0B4 } else { pal::LINE }))
        .bg(rgb(if d.set_open { pal::ACCENT_SOFT } else { pal::BG }))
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
        .child(ui(set_label).text_size(px(12.0)).text_color(rgb(if green { GREEN } else { pal::FG2 })))
        .child(icon(ic::CHEV_DOWN, 9.0).text_color(rgb(pal::MUTED)));
    let mut set_box = view().relative().child(set_btn);
    if d.set_open && !ro {
        set_box = set_box.child(set_options(w, c, set.as_ref()));
    }
    let try_tip = match &why {
        Some(y) => y.clone(),
        None if !live_open(w) => "No Live Log Space open: open one to run it".to_string(),
        None if c.args.starts_with('<') => format!("Runs in the Terminal of {}: type {} there", w.space_name(), c.args),
        None => format!("Runs in the Terminal of {}", w.space_name()),
    };
    let tc = c.clone();
    let mc = c.clone();
    view()
        .flex_1()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(ui("Set").text_color(rgb(pal::MUTED)))
        .child(set_box)
        .child(ui(saved).text_size(px(11.5)).text_color(rgb(pal::FAINT)).test_id("cmd-saved"))
        .child(spacer())
        .child(
            view()
                .h(px(28.0))
                .px(px(12.0))
                .rounded(px(5.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .bg(rgb(if can { pal::ACCENT } else { 0xA9BCE3 }))
                .cursor_pointer()
                .tooltip(tip(try_tip))
                .test_id("cmd-try")
                .on_press(move || {
                    if can {
                        run(w, &tc)
                    }
                })
                .child(icon(ic::PLAY, 10.0).text_color(rgb(pal::BG)))
                .child(ui(format!("Run on {dn}")).font_weight(FontWeight(500)).text_color(rgb(pal::BG))),
        )
        .child(
            view()
                .w(px(28.0))
                .h(px(28.0))
                .rounded(px(5.0))
                .border_1()
                .border_color(rgb(pal::LINE))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .label("More")
                .tooltip(tip("More".to_string()))
                .test_id("cmd-more")
                .on_press(move || more_menu(w, &mc))
                .child(icon(ic::DOTS, 14.0).text_color(rgb(pal::MUTED))),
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
        .border_color(rgb(pal::LINE))
        .bg(rgb(pal::BG))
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
    m.child(view().h(px(1.0)).mx(px(2.0)).my(px(4.0)).bg(rgb(pal::LINE_SOFT))).child(option("", "+ New Set…".to_string(), format!("give it a name; /{n} goes in it"), "cmd-set-new", move || {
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
        .hover(|s| s.bg(rgb(pal::HOVER)))
        .test_id(id)
        .on_press(press)
        .child(ui(mark).w(px(12.0)).font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT)))
        .child(view().flex_1().min_w(px(0.0)).child(ui(label).font_weight(FontWeight(500))).child(ui(sub).truncate().text_size(px(11.0)).text_color(rgb(pal::FAINT))))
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
    let dev = target(w);
    let dn = dev.as_ref().map_or("this Device".to_string(), |d| d.name.clone());
    let project = terminal::project_name(w);
    let note = if d.file.is_none() {
        Some(("Built into the app. Make a copy (⋯) to change it.".to_string(), false))
    } else if !d.bad.is_empty() {
        Some((format!("{} · the name stays /{}", d.bad, d.name), true))
    } else if let Some(by) = loaded.hidden_by(c) {
        Some((format!("Hidden in {project} by the {by}'s /{}. Rename this one to use both.", c.name), true))
    } else if let Some(s) = set.as_ref().filter(|s| !s.here) {
        Some((format!("{} is not in {project}. Add it with + Add Set in the Commands dock.", s.label()), true))
    } else if let Some(s) = set.as_ref().filter(|s| !s.runs_on(dev.as_ref())) {
        Some((format!("{} runs only on {}, so not on {dn}. Change it in the Set menu of the Commands dock.", s.label(), s.scope()), true))
    } else {
        None
    };
    match note {
        Some((text, warn)) => view().mb(px(14.0)).px(px(12.0)).py(px(8.0)).rounded(px(6.0)).bg(rgb(if warn { 0xFFF4E0 } else { 0xF3F7FE })).test_id("cmd-note").child(ui(text).whitespace_normal().text_color(rgb(if warn { 0x8A5300 } else { pal::FG2 }))),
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
