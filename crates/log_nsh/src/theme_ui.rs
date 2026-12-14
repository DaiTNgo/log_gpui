//! The Theme in use, and how the user picks one: Settings › Appearance and
//! "Theme: Select" in the Command Palette, which opens a list of its own (a
//! field, the themes grouped Light then Dark, each with where it comes
//! from). Moving through that list shows each theme on the whole window;
//! Esc puts the one before back, Enter keeps the one picked.
//!
//! The themes are `log_core::zed_theme`'s: "log_nsh Light", the bundled Zed
//! themes, and the `.json` files of `themes/` in the config folder (read
//! again each time the list opens). The choice is the `theme` setting.
//!
//! nsh reads a color when it builds an element, so a new Theme builds the
//! window's content again ([`ThemeState::generation`]); this list and the
//! Command Palette stay out of that, so the field keeps the keys.

use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::Ctx;
use crate::kit::*;
use crate::state::*;
use serde_json::{Value, json};
use log_core::zed_theme::{Catalog, DEFAULT_THEME, ThemeSource};
use nsh_core::element::ElementRef;
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::path::PathBuf;
use std::sync::Arc;

use crate::palette_ui::{DIALOG_MAX_H, FIELD_BAR_H, LIST_H, OVERLAY_TOP};

/// The theme list's width.
const THEME_W: f32 = 480.0; // token-ok: the theme list's own width
/// Settings › Appearance: the Theme control's least width, and the notes' room above.
const CONTROL_MIN_W: f32 = 180.0; // token-ok: the Theme control's least width
const NOTES_TOP: f32 = 18.0; // token-ok: room between the rows and the notes

/// The Theme state: one field of `Ws`.
#[derive(Clone, Copy)]
pub struct ThemeState {
    /// Counts the Themes applied: what builds with colors reads it.
    pub generation: Signal<u64>,
    /// Every theme on offer, as last read.
    pub catalog: Signal<Arc<Catalog>>,
    /// The name of the theme shown now (a preview, or the chosen one).
    pub shown: Signal<String>,
    pub open: Signal<bool>,
    pub q: Signal<String>,
    pub sel: Signal<usize>,
    /// What shows when the list opened: Esc goes back to it.
    pub before: Signal<String>,
    pub field: ElementRef,
}

impl ThemeState {
    pub fn new() -> Self {
        ThemeState {
            generation: signal(0),
            catalog: signal(Arc::new(Catalog::default())),
            shown: signal(DEFAULT_THEME.to_string()),
            open: signal(false),
            q: signal(String::new()),
            sel: signal(0),
            before: signal(String::new()),
            field: element_ref(),
        }
    }
}

/// The user's themes: `.json` files in Zed's format.
pub fn user_dir() -> PathBuf {
    crate::picker::config_dir().join("themes")
}

fn reload(w: Ws) -> Arc<Catalog> {
    let c = Arc::new(Catalog::load(Some(&user_dir())));
    w.theme.catalog.set(c.clone());
    c
}

/// The theme the `theme` setting names.
pub fn chosen(w: Ws) -> String {
    w.set.prefs.with_untracked(|p| p.choice("theme"))
}

/// Shows theme `name` on every window; false (nothing changes) when there is none by that name.
fn show(w: Ws, name: &str) -> bool {
    let c = w.theme.catalog.get_untracked();
    let Some(t) = c.find(name) else { return false };
    if w.theme.shown.with_untracked(|s| s == name) && w.theme.generation.get_untracked() > 0 {
        return true;
    }
    pal::apply(&t.tokens);
    w.theme.shown.set(name.to_string());
    w.theme.generation.update(|g| *g += 1);
    true
}

/// At start: the chosen theme, or "log_nsh Light" and a word when it is gone
/// (the setting keeps its name, so it comes back with its file).
pub fn apply_at_start(w: Ws) {
    reload(w);
    let name = chosen(w);
    if !show(w, &name) {
        show(w, DEFAULT_THEME);
        // After the toasts of the start (the Log Spaces opening), so it is seen.
        set_timeout(std::time::Duration::from_millis(1200), move || w.say(gone_note(&name)));
    }
}

