//! Helpers that fill the SSH form for the user: a pasted `user@host:port` or `ssh -p 2222 user@host`
//! split into User, Host and Port; the `Host` entries of `~/.ssh/config` offered under Host (a
//! pick fills the rest and sets Source as Import does); and, beside Key file, Browse… and the keys
//! of `~/.ssh`. The files are read through log_core's home helpers, so a test points them at a
//! temporary HOME.

use super::settings::{self, ADDING};
use crate::device::{Device, SignIn};
use crate::kit::*;
use crate::state::*;
use log_core::remote::{quick, ssh_config};
use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use std::rc::Rc;

/// How many `Host` entries of the config show under Host before "more".
const SUGGESTED: usize = 8;

/// The Host field of the SSH Device `name` was pasted into, left, or submitted with `text`: when
/// it is `user@host[:port]` or an `ssh` command, the draft takes its user, host and port apart and
/// says so once (what it took, and that a path after the host is not kept). Returns the host the field shows from now on; `None` when `text` is a plain host.
pub(super) fn take_address(w: Ws, name: &str, text: &str) -> Option<String> {
    let a = quick::split_address(text)?;
    if a.user.is_none() && a.port.is_none() && a.host == text.trim() {
        return None;
    }
    let mut filled = Vec::new();
    settings::edit(w, name, |d| filled = apply_address(d, &a));
    // The host is rewritten either way; the note says what else was taken and what was left out.
    let typed = text.trim();
    let path = !typed.starts_with("ssh ") && typed.strip_prefix("ssh://").unwrap_or(typed).contains('/');
    let kept = if path { "; its path is not kept" } else { "" };
    w.say(if filled.is_empty() { format!("Kept the host of the address{kept}") } else { format!("Filled {} from the address{kept}", filled.join(" and ")) });
    Some(a.host)
}

/// The draft takes the parts of the address; the names of the ones the address held besides the host.
fn apply_address(d: &mut Device, a: &quick::Address) -> Vec<&'static str> {
    let mut filled = Vec::new();
    d.host = a.host.clone();
    if let Some(user) = &a.user {
        d.user = user.clone();
        filled.push("user");
    }
    if let Some(port) = a.port {
        d.port = port;
        filled.push("port");
    }
    filled
}

/// Picking a `Host` of the config: its address, user, port, key file and Jump Server (kept when the
/// Host names none) go into the draft, its Source is that Host (as Import sets it), and an empty Name becomes the alias.
fn apply_fill(d: &mut Device, f: &ssh_config::HostFill) {
    d.host = f.host.clone();
    d.user = f.user.clone();
    d.port = f.port;
    if let Some(key) = &f.key_file {
        d.sign_in = SignIn::Key;
        d.key_path = key.clone();
    }
    // A Jump Server already chosen stays when the config names none.
    if f.jump.is_some() {
        d.jump = f.jump.clone();
    }
    d.imported = Some(f.alias.clone());
    if d.name.trim().is_empty() {
        d.name = f.alias.clone();
    }
}

/// Under Host in the Add Device dialog: the `Host` entries of `~/.ssh/config` that match what is
/// typed (all of them while it is empty), one press fills the form; and, once one is picked, a
/// line that says where it came from. `None` when the dialog's form has no config to offer.
pub(super) fn host_suggestions(w: Ws, name: &str) -> Option<View> {
    if name != ADDING {
        return None;
    }
    let jumps: Vec<String> = w.dev.list.with_untracked(|l| l.iter().filter(|o| o.kind == crate::device::Kind::Ssh).map(|o| o.name.clone()).collect());
    let fills = Rc::new(ssh_config::config_host_fills(&jumps));
    if fills.is_empty() {
        return None;
    }
    let n = name.to_string();
    Some(view().pt(px(sp::SM)).child(dynamic(move || {
        let Some(d) = settings::draft(w, &n) else { return view() };
        let typed = d.host.trim().to_lowercase();
        let matching: Vec<&ssh_config::HostFill> = fills.iter().filter(|f| typed.is_empty() || f.alias.to_lowercase().contains(&typed)).collect();
        let mut col = view().gap(px(sp::XS));
        if !matching.is_empty() {
            let mut chips = view().flex_row().flex_wrap().items_center().gap(px(sp::SM)).test_id("set-host-suggestions");
            chips = chips.child(ui("From ~/.ssh/config").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())));
            for f in matching.iter().take(SUGGESTED) {
                let (n2, f2) = (n.clone(), (*f).clone());
                chips = chips.child(
                    settings::chip_pill(pressable())
                        .label(format!("Fill from Host {}", f.alias))
                        .test_id(&format!("set-host-pick-{}", f.alias))
                        .on_press(move || settings::edit(w, &n2, |d| apply_fill(d, &f2)))
                        .child(ui(f.alias.clone()).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get()))),
                );
            }
            if matching.len() > SUGGESTED {
                chips = chips.child(ui(format!("{} more: type to narrow", matching.len() - SUGGESTED)).text_size(px(font::SM)).text_color(rgb(pal::HINT.get())));
            }
            col = col.child(chips);
        }
        if let Some(alias) = &d.imported {
            col = col.child(text(format!("Filled from Host {alias} of ~/.ssh/config")).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())).test_id("set-host-source"));
        }
        col
    })))
}

