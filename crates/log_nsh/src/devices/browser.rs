//! The Device Browser in the app (openspec browser-console, tasks 5.2 and
//! 5.4): the one [`BrowserHub`] of each connected Device Browser, the Device
//! tab that lists the browser's tabs to tick and Follow (or match with a URL
//! Pattern), and what Device Settings' "Open a browser" and Test do.
//!
//! The hub is owned here, one per Device, on a tokio runtime of its own
//! (gpui cannot poll tokio's I/O; the SSH side has the same in `RemoteHub`).
//! `connect` starts it and mirrors its state into the Device's [`Rt`] (`rt.browser`) so
//! the tab follows it; `drop_hub` ends it with the Device's connection.
//! Nothing here sends a CDP command: the connection is `log_core`'s `cdp`
//! module's, which only lists tabs and reads consoles.
//!
//! What the tab's Follow asks of a Live Log Space is a [`FollowRequest`]: the
//! sources to read (`SourceSpec::BrowserTab`, `SourceSpec::UrlPattern`) and the
//! Live Log Space they go into. [`follow`] hands it to `live::browser`, which
//! makes a `BrowserConsoleSource` of each ([`console_source`]: the Device's
//! hub from [`ensure_hub`], and the [`TabClaims`] shared by every source of
//! that hub). A Live Log Space opened again starts its sources on its own,
//! the same way, so a browser's console reconnects without the user.
//!
//! A service worker or a shared worker ticked in the list is followed as a
//! tab (it is one for the hub). The browser stops an idle service worker and
//! makes another at the same URL later, so a source that follows one finds
//! it again by its URL instead of becoming Gone (`BrowserConsoleSource`).
//!
//! The model of the tab ([`rows`], [`pattern_state`], [`follow_picks`], [`foot_text`])
//! and of Settings ([`browser_name`], [`test_text`], [`opened_text`],
//! [`is_loopback_host`]) is pure functions, tested below.

use super::{Conn, View as DView};
use crate::device::browser_launch::{self, Opened};
use crate::device::browser_url::{UrlMatcher, host_path, pattern_text};
use crate::device::{Device, Kind};
use crate::kit::*;
use crate::saved::SourceSpec;
use crate::state::*;
use log_core::cdp::{self, BrowserHub, Endpoint, HubConfig, HubState, HubStatus, TabInfo, TabKind};
use log_core::live::{BrowserConsoleSource, BrowserFollow, LatestUrl, LineSource, SourceHandle, TabClaims};
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// How long Test waits for the browser's tab list.
const TEST_WAIT: Duration = Duration::from_secs(5);
/// A row of a tab: its title over its URL.
const ROW_PY: f32 = 6.0;
/// The side padding of the list, the head and the foot.
const LIST_PAD_X: f32 = 14.0;

// ----- the hub of each Device ---------------------------------------------------

/// The runtime the hubs run on, made the first time one is needed.
fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("browser").enable_all().build().expect("the browser hubs' tokio runtime"))
}

/// A Device's hub, and the tabs the sources of that hub read (one set for
/// all of them: no tab is read twice).
struct Entry {
    hub: BrowserHub,
    claims: TabClaims,
}

/// The hub of each connected Device Browser, by the Device's name.
fn hubs() -> &'static Mutex<HashMap<String, Entry>> {
    static HUBS: OnceLock<Mutex<HashMap<String, Entry>>> = OnceLock::new();
    HUBS.get_or_init(Mutex::default)
}

/// Where the browser of `d` listens: its host (127.0.0.1 when none is
/// written; an IPv6 address may be typed in brackets) and port.
pub fn endpoint_of(d: &Device) -> Endpoint {
    let host = d.host.trim().trim_start_matches('[').trim_end_matches(']');
    Endpoint::new(if host.is_empty() { "127.0.0.1" } else { host }, d.port)
}

/// How the hubs of the app try again: the backoff of `live::supervisor`
/// (1 s doubling to 30 s), and never giving up, so a Live Log Space opened
/// while the browser is not running reads it as soon as it is (a browser that
/// is not Chromium still stops it: the user must change something).
fn hub_config() -> HubConfig {
    HubConfig { give_up_after: Duration::MAX, ..HubConfig::default() }
}

/// Starts connecting to the browser of `d` on a new hub, which replaces (and
/// ends, once no source reads through it) the one the Device had.
pub fn start_hub(d: &Device) -> BrowserHub {
    let hub = BrowserHub::spawn_with(runtime().handle(), endpoint_of(d), hub_config());
    // The tabs sources read stay claimed across a new hub: those sources go on reading through their own.
    let mut map = hubs().lock().unwrap();
    let claims = map.get(&d.name).map(|e| e.claims.clone()).unwrap_or_default();
    let old = map.insert(d.name.clone(), Entry { hub: hub.clone(), claims });
    drop(map);
    drop(old);
    hub
}

/// The Device's hub as it is, or a new one when it has none or the hub was
/// made for another `host:port` (the Device was edited). For what reads the
/// browser: a Browser Console source takes its connection here, so one hub
/// serves the Device's tab and every Live Log Space.
pub fn ensure_hub(d: &Device) -> BrowserHub {
    if let Some(h) = hub_of(&d.name).filter(|h| *h.endpoint() == endpoint_of(d)) {
        return h;
    }
    start_hub(d)
}

/// The hub of the connected Device `name`, if it has one.
pub fn hub_of(name: &str) -> Option<BrowserHub> {
    hubs().lock().unwrap().get(name).map(|e| e.hub.clone())
}

