//! The Open picker (⌘O) on a Device: `prod-2` lists its Default Logs'
//! folder with the Default Logs ticked; `prod-2:/var/log/api/` lists that
//! folder over SFTP (as the Device tab's Files does); a file or a glob ticks
//! what it names; `prod-2$ kubectl logs -f worker` is a Remote Command. The
//! verb is Follow: the files open in a new Live Log Space, or in one already
//! open ("Follow other files…" opens the picker on `prod-2:` into its space).

use crate::device::{self, Device, FileEntry, Follow};
use crate::devices::Conn;
use crate::kit::*;
use crate::picker::{Recent, Verb};
use crate::picker_ui::{Since, foot, go_button, opt, opt_off, options_button, orow, pop_menu, seg, sentence, tok};
use crate::state::*;
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::rc::Rc;

/// The picker's Device part (on `Live`).
#[derive(Clone, Copy)]
pub struct PkState {
    /// The Live Log Space Follow adds to (None: a new one).
    pub into: Signal<Option<u64>>,
    pub into_menu: Signal<bool>,
    /// Files ticked, by path on the Device.
    pub ticks: Signal<Vec<String>>,
    /// The folder listed: Device, folder, and what it holds (`None`: being read).
    pub listing: Signal<Option<(String, String, Option<Result<Vec<FileEntry>, String>>)>>,
    /// The Device the Default Logs were ticked for.
    seeded: Signal<String>,
    /// The Device the picker started connecting (once: after a failure it
    /// waits for Try again).
    tried: Signal<String>,
}

impl PkState {
    pub fn new() -> Self {
        PkState { into: signal(None), into_menu: signal(false), ticks: signal(Vec::new()), listing: signal(None), seeded: signal(String::new()), tried: signal(String::new()) }
    }

    pub fn reset(self) {
        self.into.set(None);
        self.into_menu.set(false);
        self.ticks.set(Vec::new());
        self.seeded.set(String::new());
        self.tried.set(String::new());
    }
}

impl Default for PkState {
    fn default() -> Self {
        Self::new()
    }
}

/// What is typed, read for a Device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    /// A Device's name alone: its Default Logs.
    Device(String),
    /// `prod-2:` and what follows (a folder, a file, a glob; empty: the Device's home).
    Path(String, String),
    /// `prod-2$ kubectl logs -f worker`.
    Command(String, String),
}

pub fn parse(q: &str) -> Option<Typed> {
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    if let Some((d, c)) = q.split_once('$') {
        if !d.contains(':') && !d.contains('/') {
            return Some(Typed::Command(d.trim().to_string(), c.trim().to_string()));
        }
    }
    match q.split_once(':') {
        Some((d, p)) => Some(Typed::Path(d.trim().to_string(), p.trim().to_string())),
        None => Some(Typed::Device(q.to_string())),
    }
}

fn device_of(t: &Typed) -> &str {
    match t {
        Typed::Device(d) | Typed::Path(d, _) | Typed::Command(d, _) => d,
    }
}

