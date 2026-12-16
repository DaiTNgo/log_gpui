//! Highlight Templates in the Highlights panel (openspec change
//! `per-space-highlight-templates`, sections 4 and 5): the title's picker, the
//! ● and what it offers (Back to template, Save to template, Save as new
//! template), the "template changed" line with "See differences", copy and
//! paste of rules, and what a Log Space does when its format changes or a
//! Template is deleted. The pure logic is `hl_template`; the library of
//! Templates is `hl_template_store`; the list in force of the tab shown is
//! `Ws::highlights_of` (see `agent_group`) and `FilterHl::change_hl`.

use crate::hl_template::{FormatKey, HlRule, Source, SpaceHighlights, Template, TemplateChanged, TemplateId, from_clipboard_text, same_list, to_clipboard_text};
use crate::hl_template_store::{self as templates, DeletedTemplate};
use crate::kit::*;
use crate::saved::SpaceEntry;
use crate::space::Space;
use crate::state::*;
use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::collections::HashSet;

// ----- the format of a Log Space ---------------------------------------------------

/// The key Templates of a Log Space are kept under: the format it reads with
/// (the Log Space's Log Format in one of several files, the File's Own Log
/// Format in one of a single file); Auto-detect when it has none. A file
/// Shown Alone has no key of its own: it uses its Log Space's.
pub fn key_of_space(space: &Space) -> FormatKey {
    FormatKey::of_format(space.reading.format.as_ref().map(|f| f.id.as_str()))
}

fn key_of_entry(e: &SpaceEntry) -> FormatKey {
    match &e.loaded {
        Some(sp) => key_of_space(sp),
        // Not read now: the format of the Template it is tied to, if any.
        None => e.highlights.linked_template().and_then(|t| templates::with(|s| s.key_of(t))).unwrap_or(FormatKey::AutoDetect),
    }
}

thread_local! {
    /// Log Spaces made without their lines (a Live one made for its sources, a copy of a file): the first time they are read they start on the ★ of their format.
    static FRESH: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

/// Log Space `id` was just made without being read: its Highlights start on
/// the ★ of its format when it is first read ([`reading_changed`]).
pub fn mark_fresh(id: u64) {
    FRESH.with(|f| f.borrow_mut().insert(id));
}

/// A new Log Space `e` read as `space`: its Highlights follow the ★ of the format it reads with (an empty own list when there is none).
pub fn start_highlights(e: &mut SpaceEntry, space: &Space) {
    let key = key_of_space(space);
    e.highlights = templates::with(|s| SpaceHighlights::starting(s, &key));
}

/// The Log Space `e` was read (again) as `space`. The first reading of a
/// Log Space made unread starts on the ★ ([`mark_fresh`]); else a state that
/// points at a Template the library does not have is repaired, and one tied
/// to a Template of another format than the one it reads with now moves:
/// following goes to the ★ of the new format (an empty own list when it has
/// none), an own list stays and forgets its Template (spec
/// `highlight-template`, "Đổi format của Log Space").
pub fn reading_changed(e: &mut SpaceEntry, space: &Space) {
    let key = key_of_space(space);
    let fresh = FRESH.with(|f| f.borrow_mut().remove(&e.id));
    templates::with(|s| {
        if fresh {
            e.highlights = SpaceHighlights::starting(s, &key);
            return;
        }
        let mut h = e.highlights.clone();
        h.normalize(s);
        if h.linked_template().and_then(|t| s.key_of(t)).is_some_and(|k| k != key) {
            h.switch_format(s, &key);
        }
        if h != e.highlights {
            e.highlights = h;
        }
    });
}

/// The format key of the tab `view` shows (its Log Space's reading).
fn key_of_view(w: Ws, view: ViewId) -> FormatKey {
    let id = if view.is_user() { w.user_space() } else { w.view(view).and_then(|v| v.file.with_untracked(|f| f.as_ref().map(|f| f.id))) };
    id.and_then(|id| w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(key_of_entry))).unwrap_or(FormatKey::AutoDetect)
}

