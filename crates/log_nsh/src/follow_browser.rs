//! "Follow a browser…" (change `this-computer`, task 6): an entry of the
//! this-computer section of the Open picker that puts the Chrome (or Edge,
//! Brave) console of a web app in a Live Log Space in one step: the user types
//! the URL of the app, and the app
//!
//! 1. uses the first saved Device Browser at `127.0.0.1:9222`, or saves one
//!    called "Browser on This Mac" (a Device like any other: Settings, Connect,
//!    agent rights);
//! 2. starts Chrome or Edge on the Device's port with the app's own profile at
//!    that URL, or, when a browser answers there already, opens the URL in a
//!    new tab unless a tab matches the URL Pattern (doing it again adds no tab)
//!    ([`browser_launch::open_for_follow`]);
//! 3. adds the URL Pattern (`localhost:3000/*`) to a Live Log Space, a new one
//!    named after the host and port or the one picked
//!    ([`crate::devices::browser::follow`]); its source reaches the browser on
//!    its own and follows the tabs the pattern matches, also those opened later.
//!
//! The app runs no JavaScript in any tab (the debugging port's HTTP interface
//! opens the tab; the console is read as before). The words and rules that
//! need no window are the pure functions of this file.

use crate::device::browser_launch;
use crate::device::{Device, Kind, Store};
use crate::devices::browser::{FollowRequest, Note, PatternState, Pick, follow, pattern_state};
use crate::kit::*;
use crate::picker::Platform;
use crate::saved::SourceSpec;
use crate::state::*;
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;

/// Width of the card.
const CARD_W: f32 = 520.0; // token-ok: one-of-a-kind card width
/// The card's padding.
const CARD_PAD: f32 = 18.0; // token-ok: the card's own padding
/// Gap between the window top and the card (one-of-a-kind).
const BACKDROP_TOP: f32 = 120.0; // token-ok: card sits in the upper third
/// The port the Device Browser of this computer uses.
pub const PORT: u16 = 9222;

/// The `host:port` of what was typed, without scheme, user, path, query:
/// `http://127.0.0.1:8080/app` -> `127.0.0.1:8080`. Empty when there is none.
pub fn host_port(typed: &str) -> String {
    let t = typed.trim();
    let rest = t.split_once("://").map_or(t, |(_, r)| r);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    authority.rsplit_once('@').map_or(authority, |(_, h)| h).to_string()
}

/// The URL Pattern a URL gives: its host and port with every path, since a
/// web app being developed goes from page to page. `localhost:3000` ->
/// `localhost:3000/*`. Empty when no URL is typed.
pub fn default_pattern(typed: &str) -> String {
    match host_port(typed) {
        h if h.is_empty() => String::new(),
        h => format!("{h}/*"),
    }
}

/// The URL to open: what was typed, with `http://` when it has no scheme
/// (`localhost:3000` is how people write it).
pub fn full_url(typed: &str) -> String {
    let t = typed.trim();
    if t.contains("://") { t.to_string() } else { format!("http://{t}") }
}

/// The Device Browser to use: the first by name that is on this computer
/// (host `127.0.0.1` or none) at the port [`PORT`].
pub fn find_device(devices: &[Device]) -> Option<&Device> {
    devices.iter().filter(|d| d.kind == Kind::Browser && d.port == PORT && matches!(d.host.trim(), "" | "127.0.0.1")).min_by(|a, b| a.name.cmp(&b.name))
}

/// What the Device Browser made for this computer is called: "Browser on This Mac".
pub fn new_device_name(platform: Platform) -> String {
    format!("Browser on {}", crate::os_words::this_computer(platform))
}

/// The line under the pattern: what Follow will read, or why the pattern is not good.
pub fn foot_text(pattern: &str) -> String {
    match pattern_state(pattern) {
        PatternState::Valid(_, text) => format!("Reads every tab whose URL matches {text}, also tabs opened later"),
        PatternState::Empty => "Type a URL Pattern, such as localhost:3000/*".to_string(),
        PatternState::Invalid(why) => why,
    }
}

/// The "Follow a browser…" card: open, what is typed, and the Live Log Space
/// it goes into (None: a new one).
#[derive(Clone, Copy)]
pub struct Fb {
    pub open: Signal<bool>,
    pub url: Signal<String>,
    pub pattern: Signal<String>,
    /// The pattern was typed by the user: it no longer follows the URL.
    pub edited: Signal<bool>,
    pub into: Signal<Option<u64>>,
    pub note: Signal<Note>,
    /// The browser is being opened.
    pub busy: Signal<bool>,
}

impl Fb {
    pub fn new() -> Self {
        Fb { open: signal(false), url: signal(String::new()), pattern: signal(String::new()), edited: signal(false), into: signal(None), note: signal(Note::None), busy: signal(false) }
    }
}

impl Default for Fb {
    fn default() -> Self {
        Self::new()
    }
}

