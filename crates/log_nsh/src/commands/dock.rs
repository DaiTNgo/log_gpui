//! The Commands dock: every Terminal Command usable in this Project, grouped
//! by Command Set. A click runs one in the Terminal of the open Live Log
//! Space (no Live Log Space: it opens in its tab); ✎ edits it; right-click or
//! ⋯ gives Pin, Edit, Move to another Set…, Delete. A click on a Set's name
//! opens its menu: where it is used, the Devices it runs on, Export, Delete.
//! "+ Add Set" puts another Set in this Project or makes one. A `.toml`
//! dropped on the list (or Import…) becomes a Set used here.

use super::*;
use crate::kit::*;
use crate::start::tip;
use nsh_core::element::{FileDropEvent, input};
use nsh_core::element::desktop::{MenuItem, popup_menu};

/// Over this many rows the head shows a filter instead of the count.
const FILTER_AT: usize = 15;
const GREEN: u32 = 0x1F7A4D;
const AMBER: u32 = 0xA35C00;
const PROMPT: u32 = 0x1D5BD6;

pub fn panel(w: Ws) -> View {
    view().flex_1().min_h(px(0.0)).test_id("commands-dock").child(head(w)).child(banner(w)).child(list(w)).child(footer(w))
}

fn head(w: Ws) -> View {
    let c = w.cmds;
    // Only whether a filter is typed: typing in it does not build the field anew.
    let empty = computed(move || c.q.with(|q| q.is_empty()));
    view()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(8.0))
        .pt(px(8.0))
        .pb(px(6.0))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT))
        .child(dynamic(move || {
            let n = terminal::all(w).len() + w.term.loaded.with(|l| l.sets.iter().filter(|s| s.here).map(|s| s.cmds.len()).sum::<usize>().saturating_sub(l.cmds.len()));
            if n <= FILTER_AT && empty.get() {
                view().flex_1().child(ui(format!("{n} commands · click runs one")).flex_1().text_size(px(12.0)).text_color(rgb(pal::MUTED)).test_id("cmds-count"))
            } else {
                view().flex_1().min_w(px(0.0)).child(input()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(26.0))
                    .text_size(px(12.5))
                    .placeholder("Filter commands")
                    .label("Filter commands")
                    .value(c.q)
                    .on_change(move |s: &str| c.q.set(s.to_string()))
                    .test_id("cmds-filter")
                    )
            }
        }))
        .child(
            view()
                .w(px(26.0))
                .h(px(26.0))
                .rounded(px(5.0))
                .border_1()
                .border_color(rgb(pal::LINE))
                .bg(rgb(pal::BG))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .label("New command")
                .tooltip(tip("New command".to_string()))
                .test_id("cmds-new")
                .on_press(move || new_command(w))
                .child(icon(ic::PLUS, 11.0).text_color(rgb(pal::ACCENT))),
        )
}

fn banner(w: Ws) -> View {
    let c = w.cmds;
    view().flex_none().child(dynamic(move || {
        let Some(b) = c.banner.get() else { return view() };
        let undo = b.clone();
        let mut v = view()
            .flex_none()
            .mx(px(8.0))
            .mt(px(8.0))
            .mb(px(2.0))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(rgb(0xC9D7F2))
            .bg(rgb(0xF3F7FE))
            .test_id("cmds-banner")
            .child(ui(b.text.clone()).whitespace_normal().text_size(px(12.0)).line_height(px(17.0)));
        if !b.warn.is_empty() {
            v = v.child(ui(b.warn.clone()).whitespace_normal().text_size(px(12.0)).text_color(rgb(AMBER)));
        }
        v.child(
            view()
                .flex_row()
                .gap(px(12.0))
                .mt(px(4.0))
                .child(ui("Undo").text_size(px(12.0)).font_weight(FontWeight(500)).text_color(rgb(pal::ACCENT)).cursor_pointer().test_id("cmds-banner-undo").on_press(move || {
                    c.banner.set(None);
                    restore(w, undo.undo.clone());
                    if let Some(n) = &undo.close {
                        c.drafts.update(|m| {
                            m.remove(n);
                        });
                        w.close_page(&Page::Command(n.clone()));
                    }
                    w.say(undo.undo_note.clone());
                }))
                .child(ui("OK").text_size(px(12.0)).text_color(rgb(pal::HINT)).cursor_pointer().test_id("cmds-banner-ok").on_press(move || c.banner.set(None))),
        )
    }))
}

