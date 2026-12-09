//! What the Log Spaces menu asks before it acts: a new name (Rename…, for a
//! Log Space or one of its files), or whether to remove a whole Log Space
//! (Remove Log Space… asks first; the files stay where they are). A small
//! card over the window: Enter does it, Esc or a click outside cancels.

use crate::actions::Target;
use crate::kit::*;
use crate::state::*;
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::time::Duration;

/// What is being asked.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    Rename(Target),
    Remove(u64),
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
        let sp = v.iter().find(|s| s.id == id)?;
        match t {
            Target::Space(_) => Some(sp.space.name.clone()),
            Target::File(_, i) => sp.space.files.get(i).map(|f| f.name.clone()),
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

/// Remove Log Space…: asks first.
pub fn remove(w: Ws, id: u64) {
    w.ask.ask.set(Some(Ask::Remove(id)));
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
            w.rename(t, new);
        }
        Ask::Remove(id) => {
            let name = w.spaces.with_untracked(|v| v.iter().find(|s| s.id == id).map(|s| s.space.name.clone())).unwrap_or_default();
            w.close_space(id);
            w.say(format!("Removed the Log Space {name} — the files stay where they are"));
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
            Some(Ask::Remove(id)) => {
                let (name, n) = w.spaces.with_untracked(|v| v.iter().find(|s| s.id == *id).map(|s| (s.space.name.clone(), s.space.files.len()))).unwrap_or_default();
                (
                    format!("Remove the Log Space {name}?"),
                    Some(if n == 1 {
                        "Its file stays where it is; only the Log Space, its Bookmarks and Filters go.".to_string()
                    } else {
                        format!("Its {n} files stay where they are; only the Log Space, its Bookmarks and Filters go.")
                    }),
                    "Remove",
                    true,
                )
            }
            None => (String::new(), None, "", false),
        };
        let renaming = matches!(ask, Some(Ask::Rename(_)));
        let mut card = view()
            .w(px(400.0))
            .p(px(18.0))
            .gap(px(10.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(rgb(pal::SEP))
            .bg(rgb(pal::BG))
            .test_id("space-ask")
            .on_press(|| {})
            .child(ui(title).text_size(px(14.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FG)));
        if let Some(b) = body {
            card = card.child(ui(b).text_size(px(12.5)).text_color(rgb(pal::MUTED)));
        }
        if renaming {
            card = card.child(
                input()
                    .h(px(28.0))
                    .px(px(8.0))
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(rgb(pal::ACCENT_BORDER))
                    .font_family(SANS)
                    .text_size(px(13.0))
                    .label("New name")
                    .value(a.text)
                    .on_change(move |s: &str| a.text.set(s.to_string()))
                    .on_submit(move |_: &str| confirm(w))
                    .element_ref(&a.field)
                    .test_id("space-ask-input"),
            );
        }
        let go_btn = view()
            .h(px(26.0))
            .px(px(12.0))
            .items_center()
            .justify_center()
            .rounded(px(5.0))
            .bg(rgb(if danger { pal::ERROR } else { pal::ACCENT }))
            .cursor_pointer()
            .test_id("space-ask-go")
            .on_press(move || confirm(w))
            .child(ui(go).text_color(rgb(pal::BG)).font_weight(FontWeight(500)));
        card = card.child(
            view()
                .flex_row()
                .gap(px(8.0))
                .pt(px(4.0))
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
            .pt(px(120.0))
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(0x1F24301A)).test_id("space-ask-backdrop").on_press(move || cancel(w)))
            .child(card)
    })
}
