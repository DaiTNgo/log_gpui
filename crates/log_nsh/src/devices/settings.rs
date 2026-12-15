//! Device Settings, opened and closed by the gear of the Device tab's
//! status bar: Connect with (SSH, ADB, Serial, Telnet, Browser), Address, Sign in,
//! Route (a Jump Server), Default Logs, Variables (its Device Variables),
//! Tags (no Device Group), where it came from, Agents (may an agent use it over MCP), and Remove. The form
//! edits a draft; Save writes it. A Browser has, instead of Sign in, Route,
//! Default Logs and Variables, its port, the browser program, "Open a
//! browser" and Test (`browser`).

use super::browser::{self, Note};
use crate::device::{Device, Kind, RESERVED_VARS, SignIn, Store, not_kept_text, parse_vars, vars_text};
use crate::kit::*;
use crate::state::*;
use nsh_core::element::input;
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
/// The note under Sign in takes the height of its tallest form (Key: the
/// Key file field and its line, 73 pt as measured headless), so what follows does not move when Agent,
/// Key or Password is chosen (ticket 23, row 12).
const SIGN_IN_NOTE_H: f32 = 73.0;
/// The line under "Device asks more questions", said in both states, keeps
/// the height of the warning (two lines at the form's measure, with its
/// `sp::SM` above), so the switch does not move Route (ticket 23, row 12).
const ASKS_LINE_H: f32 = 35.0;
/// The Variables field shows about three `name = value` lines before it grows.
const VARS_MIN_H: f32 = 64.0;
/// A line that says what "Open a browser" or Test did keeps one line of room
/// while it says nothing, so what follows does not move when it does.
const NOTE_H: f32 = 20.0;

/// The draft of `name`'s form (the saved Device until something is changed).
fn draft(w: Ws, name: &str) -> Option<Device> {
    w.dev.drafts.with(|m| m.get(name).cloned()).or_else(|| w.dev.get(name))
}

fn edit(w: Ws, name: &str, f: impl FnOnce(&mut Device)) {
    let Some(mut d) = draft(w, name) else { return };
    f(&mut d);
    w.dev.drafts.update(|m| {
        m.insert(name.to_string(), d);
    });
}

fn section(title: &str, help: &str) -> View {
    view()
        .gap(px(sp::XXS))
        .pt(px(SECTION_TOP))
        .pb(px(sp::MD))
        .child(ui(title.to_string()).text_size(px(font::LG)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
        .child(text(help.to_string()).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())))
}

/// A labeled text field of the draft.
fn field(w: Ws, name: &str, label: &str, id: &str, mono_font: bool, get: fn(&Device) -> String, set: fn(&mut Device, &str)) -> View {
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
    view()
        .flex_1()
        .gap(px(sp::XS))
        .child(ui(label.to_string()).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
        .child(
            input()
                .h(px(size::SMALL_BAR_H))
                .px(px(sp::MD))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .bg(rgb(pal::BG.get()))
                .font_family(if mono_font { MONO } else { SANS })
                .text_size(px(font::MD))
                .label(label.to_string())
                .value(value)
                .on_change(move |s: &str| {
                    value.set(s.to_string());
                    let s = s.to_string();
                    edit(w, &n, move |d| set(d, &s));
                })
                .test_id(id),
        )
}

/// A segmented choice (`Sign in`, `Route`).
fn segments(items: Vec<(String, bool, String, Box<dyn Fn()>)>) -> View {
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
                .tooltip(crate::start::tip(format!("{label} is not built yet"))),
        };
        // One weight, chosen or not: chosen is said by color and ground,
        // so the segments after it do not shift (ticket 25).
        v = v.child(seg.child(ui(label).text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })).font_weight(font::weight::medium())));
    }
    v
}

