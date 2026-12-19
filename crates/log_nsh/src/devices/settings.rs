//! Device Settings, opened and closed by the gear of the Device tab's
//! status bar: Connect with (SSH, ADB, Serial, Telnet, Browser), Address, Sign in,
//! Route (a Jump Server), Default Logs, Variables (its Device Variables),
//! Tags (no Device Group), where it came from, Agents (may an agent use it over MCP), and Remove. The form
//! edits a draft; Save writes it. A Browser has, instead of Sign in, Route,
//! Default Logs and Variables, its port, the browser program, "Open a
//! browser" and Test (`browser`).

use super::FormError;
use super::browser::{self, Note};
use super::form_index::Nav;
use crate::device::{Device, Invalid, Kind, SignIn, Store, free_name_by, not_kept_text, parse_vars, vars_text};
use crate::kit::*;
use crate::state::*;
use nsh_core::element::{input, overlay};
use nsh_core::keymap::When;
use nsh_core::overlay::{Align, Placement};
use nsh_core::prelude::*;
use nsh_core::{AccessibilityRole, AccessibilityState, Checked};

/// The "add a tag" field: about 15 characters, no token for it.
const TAG_INPUT_W: f32 = 120.0;
/// The form's measure: a line of help reads in one go, as on the Settings page.
const FORM_MAX_W: f32 = 640.0;
/// The page's side padding, wider than `sp::SECTION` so the form sits in from the tab's edge.
const PAGE_PAD_X: f32 = 28.0;
/// Space above each section (and the page's top and bottom): between
/// `sp::XXL` and `sp::XXXL`, kept as it was.
const SECTION_TOP: f32 = 18.0;
/// The close mark of a tag chip, a notch under `size::ICON_XS` to sit inside its 22 pt pill.
const TAG_X: f32 = 9.0;
/// One line of hint text (`font::MONO`) with its leading. The sign-in note holds at least one
/// line under its top gap, so a note that wraps can push what follows, never the other way.
const HINT_LINE_H: f32 = 17.0;
/// The Variables field shows about three `name = value` lines before it grows.
const VARS_MIN_H: f32 = 64.0;
/// The form scrolls to a part once it is laid out.
const REVEAL_WAIT_MS: u64 = 30;

/// The key of the Add Device dialog's draft in `w.dev.drafts`. A saved Device cannot have it:
/// `Store::put` refuses a blank name, so `w.dev.get(ADDING)` is always `None`.
pub const ADDING: &str = "";

/// Where the form is: on a Device's tab (it edits a saved Device) or in the Add Device dialog.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Edit,
    Create,
}

/// Whether the form of `key` is on screen: a Device's Settings (its tab is on Settings) or the
/// Add Device dialog.
pub(super) fn form_shown(w: Ws, key: &str) -> bool {
    if key == ADDING {
        w.dev.adding.with_untracked(|a| a.is_some())
    } else {
        w.dev.get(key).is_some() && w.dev.rt_with(key, |rt| rt.view) == super::View::Settings
    }
}

/// The draft of `name`'s form (the saved Device until something is changed).
pub(super) fn draft(w: Ws, name: &str) -> Option<Device> {
    w.dev.drafts.with(|m| m.get(name).cloned()).or_else(|| w.dev.get(name))
}

pub(super) fn edit(w: Ws, name: &str, f: impl FnOnce(&mut Device)) {
    let Some(mut d) = draft(w, name) else { return };
    f(&mut d);
    // What it said was wrong is not any more said once the form is edited.
    if w.dev.form_error.with_untracked(|e| e.as_ref().is_some_and(|e| e.key == name)) {
        w.dev.form_error.set(None);
    }
    w.dev.drafts.update(|m| {
        m.insert(name.to_string(), d);
    });
}

/// Whether `d` can be saved from the form of `key` (a Device's saved name, or [`ADDING`]): when it
/// cannot, the form says why on its error line and outlines the field it is about. The same
/// rules as `Store::put_from`, which asks them again.
pub(super) fn check(w: Ws, key: &str, d: &Device) -> bool {
    refuse(w, key, Store::load().validate(key, d))
}

/// Whether `checked` passed; when not, the form of `key` says why and outlines the field.
fn refuse(w: Ws, key: &str, checked: Result<(), Invalid>) -> bool {
    match checked {
        Ok(()) => true,
        Err(e) => {
            w.dev.form_error.set(Some(FormError { key: key.to_string(), text: e.message, field: e.field }));
            false
        }
    }
}

/// [`check`] for what a Test needs: where to reach the Device (a host, a user, a port), not a name.
fn check_reach(w: Ws, key: &str, d: &Device) -> bool {
    refuse(w, key, Store::validate_reach(d))
}

/// A Port field's text as a port: digits only, from 1 to 65535. Anything else is 0, which the
/// form refuses with its Port message (never a port the user did not type).
pub(super) fn port_of(s: &str) -> u16 {
    let s = s.trim();
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    s.parse().unwrap_or(0)
}

/// A section's heading. It has no grey line under it: a line is added only where it tells the user
/// something they would otherwise get wrong ([`section_help`]).
fn section(title: &str) -> View {
    let v = view()
        .gap(px(sp::XXS))
        .pt(px(SECTION_TOP))
        .pb(px(sp::MD))
        .child(ui(title.to_string()).text_size(px(font::LG)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())));
    // The section index scrolls to it by its title.
    super::form_index::anchor(title, v)
}

/// A section's heading with one grey line of help under it.
fn section_help(title: &str, help: &str) -> View {
    section(title).child(text(help.to_string()).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())))
}

/// A labeled text field of the draft.
fn field(w: Ws, name: &str, label: &str, id: &str, mono_font: bool, get: fn(&Device) -> String, set: fn(&mut Device, &str)) -> View {
    field_hint(w, name, label, id, mono_font, "", get, set)
}

/// A labeled text field of the draft with `placeholder` (what an empty field stands for, or an
/// example of what goes in it; empty: none). A Name in the Add Device dialog and an SSH User have
/// placeholders of their own.
#[allow(clippy::too_many_arguments)]
pub(super) fn field_hint(w: Ws, name: &str, label: &str, id: &str, mono_font: bool, placeholder: &str, get: fn(&Device) -> String, set: fn(&mut Device, &str)) -> View {
    let n = name.to_string();
    let value = signal(draft(w, name).map(|d| get(&d)).unwrap_or_default());
    // The form body does not run again per keystroke, so the field follows
    // the draft itself: a Revert or a Refresh puts the saved text back. What
    // is typed stays while the draft already says the same (a Port of "abc"
    // is 0 in the draft, and the field keeps "abc").
    let nf = name.to_string();
    effect(move || {
        let Some(d) = draft(w, &nf) else { return };
        let cur = get(&d);
        let mut probe = d;
        set(&mut probe, &value.get_untracked());
        if get(&probe) != cur {
            value.set(cur);
        }
    });
    let creating = name == ADDING;
    // The field the form's error line is about is outlined in the error color.
    let (nk, fid) = (name.to_string(), id.to_string());
    // An ADB Device with neither a serial nor an address is reported at the serial; over Wi-Fi the
    // form shows the Address instead, and that is the field that takes it.
    let adb_address = id == "set-host" && draft(w, name).is_some_and(|d| d.kind == Kind::Adb);
    let outlined = move || w.dev.form_error.with(|e| e.as_ref().is_some_and(|e| e.key == nk && (e.field == Some(fid.as_str()) || (adb_address && e.field == Some("set-adb-serial")))));
    let ssh = draft(w, name).is_some_and(|d| d.kind == Kind::Ssh);
    // An SSH Host takes a pasted `user@host:port` or `ssh …` apart (on a paste, on leaving it, on Enter).
    let ssh_host = ssh && id == "set-host";
    let pasted = signal(false);
    let mut input = input()
        .h(px(size::SMALL_BAR_H))
        .px(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(move || rgb(if outlined() { pal::ERROR_EDGE.get() } else { pal::LINE.get() }))
        .bg(rgb(pal::BG.get()))
        .font_family(if mono_font { mono_family() } else { SharedString::from(SANS) })
        .text_size(px(font::MD))
        .label(label.to_string())
        .value(value)
        .on_change(move |s: &str| {
            value.set(s.to_string());
            let typed = s.to_string();
            let pasted_now = pasted.get_untracked();
            if pasted_now {
                pasted.set(false);
            }
            let set_to = typed.clone();
            edit(w, &n, move |d| set(d, &set_to));
            if ssh_host && pasted_now {
                if let Some(host) = super::ssh_fill::take_address(w, &n, &typed) {
                    value.set(host);
                }
            }
        })
        .test_id(id);
    if !placeholder.is_empty() {
        input = input.placeholder(placeholder.to_string());
    }
    if ssh_host {
        let nb = name.to_string();
        input = input.on_paste(move |_: &nsh_core::PasteEvent| pasted.set(true)).on_blur(move || {
            if let Some(host) = super::ssh_fill::take_address(w, &nb, &value.get_untracked()) {
                value.set(host);
            }
        });
    }
    // An SSH or Telnet User left empty stands for the login of this computer.
    if id == "set-user" && draft(w, name).is_some_and(|d| matches!(d.kind, Kind::Ssh | Kind::Telnet)) {
        if let Some(user) = log_core::fs_util::user_name().filter(|u| !u.is_empty()) {
            input = input.placeholder(user);
        }
    }
    if creating {
        // Enter in a one-line field is Add; the cursor starts on Name.
        let ns = name.to_string();
        input = input.on_submit(move |typed: &str| {
            if ssh_host {
                if let Some(host) = super::ssh_fill::take_address(w, &ns, typed) {
                    value.set(host);
                }
            }
            super::add_dialog::add(w)
        });
        if id == "set-name" {
            input = input.placeholder(move || name_hint(w)).auto_focus(true);
        }
    }
    view().flex_1().gap(px(sp::XS)).child(ui(label.to_string()).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get()))).child(input)
}

