//! Settings › Plugins (change `reader-plugins`, task group 9; spec `settings`,
//! "Trang Plugins"): every Reader Plugin of the store, each with its name, version,
//! kind, the Log Formats that read with it, the last read of it a Traces tab saw, and
//! why it cannot be used when it cannot. "Install Plugin…" picks a folder or a `.zip`,
//! shows the plugin's name, version and what the sandbox lets it do, and installs it
//! once the user says so; then it offers the Log Formats the manifest suggests. Each
//! row's ⋯ menu: Reload (the `.wasm` read again, the Log Spaces that read with it read
//! again), Show in Finder / Explorer, Remove (Undo puts it back).
//!
//! Also the one place that knows how a Log Format names its Reader Plugin
//! ([`reader_plugin`], [`with_reader`]), so the rename of `LogFormat.telemetry`
//! (task 4.1) touches only this file on the UI side.

use crate::formats;
use crate::kit::*;
use crate::space::Space;
use crate::state::*;
use log_core::log_format::LogFormat;
use log_core::plugin::{Listed, Manifest, Removed};
use log_core::telemetry::{PluginRef, TelemetrySpec};
use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use std::path::PathBuf;

/// What the app says of every plugin before it is installed (spec `settings`).
pub const SANDBOX: &str = "Reads only the log lines the app gives it: no files, network or commands";

/// The buttons and fields of the page: as tall as a small bar, like the other Settings pages.
const CTRL_H: f32 = size::SMALL_BAR_H;

/// A plugin picked with Install Plugin…, read and waiting for the user's Install.
#[derive(Clone, PartialEq, Debug)]
pub struct Pending {
    pub from: PathBuf,
    pub manifest: Manifest,
    /// The version installed now, when this one would update it.
    pub replaces: Option<String>,
}

/// After an install: the Log Formats its manifest suggests, by (id, name).
#[derive(Clone, PartialEq, Debug)]
pub struct Offer {
    pub plugin: String,
    pub formats: Vec<(String, String)>,
}

/// The last read a Traces tab saw of the files read with a plugin.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LastRead {
    pub lines: u64,
    pub errors: u64,
}

/// The state of the Plugins page, one field of `SettingsState`.
#[derive(Clone, Copy)]
pub struct PluginsState {
    /// Bumped at every install, Reload, Remove and its Undo: the list reads the store
    /// again, and the Traces tab of a Log Space reading with the plugin reads again.
    pub tick: Signal<u64>,
    pub pending: Signal<Option<Pending>>,
    pub offer: Signal<Option<Offer>>,
    /// Why the last Install Plugin… did not install anything.
    pub note: Signal<String>,
    /// The last read of each plugin, by name.
    pub last: Signal<Vec<(String, LastRead)>>,
}

impl PluginsState {
    pub fn new() -> Self {
        // Removed plugins are kept for Undo until the app starts again.
        static PURGED: std::sync::Once = std::sync::Once::new();
        PURGED.call_once(|| crate::plugins::store().purge_removed());
        PluginsState { tick: signal(0), pending: signal(None), offer: signal(None), note: signal(String::new()), last: signal(Vec::new()) }
    }
}

impl Default for PluginsState {
    fn default() -> Self {
        Self::new()
    }
}

// ----- how a Log Format names its Reader Plugin ------------------------------------

/// The Reader Plugin `f` reads its lines with, if it names one.
pub fn reader_plugin(f: &LogFormat) -> Option<&str> {
    match f.telemetry.as_ref()? {
        TelemetrySpec::Plugin(p) => Some(p.name.as_str()),
        _ => None,
    }
}

/// Whether `f` reads telemetry at all (a plugin, or OTLP).
pub fn has_reader(f: &LogFormat) -> bool {
    f.telemetry.is_some()
}