pub fn form(w: Ws, name: String) -> View {
    let n = name.clone();
    // Made again when the Device, its kind, the sign-in, the tags, the Jump
    // Servers to choose from or Allow devices change. Not on a keystroke:
    // fields keep what is typed in their own signals and follow the draft
    // through an effect, the head follows `changed`, the route line follows
    // the name.
    let shape = computed(move || {
        let others: Vec<String> = w.dev.list.with(|l| l.iter().filter(|o| o.kind == Kind::Ssh && o.name != n).map(|o| o.name.clone()).collect());
        let allowed = w.set.prefs.with(|p| p.switch(crate::prefs::MCP_DEVICES));
        draft(w, &n).map(|d| (d.kind, d.sign_in, d.asks, d.agents, d.jump.clone(), d.tags.clone(), d.imported.clone(), others, allowed))
    });
    let n = name.clone();
    let body = dynamic(move || {
        let _ = shape.get();
        // The draft, the list and the prefs are read untracked: only `shape` makes this run again.
        untracked(|| {
            let Some(d) = draft(w, &n) else { return view() };
            body(w, &n, d)
        })
    });
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG.get())).test_id("dev-settings").child(scroll().flex_1().min_h(px(0.0)).child(view().max_w(px(FORM_MAX_W)).px(px(PAGE_PAD_X)).py(px(SECTION_TOP)).child(body)))
}

fn body(w: Ws, name: &str, d: Device) -> View {
    let n = name.to_string();
    let v = head(view().gap(px(sp::XS)), w, &n, &d);
    let v = connect_with(v, w, &n, &d);
    let mut v = address(v, w, &n, &d);
    if d.kind == Kind::Ssh {
        v = route(sign_in(v, w, &n, &d), w, &n, &d);
    }
    if d.kind == Kind::Telnet {
        v = v
            .child(section("Log command", "Runs after signing in; its output is the log."))
            .child(field(w, &n, "Command", "set-log-command", true, |d| d.log_command.clone(), |d, s| d.log_command = s.to_string()))
            .child(text("Telnet sends the password and every line unencrypted. Use it only on a network you trust.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())).pt(px(sp::SM)));
    }

    // A Browser: its program, Open a browser and Test. It has no logs to default to, nor Terminal Commands to fill.
    if d.kind == Kind::Browser {
        v = browser_section(v, w, &n);
    }

    // Default Logs and Variables: a Browser has no logs to default to, nor Terminal Commands to fill.
    if d.kind != Kind::Browser {
        v = default_logs(v, w, &n);
        v = variables(v, w, &n);
    }
    v = tags(v, w, &n, &d);

    // Where it came from.
    if let Some(alias) = &d.imported {
        let nr = n.clone();
        v = v.child(section("Source", "The app does not read the config while connecting. Edits here are kept.")).child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::LG))
                .child(ui(format!("Imported from ~/.ssh/config · Host {alias}")).text_color(rgb(pal::FG2.get())))
                .child(super::tab::button("Refresh from config", "set-refresh-config", false, move || refresh(w, &nr))),
        );
    }
    remove(agents(v, w, &n, &d), w, &n)
}

/// Head: name and Save / Revert. Its own `dynamic`, so a keystroke runs only
/// this small row (and only when `changed` flips), not the form.
fn head(v: View, w: Ws, n: &str, d: &Device) -> View {
    let (name, kind) = (n.to_string(), d.kind);
    let changed = computed({
        let name = name.clone();
        move || w.dev.get(&name) != draft(w, &name)
    });
    v.child(dynamic(move || {
        let changed = changed.get();
        let (a, b) = (name.clone(), name.clone());
        view()
            .flex_row()
            .items_center()
            .gap(px(sp::MD))
            .child(icon(super::dock::kind_icon(kind), size::ICON_LG).text_color(rgb(pal::MUTED.get())))
            .child(ui(format!("{} · Settings", name)).flex_1().text_size(px(font::TITLE)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(if changed { super::tab::button("Revert", "set-revert", false, move || w.dev.drafts.update(|m| { m.remove(&a); })) } else { view() })
            .child(super::tab::button("Save", "set-save", changed, move || save(w, &b)))
    }))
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
            let go = (k.built() || saved == Some(k)).then(|| Box::new(move || edit(w, &n, |d| d.kind = k)) as Box<dyn Fn()>);
            (k.label().to_string(), d.kind == k, format!("set-kind-{}", k.word()), go)
        })
        .collect();
    v.child(section("Connect with", "How the app reaches this device. The rest of the page follows the choice.")).child(segments_of(kinds)).child(text(d.kind.help()).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())).pt(px(sp::XS)))
}