/// The tabs the sources of the Device's hub read now (none when it has no hub).
fn claims_of(name: &str) -> TabClaims {
    hubs().lock().unwrap().get(name).map(|e| e.claims.clone()).unwrap_or_default()
}

/// Lets go of the Device's hub: its connection closes once nothing else
/// (a source reading a tab) holds a clone of it.
pub fn drop_hub(name: &str) {
    let old = hubs().lock().unwrap().remove(name);
    drop(old);
}

/// A Browser Console source of the Device `d` reading `follow`, in the
/// Live Window of `window` lines: its events and commands, and where it says
/// the latest URL of its tab. It uses the Device's hub (made now when there
/// is none, which connects by itself and tries again while the browser is
/// not there). Err: a tab that a source reads already.
pub fn console_source(d: &Device, follow: BrowserFollow, window: usize) -> Result<(SourceHandle, LatestUrl), String> {
    let hub = ensure_hub(d);
    let claims = claims_of(&d.name);
    if let BrowserFollow::Tab { target_id: Some(id), .. } = &follow
        && claims.is_claimed(id)
    {
        return Err("a Log Space reads this tab already".to_string());
    }
    let source = BrowserConsoleSource::new(hub, runtime().handle().clone(), follow, claims, window);
    let latest = source.latest_url();
    Ok((source.spawn(), latest))
}

// ----- the Device's state ---------------------------------------------------------

/// What the Device tab of a Browser keeps in [`Rt`](super::Rt): the hub's
/// state as the tab shows it, and what is ticked and typed.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct BrowserRt {
    /// The hub's state; while the connection is lost, its status is
    /// `Retrying` and the tabs are those of before (None: not connected).
    pub state: Option<HubState>,
    /// `Chrome/131.0.6778.86`, from the last time it connected.
    pub version: String,
    /// The `targetId`s ticked.
    pub ticks: Vec<String>,
    /// The URL Pattern as typed.
    pub pattern: String,
    /// The Live Log Space chosen for Follow (None: a new one).
    pub into: Option<u64>,
}

/// Connecting `d`: a hub starts, and what it says is mirrored into the Device's
/// `Rt` until this connection (`generation`) is no longer the current one.
/// A browser that is not there, or not Chromium, at the first try is a failed
/// connect (the tab says why and offers Connect); once connected, a lost
/// connection is `Conn::Lost`, and the hub itself tries again.
pub(super) fn connect(w: Ws, d: &Device, generation: u64, was_lost: bool) {
    // A hub that is connected already (a Live Log Space reads through it) is the Device's: the tab
    // shares it. One that is trying again is left to its sources, and the tab tries on a new one.
    let connected = hub_of(&d.name).filter(|h| *h.endpoint() == endpoint_of(d) && matches!(h.state().status, HubStatus::Connected { .. }));
    let hub = connected.unwrap_or_else(|| start_hub(d));
    let mut state = hub.subscribe();
    let name = d.name.clone();
    w.dev.update(&name, |rt| rt.steps.push(format!("Reaching {}", hub.endpoint())));
    w.root.run(|| {
        spawn(async move {
            // After a Lost one, failing at first is still a lost connection.
            let mut reached = was_lost;
            loop {
                let now = state.borrow_and_update().clone();
                if super::side(&name, |s| s.leaving || s.conn_gen != generation) {
                    return;
                }
                if apply(w, &name, now, &mut reached) {
                    return;
                }
                if state.changed().await.is_err() {
                    return;
                }
            }
        })
    });
}

/// One state of the hub into the Device's `Rt`. True: the connection failed
/// for good, nothing more comes.
fn apply(w: Ws, name: &str, now: HubState, reached: &mut bool) -> bool {
    match &now.status {
        HubStatus::Connecting => false,
        HubStatus::Connected { browser } => {
            *reached = true;
            log::info!("device {name}: connected to {browser}");
            let browser = browser.clone();
            w.dev.update(name, |rt| {
                if rt.conn != Conn::On {
                    rt.steps.push(format!("Connected to {}", browser_name(&browser)));
                }
                rt.conn = Conn::On;
                rt.error.clear();
                rt.retries = 0;
                rt.lost_at.clear();
                // A tab that went is not ticked any more.
                rt.browser.ticks.retain(|t| now.tabs.iter().any(|x| &x.target_id == t));
                rt.browser.version = browser;
                rt.browser.state = Some(now);
            });
            false
        }
        HubStatus::Retrying { error } if *reached => {
            let error = error.clone();
            w.dev.update(name, |rt| {
                if rt.conn != Conn::Lost {
                    log::warn!("device connection lost: browser of Device {name} does not answer: {error}");
                    rt.conn = Conn::Lost;
                    rt.lost_at = format!("{} UTC", crate::file::fmt_clock(super::now_ms() % 86_400_000));
                    rt.retries = 0;
                }
                rt.error = error;
                // The list stays as it was while the hub tries again.
                let tabs = rt.browser.state.take().map(|s| s.tabs).unwrap_or_default();
                rt.browser.state = Some(HubState { status: now.status.clone(), tabs });
            });
            false
        }
        HubStatus::Retrying { error } | HubStatus::Failed { error } => {
            log::warn!("connect failed: Device {name}: {error}");
            let error = error.clone();
            w.dev.update(name, |rt| {
                rt.conn = Conn::Off;
                rt.ask = None;
                rt.host_key = None;
                rt.error = error;
                rt.browser.state = None;
                rt.browser.ticks.clear();
            });
            // Sources of a Live Log Space that read through the hub keep trying, and the registry keeps it.
            if !crate::live::uses_browser(w, name) {
                drop_hub(name);
            }
            true
        }
    }
}