/// `f` reading with the plugin `name`, with its settings' defaults.
pub fn with_reader(mut f: LogFormat, name: &str) -> LogFormat {
    f.telemetry = Some(TelemetrySpec::Plugin(PluginRef { name: name.to_string(), settings: Default::default() }));
    f
}

/// The Log Format file `i` of `space` is read with for its telemetry: its own (the one
/// it reads with alone), else the Log Space's (as `otel` reads it).
pub fn file_format(space: &Space, i: usize) -> Option<&LogFormat> {
    space.alone_reading(i).or(space.reading.format.as_ref())
}

/// The Reader Plugin file `i` of `space` is read with.
pub fn file_plugin(space: &Space, i: usize) -> Option<String> {
    file_format(space, i).and_then(reader_plugin).map(str::to_string)
}

/// Whether a file of `space` reads with the plugin `name`.
pub fn space_uses(space: &Space, name: &str) -> bool {
    (0..space.files.len()).any(|i| file_plugin(space, i).as_deref() == Some(name))
}

/// The names of the Log Formats of the library that read with `name`.
pub fn formats_using(lib: &[LogFormat], name: &str) -> Vec<String> {
    lib.iter().filter(|f| reader_plugin(f) == Some(name)).map(|f| f.name.clone()).collect()
}

/// "Used by A, B", or that no Log Format reads with it.
pub fn used_text(users: &[String]) -> String {
    if users.is_empty() { "no Log Format yet".to_string() } else { format!("Used by {}", users.join(", ")) }
}

/// "12,000 lines read · 3 errors", or that no Traces tab read with it yet.
pub fn last_text(last: Option<LastRead>) -> String {
    match last {
        None => "Not read yet".to_string(),
        Some(l) if l.errors == 0 => format!("Last read: {} · no errors", plural(l.lines, "line")),
        Some(l) => format!("Last read: {} · {}", plural(l.lines, "line"), plural(l.errors, "error")),
    }
}

/// The suggested Log Formats of `m` in `lib` that do not read with it already.
pub fn suggested(lib: &[LogFormat], m: &Manifest) -> Vec<(String, String)> {
    m.suggest.iter().filter_map(|id| lib.iter().find(|f| &f.id == id)).filter(|f| reader_plugin(f) != Some(m.name.as_str())).map(|f| (f.id.clone(), f.name.clone())).collect()
}

/// `name version` of the plugin a file reads with, as diagnostics name it
/// (`logcat-otel 0.1.0`); the name alone while it is not loaded.
pub fn plugin_label(name: &str) -> String {
    match crate::plugins::loaded(name) {
        Some(p) => format!("{name} {}", p.manifest.version),
        None => match crate::plugins::store().list().into_iter().find(|l| l.name == name).and_then(|l| l.manifest.ok()) {
            Some(m) => format!("{name} {}", m.version),
            None => name.to_string(),
        },
    }
}

/// The plugin `name` installed now, readable or not.
pub fn is_installed(name: &str) -> bool {
    crate::plugins::store().list().iter().any(|l| l.name == name)
}

// ----- what the Traces tab tells the page -----------------------------------------

/// The Traces tab read `space` to the end: keeps, for each plugin its files read
/// with, how many lines that was and how many errors.
pub fn note_read(w: Ws, space: &Space, diags: &[log_core::telemetry::diag::DiagGroup]) {
    use log_core::telemetry::diag::Level;
    let mut by: Vec<(String, LastRead)> = Vec::new();
    for i in 0..space.files.len() {
        let Some(name) = file_plugin(space, i) else { continue };
        let lines = space.file_parsed(i).map_or(0, |p| p.len() as u64);
        let errors: u64 = diags.iter().filter(|g| g.level == Level::Error && g.first.file as usize == i).map(|g| g.count).sum();
        match by.iter_mut().find(|(n, _)| *n == name) {
            Some((_, l)) => {
                l.lines += lines;
                l.errors += errors;
            }
            None => by.push((name, LastRead { lines, errors })),
        }
    }
    if by.is_empty() {
        return;
    }
    let last = w.set.plugins.last;
    let mut now = last.get_untracked();
    let before = now.clone();
    for (name, l) in by {
        match now.iter_mut().find(|(n, _)| *n == name) {
            Some((_, x)) => *x = l,
            None => now.push((name, l)),
        }
    }
    if now != before {
        last.set(now);
    }
}

