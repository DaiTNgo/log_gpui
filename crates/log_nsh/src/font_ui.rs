//! The Data Font's picker: Settings › Appearance › Data Font opens a list of
//! the font families installed on this computer, monospace ones first, with
//! a field that filters it. Enter or a press uses one; a name typed that the
//! list does not have can be used too (the text engine falls back along the
//! built-in stack when this computer has no such font). The list is read from
//! the system's font folders the first time it opens, off the UI thread.
//!
//! Built like the Theme picker (`theme_ui`): an overlay over the window, a
//! field, a list, the keys in a foot. It previews nothing while moving (every
//! row would build the windows again): the foot shows a sample line in the row
//! under the cursor instead.

use crate::kit::*;
use crate::palette_ui::{DIALOG_MAX_H, FIELD_BAR_H, LIST_H, OVERLAY_TOP};
use crate::prefs::DATA_FONT;
use crate::state::*;
use nsh_core::element::ElementRef;
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::sync::Arc;

/// The picker's width.
const FONT_W: f32 = 440.0; // token-ok: the font list's own width
/// Settings › Appearance: the control's least width.
const CONTROL_MIN_W: f32 = 180.0; // token-ok: the Data Font control's least width
/// A group's heading is about this tall (the list scrolls the row under the cursor to the middle).
const HEADING_H: f32 = 28.0; // token-ok: estimate of a group heading's height
/// The line the foot shows in the font under the cursor.
const SAMPLE: &str = "2026-12-18 10:05:13.002 ERROR timeout after 5000ms 0Oo 1lI";

/// One font family of this computer.
#[derive(Clone, PartialEq, Debug)]
pub struct Family {
    pub name: String,
    /// Every face of it is fixed-pitch (at least one is).
    pub mono: bool,
}

/// The picker's state: one field of `SettingsState`.
#[derive(Clone, Copy)]
pub struct FontState {
    pub open: Signal<bool>,
    pub q: Signal<String>,
    pub sel: Signal<usize>,
    /// The families of this computer; `None` until they are read.
    pub list: Signal<Option<Arc<Vec<Family>>>>,
    pub field: ElementRef,
    pub scroll: ElementRef,
}

impl FontState {
    pub fn new() -> Self {
        FontState { open: signal(false), q: signal(String::new()), sel: signal(0), list: signal(None), field: element_ref(), scroll: element_ref() }
    }
}

/// Reads the families of the system's font folders (slow: a blocking call), by name without a
/// leading dot (the system's own hidden faces), each once, in alphabetical order.
fn read_system() -> Vec<Family> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut by: std::collections::BTreeMap<String, Family> = std::collections::BTreeMap::new();
    for face in db.faces() {
        let Some((name, _)) = face.families.first() else { continue };
        if name.starts_with('.') || name.trim().is_empty() {
            continue;
        }
        let e = by.entry(name.to_lowercase()).or_insert_with(|| Family { name: name.clone(), mono: false });
        e.mono |= face.monospaced;
    }
    by.into_values().collect()
}

/// Which heading a row is under.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    /// The font the app brings.
    Default,
    Mono,
    Other,
    /// The text typed, when no family has that name.
    Typed,
}

/// A row of the list.
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub name: String,
    pub group: Group,
}

/// The rows for the query `q`: the built-in font, the monospace families, the others (those whose name
/// has every word of `q`, any case), and last "use what is typed" when no row is named so.
pub fn rows(list: &[Family], q: &str) -> Vec<Row> {
    let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
    let fits = |name: &str| {
        let n = name.to_lowercase();
        words.iter().all(|w| n.contains(w))
    };
    let built_in = data_font::BUILT_IN;
    let mut out = Vec::new();
    if fits(built_in) {
        out.push(Row { name: built_in.to_string(), group: Group::Default });
    }
    let others = list.iter().filter(|f| !f.name.eq_ignore_ascii_case(built_in) && fits(&f.name));
    let (mono, other): (Vec<&Family>, Vec<&Family>) = others.partition(|f| f.mono);
    out.extend(mono.into_iter().map(|f| Row { name: f.name.clone(), group: Group::Mono }));
    out.extend(other.into_iter().map(|f| Row { name: f.name.clone(), group: Group::Other }));
    let typed = q.trim();
    if !typed.is_empty() && !out.iter().any(|r| r.name.eq_ignore_ascii_case(typed)) {
        out.push(Row { name: typed.to_string(), group: Group::Typed });
    }
    out
}

fn rows_now(w: Ws) -> Vec<Row> {
    let f = w.set.font;
    let q = f.q.get_untracked();
    match f.list.get_untracked() {
        Some(l) => rows(&l, &q),
        None => rows(&[], &q),
    }
}