// ----- the tab --------------------------------------------------------------------

/// What a Follow in a Device Browser's tab asks of a Live Log Space.
#[derive(Clone, PartialEq, Debug)]
pub struct FollowRequest {
    /// The Device Browser.
    pub device: String,
    /// What to read, in the order picked: each ticked tab, then the URL Pattern.
    pub picks: Vec<Pick>,
    /// The Live Log Space of this Device it goes into (None: a new one named after the Device).
    pub into: Option<u64>,
    /// What a new Live Log Space is called (None: the Device's name).
    pub name: Option<String>,
}

/// One source of a [`FollowRequest`].
#[derive(Clone, PartialEq, Debug)]
pub struct Pick {
    /// `SourceSpec::BrowserTab` (URL and latest URL are the tab's URL now) or
    /// `SourceSpec::UrlPattern` (without scheme).
    pub spec: SourceSpec,
    /// The `targetId` of the tab ticked, to start on exactly it (None: a URL
    /// Pattern; the source finds each tab by its URL).
    pub target_id: Option<String>,
}

/// Follow: reads what `req` says in the Live Log Space `req.into`, or a new
/// one: a Browser Console source for each pick, saved in the Log Space to read
/// again when it opens again (`live::browser::follow`). The text of what was
/// done, or why nothing was.
pub fn follow(w: Ws, req: FollowRequest) -> Result<String, String> {
    crate::live::browser::follow(w, req)
}

/// A tab (or a worker) of the list, as a row shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    pub target_id: String,
    pub title: String,
    pub url: String,
    pub kind: TabKind,
    pub ticked: bool,
    /// The URL Pattern typed matches its URL (a page only).
    pub matches: bool,
}

/// What a tab is called in the list: its title, else its URL without scheme.
pub fn title_of(t: &TabInfo) -> String {
    let title = t.title.trim();
    if !title.is_empty() {
        return title.to_string();
    }
    let hp = host_path(&t.url);
    if hp.is_empty() { "(untitled)".to_string() } else { hp }
}

/// The pages and then the workers of `tabs` as rows, in the order the
/// browser opened them. `matcher`: the URL Pattern typed, when it is good.
pub fn rows(tabs: &[TabInfo], ticks: &[String], matcher: Option<&UrlMatcher>) -> (Vec<Row>, Vec<Row>) {
    let row = |t: &TabInfo| Row {
        target_id: t.target_id.clone(),
        title: title_of(t),
        url: t.url.clone(),
        kind: t.kind,
        ticked: ticks.contains(&t.target_id),
        matches: !t.kind.is_worker() && matcher.is_some_and(|m| m.is_match(&t.url)),
    };
    let pages = tabs.iter().filter(|t| !t.kind.is_worker()).map(row).collect();
    let workers = tabs.iter().filter(|t| t.kind.is_worker()).map(row).collect();
    (pages, workers)
}

/// The URL Pattern field's text, checked.
#[derive(Clone, Debug)]
pub enum PatternState {
    /// Nothing typed.
    Empty,
    /// Good: the matcher, and the pattern as it is kept (no scheme).
    Valid(UrlMatcher, String),
    /// Not good; why, as a sentence.
    Invalid(String),
}

/// `the URL Pattern is empty` -> `The URL Pattern is empty`.
fn sentence(why: &str) -> String {
    let mut c = why.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

pub fn pattern_state(typed: &str) -> PatternState {
    if typed.trim().is_empty() {
        return PatternState::Empty;
    }
    match UrlMatcher::new(typed) {
        Ok(m) => PatternState::Valid(m, pattern_text(typed)),
        Err(e) => PatternState::Invalid(sentence(&e)),
    }
}

/// What Follow reads: each tab ticked that is still in `tabs`, then the URL
/// Pattern when one is typed. Err (what to tell the user): the pattern is
/// not good, or nothing is picked.
pub fn follow_picks(device: &str, tabs: &[TabInfo], ticks: &[String], pattern: &str) -> Result<Vec<Pick>, String> {
    let pattern = pattern_state(pattern);
    if let PatternState::Invalid(why) = &pattern {
        return Err(format!("{why}. Fix it, or clear it, to follow"));
    }
    let mut picks: Vec<Pick> = tabs
        .iter()
        .filter(|t| ticks.contains(&t.target_id))
        .map(|t| Pick { spec: SourceSpec::BrowserTab { device: device.to_string(), url: t.url.clone(), last_url: t.url.clone() }, target_id: Some(t.target_id.clone()) })
        .collect();
    if let PatternState::Valid(_, text) = pattern {
        picks.push(Pick { spec: SourceSpec::UrlPattern { device: device.to_string(), pattern: text }, target_id: None });
    }
    if picks.is_empty() {
        return Err("Tick a tab, or type a URL Pattern, to follow".to_string());
    }
    Ok(picks)
}

/// The line over Follow: what will be read, and whether it is a problem.
pub fn foot_text(ticked: usize, pattern: &PatternState, matching: usize) -> (String, bool) {
    match (ticked, pattern) {
        (_, PatternState::Invalid(why)) => (why.clone(), true),
        (0, PatternState::Empty) => ("Tick tabs, or type a URL Pattern such as localhost:3000/*, to read them".to_string(), false),
        (n, PatternState::Empty) => (format!("{} to read", plural(n, "tab")), false),
        (0, PatternState::Valid(_, p)) => (format!("{p} — matches {} now, and tabs opened later", plural(matching, "tab")), false),
        (n, PatternState::Valid(_, p)) => (format!("{} to read, and {p} — matches {} now, and tabs opened later", plural(n, "tab"), plural(matching, "tab")), false),
    }
}

/// The tab of a connected (or lost) Device Browser: the browser's tabs and
/// workers, a URL Pattern, the Live Log Space to read into, and Follow. Off
/// or connecting, a card says so (no Shell, no dock, no Transfers).
pub(super) fn tab(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    let stage = computed(move || devs.rt_with(&n, |rt| rt.conn));
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG.get())).test_id("dev-reads").child(dynamic(move || match stage.get() {
        Conn::Off => off(w, name.clone()),
        Conn::Connecting => connecting(w, name.clone()),
        Conn::On | Conn::Lost => connected(w, name.clone()),
    }))
}