/// The name of the format `key` for a menu.
fn format_name(key: &FormatKey) -> String {
    match key {
        FormatKey::AutoDetect => "Auto-detect".to_string(),
        FormatKey::Format(id) => crate::formats::library().into_iter().find(|f| f.id == *id).map_or_else(|| id.clone(), |f| f.name),
    }
}

// ----- what the panel reads ----------------------------------------------------------

/// The Highlight state of the tab shown with the format key it reads with,
/// tracked (a panel using it is drawn again when it changes).
fn tracked_state(w: Ws) -> Option<(SpaceHighlights, FormatKey)> {
    let _ = w.groups.templates.get();
    let shown = w.shown.get();
    if shown.is_user() {
        let id = w.view_key_tracked()?.0;
        return w.spaces.with(|v| v.iter().find(|e| e.id == id).map(|e| (e.highlights.clone(), key_of_entry(e))));
    }
    let v = w.view(shown)?;
    let h = v.highlights?.get();
    let id = v.file.with(|f| f.as_ref().map(|f| f.id))?;
    let key = w.spaces.with(|s| s.iter().find(|e| e.id == id).map(key_of_entry)).unwrap_or(FormatKey::AutoDetect);
    Some((h, key))
}

/// What the Highlights title and the rows under it say.
#[derive(Clone, PartialEq, Debug)]
pub struct Info {
    /// The picker's text: the Template's name, "● " when edited, "was deleted", or "No template".
    pub title: String,
    pub name: Option<String>,
    /// The ●: an own list copied from a Template that still exists.
    pub edited: bool,
    /// The Template followed or copied from was deleted.
    pub gone: bool,
    pub notice: Option<TemplateChanged>,
    /// The Template this list is tied to, if any.
    pub template: Option<TemplateId>,
    /// How many other Log Spaces follow that Template ("Save to template" changes them).
    pub followers: usize,
}

fn info(w: Ws) -> Info {
    let Some((h, _)) = tracked_state(w) else {
        return Info { title: "No template".into(), name: None, edited: false, gone: false, notice: None, template: None, followers: 0 };
    };
    let template = h.linked_template();
    let followers = template.map_or(0, |t| w.spaces.with(|v| v.iter().filter(|e| e.highlights.following_id() == Some(t)).count()));
    templates::with(|s| {
        let head = h.header(s);
        let title = match (&head.name, head.edited, head.gone) {
            (n, _, true) => format!("“{}” was deleted", n.as_deref().unwrap_or("Template")),
            (Some(n), true, _) => format!("{n} ●"),
            (Some(n), false, _) => n.clone(),
            (None, ..) => "No template".to_string(),
        };
        Info { title, name: head.name, edited: head.edited, gone: head.gone, notice: h.changed_notice(s), template, followers }
    })
}

/// Whether the tab shown has a "template changed" line: the Highlights
/// button of the dock's footer shows a dot while its panel does not (the
/// Log Space's row in the sidebar shows nothing).
pub fn has_notice(w: Ws) -> bool {
    info(w).notice.is_some()
}

// ----- the title ----------------------------------------------------------------------

/// The picker in the Highlights title: the Template followed (with ●), and
/// the menu of the Templates of the format.
pub fn picker_button(w: Ws) -> View {
    let info = computed(move || info(w));
    row_btn()
        .h(px(size::BTN_SM))
        .gap(px(sp::XS))
        .px(px(sp::SM))
        .rounded(px(radius::MD))
        .min_w(px(0.0))
        .max_w(px(150.0))
        .label("Highlight Template: the list this Log Space follows")
        .test_id("hl-template")
        .on_press(move || pick_menu(w))
        .child(ui(move || SharedString::from(info.get().title)).truncate().text_size(px(font::SM)).text_color(rgb(pal::FG.get())).test_id("hl-template-title"))
        .child(icon(ic::CHEV_DOWN, size::ICON_XS).text_color(rgb(pal::MUTED.get())))
}