/// "Follow a browser…": the card, empty. From the picker, the Live Log Space
/// it had picked (if it is a live one) is where the console goes.
pub fn open_dialog(w: Ws) {
    let into = if w.pk.open.get_untracked() { w.pk.into.get_untracked().filter(|id| crate::live::spaces(w).iter().any(|(i, _)| i == id)) } else { None };
    w.close_picker();
    let f = w.dev.fb;
    f.url.set(String::new());
    f.pattern.set(String::new());
    f.edited.set(false);
    f.note.set(Note::None);
    f.busy.set(false);
    f.into.set(into);
    f.open.set(true);
}

fn close(w: Ws) {
    w.dev.fb.open.set(false);
}

/// The Device Browser for this computer: the one found, else a new one saved.
fn device_for(w: Ws) -> Result<Device, String> {
    if let Some(d) = find_device(&w.dev.list.get_untracked()) {
        return Ok(d.clone());
    }
    let mut store = Store::load();
    let name = store.free_name(&new_device_name(Platform::current()));
    let mut d = Device::new(&name, Kind::Browser);
    d.host = "127.0.0.1".to_string();
    d.port = PORT;
    store.put(&name, &d).map_err(|e| format!("Could not save the Device {name}: {e}"))?;
    w.dev.reload();
    Ok(d)
}

/// Follow: the browser is made ready (off the UI thread), then the URL Pattern
/// is followed. Says on the card what went wrong, and stays open.
fn go(w: Ws) {
    let f = w.dev.fb;
    if f.busy.get_untracked() {
        return;
    }
    let typed = f.url.get_untracked();
    if typed.trim().is_empty() {
        return;
    }
    let (matcher, pattern) = match pattern_state(&f.pattern.get_untracked()) {
        PatternState::Valid(m, text) => (m, text),
        PatternState::Empty => return f.note.set(Note::Failed("Type a URL Pattern, such as localhost:3000/*".to_string())),
        PatternState::Invalid(why) => return f.note.set(Note::Failed(why)),
    };
    let device = match device_for(w) {
        Ok(d) => d,
        Err(e) => return f.note.set(Note::Failed(e)),
    };
    let url = full_url(&typed);
    let into = f.into.get_untracked();
    let label = host_port(&typed);
    let over = Some(device.browser_path.clone()).filter(|p| !p.trim().is_empty());
    let (name, port) = (device.name.clone(), device.port);
    f.busy.set(true);
    f.note.set(Note::Working(format!("Opening {url} on 127.0.0.1:{port}…")));
    w.root.run(|| {
        spawn(async move {
            let id = name.clone();
            let r = blocking(move || browser_launch::open_for_follow(over.as_deref(), port, &crate::picker::config_dir(), &id, &url, &|u| matcher.is_match(u), browser_launch::WAIT)).await.unwrap_or_else(|e| Err(e.to_string()));
            f.busy.set(false);
            let said = r.and_then(|_| {
                let pick = Pick { spec: SourceSpec::UrlPattern { device: name.clone(), pattern }, target_id: None };
                follow(w, FollowRequest { device: name, picks: vec![pick], into, name: Some(label) })
            });
            match said {
                Ok(said) => {
                    close(w);
                    w.say(said);
                }
                Err(e) => f.note.set(Note::Failed(e)),
            }
        })
    });
}

/// The Live Log Spaces the console can go into: a new one, then each live one.
fn destinations(w: Ws, label: &str) -> View {
    let f = w.dev.fb;
    let choice = move |text: String, id: String, to: Option<u64>| {
        let on = f.into.get() == to;
        view()
            .h(px(size::ROW_H))
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .px(px(sp::MD))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .hover_bg()
            .test_id(&id)
            .on_press(move || f.into.set(to))
            .child(ui(if on { "●" } else { "○" }).text_color(rgb(if on { pal::ACCENT.get() } else { pal::FAINT.get() })))
            .child(ui(text).flex_1().min_w(px(0.0)).truncate().text_color(rgb(pal::FG.get())))
    };
    let mut v = view().child(choice(if label.is_empty() { "A new Live Log Space".to_string() } else { format!("A new Live Log Space “{label}”") }, "fb-into-new".to_string(), None));
    for (id, name) in crate::live::spaces(w) {
        v = v.child(choice(name, format!("fb-into-{id}"), Some(id)));
    }
    v
}