/// The Add Device dialog's Name placeholder: the name Add will give the draft while Name is empty
/// (its host, `browser-9222`, an ADB serial), made free against the Devices there are; what asks
/// for a name while there is nothing to take one from yet.
fn name_hint(w: Ws) -> String {
    let base = draft(w, ADDING).map(|d| d.default_name()).unwrap_or_default();
    if base.is_empty() {
        return "A name for this Device".to_string();
    }
    w.dev.list.with(|l| free_name_by(&base, |n| l.iter().any(|o| o.name == n)))
}

/// A segmented choice (`Sign in`, `Route`).
pub(super) fn segments(items: Vec<(String, bool, String, Box<dyn Fn()>)>) -> View {
    segments_of(items.into_iter().map(|(label, on, id, go)| (label, on, id, Some(go))).collect())
}

/// A segmented choice (`Connect with`): a segment with no action is seen but
/// not pickable, greyed, "not built yet" in its tooltip (devices-review 04).
fn segments_of(items: Vec<(String, bool, String, Option<Box<dyn Fn()>>)>) -> View {
    let mut v = view().flex_row().p(px(sp::XXS)).gap(px(sp::XXS)).rounded(px(radius::MD)).bg(rgb(pal::CHROME.get())).self_start();
    for (label, on, id, go) in items {
        let seg = view()
            .h(px(size::BTN))
            .px(px(sp::XL))
            .rounded(px(radius::MD))
            .items_center()
            .justify_center()
            .bg(rgb(if on { pal::BG.get() } else { pal::CHROME.get() }))
            .test_id(&id);
        let seg = match go {
            Some(go) => seg.cursor_pointer().on_press(move || go()),
            None => seg
                .opacity(alpha::DISABLED)
                .label(format!("{label}, not built yet"))
                .accessibility_state(AccessibilityState { disabled: true, ..AccessibilityState::default() })
                .tooltip(crate::start::tip("Not built yet")),
        };
        // One weight, chosen or not: chosen is said by color and ground,
        // so the segments after it do not shift (ticket 25).
        v = v.child(seg.child(ui(label).text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })).font_weight(font::weight::medium())));
    }
    v
}

/// Device Settings, on a Device's tab: the section index at the left, and the sections in a
/// scrolling page, with Save / Revert on top and Source and Remove at the end.
pub fn form(w: Ws, name: String) -> View {
    let nav = Nav::new(SECTION_TOP);
    let index = nav.index(w, &name);
    let (seen, sized, filled) = (nav.clone(), nav.clone(), nav.clone());
    view().flex_1().min_h(px(0.0)).flex_row().bg(rgb(pal::BG.get())).test_id("dev-settings").child(index).child(
        scroll()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .test_id("dev-settings-body")
            .element_ref(&nav.scroller())
            .on_layout(move |b: &Bounds<Points>| sized.viewport(b.size.height.0))
            .on_scroll(move |e: &ScrollEvent| seen.scrolled(e))
            .child(view().max_w(px(FORM_MAX_W)).px(px(PAGE_PAD_X)).py(px(SECTION_TOP)).on_layout(move |b: &Bounds<Points>| filled.content(b.size.height.0)).child(sections(w, name, Mode::Edit, &nav))),
    )
}

/// The form's sections, the same in both places (`mode` says only what frames them): made again
/// when the Device, its kind, the sign-in, the tags, the Jump Servers to choose from or Allow
/// devices change. `key` is the Device's saved name, or [`ADDING`] for the Add Device dialog. The
/// sections register with `nav` (the host's section index) each time they are made.
pub fn sections(w: Ws, name: String, mode: Mode, nav: &Nav) -> impl IntoElement {
    let nav = nav.clone();
    let n = name.clone();
    // Made again when the Device, its kind, the sign-in, the tags, the Jump
    // Servers to choose from or Allow devices change. Not on a keystroke:
    // fields keep what is typed in their own signals and follow the draft
    // through an effect, the head follows `changed`, the route line follows
    // the draft.
    let shape = computed(move || {
        let others: Vec<String> = w.dev.list.with(|l| l.iter().filter(|o| o.kind == Kind::Ssh && o.name != n).map(|o| o.name.clone()).collect());
        let allowed = w.set.prefs.with(|p| p.switch(crate::prefs::MCP_DEVICES));
        draft(w, &n).map(|d| (d.kind, d.sign_in, d.asks, d.agents, d.jump.clone(), d.tags.clone(), d.imported.clone(), others, allowed))
    });
    let n = name.clone();
    dynamic(move || {
        let _ = shape.get();
        // The draft, the list and the prefs are read untracked: only `shape` makes this run again.
        untracked(|| {
            let Some(d) = draft(w, &n) else { return view() };
            nav.collect(|| body(w, &n, d, mode))
        })
    })
}

fn body(w: Ws, name: &str, d: Device, mode: Mode) -> View {
    let n = name.to_string();
    let v = view().gap(px(sp::XS));
    // On a Device's tab the head (Save / Revert) scrolls with the form; the dialog's is its own.
    let v = if mode == Mode::Edit { head(v, w, &n, &d) } else { v };
    let v = connect_with(v, w, &n, &d);
    let v = name_row(v, w, &n);
    let mut v = address(v, w, &n, &d);
    if d.kind == Kind::Ssh {
        v = route(sign_in(v, w, &n, &d), w, &n, &d);
        v = test_row(v, w, &n);
    }
    if d.kind == Kind::Telnet {
        v = v
            .child(section("Log command"))
            .child(field(w, &n, "Command", "set-log-command", true, |d| d.log_command.clone(), |d, s| d.log_command = s.to_string()))
            .child(text("Telnet sends the password and every line unencrypted. Use it only on a network you trust.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())).pt(px(sp::SM)));
    }

    // A Browser: its program, Open a browser and Test. It has no logs to default to, nor Terminal Commands to fill.
    if d.kind == Kind::Browser {
        v = browser_section(v, w, &n);
    }
    // ADB: the devices adb sees, Pair with code…, and its Logcat's defaults.
    if d.kind == Kind::Adb {
        v = adb_section(v, w, &n);
    }

    // Default Logs and Variables: a Browser has no logs to default to, nor Terminal Commands to fill.
    if d.kind != Kind::Browser {
        v = default_logs(v, w, &n);
        v = variables(v, w, &n);
    }
    v = tags(v, w, &n, &d);

    // Where it came from, and Remove: a Device not saved yet has neither.
    if mode == Mode::Create {
        return agents(v, w, &n, &d, mode);
    }
    if let Some(alias) = &d.imported {
        let nr = n.clone();
        v = v.child(section("Source")).child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::LG))
                .child(ui(format!("Imported from ~/.ssh/config · Host {alias}")).text_color(rgb(pal::FG2.get())))
                .child(super::tab::button("Refresh from config", "set-refresh-config", false, move || refresh(w, &nr))),
        );
    }
    remove(agents(v, w, &n, &d, mode), w, &n)
}

/// Head: name and Save / Revert. Its own `dynamic`, so a keystroke runs only
/// this small row (and only when `changed` flips), not the form.
fn head(v: View, w: Ws, n: &str, d: &Device) -> View {
    let (name, kind) = (n.to_string(), d.kind);
    let changed = computed({
        let name = name.clone();
        move || w.dev.get(&name) != draft(w, &name)
    });
    // An ADB Device whose Logcat defaults are refused (Advanced…) is not saved.
    let blocked = computed({
        let name = name.clone();
        move || draft(w, &name).is_some_and(|d| d.kind == Kind::Adb && crate::live::logcat_advanced_ui::blocked_by(&d.logcat_advanced, "", &d.apps()).is_some())
    });
    v.child(dynamic(move || {
        let changed = changed.get();
        let blocked = blocked.get();
        let (a, b) = (name.clone(), name.clone());
        view()
            .flex_row()
            .items_center()
            .gap(px(sp::MD))
            .child(icon(super::dock::kind_icon(kind), size::ICON_LG).text_color(rgb(pal::MUTED.get())))
            .child(ui(format!("{} · Settings", name)).flex_1().text_size(px(font::TITLE)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(error_line(w, &name, "set-error"))
            .child(if changed { super::tab::button("Revert", "set-revert", false, move || w.dev.drafts.update(|m| { m.remove(&a); })) } else { view() })
            .child(super::tab::button("Save", "set-save", changed && !blocked, move || save(w, &b)))
    }))
}

/// Why the last Save or Add of the form of `key` failed ("Enter an address"): one line, beside Save
/// (a Device's Settings) or Add (the dialog), that an edit of the form clears.
pub(super) fn error_line(w: Ws, key: &str, id: &str) -> impl IntoElement {
    let (key, id) = (key.to_string(), id.to_string());
    dynamic(move || {
        let said = w.dev.form_error.with(|e| e.as_ref().filter(|e| e.key == key).map(|e| e.text.clone()));
        match said {
            Some(t) => view().max_w(px(FORM_MAX_W)).test_id(&id).child(text(t).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get()))),
            None => view(),
        }
    })
}

/// Connect with: SSH, ADB, Serial, Telnet, Browser. A type not built is greyed, not
/// pickable (Add Device makes an SSH one), unless it is the saved Device's
/// own: that one keeps it (devices-review 04).
fn connect_with(v: View, w: Ws, n: &str, d: &Device) -> View {
    let saved = w.dev.get(n).map(|s| s.kind);
    let kinds = Kind::ALL
        .iter()
        .map(|&k| {
            let n = n.to_string();
            let go = (k.built() || saved == Some(k)).then(|| Box::new(move || edit(w, &n, |d| d.set_kind(k))) as Box<dyn Fn()>);
            (k.label().to_string(), d.kind == k, format!("set-kind-{}", k.word()), go)
        })
        .collect();
    v.child(section("Connect with")).child(segments_of(kinds)).child(text(d.kind.help()).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())).pt(px(sp::XS)))
}

/// Name: the Device's label, on its own row under Connect with. Empty, Add names it after its address.
fn name_row(v: View, w: Ws, n: &str) -> View {
    v.child(view().flex_row().pt(px(sp::LG)).child(field(w, n, "Name", "set-name", false, |d| d.name.clone(), |d, s| d.name = s.to_string())))
}

