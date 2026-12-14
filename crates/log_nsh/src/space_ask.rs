//! What the Log Spaces menu asks before it acts: a new name (Rename…, for a
//! Log Space or one of its files). A small card over the window: Enter does
//! it, Esc or a click outside cancels. (Remove Log Space asks nothing: it
//! says what it did, with Undo.)

use crate::actions::Target;
use crate::cmd_ctx::Ctx;
use crate::kit::*;
use crate::state::*;
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use serde_json::json;
use std::time::Duration;

/// Width of the card.
const CARD_W: f32 = 400.0; // token-ok: one-of-a-kind card width
/// The card's padding.
const CARD_PAD: f32 = 18.0; // token-ok: the card's own padding
/// Gap between the window top and the card (one-of-a-kind).
const BACKDROP_TOP: f32 = 120.0; // token-ok: card sits in the upper third

/// What is being asked.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    Rename(Target),
}

/// The Log Spaces menu's questions: one field of [`Ws`].
#[derive(Clone, Copy)]
pub struct SpaceAsk {
    pub ask: Signal<Option<Ask>>,
    /// The name typed (Rename…).
    pub text: Signal<String>,
    field: ElementRef,
}

impl Default for SpaceAsk {
    fn default() -> Self {
        Self::new()
    }
}

impl SpaceAsk {
    pub fn new() -> Self {
        SpaceAsk { ask: signal(None), text: signal(String::new()), field: element_ref() }
    }
}

/// The name a Rename… starts with: the Log Space's, or the file's.
fn current_name(w: Ws, t: Target) -> Option<String> {
    let id = match t {
        Target::Space(id) | Target::File(id, _) => id,
    };
    w.spaces.with_untracked(|v| {
        let e = v.iter().find(|e| e.id == id)?;
        match t {
            Target::Space(_) => Some(e.name.clone()),
            Target::File(_, i) => e.loaded.as_ref().map_or_else(|| e.names.get(i).cloned(), |sp| sp.files.get(i).map(|f| f.name.clone())),
        }
    })
}

/// Rename…: asks for the new name of `t`.
pub fn rename(w: Ws, t: Target) {
    let Some(name) = current_name(w, t) else { return };
    w.ask.text.set(name);
    w.ask.ask.set(Some(Ask::Rename(t)));
    let f = w.ask.field;
    set_timeout(Duration::from_millis(30), move || f.focus());
}

fn cancel(w: Ws) {
    w.ask.ask.set(None);
}

/// Does what is asked.
fn confirm(w: Ws) {
    let Some(a) = w.ask.ask.get_untracked() else { return };
    w.ask.ask.set(None);
    match a {
        Ask::Rename(t) => {
            let new = w.ask.text.get_untracked().trim().to_string();
            if new.is_empty() || Some(&new) == current_name(w, t).as_ref() {
                return;
            }
            // The same run as "Log Space: Rename…" with the name typed.
            let (space, file) = match t {
                Target::Space(id) => (id, None),
                Target::File(id, i) => (id, Some(i)),
            };
            let _ = crate::space_cmds::rename(&Ctx::shown(w).with_args(json!({ "space": space, "file": file, "name": new })));
        }
    }
}

pub fn overlay(w: Ws) -> impl IntoElement {
    let a = w.ask;
    when(move || a.ask.with(|x| x.is_some()), move || {
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| cancel(w));
        let ask = a.ask.get_untracked();
        let (title, body, go, danger): (String, Option<String>, &str, bool) = match &ask {
            Some(Ask::Rename(Target::Space(_))) => ("Rename Log Space".into(), None, "Rename", false),
            Some(Ask::Rename(Target::File(..))) => ("Rename file in this Log Space".into(), Some("Only its name here changes; the file on disk keeps its name.".into()), "Rename", false),
            None => (String::new(), None, "", false),
        };
        let renaming = matches!(ask, Some(Ask::Rename(_)));
        let mut card = dialog_surface(CARD_W)
            .p(px(CARD_PAD))
            .gap(px(sp::LG))
            .test_id("space-ask")
            .on_press(|| {})
            .child(ui(title).text_size(px(font::TITLE)).font_weight(weight::semibold()).text_color(rgb(pal::FG.get())));
        if let Some(b) = body {
            card = card.child(ui(b).text_size(px(font::MD)).text_color(rgb(pal::MUTED.get())));
        }
        if renaming {
            card = card.child(
                input()
                    .h(px(size::SMALL_BAR_H))
                    .px(px(sp::MD))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(pal::ACCENT_BORDER.get()))
                    .font_family(SANS)
                    .text_size(px(font::LG))
                    .label("New name")
                    .value(a.text)
                    .on_change(move |s: &str| a.text.set(s.to_string()))
                    .on_submit(move |_: &str| confirm(w))
                    .element_ref(&a.field)
                    .test_id("space-ask-input"),
            );
        }
        let go_btn = view()
            .h(px(size::ROW_H))
            .px(px(sp::XL))
            .items_center()
            .justify_center()
            .rounded(px(radius::MD))
            .bg(rgb(if danger { pal::ERROR.get() } else { pal::ACCENT.get() }))
            .cursor_pointer()
            .test_id("space-ask-go")
            .on_press(move || confirm(w))
            .child(ui(go).text_color(rgb(pal::BG.get())).font_weight(weight::medium()));
        card = card.child(
            view()
                .flex_row()
                .gap(px(sp::MD))
                .pt(px(sp::XS))
                .child(spacer())
                .child(crate::devices::tab::button("Cancel", "space-ask-cancel", false, move || cancel(w)))
                .child(go_btn),
        );
        if !renaming {
            on_key_with("enter", always, move |_| confirm(w));
        }
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(BACKDROP_TOP))
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(pal::BACKDROP.get())).test_id("space-ask-backdrop").on_press(move || cancel(w)))
            .child(card)
    })
}
