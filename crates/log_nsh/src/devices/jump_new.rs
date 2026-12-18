//! "Add new Jump Server…" in the Route menu: a small form under Route (host, port, user, name,
//! how to sign in) that saves a new SSH Device and sets it as the Jump Server of the form it was
//! opened from, so the user need not leave the form to Add the jump first. The new Device is an
//! ordinary Device (shared, listed, deleted only while nothing goes through it, CONTEXT.md: Jump
//! Server); the form's own Jump Server is a draft like the rest, and is kept by Save (Device
//! Settings) or Add (the dialog).
//!
//! Its fields are those of a draft kept under [`KEY`] in `w.dev.drafts`, so they are the form's
//! own fields (`settings::field_hint`), not a second kind.

use super::FormError;
use super::settings::{self, ADDING, draft, edit};
use crate::device::{Device, Invalid, Kind, SignIn, Store};
use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

/// The key of the new Jump Server's draft in `w.dev.drafts`. No saved Device can have it (a name
/// starting with a control character), nor the Add Device dialog ([`ADDING`] is empty).
pub(super) const KEY: &str = "\u{1}jump";

/// Opens the panel under Route of the form `target` (a Device's saved name, or [`ADDING`]), empty.
pub(super) fn open(w: Ws, target: &str) {
    w.dev.drafts.update(|m| {
        m.insert(KEY.to_string(), Device::new("", Kind::Ssh));
    });
    w.dev.form_error.set(None);
    w.dev.jump_new.set(Some(target.to_string()));
}

/// Closes the panel and drops what was typed in it.
pub(super) fn close(w: Ws) {
    w.dev.jump_new.set(None);
    w.dev.drafts.update(|m| {
        m.remove(KEY);
    });
    if w.dev.form_error.with_untracked(|e| e.as_ref().is_some_and(|e| e.key == KEY)) {
        w.dev.form_error.set(None);
    }
}

/// The field of the panel that the form's own id names (the checks speak of `set-host`…).
fn panel_field(field: Option<&'static str>) -> Option<&'static str> {
    field.map(|f| match f {
        "set-host" => "set-newjump-host",
        "set-user" => "set-newjump-user",
        "set-port" => "set-newjump-port",
        "set-name" => "set-newjump-name",
        other => other,
    })
}

/// Saves the draft as a new SSH Device and sets it as the Jump Server of `target`. When it cannot
/// be saved the panel stays and says why, with the field outlined.
fn add(w: Ws, target: &str) {
    let Some(mut d) = draft(w, KEY) else { return };
    // An empty Name takes the host, made free; one typed is never replaced.
    if d.name.trim().is_empty() {
        d.name = Store::load().default_name(&d);
    }
    let refuse = |e: Invalid| {
        w.dev.form_error.set(Some(FormError { key: KEY.to_string(), text: e.message, field: panel_field(e.field) }));
    };
    if let Err(e) = Store::load().validate(ADDING, &d) {
        return refuse(e);
    }
    if let Err(e) = super::cmds::save_device_from(w, ADDING, &d, false, None) {
        w.dev.form_error.set(Some(FormError { key: KEY.to_string(), text: e, field: None }));
        return;
    }
    let name = d.name.clone();
    close(w);
    edit(w, target, |t| t.jump = Some(name.clone()));
    w.say(format!("Added {name} and set it as the Jump Server"));
}

/// The panel, shown under Route while `w.dev.jump_new` names this form.
pub(super) fn panel(w: Ws, target: &str) -> impl IntoElement {
    let t = target.to_string();
    let on = computed(move || w.dev.jump_new.with(|j| j.as_deref() == Some(t.as_str())));
    let t = target.to_string();
    when(move || on.get(), move || body(w, &t))
}

fn body(w: Ws, target: &str) -> View {
    // The sign-in part is made again when the way changes, not on a keystroke.
    let way = computed(move || draft(w, KEY).map(|d| d.sign_in));
    let login = log_core::fs_util::user_name().filter(|u| !u.is_empty()).unwrap_or_default();
    let ways = move || {
        let ways = [SignIn::Agent, SignIn::Key, SignIn::Password]
            .iter()
            .map(|&s| {
                let on = way.get() == Some(s);
                (s.label().to_string(), on, format!("set-newjump-signin-{}", s.label().to_lowercase().replace(' ', "-")), Box::new(move || edit(w, KEY, |d| d.sign_in = s)) as Box<dyn Fn()>)
            })
            .collect();
        let mut v = view().gap(px(sp::SM)).child(ui("Sign in").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get()))).child(settings::segments(ways));
        if way.get() == Some(SignIn::Key) {
            let key = settings::field_hint(w, KEY, "Key file", "set-newjump-key", true, "~/.ssh/id_ed25519", |d| d.key_path.clone(), |d, s| d.key_path = s.to_string());
            v = v.child(super::ssh_fill::key_row_in(w, KEY, "set-newjump", key));
        }
        v
    };
    let err = computed(move || w.dev.form_error.with(|e| e.as_ref().filter(|e| e.key == KEY).map(|e| e.text.clone())));
    let t = target.to_string();
    view()
        .pt(px(sp::MD))
        .child(
            view()
                .p(px(sp::LG))
                .gap(px(sp::MD))
                .rounded(px(radius::LG))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .test_id("set-newjump")
                .child(ui("New Jump Server").font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
                .child(
                    view()
                        .flex_row()
                        .gap(px(sp::LG))
                        .child(settings::field_hint(w, KEY, "Host *", "set-newjump-host", true, "gate.example.com", |d| d.host.clone(), |d, s| d.host = s.to_string()))
                        .child(settings::field_hint(w, KEY, "Port *", "set-newjump-port", true, "", |d| d.port.to_string(), |d, s| d.port = settings::port_of(s))),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(sp::LG))
                        .child(settings::field_hint(w, KEY, "User *", "set-newjump-user", true, &login, |d| d.user.clone(), |d, s| d.user = s.to_string()))
                        .child(settings::field_hint(w, KEY, "Name", "set-newjump-name", false, "Its host, if empty", |d| d.name.clone(), |d, s| d.name = s.to_string())),
                )
                .child(dynamic(ways))
                .child(dynamic(move || match err.get() {
                    Some(text_) => view().test_id("set-newjump-error").child(text(text_).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get()))),
                    None => view(),
                }))
                .child(text("Saved as its own Device, like any other; it is this Device's Jump Server once you have saved this form.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())))
                .child(
                    view()
                        .flex_row()
                        .gap(px(sp::MD))
                        .child(super::tab::button("Add and use", "set-newjump-add", true, move || add(w, &t)))
                        .child(super::tab::button("Cancel", "set-newjump-cancel", false, move || close(w))),
                ),
        )
}
