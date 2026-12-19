//! The Commands dock: every Terminal Command usable in this Project, grouped
//! by Command Set. As a Device's row: a click opens one in its Commands tab
//! to edit it, a double click runs it there, on a Device chosen for it
//! ([`super::run`]); right-click or ⋯ gives Pin, Move to another Set…,
//! Delete. A click on a Set's name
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
/// The glyphs of the dock's small buttons (+, pin, ⋯ of a row, ×): between
/// `size::ICON_XS` and `size::ICON_SM`, matched to the 12.5 pt names. One of a kind.
const BTN_ICON: f32 = 11.0;
/// A row's ▸: smaller than the other glyphs, it leads the name. One of a kind.
const PLAY_ICON: f32 = 9.0;
/// The line height of the banner's text, which wraps. One of a kind.
const BANNER_LINE_H: f32 = 17.0;
/// A tick box's edge: heavier than a hairline so it reads at 14 pt. One of a kind.
const CHECK_BORDER: f32 = 1.5;
/// The line under the Set name that says it is taken: its height is kept
/// whether it shows or not (ticket 16, row 4). One line of `font::CAP` text.
const CLASH_LINE_H: f32 = 14.0;

pub fn panel(w: Ws) -> View {
    view().flex_1().min_h(px(0.0)).test_id("commands-dock").child(head(w)).child(list(w)).child(footer(w))
}

fn head(w: Ws) -> View {
    let c = w.cmds;
    // Only whether a filter is typed: typing in it does not build the field anew.
    let empty = computed(move || c.q.with(|q| q.is_empty()));
    // How many commands: a keystroke in a Script reads the files again and
    // does not change it, so the head is not made again (nor its filter field).
    let count = computed(move || terminal::all(w).len() + w.term.loaded.with(|l| l.sets.iter().filter(|s| s.here).map(|s| s.cmds.len()).sum::<usize>().saturating_sub(l.cmds.len())));
    view()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .px(px(sp::MD))
        .pt(px(sp::MD))
        .pb(px(sp::SM))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(dynamic(move || {
            let n = count.get();
            if n <= FILTER_AT && empty.get() {
                view().flex_1().child(ui(format!("{n} commands · double-click runs one")).flex_1().text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get())).test_id("cmds-count"))
            } else {
                view().flex_1().min_w(px(0.0)).child(input()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(size::ROW_H))
                    .text_size(px(font::MD))
                    .placeholder("Filter commands")
                    .label("Filter commands")
                    .value(c.q)
                    .on_change(move |s: &str| c.q.set(s.to_string()))
                    .test_id("cmds-filter")
                    )
            }
        }))
        .child(
            box_btn(size::ROW_H, size::ROW_H, radius::MD)
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .bg(rgb(pal::BG.get()))
                .label("New command")
                .tooltip(tip("New command".to_string()))
                .test_id("cmds-new")
                .on_press(move || new_command(w))
                .child(icon(ic::PLUS, BTN_ICON).text_color(rgb(pal::ACCENT.get()))),
        )
}

/// What was just done, with Undo and OK. It floats over the list's foot
/// rather than joining the flow, so the list does not go down and back as it
/// comes and goes (ticket 16, row 3).
fn banner(w: Ws) -> View {
    let c = w.cmds;
    view().absolute().left(px(sp::MD)).right(px(sp::MD)).bottom(px(sp::MD)).child(dynamic(move || {
        let Some(b) = c.banner.get() else { return view() };
        let undo = b.clone();
        let mut v = view()
            .flex_none()
            .px(px(sp::LG))
            .py(px(sp::MD))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(pal::ACCENT_WASH_EDGE.get()))
            .bg(rgb(pal::ACCENT_WASH.get()))
            .test_id("cmds-banner")
            .child(ui(b.text.clone()).whitespace_normal().text_size(px(font::MONO)).line_height(px(BANNER_LINE_H)));
        if !b.warn.is_empty() {
            v = v.child(ui(b.warn.clone()).whitespace_normal().text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())));
        }
        v.child(
            view()
                .flex_row()
                .gap(px(sp::XL))
                .mt(px(sp::XS))
                .child(ui("Undo").text_size(px(font::MONO)).font_weight(font::weight::medium()).text_color(rgb(pal::ACCENT.get())).cursor_pointer().test_id("cmds-banner-undo").on_press(move || {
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
                .child(ui("OK").text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())).cursor_pointer().test_id("cmds-banner-ok").on_press(move || c.banner.set(None))),
        )
    }))
}

