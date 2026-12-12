//! The Open picker (⌘O) on a Device: `prod-2` lists its Default Logs'
//! folder with the Default Logs ticked; `prod-2:/var/log/api/` lists that
//! folder over SFTP (as the Device tab's Files does); a file or a glob ticks
//! what it names; `prod-2$ kubectl logs -f worker` is a Remote Command. The
//! verb is Follow: the files open in a new Live Log Space, or in one already
//! open ("Follow other files…" opens the picker on `prod-2:` into its space).

use crate::device::{self, Device, FileEntry, Follow};
use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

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
}

impl PkState {
    pub fn new() -> Self {
        PkState { into: signal(None), into_menu: signal(false), ticks: signal(Vec::new()), listing: signal(None), seeded: signal(String::new()) }
    }

    pub fn reset(self) {
        self.into.set(None);
        self.into_menu.set(false);
        self.ticks.set(Vec::new());
        self.seeded.set(String::new());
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
        if matches!(t, Typed::Command(..)) {
            return;
        }
        let Some(d) = w.dev.get(device_of(&t)) else { return };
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

/// Enter or Follow: the files open in a Live Log Space.
pub fn go(w: Ws) {
    let Some((device, what, glob)) = targets(w) else { return };
    if what.is_empty() {
        return;
    }
    let into = w.live.pk.into.get();
    let typed = match parse(&w.pk_q.get()) {
        Some(Typed::Path(_, p)) if glob => Some(p),
        _ => None,
    };
    w.close_picker();
    let Some(pat) = typed else {
        super::follow(w, &device, what, into, None);
        return;
    };
    // The files a Live Glob brings are not kept one by one: the glob is,
    // and finds what matches when the Log Space opens again.
    let what = what.into_iter().map(|f| (f, None)).collect();
    let Some(id) = super::follow_with(w, &device, what, into, None, false) else { return };
    // A Live Glob keeps looking for files that start to match.
    let dir = device::dir_of(&pat);
    let pattern = pat.strip_prefix(&dir).unwrap_or(&pat).to_string();
    let name = w.name_of(id).unwrap_or_default();
    super::keep_sources(w, id, &name, vec![crate::saved::SourceSpec::LiveGlob { device: device.clone(), dir, pattern, stopped: false }]);
    watch_glob(w, id, device, pat);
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

/// Every "Look for new files every" seconds, while the Live Log Space `id`
/// is open: files of the glob `pat` that are not followed yet join it, up to
/// Files per Live Glob; the status bar says how many more wait.
fn watch_glob(w: Ws, id: u64, device: String, pat: String) {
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

fn checkbox(on: bool) -> View {
    view()
        .w(px(14.0))
        .h(px(14.0))
        .flex_none()
        .rounded(px(3.0))
        .border_1()
        .border_color(rgb(if on { pal::ACCENT } else { 0xB4BECC }))
        .bg(rgb(if on { pal::ACCENT } else { pal::BG }))
        .items_center()
        .justify_center()
        .child(icon(ic::CHECK, 10.0).text_color(rgb(pal::BG)).opacity(if on { 1.0 } else { 0.0 }))
}

fn note(t: impl Into<SharedString>, color: u32) -> View {
    view().p(px(14.0)).child(text(t.into()).font_family(SANS).text_size(px(12.0)).text_color(rgb(color)))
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
                    .on_press(move || w.pk_q.set(n.clone()))
                    .child(icon(ic::DEVICES, 14.0).text_color(rgb(pal::HINT)))
                    .child(mono(d.name.clone()).text_size(px(12.5)).text_color(rgb(pal::FG)))
                    .child(mono(d.full()).flex_1().truncate().text_size(px(11.5)).text_color(rgb(pal::FAINT))),
            );
        }
        return v;
    };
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
                .on_press(move || w.pk_q.set(format!("{n2}:{up}")))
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
                    .on_press(move || w.pk_q.set(format!("{n2}:{into}")))
                    .child(icon(ic::FOLDER, 14.0).text_color(rgb(pal::HINT)))
                    .child(mono(format!("{}/", e.name)).text_size(px(12.5)).text_color(rgb(pal::FG))),
            );
            continue;
        }
        let archive = e.name.ends_with(".gz") || e.name.ends_with(".zip");
        let on = !archive && (ticks.contains(&full) || picks.contains(&e.name) || (!glob && typed_path == full));
        let tag = if archive { "archive — opens as a copy, cannot be followed" } else if rotated_or_archive(&e.name) { "rotated" } else { "" };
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
            .child(checkbox(on))
            .child(icon(ic::FILE, 14.0).text_color(rgb(pal::HINT)))
            .child(mono(e.name.clone()).text_size(px(12.5)).text_color(rgb(pal::FG)))
            .child(ui(tag).flex_1().truncate().text_size(px(11.0)).text_color(rgb(pal::FAINT)))
            .child(mono(device::fmt_size(e.size)).text_size(px(11.0)).text_color(rgb(pal::FAINT)));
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