/// The Device's Default Logs, as typed in its Settings (folders end with `/`).
fn default_logs(d: &Device) -> Vec<String> {
    d.default_logs.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

/// The folder listed for what is typed.
fn dir_for(d: &Device, t: &Typed) -> String {
    match t {
        Typed::Path(_, p) if !p.is_empty() => device::dir_of(p),
        _ => device::dir_of(&d.home()),
    }
}

/// A rotated file (`app.log.1`) or an archive (`.gz`): not ticked by a Default Logs folder.
fn rotated_or_archive(name: &str) -> bool {
    name.rsplit('.').next().is_some_and(|ext| ext.chars().all(|c| c.is_ascii_digit()) || ext == "gz" || ext == "zip")
}

/// Lists the folder for what is typed, and ticks the Default Logs when only a Device is typed.
pub fn install(w: Ws) {
    let pk = w.live.pk;
    effect(move || {
        if !w.pk_open.get() {
            return;
        }
        let q = w.pk_q.get();
        if crate::picker::is_local(q.trim()) {
            return;
        }
        let Some(t) = parse(&q) else { return };
        let Some(d) = w.dev.get(device_of(&t)) else { return };
        // Not connected yet: it connects first, and asks here (`connecting`).
        let conn = w.dev.rt.with(|m| m.get(&d.name).map(|r| r.conn)).unwrap_or_default();
        if d.supported() && conn != Conn::On {
            let name = d.name.clone();
            untracked(|| {
                if conn == Conn::Off && pk.tried.get() != name {
                    pk.tried.set(name.clone());
                    crate::devices::connect_quiet(w, &name);
                }
            });
            return;
        }
        if matches!(t, Typed::Command(..)) {
            return;
        }
        let dir = dir_for(&d, &t);
        untracked(|| {
            // Another Device: the ticks were its.
            if pk.listing.with(|l| l.as_ref().is_some_and(|(n, _, _)| *n != d.name)) {
                pk.ticks.set(Vec::new());
            }
            if pk.listing.with(|l| l.as_ref().is_some_and(|(n, p, r)| *n == d.name && *p == dir && r.is_some())) {
                return;
            }
            pk.listing.set(Some((d.name.clone(), dir.clone(), None)));
            let seed = matches!(t, Typed::Device(_)) && pk.seeded.get() != d.name;
            w.root.run(|| {
                spawn(async move {
                    let (d2, dir2) = (d.clone(), dir.clone());
                    let r = blocking(move || device::remote().list(&d2, &dir2)).await.unwrap_or_else(|e| Err(e.to_string()));
                    if seed {
                        // The Default Logs: files as named, and the logs in a folder named.
                        let mut t = Vec::new();
                        for p in default_logs(&d) {
                            if p.ends_with('/') {
                                if p == dir {
                                    if let Ok(v) = &r {
                                        t.extend(v.iter().filter(|e| !e.is_dir && !rotated_or_archive(&e.name)).map(|e| format!("{dir}{}", e.name)));
                                    }
                                }
                            } else {
                                t.push(p);
                            }
                        }
                        pk.ticks.set(t);
                        pk.seeded.set(d.name.clone());
                    }
                    pk.listing.set(Some((d.name.clone(), dir, Some(r))));
                })
            });
        });
    });
}

/// The picker left a Device it was signing in to (another one is typed, a
/// path of this Mac, or it closed) while that one still asks: the question
/// is cancelled, so it is not left waiting where nobody sees it.
pub fn install_leave(w: Ws) {
    let pk = w.live.pk;
    effect(move || {
        let open = w.pk_open.get();
        let q = w.pk_q.get();
        let tried = pk.tried.get();
        if tried.is_empty() {
            return;
        }
        let here = open && !crate::picker::is_local(q.trim()) && parse(&q).is_some_and(|t| device_of(&t) == tried);
        if here {
            return;
        }
        untracked(|| {
            let rt = w.dev.rt_of(&tried);
            if rt.conn == Conn::Connecting && (rt.ask.is_some() || rt.host_key.is_some()) {
                crate::devices::release_quiet(w, &tried);
            }
            pk.tried.set(String::new());
        });
    });
}

/// What Follow reads now: the files ticked, or the file or glob typed, or the command.
pub fn targets(w: Ws) -> Option<(String, Vec<Follow>, bool)> {
    let t = parse(&w.pk_q.get())?;
    let d = w.dev.get(device_of(&t))?;
    match &t {
        Typed::Command(_, c) if !c.is_empty() => return Some((d.name, vec![Follow::Command(c.clone())], false)),
        Typed::Command(..) => return Some((d.name, Vec::new(), false)),
        _ => {}
    }
    let ticks = w.live.pk.ticks.get();
    if !ticks.is_empty() {
        return Some((d.name, ticks.into_iter().map(Follow::File).collect(), false));
    }
    let Typed::Path(_, p) = &t else { return Some((d.name, Vec::new(), false)) };
    if p.is_empty() || p.ends_with('/') {
        return Some((d.name, Vec::new(), false));
    }
    let entries = w.live.pk.listing.with(|l| match l {
        Some((n, dir, Some(Ok(v)))) if *n == d.name && *dir == device::dir_of(p) => Some(v.clone()),
        _ => None,
    });
    if device::is_glob(p) {
        // Files per Live Glob: the newest-changed files win.
        let cap = w.set.prefs.with_untracked(|p| p.number("globFiles")).max(1) as usize;
        let picks = entries.map(|v| device::glob_newest(p, &v, cap).0).unwrap_or_default();
        let dir = device::dir_of(p);
        return Some((d.name, picks.into_iter().map(|n| Follow::File(format!("{dir}{n}"))).collect(), true));
    }
    Some((d.name, vec![Follow::File(p.clone())], false))
}

/// The Rotated Files of `files` in the folder listed (`app.log.1`, `app.log.2.gz`).
fn rotated_of(w: Ws, files: &[String]) -> Vec<String> {
    let listing = w.live.pk.listing.with_untracked(|l| match l {
        Some((_, dir, Some(Ok(v)))) => Some((dir.clone(), v.clone())),
        _ => None,
    });
    let Some((dir, entries)) = listing else { return Vec::new() };
    let mut out = Vec::new();
    for f in files {
        if device::dir_of(f) != dir {
            continue;
        }
        let base = f.rsplit('/').next().unwrap_or(f);
        let all = entries.iter().filter(|e| !e.is_dir).map(|e| (e.name.clone(), e.size, e.modified));
        for r in log_core::remote::rotated::order_rotated(base, all) {
            let p = format!("{dir}{}", r.name);
            if !files.contains(&p) && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Enter, Follow or Copy: the files open in a Live Log Space, or are copied
/// whole once into a new Static one.
pub fn go(w: Ws) {
    let Some((device, what, glob)) = targets(w) else { return };
    if what.is_empty() {
        return;
    }
    let o = w.pk_opt;
    let typed = match parse(&w.pk_q.get()) {
        Some(Typed::Path(_, p)) if glob => Some(p),
        _ => None,
    };
    let files: Vec<String> = what.iter().filter_map(|f| if let Follow::File(p) = f { Some(p.clone()) } else { None }).collect();
    if o.copy.get_untracked() && files.len() == what.len() {
        let mut all = files.clone();
        if o.rot.get_untracked() {
            all.extend(rotated_of(w, &files));
        }
        w.close_picker();
        crate::devices::open_files(w, &device, all, false);
        w.say(format!("Copying {} of {device} into a new Static Log Space…", names_of(&what).join(", ")));
        crate::picker_ui::keep_recent(w, Recent { name: device.clone(), paths: files.into_iter().map(Into::into).collect(), device: Some(device), verb: Verb::Copy, glob: typed, at: crate::picker::now() });
        return;
    }
    let into = w.live.pk.into.get();
    let name = o.live_name.get_untracked().map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    let start = o.since.get_untracked().start(&o.at.get_untracked());
    w.close_picker();
    if !files.is_empty() {
        crate::picker_ui::keep_recent(w, Recent { name: name.clone().unwrap_or_else(|| device.clone()), paths: files.into_iter().map(Into::into).collect(), device: Some(device.clone()), verb: Verb::Follow, glob: typed.clone(), at: crate::picker::now() });
    }
    match typed {
        Some(pat) => follow_glob(w, &device, what, into, name, start, pat),
        None => super::follow_since(w, &device, what, into, name, start),
    }
}

/// Follows `what`, the files of the glob `pat` on `device` now, in the Live
/// Log Space `into` or a new one called `name`, each from `start`. The
/// files a Live Glob brings are not kept one by one: the glob is, and finds
/// what matches when the Log Space opens again; it keeps looking for files
/// that start to match.
fn follow_glob(w: Ws, device: &str, what: Vec<Follow>, into: Option<u64>, name: Option<String>, start: Option<String>, pat: String) {
    let start = start.filter(|t| !t.trim().is_empty());
    let what = what.into_iter().map(|f| (f, start.clone())).collect();
    let Some(id) = super::follow_with(w, device, what, into, name, false) else { return };
    let dir = device::dir_of(&pat);
    let pattern = pat.strip_prefix(&dir).unwrap_or(&pat).to_string();
    let space_name = w.name_of(id).unwrap_or_default();
    super::keep_sources(w, id, &space_name, vec![crate::saved::SourceSpec::LiveGlob { device: device.to_string(), dir, pattern, stopped: false }]);
    watch_glob(w, id, device.to_string(), pat);
}

/// A Live Glob of the Live Log Space `id` opened again: the files of
/// `dir``pattern` on `device` now (up to Files per Live Glob, the newest
/// first) are followed; unless the glob is stopped, it watches for new ones.
pub fn reopen_glob(w: Ws, id: u64, device: String, dir: String, pattern: String, stopped: bool) {
    let Some(d) = w.dev.get(&device) else {
        w.say(format!("No Device called {device}"));
        return;
    };
    let pat = format!("{dir}{pattern}");
    w.root.run(|| {
        spawn(async move {
            let (d2, dir2) = (d.clone(), dir.clone());
            match blocking(move || device::remote().list(&d2, &dir2)).await {
                Ok(Ok(v)) => {
                    let cap = w.set.prefs.with_untracked(|p| p.number("globFiles")).max(1) as usize;
                    let (picks, waiting) = device::glob_newest(&pat, &v, cap);
                    let followed = super::followed_files(w, id);
                    let new: Vec<(Follow, Option<String>)> = picks.into_iter().map(|n| format!("{dir}{n}")).filter(|p| !followed.contains(p)).map(|p| (Follow::File(p), None)).collect();
                    let room = cap.saturating_sub(followed.len());
                    let more = new.len().saturating_sub(room) + waiting;
                    let new: Vec<_> = new.into_iter().take(room).collect();
                    if new.is_empty() && !super::is_live(w, id) {
                        w.say(format!("No file of {pat} on {device} now"));
                    }
                    super::follow_with(w, &device, new, Some(id), None, false);
                    if more > 0 {
                        w.say(format!("{more} more file{} of {pat} wait — Files per Live Glob is {cap}", if more == 1 { "" } else { "s" }));
                    }
                    if !stopped && super::is_live(w, id) {
                        watch_glob(w, id, device, pat);
                    }
                }
                Ok(Err(e)) => w.say(format!("Could not look for {pat} on {device}: {e}")),
                Err(e) => w.say(format!("Could not look for {pat} on {device}: {e}")),
            }
        })
    });
}

/// One click on a Device's Recent entry: Follow or Copy again what it did.
pub fn reopen(w: Ws, r: Recent) {
    let Some(device) = r.device.clone() else { return };
    if w.dev.get(&device).is_none() {
        w.say(format!("No Device called {device} any more"));
        return;
    }
    let files: Vec<String> = r.paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    crate::picker_ui::keep_recent(w, Recent { at: crate::picker::now(), ..r.clone() });
    if r.verb == Verb::Copy {
        crate::devices::open_files(w, &device, files, false);
        return;
    }
    let what = files.into_iter().map(Follow::File).collect();
    let name = Some(r.name.clone()).filter(|n| *n != device);
    match r.glob {
        Some(pat) => follow_glob(w, &device, what, None, name, None, pat),
        None => super::follow(w, &device, what, None, name),
    }
}

fn names_of(what: &[Follow]) -> Vec<String> {
    what.iter()
        .map(|f| match f {
            Follow::File(p) => p.rsplit('/').next().unwrap_or(p).to_string(),
            Follow::Command(c) => c.clone(),
        })
        .collect()
}

/// Every "Look for new files every" seconds, while the Live Log Space `id`
/// is open: files of the glob `pat` that are not followed yet join it, up to
/// Files per Live Glob; the status bar says how many more wait.
pub fn watch_glob(w: Ws, id: u64, device: String, pat: String) {
    let secs = w.set.prefs.with_untracked(|p| p.number("globScan")).max(1);
    // Stopped since (its tab closed): this watch ends, even if it reads again.
    let stops = super::stops(id);
    w.root.run(|| {
        set_timeout(std::time::Duration::from_secs(secs), move || {
            if !super::is_live(w, id) || super::stops(id) != stops {
                return;
            }
            let Some(d) = w.dev.get(&device) else { return };
            let dir = device::dir_of(&pat);
            w.root.run(|| {
                spawn(async move {
                    let (d2, dir2) = (d.clone(), dir.clone());
                    if let Ok(Ok(v)) = blocking(move || device::remote().list(&d2, &dir2)).await {
                        let cap = w.set.prefs.with_untracked(|p| p.number("globFiles")).max(1) as usize;
                        let (picks, waiting) = device::glob_newest(&pat, &v, cap);
                        let followed = super::followed_files(w, id);
                        let new: Vec<Follow> = picks.into_iter().map(|n| format!("{dir}{n}")).filter(|p| !followed.contains(p)).map(Follow::File).collect();
                        let room = cap.saturating_sub(followed.len());
                        let more = new.len().saturating_sub(room) + waiting;
                        let new: Vec<Follow> = new.into_iter().take(room).collect();
                        if super::is_live(w, id) && super::stops(id) == stops {
                            if !new.is_empty() {
                                let n = new.len();
                                super::follow_with(w, &d.name, new.into_iter().map(|f| (f, None)).collect(), Some(id), None, false);
                                w.say(format!("{n} new file{} of {pat} joined", if n == 1 { "" } else { "s" }));
                            } else if more > 0 {
                                w.say(format!("{more} more file{} of {pat} wait — Files per Live Glob is {cap}", if more == 1 { "" } else { "s" }));
                            }
                        }
                    }
                    if super::stops(id) == stops {
                        watch_glob(w, id, device, pat);
                    }
                })
            });
        })
    });
}

fn note(t: impl Into<SharedString>, color: u32) -> View {
    view().p(px(14.0)).child(text(t.into()).font_family(SANS).text_size(px(12.0)).text_color(rgb(color)))
}

/// A Device not connected yet, in place of its folder: the steps of
/// connecting, then what it asks (a password, a key's passphrase, a one-time
/// code, a host key to trust), answered here; or why it failed, with Try
/// again. None once it is connected.
fn connecting(w: Ws, name: &str) -> Option<View> {
    let d = w.dev.get(name)?;
    let rt = w.dev.rt_of(name);
    if !d.supported() || rt.conn == Conn::On {
        return None;
    }
    let n = name.to_string();
    let title = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(icon(ic::DEVICES, 14.0).text_color(rgb(pal::HINT)))
        .child(ui(format!("Connecting to {name}")).text_size(px(13.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FG)))
        .child(mono(d.full()).flex_1().truncate().text_size(px(11.5)).text_color(rgb(pal::FAINT)));
    let mut card = view().mx(px(14.0)).my(px(10.0)).p(px(16.0)).gap(px(12.0)).rounded(px(8.0)).border_1().border_color(rgb(pal::LINE)).bg(rgb(pal::BG)).test_id("pk-connecting").child(title);
    let failed = rt.conn == Conn::Off && w.live.pk.tried.get() == n && !rt.error.is_empty();
    if failed || (rt.conn == Conn::Lost && d.asks) {
        let why = if failed { format!("Could not connect: {}", rt.error) } else { format!("Connection lost at {}.", rt.lost_at) };
        let again = n.clone();
        let settings = n.clone();
        return Some(
            card.child(text(why).font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::ERROR)).test_id("pk-connect-error")).child(
                view()
                    .flex_row()
                    .gap(px(8.0))
                    .child(crate::devices::tab::button("Try again", "pk-connect-again", true, move || crate::devices::connect_quiet(w, &again)))
                    .child(crate::devices::tab::button("Device Settings", "pk-connect-settings", false, move || {
                        w.close_picker();
                        crate::devices::open_settings(w, &settings);
                    })),
            ),
        );
    }
    let why = if rt.host_key.is_some() {
        "The first time on this server: check its key before trusting it. Once trusted it is not asked again."
    } else if rt.ask.is_some() {
        "Its folders show once you sign in. Nothing typed here is kept unless the Device's Settings say so."
    } else {
        "Its folders show once it is connected."
    };
    card = card.child(ui(why).text_size(px(12.0)).text_color(rgb(pal::MUTED))).child(crate::devices::tab::sign_in(w, n.clone()));
    let cancel = crate::devices::tab::button("Cancel", "pk-connect-cancel", false, move || {
        if w.dev.rt_of(&n).host_key.is_some() {
            crate::devices::trust(w, &n, false);
        } else if w.dev.rt_of(&n).ask.is_some() {
            crate::devices::answer(w, &n, None);
        } else {
            crate::devices::release_quiet(w, &n);
            crate::picker_ui::go_back(w);
        }
    });
    Some(view().py(px(4.0)).child(card.child(view().flex_row().child(spacer()).child(cancel))))
}

/// The list of the picker when a Device is typed.
pub fn body(w: Ws) -> View {
    let pk = w.live.pk;
    let q = w.pk_q.get();
    let Some(t) = parse(&q) else { return view() };
    let name = device_of(&t).to_string();
    let Some(_) = w.dev.get(&name) else {
        // Not a saved Device: the ones whose names start so.
        let all = w.dev.list.get();
        let like: Vec<Device> = all.into_iter().filter(|d| d.name.starts_with(&name)).collect();
        if like.is_empty() || name.contains('@') {
            return note(format!("No Device called {name}. Add it in the Devices dock (Add Device… or Quick Connect), then type its name here."), pal::MUTED);
        }
        let mut v = view().py(px(4.0)).child(view().h(px(26.0)).justify_end().pb(px(3.0)).px(px(14.0)).child(ui("Devices").text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FAINT))));
        for d in like {
            let n = d.name.clone();
            v = v.child(
                view()
                    .h(px(30.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(14.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .test_id(&format!("pk-device-{n}"))
                    .on_press(move || crate::picker_ui::nav(w, n.clone()))
                    .child(icon(ic::DEVICES, 14.0).text_color(rgb(pal::HINT)))
                    .child(mono(d.name.clone()).text_size(px(12.5)).text_color(rgb(pal::FG)))
                    .child(mono(d.full()).flex_1().truncate().text_size(px(11.5)).text_color(rgb(pal::FAINT))),
            );
        }
        return v;
    };
    if let Some(v) = connecting(w, &name) {
        return v;
    }
    if let Typed::Command(_, c) = &t {
        return note(
            if c.is_empty() { format!("Type the command to run on {name}; its output is the log: {name}$ kubectl logs -f worker") } else { format!("Runs {c} on {name}; what it prints is the log, read as it comes.") },
            pal::MUTED,
        );
    }
    let glob = matches!(&t, Typed::Path(_, p) if device::is_glob(p));
    let listing = pk.listing.get();
    let Some((n, dir, r)) = listing.filter(|(n, _, _)| *n == name) else { return note(format!("Reading {name}…"), pal::FAINT) };
    let _ = n;
    let mut v = view().py(px(4.0)).child(view().h(px(26.0)).justify_end().pb(px(3.0)).px(px(14.0)).child(ui(format!("{name}:{dir}")).text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FAINT))));
    let entries = match r {
        None => return v.child(note(format!("Listing {dir} on {name}…"), pal::FAINT)),
        Some(Err(e)) => return v.child(note(format!("Can't list {dir} on {name}: {e}"), pal::ERROR)),
        Some(Ok(e)) => e,
    };
    if dir != "/" {
        let up = device::dir_of(dir.trim_end_matches('/'));
        let n2 = name.clone();
        v = v.child(
            view()
                .h(px(30.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(14.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .test_id("pk-up")
                .on_press(move || crate::picker_ui::nav(w, format!("{n2}:{up}")))
                .child(icon(ic::UP, 14.0).text_color(rgb(pal::FAINT)))
                .child(mono("..").text_size(px(12.5))),
        );
    }
    let typed_path = match &t {
        Typed::Path(_, p) => p.clone(),
        _ => String::new(),
    };
    let picks = if glob { device::glob_picks(&typed_path, &entries) } else { Vec::new() };
    let ticks = pk.ticks.get();
    let copy = w.pk_opt.copy.get();
    for e in entries {
        let full = format!("{dir}{}", e.name);
        if e.is_dir {
            let (n2, into) = (name.clone(), format!("{full}/"));
            v = v.child(
                view()
                    .h(px(30.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(14.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .test_id(&format!("pk-dir-{}", e.name))
                    .on_press(move || crate::picker_ui::nav(w, format!("{n2}:{into}")))
                    .child(icon(ic::FOLDER, 14.0).text_color(rgb(pal::HINT)))
                    .child(mono(format!("{}/", e.name)).text_size(px(12.5)).text_color(rgb(pal::FG))),
            );
            continue;
        }
        // An archive cannot grow: it is copied whole (Copy whole), not followed.
        let archive = (e.name.ends_with(".gz") || e.name.ends_with(".zip")) && !copy;
        let on = !archive && (ticks.contains(&full) || picks.contains(&e.name) || (!glob && typed_path == full));
        let f2 = full.clone();
        let row = view()
            .h(px(30.0))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .px(px(14.0))
            .opacity(if archive || (glob && !on) { 0.45 } else { 1.0 })
            .bg(rgb(if on { pal::SELECTED } else { pal::BG }))
            .test_id(&format!("pk-rfile-{}", e.name))
            .child(checkbox(on, 14.0, pal::ACCENT, ic::CHECK))
            .child(icon(ic::FILE, 14.0).text_color(rgb(pal::HINT)))
            .child(mono(e.name.clone()).flex_1().min_w(px(0.0)).truncate().text_size(px(12.5)).text_color(rgb(pal::FG)))
            .child(mono(log_core::units::format_bytes(e.size)).flex_none().text_size(px(11.0)).text_color(rgb(pal::FAINT)));
        // No tag on the row: a dimmed archive says why when the pointer is on it.
        let row = if archive { row.tooltip(crate::start::tip("An archive: Copy whole reads it, Follow cannot")) } else { row };
        v = v.child(if archive || glob {
            row
        } else {
            row.cursor_pointer().hover(|s| s.bg(rgb(pal::HOVER))).on_press(move || {
                let mut t = pk.ticks.get();
                match t.iter().position(|x| *x == f2) {
                    Some(i) => {
                        t.remove(i);
                    }
                    None => t.push(f2.clone()),
                }
                pk.ticks.set(t);
            })
        });
    }
    v
}

/// `prod-2:/var/log/api/*.log` with another Device: `prod-3:/var/log/api/*.log`.
fn on_device(q: &str, name: &str) -> String {
    match q.trim().find([':', '$']) {
        Some(i) => format!("{name}{}", &q.trim()[i..]),
        None => format!("{name}:"),
    }
}

/// Devices whose files can be followed (SSH, for now).
fn followable(w: Ws) -> Vec<Device> {
    w.dev.list.get().into_iter().filter(|d| d.kind == device::Kind::Ssh).collect()
}

fn into_text(w: Ws, device: &str) -> String {
    let pk = w.live.pk;
    match pk.into.get().and_then(|id| super::spaces(w).into_iter().find(|(i, _)| *i == id).map(|(_, n)| n)) {
        Some(n) => n,
        None => {
            let taken = w.spaces.with(|v| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>());
            let base = w.pk_opt.live_name.get().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| device.to_string());
            format!("a new Live Log Space “{}”", crate::space::numbered(&base, &taken))
        }
    }
}

/// Where Follow can put files of `device`: a new Live Log Space, or one that
/// follows that Device (those of another show dimmed).
fn into_opts(w: Ws, device: &str, seg_ids: bool) -> Vec<crate::picker_ui::Opt> {
    let pk = w.live.pk;
    let into = pk.into.get();
    let mut v = vec![opt("a new Live Log Space", "", into.is_none(), if seg_ids { "pk-live-into-seg-new" } else { "pk-live-into-new" }, move || pk.into.set(None))];
    for (id, name) in super::spaces(w) {
        let on = super::device_of(w, id).unwrap_or_default();
        if on == device {
            v.push(opt(format!("{name} (Live)"), "", into == Some(id), if seg_ids { format!("pk-live-into-seg-{id}") } else { format!("pk-live-into-{id}") }, move || pk.into.set(Some(id))));
        } else {
            v.push(opt_off(format!("{name} (Live on {on})"), "Follows files on another Device", format!("pk-live-into-{id}")));
        }
    }
    v
}

/// The picker's foot on a Device: what Enter reads, on which Device, from
/// when and into where, each a choice; then Options and Follow (or Copy).
pub fn footer(w: Ws) -> View {
    let o = w.pk_opt;
    let found = targets(w);
    let (device, what, glob) = found.clone().unwrap_or_default();
    let n = what.len();
    let cmd = matches!(what.first(), Some(Follow::Command(_)));
    let copy = o.copy.get() && !cmd;
    let q = w.pk_q.get();
    if device.is_empty() {
        return foot(sentence(vec![view().child(ui("Type a Device's name, then a path: prod-2:/var/log/api/").text_size(px(12.5)).text_color(rgb(pal::FAINT)))]), vec![], vec![]);
    }
    let names = names_of(&what);
    let what_text = if glob {
        let pat = match parse(&q) {
            Some(Typed::Path(_, p)) => p.rsplit('/').next().unwrap_or(&p).to_string(),
            _ => String::new(),
        };
        format!("{pat} — {n} file{} now", if n == 1 { "" } else { "s" })
    } else if names.len() > 3 {
        format!("{} +{}", names[..3].join(", "), names.len() - 3)
    } else {
        names.join(", ")
    };
    let since = o.since.get();
    let at = o.at.get();
    let parts = if n == 0 {
        vec![view().child(ui("Tick files, or type a path or glob after the Device").text_size(px(12.5)).text_color(rgb(pal::FAINT)))]
    } else if copy {
        vec![tok(w, "Copy whole", "how", "pk-how"), view().child(ui(what_text).truncate().text_size(px(12.5)).text_color(rgb(pal::FG))), view().child(ui("from").text_size(px(12.5)).text_color(rgb(pal::FG2))), tok(w, device.clone(), "on", "pk-on"), view().child(ui("into a new Static Log Space").text_size(px(12.5)).text_color(rgb(pal::FG2)))]
    } else {
        let mut v = vec![tok(w, "Follow", "how", "pk-how"), view().child(ui(what_text).truncate().text_size(px(12.5)).text_color(rgb(pal::FG))), view().child(ui("on").text_size(px(12.5)).text_color(rgb(pal::FG2))), tok(w, device.clone(), "on", "pk-on")];
        if !cmd {
            v.push(view().child(ui("from").text_size(px(12.5)).text_color(rgb(pal::FG2))));
            v.push(tok(w, since.label(&at), "from", "pk-from"));
        }
        v.push(view().child(ui("in").text_size(px(12.5)).text_color(rgb(pal::FG2))));
        v.push(tok(w, into_text(w, &device), "into", "pk-live-into"));
        v
    };
    let how = if cmd {
        vec![opt("Follow", "live, keeps new lines", true, "pk-how-follow", || {}), opt_off("Copy whole", "a command's output cannot be copied whole", "pk-how-copy")]
    } else {
        vec![opt("Follow", "live, keeps new lines", !copy, "pk-how-follow", move || o.copy.set(false)), opt("Copy whole", "once, as Static", copy, "pk-how-copy", move || o.copy.set(true))]
    };
    let mut on = Vec::new();
    for d in followable(w) {
        let nq = on_device(&q, &d.name);
        let here = d.name == device;
        on.push(opt(d.name.clone(), if here { "this folder".to_string() } else { d.full() }, here, format!("pk-on-{}", d.name), move || crate::picker_ui::nav(w, nq.clone())));
    }
    let from = vec![
        opt("the newest lines", "", since == Since::Newest, "pk-from-newest", move || o.since.set(Since::Newest)),
        opt("the last hour", "", since == Since::Hour, "pk-from-1h", move || o.since.set(Since::Hour)),
        opt("the last 24 h", "", since == Since::Day, "pk-from-24h", move || o.since.set(Since::Day)),
        opt("a time…", "on the file's clock, in Options", since == Since::Time, "pk-from-time", move || {
            o.since.set(Since::Time);
            o.adv.set(true);
        }),
    ];
    let can = n > 0;
    foot(
        sentence(parts),
        vec![options_button(w), go_button(if copy { "Copy" } else { "Follow" }, "pk-follow", can, move || go(w))],
        vec![
            pop_menu(w, "how", 14.0, "pk-how-menu", how),
            pop_menu(w, "on", 140.0, "pk-on-menu", on),
            pop_menu(w, "from", 220.0, "pk-from-menu", from),
            pop_menu(w, "into", 300.0, "pk-live-into-menu", into_opts(w, &device, false)),
        ],
    )
}

/// Options on a Device: Follow or Copy, the Device, the folder and the files
/// apart, from when (Follow) or the Rotated Files too (Copy), into where, the
/// new space's name, and a command instead. Built once per Device and mode:
/// its fields keep their caret while the typed path changes.
pub fn options(w: Ws) -> View {
    let o = w.pk_opt;
    let pk_q = w.pk_q;
    let parts = move || {
        let q = pk_q.get();
        match parse(&q) {
            Some(Typed::Path(d, p)) => (d, device::dir_of(if p.is_empty() { "/" } else { &p }), if p.ends_with('/') || p.is_empty() { String::new() } else { p.rsplit('/').next().unwrap_or("").to_string() }),
            Some(Typed::Device(d)) => (d, String::new(), String::new()),
            Some(Typed::Command(d, _)) => (d, String::new(), String::new()),
            None => (String::new(), String::new(), String::new()),
        }
    };
    let read = dynamic(move || {
        let copy = o.copy.get();
        seg(vec![
            ("Follow live".into(), !copy, "pk-opt-follow".into(), Rc::new(move || o.copy.set(false)) as Rc<dyn Fn()>),
            ("Copy whole once".into(), copy, "pk-opt-copy".into(), Rc::new(move || o.copy.set(true))),
        ])
    });
    let chips = dynamic(move || {
        let (cur, _, _) = parts();
        let mut v = view().flex_row().items_center().gap(px(5.0));
        for d in followable(w) {
            let here = d.name == cur;
            let nq = on_device(&pk_q.get_untracked(), &d.name);
            v = v.child(
                view()
                    .h(px(22.0))
                    .px(px(8.0))
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .rounded(px(11.0))
                    .border_1()
                    .border_color(rgb(if here { pal::ACCENT_BORDER } else { pal::LINE }))
                    .bg(rgb(if here { pal::SELECTED } else { pal::BG }))
                    .cursor_pointer()
                    .test_id(&format!("pk-chip-{}", d.name))
                    .on_press(move || crate::picker_ui::nav(w, nq.clone()))
                    .child(ui(d.name.clone()).text_size(px(11.5)).text_color(rgb(if here { pal::ACCENT } else { pal::MUTED }))),
            );
        }
        v
    });
    let field = |w_px: f32, label: &'static str, id: &'static str, value: Rc<dyn Fn() -> String>, on: Rc<dyn Fn(String)>| {
        input()
            .w(px(w_px))
            .h(px(24.0))
            .px(px(7.0))
            .rounded(px(5.0))
            .border_1()
            .border_color(rgb(pal::LINE))
            .font_family(MONO)
            .text_size(px(12.0))
            .label(label)
            .value(move || value())
            .on_change(move |s: &str| on(s.to_string()))
            .test_id(id)
    };
    let p1 = parts.clone();
    let p2 = parts.clone();
    let p3 = parts.clone();
    let p4 = parts.clone();
    let folder = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(field(
            220.0,
            "Folder",
            "pk-opt-folder",
            Rc::new(move || p1().1),
            Rc::new(move |s| {
                let (d, _, f) = p2();
                let dir = if s.ends_with('/') || s.is_empty() { s } else { format!("{s}/") };
                pk_q.set(format!("{d}:{dir}{f}"));
            }),
        ))
        .child(field(
            150.0,
            "File name or glob",
            "pk-opt-files",
            Rc::new(move || p3().2),
            Rc::new(move |s| {
                let (d, dir, _) = p4();
                pk_q.set(format!("{d}:{dir}{s}"));
            }),
        ));
    let when_row = dynamic(move || {
        if o.copy.get() {
            let rot = o.rot.get();
            let (_, _, _) = parts();
            let found: Vec<String> = targets(w).map(|(_, what, _)| what.iter().filter_map(|f| if let Follow::File(p) = f { Some(p.clone()) } else { None }).collect()).unwrap_or_default();
            let extra: Vec<String> = rotated_of(w, &found).iter().map(|p| p.rsplit('/').next().unwrap_or(p).to_string()).collect();
            let hint = if extra.is_empty() { "none here".to_string() } else { extra.join(", ") };
            return orow(
                "Rotated",
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .cursor_pointer()
                    .test_id("pk-opt-rot")
                    .on_press(move || o.rot.set(!o.rot.get_untracked()))
                    .child(checkbox(rot, 14.0, pal::ACCENT, ic::CHECK))
                    .child(ui("Also copy rotated files").text_size(px(12.0)).text_color(rgb(pal::FG)))
                    .child(mono(hint).truncate().text_size(px(11.0)).text_color(rgb(pal::FAINT))),
            );
        }
        let since = o.since.get();
        let s = |label: &str, v: Since, id: &str| (label.to_string(), since == v, id.to_string(), Rc::new(move || o.since.set(v)) as Rc<dyn Fn()>);
        let mut row = view().flex_row().items_center().gap(px(8.0)).child(seg(vec![s("Newest lines", Since::Newest, "pk-opt-newest"), s("Last 1h", Since::Hour, "pk-opt-1h"), s("Last 24h", Since::Day, "pk-opt-24h"), s("A time…", Since::Time, "pk-opt-time")]));
        if since == Since::Time {
            row = row.child(
                input()
                    .w(px(150.0))
                    .h(px(24.0))
                    .px(px(7.0))
                    .rounded(px(5.0))
                    .border_1()
                    .border_color(rgb(pal::LINE))
                    .font_family(MONO)
                    .text_size(px(12.0))
                    .placeholder("10:00 or 2026-12-12 09:30")
                    .label("Start from")
                    .value(o.at)
                    .on_change(move |t: &str| o.at.set(t.to_string()))
                    .test_id("pk-opt-at"),
            );
        }
        orow("Start from", row)
    });
    let into_row = dynamic(move || {
        if o.copy.get() {
            return orow("Into", view().child(ui("a new Static Log Space").text_size(px(12.0)).text_color(rgb(pal::FG2))));
        }
        let (d, _, _) = parts();
        let items = into_opts(w, &d, true).into_iter().filter(|x| x.ok).take(4).map(|x| (if x.id.ends_with("-new") { "New Log Space".to_string() } else { x.label.trim_end_matches(" (Live)").to_string() }, x.on, x.id, x.pick)).collect();
        orow("Into", seg(items))
    });
    let name_row = dynamic(move || {
        if o.copy.get() || w.live.pk.into.get().is_some() {
            return view();
        }
        let (d, _, _) = untracked(parts);
        orow(
            "Name",
            input()
                .w(px(220.0))
                .h(px(24.0))
                .px(px(7.0))
                .rounded(px(5.0))
                .border_1()
                .border_color(rgb(pal::LINE))
                .font_family(MONO)
                .text_size(px(12.0))
                .placeholder(d)
                .label("Log Space name")
                .value(move || o.live_name.get().unwrap_or_default())
                .on_change(move |t: &str| o.live_name.set(Some(t.to_string())))
                .test_id("pk-opt-name"),
        )
    });
    let command = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .h(px(26.0))
        .cursor_pointer()
        .test_id("pk-opt-command")
        .on_press(move || {
            let (d, _, _) = untracked(parts);
            o.copy.set(false);
            crate::picker_ui::nav(w, format!("{d}$ "));
            w.pk_field.focus();
        })
        .child(ui("Run a command instead…").text_size(px(12.0)).text_color(rgb(pal::ACCENT)))
        .child(mono("e.g. journalctl -f").text_size(px(11.0)).text_color(rgb(pal::FAINT)));
    view().gap(px(6.0)).child(orow("Read", read)).child(orow("Devices", chips)).child(orow("Folder · files", folder)).child(when_row).child(into_row).child(name_row).child(orow("", command))
}