/// Address (or the serial port, or the Browser's port); an ADB Device's is in `adb_section`, under the devices adb sees.
fn address(v: View, w: Ws, n: &str, d: &Device) -> View {
    match d.kind {
        Kind::Ssh | Kind::Telnet => {
            let v = v
                .child(section("Address"))
                .child(view().flex_row().child(field_hint(w, n, if d.kind == Kind::Ssh { "Host *" } else { "Host" }, "set-host", true, "10.0.0.5 or host.example.com", |d| d.host.clone(), |d, s| d.host = s.to_string())));
            let v = match d.kind {
                Kind::Ssh => match super::ssh_fill::host_suggestions(w, n) {
                    Some(suggestions) => v.child(suggestions),
                    None => v,
                },
                _ => v,
            };
            v.child(
                view()
                    .flex_row()
                    .gap(px(sp::LG))
                    .pt(px(sp::MD))
                    .child(field(w, n, if d.kind == Kind::Ssh { "User *" } else { "User" }, "set-user", true, |d| d.user.clone(), |d, s| d.user = s.to_string()))
                    .child(field(w, n, "Port *", "set-port", true, |d| d.port.to_string(), |d, s| d.port = port_of(s))),
            )
        }
        Kind::Adb => v,
        Kind::Serial => v
            .child(section("Port"))
            .child(view().flex_row().child(field(w, n, "Port", "set-serial-port", true, |d| d.serial_port.clone(), |d, s| d.serial_port = s.to_string())))
            .child(view().flex_row().gap(px(sp::LG)).pt(px(sp::MD)).child(field(w, n, "Baud rate", "set-baud", true, |d| d.baud.to_string(), |d, s| d.baud = s.trim().parse().unwrap_or(0))).child(view().flex_1())),
        // Its program, "Open a browser" and Test follow in `browser_section`.
        Kind::Browser => v
            .child(section("Remote debugging port"))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::LG))
                    .child(field_hint(w, n, "Host", "set-host", true, "127.0.0.1", |d| d.host.clone(), |d, s| d.host = s.to_string()))
                    .child(field(w, n, "Port *", "set-port", true, |d| d.port.to_string(), |d, s| d.port = port_of(s))),
            )
            .child(open_port_warning(w, n)),
    }
}

/// The warning under a Browser's host while it is not this computer: it
/// follows the Host field (a leaf, so a keystroke does not make the form
/// again). An open debugging port is full control of the browser.
fn open_port_warning(w: Ws, n: &str) -> View {
    let n = n.to_string();
    view().child(dynamic(move || {
        let host = draft(w, &n).map(|d| d.host).unwrap_or_default();
        if browser::is_loopback_host(&host) {
            return view();
        }
        let shown = host.trim().to_string();
        view().pt(px(sp::SM)).test_id("set-browser-warning").child(
            text(format!("{shown} is not this computer. An open debugging port gives full control of the browser: every page, and every site it is signed in to. The app only reads the console, but anything that can reach the port can do more. Use it only on a network and a machine you trust."))
                .font_family(SANS)
                .text_size(px(font::MONO))
                .text_color(rgb(pal::WARN_TEXT.get())),
        )
    }))
}

/// A button of Settings (or a few) with what it did on the same row, right of it: nothing yet,
/// under way, done, or why not. The note takes the rest of the row, so while it says nothing no
/// room is held for it.
fn beside(buttons: View, note: Signal<Note>, id: &str) -> View {
    let slot = view().flex_1().min_w(px(0.0)).test_id(id).child(dynamic(move || {
        let n = note.get();
        view().child(text(n.text().to_string()).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(n.color())))
    }));
    view().flex_row().items_center().gap(px(sp::LG)).child(view().flex_none().child(buttons)).child(slot)
}

/// Browser: the program "Open a browser" starts, the button, a note on the
/// app's own profile, and Test. Open a browser and Test use what the form
/// holds now (the draft), saved or not, and run off the UI thread.
fn browser_section(v: View, w: Ws, n: &str) -> View {
    let opened = signal(Note::None);
    let tested = signal(Note::None);
    let (a, b) = (n.to_string(), n.to_string());
    let open = super::tab::button("Open a browser", "set-browser-open", false, move || {
        let Some(d) = draft(w, &a) else { return };
        if d.port == 0 {
            return opened.set(Note::Failed("Set the port first".to_string()));
        }
        browser::open_a_browser(w, &a, d.browser_path, d.port, opened);
    });
    let test = super::tab::button("Test", "set-browser-test", false, move || {
        let Some(d) = draft(w, &b) else { return };
        if d.port == 0 {
            return tested.set(Note::Failed("Set the port first".to_string()));
        }
        browser::test_browser(w, browser::endpoint_of(&d), tested);
    });
    let found = crate::device::browser_launch::found().map(|p| p.display().to_string()).unwrap_or_else(|| "Chrome or Edge not found".to_string());
    v.child(section("Browser program"))
        .child(field_hint(w, n, "Path", "set-browser-path", true, &found, |d| d.browser_path.clone(), |d, s| d.browser_path = s.to_string()))
        .child(section("Open a browser"))
        .child(beside(view().flex_row().child(open), opened, "set-browser-open-result"))
        .child(profile_about())
        .child(section("Test"))
        .child(beside(view().flex_row().child(test), tested, "set-browser-test-result"))
}

/// "About the profile" under Open a browser: shut until asked for, it says what the browser Open a
/// browser starts is (a profile of its own, apart from the app, on this computer's port only) and
/// why a browser started by hand needs its own `--user-data-dir`.
fn profile_about() -> impl IntoElement {
    let open = signal(false);
    dynamic(move || {
        let shown = open.get();
        let toggle = view().flex_row().pt(px(sp::SM)).child(text_btn(if shown { "Hide" } else { "About the profile" }, "set-browser-profile-toggle", move || open.set(!open.get_untracked())));
        let mut v = view().child(toggle);
        if shown {
            v = v.child(
                text("The browser has a profile of this app’s own, kept between runs: sign in to a site once and it stays signed in. It listens on 127.0.0.1 only and runs apart from this app, so quitting the app leaves it open; one already answering on the port is used as it is. Chrome 136 and later ignore the debugging port on your default profile, so a browser you start yourself needs its own --user-data-dir.")
                    .font_family(SANS)
                    .text_size(px(font::MONO))
                    .text_color(rgb(pal::HINT.get()))
                    .pt(px(sp::SM))
                    .test_id("set-browser-profile-note"),
            );
        }
        v
    })
}

/// What a running Test asks, besides its note.
#[derive(Clone, PartialEq)]
enum TestAsk {
    /// A host key never seen: its place and fingerprint.
    HostKey { at: String, fingerprint: String },
    /// A password or passphrase (never kept).
    Secret { title: String, prompt: String },
}

/// Where the answers to a running Test go (the senders are not comparable, so not in the signal).
#[derive(Default)]
struct TestReplies {
    key: Option<tokio::sync::oneshot::Sender<bool>>,
    secret: Option<tokio::sync::oneshot::Sender<Option<Vec<String>>>>,
}

/// Test (SSH, ADB): tries the draft, saved or not, and says on one line what
/// it found or which step failed. It saves nothing and runs nothing on the
/// device; a host key never seen, and a password or passphrase, are asked
/// under the button (the secret is not kept). It runs off the UI thread.
fn test_row(v: View, w: Ws, n: &str) -> View {
    let note = signal(Note::None);
    let asking: Signal<Option<TestAsk>> = signal(None);
    let replies: std::sync::Arc<std::sync::Mutex<TestReplies>> = Default::default();
    let name = n.to_string();
    let r = replies.clone();
    let test = super::tab::button("Test", "set-test", false, move || {
        if matches!(note.get_untracked(), Note::Working(_)) {
            return;
        }
        let Some(d) = draft(w, &name) else { return };
        // What Add would refuse about where to reach it is said the same way, and nothing is tried.
        if !check_reach(w, &name, &d) {
            return note.set(Note::None);
        }
        test_device(w, d, note, asking, r.clone());
    });
    let secret = signal(String::new());
    let question = dynamic(move || match asking.get() {
        None => view(),
        Some(TestAsk::HostKey { at, fingerprint }) => {
            let (r1, r2) = (replies.clone(), replies.clone());
            let answer = move |r: &std::sync::Arc<std::sync::Mutex<TestReplies>>, yes: bool| {
                if let Some(tx) = r.lock().unwrap().key.take() {
                    let _ = tx.send(yes);
                }
                asking.set(None);
            };
            let answer2 = answer.clone();
            view()
                .gap(px(sp::SM))
                .pt(px(sp::SM))
                .max_w(px(FORM_MAX_W))
                .test_id("set-test-hostkey")
                .child(text(format!("{at} has not been seen before. Its key is {fingerprint}. Trust it?")).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())))
                .child(
                    view()
                        .flex_row()
                        .gap(px(sp::MD))
                        .child(super::tab::button("Trust it", "set-test-trust", true, move || answer(&r1, true)))
                        .child(super::tab::button("Refuse", "set-test-refuse", false, move || answer2(&r2, false))),
                )
        }
        Some(TestAsk::Secret { title, prompt }) => {
            secret.set(String::new());
            let (r1, r2, r3) = (replies.clone(), replies.clone(), replies.clone());
            let send = move |r: &std::sync::Arc<std::sync::Mutex<TestReplies>>, v: Option<String>| {
                if let Some(tx) = r.lock().unwrap().secret.take() {
                    let _ = tx.send(v.map(|v| vec![v]));
                }
                asking.set(None);
            };
            let (send2, send3) = (send.clone(), send.clone());
            view()
                .gap(px(sp::SM))
                .pt(px(sp::SM))
                .max_w(px(FORM_MAX_W))
                .test_id("set-test-ask")
                .child(text(title).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())))
                .child(
                    view()
                        .flex_row()
                        .gap(px(sp::MD))
                        .child(
                            input()
                                .flex_1()
                                .h(px(size::SMALL_BAR_H))
                                .px(px(sp::MD))
                                .rounded(px(radius::MD))
                                .border_1()
                                .border_color(rgb(pal::ACCENT_BORDER.get()))
                                .font_family(crate::kit::mono_family())
                                .text_size(px(font::MD))
                                .masked(true)
                                .label(prompt)
                                .value(secret)
                                .auto_focus(true)
                                .on_change(move |s: &str| secret.set(s.to_string()))
                                .on_submit(move |s: &str| send3(&r3, Some(s.to_string())))
                                .test_id("set-test-secret"),
                        )
                        .child(super::tab::button("Continue", "set-test-secret-go", true, move || send(&r1, Some(secret.get_untracked()))))
                        .child(super::tab::button("Cancel", "set-test-secret-cancel", false, move || send2(&r2, None))),
                )
        }
    });
    v.child(section("Test")).child(beside(view().flex_row().child(test), note, "set-test-result")).child(question)
}

