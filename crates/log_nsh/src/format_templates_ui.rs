//! Settings ▸ Log Formats, the Highlight Templates of each entry (openspec
//! change `per-space-highlight-templates`, section 6; ADR-0030).
//!
//! Every Log Format, and the Auto-detect entry that only holds Templates, has
//! a "Highlight Templates" section: each Template with its name, ★ when it is
//! the format's default, how many rules it has and how many Log Spaces follow
//! it, and (opened) its rules to read. A Template is renamed (a name another
//! Template of the format has is refused, with why), made or unmade the ★,
//! and deleted with an Undo; its rules are never changed here, only from a
//! Log Space ("Save to template"). The full name "Highlight Templates" is
//! used on this page so it is not taken for the ready-made Log Format
//! templates of the Log Format editor.
//!
//! Deleting goes through [`crate::hl_ui::delete_template`] (the Log Spaces and
//! Agent Tabs that followed the Template keep its rules as their own lists, and
//! the status bar says so with an Undo that gives it back, `Undo::TemplateDeleted`).
//!
//! Entry points for others: [`open_templates_of`] (Settings ▸ Log Formats with
//! a format's entry first), [`follower_counts`].

use crate::formats;
use crate::hl_template::{FormatKey, Template, TemplateId};
use crate::hl_template_store as store;
use crate::kit::*;
use crate::prefs::SetPage;
use crate::state::*;
use nsh_core::element::{ElementRef, input};
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::collections::BTreeMap;
use std::time::Duration;

/// The width the rules of an opened Template are indented by (under its name).
const RULES_INDENT: f32 = size::ICON + sp::MD;

/// What the page keeps while it is open: one field of `SettingsState`.
#[derive(Clone, Copy)]
pub struct TemplatesState {
    /// The format whose entry was asked for ([`open_templates_of`]): listed first, with a ground.
    pub focus: Signal<Option<FormatKey>>,
    /// The Templates shown opened (their rules read).
    pub open: Signal<Vec<TemplateId>>,
    /// The Template being renamed, and what is typed for its name.
    pub renaming: Signal<Option<TemplateId>>,
    pub name: Signal<String>,
    /// Why the last rename did not happen ("" when it did).
    pub err: Signal<String>,
    /// Bumped at every change made from this page, so the sections read the store again.
    pub tick: Signal<u64>,
    pub field: ElementRef,
}

impl TemplatesState {
    pub fn new() -> Self {
        TemplatesState {
            focus: signal(None),
            open: signal(Vec::new()),
            renaming: signal(None),
            name: signal(String::new()),
            err: signal(String::new()),
            tick: signal(0),
            field: element_ref(),
        }
    }

    /// The sections read the library again (after a change made outside this page, or by it).
    pub fn refresh(self) {
        self.tick.update(|n| *n += 1);
    }
}

impl Default for TemplatesState {
    fn default() -> Self {
        Self::new()
    }
}

// ─── Followers ───────────────────────────────────────────────────────────────

/// How many Log Spaces follow each Template now (those with a list of their own are not counted).
pub fn follower_counts(w: Ws) -> BTreeMap<TemplateId, usize> {
    w.spaces.with(|v| {
        let mut m = BTreeMap::new();
        for e in v {
            if let Some(id) = e.highlights.following_id() {
                *m.entry(id).or_insert(0) += 1;
            }
        }
        m
    })
}

// ─── Entry point ─────────────────────────────────────────────────────────────

/// Shows Settings ▸ Log Formats with the entry of `key` first and marked (for "Quản lý mẫu của ‹format›…" in a Log Space's Highlights).
pub fn open_templates_of(w: Ws, key: FormatKey) {
    w.set.tpl.focus.set(Some(key));
    crate::settings::open(w, SetPage::Formats);
}

// ─── Changing a Template from the page ───────────────────────────────────────

fn begin_rename(w: Ws, t: &Template) {
    let s = w.set.tpl;
    s.name.set(t.name.clone());
    s.err.set(String::new());
    s.renaming.set(Some(t.id));
    let field = s.field;
    set_timeout(Duration::from_millis(30), move || field.focus());
}

fn cancel_rename(w: Ws) {
    let s = w.set.tpl;
    s.renaming.set(None);
    s.err.set(String::new());
}

/// Enter or Save: the typed name is kept; a blank one or one another Template of the format has is refused, with why, and the field stays.
fn commit_rename(w: Ws) {
    let s = w.set.tpl;
    let Some(id) = s.renaming.get_untracked() else { return };
    let typed = s.name.get_untracked();
    let same = store::with(|st| st.get(id).is_some_and(|t| t.name == typed.trim()));
    if same {
        cancel_rename(w);
        return;
    }
    match store::update(|st| st.rename(id, &typed)) {
        Ok(()) => {
            cancel_rename(w);
            s.refresh();
        }
        Err(e) => s.err.set(e.to_string()),
    }
}

