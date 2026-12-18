//! The Add Device dialog: a card over the window in the style of the Open
//! picker, holding the Device Settings form (`settings::sections`) with
//! its own head ("Add Device") and foot (the reason a save failed, Cancel,
//! Add and Connect, Add). Nothing is written until Add: the draft is
//! `drafts[settings::ADDING]`, which is neither in the Devices list nor in
//! the files. Duplicate opens it filled from a Device.

use super::Adding;
use super::form_index::{INDEX_W, Nav};
use super::settings::{self, ADDING, Mode};
use crate::device::{Device, Kind, Store};
use crate::kit::*;
use crate::picker_ui::{DIALOG_RADIUS, DIALOG_TOP, DIALOG_W};
use crate::state::*;
use nsh_core::keymap::When;
use nsh_core::prelude::*;

/// The card keeps this share of the window's height (a long form scrolls inside it).
const DIALOG_H: f32 = 0.85; // token-ok: the dialog's own share of the window's height
/// The card is the picker's width for the form, and the section index's beside it.
const CARD_W: f32 = DIALOG_W + INDEX_W;
/// How long the new Device's row in the dock keeps its accent.
const FLASH_MS: u64 = 1500; // token-ok: the new row's accent lasts a moment

/// Opens the dialog with `seed` as the form: the empty SSH Device for Add Device, a copy of `from`
/// for Duplicate. Closes the Open picker and the Command Palette; opened while it is open, it stays as it is.
pub fn open(w: Ws, seed: Device, from: Option<String>) {
    if w.dev.adding.with_untracked(|a| a.is_some()) {
        return;
    }
    w.close_picker();
    crate::palette_ui::close(w);
    w.dev.form_error.set(None);
    w.dev.drafts.update(|m| {
        m.insert(ADDING.to_string(), seed.clone());
    });
    w.dev.adding.set(Some(Adding { seed, from }));
}

/// Add Device with nothing to start from: SSH, every field empty.
pub fn open_empty(w: Ws) {
    open(w, Device::new("", Kind::Ssh), None);
}

/// Closes the dialog and drops the draft.
fn close(w: Ws) {
    w.dev.route_menu.set(None);
    super::jump_new::close(w);
    w.dev.adding.set(None);
    w.dev.form_error.set(None);
    w.dev.drafts.update(|m| {
        m.remove(ADDING);
    });
}

/// Esc and Cancel: what was typed goes with the dialog.
pub fn cancel(w: Ws) {
    close(w);
}

/// Esc: the Jump Server menu, then the New Jump Server panel, while open, take it first.
fn escape(w: Ws) {
    if w.dev.route_menu.with_untracked(|m| m.is_some()) {
        w.dev.route_menu.set(None);
    } else if w.dev.jump_new.with_untracked(|j| j.is_some()) {
        super::jump_new::close(w);
    } else {
        cancel(w);
    }
}

/// Whether the form is not as it was opened.
fn changed(w: Ws) -> bool {
    let seed = w.dev.adding.with_untracked(|a| a.as_ref().map(|a| a.seed.clone()));
    seed != settings::draft(w, ADDING)
}

/// Add (Enter in a one-line field, ⌘/Ctrl+Enter): saves the Device. When it cannot be saved the
/// dialog stays and says why on its foot.
pub fn add(w: Ws) {
    save(w);
}

/// Add and Connect (⌘/Ctrl+Shift+Enter): saves as Add does, then connects as a double click on the row
/// does. A save that fails connects nothing; a connect that fails leaves the Device saved and says so in its tab.
pub fn add_and_connect(w: Ws) {
    if let Some(name) = save(w) {
        super::open(w, &name);
    }
}

/// The save both buttons share: the saved Device's final name (the default when none was typed), or
/// `None` with the reason on the dialog's foot.
fn save(w: Ws) -> Option<String> {
    let mut d = settings::draft(w, ADDING)?;
    // An empty Name takes the Device's default; one typed is never replaced.
    if d.name.trim().is_empty() {
        d.name = Store::load().default_name(&d);
    }
    if !settings::check(w, ADDING, &d) {
        return None;
    }
    let from = w.dev.adding.with_untracked(|a| a.as_ref().and_then(|a| a.from.clone()));
    match super::cmds::save_device_from(w, ADDING, &d, false, from.as_deref()) {
        Ok(()) => {
            close(w);
            // The dock's filter would hide the new row: it goes.
            let q = w.dev.q.get_untracked();
            if !q.is_empty() && !d.matches(&q) {
                w.dev.q.set(String::new());
            }
            let name = d.name.clone();
            w.dev.just_added.set(Some(name.clone()));
            let n = name.clone();
            // On the window's root: the dialog (whose button ran this) is gone by now, and its timers with it.
            w.root.run(|| {
                set_timeout(std::time::Duration::from_millis(FLASH_MS), move || {
                    if w.dev.just_added.with_untracked(|j| j.as_deref() == Some(n.as_str())) {
                        w.dev.just_added.set(None);
                    }
                })
            });
            w.say(format!("Added {name}"));
            Some(name)
        }
        Err(e) => {
            w.dev.form_error.set(Some(super::FormError { key: ADDING.to_string(), text: e, field: None }));
            None
        }
    }
}