/// Runs Test on `d` (the draft) off the UI thread, and says on `note` what
/// came of it. The questions it asks go to `asking`, their answers back
/// through `replies`.
fn test_device(w: Ws, d: Device, note: Signal<Note>, asking: Signal<Option<TestAsk>>, replies: std::sync::Arc<std::sync::Mutex<TestReplies>>) {
    use crate::device::ConnEvent;
    let at = if d.kind == Kind::Adb && !d.adb_serial.trim().is_empty() { d.adb_serial.trim().to_string() } else { format!("{}:{}", d.host.trim(), d.port) };
    note.set(Note::Working(format!("Testing {at}…")));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ConnEvent>();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let over = done.clone();
    w.root.run(|| {
        spawn(async move {
            while let Some(ev) = rx.recv().await {
                // The result came first: what is left is not shown.
                if over.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                match ev {
                    ConnEvent::Step(t) => note.set(Note::Working(t)),
                    ConnEvent::Ask { title, prompts, reply } => {
                        replies.lock().unwrap().secret = Some(reply);
                        let prompt = prompts.first().map(|p| p.0.clone()).unwrap_or_else(|| "Answer".to_string());
                        asking.set(Some(TestAsk::Secret { title, prompt }));
                    }
                    ConnEvent::HostKey { fingerprint, reply } => {
                        replies.lock().unwrap().key = Some(reply);
                        asking.set(Some(TestAsk::HostKey { at: at.clone(), fingerprint }));
                    }
                    ConnEvent::Ready(_) | ConnEvent::Failed(_) => {}
                }
            }
        })
    });
    w.root.run(|| {
        spawn(async move {
            let r = blocking(move || crate::device::remote().probe(&d, tx)).await.unwrap_or_else(|e| Err(e.to_string()));
            done.store(true, std::sync::atomic::Ordering::SeqCst);
            asking.set(None);
            note.set(match r {
                Ok(said) => Note::Done(said),
                Err(e) => Note::Failed(e),
            });
        })
    });
}

/// Sign in (SSH): the way, its note, and whether the device asks more.
fn sign_in(v: View, w: Ws, n: &str, d: &Device) -> View {
    let ways = [SignIn::Agent, SignIn::Key, SignIn::Password]
        .iter()
        .map(|&s| {
            let n = n.to_string();
            (s.label().to_string(), d.sign_in == s, format!("set-signin-{}", s.label().to_lowercase().replace(' ', "-")), Box::new(move || edit(w, &n, |d| d.sign_in = s)) as Box<dyn Fn()>)
        })
        .collect();
    let mut v = v.child(section("Sign in")).child(segments(ways));
    v = v.child(view().min_h(px(sp::SM + HINT_LINE_H)).test_id("set-signin-note").child(match d.sign_in {
        SignIn::Agent => view().pt(px(sp::SM)).child(text("The private key stays in the agent; the app only asks it to sign.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get()))),
        SignIn::Key => view()
            .pt(px(sp::MD))
            .gap(px(sp::XS))
            .child(super::ssh_fill::key_row(w, n, field(w, n, "Key file", "set-key", true, |d| d.key_path.clone(), |d, s| d.key_path = s.to_string())))
            .child(text("If the key has a passphrase, the app asks for it when connecting.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get()))),
        SignIn::Password => view().pt(px(sp::SM)).child(text("Asked when connecting; kept in the Keychain only if you say so there.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get()))),
    }));
    let n2 = n.to_string();
    // Reconnecting by itself is the normal case and needs no words: only the switch on says that it stops.
    let (line, color) = if d.asks {
        ("Answers are never stored, so this device never reconnects by itself: after a lost connection it waits for you to press Retry.", pal::WARN_TEXT.get())
    } else {
        ("Such as a one-time code. Answers are never stored.", pal::HINT.get())
    };
    v.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(sp::LG))
            .pt(px(sp::LG))
            .cursor_pointer()
            .test_id("set-asks")
            .on_press(move || edit(w, &n2, |d| d.asks = !d.asks))
            .child(switch(d.asks))
            .child(view().flex_1().min_w(px(0.0)).child(ui("Device asks more questions after sign-in").text_color(rgb(pal::FG.get()))).child(view().test_id("set-asks-line").child(text(line).font_family(SANS).text_size(px(font::SM)).text_color(rgb(color))))),
    )
}

/// The Jump Server menu and its trigger share this width: room for a name and its `user@host`.
const ROUTE_MENU_W: f32 = 320.0;
/// The menu shows this many Devices before it scrolls; with more SSH Devices than this it has a filter.
const ROUTE_MENU_ROWS: usize = 8;
/// A hop count past which the route line stops following Jump Servers (`MAX_JUMPS` is 4).
const ROUTE_LINE_HOPS: usize = 16;

/// Why `other` cannot be the Jump Server of the Device `name`: it is that Device, or it already
/// goes through it (a loop). `None` when it can.
fn jump_blocked(list: &[Device], name: &str, other: &str) -> Option<&'static str> {
    if other == name {
        return Some("this Device");
    }
    let mut cur = other;
    for _ in 0..=list.len() {
        let Some(next) = list.iter().find(|o| o.name == cur).and_then(|o| o.jump.as_deref()) else { return None };
        if next == name {
            return Some("goes through this Device");
        }
        cur = next;
    }
    None
}

/// Where a Jump Server is reached, in the route line: `user@host`, with the port when it is not 22.
fn hop_at(d: &Device) -> String {
    let at = if d.user.is_empty() { d.host.clone() } else { format!("{}@{}", d.user, d.host) };
    if d.port == 22 { at } else { format!("{at}:{}", d.port) }
}

/// The route line as hops, each a run of (text, faint) pieces: this computer, the Jump Servers from
/// the outermost in, then `d`'s own address, where it goes (`user@host:port`; "(host)" faint while
/// Host is empty). Built from addresses, not names.
fn route_hops(list: &[Device], d: &Device, this: &str) -> Vec<Vec<(String, bool)>> {
    let mut jumps: Vec<Vec<(String, bool)>> = Vec::new();
    let mut seen: Vec<&str> = vec![d.name.as_str()];
    let mut cur = d.jump.as_deref();
    while let Some(j) = cur {
        if seen.contains(&j) || jumps.len() >= ROUTE_LINE_HOPS {
            break;
        }
        seen.push(j);
        match list.iter().find(|o| o.name == j) {
            Some(o) => {
                jumps.push(vec![(hop_at(o), false)]);
                cur = o.jump.as_deref();
            }
            None => {
                jumps.push(vec![(j.to_string(), true)]);
                break;
            }
        }
    }
    jumps.reverse();
    let last = if d.host.is_empty() {
        let mut parts = Vec::new();
        if !d.user.is_empty() {
            parts.push((format!("{}@", d.user), false));
        }
        parts.push(("(host)".to_string(), true));
        parts
    } else if d.user.is_empty() {
        vec![(format!("{}:{}", d.host, d.port), false)]
    } else {
        vec![(format!("{}@{}:{}", d.user, d.host, d.port), false)]
    };
    let mut hops = vec![vec![(this.to_string(), false)]];
    hops.extend(jumps);
    hops.push(last);
    hops
}

/// Route (SSH): a Jump Server, or none: a menu under its trigger (None (direct) first, then the SSH
/// Devices by name with their `user@host`, a filter when there are many; the ones that would loop
/// are greyed), and the route line from addresses.
fn route(v: View, w: Ws, n: &str, d: &Device) -> View {
    let key = n.to_string();
    let open = w.dev.route_menu;
    if open.with_untracked(|o| o.as_deref() == Some(n)) {
        open.set(None);
    }
    let anchor = element_ref();
    let current = match &d.jump {
        None => ("None (direct)".to_string(), String::new()),
        Some(j) => (j.clone(), w.dev.list.with_untracked(|l| l.iter().find(|o| o.name == *j).map(hop_at).unwrap_or_default())),
    };
    let kt = key.clone();
    let trigger = row_btn()
        .w(px(ROUTE_MENU_W))
        .h(px(size::SMALL_BAR_H))
        .px(px(sp::MD))
        .gap(px(sp::SM))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .element_ref(&anchor)
        .label(format!("Jump Server: {}", current.0))
        .test_id("set-route-menu")
        .on_press(move || {
            let shown = open.with_untracked(|o| o.as_deref() == Some(kt.as_str()));
            open.set(if shown { None } else { Some(kt.clone()) });
        })
        .child(ui(current.0).flex_shrink(1.0).min_w(px(0.0)).number_of_lines(1u32).text_color(rgb(pal::FG.get())))
        .child(view().flex_1().min_w(px(0.0)).child(mono(current.1).text_size(px(font::CAP)).number_of_lines(1u32).text_color(rgb(pal::FAINT.get()))))
        .child(icon(ic::CHEV_DOWN, size::ICON_SM).text_color(rgb(pal::FAINT.get())));

    let km = key.clone();
    let on = computed(move || open.with(|o| o.as_deref() == Some(km.as_str())));
    let ks = key.clone();
    let current_jump = d.jump.clone();
    let menu = when(move || on.get(), move || {
        if ks != ADDING {
            let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
            on_key_with("escape", always, move |_| open.set(None));
        }
        let all: Vec<Device> = w.dev.list.with_untracked(|l| l.iter().filter(|o| o.kind == Kind::Ssh).cloned().collect());
        let blocked: Vec<Option<&'static str>> = w.dev.list.with_untracked(|l| all.iter().map(|o| jump_blocked(l, &ks, &o.name)).collect());
        let many = all.len() > ROUTE_MENU_ROWS;
        let q = signal(String::new());
        let (kn, cj) = (ks.clone(), current_jump.clone());
        let rows = dynamic(move || {
            let words = q.get().to_lowercase();
            let mut list = view().py(px(sp::XS));
            let mut count = 0usize;
            let item = |label: String, hint: String, id: String, on: bool, go: Option<Box<dyn Fn()>>| {
                let row = row_btn().h(px(size::ROW_H)).px(px(sp::LG)).gap(px(sp::MD)).bg(soft_ground(on)).label(label.clone()).test_id(&id);
                let row = match go {
                    Some(go) => row.on_press(move || go()),
                    None => row.opacity(alpha::DISABLED).accessibility_state(AccessibilityState { disabled: true, ..AccessibilityState::default() }),
                };
                row.child(ui(label).flex_shrink(1.0).min_w(px(0.0)).number_of_lines(1u32).text_color(rgb(pal::FG.get())))
                    .child(view().flex_1().min_w(px(0.0)).child(mono(hint).text_size(px(font::CAP)).number_of_lines(1u32).text_color(rgb(pal::FAINT.get()))))
            };
            if words.is_empty() {
                let k = kn.clone();
                list = list.child(item("None (direct)".to_string(), String::new(), "set-jump-none".to_string(), cj.is_none(), Some(Box::new(move || {
                    open.set(None);
                    edit(w, &k, |d| d.jump = None);
                }))));
                count += 1;
                let k = kn.clone();
                list = list.child(item("Add new Jump Server…".to_string(), "a new SSH Device".to_string(), "set-newjump-item".to_string(), false, Some(Box::new(move || {
                    open.set(None);
                    super::jump_new::open(w, &k);
                }))));
                count += 1;
            }
            for (o, why) in all.iter().zip(blocked.iter()) {
                let at = hop_at(o);
                if !words.split_whitespace().all(|x| o.name.to_lowercase().contains(x) || at.to_lowercase().contains(x)) {
                    continue;
                }
                let (k, name) = (kn.clone(), o.name.clone());
                let go: Option<Box<dyn Fn()>> = match why {
                    Some(_) => None,
                    None => Some(Box::new(move || {
                        open.set(None);
                        let name = name.clone();
                        edit(w, &k, move |d| d.jump = Some(name));
                    })),
                };
                let hint = why.map(str::to_string).unwrap_or(at);
                list = list.child(item(o.name.clone(), hint, format!("set-jump-{}", o.name), cj.as_deref() == Some(o.name.as_str()), go));
                count += 1;
            }
            if count == 0 {
                list = list.child(view().h(px(size::ROW_H)).px(px(sp::LG)).justify_center().child(ui("No SSH Device matches").text_color(rgb(pal::FAINT.get()))));
                count = 1;
            }
            scroll().h(px(count.min(ROUTE_MENU_ROWS) as f32 * size::ROW_H + 2.0 * sp::XS)).child(list)
        });
        let mut card = view().w(px(ROUTE_MENU_W)).rounded(px(radius::LG)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::BG.get())).test_id("set-route-list");
        if many {
            card = card.child(view().px(px(sp::XS)).pt(px(sp::XS)).child(
                input()
                    .h(px(size::SMALL_BAR_H))
                    .px(px(sp::MD))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(pal::LINE.get()))
                    .bg(rgb(pal::BG.get()))
                    .font_family(SANS)
                    .text_size(px(font::MD))
                    .label("Filter Jump Servers")
                    .placeholder("Filter: name or address")
                    .value(q)
                    .on_change(move |s: &str| q.set(s.to_string()))
                    .auto_focus(true)
                    .test_id("set-route-filter"),
            ));
        }
        overlay()
            .anchor(&anchor)
            .placement(Placement::Bottom)
            .align(Align::Start)
            .offset(Points(sp::XS))
            .on_press_outside(move |_: &Point<Points>| open.set(None))
            .child(card.child(rows))
    });

    let nr = n.to_string();
    let line = dynamic(move || {
        let Some(d) = draft(w, &nr) else { return view() };
        let hops = w.dev.list.with(|l| route_hops(l, &d, crate::os_words::this_computer_here()));
        let mut row = view().flex_row().flex_wrap().items_center().gap(px(sp::SM)).pt(px(sp::SM)).test_id("set-route");
        for (i, hop) in hops.into_iter().enumerate() {
            if i > 0 {
                row = row.child(mono("→").text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
            }
            let mut one = view().flex_row();
            for (t, faint) in hop {
                one = one.child(mono(t).text_size(px(font::SM)).text_color(rgb(if faint { pal::FAINT.get() } else { pal::MUTED.get() })));
            }
            row = row.child(one);
        }
        row
    });
    v.child(section("Route")).child(view().child(trigger).child(menu)).child(line).child(super::jump_new::panel(w, n))
}

/// Default Logs: paths or globs ticked when the Device is opened without a path.
fn default_logs(v: View, w: Ws, n: &str) -> View {
    v.child(section("Default Logs"))
        .child(field(w, n, "Paths or globs, comma-separated", "set-default-logs", true, |d| d.default_logs.clone(), |d, s| d.default_logs = s.to_string()))
}

/// Variables: the Device Variables, one `name = value` a line. A Terminal
/// Command run on this Device gets `{name}` filled with the value instead of
/// asking for it. What is typed stays in the field; the draft takes the good
/// lines, and every line not kept is named under it (the first three, then
/// how many more), so reopening shows nothing the user was not warned of.
/// The text follows the draft: what another part of the form writes to the
/// Variables (the Default app chips set `package`), a Revert and a Refresh
/// show here; while the draft already holds what the text says, the text is
/// left alone (a typed comment or a line not kept stays).
fn variables(v: View, w: Ws, n: &str) -> View {
    let typed = signal(draft(w, n).map(|d| vars_text(&d.variables)).unwrap_or_default());
    let nf = n.to_string();
    effect(move || {
        let Some(d) = draft(w, &nf) else { return };
        if parse_vars(&typed.get_untracked()).0 != d.variables {
            typed.set(vars_text(&d.variables));
        }
    });
    let n2 = n.to_string();
    let field = input()
        .multiline(true)
        .w_full()
        .min_h(px(VARS_MIN_H))
        .px(px(sp::MD))
        .py(px(sp::SM))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .font_family(crate::kit::mono_family())
        .text_size(px(font::MD))
        .placeholder("name = value")
        .label("Variables, one name = value a line")
        .value(typed)
        .on_change(move |s: &str| {
            typed.set(s.to_string());
            let (vars, _) = parse_vars(s);
            edit(w, &n2, move |d| d.variables = vars);
        })
        .test_id("set-vars");
    let line = dynamic(move || {
        let said = not_kept_text(&parse_vars(&typed.get()).1);
        let mut v = view().test_id("set-vars-line");
        if said.is_empty() {
            return v;
        }
        v = v.pt(px(sp::SM));
        for (i, s) in said.into_iter().enumerate() {
            v = v.child(view().test_id(&format!("set-vars-not-kept-{i}")).child(text(s).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get()))));
        }
        v
    });
    v.child(section_help("Variables", "A Terminal Command run on this Device fills {name} with its value. For example: log_dir = /srv/api/logs")).child(field).child(line)
}