/// Address (or the ADB device, or the serial port), with the Name.
fn address(v: View, w: Ws, n: &str, d: &Device) -> View {
    let name_f = field(w, n, "Name", "set-name", false, |d| d.name.clone(), |d, s| d.name = s.to_string());
    match d.kind {
        Kind::Ssh | Kind::Telnet => v
            .child(section("Address", if d.kind == Kind::Ssh { "Where the app reaches this machine." } else { "For devices with no SSH." }))
            .child(view().flex_row().gap(px(sp::LG)).child(name_f).child(field(w, n, "Host", "set-host", true, |d| d.host.clone(), |d, s| d.host = s.to_string())))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::LG))
                    .pt(px(sp::MD))
                    .child(field(w, n, "User", "set-user", true, |d| d.user.clone(), |d, s| d.user = s.to_string()))
                    .child(field(w, n, "Port", "set-port", true, |d| d.port.to_string(), |d, s| d.port = s.trim().parse().unwrap_or(0))),
            ),
        Kind::Adb => v
            .child(section("Device", "Over a USB cable (its serial), or over Wi-Fi with Wireless debugging (its address)."))
            .child(view().flex_row().gap(px(sp::LG)).child(name_f).child(field(w, n, "Serial (USB)", "set-adb-serial", true, |d| d.adb_serial.clone(), |d, s| d.adb_serial = s.to_string())))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::LG))
                    .pt(px(sp::MD))
                    .child(field(w, n, "Address (Wi-Fi)", "set-host", true, |d| d.host.clone(), |d, s| d.host = s.to_string()))
                    .child(field(w, n, "Port", "set-port", true, |d| d.port.to_string(), |d, s| d.port = s.trim().parse().unwrap_or(0))),
            ),
        Kind::Serial => v
            .child(section("Port", "A USB-serial adapter or a board’s own USB port. Only one app can open a port at a time."))
            .child(view().flex_row().gap(px(sp::LG)).child(name_f).child(field(w, n, "Port", "set-serial-port", true, |d| d.serial_port.clone(), |d, s| d.serial_port = s.to_string())))
            .child(view().flex_row().gap(px(sp::LG)).pt(px(sp::MD)).child(field(w, n, "Baud rate", "set-baud", true, |d| d.baud.to_string(), |d, s| d.baud = s.trim().parse().unwrap_or(0))).child(view().flex_1())),
        // Its program, "Open a browser" and Test follow in `browser_section`.
        Kind::Browser => v
            .child(section("Remote debugging port", "The host and port a Chrome or Edge was opened with --remote-debugging-port. Empty host: this computer (127.0.0.1)."))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::LG))
                    .child(name_f)
                    .child(field(w, n, "Host", "set-host", true, |d| d.host.clone(), |d, s| d.host = s.to_string()))
                    .child(field(w, n, "Port", "set-port", true, |d| d.port.to_string(), |d, s| d.port = s.trim().parse().unwrap_or(0))),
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