/// The dialog's layer, mounted beside the Open picker's.
pub fn overlay(w: Ws) -> impl IntoElement {
    when(move || w.dev.adding.with(|a| a.is_some()), move || {
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| escape(w));
        on_key_with("mod+enter", always, move |_| add(w));
        on_key_with("mod+shift+enter", always, move |_| add_and_connect(w));
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(DIALOG_TOP))
            .test_id("add-dialog-overlay")
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(pal::BACKDROP_STRONG.get())).test_id("add-dialog-backdrop").on_press(move || {
                // A slip must not lose a form typed: only an untouched dialog closes on the backdrop.
                if !changed(w) {
                    cancel(w);
                }
            }))
            .child(card(w))
    })
}

/// The height of the fade over an edge of the card's body while more of it lies beyond.
const FADE_H: f32 = 20.0; // token-ok: the height of the body's edge fade

/// `content` in a scroll view that fills the space left, with a fade over its top and bottom edge
/// while there is more above or below: the foot's divider and the head's are not the only sign.
/// The fades take no clicks and hold no room.
fn faded_scroll(nav: &Nav, content: View) -> View {
    let (view_h, content_h, at) = (signal(0.0f32), signal(0.0f32), signal(0.0f32));
    let (seen, sized, filled) = (nav.clone(), nav.clone(), nav.clone());
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .relative()
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .test_id("add-dialog-body")
                .element_ref(&nav.scroller())
                .on_layout(move |b: &Bounds<Points>| {
                    view_h.set(b.size.height.0);
                    sized.viewport(b.size.height.0);
                })
                .on_scroll(move |e: &ScrollEvent| {
                    seen.scrolled(e);
                    at.set(e.offset.y.0);
                    view_h.set(e.size.height.0);
                    content_h.set(e.content_size.height.0);
                })
                .child(content.on_layout(move |b: &Bounds<Points>| {
                    content_h.set(b.size.height.0);
                    filled.content(b.size.height.0);
                })),
        )
        .child(fade(true, move || at.get() > 1.0))
        .child(fade(false, move || content_h.get() - view_h.get() - at.get() > 1.0))
}

/// One edge's fade: the card's ground, opaque at the edge and clear towards the body, shown while `shown`.
fn fade(top: bool, shown: impl Fn() -> bool + 'static) -> View {
    let ground = pal::BG.get();
    let v = view()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .h(px(FADE_H))
        .pointer_events(PointerEvents::None)
        .gradient_from(rgb(ground))
        .gradient_to(rgba(ground << 8))
        .opacity(move || if shown() { 1.0f32 } else { 0.0 });
    if top { v.top(px(0.0)).bg_linear_to_b() } else { v.bottom(px(0.0)).bg_linear_to_t() }
}

/// The card: head, the section index at the left of the form (it scrolls), foot.
fn card(w: Ws) -> View {
    let nav = Nav::new(0.0);
    view()
        .w(px(CARD_W))
        // A window narrower than the card (the index makes it wider than the picker) shrinks it.
        .max_w(percentage(0.9))
        // A height, not a max height: the form scrolls inside a card of known height, and its foot (Add)
        // stays in view. With only a max, the scroll's basis of 0 collapsed the form to nothing.
        .h(percentage(DIALOG_H))
        .rounded(px(DIALOG_RADIUS))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .overflow_hidden()
        .test_id("add-dialog")
        .child(
            view()
                .flex_none()
                .px(px(sp::SECTION))
                .py(px(sp::LG))
                .border_b(px(1.0))
                .border_color(rgb(pal::LINE.get()))
                .child(ui("Add Device").text_size(px(font::TITLE)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get()))),
        )
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(nav.index(w, ADDING))
                .child(faded_scroll(&nav, view().px(px(sp::SECTION)).pb(px(sp::SECTION)).child(settings::sections(w, ADDING.to_string(), Mode::Create, &nav)))),
        )
        .child(
            view()
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .px(px(sp::SECTION))
                .py(px(sp::LG))
                .border_t(px(1.0))
                .border_color(rgb(pal::LINE.get()))
                .child(view().flex_1().min_w(px(0.0)).child(settings::error_line(w, ADDING, "add-dialog-error")))
                .child(super::tab::button("Cancel", "add-dialog-cancel", false, move || cancel(w)))
                .child(super::tab::button("Add and Connect", "add-dialog-add-connect", false, move || add_and_connect(w)))
                .child(super::tab::button("Add", "add-dialog-add", true, move || add(w))),
        )
}