/// The picker's menu: the Templates of the format (★ the default, ✓ the one
/// followed), "Only this Log Space", "Save as new template…" and "Manage
/// templates of ‹format›…".
fn pick_menu(w: Ws) {
    let view = w.shown.get_untracked();
    let Some(h) = w.highlights_of(view) else { return };
    let key = key_of_view(w, view);
    let following = h.following_id();
    let mut items: Vec<MenuItem> = templates::with(|s| {
        s.templates(&key)
            .iter()
            .map(|t| {
                let (id, star) = (t.id, s.default_id(&key) == Some(t.id));
                MenuItem::new(format!("{}{}", if star { "★ " } else { "" }, t.name)).checked(following == Some(id)).on_select(move || choose_template(w, id))
            })
            .collect()
    });
    if !items.is_empty() {
        items.push(MenuItem::separator());
    }
    let own_only = matches!(&h.source, Source::Own { from: None, .. });
    items.push(MenuItem::new("Only this Log Space").checked(own_only).on_select(move || choose_none(w)));
    items.push(MenuItem::new("Save as new template…").on_select(move || open_save_box(w)));
    items.push(MenuItem::separator());
    let name = format_name(&key);
    let k = key.clone();
    items.push(MenuItem::new(format!("Manage templates of {name}…")).on_select(move || manage_templates(w, k.clone())));
    let _ = popup_menu(items);
}

/// "Manage templates of ‹format›…": Settings ▸ Log Formats, at that format
/// (it reads `Ws::fh.manage`, the key to show, and sets it back to None).
pub fn manage_templates(w: Ws, key: FormatKey) {
    w.fh.manage.set(Some(key));
    crate::settings::open(w, crate::prefs::SetPage::Formats);
}

/// A pick in the menu: the tab follows Template `id`, its own list dropped. One Undo step.
fn choose_template(w: Ws, id: TemplateId) {
    let name = templates::with(|s| s.get(id).map(|t| t.name.clone())).unwrap_or_default();
    w.fh.change_hl(w, &format!("Follows the Highlight Template “{name}”"), |s, h| h.choose_template(s, id));
}

/// "Only this Log Space": an empty list of its own. One Undo step.
fn choose_none(w: Ws) {
    w.fh.change_hl(w, "Highlight Rules of this Log Space only", |_, h| {
        h.choose_none();
        true
    });
}

// ----- the rows under the title --------------------------------------------------------

/// Under the Highlights title: what a ● offers, the "template changed" line,
/// the differences, the name box of "Save as new template", and what the last paste skipped.
pub fn extras(w: Ws) -> View {
    let fh = w.fh;
    let info = computed(move || info(w));
    view()
        .child(dynamic(move || actions_row(w, info.get())))
        .child(dynamic(move || match info.get().notice {
            Some(n) => notice_row(w, n),
            None => view(),
        }))
        .child(dynamic(move || if fh.diff_open.get() { diff_panel(w) } else { view() }))
        .child(when(move || fh.save_open.get(), move || untracked(|| save_card(w))))
        .child(dynamic(move || {
            let n = fh.paste_note.get();
            if n.is_empty() {
                return view();
            }
            view().child(ui(n).pl(px(sp::XL)).pb(px(sp::XS)).text_size(px(font::CAP)).text_color(rgb(pal::WARN_TEXT.get())).test_id("hl-paste-note"))
        }))
}

fn caption(text: impl IntoReactive<SharedString>) -> Text {
    ui(text).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))
}