fn gone_note(name: &str) -> String {
    format!("Theme “{name}” not found — using {DEFAULT_THEME}.")
}

/// The `theme` setting changed (Settings, the list, ↺): show it.
pub fn chosen_changed(w: Ws, name: &str) {
    if w.theme.catalog.with_untracked(|c| c.find(name).is_none()) {
        reload(w);
    }
    if !show(w, name) {
        show(w, DEFAULT_THEME);
    }
}

/// Keeps `name` as the theme.
pub fn choose(w: Ws, name: &str) {
    crate::settings::set_value(w, "theme", name.to_string());
}

/// What "Theme: Select…" takes instead of its list.
pub const SELECT_ARGS: &[Arg] = &[Arg::required("name", ArgKind::Text, "The theme's name, as Settings > Appearance lists it (\"log_nsh Light\", a bundled Zed theme, or one of the themes folder).")];

/// Theme: Select…: keeps theme `name` (the `theme` setting) on every
/// window. Without it (a Shortcut, the Command Palette) the list opens on
/// the window; its Enter calls this again with the theme picked. A setting:
/// whatever the View.
pub fn select(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    let Some(name) = cx.text("name").map(str::trim) else {
        open(cx.window()?);
        return Ok(Value::Null);
    };
    // The themes folder may have a new file since the list was read.
    let c = if w.theme.catalog.with_untracked(|c| c.find(name).is_none()) { reload(w) } else { w.theme.catalog.get_untracked() };
    // Its name as the catalog writes it (any case typed).
    let Some(found) = c.find(name).map(|t| t.name.clone()).or_else(|| c.themes.iter().find(|t| t.name.eq_ignore_ascii_case(name)).map(|t| t.name.clone())) else {
        return Err(format!("there is no theme \"{name}\" (Settings > Appearance lists them)"));
    };
    choose(w, &found);
    Ok(json!({ "theme": found }))
}

// ----- the list ---------------------------------------------------------------

/// A row of the list: the theme's name, dark or not, and where it comes from.
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub name: String,
    pub dark: bool,
    pub from: String,
}