/// The Sets used here: those that run on this Device first.
fn here_sets(w: Ws) -> Vec<CmdSet> {
    let dev = target(w);
    let mut v: Vec<CmdSet> = sets(w).into_iter().filter(|s| s.here).collect();
    v.sort_by_key(|s| !s.runs_on(dev.as_ref()));
    v
}

fn list(w: Ws) -> View {
    let c = w.cmds;
    let body = dynamic(move || {
        let q = c.q.get().to_lowercase();
        let dev = target(w);
        let mut v = view().pt(px(2.0)).pb(px(8.0));
        // The built-ins first: they are in every Project.
        let built: Vec<TermCmd> = terminal::builtins().into_iter().filter(|b| matches(b, &q)).collect();
        if !built.is_empty() {
            v = v.child(group_head(w, None, "Built in".to_string(), "every Project".to_string()));
            for b in built {
                v = v.child(row(w, None, b));
            }
        }
        for s in here_sets(w) {
            let sub = set_sub(w, &s, dev.as_ref());
            let shown: Vec<TermCmd> = s.cmds.iter().filter(|x| matches(x, &q)).cloned().collect();
            if !q.is_empty() && shown.is_empty() {
                continue;
            }
            v = v.child(group_head(w, Some(s.clone()), s.label(), sub));
            if c.set_menu.with(|m| m.as_ref() == Some(&s.file)) {
                v = v.child(set_menu(w, &s));
            }
            if s.cmds.is_empty() {
                v = v.child(ui("Empty. Open a command with ✎ and choose this Set.").whitespace_normal().px(px(12.0)).pt(px(2.0)).pb(px(6.0)).text_size(px(11.5)).text_color(rgb(pal::FAINT)));
            }
            for x in shown {
                v = v.child(row(w, Some(s.clone()), x));
            }
        }
        for e in w.term.loaded.with(|l| l.errors.clone()) {
            v = v.child(ui(e).whitespace_normal().px(px(12.0)).pt(px(6.0)).text_size(px(11.5)).text_color(rgb(pal::ERROR)));
        }
        v.child(add_set(w))
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .on_file_drop(move |e: &FileDropEvent| {
            for u in &e.uris {
                if let Some(p) = crate::actions::file_path(u).filter(|p| p.extension().is_some_and(|x| x == "toml")) {
                    import(w, &p);
                }
            }
        })
        .test_id("cmds-list")
        .child(scroll().flex_1().min_h(px(0.0)).child(body))
}

fn matches(c: &TermCmd, q: &str) -> bool {
    q.is_empty() || c.name.to_lowercase().contains(q) || c.about.to_lowercase().contains(q)
}

/// `every Project`, `not on prod-2 · …`, `also in payments · on #prod`.
fn set_sub(w: Ws, s: &CmdSet, dev: Option<&crate::device::Device>) -> String {
    match s.kind {
        SetKind::Mine => "every Project".to_string(),
        SetKind::Project => ".logviewer/commands.toml".to_string(),
        SetKind::Named => {
            if !s.runs_on(dev) {
                return format!("not on {} · {}", dev.map_or("this Device".to_string(), |d| d.name.clone()), s.scope());
            }
            let root = w.term.loaded.with(|l| l.root.clone());
            let others: Vec<String> = s.projects.iter().filter(|p| Some(*p) != root.as_ref()).map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect();
            let mut parts = Vec::new();
            if !others.is_empty() {
                parts.push(format!("also in {}", others.join(", ")));
            }
            if !s.devices.is_empty() {
                parts.push(format!("on {}", s.scope()));
            }
            parts.join(" · ")
        }
    }
}

fn group_head(w: Ws, s: Option<CmdSet>, name: String, sub: String) -> View {
    let c = w.cmds;
    let id = format!("cmds-set-{}", s.as_ref().map_or("built".to_string(), |s| s.name.clone()));
    let mut v = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .pt(px(10.0))
        .pb(px(4.0))
        .pl(px(12.0))
        .pr(px(8.0))
        .test_id(&id)
        .child(cap(name.to_uppercase()).text_color(rgb(if s.as_ref().is_some_and(|s| s.kind == SetKind::Project) { GREEN } else { pal::MUTED })))
        .child(ui(sub).flex_1().min_w(px(0.0)).truncate().text_size(px(11.0)).text_color(rgb(pal::GHOST)));
    if let Some(s) = s {
        let file = s.file.clone();
        v = v
            .cursor_pointer()
            .hover(|st| st.bg(rgb(pal::HOVER)))
            .tooltip(tip(format!("Where {} is used, and the Devices it runs on", s.label())))
            .on_press(move || c.set_menu.set(if c.set_menu.get_untracked().as_ref() == Some(&file) { None } else { Some(file.clone()) }))
            .child(icon(ic::DOTS, 12.0).text_color(rgb(pal::FAINT)));
    }
    v
}

/// The Set's menu, under its name: where it is used, the Devices it runs on, what can be done with it.
fn set_menu(w: Ws, s: &CmdSet) -> View {
    let project = terminal::project_name(w);
    let note = match s.kind {
        SetKind::Mine => "In every Project. New commands land here.".to_string(),
        SetKind::Project => format!("In {project} only: kept in its .logviewer/commands.toml, shared with whoever has the folder."),
        SetKind::Named => "In the Projects ticked below. To use it in another Project, open that Project and choose + Add Set.".to_string(),
    };
    let mut m = view()
        .mx(px(8.0))
        .mb(px(4.0))
        .p(px(4.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(pal::LINE))
        .bg(rgb(pal::BG))
        .test_id("cmds-set-menu")
        .child(ui(note).whitespace_normal().px(px(8.0)).py(px(4.0)).text_size(px(11.5)).text_color(rgb(pal::FAINT)));
    // Runs on: one chip per Device; none ticked is every Device.
    let devs = w.dev.list.get();
    let ticked = s.devices.len();
    let prev = if ticked == 0 { "none ticked: every Device".to_string() } else { format!("{ticked} of {} Devices", devs.len()) };
    let mut chips = view().flex_row().flex_wrap().gap(px(4.0));
    for d in devs.iter() {
        let set = s.clone();
        let name = d.name.clone();
        chips = chips.child(chip(d.name.clone(), s.devices.contains(&d.name), format!("{:?}", d.kind).to_uppercase(), &format!("cmds-set-dev-{}", d.name), move || flip_device(w, &set, &name)));
    }
    if devs.is_empty() {
        chips = chips.child(ui("No Devices yet").text_size(px(11.5)).text_color(rgb(pal::FAINT)));
    }
    m = m.child(view().px(px(8.0)).pt(px(4.0)).pb(px(6.0)).gap(px(5.0)).child(ui(format!("Runs on · {prev}")).text_size(px(11.0)).text_color(rgb(pal::MUTED))).child(chips));
    // Used in: the Projects it lists, and this one.
    if s.kind == SetKind::Named {
        let root = w.term.loaded.with(|l| l.root.clone());
        let mut all = s.projects.clone();
        if let Some(r) = &root {
            if !all.contains(r) {
                all.insert(0, r.clone());
            }
        }
        m = m.child(ui("Used in").px(px(8.0)).pt(px(4.0)).pb(px(2.0)).text_size(px(11.0)).text_color(rgb(pal::FAINT)));
        for p in all {
            let on = s.projects.contains(&p);
            let this = root.as_ref() == Some(&p);
            let (set, p2) = (s.clone(), p.clone());
            m = m.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .py(px(5.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .hover(|st| st.bg(rgb(pal::HOVER)))
                    .tooltip(tip(p.display().to_string()))
                    .on_press(move || flip_project(w, &set, &p2))
                    .child(check(on))
                    .child(ui(p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).flex_1().font_weight(FontWeight(if this { 600 } else { 400 })))
                    .child(ui(if this { "this Project" } else { "" }).text_size(px(11.0)).text_color(rgb(pal::FAINT))),
            );
        }
    }
    m = m.child(view().h(px(1.0)).mx(px(2.0)).my(px(4.0)).bg(rgb(pal::LINE_SOFT)));
    let act = |label: &'static str, hint: &'static str, color: u32, id: &'static str, f: Box<dyn Fn()>| {
        view()
            .flex_row()
            .items_center()
            .px(px(8.0))
            .py(px(6.0))
            .rounded(px(5.0))
            .cursor_pointer()
            .hover(|st| st.bg(rgb(pal::HOVER)))
            .test_id(id)
            .on_press(move || f())
            .child(ui(label).flex_1().text_color(rgb(color)))
            .child(ui(hint).text_size(px(11.0)).text_color(rgb(pal::FAINT)))
    };
    let (a, b) = (s.clone(), s.clone());
    m = m.child(act("Export file…", ".toml", pal::FG, "cmds-set-export", Box::new(move || export_set(w, &a))));
    m = m.child(act("Copy as text", "", pal::FG, "cmds-set-copy", Box::new(move || copy_set(w, &b))));
    if s.kind == SetKind::Named {
        let (a, b) = (s.clone(), s.clone());
        m = m.child(view().h(px(1.0)).mx(px(2.0)).my(px(4.0)).bg(rgb(pal::LINE_SOFT)));
        m = m.child(act("Remove from this Project", "", pal::FG, "cmds-set-remove", Box::new(move || remove_here(w, &a))));
        m = m.child(act("Delete Set", "", pal::ERROR, "cmds-set-delete", Box::new(move || delete_set(w, &b))));
    }
    m
}

/// A Device chip of "Runs on": ticked, it is blue.
pub(crate) fn chip(name: String, on: bool, tip_text: String, id: &str, press: impl Fn() + 'static) -> View {
    view()
        .h(px(22.0))
        .px(px(8.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(rgb(if on { 0x9DB8F0 } else { pal::LINE }))
        .bg(rgb(if on { pal::ACCENT_SOFT } else { pal::BG }))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tooltip(tip(tip_text))
        .test_id(id)
        .on_press(press)
        .child(ui(name).text_size(px(11.5)).text_color(rgb(if on { pal::ACCENT } else { pal::FG2 })))
}

/// A tick box.
pub(crate) fn check(on: bool) -> View {
    let b = view()
        .w(px(14.0))
        .h(px(14.0))
        .flex_none()
        .rounded(px(3.0))
        .border(px(1.5))
        .border_color(rgb(if on { pal::ACCENT } else { pal::TRACK_OFF }))
        .bg(rgb(if on { pal::ACCENT } else { pal::BG }))
        .items_center()
        .justify_center();
    if on { b.child(icon(ic::CHECK, 10.0).text_color(rgb(pal::BG))) } else { b }
}

/// One command: ▸ name args key ✎ ⋯. A click runs it; one that cannot run here is faint.
fn row(w: Ws, set: Option<CmdSet>, c: TermCmd) -> View {
    let why = why_not(w, set.as_ref(), &c);
    let hidden = w.term.loaded.with(|l| l.hidden_by(&c));
    let usable = why.is_none();
    let live = live_open(w);
    let dn = target(w).map_or("this Device".to_string(), |d| d.name);
    let tip_text = match &why {
        Some(y) => y.clone(),
        None if live => format!("{} · click runs it on {dn}", if c.about.is_empty() { format!("/{}", c.name) } else { c.about.clone() }),
        None => format!("{} · no Live Log Space open: click edits", if c.about.is_empty() { format!("/{}", c.name) } else { c.about.clone() }),
    };
    let args = match &hidden {
        Some(by) => format!("hidden by the {by}'s"),
        None => c.args.clone(),
    };
    let (run_c, edit_c, menu_c, pin_c) = (c.clone(), c.clone(), c.clone(), c.clone());
    let pin_on = pinned(w, &c.name);
    let mut r = view()
        .h(px(26.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .pl(px(12.0))
        .pr(px(4.0))
        .cursor_pointer()
        .opacity(if usable { 1.0 } else { 0.55 })
        .hover(|s| s.bg(rgb(pal::HOVER)))
        .tooltip(tip(tip_text))
        .test_id(&format!("cmds-row-{}", c.name))
        .on_press(move || if usable { run(w, &run_c) } else { edit(w, &run_c) })
        .on_context_menu(move |_: &ContextMenuEvent| row_menu(w, &menu_c))
        .child(icon(ic::PLAY, 9.0).text_color(rgb(if usable && live { GREEN } else { pal::GHOST })))
        .child(mono(format!("/{}", c.name)).text_size(px(12.5)).font_weight(FontWeight(600)).text_color(rgb(if hidden.is_some() { pal::GHOST } else { PROMPT })))
        .child(mono(args).flex_1().min_w(px(0.0)).truncate().text_size(px(11.0)).text_color(rgb(pal::GHOST)));
    if usable && !c.key.is_empty() {
        r = r.child(mono(crate::palette_ui::key_label(&c.key)).text_size(px(10.5)).text_color(rgb(pal::MUTED)));
    }
    if pin_on {
        r = r.child(small_btn(ic::PIN, "Unpin from the Terminal", &format!("cmds-pin-{}", c.name), PROMPT, move || toggle_pin(w, &pin_c.name)));
    }
    r.child(small_btn(ic::PEN, "Edit", &format!("cmds-edit-{}", c.name), pal::FAINT, move || edit(w, &edit_c)))
        .child(small_btn(ic::DOTS, "More", &format!("cmds-more-{}", c.name), pal::FAINT, move || row_menu(w, &c)))
}

pub(crate) fn small_btn(path: &'static str, label: &'static str, id: &str, color: u32, press: impl Fn() + 'static) -> View {
    view()
        .w(px(20.0))
        .h(px(20.0))
        .flex_none()
        .rounded(px(4.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::HOVER)))
        .label(label)
        .tooltip(tip(label.to_string()))
        .test_id(id)
        .on_press(press)
        .child(icon(path, 11.0).text_color(rgb(color)))
}

/// A command's menu: Pin / Unpin, Edit, Move to another Set…, Delete.
pub fn row_menu(w: Ws, c: &TermCmd) {
    let mut items = Vec::new();
    let (a, b, d) = (c.clone(), c.clone(), c.clone());
    items.push(MenuItem::new(if pinned(w, &c.name) { "Unpin from the Terminal" } else { "Pin to the Terminal" }).on_select(move || toggle_pin(w, &a.name)));
    items.push(MenuItem::new("Edit").on_select(move || edit(w, &b)));
    if c.from != Source::Built {
        let mut to = Vec::new();
        for s in sets(w).into_iter().filter(|s| s.here && Some(s.file.as_path()) != c.from.file()) {
            let (x, f) = (c.clone(), s.file.clone());
            to.push(MenuItem::new(s.label()).on_select(move || move_into(w, &x, &f)));
        }
        let x = c.clone();
        to.push(MenuItem::separator());
        to.push(MenuItem::new("New Set…").on_select(move || {
            show_dock(w);
            w.cmds.add_for.set(Some(x.name.clone()));
            w.cmds.add_open.set(true);
        }));
        items.push(MenuItem::submenu("Move to another Set…", to));
        items.push(MenuItem::separator());
        items.push(MenuItem::new("Delete").on_select(move || delete(w, &d)));
    }
    let _ = popup_menu(items);
}

/// + Add Set: one of your other Sets ("Use here"), a new one with a name and the Devices it runs on, or from a file.
fn add_set(w: Ws) -> View {
    let c = w.cmds;
    if !c.add_open.get() {
        return view()
            .mx(px(8.0))
            .mt(px(10.0))
            .h(px(28.0))
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(rgb(0xB9C7E4))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER)))
            .tooltip(tip("Put a Set of commands in this Project".to_string()))
            .test_id("cmds-add-set")
            .on_press(move || c.add_open.set(true))
            .child(ui("+").font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT)))
            .child(ui("Add Set").text_color(rgb(pal::ACCENT)));
    }
    let others: Vec<CmdSet> = sets(w).into_iter().filter(|s| s.kind == SetKind::Named && !s.here).collect();
    // What is typed is read in the parts that show it: the field stays as it is.
    let ok = move || {
        let name = c.add_name.get();
        set_name_ok(&name) && !set_taken(w, &name)
    };
    let mut p = view()
        .mx(px(8.0))
        .mt(px(10.0))
        .p(px(10.0))
        .gap(px(8.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(0x9DB8F0))
        .bg(rgb(0xF7FAFF))
        .test_id("cmds-add-panel")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(ui("Add Set").flex_1().font_weight(FontWeight(600)))
                .child(small_btn(ic::CLOSE, "Close", "cmds-add-close", pal::HINT, move || {
                    c.add_open.set(false);
                    c.add_for.set(None);
                })),
        );
    if !others.is_empty() {
        p = p.child(ui("Your other Sets").text_size(px(11.0)).text_color(rgb(pal::MUTED)));
        for s in others {
            let used: Vec<String> = s.projects.iter().map(|x| x.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect();
            let sub = if used.is_empty() { "no Project yet".to_string() } else { format!("in {}", used.join(", ")) };
            let s2 = s.clone();
            p = p.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .tooltip(tip(format!("{sub} · runs on {}", s.scope())))
                    .child(view().flex_1().min_w(px(0.0)).child(ui(s.name.clone()).font_weight(FontWeight(500))).child(ui(sub).truncate().text_size(px(11.0)).text_color(rgb(pal::FAINT))))
                    .child(ui("Use here").text_size(px(11.5)).text_color(rgb(pal::ACCENT)).cursor_pointer().test_id(&format!("cmds-use-{}", s.name)).on_press(move || {
                        use_here(w, &s2);
                        c.add_open.set(false);
                    })),
            );
        }
        p = p.child(view().h(px(1.0)).bg(rgb(pal::LINE_SOFT)));
    }
    let for_cmd = c.add_for.get();
    p = p
        .child(ui(match &for_cmd {
            Some(n) => format!("New Set · /{n} moves into it"),
            None => "New Set".to_string(),
        }).text_size(px(11.0)).text_color(rgb(pal::MUTED)))
        .child(
            input()
                .w_full()
                .h(px(26.0))
                .text_size(px(12.5))
                .placeholder("Name, e.g. prod-ops")
                .label("Set name")
                .value(c.add_name)
                .on_change(move |s: &str| c.add_name.set(s.to_string()))
                .submit_behavior(nsh_core::SubmitBehavior::Submit)
                .on_submit(move |_: &str| create_set(w))
                .test_id("cmds-add-name"),
        );
    p = p.child(dynamic(move || {
        let name = c.add_name.get();
        if !name.trim().is_empty() && set_taken(w, &name) {
            view().child(ui(format!("You have a Set named {}: pick it above.", name.trim())).whitespace_normal().text_size(px(11.0)).text_color(rgb(AMBER)))
        } else {
            view()
        }
    }));
    let picked = c.add_devs.get();
    let mut chips = view().flex_row().flex_wrap().gap(px(5.0));
    for d in w.dev.list.get() {
        let n = d.name.clone();
        chips = chips.child(chip(d.name.clone(), picked.contains(&d.name), format!("{:?}", d.kind).to_uppercase(), &format!("cmds-add-dev-{}", d.name), move || {
            c.add_devs.update(|v| match v.iter().position(|x| *x == n) {
                Some(i) => {
                    v.remove(i);
                }
                None => v.push(n.clone()),
            })
        }));
    }
    p.child(ui(if picked.is_empty() { "Runs on · none ticked: every Device".to_string() } else { format!("Runs on · {}", picked.join(", ")) }).text_size(px(11.0)).text_color(rgb(pal::MUTED)))
        .child(chips)
        .child(
            view()
                .flex_row()
                .items_center()
                .child(ui("From a file…").text_size(px(12.0)).text_color(rgb(pal::ACCENT)).cursor_pointer().tooltip(tip(".toml a teammate sent".to_string())).test_id("cmds-add-file").on_press(move || {
                    c.add_open.set(false);
                    import_dialog(w);
                }))
                .child(spacer())
                .child(
                    view()
                        .h(px(26.0))
                        .px(px(12.0))
                        .rounded(px(5.0))
                        .items_center()
                        .justify_center()
                        .bg(move || rgb(if ok() { pal::ACCENT } else { 0xA9BCE3 }))
                        .cursor_pointer()
                        .test_id("cmds-add-create")
                        .on_press(move || create_set(w))
                        .child(ui("Create Set").font_weight(FontWeight(500)).text_color(rgb(pal::BG))),
                ),
        )
}

fn footer(w: Ws) -> View {
    view()
        .flex_none()
        .h(px(30.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(12.0))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE_SOFT))
        .child(dynamic(move || {
            let live = live_open(w);
            let text = if live { format!("Click runs on {} · {}", target(w).map_or("no Device".to_string(), |d| d.name), w.space_name()) } else { "No Live Log Space open: click edits".to_string() };
            view().flex_1().min_w(px(0.0)).flex_row().items_center().gap(px(6.0)).child(dot(if live { GREEN } else { pal::GHOST }, 7.0)).child(ui(text).flex_1().truncate().text_size(px(11.5)).text_color(rgb(pal::MUTED)).test_id("cmds-target"))
        }))
        .child(ui("Import…").text_size(px(11.5)).text_color(rgb(pal::ACCENT)).cursor_pointer().tooltip(tip("Or drop a .toml file on this list".to_string())).test_id("cmds-import").on_press(move || import_dialog(w)))
}