// ----- the actions -------------------------------------------------------------------

/// Every open Log Space that reads with `name` reads its telemetry again (its model
/// is let go; the Traces tab makes a new one at the next tick).
fn read_again(w: Ws, name: &str) -> usize {
    let mut n = 0;
    for s in w.loaded() {
        if space_uses(&s.space, name) {
            crate::otel::forget(s.space.lineage());
            n += 1;
        }
    }
    w.set.plugins.tick.update(|t| *t += 1);
    n
}

/// Install Plugin…: the system's dialog for a folder or a `.zip`; what it picked is read
/// and waits for the user's Install.
pub fn install(w: Ws) {
    let p = w.set.plugins;
    p.note.set(String::new());
    p.offer.set(None);
    w.root.run(|| {
        spawn(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::files_and_folders()
                .title("Install a Reader Plugin: its folder or a .zip of it")
                .button_label("Choose")
                .filter(nsh_core::file_dialog::FileFilter::new("Plugin (.zip)", ["zip"]));
            let Ok(Some(mut paths)) = nsh_core::element::pick_paths(dialog).await else { return };
            let Some(from) = paths.pop() else { return };
            pick(w, from);
        })
    });
}

/// Reads the plugin at `from` and asks the user to install it.
pub fn pick(w: Ws, from: PathBuf) {
    let p = w.set.plugins;
    let store = crate::plugins::store();
    match store.peek(&from) {
        Ok(manifest) => {
            let replaces = store.list().into_iter().find(|l| l.name == manifest.name).map(|l| l.manifest.map(|m| m.version).unwrap_or_default());
            p.pending.set(Some(Pending { from, manifest, replaces }));
        }
        Err(e) => p.note.set(format!("Could not install {}: {e}", shown_name(&from))),
    }
}