/// The themes whose name has every word of `q` (any case): light ones first, then dark.
pub fn items(c: &Catalog, q: &str) -> Vec<Item> {
    let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
    let mut out: Vec<Item> = c
        .themes
        .iter()
        .filter(|t| {
            let n = t.name.to_lowercase();
            words.iter().all(|wd| n.contains(wd))
        })
        .map(|t| Item {
            name: t.name.clone(),
            dark: t.dark,
            from: match &t.source {
                ThemeSource::BuiltIn => "Built in".to_string(),
                ThemeSource::File(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            },
        })
        .collect();
    out.sort_by_key(|i| i.dark);
    out
}

/// Opens the list on the theme in use.
pub fn open(w: Ws) {
    let t = w.theme;
    crate::palette_ui::close(w);
    let c = reload(w);
    let now = t.shown.get_untracked();
    t.before.set(now.clone());
    t.q.set(String::new());
    t.sel.set(items(&c, "").iter().position(|i| i.name == now).unwrap_or(0));
    t.open.set(true);
    set_timeout(std::time::Duration::from_millis(30), move || t.field.focus());
}

/// Closes the list: `keep` keeps the theme picked, else the one before shows again.
fn close(w: Ws, keep: bool) {
    let t = w.theme;
    if !t.open.get_untracked() {
        return;
    }
    t.open.set(false);
    if keep {
        let pick = t.catalog.with_untracked(|c| items(c, &t.q.get_untracked()).get(t.sel.get_untracked()).map(|i| i.name.clone()));
        if let Some(name) = pick {
            // The same run as "Theme: Select…" with the theme picked.
            if select(&Ctx::shown(w).with_args(json!({ "name": name }))).is_ok() {
                return;
            }
        }
    }
    show(w, &t.before.get_untracked());
}

/// Picks row `i` and shows its theme.
fn pick(w: Ws, i: usize) {
    let t = w.theme;
    t.sel.set(i);
    if let Some(name) = t.catalog.with_untracked(|c| items(c, &t.q.get_untracked()).get(i).map(|i| i.name.clone())) {
        show(w, &name);
    }
}

/// `tok` as it is now, again after each Theme (a preview included).
fn live(t: ThemeState, tok: &'static pal::Token) -> impl Fn() -> Rgba + 'static {
    move || {
        t.generation.get();
        rgb(tok.get())
    }
}

pub fn theme_overlay(w: Ws) -> impl IntoElement {
    let t = w.theme;
    when(move || t.open.get(), move || {
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| close(w, false));
        on_key_with("down", always, move |_| {
            let n = t.catalog.with(|c| items(c, &t.q.get_untracked()).len());
            if n > 0 {
                pick(w, (t.sel.get_untracked() + 1).min(n - 1));
            }
        });
        on_key_with("up", always, move |_| pick(w, t.sel.get_untracked().saturating_sub(1)));

        let list = dynamic(move || {
            let rows = t.catalog.with(|c| items(c, &t.q.get()));
            // The picked row is read by each row's own bindings, so an arrow key
            // does not make the whole list again.
            // Colors of the theme shown, as it changes under the list.
            t.generation.get();
            let mut v = view().p(px(sp::XS)).test_id("theme-list");
            if rows.is_empty() {
                return v.child(ui(format!("No theme matches “{}”.", t.q.get().trim())).p(px(sp::XL)).text_color(rgb(pal::FG2.get())).test_id("theme-none"));
            }
            let mut group = None;
            for (k, it) in rows.into_iter().enumerate() {
                if group != Some(it.dark) {
                    group = Some(it.dark);
                    v = v.child(view().pt(px(sp::MD)).pb(px(sp::TINY)).px(px(sp::LG)).child(ui(if it.dark { "DARK" } else { "LIGHT" }).text_size(px(font::CAP)).font_weight(weight::semibold()).text_color(rgb(pal::FAINT.get()))));
                }
                let on_row = move || t.sel.get() == k;
                let name = it.name.clone();
                let id = it.name.to_lowercase().replace(' ', "-");
                v = v.child(
                    view()
                        .h(px(size::FIELD_H))
                        .flex_none()
                        .flex_row()
                        .items_center()
                        .gap(px(sp::MD))
                        .px(px(sp::LG))
                        .rounded(px(radius::MD))
                        .cursor_pointer()
                        .bg(move || rgb(if on_row() { pal::ACCENT_ROW.get() } else { pal::BG.get() }))
                        .hover(move |s| s.bg(move || rgb(if on_row() { pal::ACCENT_ROW.get() } else { pal::HOVER.get() })))
                        .label(it.name.clone())
                        .test_id(&format!("theme-{id}"))
                        .on_press(move || {
                            choose(w, &name);
                            t.open.set(false);
                        })
                        .child(ui(it.name).flex_1().min_w(px(0.0)).truncate().text_size(px(font::LG)))
                        .child(ui(it.from).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
                );
            }
            v
        });
        let hint = |k: &'static str, s: &'static str| view().flex_row().gap(px(sp::XS)).child(mono(k).text_size(px(font::SM)).text_color(live(t, &pal::FAINT))).child(ui(s).text_size(px(font::SM)).text_color(live(t, &pal::FAINT)));
        let dialog = view()
            .w(px(THEME_W))
            .max_h(px(DIALOG_MAX_H))
            .rounded(px(radius::XL))
            .border_1()
            .border_color(live(t, &pal::SEP))
            .bg(live(t, &pal::BG))
            .overflow_hidden()
            .label("Select a theme")
            .test_id("theme-picker")
            .on_press(|| {})
            .child(
                view().h(px(FIELD_BAR_H)).flex_none().flex_row().items_center().px(px(sp::XL2)).border_b(px(1.0)).border_color(live(t, &pal::LINE_SOFT)).child(
                    input()
                        .flex_1()
                        .font_family(SANS)
                        .text_size(px(font::TITLE))
                        .placeholder("Select a theme…")
                        .label("Select a theme")
                        .value(t.q)
                        .on_change(move |s: &str| {
                            t.q.set(s.to_string());
                            pick(w, 0);
                        })
                        .on_submit(move |_: &str| close(w, true))
                        .element_ref(&t.field)
                        .test_id("theme-input"),
                ),
            )
            // One height whatever is typed: the foot and the bottom edge stay put (ticket 21).
            .child(scroll().flex_none().h(px(LIST_H)).test_id("theme-scroll").child(list))
            .child(
                view()
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap(px(sp::XL2))
                    .px(px(sp::XL))
                    .py(px(sp::SM))
                    .border_t(px(1.0))
                    .border_color(live(t, &pal::LINE_SOFT))
                    .child(hint("↑↓", "preview"))
                    .child(hint("↵", "use"))
                    .child(hint("Esc", "back")),
            );
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(OVERLAY_TOP))
            .test_id("theme-overlay")
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(move || { t.generation.get(); rgba(pal::BACKDROP.get()) }).on_press(move || close(w, false)))
            .child(dialog)
    })
}