/// The picker's foot on a Device: what Follow will read, where it goes, and Follow.
pub fn footer(w: Ws) -> View {
    let pk = w.live.pk;
    let found = targets(w);
    let (device, what, glob) = found.clone().unwrap_or_default();
    let n = what.len();
    let names: Vec<String> = what
        .iter()
        .map(|f| match f {
            Follow::File(p) => p.rsplit('/').next().unwrap_or(p).to_string(),
            Follow::Command(c) => c.clone(),
        })
        .collect();
    let into_name = pk.into.get().and_then(|id| super::spaces(w).into_iter().find(|(i, _)| *i == id).map(|(_, n)| n));
    let into_text = match &into_name {
        Some(n) => n.clone(),
        None => {
            let taken = w.spaces.with(|v| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>());
            format!("a new Live Log Space “{}”", crate::space::numbered(&device, &taken))
        }
    };
    let sentence = if n == 0 {
        ui(if device.is_empty() { "Type a Device's name, then a path: prod-2:/var/log/api/".to_string() } else { "Tick files, or type a path or glob after the Device".to_string() })
            .text_size(px(12.5))
            .text_color(rgb(pal::FAINT))
    } else if glob {
        ui(format!("Follow {} of {device} — the {n} file{} that match now — in", names.join(", "), if n == 1 { "" } else { "s" })).text_size(px(12.5)).text_color(rgb(pal::FG))
    } else {
        ui(format!("Follow {} of {device} in", names.join(", "))).text_size(px(12.5)).text_color(rgb(pal::FG))
    };
    let can = n > 0;
    let mut row = view().flex_1().flex_row().items_center().gap(px(5.0)).min_w(px(0.0)).child(sentence.truncate());
    if can {
        row = row.child(
            view()
                .cursor_pointer()
                .test_id("pk-live-into")
                .on_press(move || pk.into_menu.set(!pk.into_menu.get()))
                .child(ui(into_text).text_size(px(12.5)).font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT))),
        );
    }
    let menu = if pk.into_menu.get() {
        let mut m = view().absolute().left(px(14.0)).bottom(px(44.0)).w(px(280.0)).py(px(4.0)).rounded(px(7.0)).border_1().border_color(rgb(pal::LINE)).bg(rgb(pal::BG)).test_id("pk-live-into-menu");
        // A Live Log Space reads from one Device: one on another Device shows dimmed and cannot be picked.
        let opt = |label: String, on: bool, id: String, pick: Option<u64>, ok: bool| {
            let row = view()
                .h(px(28.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .test_id(&id)
                .child(view().w(px(12.0)).child(ui(if on { "✓" } else { "" }).text_color(rgb(pal::ACCENT))))
                .child(ui(label).text_size(px(12.5)).text_color(rgb(if ok { pal::FG } else { pal::GHOST })));
            if ok {
                row.cursor_pointer().hover(|s| s.bg(rgb(pal::HOVER))).on_press(move || {
                    pk.into.set(pick);
                    pk.into_menu.set(false);
                })
            } else {
                row.label("Follows files on another Device")
            }
        };
        let into = pk.into.get();
        m = m.child(opt("a new Live Log Space".into(), into.is_none(), "pk-live-into-new".into(), None, true));
        for (id, name) in super::spaces(w) {
            let on = super::device_of(w, id).unwrap_or_default();
            let ok = on == device;
            let label = if ok { format!("{name} (Live)") } else { format!("{name} (Live on {on})") };
            m = m.child(opt(label, into == Some(id), format!("pk-live-into-{id}"), Some(id), ok));
        }
        m
    } else {
        view()
    };
    view()
        .h(px(48.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .px(px(14.0))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE_SOFT))
        .bg(rgb(pal::DOCK))
        .relative()
        .child(row)
        .child(
            view()
                .h(px(28.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .px(px(12.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .bg(rgb(if can { pal::ACCENT } else { pal::TRACK_OFF }))
                .opacity(if can { 1.0 } else { 0.45 })
                .label("Follow")
                .test_id("pk-follow")
                .on_press(move || {
                    if can {
                        go(w);
                    }
                })
                .child(ui("Follow").text_color(rgb(pal::BG)).font_weight(FontWeight(600)))
                .child(ui("⏎").text_size(px(11.0)).text_color(rgb(pal::BG))),
        )
        .child(menu)
}