/// While the list left its Template (●) or its Template is gone: Back to template, Save to template, Save as new template.
fn actions_row(w: Ws, i: Info) -> View {
    if !i.edited && !i.gone {
        return view();
    }
    let mut row = view().flex_row().flex_wrap().items_center().gap(px(sp::XS)).px(px(sp::MD)).pt(px(sp::XS)).test_id("hl-template-actions");
    if i.edited {
        row = row.child(text_btn("Back to template", "hl-back", move || revert(w, "Went back to the template")));
        row = row.child(text_btn("Save to template", "hl-save-into", move || save_into(w)));
    }
    row = row.child(text_btn("Save as new template", "hl-save-new", move || open_save_box(w)));
    let mut col = view().child(row);
    if i.edited && i.followers > 0 {
        col = col.child(caption(format!("Save to template changes {} other {}", i.followers, if i.followers == 1 { "Log Space" } else { "Log Spaces" })).pl(px(sp::MD + sp::SM)).pt(px(sp::XXS)).test_id("hl-followers"));
    }
    col
}

/// "Back to template" and "Take template": the own list is dropped and the Template followed again. One Undo step.
fn revert(w: Ws, toast: &str) {
    w.fh.diff_open.set(false);
    w.fh.change_hl(w, toast, |s, h| h.revert(s));
}

/// "Template changed": See differences, Take template, Dismiss.
fn notice_row(w: Ws, n: TemplateChanged) -> View {
    let fh = w.fh;
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(sp::XS))
        .mx(px(sp::LG))
        .mt(px(sp::SM))
        .px(px(sp::MD))
        .py(px(sp::XS))
        .rounded(px(radius::MD))
        .bg(rgb(pal::tint(pal::ACCENT.get(), 0.12)))
        .test_id("hl-template-changed")
        .child(ui(format!("“{}” changed", n.name)).text_size(px(font::SM)).text_color(rgb(pal::FG.get())).mr(px(sp::SM)))
        .child(text_btn(move || SharedString::from(if fh.diff_open.get() { "Hide differences" } else { "See differences" }), "hl-diff", move || fh.diff_open.set(!fh.diff_open.get_untracked())))
        .child(text_btn("Take template", "hl-take-template", move || revert(w, "Took the template")))
        .child(text_btn("Dismiss", "hl-dismiss", move || dismiss(w)))
}

/// "Dismiss": the line is hidden until the Template changes again (kept across starts). Not an Undo step.
fn dismiss(w: Ws) {
    let view = w.shown.get_untracked();
    let Some(mut h) = w.highlights_of(view) else { return };
    if templates::with(|s| h.dismiss(s)) {
        w.fh.diff_open.set(false);
        let _ = w.set_highlights_of(view, h);
    }
}

// ----- See differences ------------------------------------------------------------------

/// The rules that differ between the own list and the Template it came from: those only the Template has ("Add"), those with another color or condition ("Take"), those only here.
fn diff_panel(w: Ws) -> View {
    let Some((h, _)) = tracked_state(w) else { return view() };
    let Some(d) = templates::with(|s| h.diff_from_template(s)) else { return view() };
    let mut panel = view().mx(px(sp::LG)).my(px(sp::SM)).py(px(sp::XS)).rounded(px(radius::MD)).border_1().border_color(rgb(pal::LINE.get())).test_id("hl-diff-panel");
    if d.is_empty() {
        return panel.child(caption("No differences").px(px(sp::MD)).py(px(sp::XS)));
    }
    let head = |t: &'static str| caption(t).pl(px(sp::MD)).pt(px(sp::SM));
    if !d.only_template.is_empty() {
        panel = panel.child(head("Only in the template"));
        for r in &d.only_template {
            panel = panel.child(diff_row(w, r, Some("Add"), None));
        }
    }
    if !d.changed.is_empty() {
        panel = panel.child(head("Different here"));
        for (own, tpl) in &d.changed {
            panel = panel.child(diff_row(w, tpl, Some("Take"), Some(own.text.clone())));
        }
    }
    if !d.only_own.is_empty() {
        panel = panel.child(head("Only in this Log Space"));
        for r in &d.only_own {
            panel = panel.child(diff_row(w, r, None, None));
        }
    }
    panel
}