pub fn overlay(w: Ws) -> impl IntoElement {
    let f = w.dev.fb;
    when(move || f.open.get(), move || {
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| close(w));
        let label = |t: &'static str| ui(t).text_size(px(font::CAP)).font_weight(weight::semibold()).text_color(rgb(pal::MUTED.get()));
        let field = |name: &'static str, id: &'static str, placeholder: &'static str, value: Signal<String>, change: Box<dyn Fn(&str)>, auto: bool| {
            input()
                .h(px(size::SMALL_BAR_H))
                .px(px(sp::MD))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(pal::ACCENT_BORDER.get()))
                .font_family(crate::kit::mono_family())
                .text_size(px(font::MONO))
                .label(name)
                .placeholder(placeholder)
                .value(value)
                .on_change(move |s: &str| change(s))
                .on_submit(move |_: &str| go(w))
                .auto_focus(auto)
                .test_id(id)
        };
        let url_change: Box<dyn Fn(&str)> = Box::new(move |s: &str| {
            f.url.set(s.to_string());
            // The pattern follows the URL until the user types in it.
            if !f.edited.get_untracked() {
                f.pattern.set(default_pattern(s));
            }
        });
        let pattern_change: Box<dyn Fn(&str)> = Box::new(move |s: &str| {
            f.pattern.set(s.to_string());
            if s != default_pattern(&f.url.get_untracked()) {
                f.edited.set(true);
            }
        });
        let note = computed(move || f.note.get());
        let blocked = computed(move || f.url.get().trim().is_empty() || f.busy.get());
        let card = dialog_surface(CARD_W)
            .p(px(CARD_PAD))
            .gap(px(sp::LG))
            .label("Follow a browser")
            .test_id("fb-dialog")
            .on_press(|| {})
            .child(ui("Follow a browser").text_size(px(font::TITLE)).font_weight(weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(text("The console of a web app in Chrome or Edge, in a Live Log Space: errors, console calls and the browser’s own messages. The app opens the browser on its own profile; it runs no script in any tab.").font_family(SANS).text_size(px(font::MD)).text_color(rgb(pal::MUTED.get())))
            .child(label("URL of the app"))
            .child(field("URL of the app", "fb-url", "localhost:3000", f.url, url_change, true))
            .child(label("URL Pattern (every tab it matches is read, also tabs opened later)"))
            .child(field("URL Pattern", "fb-pattern", "host:port/*", f.pattern, pattern_change, false))
            .child(text(move || SharedString::from(foot_text(&f.pattern.get()))).font_family(SANS).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get())).test_id("fb-foot"))
            .child(label("Into"))
            .child(dynamic(move || destinations(w, &host_port(&f.url.get()))))
            .child(text(move || SharedString::from(note.get().text().to_string())).font_family(SANS).text_size(px(font::CAP)).text_color(move || rgb(note.get().color())).test_id("fb-note"))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::MD))
                    .pt(px(sp::XS))
                    .child(spacer())
                    .child(crate::devices::tab::button("Cancel", "fb-cancel", false, move || close(w)))
                    .child(dynamic(move || {
                        let off = blocked.get();
                        view().opacity(if off { alpha::DIM } else { 1.0 }).child(crate::devices::tab::button("Follow", "fb-follow", !off, move || go(w)))
                    })),
            );
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(BACKDROP_TOP))
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(pal::BACKDROP.get())).test_id("fb-backdrop").on_press(move || close(w)))
            .child(card)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser(name: &str, host: &str, port: u16) -> Device {
        let mut d = Device::new(name, Kind::Browser);
        d.host = host.to_string();
        d.port = port;
        d
    }

    #[test]
    fn the_pattern_is_the_host_and_port_with_every_path() {
        assert_eq!(default_pattern("localhost:3000"), "localhost:3000/*");
        assert_eq!(default_pattern("http://127.0.0.1:8080/app"), "127.0.0.1:8080/*");
        assert_eq!(default_pattern("https://dev.local/x"), "dev.local/*");
        assert_eq!(default_pattern("  http://me:pw@dev.local:8443/a?b=1#c "), "dev.local:8443/*");
        assert_eq!(default_pattern("localhost:3000?x=1"), "localhost:3000/*");
        assert_eq!(default_pattern(""), "");
        assert_eq!(default_pattern("   "), "");
    }

    #[test]
    fn a_url_without_a_scheme_is_http() {
        assert_eq!(full_url("localhost:3000"), "http://localhost:3000");
        assert_eq!(full_url(" localhost:3000/cart "), "http://localhost:3000/cart");
        assert_eq!(full_url("https://dev.local/x"), "https://dev.local/x");
    }

    #[test]
    fn the_name_of_the_space_is_host_and_port() {
        assert_eq!(host_port("http://127.0.0.1:8080/app"), "127.0.0.1:8080");
        assert_eq!(host_port("localhost:3000"), "localhost:3000");
        assert_eq!(host_port(""), "");
    }

    #[test]
    fn the_first_device_browser_on_this_computer_at_9222_is_used() {
        let devices = vec![
            browser("zeta", "127.0.0.1", 9222),
            browser("other-port", "127.0.0.1", 9333),
            browser("remote", "192.168.1.9", 9222),
            Device::new("ssh-box", Kind::Ssh),
            browser("alpha", "", 9222),
        ];
        assert_eq!(find_device(&devices).map(|d| d.name.as_str()), Some("alpha"));
        // None of them fits: a new one is made.
        assert!(find_device(&[browser("other-port", "127.0.0.1", 9333), browser("remote", "192.168.1.9", 9222), Device::new("ssh-box", Kind::Ssh)]).is_none());
        assert!(find_device(&[]).is_none());
    }

    #[test]
    fn the_device_made_is_named_for_the_computer() {
        assert_eq!(new_device_name(Platform::MacOs), "Browser on This Mac");
        assert_eq!(new_device_name(Platform::Windows), "Browser on This PC");
        assert_eq!(new_device_name(Platform::Linux), "Browser on This Computer");
    }
}