fn shown_name(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

/// Install: the plugin waiting is installed (an update of one of its name); the Log
/// Spaces reading with it read again, and its suggested Log Formats are offered.
pub fn confirm(w: Ws) {
    let p = w.set.plugins;
    let Some(pending) = p.pending.get_untracked() else { return };
    p.pending.set(None);
    match crate::plugins::store().install(&pending.from) {
        Ok(done) => {
            let m = done.manifest;
            crate::plugins::forget(&m.name);
            read_again(w, &m.name);
            crate::activity::record("plugin-installed", format!("{} {}", m.name, m.version));
            w.say(if done.replaced { format!("Updated {} to {}", m.name, m.version) } else { format!("Installed {} {}", m.name, m.version) });
            let offer = suggested(&formats::library(), &m);
            if !offer.is_empty() {
                p.offer.set(Some(Offer { plugin: m.name.clone(), formats: offer }));
            }
        }
        Err(e) => p.note.set(format!("Could not install {}: {e}", pending.manifest.name)),
    }
}

pub fn cancel(w: Ws) {
    w.set.plugins.pending.set(None);
}

/// "Read them with ‹plugin›": the Log Formats offered read with the plugin.
pub fn attach(w: Ws) {
    let p = w.set.plugins;
    let Some(offer) = p.offer.get_untracked() else { return };
    p.offer.set(None);
    let lib = formats::library();
    let mut done = Vec::new();
    for (id, name) in &offer.formats {
        let Some(f) = lib.iter().find(|f| &f.id == id) else { continue };
        match formats::save(with_reader(f.clone(), &offer.plugin)) {
            Ok(_) => done.push(name.clone()),
            Err(e) => w.say(format!("Could not save {name}: {e}")),
        }
    }
    if done.is_empty() {
        return;
    }
    w.fmt.lib.update(|g| *g += 1);
    read_again(w, &offer.plugin);
    w.say(format!("{} now read{} with {}", done.join(", "), if done.len() == 1 { "s" } else { "" }, offer.plugin));
}

/// Reload: the plugin's `.wasm` is read again (no install), and the open Log Spaces
/// that read with it read their telemetry again.
pub fn reload(w: Ws, name: &str) {
    crate::plugins::forget(name);
    let n = read_again(w, name);
    w.say(match n {
        0 => format!("Reloaded {name}"),
        n => format!("Reloaded {name}: {} read again", plural(n, "Log Space")),
    });
}

/// Show in Finder / Explorer: the plugin's folder.
pub fn reveal(w: Ws, name: &str) {
    let dir = crate::plugins::store().dir(name);
    let name = name.to_string();
    w.root.run(|| {
        spawn(async move {
            match nsh_core::element::reveal_path(dir).await {
                Ok(()) => w.say(crate::os_words::revealed_here(&name)),
                Err(e) => w.say(format!("Could not show {name}: {e}")),
            }
        })
    });
}

/// Remove: the plugin goes (kept until the app starts again), with Undo. Log Formats
/// that name it keep naming it: their files say it is not installed.
pub fn remove(w: Ws, name: &str) {
    match crate::plugins::store().remove(name) {
        Ok(r) => {
            crate::plugins::forget(name);
            read_again(w, name);
            crate::activity::record("plugin-removed", name.to_string());
            w.did(format!("Removed the plugin {name}"), Undo::Plugin(r));
        }
        Err(e) => w.say(format!("Could not remove {name}: {e}")),
    }
}

/// Undo of [`remove`]: the plugin is back, and what reads with it reads again.
pub fn put_back(w: Ws, r: Removed) {
    match crate::plugins::store().undo_remove(&r) {
        Ok(()) => {
            crate::plugins::forget(&r.name);
            read_again(w, &r.name);
        }
        Err(e) => w.say(format!("Could not put {} back: {e}", r.name)),
    }
}

fn menu(w: Ws, name: String) {
    let (a, b, c) = (name.clone(), name.clone(), name);
    let items = vec![
        MenuItem::new("Reload").on_select(move || reload(w, &a)),
        MenuItem::new(crate::os_words::show_in_label_here()).on_select(move || reveal(w, &b)),
        MenuItem::separator(),
        MenuItem::new("Remove").on_select(move || remove(w, &c)),
    ];
    let _ = popup_menu(items);
}

// ----- the page ----------------------------------------------------------------------

/// Opens Settings › Plugins.
pub fn open(w: Ws) {
    crate::settings::open(w, crate::prefs::SetPage::Plugins);
}

/// "Telemetry Reader…" / "Choose a Reader Plugin…": the editor of the Log Format
/// `name`, its Telemetry section open.
pub fn edit_reader(w: Ws, name: &str) {
    crate::log_format_ui::open(w, name);
    w.fmt.tel_open.update(|v| {
        if !v.iter().any(|p| p == name) {
            v.push(name.to_string());
        }
    });
}

fn button(label: &'static str, id: &'static str, primary: bool, press: impl Fn() + 'static) -> View {
    let b = view().h(px(CTRL_H)).px(px(sp::XL)).rounded(px(radius::MD)).justify_center().cursor_pointer().test_id(id).on_press(press);
    if primary {
        b.bg(rgb(pal::ACCENT.get())).child(ui(label).text_color(rgb(pal::BG.get())).font_weight(weight::medium()))
    } else {
        b.border_1().border_color(rgb(pal::ACCENT_BORDER.get())).child(ui(label).text_color(rgb(pal::ACCENT.get())))
    }
}

fn card() -> View {
    view().p(px(sp::XL)).mb(px(sp::LG)).gap(px(sp::MD)).rounded(px(radius::LG)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::SUNK.get()))
}