/// A chip: `base` (a plain view, or a pressable one) as the pill the form's chips share (Tags,
/// the Default apps, the `~/.ssh/config` Hosts).
pub(super) fn chip_pill(base: View) -> View {
    base.flex_row().items_center().gap(px(sp::XS)).h(px(size::BTN_SM)).px(px(sp::MD)).rounded(px(radius::FULL)).bg(rgb(pal::CHROME.get()))
}

/// The close mark at the end of a chip.
fn chip_x(label: &str, id: &str, go: impl Fn() + 'static) -> View {
    view().cursor_pointer().label(label.to_string()).test_id(id).on_press(go).child(icon(ic::CLOSE, TAG_X).text_color(rgb(pal::MUTED.get())))
}

/// Tags (no Device Group: the dock is flat): chips and a field to add one.
fn tags(v: View, w: Ws, n: &str, d: &Device) -> View {
    let mut chips = view().flex_row().flex_wrap().gap(px(sp::SM)).items_center();
    for t in d.tags.clone() {
        let n = n.to_string();
        let t2 = t.clone();
        chips = chips.child(chip_pill(view()).child(ui(t.clone()).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get()))).child(chip_x(&format!("Remove {t}"), &format!("set-tag-x-{t}"), move || edit(w, &n, |d| d.tags.retain(|x| x != &t2)))));
    }
    let new_tag = signal(String::new());
    let n4 = n.to_string();
    chips = chips.child(
        input()
            .w(px(TAG_INPUT_W))
            .h(px(size::BTN_SM))
            .px(px(sp::SM))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(pal::LINE.get()))
            .font_family(SANS)
            .text_size(px(font::MONO))
            .placeholder("Add a tag")
            .value(new_tag)
            .on_change(move |s: &str| new_tag.set(s.to_string()))
            .on_submit(move |s: &str| {
                let t = s.trim().to_string();
                if !t.is_empty() {
                    edit(w, &n4, |d| {
                        if !d.tags.contains(&t) {
                            d.tags.push(t.clone())
                        }
                    });
                }
            })
            .test_id("set-tag-new"),
    );
    v.child(section("Tags")).child(chips)
}