fn set_default(w: Ws, key: &FormatKey, t: &Template, on: bool, format_name: &str) {
    if on {
        store::update(|st| st.set_default(t.id));
        w.say(format!("“{}” is now the default Highlight Template of {format_name}: a Log Space opened next follows it", t.name));
    } else {
        store::update(|st| st.clear_default(key));
        w.say(format!("{format_name} has no default Highlight Template now: a Log Space opened next starts with an empty list"));
    }
    w.set.tpl.refresh();
}

// ─── The page ────────────────────────────────────────────────────────────────

fn small_btn(label: &'static str, id: String, color: u32, press: impl Fn() + 'static) -> View {
    pressable().px(px(sp::SM)).py(px(sp::XXS)).rounded(px(radius::MD)).test_id(&id).on_press(press).child(ui(label).text_size(px(font::SM)).text_color(rgb(color)))
}

/// One entry of the Log Formats page: `head` (its name, tag, text and Edit…) with its Highlight Templates under it.
pub(crate) fn entry(w: Ws, key: FormatKey, name: String, head: View) -> View {
    let focused = {
        let key = key.clone();
        move || w.set.tpl.focus.with(|f| f.as_ref() == Some(&key))
    };
    view()
        .py(px(sp::XL))
        .px(px(sp::MD))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .rounded(px(radius::MD))
        .bg(move || soft_ground(focused()))
        .test_id(&format!("format-entry-{}", key.as_str()))
        .child(head)
        .child(section(w, key, name))
}