fn list(w: Ws) -> View {
    let c = w.cmds;
    // What the rows show, without the commands' steps: a keystroke in a Script
    // is saved and read back at once and changes only those, so the rows (and
    // the Add Set panel) are not made again. What a press needs of a command
    // beyond this, its steps, is asked for then ([`whole`]). The helpers below
    // read `loaded` untracked: this memo is what makes the list run again.
    let snap = computed(move || w.term.loaded.with(|l| l.without_steps()));
    let body = dynamic(move || {
        let l = snap.get();
        let q = c.q.get().to_lowercase();
        // The saved Devices: a row says which of them fill a value (Device Variables).
        let devs = w.dev.list.get();
        let mut v = view().pt(px(sp::XXS)).pb(px(sp::MD));
        // The built-ins first: they are in every Project.
        let built: Vec<TermCmd> = model::builtins().into_iter().filter(|b| matches(b, &q)).collect();
        if !built.is_empty() {
            v = v.child(group_head(w, None, "Built in".to_string(), "every Project".to_string()));
            for b in built {
                v = v.child(row(w, None, b, &devs));
            }
        }
        for s in l.sets.iter().filter(|s| s.here) {
            let sub = set_sub(s, l.root.as_ref());
            let shown: Vec<TermCmd> = s.cmds.iter().filter(|x| matches(x, &q)).cloned().collect();
            if !q.is_empty() && shown.is_empty() {
                continue;
            }
            v = v.child(group_head(w, Some(s.clone()), s.label(), sub));
            if c.set_menu.with(|m| m.as_ref() == Some(&s.file)) {
                v = v.child(set_menu(w, s));
            }
            if s.cmds.is_empty() {
                v = v.child(ui("Empty. Open a command and choose this Set.").whitespace_normal().px(px(sp::XL)).pt(px(sp::XXS)).pb(px(sp::SM)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
            }
            for x in shown {
                v = v.child(row(w, Some(s.clone()), x, &devs));
            }
        }
        for e in &l.errors {
            v = v.child(ui(e.clone()).whitespace_normal().px(px(sp::XL)).pt(px(sp::SM)).text_size(px(font::SM)).text_color(rgb(pal::ERROR.get())));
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
        .relative()
        .child(scroll().flex_1().min_h(px(0.0)).child(body))
        .child(banner(w))
}

fn matches(c: &TermCmd, q: &str) -> bool {
    q.is_empty() || c.name.to_lowercase().contains(q) || c.about.to_lowercase().contains(q)
}

/// `every Project`, `also in payments · on #prod`.
fn set_sub(s: &CmdSet, root: Option<&PathBuf>) -> String {
    match s.kind {
        SetKind::Mine => "every Project".to_string(),
        SetKind::Project => ".logviewer/commands.toml".to_string(),
        SetKind::Named => {
            let others: Vec<String> = s.projects.iter().filter(|p| Some(*p) != root).map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect();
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
        .gap(px(sp::SM))
        .pt(px(sp::LG))
        .pb(px(sp::XS))
        .pl(px(sp::XL))
        .pr(px(sp::MD))
        .test_id(&id)
        .child(cap(name.to_uppercase()).text_color(rgb(if s.as_ref().is_some_and(|s| s.kind == SetKind::Project) { pal::OK_TEXT.get() } else { pal::MUTED.get() })))
        .child(ui(sub).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(pal::GHOST.get())));
    if let Some(s) = s {
        let file = s.file.clone();
        v = v
            .cursor_pointer()
            .hover_bg()
            .tooltip(tip(format!("Where {} is used, and the Devices it runs on", s.label())))
            .on_press(move || c.set_menu.set(if c.set_menu.get_untracked().as_ref() == Some(&file) { None } else { Some(file.clone()) }))
            .child(more_dots(size::ICON).text_color(rgb(pal::FAINT.get())));
    }
    v
}

/// The Set's menu, under its name: where it is used, the Devices it runs on, what can be done with it.
fn set_menu(w: Ws, s: &CmdSet) -> View {
    let project = untracked(|| terminal::project_name(w));
    let note = match s.kind {
        SetKind::Mine => "In every Project. New commands land here.".to_string(),
        SetKind::Project => format!("In {project} only: kept in its .logviewer/commands.toml, shared with whoever has the folder."),
        SetKind::Named => "In the Projects ticked below. To use it in another Project, open that Project and choose + Add Set.".to_string(),
    };
    let mut m = view()
        .mx(px(sp::MD))
        .mb(px(sp::XS))
        .p(px(sp::XS))
        .rounded(px(radius::XL))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("cmds-set-menu")
        .child(ui(note).whitespace_normal().px(px(sp::MD)).py(px(sp::XS)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
    // Runs on: one chip per Device; none ticked is every Device.
    let devs = w.dev.list.get();
    let ticked = s.devices.len();
    let prev = if ticked == 0 { "none ticked: every Device".to_string() } else { format!("{ticked} of {} Devices", devs.len()) };
    let mut chips = view().flex_row().flex_wrap().gap(px(sp::XS));
    for d in devs.iter() {
        let set = s.clone();
        let name = d.name.clone();
        chips = chips.child(chip(d.name.clone(), s.devices.contains(&d.name), format!("{:?}", d.kind).to_uppercase(), &format!("cmds-set-dev-{}", d.name), move || flip_device(w, &set, &name)));
    }
    if devs.is_empty() {
        chips = chips.child(ui("No Devices yet").text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
    }
    m = m.child(view().px(px(sp::MD)).pt(px(sp::XS)).pb(px(sp::SM)).gap(px(sp::SM)).child(ui(format!("Runs on · {prev}")).text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get()))).child(chips));
    // Used in: the Projects it lists, and this one.
    if s.kind == SetKind::Named {
        let root = w.term.loaded.with_untracked(|l| l.root.clone());
        let mut all = s.projects.clone();
        if let Some(r) = &root {
            if !all.contains(r) {
                all.insert(0, r.clone());
            }
        }
        m = m.child(ui("Used in").px(px(sp::MD)).pt(px(sp::XS)).pb(px(sp::XXS)).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())));
        for p in all {
            let on = s.projects.contains(&p);
            let this = root.as_ref() == Some(&p);
            let (set, p2) = (s.clone(), p.clone());
            m = m.child(
                row_btn()
                    .gap(px(sp::MD))
                    .px(px(sp::MD))
                    .py(px(sp::SM))
                    .rounded(px(radius::MD))
                    .tooltip(tip(p.display().to_string()))
                    .on_press(move || flip_project(w, &set, &p2))
                    .child(check(on))
                    .child(ui(p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).flex_1().font_weight(if this { font::weight::semibold() } else { font::weight::normal() }))
                    .child(ui(if this { "this Project" } else { "" }).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
            );
        }
    }
    m = m.child(view().h(px(1.0)).mx(px(sp::XXS)).my(px(sp::XS)).bg(rgb(pal::LINE_SOFT.get())));
    let act = |label: &'static str, hint: &'static str, color: u32, id: &'static str, f: Box<dyn Fn()>| {
        row_btn()
            .px(px(sp::MD))
            .py(px(sp::SM))
            .rounded(px(radius::MD))
            .test_id(id)
            .on_press(move || f())
            .child(ui(label).flex_1().text_color(rgb(color)))
            .child(ui(hint).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
    };
    let (a, b) = (s.clone(), s.clone());
    m = m.child(act("Export file…", ".toml", pal::FG.get(), "cmds-set-export", Box::new(move || export_set(w, &a))));
    m = m.child(act("Copy as text", "", pal::FG.get(), "cmds-set-copy", Box::new(move || copy_set(w, &b))));
    if s.kind == SetKind::Named {
        let (a, b) = (s.clone(), s.clone());
        m = m.child(view().h(px(1.0)).mx(px(sp::XXS)).my(px(sp::XS)).bg(rgb(pal::LINE_SOFT.get())));
        m = m.child(act("Remove from this Project", "", pal::FG.get(), "cmds-set-remove", Box::new(move || remove_here(w, &a))));
        m = m.child(act("Delete Set", "", pal::ERROR.get(), "cmds-set-delete", Box::new(move || delete_set(w, &b))));
    }
    m
}

/// A Device chip of "Runs on": ticked, it is blue.
pub(crate) fn chip(name: String, on: bool, tip_text: String, id: &str, press: impl Fn() + 'static) -> View {
    view()
        .h(px(size::BTN_SM))
        .px(px(sp::MD))
        .rounded(px(radius::FULL))
        .border_1()
        .border_color(rgb(if on { pal::ACCENT_RING.get() } else { pal::LINE.get() }))
        .bg(rgb(if on { pal::ACCENT_SOFT.get() } else { pal::BG.get() }))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tooltip(tip(tip_text))
        .test_id(id)
        .on_press(press)
        .child(ui(name).text_size(px(font::SM)).text_color(rgb(if on { pal::ACCENT.get() } else { pal::FG2.get() })))
}

/// A tick box.
pub(crate) fn check(on: bool) -> View {
    let b = view()
        .w(px(size::ICON))
        .h(px(size::ICON))
        .flex_none()
        .rounded(px(radius::SM))
        .border(px(CHECK_BORDER))
        .border_color(rgb(if on { pal::ACCENT.get() } else { pal::TRACK_OFF.get() }))
        .bg(rgb(if on { pal::ACCENT.get() } else { pal::BG.get() }))
        .items_center()
        .justify_center();
    if on { b.child(icon(ic::CHECK, size::ICON_XS).text_color(rgb(pal::BG.get()))) } else { b }
}

/// One command: ▸ name args key ⋯. A click opens it to edit; a double
/// click runs it in its tab. One that cannot run here is faint (a double
/// click says why). No Device is chosen here: its values show as written,
/// and the tooltip says which saved Devices fill one themselves (`devs`,
/// commands-review 11).
fn row(w: Ws, set: Option<CmdSet>, c: TermCmd, devs: &[crate::device::Device]) -> View {
    let why = untracked(|| why_not(w, set.as_ref(), &c));
    let hidden = w.term.loaded.with_untracked(|l| l.hidden_by(&c));
    let usable = why.is_none();
    let what = if c.about.is_empty() { format!("/{}", c.name) } else { c.about.clone() };
    let filled: String = engine::filled_by(&c.args, devs).into_iter().map(|(v, by)| format!("\n{v} filled by {}{}", by.join(", "), if by.len() < devs.len() { "; asked elsewhere" } else { "" })).collect();
    let tip_text = match &why {
        Some(y) => format!("{y}{filled}\nClick: edit · Double-click: run"),
        None => format!("{what}{filled}\nClick: edit · Double-click: run"),
    };
    let args = match &hidden {
        Some(by) => format!("hidden by the {by}'s"),
        None => c.args.clone(),
    };
    // The row holds the command without its steps: a press asks for them then.
    let (run_c, menu_c, edit_c, pin_c) = (c.clone(), c.clone(), c.clone(), c.clone());
    let pin_on = pinned(w, &c.name);
    let mut r = view()
        .h(px(size::ROW_H))
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .pl(px(sp::XL))
        .pr(px(sp::XS))
        .cursor_pointer()
        .opacity(if usable { 1.0 } else { alpha::DISABLED })
        .hover_bg()
        .tooltip(tip(tip_text))
        .test_id(&format!("cmds-row-{}", c.name))
        .on_press(move |e: &PressEvent| if e.clicks >= 2 { run_in_tab(w, &run_c) } else { edit(w, &whole(w, &edit_c)) })
        .on_context_menu(move |_: &ContextMenuEvent| row_menu(w, &whole(w, &menu_c)))
        .child(icon(ic::PLAY, PLAY_ICON).text_color(rgb(if usable { pal::OK_TEXT.get() } else { pal::GHOST.get() })))
        .child(mono(format!("/{}", c.name)).text_size(px(font::MD)).font_weight(font::weight::semibold()).text_color(rgb(if hidden.is_some() { pal::GHOST.get() } else { pal::ACCENT.get() })))
        .child(mono(args).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(pal::GHOST.get())));
    if usable && !c.key.is_empty() {
        r = r.child(mono(crate::palette_ui::key_label(&c.key)).text_size(px(font::XS)).text_color(rgb(pal::MUTED.get())));
    }
    // The pin's room is kept while unpinned, so the shortcut label does not
    // move on Pin / Unpin and lines up between rows (ticket 16, row 5).
    r = if pin_on {
        r.child(small_btn(ic::PIN, "Unpin from the Terminal", &format!("cmds-pin-{}", c.name), pal::ACCENT.get(), move || toggle_pin(w, &pin_c.name)))
    } else {
        r.child(view().w(px(size::BTN_XS)).h(px(size::BTN_XS)).flex_none())
    };
    r.child(small_btn(ic::DOTS, "More", &format!("cmds-more-{}", c.name), pal::FAINT.get(), move || row_menu(w, &whole(w, &c))))
}

/// `c` as the files hold it now, with its steps (the rows are made without them).
fn whole(w: Ws, c: &TermCmd) -> TermCmd {
    w.term.loaded.with_untracked(|l| l.sets.iter().flat_map(|s| &s.cmds).find(|x| x.name == c.name && x.from == c.from).cloned()).unwrap_or_else(|| c.clone())
}

pub(crate) fn small_btn(path: &'static str, label: &'static str, id: &str, color: u32, press: impl Fn() + 'static) -> View {
    // Mostly inside a row that shows HOVER: its own hover is the stronger one.
    inner_box_btn(size::BTN_XS, size::BTN_XS, radius::MD)
        .flex_none()
        .label(label)
        .tooltip(tip(label.to_string()))
        .test_id(id)
        .on_press(press)
        .child(icon(path, BTN_ICON).text_color(rgb(color)))
}

/// A command's menu: Pin / Unpin, Move to another Set…, Delete (a click edits it).
pub fn row_menu(w: Ws, c: &TermCmd) {
    let mut items = Vec::new();
    let (a, d) = (c.clone(), c.clone());
    items.push(MenuItem::new(if pinned(w, &c.name) { "Unpin from the Terminal" } else { "Pin to the Terminal" }).on_select(move || toggle_pin(w, &a.name)));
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
        return row_btn()
            .mx(px(sp::MD))
            .mt(px(sp::LG))
            .h(px(size::SMALL_BAR_H))
            .gap(px(sp::SM))
            .px(px(sp::MD))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(pal::ACCENT_WASH_EDGE.get()))
            .tooltip(tip("Put a Set of commands in this Project".to_string()))
            .test_id("cmds-add-set")
            .on_press(move || c.add_open.set(true))
            .child(ui("+").font_weight(font::weight::semibold()).text_color(rgb(pal::ACCENT.get())))
            .child(ui("Add Set").text_color(rgb(pal::ACCENT.get())));
    }
    let others: Vec<CmdSet> = untracked(|| sets(w)).into_iter().filter(|s| s.kind == SetKind::Named && !s.here).collect();
    // What is typed is read in the parts that show it: the field stays as it is.
    let ok = move || {
        let name = c.add_name.get();
        set_name_ok(&name) && !set_taken(w, &name)
    };
    let mut p = view()
        .mx(px(sp::MD))
        .mt(px(sp::LG))
        .p(px(sp::LG))
        .gap(px(sp::MD))
        .rounded(px(radius::XL))
        .border_1()
        .border_color(rgb(pal::ACCENT_RING.get()))
        .bg(rgb(pal::ACCENT_WASH.get()))
        .test_id("cmds-add-panel")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                .child(ui("Add Set").flex_1().font_weight(font::weight::semibold()))
                .child(small_btn(ic::CLOSE, "Close", "cmds-add-close", pal::HINT.get(), move || {
                    c.add_open.set(false);
                    c.add_for.set(None);
                })),
        );
    if !others.is_empty() {
        p = p.child(ui("Your other Sets").text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())));
        for s in others {
            let used: Vec<String> = s.projects.iter().map(|x| x.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).collect();
            let sub = if used.is_empty() { "no Project yet".to_string() } else { format!("in {}", used.join(", ")) };
            let s2 = s.clone();
            p = p.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(sp::MD))
                    .tooltip(tip(format!("{sub} · runs on {}", s.scope())))
                    .child(view().flex_1().min_w(px(0.0)).child(ui(s.name.clone()).font_weight(font::weight::medium())).child(ui(sub).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))))
                    .child(ui("Use here").text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().test_id(&format!("cmds-use-{}", s.name)).on_press(move || {
                        use_here(w, &s2);
                        c.add_open.set(false);
                    })),
            );
        }
        p = p.child(view().h(px(1.0)).bg(rgb(pal::LINE_SOFT.get())));
    }
    let for_cmd = c.add_for.get();
    p = p
        .child(ui(match &for_cmd {
            Some(n) => format!("New Set · /{n} moves into it"),
            None => "New Set".to_string(),
        }).text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())))
        .child(
            input()
                .w_full()
                .h(px(size::ROW_H))
                .text_size(px(font::MD))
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
        let slot = view().h(px(CLASH_LINE_H)).flex_none().flex_row().items_center();
        if !name.trim().is_empty() && set_taken(w, &name) {
            let says = format!("You have a Set named {}: pick it above.", name.trim());
            slot.label(says.clone()).tooltip(tip(says.clone())).child(ui(says).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP)).line_height(px(CLASH_LINE_H)).text_color(rgb(pal::WARN_TEXT.get())).test_id("cmds-add-taken"))
        } else {
            slot
        }
    }));
    let picked = c.add_devs.get();
    let mut chips = view().flex_row().flex_wrap().gap(px(sp::SM));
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
    p.child(ui(if picked.is_empty() { "Runs on · none ticked: every Device".to_string() } else { format!("Runs on · {}", picked.join(", ")) }).text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())))
        .child(chips)
        .child(
            view()
                .flex_row()
                .items_center()
                .child(ui("From a file…").text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().tooltip(tip(".toml a teammate sent".to_string())).test_id("cmds-add-file").on_press(move || {
                    c.add_open.set(false);
                    import_dialog(w);
                }))
                .child(spacer())
                .child(
                    view()
                        .h(px(size::ROW_H))
                        .px(px(sp::XL))
                        .rounded(px(radius::MD))
                        .items_center()
                        .justify_center()
                        .bg(move || rgb(if ok() { pal::ACCENT.get() } else { pal::ACCENT_OFF.get() }))
                        .cursor_pointer()
                        .test_id("cmds-add-create")
                        .on_press(move || create_set(w))
                        .child(ui("Create Set").font_weight(font::weight::medium()).text_color(rgb(pal::BG.get()))),
                ),
        )
}

fn footer(w: Ws) -> View {
    view()
        .flex_none()
        .h(px(size::FIELD_H))
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .px(px(sp::XL))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(ui("Click edits · double-click runs").flex_1().min_w(px(0.0)).truncate().text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())).test_id("cmds-target"))
        .child(ui("Import…").text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())).cursor_pointer().tooltip(tip("Or drop a .toml file on this list".to_string())).test_id("cmds-import").on_press(move || import_dialog(w)))
}