/// What a button of Settings did, on one line: nothing yet, under way, done, or why not.
fn note_line(note: Signal<Note>, id: &str) -> View {
    let id = id.to_string();
    view().child(dynamic(move || {
        let n = note.get();
        view().min_h(px(NOTE_H)).pt(px(sp::SM)).test_id(&id).child(text(n.text().to_string()).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(n.color())))
    }))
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
    let hint = |t: &str, id: &str| text(t.to_string()).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())).pt(px(sp::SM)).test_id(id);
    v.child(section("Browser program", "The Chrome or Edge that Open a browser starts. Empty: the one found on this computer (Chrome, then Edge)."))
        .child(field(w, n, "Path", "set-browser-path", true, |d| d.browser_path.clone(), |d, s| d.browser_path = s.to_string()))
        .child(section("Open a browser", "Starts the browser with the port above, on 127.0.0.1 only, apart from this app: quitting the app leaves it open. A browser that already answers on the port is used as it is."))
        .child(view().flex_row().child(open))
        .child(note_line(opened, "set-browser-open-result"))
        .child(hint("The browser has a profile of this app’s own, kept between runs: sign in to a site once and it stays signed in. Chrome 136 and later ignore the debugging port on your default profile, so a browser you start yourself needs its own --user-data-dir.", "set-browser-profile-note"))
        .child(section("Test", "Connects, checks that it is Chrome, Edge or Brave, and counts its open tabs. Nothing is read from them and no Log Space is made."))
        .child(view().flex_row().child(test))
        .child(note_line(tested, "set-browser-test-result"))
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
    let mut v = v.child(section("Sign in", "How the app proves it is you.")).child(segments(ways));
    v = v.child(view().min_h(px(SIGN_IN_NOTE_H)).test_id("set-signin-note").child(match d.sign_in {
        SignIn::Agent => view().pt(px(sp::SM)).child(text("The private key stays in the agent; the app only asks it to sign.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get()))),
        SignIn::Key => view()
            .pt(px(sp::MD))
            .gap(px(sp::XS))
            .child(field(w, n, "Key file", "set-key", true, |d| d.key_path.clone(), |d, s| d.key_path = s.to_string()))
            .child(text("If the key has a passphrase, the app asks for it when connecting.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get()))),
        SignIn::Password => view().pt(px(sp::SM)).child(text("Asked when connecting; kept in the Keychain only if you say so there.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get()))),
    }));
    let n2 = n.to_string();
    v = v.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(sp::LG))
            .pt(px(sp::LG))
            .cursor_pointer()
            .test_id("set-asks")
            .on_press(move || edit(w, &n2, |d| d.asks = !d.asks))
            .child(switch(d.asks))
            .child(view().child(ui("Device asks more questions after sign-in").text_color(rgb(pal::FG.get()))).child(ui("Such as a one-time code. Answers are never stored.").text_size(px(font::SM)).text_color(rgb(pal::HINT.get())))),
    );
    let (line, color) = if d.asks {
        ("This device will never reconnect by itself. After a lost connection it waits for you to press Retry.", pal::WARN_TEXT.get())
    } else {
        ("After a lost connection it reconnects by itself.", pal::HINT.get())
    };
    v.child(view().min_h(px(ASKS_LINE_H)).pt(px(sp::SM)).test_id("set-asks-line").child(text(line).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(color))))
}

/// Route (SSH): a Jump Server, or none.
fn route(v: View, w: Ws, n: &str, d: &Device) -> View {
    let others: Vec<String> = w.dev.list.with(|l| l.iter().filter(|o| o.kind == Kind::Ssh && o.name != n).map(|o| o.name.clone()).collect());
    let mut choices: Vec<(String, bool, String, Box<dyn Fn()>)> = Vec::new();
    let n3 = n.to_string();
    choices.push(("None (direct)".to_string(), d.jump.is_none(), "set-jump-none".to_string(), Box::new(move || edit(w, &n3, |d| d.jump = None))));
    for o in others {
        let n = n.to_string();
        let o2 = o.clone();
        choices.push((o.clone(), d.jump.as_deref() == Some(o.as_str()), format!("set-jump-{o}"), Box::new(move || edit(w, &n, |d| d.jump = Some(o2.clone())))));
    }
    // A leaf: it follows the Name field, which does not make the form again.
    let nr = n.to_string();
    let route = move || {
        let Some(d) = draft(w, &nr) else { return SharedString::default() };
        SharedString::from(match &d.jump {
            Some(j) => format!("{} → {j} → {}", crate::os_words::this_computer_here(), d.name),
            None => format!("{} → {}", crate::os_words::this_computer_here(), d.name),
        })
    };
    v.child(section("Route", "Go through a Jump Server when this machine is not reachable directly.")).child(segments(choices)).child(mono(route).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())).pt(px(sp::SM)).test_id("set-route"))
}