/// The "Highlight Templates" section of the entry `key` (called `format_name` in sentences).
fn section(w: Ws, key: FormatKey, format_name: String) -> View {
    let counts = computed(move || follower_counts(w));
    let s = w.set.tpl;
    view().mt(px(sp::XL)).test_id(&format!("templates-{}", key.as_str())).child(dynamic(move || {
        s.tick.get();
        // Every change to the library (here, from a Log Space's Highlights, an Undo) goes up this one.
        let _ = w.groups.templates.get();
        let counts = counts.get();
        let (list, default) = store::with(|st| (st.templates(&key).to_vec(), st.default_id(&key)));
        let mut col = view().gap(px(sp::XXS)).child(
            view()
                .flex_row()
                .items_baseline()
                .gap(px(sp::MD))
                .mb(px(sp::SM))
                .child(cap("Highlight Templates"))
                .child(ui(if list.is_empty() { "none".to_string() } else { plural(list.len(), "template") }).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
        );
        if list.is_empty() {
            return col.child(
                ui("No Highlight Templates yet. To make one, open a Log Space that reads with this format, change its Highlights and choose “Save as new template…” in the Highlights section.")
                    .whitespace_normal()
                    .text_size(px(font::SM))
                    .text_color(rgb(pal::HINT.get()))
                    .test_id(&format!("templates-none-{}", key.as_str())),
            );
        }
        for t in &list {
            col = col.child(template_row(w, &key, &format_name, t, default == Some(t.id), counts.get(&t.id).copied().unwrap_or(0)));
        }
        col.child(
            ui("Rules change only from a Log Space: edit its Highlights, then choose “Save to template”. A rule cannot be added, edited, recolored, reordered or removed here.")
                .whitespace_normal()
                .mt(px(sp::MD))
                .text_size(px(font::SM))
                .text_color(rgb(pal::FAINT.get()))
                .test_id(&format!("templates-note-{}", key.as_str())),
        )
    }))
}

fn template_row(w: Ws, key: &FormatKey, format_name: &str, t: &Template, is_default: bool, followers: usize) -> View {
    let s = w.set.tpl;
    let id = t.id;
    let is_open = move || s.open.with(|v| v.contains(&id));
    let toggle = move || {
        s.open.update(|v| {
            if let Some(i) = v.iter().position(|x| *x == id) {
                v.remove(i);
            } else {
                v.push(id);
            }
        })
    };
    let summary = format!(
        "{} · {}",
        plural(t.rules.len(), "rule"),
        match followers {
            0 => "no Log Space following".to_string(),
            n => format!("{} following", plural(n, "Log Space")),
        }
    );
    let name = t.name.clone();
    let name_part = {
        let name = name.clone();
        dynamic(move || {
            if s.renaming.get() == Some(id) {
                input()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(size::ROW_H))
                    .px(px(sp::MD))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(pal::ACCENT_BORDER.get()))
                    .font_family(SANS)
                    .text_size(px(font::MD))
                    .label("Highlight Template name")
                    .value(s.name)
                    .on_change(move |t: &str| s.name.set(t.to_string()))
                    .on_submit(move |_: &str| commit_rename(w))
                    .element_ref(&s.field)
                    .test_id(&format!("tpl-name-input-{id}"))
                    .into_element()
            } else {
                let mut line = row_btn().gap(px(sp::MD)).min_w(px(0.0)).child(ui(name.clone()).font_weight(weight::medium()).test_id(&format!("tpl-name-{id}")));
                if is_default {
                    line = line.child(chip("★ default", pal::OK_TEXT.get(), pal::OK_SOFT.get()).test_id(&format!("tpl-star-chip-{id}")));
                }
                line.on_press(toggle).into_element()
            }
        })
    };
    let buttons = {
        let (t, key, format_name) = (t.clone(), key.clone(), format_name.to_string());
        dynamic(move || {
            let mut row = view().flex_row().items_center().gap(px(sp::XS));
            if s.renaming.get() == Some(id) {
                row = row
                    .child(small_btn("Save", format!("tpl-rename-save-{id}"), pal::ACCENT.get(), move || commit_rename(w)))
                    .child(small_btn("Cancel", format!("tpl-rename-cancel-{id}"), pal::MUTED.get(), move || cancel_rename(w)));
            } else {
                let (t1, t2, k, f) = (t.clone(), t.clone(), key.clone(), format_name.clone());
                row = row
                    .child(small_btn("Rename", format!("tpl-rename-{id}"), pal::ACCENT.get(), move || begin_rename(w, &t1)))
                    .child(small_btn(if is_default { "Remove ★" } else { "Make ★ default" }, format!("tpl-star-{id}"), pal::ACCENT.get(), move || set_default(w, &k, &t2, !is_default, &f)))
                    .child(small_btn("Delete", format!("tpl-delete-{id}"), pal::ERROR.get(), move || {
                        // The Log Spaces that follow it keep its rules as their own; the status bar offers Undo.
                        crate::hl_ui::delete_template(w, id);
                        w.set.tpl.refresh();
                    }));
            }
            row
        })
    };
    let rules = {
        let rules = t.rules.clone();
        dynamic(move || {
            if !is_open() {
                return view();
            }
            let mut list = view().pl(px(RULES_INDENT)).pt(px(sp::XS)).pb(px(sp::SM)).gap(px(sp::XXS)).test_id(&format!("tpl-rules-{id}"));
            if rules.is_empty() {
                return list.child(ui("No rules.").text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
            }
            for r in &rules {
                list = list.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(sp::MD))
                        .child(dot(r.color.to_rgb(pal::tone()), size::DOT))
                        .child(mono(r.text.clone()).truncate().min_w(px(0.0)).text_size(px(font::MONO))),
                );
            }
            list
        })
    };
    let err = dynamic(move || {
        let why = s.err.get();
        if s.renaming.get() == Some(id) && !why.is_empty() {
            view().pl(px(RULES_INDENT)).child(ui(why).whitespace_normal().text_size(px(font::SM)).text_color(rgb(pal::ERROR.get())).test_id("tpl-error"))
        } else {
            view()
        }
    });
    view()
        .py(px(sp::XXS))
        .test_id(&format!("tpl-{id}"))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .min_h(px(size::ROW_H))
                .child(
                    box_btn(size::ICON, size::ROW_H, radius::SM)
                        .label("Show the rules")
                        .test_id(&format!("tpl-open-{id}"))
                        .on_press(toggle)
                        .child(dynamic(move || icon(if is_open() { ic::CHEV_DOWN } else { ic::CHEV_RIGHT }, size::ICON_SM).text_color(rgb(pal::MUTED.get())))),
                )
                .child(view().flex_row().items_center().flex_1().min_w(px(0.0)).child(name_part))
                .child(ui(summary).text_size(px(font::SM)).text_color(rgb(pal::HINT.get())).test_id(&format!("tpl-summary-{id}")))
                .child(buttons),
        )
        .child(err)
        .child(rules)
}

/// The text of the Auto-detect entry and of an entry whose format is gone, as `(name, tag, help)`.
pub(crate) fn auto_detect_text() -> (&'static str, &'static str, &'static str) {
    ("Auto-detect", "not editable", "Lines of files that no Log Format reads. It has no template of its own: it only holds Highlight Templates.")
}

/// The entry's name in sentences: a Log Format's, or Auto-detect.
pub(crate) fn name_of(key: &FormatKey) -> String {
    match key {
        FormatKey::AutoDetect => auto_detect_text().0.to_string(),
        FormatKey::Format(id) => formats::library().into_iter().find(|f| f.id == *id).map(|f| f.name).unwrap_or_else(|| id.clone()),
    }
}

/// Formats that have Highlight Templates but are not in the library (a deleted Log Format): their Templates stay, to be found and removed.
pub(crate) fn orphan_keys() -> Vec<FormatKey> {
    let lib = formats::library();
    store::with(|s| s.keys()).into_iter().filter(|k| matches!(k, FormatKey::Format(id) if !lib.iter().any(|f| f.id == *id))).collect()
}

/// Escape leaves a rename; installed once with the page (does nothing while no rename is open).
pub(crate) fn escape_cancels(w: Ws) {
    let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
    on_key_with("escape", always, move |_| {
        if w.set.tpl.renaming.get_untracked().is_some() {
            cancel_rename(w);
        }
    });
}