fn hint(t: impl Into<SharedString>) -> Text {
    ui(t.into()).whitespace_normal().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))
}

/// The confirm card of the plugin waiting to be installed.
fn pending_card(w: Ws, p: Pending) -> View {
    let m = &p.manifest;
    let title = match &p.replaces {
        Some(v) if !v.is_empty() => format!("Update {} from {v} to {}?", m.name, m.version),
        Some(_) => format!("Install {} {} in place of the one there?", m.name, m.version),
        None => format!("Install {} {}?", m.name, m.version),
    };
    card()
        .test_id("plugin-confirm")
        .child(ui(title).text_size(px(font::LG)).font_weight(weight::medium()))
        .child(ui(SANDBOX).whitespace_normal().text_color(rgb(pal::FG2.get())).test_id("plugin-sandbox"))
        .child(hint(format!("From {}", p.from.display())))
        .child(view().flex_row().gap(px(sp::SM)).child(button("Install", "plugin-confirm-ok", true, move || confirm(w))).child(button("Cancel", "plugin-confirm-cancel", false, move || cancel(w))))
}

/// The card offering the Log Formats the installed plugin suggests.
fn offer_card(w: Ws, o: Offer) -> View {
    let names: Vec<String> = o.formats.iter().map(|f| f.1.clone()).collect();
    card()
        .test_id("plugin-offer")
        .child(ui(format!("Read {} with {}?", names.join(" and "), o.plugin)).whitespace_normal().text_size(px(font::LG)).font_weight(weight::medium()))
        .child(hint(format!("{} suggests {}. You can change it later in each Log Format's Telemetry section.", o.plugin, if names.len() == 1 { "this Log Format" } else { "these Log Formats" })))
        .child(view().flex_row().gap(px(sp::SM)).child(button("Use it", "plugin-offer-ok", true, move || attach(w))).child(button("Not now", "plugin-offer-no", false, move || w.set.plugins.offer.set(None))))
}

/// Why a plugin of the list cannot be used: its manifest, or its last load.
pub fn problem(l: &Listed) -> Option<String> {
    match &l.manifest {
        Err(e) => Some(e.to_string()),
        Ok(_) => crate::plugins::load_error(&l.name),
    }
}

fn row(w: Ws, l: Listed, lib: &[LogFormat], last: Option<LastRead>) -> View {
    let name = l.name.clone();
    let (version, kind) = match &l.manifest {
        Ok(m) => (m.version.clone(), "Reader"),
        Err(_) => (String::new(), "Reader"),
    };
    let users = formats_using(lib, &name);
    let why = problem(&l);
    let mut head = view()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .child(ui(name.clone()).text_size(px(font::LG)).font_weight(weight::medium()))
        .child(view().px(px(sp::SM)).py(px(1.0)).rounded(px(radius::MD)).bg(rgb(pal::CHROME.get())).child(ui(kind).text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get()))));
    if !version.is_empty() {
        head = head.child(mono(version).text_size(px(font::SM)).text_color(rgb(pal::HINT.get())).test_id(&format!("plugin-version-{name}")));
    }
    let mut info = view().flex_1().min_w(px(0.0)).child(head).child(ui(used_text(&users)).mt(px(sp::TINY)).text_size(px(font::SM)).text_color(rgb(pal::FG2.get())).test_id(&format!("plugin-users-{name}")));
    info = info.child(ui(last_text(last)).mt(px(sp::XXS)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id(&format!("plugin-last-{name}")));
    if let Some(why) = why {
        info = info.child(ui(why).whitespace_normal().mt(px(sp::XXS)).text_size(px(font::SM)).text_color(rgb(pal::ERROR.get())).test_id(&format!("plugin-problem-{name}")));
    }
    let n = name.clone();
    view()
        .flex_row()
        .items_start()
        .gap(px(sp::XL))
        .py(px(sp::LG))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .test_id(&format!("plugin-{name}"))
        .child(info)
        .child(
            inner_box_btn(size::ROW_H, size::ROW_H, radius::MD)
                .flex_none()
                .label(format!("{name} menu"))
                .test_id(&format!("plugin-menu-{name}"))
                .on_press(move || menu(w, n.clone()))
                .child(more_dots(size::ICON).text_color(rgb(pal::FG2.get()))),
        )
}