fn off(w: Ws, name: String) -> View {
    let error = w.dev.rt_with(&name, |rt| rt.error.clone());
    let (a, b) = (name.clone(), name.clone());
    let mut c = super::tab::card().test_id("dev-browser-off").child(ui(format!("{name} · Browser")).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get()))).child(
        text("Not connected. The tabs of the browser show once it is. Start Chrome or Edge with a remote debugging port, or press Open a browser in Settings.")
            .font_family(SANS)
            .text_size(px(font::MD))
            .text_color(rgb(pal::FG2.get())),
    );
    if !error.is_empty() {
        c = c.child(text(format!("Last try: {error}")).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).test_id("dev-error"));
    }
    super::tab::centered(
        c.child(
            view()
                .flex_row()
                .gap(px(sp::MD))
                .child(super::tab::button("Connect", "dev-connect", true, move || super::connect(w, &a)))
                .child(super::tab::button("Settings", "dev-open-settings", false, move || w.dev.update(&b, |rt| rt.view = DView::Settings))),
        ),
    )
}

fn connecting(w: Ws, name: String) -> View {
    let n = name.clone();
    super::tab::centered(
        super::tab::card()
            .test_id("dev-browser-connecting")
            .child(ui(format!("Connecting to {name}…")).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(super::tab::sign_in(w, name))
            .child(view().flex_row().child(super::tab::button("Cancel", "dev-cancel", false, move || super::disconnect(w, &n)))),
    )
}

/// The Live Log Spaces to read this Device's files into, by id and name: any
/// of them (a Live Log Space follows files on several Devices).
fn spaces_of(w: Ws, _device: &str) -> Vec<(u64, String)> {
    crate::live::spaces(w)
}

fn connected(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    let model = computed(move || devs.rt_with(&n, |rt| (rt.conn, rt.lost_at.clone(), rt.browser.clone())));

    // The head: which browser, and where.
    let n = name.clone();
    let head = dynamic(move || {
        let (_, _, b) = model.get();
        let address = devs.get(&n).map(|d| d.address()).unwrap_or_default();
        let counts = b.state.as_ref().map(|s| (s.tabs.iter().filter(|t| !t.kind.is_worker()).count(), s.tabs.iter().filter(|t| t.kind.is_worker()).count())).unwrap_or((0, 0));
        view()
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::MD))
            .px(px(LIST_PAD_X))
            .py(px(sp::MD))
            .child(icon(super::dock::kind_icon(Kind::Browser), size::ICON_LG).text_color(rgb(pal::MUTED.get())))
            .child(ui(format!("{n} · {}", if b.version.is_empty() { "Browser".to_string() } else { browser_name(&b.version) })).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())).test_id("dev-browser-name"))
            .child(spacer())
            .child(mono(format!("{address} · {}, {}", plural(counts.0, "tab"), plural(counts.1, "worker"))).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("dev-browser-counts"))
    });

    // Lost: the list stays, and a line says so.
    let lost = dynamic(move || {
        let (conn, at, _) = model.get();
        if conn != Conn::Lost {
            return view();
        }
        view()
            .flex_none()
            .mx(px(LIST_PAD_X))
            .mb(px(sp::SM))
            .px(px(sp::XL))
            .py(px(sp::MD))
            .rounded(px(radius::MD))
            .bg(rgb(pal::WARN_SOFT.get()))
            .border_1()
            .border_color(rgb(pal::WARN_EDGE.get()))
            .test_id("dev-browser-lost")
            .child(ui(format!("Connection lost at {at} — retrying. The list shows what was open then.")).truncate().text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())))
    });

    // The tabs, then the workers.
    let n = name.clone();
    let list = dynamic(move || {
        let (conn, _, b) = model.get();
        let tabs = b.state.map(|s| s.tabs).unwrap_or_default();
        let matcher = match pattern_state(&b.pattern) {
            PatternState::Valid(m, _) => Some(m),
            _ => None,
        };
        let (pages, workers) = rows(&tabs, &b.ticks, matcher.as_ref());
        let mut v = view().pb(px(sp::SM)).opacity(if conn == Conn::Lost { alpha::DIM } else { 1.0 }).test_id("dev-browser-tabs");
        v = v.child(cap("TABS").px(px(LIST_PAD_X)).py(px(sp::SM)));
        if pages.is_empty() {
            v = v.child(text("No tab is open in the browser.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(LIST_PAD_X)).py(px(sp::SM)).test_id("dev-browser-no-tabs"));
        }
        for r in &pages {
            v = v.child(tab_row(w, &n, r));
        }
        if !workers.is_empty() {
            v = v.child(cap("SERVICE WORKERS AND SHARED WORKERS").px(px(LIST_PAD_X)).pt(px(sp::XL)).pb(px(sp::SM)));
            for r in &workers {
                v = v.child(tab_row(w, &n, r));
            }
        }
        v
    });

    // The foot: the URL Pattern, what will be read, the Log Space, Follow.
    let typed = signal(devs.rt_with(&name, |rt| rt.browser.pattern.clone()));
    let n = name.clone();
    let pattern_field = input()
        .flex_1()
        .h(px(size::SMALL_BAR_H))
        .px(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .font_family(crate::kit::mono_family())
        .text_size(px(font::MD))
        .placeholder("localhost:3000/*")
        .label("URL Pattern")
        .value(typed)
        .on_change(move |s: &str| {
            typed.set(s.to_string());
            let s = s.to_string();
            devs.update(&n, move |rt| rt.browser.pattern = s);
        })
        .on_submit({
            let n = name.clone();
            move |_: &str| press_follow(w, &n, typed)
        })
        .test_id("dev-url-pattern");
    let line = dynamic(move || {
        let (_, _, b) = model.get();
        let pattern = pattern_state(&b.pattern);
        let tabs = b.state.map(|s| s.tabs).unwrap_or_default();
        let matching = match &pattern {
            PatternState::Valid(m, _) => tabs.iter().filter(|t| !t.kind.is_worker() && m.is_match(&t.url)).count(),
            _ => 0,
        };
        let ticked = tabs.iter().filter(|t| b.ticks.contains(&t.target_id)).count();
        let (said, bad) = foot_text(ticked, &pattern, matching);
        view().min_w(px(0.0)).test_id("dev-browser-selection").child(ui(said).truncate().text_size(px(font::MONO)).text_color(rgb(if bad { pal::ERROR.get() } else { pal::HINT.get() })))
    });
    // Which Log Space: a new one named after the Device, or one of this Device's that is open.
    let n = name.clone();
    let spaces = dynamic(move || {
        let (_, _, b) = model.get();
        let mut chips = view().flex_row().flex_wrap().items_center().gap(px(sp::SM)).child(ui("Into").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())));
        let mut options: Vec<(Option<u64>, String, String)> = vec![(None, format!("New Log Space “{n}”"), "dev-into-new".to_string())];
        for (id, sname) in spaces_of(w, &n) {
            options.push((Some(id), sname, format!("dev-into-{id}")));
        }
        // A Log Space that was closed meanwhile is not chosen any more.
        let chosen = if options.iter().any(|(id, _, _)| *id == b.into) { b.into } else { None };
        for (id, label, test) in options {
            let on = chosen == id;
            let n = n.clone();
            chips = chips.child(
                row_btn()
                    .h(px(size::BTN_SM))
                    .px(px(sp::MD))
                    .rounded(px(radius::MD))
                    .bg(soft_ground(on))
                    .label(label.clone())
                    .test_id(&test)
                    .on_press(move || devs.update(&n, |rt| rt.browser.into = id))
                    .child(ui(label).text_size(px(font::MONO)).text_color(rgb(if on { pal::ACCENT.get() } else { pal::FG2.get() }))),
            );
        }
        chips
    });
    let n = name.clone();
    let follow_btn = dynamic(move || {
        let (_, _, b) = model.get();
        let ready = !matches!(pattern_state(&b.pattern), PatternState::Invalid(_)) && (!b.ticks.is_empty() || !b.pattern.trim().is_empty());
        let n = n.clone();
        view().opacity(if ready { 1.0 } else { alpha::DIM }).child(super::tab::button("Follow", "dev-browser-follow", true, move || press_follow(w, &n, typed)))
    });
    let foot = view()
        .flex_none()
        .gap(px(sp::SM))
        .px(px(LIST_PAD_X))
        .py(px(sp::MD))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("dev-browser-foot")
        .child(view().flex_row().items_center().gap(px(sp::MD)).child(ui("URL Pattern").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get()))).child(pattern_field))
        .child(line)
        .child(view().flex_row().items_center().gap(px(sp::MD)).child(view().flex_1().min_w(px(0.0)).child(spaces)).child(follow_btn));
    view().flex_1().min_h(px(0.0)).child(head).child(lost).child(scroll().flex_1().min_h(px(0.0)).child(list)).child(foot)
}