/// Opens the list on the font in use.
pub fn open(w: Ws) {
    let f = w.set.font;
    crate::palette_ui::close(w);
    f.q.set(String::new());
    f.sel.set(0);
    f.open.set(true);
    if f.list.get_untracked().is_none() {
        w.root.run(|| {
            spawn(async move {
                let found = blocking(read_system).await.unwrap_or_default();
                f.list.set(Some(Arc::new(found)));
                // The font in use, found once the list is whole.
                let now = w.set.prefs.with_untracked(|p| p.choice(DATA_FONT));
                if f.q.get_untracked().is_empty() {
                    if let Some(i) = rows_now(w).iter().position(|r| r.name.eq_ignore_ascii_case(&now)) {
                        move_to(f, w, i);
                    }
                }
            })
        });
    } else {
        let now = w.set.prefs.with_untracked(|p| p.choice(DATA_FONT));
        if let Some(i) = rows_now(w).iter().position(|r| r.name.eq_ignore_ascii_case(&now)) {
            f.sel.set(i);
        }
    }
    set_timeout(std::time::Duration::from_millis(30), move || f.field.focus());
}

fn close(w: Ws) {
    w.set.font.open.set(false);
}

/// Uses the font of row `i` and closes.
fn pick(w: Ws, i: usize) {
    if let Some(r) = rows_now(w).get(i) {
        crate::settings::set_value(w, DATA_FONT, r.name.clone());
    }
    close(w);
}

/// Puts the cursor on row `i` and scrolls it to the middle of the list.
fn move_to(f: FontState, w: Ws, i: usize) {
    f.sel.set(i);
    let rows = rows_now(w);
    let mut y = 0.0;
    let mut group = None;
    for (k, r) in rows.iter().enumerate().take(i + 1) {
        if group != Some(r.group) {
            group = Some(r.group);
            if r.group != Group::Default && r.group != Group::Typed {
                y += HEADING_H;
            }
        }
        if k < i {
            y += size::FIELD_H;
        }
    }
    f.scroll.scroll_to_offset(Points((y - LIST_H / 2.0).max(0.0)), false);
}

pub fn font_overlay(w: Ws) -> impl IntoElement {
    let f = w.set.font;
    when(move || f.open.get(), move || {
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| close(w));
        on_key_with("down", always, move |_| {
            let n = rows_now(w).len();
            if n > 0 {
                move_to(f, w, (f.sel.get_untracked() + 1).min(n - 1));
            }
        });
        on_key_with("up", always, move |_| move_to(f, w, f.sel.get_untracked().saturating_sub(1)));

        let list = dynamic(move || {
            let rows = match f.list.get() {
                Some(l) => rows(&l, &f.q.get()),
                None => rows(&[], &f.q.get()),
            };
            let mut v = view().p(px(sp::XS)).test_id("font-list");
            if f.list.with(|l| l.is_none()) {
                v = v.child(ui("Reading the fonts of this computer…").px(px(sp::XL)).py(px(sp::MD)).text_color(rgb(pal::MUTED.get())).test_id("font-loading"));
            }
            if rows.is_empty() {
                return v;
            }
            let mut group = None;
            for (k, r) in rows.into_iter().enumerate() {
                if group != Some(r.group) {
                    group = Some(r.group);
                    let head = match r.group {
                        Group::Default | Group::Typed => None,
                        Group::Mono => Some("MONOSPACE"),
                        Group::Other => Some("OTHER FONTS"),
                    };
                    if let Some(head) = head {
                        v = v.child(view().h(px(HEADING_H)).justify_end().pb(px(sp::TINY)).px(px(sp::LG)).child(ui(head).text_size(px(font::CAP)).font_weight(font::weight::semibold()).text_color(rgb(pal::FAINT.get()))));
                    }
                }
                let on_row = move || f.sel.get() == k;
                let id: String = r.name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
                let (label, tag) = match r.group {
                    Group::Default => (r.name.clone(), "built in"),
                    Group::Typed => (format!("Use “{}”", r.name), "typed"),
                    _ => (r.name.clone(), ""),
                };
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
                        .label(label.clone())
                        .test_id(&format!("font-{id}"))
                        .on_press(move || pick(w, k))
                        .child(ui(label).flex_1().min_w(px(0.0)).truncate().text_size(px(font::LG)))
                        .child(ui(tag).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
                );
            }
            v
        });
        let hint = |k: &'static str, s: &'static str| view().flex_row().gap(px(sp::XS)).child(mono(k).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))).child(ui(s).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
        // The line in the font under the cursor.
        let sample = text(SAMPLE)
            .font_family(move || {
                let name = rows_now_tracked(w).get(f.sel.get()).map(|r| r.name.clone()).unwrap_or_default();
                // Behind it the built-in stack, as the app would draw it.
                SharedString::from(if name.is_empty() { MONO.to_string() } else { format!("{name}, {MONO}") })
            })
            .text_size(px(font::MONO))
            .whitespace_nowrap()
            .truncate()
            .text_color(rgb(pal::FG2.get()))
            .test_id("font-sample");
        let dialog = view()
            .w(px(FONT_W))
            .max_h(px(DIALOG_MAX_H))
            .rounded(px(radius::XL))
            .border_1()
            .border_color(rgb(pal::SEP.get()))
            .bg(rgb(pal::BG.get()))
            .overflow_hidden()
            .label("Select a font")
            .test_id("font-picker")
            .on_press(|| {})
            .child(
                view().h(px(FIELD_BAR_H)).flex_none().flex_row().items_center().px(px(sp::XL2)).border_b(px(1.0)).border_color(rgb(pal::LINE_SOFT.get())).child(
                    input()
                        .flex_1()
                        .font_family(SANS)
                        .text_size(px(font::TITLE))
                        .placeholder("Search or type a font name…")
                        .label("Select a font")
                        .value(f.q)
                        .on_change(move |s: &str| {
                            f.q.set(s.to_string());
                            move_to(f, w, 0);
                        })
                        .on_submit(move |_: &str| pick(w, f.sel.get_untracked()))
                        .element_ref(&f.field)
                        .test_id("font-input"),
                ),
            )
            // One height whatever is typed: the foot and the bottom edge stay put.
            .child(scroll().flex_none().h(px(LIST_H)).element_ref(&f.scroll).test_id("font-scroll").child(list))
            .child(view().flex_none().px(px(sp::XL)).py(px(sp::SM)).border_t(px(1.0)).border_color(rgb(pal::LINE_SOFT.get())).child(sample))
            .child(
                view()
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap(px(sp::XL2))
                    .px(px(sp::XL))
                    .py(px(sp::SM))
                    .border_t(px(1.0))
                    .border_color(rgb(pal::LINE_SOFT.get()))
                    .child(hint("↑↓", "move"))
                    .child(hint("↵", "use"))
                    .child(hint("Esc", "close")),
            );
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(OVERLAY_TOP))
            .test_id("font-overlay")
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(pal::BACKDROP.get())).on_press(move || close(w)))
            .child(dialog)
    })
}