// ----- Settings › Appearance ----------------------------------------------------

/// The Theme row's control: the theme's name; a press opens the list.
pub fn control(w: Ws) -> View {
    let s = w.set;
    row_btn()
        .h(px(size::ROW_H))
        .min_w(px(CONTROL_MIN_W))
        .gap(px(sp::MD))
        .px(px(sp::LG))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .label("Theme")
        .test_id("set-theme")
        .on_press(move || open(w))
        .child(ui(move || SharedString::from(s.prefs.with(|p| p.choice("theme")))).flex_1().text_size(px(font::MD)).test_id("set-theme-name"))
        .child(ui("▾").text_size(px(font::CAP)).text_color(rgb(pal::HINT.get())))
}

/// Under the rows of Appearance: where to put themes, and the files that could not be read.
pub fn notes(w: Ws) -> View {
    let c = w.theme.catalog.get();
    let mut v = view().pt(px(NOTES_TOP)).gap(px(sp::SM)).test_id("theme-notes");
    v = v.child(
        ui(format!("Add a theme: put a Zed theme file (.json) in {}. It shows the next time the list opens.", user_dir().display()))
            .whitespace_normal()
            .text_size(px(font::SM))
            .text_color(rgb(pal::HINT.get())),
    );
    let name = chosen(w);
    if c.find(&name).is_none() {
        v = v.child(ui(gone_note(&name)).whitespace_normal().text_size(px(font::SM)).text_color(rgb(pal::WARN_TEXT.get())).test_id("theme-gone"));
    }
    for (file, why) in &c.errors {
        v = v.child(ui(format!("{file} could not be read: {why}")).whitespace_normal().text_size(px(font::SM)).text_color(rgb(pal::ERROR.get())).test_id("theme-file-error"));
    }
    for (name, file) in &c.shadowed {
        v = v.child(ui(format!("“{name}” in {file} is hidden by the built-in theme of the same name.")).whitespace_normal().text_size(px(font::SM)).text_color(rgb(pal::WARN_TEXT.get())).test_id("theme-shadowed"));
    }
    v.child(ui("Bundled themes from Zed (One, Ayu, Gruvbox) are under the MIT license of their authors.").text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_puts_light_first_and_filters_by_words() {
        let c = Catalog::load(None);
        let all = items(&c, "");
        assert_eq!(all[0].name, DEFAULT_THEME);
        let first_dark = all.iter().position(|i| i.dark).unwrap();
        assert!(all[..first_dark].iter().all(|i| !i.dark) && all[first_dark..].iter().all(|i| i.dark));
        let hits: Vec<String> = items(&c, "GRUV dark").into_iter().map(|i| i.name).collect();
        assert_eq!(hits, ["Gruvbox Dark", "Gruvbox Dark Hard", "Gruvbox Dark Soft"]);
        assert!(items(&c, "nothing like this").is_empty());
        assert_eq!(all[0].from, "Built in");
    }
}