/// A row of the list: a box to tick, the title over the URL.
fn tab_row(w: Ws, name: &str, r: &Row) -> View {
    let (devs, n, id) = (w.dev, name.to_string(), r.target_id.clone());
    let kind = match r.kind {
        TabKind::Page => "",
        TabKind::ServiceWorker => "Service worker · ",
        TabKind::SharedWorker => "Shared worker · ",
    };
    let mut sub = view().flex_row().items_center().gap(px(sp::SM)).child(mono(format!("{kind}{}", r.url)).flex_shrink(1.0).min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())));
    if r.matches {
        sub = sub.child(ui("matches").flex_none().text_size(px(font::CAP)).text_color(rgb(pal::ACCENT.get())));
    }
    row_btn()
        .gap(px(sp::MD))
        .px(px(LIST_PAD_X))
        .py(px(ROW_PY))
        .bg(rgb(if r.ticked { pal::ACCENT_WASH.get() } else { pal::BG.get() }))
        .label(format!("Tick {} to read it", r.title))
        .test_id(&format!("dev-tab-{}", r.target_id))
        .on_press(move || {
            devs.update(&n, |rt| {
                if let Some(i) = rt.browser.ticks.iter().position(|t| t == &id) {
                    rt.browser.ticks.remove(i);
                } else {
                    rt.browser.ticks.push(id.clone());
                }
            })
        })
        .child(checkbox(r.ticked, size::ICON, pal::ACCENT.get(), ic::CHECK))
        .child(view().flex_1().min_w(px(0.0)).gap(px(sp::XXS)).child(ui(r.title.clone()).truncate().text_color(rgb(pal::FG.get()))).child(sub))
}