/// A rule of the template in the differences, with its color; `button` takes it into this list.
/// `here` is what this Log Space has for it, in its tooltip.
fn diff_row(w: Ws, r: &HlRule, button: Option<&'static str>, here: Option<String>) -> View {
    let id = r.id;
    let mut row = view()
        .h(px(size::ROW_H))
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .px(px(sp::MD))
        .test_id(&format!("hl-diff-{id}"))
        .child(view().w(px(size::ICON_SM)).h(px(size::ICON_SM)).rounded(px(radius::SM)).flex_none().bg(rgb(r.color.to_rgb(pal::tone()))))
        .child(mono(r.text.clone()).flex_1().min_w(px(0.0)).truncate().text_color(rgb(pal::FG.get())));
    if let Some(h) = here {
        row = row.label(format!("Here: {h}"));
    }
    if let Some(label) = button {
        row = row.child(text_btn(label, format!("hl-take-{id}"), move || take_rule(w, id, label)));
    }
    row
}

/// "Add" / "Take": the Template's rule `id` goes into the own list (replacing the rule with its id, else at the end). One Undo step.
fn take_rule(w: Ws, id: u64, label: &str) {
    let toast = if label == "Add" { "Added a rule from the template" } else { "Took a rule from the template" };
    w.fh.change_hl(w, toast, |s, h| h.take_rule(s, id));
}

// ----- Save to template, Save as new template ---------------------------------------------

/// What an Undo of a change to the library puts back, with the Highlight state of the tab.
#[derive(Clone, PartialEq)]
pub enum TemplateUndo {
    /// "Save to template": the Template's rules as they were (written back with a newer `rev`, so another Log Space that dismissed the line stays right).
    Rules { id: TemplateId, rules: Vec<HlRule> },
    /// "Save as new template": the Template made (deleted again).
    Created { id: TemplateId },
}

/// "Save to template": the own list is written into the Template it came from, which is followed again; the Log Spaces that follow it change with it. One Undo step that also puts the Template back.
fn save_into(w: Ws) {
    let view = w.shown.get_untracked();
    let Some(before) = w.highlights_of(view) else { return };
    let Some((id, _)) = before.from() else { return };
    let Some((old, name)) = templates::with(|s| s.get(id).map(|t| (t.rules.clone(), t.name.clone()))) else { return };
    let mut h = before.clone();
    // The library is changed here (and tells the windows): not inside `with`.
    if templates::update(|s| h.save_into_template(s)).is_none() {
        return;
    }
    let space = w.user_space().unwrap_or(0);
    if w.set_highlights_of(view, h).is_err() {
        return;
    }
    w.fh.diff_open.set(false);
    w.did(format!("Saved the list into the template “{name}”"), Undo::TemplateHighlights { view, space, before: Box::new(before), template: TemplateUndo::Rules { id, rules: old } });
}

/// The Undo of Save to template / Save as new template: the library as it was, and the tab's Highlight state.
pub fn put_template_back(w: Ws, view: ViewId, space: u64, before: SpaceHighlights, template: TemplateUndo) {
    let mut before = before;
    match template {
        TemplateUndo::Rules { id, rules } => {
            if let Some(rev) = templates::update(|s| s.save_into(id, rules)) {
                // The list it came from is the Template as it is now (its old rules): no "changed" line.
                if let Source::Own { from: Some(f), .. } = &mut before.source {
                    if f.0 == id {
                        f.1 = rev;
                    }
                }
            }
        }
        TemplateUndo::Created { id } => {
            if let Some(d) = templates::update(|s| s.delete(id)) {
                forget_template(w, &d.template);
            }
        }
    }
    crate::agent_group::put_highlights_back(w, view, space, before);
}

/// The name box of "Save as new template…", with a name to start from: the Template's with a number ("Crash 2").
fn open_save_box(w: Ws) {
    let fh = w.fh;
    let view = w.shown.get_untracked();
    let Some(h) = w.highlights_of(view) else { return };
    let key = key_of_view(w, view);
    let name = templates::with(|s| match h.header(s).name {
        Some(n) => s.suggest_name(&key, &n),
        None if s.name_is_free(&key, "Template", None) => "Template".to_string(),
        None => s.suggest_name(&key, "Template"),
    });
    fh.save_name.set(name);
    fh.save_err.set(String::new());
    fh.save_open.set(true);
}