/// Agents: the "Agents may use this Device" box (off by default; an agent
/// over MCP cannot change it). It only counts while Settings › Agents ›
/// Allow devices is on, which the line under it says. On a Device's own
/// Settings "Settings › Agents" opens that page (the draft is kept); in the
/// Add Device dialog it is plain text: the dialog covers the window, and
/// leaving it would drop the draft.
fn agents(v: View, w: Ws, n: &str, d: &Device, mode: Mode) -> View {
    let n2 = n.to_string();
    let allowed = w.set.prefs.with(|p| p.switch(crate::prefs::MCP_DEVICES));
    let lead = if allowed { "Allow devices is on in" } else { "Agents will see it once Allow devices is on in" };
    let note = |t: String| text(t).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get()));
    let line = if mode == Mode::Edit {
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .child(note(format!("{lead} ")))
            .child(text_btn("Settings › Agents", "set-agents-link", move || crate::settings::open(w, crate::prefs::SetPage::Agents)))
            .child(note(".".to_string()))
    } else {
        view().child(note(format!("{lead} Settings › Agents.")))
    };
    v.child(section("Agents"))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .cursor_pointer()
                .label("Agents may use this Device")
                .role(AccessibilityRole::Checkbox)
                .accessibility_state(AccessibilityState { checked: Some(if d.agents { Checked::True } else { Checked::False }), ..AccessibilityState::default() })
                .test_id("set-agents")
                .on_press(move || edit(w, &n2, |d| d.agents = !d.agents))
                .child(checkbox(d.agents, size::ICON, pal::ACCENT.get(), ic::CHECK))
                .child(ui("Agents may use this Device").text_color(rgb(pal::FG.get()))),
        )
        .child(line.pt(px(sp::SM)).test_id("set-agents-line"))
}

/// Remove (asks first).
fn remove(v: View, w: Ws, n: &str) -> View {
    let ask = signal(false);
    let n5 = n.to_string();
    v.child(section_help("Remove", "Log Spaces that read from this device keep the lines they already have.")).child(dynamic(move || {
        let n = n5.clone();
        if ask.get() {
            view()
                .flex_row()
                .gap(px(sp::MD))
                .items_center()
                .child(ui(format!("Delete {n}? This cannot be undone.")).text_color(rgb(pal::ERROR.get())))
                .child(super::tab::button("Delete", "set-delete-go", true, move || super::remove(w, &n)))
                .child(super::tab::button("Cancel", "set-delete-cancel", false, move || ask.set(false)))
        } else {
            view().flex_row().child(super::tab::button("Delete Device…", "set-delete", false, move || ask.set(true)))
        }
    }))
}

/// Refresh from config: the Device takes what its Host says now; the form shows it.
fn refresh(w: Ws, name: &str) {
    let mut store = Store::load();
    match store.refresh_from_config(name) {
        Ok(ch) if ch.is_empty() => w.say(format!("{name} is the same as ~/.ssh/config")),
        Ok(ch) => {
            w.dev.reload();
            w.dev.drafts.update(|m| {
                m.remove(name);
            });
            w.say(format!("Refreshed {name} from ~/.ssh/config: {}", ch.join(", ")));
        }
        Err(e) => w.say(e),
    }
}

fn save(w: Ws, name: &str) {
    let Some(d) = w.dev.drafts.with(|m| m.get(name).cloned()) else { return };
    if !check(w, name, &d) {
        return;
    }
    // Logcat defaults with an option refused, or apps with a layout that has no pid: not saved, and why.
    if d.kind == Kind::Adb {
        if let Some(why) = crate::live::logcat_advanced_ui::blocked_by(&d.logcat_advanced, "", &d.apps()) {
            return w.dev.form_error.set(Some(FormError { key: name.to_string(), text: why, field: None }));
        }
    }
    // The same save as "Devices: Edit Device" (renamed: its tab follows the new name).
    match super::cmds::save_device(w, name, &d, false) {
        Ok(()) => {
            w.dev.drafts.update(|m| {
                m.remove(name);
            });
            w.say(format!("Saved {}", d.name));
        }
        Err(e) => w.dev.form_error.set(Some(FormError { key: name.to_string(), text: e, field: None })),
    }
}

// ----- ADB: the devices adb sees, Enter by hand, pairing, the Logcat's defaults ----------

/// How an ADB Device is entered by hand: its serial (USB) or its address and port (Wi-Fi), never both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum By {
    Usb,
    Wifi,
}

/// What a Device points at, for the line under the list: its serial, else its address and port;
/// None while it has neither.
fn adb_points_at(d: &Device) -> Option<String> {
    let (serial, host) = (d.adb_serial.trim(), d.host.trim());
    if !serial.is_empty() {
        Some(format!("Serial {serial}"))
    } else if !host.is_empty() {
        Some(format!("Address {host}:{}", d.port))
    } else {
        None
    }
}

/// Which of the two a Device is entered by: its serial wins (it is what connecting uses first);
/// None while it has neither.
fn adb_entered_by(d: &Device) -> Option<By> {
    if !d.adb_serial.trim().is_empty() {
        Some(By::Usb)
    } else if !d.host.trim().is_empty() {
        Some(By::Wifi)
    } else {
        None
    }
}

/// The ADB form: the devices adb sees (the row the form points at is marked), what the form
/// points at, Enter by hand (a serial or an address and port), Pair with code…, Test, and the
/// Logcat: the buffers read when none are chosen (at least one) and the default apps (the
/// Device Variable `package`: one app, or several separated by commas).
fn adb_section(v: View, w: Ws, n: &str) -> View {
    use log_core::adb::Found;
    let found: Signal<Option<Result<Vec<Found>, String>>> = signal(None);
    let watch: std::rc::Rc<dyn Fn()> = {
        let name = n.to_string();
        std::rc::Rc::new(move || {
            found.set(None);
            if let Some(mut rx) = crate::device::remote().discover() {
                let name = name.clone();
                w.root.run(|| {
                    spawn(async move {
                        while let Some(list) = rx.recv().await {
                            // Settings closed: the list is no longer wanted (the tracker ends with it).
                            if !form_shown(w, &name) {
                                return;
                            }
                            // The body was made again (its list is a new one): this tracker ends with the old.
                            if !found.try_set(Some(list)) {
                                return;
                            }
                        }
                    })
                });
            }
        })
    };
    watch();
    let name = n.to_string();
    let picked = computed(move || draft(w, &name).map(|d| d.adb_serial.trim().to_string()).unwrap_or_default());
    let name = n.to_string();
    let hint = |t: String| text(t).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get()));
    let list = dynamic(move || {
        let picked = picked.get();
        let mut col = view().gap(px(sp::XXS)).test_id("set-adb-found");
        match found.get() {
            None => col = col.child(hint("Looking for devices…".to_string())),
            Some(Err(e)) => {
                let again = watch.clone();
                col = col
                    .child(text(e).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).test_id("set-adb-found-error"))
                    .child(hint("To fix it, install Android SDK Platform-Tools, or set Settings › Live & remote › ADB program. Then Try again.".to_string()).test_id("set-adb-found-fix"))
                    .child(view().flex_row().pt(px(sp::SM)).child(super::tab::button("Try again", "set-adb-retry", false, move || again())));
            }
            Some(Ok(l)) if l.is_empty() => col = col.child(hint("adb sees no device. Plug one in with USB debugging on (Settings › Developer options), or pair one over Wi-Fi below.".to_string())),
            Some(Ok(l)) => {
                for f in l {
                    let n = name.clone();
                    let (serial, model) = (f.serial.clone(), f.display_model());
                    let on = !picked.is_empty() && picked == serial;
                    let mark = view().w(px(size::ICON)).h(px(size::ICON)).flex_none();
                    let mark = if on { mark.child(icon(ic::CHECK, size::ICON).text_color(rgb(pal::ACCENT.get()))) } else { mark };
                    col = col.child(
                        row_btn()
                            .gap(px(sp::MD))
                            .px(px(sp::MD))
                            .py(px(sp::XS))
                            .rounded(px(radius::MD))
                            .bg(soft_ground(on))
                            .label(format!("Use {model} ({serial})"))
                            .accessibility_state(AccessibilityState { selected: on, ..AccessibilityState::default() })
                            .test_id(&format!("set-adb-found-{serial}"))
                            .on_press(move || {
                                let (serial, model) = (serial.clone(), model.clone());
                                edit(w, &n, move |d| {
                                    d.adb_serial = serial;
                                    d.host.clear();
                                    // A Device not named yet takes the model's name.
                                    if d.name.trim().is_empty() {
                                        d.name = log_core::adb::devices::device_name_from_model(&model);
                                    }
                                })
                            })
                            .child(mark)
                            .child(ui(f.display_model()).text_color(rgb(if on { pal::ACCENT.get() } else { pal::FG.get() })))
                            .child(mono(format!("{} · {} · {}", f.serial, f.reach.label(), f.state.words())).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get()))),
                    );
                }
            }
        }
        col
    });

    let draft_now = draft(w, n);
    let by = signal(draft_now.as_ref().and_then(adb_entered_by).unwrap_or(By::Usb));
    let open = signal(draft_now.as_ref().is_some_and(|d| adb_entered_by(d).is_some()));
    {
        // Another way to the same fields (a press on a row, Revert, Pair with code…) moves the switch with them.
        let name = n.to_string();
        effect(move || {
            let Some(now) = draft(w, &name).as_ref().and_then(adb_entered_by) else { return };
            if by.get_untracked() != now {
                by.set(now);
            }
        });
    }
    let summary = {
        let name = n.to_string();
        dynamic(move || {
            let asked = w.dev.form_error.with(|e| e.as_ref().is_some_and(|e| e.key == name && e.field == Some("set-adb-serial")));
            let (words, color) = match draft(w, &name).as_ref().and_then(adb_points_at) {
                Some(at) => (format!("This Device connects to: {at}"), pal::FG2.get()),
                None => ("Nothing picked yet. Pick a device above, or enter it by hand.".to_string(), if asked { pal::ERROR.get() } else { pal::HINT.get() }),
            };
            view().pt(px(sp::SM)).test_id("set-adb-summary").child(text(words).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(color)))
        })
    };
    let by_hand = {
        let name = n.to_string();
        dynamic(move || {
            let (shown, now) = (open.get(), by.get());
            // The fields read the draft: only a switch or a reveal makes this again, not a keystroke.
            untracked(|| {
                let toggle = view().flex_row().pt(px(sp::SM)).child(text_btn(if shown { "Hide" } else { "Enter by hand" }, "set-adb-by-hand", move || open.set(!open.get_untracked())));
                if !shown {
                    return view().child(toggle);
                }
                let (usb, wifi) = (name.clone(), name.clone());
                let port = Device::new("", Kind::Adb).port;
                let choose = segments(vec![
                    (
                        "USB serial".to_string(),
                        now == By::Usb,
                        "set-adb-by-usb".to_string(),
                        Box::new(move || {
                            edit(w, &usb, |d| {
                                d.host.clear();
                                if d.port == 0 {
                                    d.port = port;
                                }
                            });
                            by.set(By::Usb);
                        }) as Box<dyn Fn()>,
                    ),
                    (
                        "Wi-Fi address".to_string(),
                        now == By::Wifi,
                        "set-adb-by-wifi".to_string(),
                        Box::new(move || {
                            edit(w, &wifi, |d| {
                                d.adb_serial.clear();
                                if d.port == 0 {
                                    d.port = port;
                                }
                            });
                            by.set(By::Wifi);
                        }) as Box<dyn Fn()>,
                    ),
                ]);
                let fields = match now {
                    By::Usb => view().child(view().flex_row().child(field(w, &name, "Serial *", "set-adb-serial", true, |d| d.adb_serial.clone(), |d, s| d.adb_serial = s.to_string()))),
                    By::Wifi => view()
                        .child(
                            view()
                                .flex_row()
                                .gap(px(sp::LG))
                                .child(field(w, &name, "Address *", "set-host", true, |d| d.host.clone(), |d, s| d.host = s.to_string()))
                                .child(field(w, &name, "Port *", "set-port", true, |d| d.port.to_string(), |d, s| d.port = port_of(s))),
                        )
                        .child(hint("The port is the one Wireless debugging shows under its address, not the pairing port.".to_string()).pt(px(sp::SM))),
                };
                view().gap(px(sp::SM)).child(toggle).child(choose).child(fields)
            })
        })
    };
    let v = v
        .child(section("Devices adb sees"))
        .child(list)
        .child(summary)
        .child(by_hand);
    let v = pair_section(v, w, n, by, open);
    let v = test_row(v, w, n);
    logcat_defaults(v, w, n)
}