/// Follow, pressed (or Enter in the URL Pattern field): what is picked goes to
/// [`follow`], and what was said or not done is told. A Follow that worked
/// clears the ticks and the field.
fn press_follow(w: Ws, name: &str, typed: Signal<String>) {
    let (tabs, ticks, pattern, into) = w.dev.rt_with(name, |rt| (rt.browser.state.as_ref().map(|s| s.tabs.clone()).unwrap_or_default(), rt.browser.ticks.clone(), rt.browser.pattern.clone(), rt.browser.into));
    let picks = match follow_picks(name, &tabs, &ticks, &pattern) {
        Ok(p) => p,
        Err(e) => return w.say(e),
    };
    // A Follow that worked opens its Log Space, and this tab, which owns the
    // field's signal, goes: the field is cleared before, and given back when
    // it did not work (then this tab is still here).
    let held = typed.get();
    typed.set(String::new());
    match follow(w, FollowRequest { device: name.to_string(), picks, into, name: None }) {
        Ok(said) => {
            w.dev.update(name, |rt| {
                rt.browser.ticks.clear();
                rt.browser.pattern.clear();
            });
            w.say(said);
        }
        Err(e) => {
            typed.set(held);
            w.say(e);
        }
    }
}

// ----- Settings: Open a browser, Test -----------------------------------------------

/// A line of Settings that says what a button did: nothing yet, under way, done, or why not.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Note {
    #[default]
    None,
    Working(String),
    Done(String),
    Failed(String),
}

impl Note {
    pub fn text(&self) -> &str {
        match self {
            Note::None => "",
            Note::Working(t) | Note::Done(t) | Note::Failed(t) => t,
        }
    }

    pub fn color(&self) -> u32 {
        match self {
            Note::None | Note::Working(_) => pal::HINT.get(),
            Note::Done(_) => pal::OK_TEXT.get(),
            Note::Failed(_) => pal::ERROR.get(),
        }
    }
}

/// "Open a browser": starts Chrome or Edge with the Device's port and the
/// app's own profile for it, off the UI thread, and says on `note` what came
/// of it. `over` is the browser path of the form.
pub fn open_a_browser(w: Ws, device: &str, over: String, port: u16, note: Signal<Note>) {
    note.set(Note::Working(format!("Opening a browser on 127.0.0.1:{port}…")));
    let device = device.to_string();
    let over = if over.trim().is_empty() { None } else { Some(over) };
    w.root.run(|| {
        spawn(async move {
            let r = blocking(move || browser_launch::open_browser(over.as_deref(), port, &crate::picker::config_dir(), &device, None, browser_launch::WAIT)).await.unwrap_or_else(|e| Err(e.to_string()));
            note.set(match r {
                Ok(opened) => Note::Done(opened_text(&opened, port)),
                Err(e) => Note::Failed(e),
            });
        })
    });
}

/// Test: connects to the browser at `endpoint` off the UI thread, and says on
/// `note` its version, `host:port` and how many tabs are open. No Log Space.
pub fn test_browser(w: Ws, endpoint: Endpoint, note: Signal<Note>) {
    note.set(Note::Working(format!("Connecting to {endpoint}…")));
    w.root.run(|| {
        spawn(async move {
            let r = blocking(move || runtime().block_on(test(endpoint))).await.unwrap_or_else(|e| Err(e.to_string()));
            note.set(match r {
                Ok(said) => Note::Done(said),
                Err(e) => Note::Failed(e),
            });
        })
    });
}

/// Reaches the browser at `endpoint`, checks it is Chromium and counts its
/// tabs (pages; workers are listed apart): the sentence Test says. Reads
/// nothing from any tab.
pub async fn test(endpoint: Endpoint) -> Result<String, String> {
    let version = cdp::probe(&endpoint).await.map_err(|e| e.to_string())?;
    let hub = BrowserHub::spawn(&tokio::runtime::Handle::current(), endpoint.clone());
    let mut state = hub.subscribe();
    let tabs = tokio::time::timeout(TEST_WAIT, async {
        loop {
            let now = state.borrow_and_update().clone();
            match now.status {
                HubStatus::Connected { .. } => return Ok(now.tabs.iter().filter(|t| !t.kind.is_worker()).count()),
                HubStatus::Retrying { error } | HubStatus::Failed { error } => return Err(error),
                HubStatus::Connecting => {}
            }
            if state.changed().await.is_err() {
                return Err("The connection to the browser ended".to_string());
            }
        }
    })
    .await
    .map_err(|_| format!("The browser at {endpoint} did not list its tabs in {} s", TEST_WAIT.as_secs()))??;
    Ok(test_text(&version.browser, &endpoint.to_string(), tabs))
}

/// `Chrome/131.0.6778.86` -> `Chrome 131`, `Edg/131.0.2903.51` -> `Edge 131`,
/// `HeadlessChrome/131.0.0.0` -> `Chrome 131 (headless)`; a name not known
/// stays as the browser wrote it.
pub fn browser_name(browser: &str) -> String {
    let Some((product, version)) = browser.split_once('/') else { return browser.to_string() };
    let major = version.split('.').next().filter(|m| !m.is_empty() && m.chars().all(|c| c.is_ascii_digit()));
    let (name, tail) = match product {
        "Chrome" => ("Chrome", ""),
        "HeadlessChrome" => ("Chrome", " (headless)"),
        "Edg" => ("Edge", ""),
        "Brave" => ("Brave", ""),
        _ => return browser.to_string(),
    };
    match major {
        Some(m) => format!("{name} {m}{tail}"),
        None => format!("{name}{tail}"),
    }
}