/// Default Logs: paths or globs ticked when the Device is opened without a path.
fn default_logs(v: View, w: Ws, n: &str) -> View {
    v.child(section("Default Logs", "Paths or globs of this Device’s logs, ticked when it is opened without a path. A glob that matches nothing still shows."))
        .child(field(w, n, "Paths or globs, comma-separated", "set-default-logs", true, |d| d.default_logs.clone(), |d, s| d.default_logs = s.to_string()))
}

/// Variables: the Device Variables, one `name = value` a line. A Terminal
/// Command run on this Device gets `{name}` filled with the value instead of
/// asking for it. What is typed stays in the field; the draft takes the good
/// lines, and every line not kept is named under it (the first three, then
/// how many more), so reopening shows nothing the user was not warned of.
fn variables(v: View, w: Ws, n: &str) -> View {
    let typed = signal(draft(w, n).map(|d| vars_text(&d.variables)).unwrap_or_default());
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
        .font_family(MONO)
        .text_size(px(font::MD))
        .placeholder("log_dir = /srv/api/logs")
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
        let mut v = view().pt(px(sp::SM)).test_id("set-vars-line");
        if said.is_empty() {
            let hint = format!("A command run on this Device fills {{name}} with its value; a name is letters, digits, - and _, and not {RESERVED_VARS}.");
            return v.child(text(hint).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())));
        }
        for (i, s) in said.into_iter().enumerate() {
            v = v.child(view().test_id(&format!("set-vars-not-kept-{i}")).child(text(s).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get()))));
        }
        v
    });
    v.child(section("Variables", "Values a Terminal Command uses on this Device, so one script serves Devices that differ only in them.")).child(field).child(line)
}

/// Tags (no Device Group: the dock is flat): chips and a field to add one.
fn tags(v: View, w: Ws, n: &str, d: &Device) -> View {
    let mut chips = view().flex_row().flex_wrap().gap(px(sp::SM)).items_center();
    for t in d.tags.clone() {
        let n = n.to_string();
        let t2 = t.clone();
        chips = chips.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::XS))
                .h(px(size::BTN_SM))
                .px(px(sp::MD))
                .rounded(px(radius::FULL))
                .bg(rgb(pal::CHROME.get()))
                .child(ui(t.clone()).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())))
                .child(view().cursor_pointer().label(format!("Remove {t}")).test_id(&format!("set-tag-x-{t}")).on_press(move || edit(w, &n, |d| d.tags.retain(|x| x != &t2))).child(icon(ic::CLOSE, TAG_X).text_color(rgb(pal::MUTED.get())))),
        );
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
    v.child(section("Tags", "Devices are shared by every Project. The Devices dock’s filter finds them by tag.")).child(chips)
}

/// Agents: the "Agents may use this Device" box (off by default; an agent
/// over MCP cannot change it). It only counts while Settings › Agents ›
/// Allow devices is on, which the line under it says.
fn agents(v: View, w: Ws, n: &str, d: &Device) -> View {
    let n2 = n.to_string();
    let allowed = w.set.prefs.with(|p| p.switch(crate::prefs::MCP_DEVICES));
    let line = if allowed {
        "Allow devices is on in Settings › Agents."
    } else {
        "Allow devices is off in Settings › Agents: no agent uses any Device until it is on."
    };
    v.child(section("Agents", "An AI agent connected over MCP may connect this Device, run Transfer and Terminal Commands on it. Only you can change this, here."))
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
        .child(text(line).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::HINT.get())).pt(px(sp::SM)).test_id("set-agents-line"))
}

/// Remove (asks first).
fn remove(v: View, w: Ws, n: &str) -> View {
    let ask = signal(false);
    let n5 = n.to_string();
    v.child(section("Remove", "Log Spaces that read from this device keep the lines they already have.")).child(dynamic(move || {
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
    // The same save as "Devices: Edit Device" (renamed: its tab follows the new name).
    match super::cmds::save_device(w, name, &d, false) {
        Ok(()) => {
            w.dev.drafts.update(|m| {
                m.remove(name);
            });
            w.say(format!("Saved {}", d.name));
        }
        Err(e) => w.say(format!("Could not save: {e}")),
    }
}