/// Pair with code…: the address and port of Wireless debugging's "Pair
/// device with pairing code", the code, and what pairing said. A program
/// of another version than the running server asks first. Once paired, the
/// device is looked up by mDNS and the form's Address and Port take its
/// connect endpoint (and Enter by hand shows them).
fn pair_section(v: View, w: Ws, n: &str, by: Signal<By>, hand: Signal<bool>) -> View {
    let open = signal(false);
    let (addr, code) = (signal(String::new()), signal(String::new()));
    let note = signal(Note::None);
    let ask: Signal<Option<String>> = signal(None);
    let go: std::rc::Rc<dyn Fn(bool)> = {
        let name = n.to_string();
        std::rc::Rc::new(move |sure: bool| {
            use crate::device::PairError;
            let (a, c) = (addr.get_untracked().trim().to_string(), code.get_untracked().trim().to_string());
            if a.is_empty() || c.is_empty() {
                return note.set(Note::Failed("Type the address and port, and the code".into()));
            }
            note.set(Note::Working(format!("Pairing with {a}…")));
            ask.set(None);
            let name = name.clone();
            w.root.run(|| {
                spawn(async move {
                    let r = blocking(move || crate::device::remote().pair(&a, &c, sure)).await.unwrap_or_else(|e| Err(PairError::Failed(e.to_string())));
                    match r {
                        Ok(paired) => {
                            code.set(String::new());
                            match paired.connect {
                                Some((host, port)) => {
                                    let at = format!("{host}:{port}");
                                    edit(w, &name, move |d| {
                                        d.adb_serial.clear();
                                        d.host = host;
                                        d.port = port;
                                    });
                                    by.set(By::Wifi);
                                    hand.set(true);
                                    note.set(Note::Done(format!("{}. Address and Port are filled from what adb found: {at}", paired.said)));
                                }
                                None => note.set(Note::Done(format!("{}. adb did not find its connect address: enter the Address and the Port that Wireless debugging shows.", paired.said))),
                            }
                        }
                        Err(PairError::Ask(q)) => {
                            note.set(Note::None);
                            ask.set(Some(q));
                        }
                        Err(PairError::Failed(e)) => note.set(Note::Failed(e)),
                    }
                })
            });
        })
    };
    let body = dynamic(move || {
        if !open.get() {
            return view().pt(px(sp::MD)).child(beside(view().flex_row().child(super::tab::button("Pair with code…", "set-adb-pair-open", false, move || open.set(true))), note, "set-adb-pair-note"));
        }
        let input_of = |sig: Signal<String>, label: &str, place: &str, id: &str| {
            input()
                .flex_1()
                .h(px(size::SMALL_BAR_H))
                .px(px(sp::MD))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .bg(rgb(pal::BG.get()))
                .font_family(crate::kit::mono_family())
                .text_size(px(font::MD))
                .label(label.to_string())
                .placeholder(place.to_string())
                .value(sig)
                .on_change(move |s: &str| sig.set(s.to_string()))
                .test_id(id)
        };
        let (pair, anyway) = (go.clone(), go.clone());
        let mut p = view()
            .gap(px(sp::SM))
            .pt(px(sp::MD))
            .test_id("set-adb-pair")
            .child(view().flex_row().gap(px(sp::LG)).child(input_of(addr, "Address and port", "192.168.1.23:37000", "set-adb-pair-addr")).child(input_of(code, "Pairing code", "123456", "set-adb-pair-code")))
            .child(beside(
                view().flex_row().gap(px(sp::MD)).child(super::tab::button("Pair", "set-adb-pair-go", true, move || pair(false))).child(super::tab::button("Close", "set-adb-pair-close", false, move || open.set(false))),
                note,
                "set-adb-pair-note",
            ));
        if let Some(q) = ask.get() {
            p = p.child(
                view()
                    .gap(px(sp::SM))
                    .test_id("set-adb-pair-ask")
                    .child(text(q).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())))
                    .child(view().flex_row().gap(px(sp::MD)).child(super::tab::button("Pair anyway", "set-adb-pair-anyway", false, move || anyway(true))).child(super::tab::button("Cancel", "set-adb-pair-cancel", false, move || ask.set(None)))),
            );
        }
        p
    });
    v.child(section_help("Pair with code", "For Wireless debugging (Android 11 and newer): on the phone, Wireless debugging › Pair device with pairing code. Once paired, its Address and Port are filled in.")).child(body)
}

thread_local! {
    /// "Logcat settings…" of Files asked for the form to show its Logcat part when it is built.
    static REVEAL_LOGCAT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The next form built scrolls to its Logcat part ("Logcat settings…" of the Logcat row in Files).
pub(super) fn reveal_logcat_when_built() {
    REVEAL_LOGCAT.with(|r| r.set(true));
}

/// The Logcat's defaults: the buffers a Logcat reads when none are chosen
/// (at least one ticked), and the default app.
fn logcat_defaults(v: View, w: Ws, n: &str) -> View {
    use crate::devices::adb_tab::BUFFERS;
    let name = n.to_string();
    let ticks = dynamic(move || {
        let d = draft(w, &name).unwrap_or_else(|| Device::new(&name, Kind::Adb));
        let now: Vec<String> = if d.logcat_buffers.is_empty() { crate::device::adb::DEFAULT_BUFFERS.iter().map(|s| s.to_string()).collect() } else { d.logcat_buffers.clone() };
        let mut row = view().flex_row().flex_wrap().gap(px(sp::SM)).test_id("set-adb-buffers");
        for b in BUFFERS {
            let on = now.iter().any(|x| x == b);
            let (n, now) = (name.clone(), now.clone());
            row = row.child(
                row_btn()
                    .gap(px(sp::XS))
                    .px(px(sp::SM))
                    .py(px(sp::XS))
                    .label(format!("Read the {b} buffer"))
                    .test_id(&format!("set-adb-buffer-{b}"))
                    .on_press(move || {
                        let mut next = now.clone();
                        if let Some(i) = next.iter().position(|x| x == b) {
                            if next.len() == 1 {
                                return;
                            }
                            next.remove(i);
                        } else {
                            next.push(b.to_string());
                        }
                        let ordered: Vec<String> = BUFFERS.iter().filter(|x| next.iter().any(|y| y == *x)).map(|s| s.to_string()).collect();
                        let defaults: Vec<String> = crate::device::adb::DEFAULT_BUFFERS.iter().map(|s| s.to_string()).collect();
                        edit(w, &n, move |d| d.logcat_buffers = if ordered == defaults { Vec::new() } else { ordered });
                    })
                    .child(checkbox(on, size::ICON, pal::ACCENT.get(), ic::CHECK))
                    .child(mono(b).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get()))),
            );
        }
        row
    });
    // Where "Logcat settings…" of Files brings the page to.
    let at = element_ref();
    if REVEAL_LOGCAT.with(|r| r.replace(false)) {
        let at = at.clone();
        set_timeout(std::time::Duration::from_millis(REVEAL_WAIT_MS), move || at.reveal(nsh_core::RevealOptions::default().vertical(nsh_core::ScrollAlignment::Nearest).animated(false)));
    }
    // Advanced… (folded unless the Device has options): what a new Logcat of it starts with.
    use crate::live::logcat_advanced_ui as adv_ui;
    let adv = adv_ui::AdvState::new();
    if let Some(d) = draft(w, n) {
        adv.load(&d.logcat_advanced);
        adv.open.set(!d.logcat_advanced.is_default());
    }
    // The fields follow the draft (a Revert puts the saved options back); what is typed stays while the draft says the same.
    let nf = n.to_string();
    effect(move || {
        let Some(d) = draft(w, &nf) else { return };
        if d.logcat_advanced != adv.get_untracked() {
            adv.load(&d.logcat_advanced);
        }
    });
    // The Default app is greyed, never hidden, while the layout has no pid on its lines.
    let na = n.to_string();
    let app = adv_ui::app_greyed(adv, "set-adb-app", move || default_app(w, &na));
    let nb = n.to_string();
    let blocked = dynamic(move || {
        let apps = draft(w, &nb).map(|d| d.apps()).unwrap_or_default();
        match adv_ui::apps_need_pid(&adv.get(), &apps) {
            Some(why) => view().pt(px(sp::XS)).test_id("set-adb-blocked").child(text(why).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get()))),
            None => view(),
        }
    });
    let nr = n.to_string();
    let window = crate::live::limits(w).window.min(u32::MAX as usize) as u32;
    let nc = n.to_string();
    let advanced = adv_ui::part(
        adv,
        "set-adb-adv",
        adv_ui::Reads::of(w, n),
        move |a: &log_core::adb::advanced::LogcatAdvanced| {
            let buffers = draft(w, &nr).map(|d| d.logcat().buffers_arg()).unwrap_or_else(|| crate::device::LogcatSpec::default().buffers_arg());
            adv_ui::runs_line(&buffers, window, a)
        },
        move || {
            let a = adv.get_untracked();
            edit(w, &nc, move |d| d.logcat_advanced = a);
        },
    );
    v.child(section_help("Logcat", "Logcat shows only these apps' lines when opened. Leave empty for every app.").element_ref(&at).test_id("set-adb-logcat"))
        .child(ticks)
        .child(view().pt(px(sp::MD)).child(app))
        .child(blocked)
        .child(view().pt(px(sp::SM)).child(advanced))
}