/// What Test says: `Edge 131 at 127.0.0.1:9222, 3 tabs open.`
pub fn test_text(browser: &str, authority: &str, tabs: usize) -> String {
    format!("{} at {authority}, {} open.", browser_name(browser), plural(tabs, "tab"))
}

/// What "Open a browser" says when it worked.
pub fn opened_text(opened: &Opened, port: u16) -> String {
    match opened {
        Opened::AlreadyRunning => format!("A browser already answers on 127.0.0.1:{port}: Connect uses it."),
        Opened::Started { program, .. } => {
            let name = program.file_stem().and_then(|s| s.to_str()).unwrap_or("The browser");
            format!("Opened {name} on 127.0.0.1:{port} with this app’s own profile. Connect when it is up.")
        }
    }
}

/// Whether `host` is this computer: only a browser that listens there is not open to the network.
pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    h.is_empty() || h == "localhost" || h == "::1" || h.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str, kind: TabKind, url: &str, title: &str) -> TabInfo {
        TabInfo { target_id: id.into(), kind, url: url.into(), title: title.into() }
    }

    fn some_tabs() -> Vec<TabInfo> {
        vec![
            tab("a", TabKind::Page, "http://localhost:3000/cart", "Cart"),
            tab("w", TabKind::ServiceWorker, "http://localhost:3000/sw.js", ""),
            tab("b", TabKind::Page, "https://example.com/docs?x=1#top", ""),
            tab("c", TabKind::Page, "http://localhost:3000/checkout", "Checkout"),
            tab("s", TabKind::SharedWorker, "http://localhost:3000/shared.js", "shared"),
        ]
    }

    #[test]
    fn a_tab_is_called_by_its_title_else_its_url() {
        assert_eq!(title_of(&tab("a", TabKind::Page, "http://localhost:3000/cart", "Cart")), "Cart");
        assert_eq!(title_of(&tab("b", TabKind::Page, "https://example.com/docs?x=1#top", "  ")), "example.com/docs");
        assert_eq!(title_of(&tab("c", TabKind::Page, "", "")), "(untitled)");
    }

    #[test]
    fn pages_and_workers_are_listed_apart_in_the_browsers_order() {
        let ticks = vec!["c".to_string(), "w".to_string()];
        let (pages, workers) = rows(&some_tabs(), &ticks, None);
        assert_eq!(pages.iter().map(|r| r.target_id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(workers.iter().map(|r| r.target_id.as_str()).collect::<Vec<_>>(), ["w", "s"]);
        assert_eq!(pages.iter().map(|r| r.ticked).collect::<Vec<_>>(), [false, false, true]);
        assert!(workers[0].ticked && !workers[1].ticked);
        assert_eq!(pages[1].title, "example.com/docs");
        assert!(pages.iter().chain(&workers).all(|r| !r.matches), "no pattern: nothing matches");
    }

    #[test]
    fn a_url_pattern_marks_the_pages_it_matches_and_never_a_worker() {
        let m = UrlMatcher::new("localhost:3000/*").unwrap();
        let (pages, workers) = rows(&some_tabs(), &[], Some(&m));
        assert_eq!(pages.iter().map(|r| r.matches).collect::<Vec<_>>(), [true, false, true]);
        assert!(workers.iter().all(|r| !r.matches), "the sw.js of the same host is not a tab");
    }

    #[test]
    fn the_pattern_field_is_checked() {
        assert!(matches!(pattern_state(""), PatternState::Empty));
        assert!(matches!(pattern_state("   "), PatternState::Empty));
        match pattern_state(" http://localhost:3000/* ") {
            PatternState::Valid(m, kept) => {
                assert_eq!(kept, "localhost:3000/*");
                assert!(m.is_match("http://localhost:3000/cart"));
            }
            other => panic!("{other:?}"),
        }
        match pattern_state("localhost:[3000/*") {
            PatternState::Invalid(why) => assert!(why.starts_with("The URL Pattern “localhost:[3000/*” is not valid"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn follow_reads_the_ticked_tabs_then_the_pattern() {
        let ticks = vec!["c".to_string(), "gone".to_string(), "a".to_string()];
        let picks = follow_picks("chrome-dev", &some_tabs(), &ticks, "http://localhost:3000/*").unwrap();
        assert_eq!(
            picks,
            vec![
                Pick { spec: SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "http://localhost:3000/cart".into(), last_url: "http://localhost:3000/cart".into() }, target_id: Some("a".into()) },
                Pick { spec: SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "http://localhost:3000/checkout".into(), last_url: "http://localhost:3000/checkout".into() }, target_id: Some("c".into()) },
                Pick { spec: SourceSpec::UrlPattern { device: "chrome-dev".into(), pattern: "localhost:3000/*".into() }, target_id: None },
            ]
        );
        // The source of a tab is named `<device> › <host/path>`.
        assert_eq!(picks[0].spec.label(), "chrome-dev › localhost:3000/cart");
        assert_eq!(picks[2].spec.label(), "chrome-dev › localhost:3000/*");
    }

    #[test]
    fn follow_needs_something_picked_and_a_good_pattern() {
        let e = follow_picks("chrome-dev", &some_tabs(), &[], "").unwrap_err();
        assert!(e.contains("Tick a tab"), "{e}");
        // A tick of a tab that is no longer there is nothing.
        assert!(follow_picks("chrome-dev", &some_tabs(), &["gone".to_string()], "").is_err());
        let e = follow_picks("chrome-dev", &some_tabs(), &["a".to_string()], "localhost:[3000/*").unwrap_err();
        assert!(e.contains("is not valid") && e.contains("Fix it"), "{e}");
        // A tick alone, a pattern alone.
        assert_eq!(follow_picks("d", &some_tabs(), &["a".to_string()], "").unwrap().len(), 1);
        assert_eq!(follow_picks("d", &[], &[], "localhost:3000/*").unwrap().len(), 1);
    }

    #[test]
    fn the_line_over_follow_says_what_will_be_read() {
        let valid = pattern_state("localhost:3000/*");
        assert!(!foot_text(0, &PatternState::Empty, 0).1);
        assert!(foot_text(0, &PatternState::Empty, 0).0.contains("localhost:3000/*"));
        assert_eq!(foot_text(2, &PatternState::Empty, 0).0, "2 tabs to read");
        assert_eq!(foot_text(1, &PatternState::Empty, 0).0, "1 tab to read");
        assert_eq!(foot_text(0, &valid, 2).0, "localhost:3000/* — matches 2 tabs now, and tabs opened later");
        assert_eq!(foot_text(1, &valid, 1).0, "1 tab to read, and localhost:3000/* — matches 1 tab now, and tabs opened later");
        let bad = pattern_state("[");
        let (said, is_bad) = foot_text(3, &bad, 0);
        assert!(is_bad && said.contains("not valid"), "{said}");
    }

    #[test]
    fn a_browser_is_named_as_a_person_would() {
        assert_eq!(browser_name("Chrome/131.0.6778.86"), "Chrome 131");
        assert_eq!(browser_name("Edg/131.0.2903.51"), "Edge 131");
        assert_eq!(browser_name("HeadlessChrome/131.0.0.0"), "Chrome 131 (headless)");
        assert_eq!(browser_name("Firefox/120"), "Firefox/120");
        assert_eq!(browser_name("Chrome"), "Chrome");
        assert_eq!(browser_name("Chrome/x"), "Chrome");
    }

    #[test]
    fn test_says_the_version_the_address_and_the_tabs() {
        assert_eq!(test_text("Edg/131.0.2903.51", "127.0.0.1:9222", 3), "Edge 131 at 127.0.0.1:9222, 3 tabs open.");
        assert_eq!(test_text("Chrome/131.0.6778.86", "localhost:9333", 1), "Chrome 131 at localhost:9333, 1 tab open.");
        assert_eq!(test_text("Chrome/131.0.6778.86", "localhost:9333", 0), "Chrome 131 at localhost:9333, 0 tabs open.");
    }

    #[test]
    fn open_a_browser_says_what_it_did() {
        assert_eq!(opened_text(&Opened::AlreadyRunning, 9222), "A browser already answers on 127.0.0.1:9222: Connect uses it.");
        let started = Opened::Started { program: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into(), pid: 7 };
        assert_eq!(opened_text(&started, 9333), "Opened Google Chrome on 127.0.0.1:9333 with this app’s own profile. Connect when it is up.");
    }

    #[test]
    fn only_this_computer_is_a_loopback_host() {
        for h in ["", "  ", "localhost", "LOCALHOST", "127.0.0.1", "127.1.2.3", "::1", "[::1]"] {
            assert!(is_loopback_host(h), "{h:?}");
        }
        for h in ["10.0.0.5", "192.168.1.9", "dev-box", "chrome.example.com", "0.0.0.0", "[fe80::1]"] {
            assert!(!is_loopback_host(h), "{h:?}");
        }
    }

    #[test]
    fn a_notes_color_follows_what_happened() {
        assert_eq!(Note::None.text(), "");
        assert_eq!(Note::Done("ok".into()).text(), "ok");
        assert_ne!(Note::Done("x".into()).color(), Note::Failed("x".into()).color());
        assert_eq!(Note::Working("x".into()).color(), Note::None.color());
    }

    #[test]
    fn the_endpoint_is_the_devices_host_and_port() {
        let mut d = Device::new("chrome-dev", Kind::Browser);
        assert_eq!(endpoint_of(&d), Endpoint::new("127.0.0.1", 9222));
        d.host = " [::1] ".into();
        d.port = 9333;
        assert_eq!(endpoint_of(&d), Endpoint::new("::1", 9333));
        d.host = "10.0.0.5".into();
        assert_eq!(endpoint_of(&d).to_string(), "10.0.0.5:9333");
    }

    #[test]
    fn a_device_has_one_hub_until_it_lets_go() {
        // Nothing listens on port 1: the hub only tries, and ends when it is dropped.
        let mut d = Device::new("hub-test-device", Kind::Browser);
        d.port = 1;
        assert!(hub_of(&d.name).is_none());
        let first = ensure_hub(&d);
        assert_eq!(*first.endpoint(), endpoint_of(&d));
        assert!(hub_of(&d.name).is_some());
        // The same hub while the address is the same; another one when it was edited.
        let again = ensure_hub(&d);
        assert!(std::ptr::eq(first.endpoint(), again.endpoint()));
        d.port = 2;
        let moved = ensure_hub(&d);
        assert_eq!(moved.endpoint().port, 2);
        assert_eq!(hub_of(&d.name).unwrap().endpoint().port, 2);
        drop_hub(&d.name);
        assert!(hub_of(&d.name).is_none());
    }
}