fn close_save_box(w: Ws) {
    w.fh.save_open.set(false);
    w.fh.save_err.set(String::new());
}

/// Enter in the name box: a new Template with the list in force (the switches are not written) under the format of the Log Space, followed from now on. A name taken or empty is said and the box stays.
fn commit_save(w: Ws) {
    let fh = w.fh;
    let view = w.shown.get_untracked();
    let Some(before) = w.highlights_of(view) else { return close_save_box(w) };
    let key = key_of_view(w, view);
    let name = fh.save_name.get_untracked();
    let mut h = before.clone();
    match templates::update(|s| h.save_as_new(s, &key, &name)) {
        Err(e) => fh.save_err.set(e.to_string()),
        Ok(id) => {
            let space = w.user_space().unwrap_or(0);
            if w.set_highlights_of(view, h).is_ok() {
                close_save_box(w);
                w.did(format!("Saved the list as the template “{}”", name.trim()), Undo::TemplateHighlights { view, space, before: Box::new(before), template: TemplateUndo::Created { id } });
            }
        }
    }
}

fn save_card(w: Ws) -> View {
    let fh = w.fh;
    view()
        .mx(px(sp::LG))
        .my(px(sp::MD))
        .p(px(sp::MD))
        .gap(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("hl-save-card")
        .child(caption("Save as a new Highlight Template"))
        .child(
            input()
                .h(px(size::BTN))
                .px(px(sp::SM))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(move || rgb(if fh.save_err.get().is_empty() { pal::LINE.get() } else { pal::ERROR.get() }))
                .font_family(SANS)
                .text_size(px(font::SM))
                .label("The name of the new Highlight Template")
                .value(fh.save_name)
                .auto_focus(true)
                .select_text_on_focus(true)
                .on_change(move |s: &str| {
                    fh.save_name.set(s.to_string());
                    fh.save_err.set(String::new());
                })
                .submit_behavior(nsh_core::SubmitBehavior::Submit)
                .on_submit(move |_: &str| commit_save(w))
                .on_key_press(move |k: &str| {
                    if k == "Escape" {
                        close_save_box(w);
                    }
                })
                .test_id("hl-save-name"),
        )
        .child(dynamic(move || {
            let e = fh.save_err.get();
            if e.is_empty() {
                return view();
            }
            view().child(ui(e).text_size(px(font::CAP)).text_color(rgb(pal::ERROR.get())).test_id("hl-save-error"))
        }))
        .child(view().flex_row().items_center().child(spacer()).child(text_btn("Cancel", "hl-save-cancel", move || close_save_box(w))).child(text_btn("Save", "hl-save-ok", move || commit_save(w))))
}

// ----- a Template deleted --------------------------------------------------------------------

/// Template `t` is gone from the library: every Log Space that followed it keeps its rules as its own list (its title says the Template was deleted), and so do the Agent Tabs. The ids of the Log Spaces that followed it.
pub fn forget_template(w: Ws, t: &Template) -> Vec<u64> {
    let mut followers = Vec::new();
    if w.spaces.with_untracked(|v| v.iter().any(|e| e.highlights.following_id() == Some(t.id))) {
        w.spaces.update(|v| {
            for e in v.iter_mut() {
                if e.highlights.on_template_deleted(t) {
                    followers.push(e.id);
                }
            }
        });
        crate::saved::schedule_save(w);
    }
    w.agent_templates_changed(Some(t));
    followers
}

/// Deletes Highlight Template `id` (Settings ▸ Log Formats): the Log Spaces and Agent Tabs that followed it keep its rules as their own lists, and the status bar says so with an Undo that gives the Template back and has them follow it again. Whether there was such a Template.
pub fn delete_template(w: Ws, id: TemplateId) -> bool {
    let Some(d) = templates::update(|s| s.delete(id)) else { return false };
    let followers = forget_template(w, &d.template);
    let name = d.template.name.clone();
    w.did(format!("Deleted the Highlight Template “{name}”"), Undo::TemplateDeleted { deleted: Box::new(d), followers });
    true
}

/// The Undo of [`delete_template`].
pub fn put_deleted_template_back(w: Ws, d: DeletedTemplate, followers: Vec<u64>) {
    let t = d.template.clone();
    templates::update(|s| s.restore(d));
    if !followers.is_empty() {
        w.spaces.update(|v| {
            for e in v.iter_mut().filter(|e| followers.contains(&e.id)) {
                let back = matches!(&e.highlights.source, Source::Own { rules, from: Some((tid, _)) } if *tid == t.id && same_list(rules, &t.rules));
                if back {
                    e.highlights.source = Source::Following { template: t.id };
                }
            }
        });
        crate::saved::schedule_save(w);
    }
    w.agent_templates_changed(None);
}

// ----- Copy and Paste ----------------------------------------------------------------------------

/// "Copy" (rule `only`) or "Copy all": the rules in force, one a line, on the clipboard (no switches).
pub fn copy_rules(w: Ws, only: Option<u64>) {
    let Some(h) = w.highlights_of(w.shown.get_untracked()) else { return };
    let mut rules = templates::with(|s| h.rules(s));
    if let Some(id) = only {
        rules.retain(|r| r.id == id);
    }
    if rules.is_empty() {
        return;
    }
    let _ = set_clipboard_text(to_clipboard_text(&rules));
    w.say(format!("Copied {}", plural(rules.len(), "Highlight Rule")));
}

/// "Paste" (the rules join the end of the list; a condition already there takes the pasted color) or "Paste and replace all". Lines that cannot be read are skipped and counted under the title. One Undo step, and an edit away from the Template.
pub fn paste(w: Ws, replace: bool) {
    let fh = w.fh;
    let text = clipboard_text();
    spawn(async move {
        let text = text.await;
        let cols = fh.columns.get_untracked();
        let pasted = from_clipboard_text(&text, &cols, pal::tone(), &mut || templates::next_rule_id());
        let skipped = pasted.skipped;
        let note = if skipped > 0 { format!("{} skipped", plural(skipped, "line")) } else { String::new() };
        if pasted.rules.is_empty() {
            fh.paste_note.set(note);
            w.say(if skipped > 0 { "Nothing to paste: no line was a Highlight Rule".to_string() } else { "Nothing to paste".to_string() });
            return;
        }
        let rules = pasted.rules;
        let toast = if replace { "Replaced the Highlight Rules with the pasted ones" } else { "Pasted Highlight Rules" };
        fh.change_hl(w, toast, |s, h| h.paste(s, rules, replace));
        fh.paste_note.set(note);
    });
}

fn section_items(w: Ws) -> Vec<MenuItem> {
    let empty = w.highlights_of(w.shown.get_untracked()).is_none_or(|h| templates::with(|s| h.rules(s).is_empty()));
    vec![
        MenuItem::new("Copy all").disabled(empty).on_select(move || copy_rules(w, None)),
        MenuItem::new("Paste").on_select(move || paste(w, false)),
        MenuItem::new("Paste and replace all").on_select(move || paste(w, true)),
    ]
}

/// The menu of the Highlights section (right click on its empty places): Copy all, Paste, Paste and replace all.
pub fn section_menu(w: Ws) {
    let _ = popup_menu(section_items(w));
}

/// The menu of rule `id` (right click on it): Copy, then the section's.
pub fn rule_menu(w: Ws, id: u64) {
    let mut items = vec![MenuItem::new("Copy").on_select(move || copy_rules(w, Some(id))), MenuItem::separator()];
    items.extend(section_items(w));
    let _ = popup_menu(items);
}