/// How many of the device's apps the Default app field offers at once.
const APPS_SUGGESTED: usize = 8;

/// What the Default app field knows of the apps on the device the form points at.
#[derive(Clone, PartialEq)]
enum Apps {
    /// Not asked yet: the field asks when it is focused or typed in.
    Idle,
    Asking,
    Found(Vec<String>),
    Failed(String),
}

/// The Default app field: the apps chosen as chips (stored as the Device Variable `package`,
/// comma-separated, the first one used by the Android commands), a field to type one more (a
/// comma, a space or Enter takes it), and the device's apps, third-party first, filtered as typed.
/// The apps are read from the device the form points at (its serial or address), once per
/// target: an unreachable device says so quietly and typing still works.
fn default_app(w: Ws, n: &str) -> View {
    use crate::device::adb::parse_packages;
    let name = n.to_string();
    let typed = signal(String::new());
    let lookup: Signal<(String, Apps)> = signal((String::new(), Apps::Idle));
    let add = {
        let name = name.clone();
        move |apps: Vec<String>| {
            edit(w, &name, move |d| {
                let mut all = d.apps();
                for a in apps {
                    if !all.contains(&a) {
                        all.push(a);
                    }
                }
                d.set_app(&all.join(", "));
            })
        }
    };
    let ask = {
        let name = name.clone();
        move |retry: bool| {
            let Some(d) = draft(w, &name) else { return };
            let at = format!("{}|{}|{}", d.adb_serial.trim(), d.host.trim(), d.port);
            let (was, state) = lookup.get_untracked();
            if was == at && state != Apps::Idle && (!retry || !matches!(state, Apps::Failed(_))) {
                return;
            }
            lookup.set((at.clone(), Apps::Asking));
            let name = name.clone();
            w.root.run(|| {
                spawn(async move {
                    let r = blocking(move || crate::device::remote().draft_packages(&d)).await.unwrap_or_else(|e| Err(e.to_string()));
                    if !form_shown(w, &name) || lookup.with_untracked(|l| l.0 != at) {
                        return;
                    }
                    lookup.set((at, match r {
                        Ok(apps) => Apps::Found(apps),
                        Err(e) => Apps::Failed(e),
                    }));
                })
            });
        }
    };
    let chips = {
        let name = name.clone();
        dynamic(move || {
            let d = draft(w, &name).unwrap_or_else(|| Device::new(&name, Kind::Adb));
            let mut row = view().flex_row().flex_wrap().gap(px(sp::SM)).items_center().test_id("set-adb-apps");
            for a in d.apps() {
                let (n, gone) = (name.clone(), a.clone());
                row = row.child(chip_pill(view()).test_id(&format!("set-adb-app-chip-{a}")).child(mono(a.clone()).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get()))).child(chip_x(
                    &format!("Remove {a}"),
                    &format!("set-adb-app-x-{a}"),
                    move || {
                        edit(w, &n, |d| {
                            let rest: Vec<String> = d.apps().into_iter().filter(|x| x != &gone).collect();
                            d.set_app(&rest.join(", "));
                        })
                    },
                )));
            }
            row
        })
    };
    let (add_typed, add_submit, add_pick) = (add.clone(), add.clone(), add);
    let (ask_focus, ask_typed) = (ask.clone(), ask);
    let field = input()
        .flex_1()
        .h(px(size::SMALL_BAR_H))
        .px(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .font_family(crate::kit::mono_family())
        .text_size(px(font::MD))
        .placeholder("Add an app")
        .label("Default app")
        .value(typed)
        .on_focus(move || ask_focus(true))
        .on_change(move |s: &str| {
            if s.ends_with(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
                let apps = parse_packages(s);
                if !apps.is_empty() {
                    add_typed(apps);
                    typed.set(String::new());
                    return;
                }
            }
            typed.set(s.to_string());
            ask_typed(false);
        })
        .on_submit(move |s: &str| {
            let apps = parse_packages(s);
            if !apps.is_empty() {
                add_submit(apps);
            }
            typed.set(String::new());
        })
        .test_id("set-adb-app");
    let hints = {
        let name = name.clone();
        dynamic(move || {
            let note = |t: String| text(t).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get()));
            match lookup.get().1 {
                Apps::Idle => view(),
                Apps::Asking => view().child(note("Looking for its apps…".to_string())),
                Apps::Failed(e) => view().test_id("set-adb-app-unreachable").child(note(format!("Its apps could not be listed: {e}. Type a package name."))),
                Apps::Found(all) => {
                    let have = draft(w, &name).map(|d| d.apps()).unwrap_or_default();
                    let rest: Vec<String> = all.into_iter().filter(|a| !have.contains(a)).collect();
                    let mut found = view().flex_row().flex_wrap().gap(px(sp::XS)).test_id("set-adb-app-found");
                    for app in crate::devices::adb_tab::suggestions(&rest, &typed.get(), APPS_SUGGESTED) {
                        let (add, a) = (add_pick.clone(), app.clone());
                        found = found.child(
                            row_btn()
                                .h(px(size::BTN_SM))
                                .px(px(sp::MD))
                                .rounded(px(radius::MD))
                                .bg(soft_ground(false))
                                .label(format!("Add {app}"))
                                .test_id(&format!("set-adb-app-pick-{app}"))
                                .on_press(move || {
                                    add(vec![a.clone()]);
                                    typed.set(String::new());
                                })
                                .child(mono(app).text_size(px(font::CAP)).text_color(rgb(pal::FG2.get()))),
                        );
                    }
                    found
                }
            }
        })
    };
    view().gap(px(sp::XS)).child(ui("Default app").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get()))).child(chips).child(field).child(hints)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ssh(name: &str, user: &str, host: &str, jump: Option<&str>) -> Device {
        let mut d = Device::new(name, Kind::Ssh);
        d.user = user.to_string();
        d.host = host.to_string();
        d.jump = jump.map(str::to_string);
        d
    }

    fn line(hops: Vec<Vec<(String, bool)>>) -> String {
        hops.into_iter().map(|h| h.into_iter().map(|(t, _)| t).collect::<String>()).collect::<Vec<_>>().join(" → ")
    }

    #[test]
    fn route_line_is_made_of_addresses() {
        let list = vec![ssh("bastion", "deploy", "bastion", None)];
        let mut d = ssh("pi", "pi", "10.0.0.5", Some("bastion"));
        assert_eq!(line(route_hops(&list, &d, "This Mac")), "This Mac → deploy@bastion → pi@10.0.0.5:22");
        d.jump = None;
        assert_eq!(line(route_hops(&list, &d, "This Mac")), "This Mac → pi@10.0.0.5:22");
        d.user.clear();
        assert_eq!(line(route_hops(&list, &d, "This Mac")), "This Mac → 10.0.0.5:22");
    }

    #[test]
    fn route_line_shows_host_faint_while_it_is_empty() {
        let d = ssh("", "", "", None);
        let hops = route_hops(&[], &d, "This Mac");
        assert_eq!(hops.last().unwrap(), &vec![("(host)".to_string(), true)]);
        let d = ssh("", "pi", "", None);
        assert_eq!(route_hops(&[], &d, "This Mac").last().unwrap(), &vec![("pi@".to_string(), false), ("(host)".to_string(), true)]);
    }

    #[test]
    fn route_line_follows_a_chain_from_the_outermost_jump() {
        let mut inner = ssh("inner", "ops", "10.1.0.2", Some("outer"));
        inner.port = 2222;
        let list = vec![ssh("outer", "deploy", "bastion", None), inner];
        let d = ssh("pi", "pi", "10.0.0.5", Some("inner"));
        assert_eq!(line(route_hops(&list, &d, "This Mac")), "This Mac → deploy@bastion → ops@10.1.0.2:2222 → pi@10.0.0.5:22");
    }

    #[test]
    fn adb_points_at_its_serial_else_its_address() {
        let mut d = Device::new("pixel", Kind::Adb);
        assert_eq!((adb_points_at(&d), adb_entered_by(&d)), (None, None));
        d.host = "192.168.1.20".into();
        assert_eq!((adb_points_at(&d), adb_entered_by(&d)), (Some("Address 192.168.1.20:5555".to_string()), Some(By::Wifi)));
        d.adb_serial = " R58N ".into();
        assert_eq!((adb_points_at(&d), adb_entered_by(&d)), (Some("Serial R58N".to_string()), Some(By::Usb)), "the serial is what connecting uses first");
    }

    #[test]
    fn jump_menu_greys_self_and_loops() {
        let list = vec![ssh("a", "u", "a", Some("b")), ssh("b", "u", "b", Some("c")), ssh("c", "u", "c", None), ssh("d", "u", "d", None)];
        assert_eq!(jump_blocked(&list, "c", "c"), Some("this Device"));
        assert_eq!(jump_blocked(&list, "c", "a"), Some("goes through this Device"));
        assert_eq!(jump_blocked(&list, "c", "b"), Some("goes through this Device"));
        assert_eq!(jump_blocked(&list, "c", "d"), None);
        assert_eq!(jump_blocked(&list, "", "a"), None, "a Device not saved yet is in no chain");
    }
}