/// The Plugins page of Settings.
pub fn page(w: Ws) -> View {
    let p = w.set.plugins;
    view()
        .child(view().flex_row().items_center().mb(px(sp::MD)).child(spacer()).child(button("Install Plugin…", "plugin-install", true, move || install(w))))
        .child(dynamic(move || {
            let note = p.note.get();
            if note.is_empty() { view() } else { view().mb(px(sp::MD)).test_id("plugin-note").child(ui(note).whitespace_normal().text_color(rgb(pal::ERROR.get()))) }
        }))
        .child(dynamic(move || match p.pending.get() {
            Some(x) => untracked(|| pending_card(w, x)),
            None => view(),
        }))
        .child(dynamic(move || match p.offer.get() {
            Some(x) => untracked(|| offer_card(w, x)),
            None => view(),
        }))
        .child(dynamic(move || {
            p.tick.get();
            w.fmt.lib.get();
            let last = p.last.get();
            untracked(|| {
                let lib = formats::library();
                let listed = crate::plugins::store().list();
                if listed.is_empty() {
                    return view().test_id("plugins-empty").child(hint("No plugin is installed. A plugin is a folder with plugin.toml and its .wasm, or a .zip of one: see plugins/template in the app's repository to write one."));
                }
                let mut list = view().test_id("plugins-list");
                for l in listed {
                    let at = last.iter().find(|(n, _)| *n == l.name).map(|x| x.1);
                    list = list.child(row(w, l, &lib, at));
                }
                list
            })
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(id: &str, name: &str) -> LogFormat {
        LogFormat { id: id.into(), name: name.into(), template: "%{GREEDY:message}".into(), globs: Vec::new(), telemetry: None }
    }

    #[test]
    fn a_log_format_names_its_reader_plugin_in_one_place() {
        let f = format("builtin-logcat", "Logcat (threadtime)");
        assert_eq!(reader_plugin(&f), None);
        let f = with_reader(f, "logcat-otel");
        assert_eq!(reader_plugin(&f), Some("logcat-otel"));
        assert!(has_reader(&f));
        let lib = vec![f, format("x", "Mine")];
        assert_eq!(formats_using(&lib, "logcat-otel"), ["Logcat (threadtime)"]);
        assert_eq!(used_text(&formats_using(&lib, "nope")), "no Log Format yet");
        assert_eq!(used_text(&formats_using(&lib, "logcat-otel")), "Used by Logcat (threadtime)");
    }

    #[test]
    fn the_last_read_says_lines_and_errors() {
        assert_eq!(last_text(None), "Not read yet");
        assert_eq!(last_text(Some(LastRead { lines: 1, errors: 0 })), "Last read: 1 line · no errors");
        assert_eq!(last_text(Some(LastRead { lines: 1200, errors: 3 })), "Last read: 1200 lines · 3 errors");
    }

    #[test]
    fn suggested_log_formats_leave_out_those_already_reading_with_it() {
        let m = Manifest::parse("name = \"logcat-otel\"\nkind = \"reader\"\nversion = \"0.1.0\"\napi = \"logapp:telemetry@0.1.0\"\nwasm = \"logcat_otel.wasm\"\nsuggest = [\"a\", \"b\", \"gone\"]\n").unwrap();
        let lib = vec![format("a", "Logcat (threadtime)"), with_reader(format("b", "Logcat (time)"), "logcat-otel"), format("c", "Other")];
        assert_eq!(suggested(&lib, &m), [("a".to_string(), "Logcat (threadtime)".to_string())]);
    }
}