/// [`rows_now`], reading the query and the list so the caller follows them.
fn rows_now_tracked(w: Ws) -> Vec<Row> {
    let f = w.set.font;
    let q = f.q.get();
    match f.list.get() {
        Some(l) => rows(&l, &q),
        None => rows(&[], &q),
    }
}

/// Settings › Appearance: the Data Font's row control: the family in use, opening the list.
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
        .label("Data Font")
        .test_id("set-dataFont")
        .on_press(move || open(w))
        .child(ui(move || SharedString::from(s.prefs.with(|p| p.choice(DATA_FONT)))).flex_1().text_size(px(font::MD)).test_id("set-dataFont-name"))
        .child(ui("▾").text_size(px(font::CAP)).text_color(rgb(pal::HINT.get())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fam(name: &str, mono: bool) -> Family {
        Family { name: name.into(), mono }
    }

    fn list() -> Vec<Family> {
        vec![fam("Arial", false), fam("Consolas", true), fam("IBM Plex Mono", true), fam("JetBrains Mono", true), fam("Verdana", false)]
    }

    /// Reads this computer's font folders: a desktop has families, each once and none hidden.
    #[test]
    fn the_system_fonts_are_read_each_family_once() {
        let all = read_system();
        eprintln!("{} families, {} monospace", all.len(), all.iter().filter(|f| f.mono).count());
        let mut names: Vec<String> = all.iter().map(|f| f.name.to_lowercase()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
        assert!(all.iter().all(|f| !f.name.starts_with('.')));
        if cfg!(any(target_os = "macos", target_os = "windows")) {
            assert!(all.len() > 10 && all.iter().any(|f| f.mono));
        }
    }

    #[test]
    fn the_built_in_font_comes_first_then_monospace_then_the_others() {
        let r = rows(&list(), "");
        let names: Vec<&str> = r.iter().map(|r| r.name.as_str()).collect();
        // The built-in one once, though the computer has it too.
        assert_eq!(names, ["IBM Plex Mono", "Consolas", "JetBrains Mono", "Arial", "Verdana"]);
        assert_eq!(r[0].group, Group::Default);
        assert_eq!(r[1].group, Group::Mono);
        assert_eq!(r[3].group, Group::Other);
    }

    #[test]
    fn a_query_keeps_the_names_with_every_word_and_offers_what_is_typed_when_none_is_so_named() {
        let r = rows(&list(), "mono jet");
        assert_eq!(r.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["JetBrains Mono", "mono jet"]);
        assert_eq!(r.last().unwrap().group, Group::Typed);
        // An exact name (any case) needs no extra row.
        let r = rows(&list(), "consolas");
        assert_eq!(r.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Consolas"]);
        // Before the list is read, only the built-in font and what is typed.
        assert_eq!(rows(&[], "").len(), 1);
        assert_eq!(rows(&[], "Fira Code").iter().map(|r| r.group).collect::<Vec<_>>(), [Group::Typed]);
    }
}