/// The Key file field with Browse… (the system's file dialog, starting at `~/.ssh`) and, when
/// `~/.ssh` has keys with a `.pub`, a menu of them, on its row: the field keeps its height.
pub(super) fn key_row(w: Ws, name: &str, key_field: View) -> View {
    key_row_in(w, name, "set", key_field)
}

/// [`key_row`] with `prefix` for the ids of its buttons (`set-key-browse`), for a second key field on the page.
pub(super) fn key_row_in(w: Ws, name: &str, prefix: &str, key_field: View) -> View {
    let a = name.to_string();
    let mut row = view().flex_row().items_end().gap(px(sp::MD)).child(key_field).child(super::tab::button("Browse…", &format!("{prefix}-key-browse"), false, move || browse_key(w, &a)));
    let keys = ssh_config::config_identity_files();
    if !keys.is_empty() {
        let b = name.to_string();
        row = row.child(super::tab::button("~/.ssh keys", &format!("{prefix}-key-menu"), false, move || key_menu(w, &b, keys.clone())));
    }
    row
}

fn browse_key(w: Ws, name: &str) {
    let n = name.to_string();
    w.root.run(|| {
        spawn(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::files().title("Key file").button_label("Use").directory(ssh_config::config_ssh_dir());
            if let Ok(Some(mut paths)) = nsh_core::element::pick_paths(dialog).await {
                if let Some(path) = paths.pop() {
                    settings::edit(w, &n, |d| d.key_path = path.display().to_string());
                }
            }
        })
    });
}

fn key_menu(w: Ws, name: &str, keys: Vec<String>) {
    let items: Vec<MenuItem> = keys
        .into_iter()
        .map(|path| {
            let label = std::path::Path::new(&path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
            let n = name.to_string();
            MenuItem::new(label).on_select(move || {
                settings::edit(w, &n, |d| {
                    d.sign_in = SignIn::Key;
                    d.key_path = path.clone();
                })
            })
        })
        .collect();
    let _ = popup_menu(items);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Kind;

    #[test]
    fn an_address_fills_user_host_and_port() {
        let mut d = Device::new("", Kind::Ssh);
        let a = quick::split_address("deploy@10.20.4.12:2222").unwrap();
        assert_eq!(apply_address(&mut d, &a), vec!["user", "port"]);
        assert_eq!((d.user.as_str(), d.host.as_str(), d.port), ("deploy", "10.20.4.12", 2222));
    }

    #[test]
    fn an_address_without_a_port_keeps_the_port() {
        let mut d = Device::new("", Kind::Ssh);
        d.port = 2200;
        let a = quick::split_address("ssh deploy@host").unwrap();
        assert_eq!(apply_address(&mut d, &a), vec!["user"]);
        assert_eq!((d.user.as_str(), d.host.as_str(), d.port), ("deploy", "host", 2200));
    }

    #[test]
    fn a_picked_host_fills_the_form_and_the_source() {
        let mut d = Device::new("", Kind::Ssh);
        let f = ssh_config::HostFill { alias: "db".into(), host: "10.0.1.9".into(), user: "dba".into(), port: 2222, key_file: Some("/home/me/.ssh/id_db".into()), jump: Some("bastion".into()) };
        apply_fill(&mut d, &f);
        assert_eq!((d.name.as_str(), d.host.as_str(), d.user.as_str(), d.port), ("db", "10.0.1.9", "dba", 2222));
        assert_eq!((d.sign_in, d.key_path.as_str(), d.jump.as_deref(), d.imported.as_deref()), (SignIn::Key, "/home/me/.ssh/id_db", Some("bastion"), Some("db")));
    }

    #[test]
    fn a_picked_host_keeps_a_typed_name_and_the_sign_in_it_has_no_key_for() {
        let mut d = Device::new("lab", Kind::Ssh);
        d.sign_in = SignIn::Password;
        let f = ssh_config::HostFill { alias: "db".into(), host: "db".into(), user: "me".into(), port: 22, key_file: None, jump: None };
        apply_fill(&mut d, &f);
        assert_eq!((d.name.as_str(), d.sign_in), ("lab", SignIn::Password));
    }
}
