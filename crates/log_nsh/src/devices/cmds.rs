//! The Devices' Commands (openspec agent-group-mcp, tasks 4.5 and 5.10):
//! add, edit, delete, import from `~/.ssh/config`, connect, disconnect,
//! Transfer, and Quick Connect with the address to save. Devices are the
//! app's, not a View's: they run whatever the View of their [`Ctx`].
//!
//! What an agent never does here: change a Device's "Agents may use this
//! Device" box (no argument sets it, and every save goes through
//! `mcp::gate::device_change_allowed`), or reach a Device it may not use.
//! Connect, Disconnect and Transfer need Allow devices (`needs`) and name
//! their Device in `device` (`device_arg`), which the MCP layer gives to
//! `mcp::gate`; run by an agent, they check it again themselves. Add and
//! Edit with `variables` (the Device Variables) need Allow devices when an
//! agent sets them: their values fill a Terminal Command's steps.
//!
//! Add Device… and Quick Connect… ask the user without `args` (the new
//! Device's form, the Open picker's field); Device Settings' Save and the
//! picker's Quick Connect end in the same functions as these
//! ([`save_device`], `devices::quick_save`).

use super::Conn;
use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::Ctx;
use crate::device::{Device, Kind, SignIn, Store};
use crate::mcp::Level;
use crate::palette_ui::Command;
use crate::state::{Page, Ws};
use serde_json::{Value, json};

const KIND: Arg = Arg::optional("kind", ArgKind::OneOf(&["ssh", "adb", "serial", "telnet", "browser"]), "Connect with (ssh by default for a new Device).");
const HOST: Arg = Arg::optional("host", ArgKind::Text, "The host name or address (SSH, Telnet, ADB over Wi-Fi).");
const USER: Arg = Arg::optional("user", ArgKind::Text, "The user to sign in as.");
const PORT: Arg = Arg::optional("port", ArgKind::Int, "The port (22 for SSH, 23 for Telnet, 5555 for ADB by default).");
const SIGN_IN: Arg = Arg::optional("sign_in", ArgKind::OneOf(&["agent", "key", "password"]), "SSH: ssh-agent, a key file (key_path), or a password the user types when it connects.");
const KEY_PATH: Arg = Arg::optional("key_path", ArgKind::Path, "SSH: the key file, with sign_in key.");
const ASKS: Arg = Arg::optional("asks", ArgKind::Bool, "SSH: the Device asks more questions when signing in (a one-time code).");
const JUMP: Arg = Arg::optional("jump", ArgKind::Text, "SSH: the Device it is reached through (a Jump Server), by name; \"\" for none.");
const TAGS: Arg = Arg::optional("tags", ArgKind::Texts, "Its tags (all of them: they replace those it has).");
const DEFAULT_LOGS: Arg = Arg::optional("default_logs", ArgKind::Text, "Paths or globs of its logs (/var/log/api/*.log), comma-separated.");
const ADB_SERIAL: Arg = Arg::optional("adb_serial", ArgKind::Text, "ADB: the device's serial.");
const SERIAL_PORT: Arg = Arg::optional("serial_port", ArgKind::Text, "Serial: the port (/dev/tty.usbserial-1).");
const BAUD: Arg = Arg::optional("baud", ArgKind::Int, "Serial: the speed (115200 by default).");
const LOG_COMMAND: Arg = Arg::optional("log_command", ArgKind::Text, "Telnet: the command whose output is the log.");
const VARIABLES: Arg = Arg::optional("variables", ArgKind::Text, "Its Device Variables, one `name = value` a line, as its Settings' Variables field holds them (all of them: they replace those it has; \"\" for none). A name is letters, digits, - and _, and not args, device, user or only digits. Needs Allow devices.");
const DEVICE: Arg = Arg::required("device", ArgKind::Text, "The Device's name, as the Devices dock lists it.");

const ADD_ARGS: &[Arg] = &[Arg::required("name", ArgKind::Text, "The new Device's name."), KIND, HOST, USER, PORT, SIGN_IN, KEY_PATH, ASKS, JUMP, TAGS, DEFAULT_LOGS, ADB_SERIAL, SERIAL_PORT, BAUD, LOG_COMMAND, VARIABLES];
const EDIT_ARGS: &[Arg] = &[DEVICE, Arg::optional("new_name", ArgKind::Text, "Its new name."), KIND, HOST, USER, PORT, SIGN_IN, KEY_PATH, ASKS, JUMP, TAGS, DEFAULT_LOGS, ADB_SERIAL, SERIAL_PORT, BAUD, LOG_COMMAND, VARIABLES];
const DEVICE_ARGS: &[Arg] = &[DEVICE];
const TRANSFER_ARGS: &[Arg] = &[
    DEVICE,
    Arg::required("direction", ArgKind::OneOf(&["download", "upload"]), "download: files of the Device to this computer's Downloads folder; upload: files of this computer to the Device."),
    Arg::required("files", ArgKind::Paths, "download: paths on the Device; upload: paths on this computer."),
    Arg::optional("to", ArgKind::Text, "upload: the Device's folder they go in (left out: the folder its Files shows)."),
];
const FOLLOW_BROWSER_ARGS: &[Arg] = &[
    DEVICE,
    Arg::optional("urls", ArgKind::Texts, "Open tabs to read, by URL as get_state lists them under the Device's `tabs` (the scheme, query and #fragment are not compared). A service worker is read by its URL too."),
    Arg::optional("pattern", ArgKind::Text, "A URL Pattern on host/path, such as localhost:3000/*: every tab that matches, those opened later too."),
    Arg::optional("space", ArgKind::Int, "The id of one of the Device's Live Log Spaces to read into (left out: a new one named after the Device)."),
];
const QUICK_ARGS: &[Arg] = &[Arg::required("address", ArgKind::Text, "user@host[:port][:/path], or a Device's name: saved as a Device (not connected).")];

/// The Devices' Commands (Quick Connect is the Workspace's).
pub fn commands() -> Vec<Command> {
    let d = |id: &'static str, title: &'static str, run: fn(&Ctx) -> Result<Value, String>| Command::view(id, "Devices", title, run);
    // On a Device an agent must be allowed to use: Allow devices, and the Device named in `device`.
    let on_device = |id: &'static str, title: &'static str, args: &'static [Arg], run: fn(&Ctx) -> Result<Value, String>| Command { args, palette: false, needs: Level::Devices, device_arg: Some("device"), ..d(id, title, run) };
    vec![
        Command { asks: true, args: QUICK_ARGS, key: "mod+shift+o".into(), ..Command::view("workspace.quick_connect", "Workspace", "Quick Connect…", quick_connect) },
        Command { asks: true, args: ADD_ARGS, ..d("devices.add", "Add Device…", add) },
        Command { args: EDIT_ARGS, palette: false, ..d("devices.edit", "Edit Device", edit) },
        Command { args: DEVICE_ARGS, palette: false, ..d("devices.delete", "Delete Device", delete) },
        // Imports every host at once: nothing to ask.
        d("devices.import_ssh", "Import from ~/.ssh/config", import_ssh),
        on_device("devices.connect", "Connect", DEVICE_ARGS, connect),
        on_device("devices.disconnect", "Disconnect", DEVICE_ARGS, disconnect),
        on_device("devices.transfer", "Transfer", TRANSFER_ARGS, transfer),
        // A Device Browser: start its browser, and read the console of its tabs. Neither runs script in a page.
        on_device("devices.open_browser", "Open a browser", DEVICE_ARGS, open_browser),
        on_device("devices.follow_browser", "Follow browser tabs", FOLLOW_BROWSER_ARGS, follow_browser),
        // The Open picker, whose "Android devices" lists what adb sees.
        d("devices.follow_logcat", "Follow Android logcat…", follow_logcat),
    ]
}

/// The saved Device `device` names.
fn device_of(cx: &Ctx) -> Result<Device, String> {
    let name = cx.text("device").map(str::trim).ok_or("missing `device`")?;
    cx.w.dev.get(name).ok_or_else(|| format!("there is no Device \"{name}\""))
}

/// Run by an agent: the same check as the MCP layer's (Allow devices, the
/// Device's box), so no way round it reaches the Device.
fn allowed(cx: &Ctx, d: &Device) -> Result<(), String> {
    if cx.actor.is_some() {
        crate::mcp::gate(cx.w, Level::Devices, Some(d.name.as_str()))?;
    }
    Ok(())
}

fn text_of(cx: &Ctx, name: &str) -> Option<String> {
    cx.text(name).map(|t| t.trim().to_string())
}

/// The Device fields `args` give, set on `d`.
fn apply_fields(cx: &Ctx, d: &mut Device) -> Result<(), String> {
    if let Some(k) = cx.text("kind") {
        let kind = Kind::ALL.into_iter().find(|x| x.word() == k).ok_or_else(|| format!("there is no Connection Type {k}"))?;
        if kind != d.kind {
            // Its usual port, unless one is given.
            d.port = Device::new(&d.name, kind).port;
            d.kind = kind;
        }
    }
    if let Some(t) = text_of(cx, "host") {
        d.host = t;
    }
    if let Some(t) = text_of(cx, "user") {
        d.user = t;
    }
    if let Some(p) = cx.arg("port").and_then(Value::as_i64) {
        d.port = u16::try_from(p).ok().filter(|&p| p > 0).ok_or("`port` is from 1 to 65535")?;
    }
    if let Some(s) = cx.text("sign_in") {
        d.sign_in = match s {
            "key" => SignIn::Key,
            "password" => SignIn::Password,
            _ => SignIn::Agent,
        };
    }
    if let Some(t) = text_of(cx, "key_path") {
        d.key_path = crate::picker::expand(&t).display().to_string();
    }
    if let Some(b) = cx.flag("asks") {
        d.asks = b;
    }
    if let Some(j) = text_of(cx, "jump") {
        d.jump = match j.as_str() {
            "" => None,
            j if j == d.name => return Err("a Device cannot be its own Jump Server".into()),
            j => Some(cx.w.dev.get(j).filter(|x| x.kind == Kind::Ssh).map(|x| x.name).ok_or_else(|| format!("there is no SSH Device \"{j}\" to go through"))?),
        };
    }
    if let Some(tags) = cx.arg("tags").and_then(Value::as_array) {
        d.tags = tags.iter().filter_map(|t| t.as_str()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    }
    if let Some(t) = text_of(cx, "default_logs") {
        d.default_logs = t;
    }
    if let Some(t) = text_of(cx, "adb_serial") {
        d.adb_serial = t;
    }
    if let Some(t) = text_of(cx, "serial_port") {
        d.serial_port = t;
    }
    if let Some(b) = cx.arg("baud").and_then(Value::as_u64) {
        d.baud = u32::try_from(b).map_err(|_| "`baud` is too large")?;
    }
    if let Some(t) = text_of(cx, "log_command") {
        d.log_command = t;
    }
    if let Some(t) = cx.text("variables") {
        // A value fills a Terminal Command's step on the Device: Allow devices, as for running one.
        if cx.actor.is_some() {
            crate::mcp::gate(cx.w, Level::Devices, None)?;
        }
        d.variables = vars_arg(t)?;
    }
    Ok(())
}

/// The Device Variables `variables` gives, read as Device Settings' field
/// reads them (`parse_vars`); `Err` names each line it would not keep, and
/// why (a bad name, a reserved one, a name written twice).
fn vars_arg(text: &str) -> Result<Vec<(String, String)>, String> {
    let (vars, bad) = crate::device::parse_vars(text);
    if bad.is_empty() {
        return Ok(vars);
    }
    let why: Vec<String> = bad.iter().map(|b| format!("line {} `{}` ({})", b.line, b.text, b.why)).collect();
    Err(format!("`variables` not kept: {}", why.join("; ")))
}

/// Writes `d`, saved as `old_name` (a new one: its own name): Device
/// Settings' Save and the Commands' Add and Edit. Renamed, it disconnects
/// first, and its tab (if open) follows the new name. An agent cannot
/// change "Agents may use this Device" (`agent`: who asks).
pub(crate) fn save_device(w: Ws, old_name: &str, d: &Device, agent: bool) -> Result<(), String> {
    save_device_from(w, old_name, d, agent, None)
}

/// [`save_device`] for a Device made by Duplicate: `from` is the Device it copies (see `Store::put_from`).
pub(crate) fn save_device_from(w: Ws, old_name: &str, d: &Device, agent: bool, from: Option<&str>) -> Result<(), String> {
    let old = w.dev.get(old_name);
    if agent {
        crate::mcp::gate::device_change_allowed(old.as_ref(), d)?;
    }
    let renamed = old.is_some() && d.name != old_name;
    if renamed {
        super::disconnect(w, old_name);
    }
    let mut store = Store::load();
    store.put_from(old_name, d, from)?;
    crate::commands::android::device_saved(d.kind);
    w.dev.reload();
    if renamed {
        // The tab and what it was doing follow.
        let rt = w.dev.rt_of(old_name);
        w.dev.rt.update(|m| {
            m.remove(old_name);
            m.insert(d.name.clone(), rt);
        });
        let page = Page::Device(old_name.to_string());
        if w.pages.with_untracked(|v| v.contains(&page)) {
            w.close_page(&page);
            w.show_page(Page::Device(d.name.clone()));
        }
    }
    Ok(())
}

/// Quick Connect…: `address` (`user@host[:port][:/path]`) is saved as a
/// Device, as the Open picker's Quick Connect saves it; it does not
/// connect (`devices.connect` does, once the user lets agents use it).
/// Without, the Open picker with its Quick Connect field.
fn quick_connect(cx: &Ctx) -> Result<Value, String> {
    let Some(typed) = text_of(cx, "address") else {
        crate::more_cmds::quick_connect(cx.window()?);
        return Ok(Value::Null);
    };
    let (name, path) = super::quick_save(cx.w, &typed, SignIn::Agent, None)?;
    Ok(json!({ "device": name, "path": path }))
}

/// Follow Android logcat…: the Open picker, at its "Android devices".
fn follow_logcat(cx: &Ctx) -> Result<Value, String> {
    let w = cx.window()?;
    w.open_picker();
    Ok(Value::Null)
}

/// Why a Device cannot be made `kind` (devices-review 04).
fn not_built(kind: Kind) -> String {
    format!("{} Devices are not built yet", kind.label())
}

/// Add Device…: a Device called `name` with the fields given, saved (not
/// connected). Without (a Shortcut, the Command Palette), a new Device's
/// form opens; its Save ends in [`save_device`] as this does.
fn add(cx: &Ctx) -> Result<Value, String> {
    let Some(name) = text_of(cx, "name") else {
        super::add_device(cx.window()?);
        return Ok(Value::Null);
    };
    if name.is_empty() {
        return Err("`name` is empty".into());
    }
    if cx.w.dev.get(&name).is_some() || Store::load().devices().iter().any(|d| d.name == name) {
        return Err(format!("a Device is already called {name}"));
    }
    let kind = cx.text("kind").and_then(|k| Kind::ALL.into_iter().find(|x| x.word() == k)).unwrap_or(Kind::Ssh);
    let mut d = Device::new(&name, kind);
    apply_fields(cx, &mut d)?;
    if !d.kind.built() {
        return Err(not_built(d.kind));
    }
    save_device(cx.w, &name, &d, cx.actor.is_some())?;
    Ok(cx.note(format!("Added the Device {name}")))
}

/// Edit Device: the fields given change, the others stay (`new_name`
/// renames it), as Device Settings' Save writes them.
fn edit(cx: &Ctx) -> Result<Value, String> {
    let old = device_of(cx)?;
    let mut d = old.clone();
    apply_fields(cx, &mut d)?;
    // Its own type stays, built or not; another is only one that is built.
    if d.kind != old.kind && !d.kind.built() {
        return Err(not_built(d.kind));
    }
    if let Some(n) = text_of(cx, "new_name") {
        if n.is_empty() {
            return Err("`new_name` is empty".into());
        }
        d.name = n;
    }
    if d == old {
        return Ok(json!({ "device": d.name, "changed": false }));
    }
    save_device(cx.w, &old.name, &d, cx.actor.is_some())?;
    Ok(cx.note(format!("Saved {}", d.name)))
}

/// Delete Device: it disconnects, its tab closes, it is deleted (a Live Log
/// Space reading it keeps its lines). Cannot be undone.
fn delete(cx: &Ctx) -> Result<Value, String> {
    let d = device_of(cx)?;
    if d.jump_for > 0 {
        return Err(format!("{} is the Jump Server of {}: change those first", d.name, crate::kit::plural(d.jump_for, "Device")));
    }
    super::remove(cx.w, &d.name);
    if cx.w.dev.get(&d.name).is_some() {
        return Err(format!("could not delete {}", d.name));
    }
    Ok(json!({ "deleted": d.name }))
}

/// Import from ~/.ssh/config: every host there with no Device yet becomes
/// one ("Agents may use this Device" off on each).
pub(crate) fn import_ssh(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    let made = Store::load().import_ssh_config().map_err(|e| format!("Could not import: {e}"))?;
    if made.is_empty() {
        return Ok(cx.note("Every host of ~/.ssh/config is a Device already".to_string()));
    }
    w.dev.reload();
    let out = cx.note(format!("Imported {} from ~/.ssh/config: {}", made.len(), made.join(", ")));
    Ok(json!({ "imported": made, "message": out["message"] }))
}

/// Connect: the Device connects in the background, without opening its
/// tab or a Shell (as a Terminal Command connects it); the Devices dock
/// shows when it is connected. A question it asks when signing in waits
/// in its tab for the user.
fn connect(cx: &Ctx) -> Result<Value, String> {
    let d = device_of(cx)?;
    allowed(cx, &d)?;
    if !d.supported() {
        return Err(format!("{} connects with {}: only SSH and Browser Devices connect for now", d.name, d.kind.label()));
    }
    let conn = cx.w.dev.rt_of(&d.name).conn;
    if conn == Conn::On {
        return Ok(json!({ "device": d.name, "connected": true }));
    }
    if conn != Conn::Connecting {
        super::connect_quiet(cx.w, &d.name);
    }
    Ok(json!({ "device": d.name, "connected": false, "connecting": true }))
}

/// Disconnect: the Device's connection ends (a Live Log Space reading it
/// keeps its own until it closes), its tab shows it off.
fn disconnect(cx: &Ctx) -> Result<Value, String> {
    let d = device_of(cx)?;
    allowed(cx, &d)?;
    super::disconnect(cx.w, &d.name);
    Ok(json!({ "device": d.name, "connected": false }))
}

/// Open a browser: starts the Chrome or Edge the Device's Settings name (the
/// one found on this computer when it names none) with the Device's port and
/// the app's own profile for it, apart from the app, as the button in Device
/// Settings does. It runs in the background (the browser may take seconds to
/// answer): run `devices.connect` when it is up. Needs Allow devices and the
/// Device's box like every Command on a Device; the program it starts is the
/// user's own setting (no argument names one).
fn open_browser(cx: &Ctx) -> Result<Value, String> {
    let d = device_of(cx)?;
    allowed(cx, &d)?;
    if d.kind != Kind::Browser {
        return Err(format!("{} connects with {}: only a Device Browser opens a browser", d.name, d.kind.label()));
    }
    super::browser::open_a_browser(cx.w, &d.name, d.browser_path.clone(), d.port, nsh_core::prelude::signal(super::browser::Note::None));
    Ok(json!({ "device": d.name, "opening": true, "port": d.port, "next": "run devices.connect once the browser is up (it answers on 127.0.0.1:<port>)" }))
}

/// Follow browser tabs: the console of the open tabs at `urls`, and of the
/// tabs a URL Pattern matches, is read in a Live Log Space, as Follow in the
/// Device's tab does. The Device must be connected. Reading lines afterwards
/// needs only the read level.
fn follow_browser(cx: &Ctx) -> Result<Value, String> {
    use super::browser::{FollowRequest, follow, follow_picks};
    use crate::device::browser_url::host_path;
    let w = cx.w;
    let d = device_of(cx)?;
    allowed(cx, &d)?;
    if d.kind != Kind::Browser {
        return Err(format!("{} connects with {}: only a Device Browser has tabs", d.name, d.kind.label()));
    }
    let rt = w.dev.rt_of(&d.name);
    let tabs = match rt.browser.state {
        Some(s) if rt.conn == Conn::On => s.tabs,
        _ => return Err(format!("{} is not connected: run devices.connect first", d.name)),
    };
    let mut ticks: Vec<String> = Vec::new();
    for u in cx.arg("urls").and_then(Value::as_array).map(|a| a.iter().filter_map(|u| u.as_str().map(str::trim)).filter(|u| !u.is_empty()).collect::<Vec<_>>()).unwrap_or_default() {
        let wanted = host_path(u);
        // The first tab at that URL that is not picked yet: two tabs at one URL are asked for twice.
        let tab = tabs.iter().find(|t| host_path(&t.url) == wanted && !ticks.contains(&t.target_id)).ok_or_else(|| format!("{} has no open tab at {u}", d.name))?;
        ticks.push(tab.target_id.clone());
    }
    let pattern = text_of(cx, "pattern").unwrap_or_default();
    let picks = follow_picks(&d.name, &tabs, &ticks, &pattern)?;
    let into = match cx.arg("space").and_then(Value::as_u64) {
        None => None,
        Some(id) if crate::live::spaces(w).iter().any(|(i, _)| *i == id) => Some(id),
        Some(id) => return Err(format!("Log Space {id} is not a Live Log Space")),
    };
    let said = follow(w, FollowRequest { device: d.name.clone(), picks, into, name: None })?;
    Ok(cx.note(said))
}

/// Transfer: files downloaded from the Device to this computer's
/// Downloads folder (never over a file there), or uploaded to its folder
/// `to`. Each runs in the background; the Device's Transfers lists it.
fn transfer(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    let d = device_of(cx)?;
    allowed(cx, &d)?;
    if w.dev.rt_of(&d.name).conn != Conn::On {
        return Err(format!("{} is not connected: run devices.connect first", d.name));
    }
    let files: Vec<String> = cx.arg("files").and_then(Value::as_array).map(|a| a.iter().filter_map(|f| f.as_str().map(|s| s.trim().to_string())).collect()).unwrap_or_default();
    if files.is_empty() {
        return Err("missing `files`".into());
    }
    if cx.text("direction") == Some("upload") {
        let paths: Vec<std::path::PathBuf> = files.iter().map(|f| crate::picker::expand(f)).collect();
        let missing: Vec<&String> = files.iter().zip(&paths).filter(|(_, p)| !p.is_file()).map(|(f, _)| f).collect();
        if !missing.is_empty() {
            return Err(format!("no file at {}", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
        }
        let mut dir = text_of(cx, "to").filter(|t| !t.is_empty()).unwrap_or_else(|| w.dev.rt_of(&d.name).dir);
        if dir.is_empty() {
            dir = d.home();
        }
        if !dir.ends_with('/') {
            dir.push('/');
        }
        super::upload_to(w, &d.name, paths, dir.clone());
        return Ok(json!({ "device": d.name, "uploading": files, "to": dir }));
    }
    if cx.arg("to").is_some() {
        return Err("`to` is for upload: a download goes to the Downloads folder".into());
    }
    super::download(w, &d.name, files.clone());
    Ok(json!({ "device": d.name, "downloading": files, "to": crate::picker::tilde(&crate::picker::downloads_dir()) }))
}

#[cfg(test)]
mod tests {
    use super::vars_arg;

    #[test]
    fn variables_are_read_as_the_settings_field_reads_them() {
        let v = vars_arg("log_dir = /srv/api/logs\n\n# a note\nservice=api\nq = a=b").unwrap();
        assert_eq!(v, [("log_dir".to_string(), "/srv/api/logs".to_string()), ("service".to_string(), "api".to_string()), ("q".to_string(), "a=b".to_string())]);
        // Empty: none (they replace those it has).
        assert!(vars_arg("").unwrap().is_empty());
        // A line it would not keep: refused, with its line and why.
        let err = vars_arg("log_dir = /x\nlog dir = /y").unwrap_err();
        assert!(err.contains("line 2 `log dir = /y`") && err.contains("letters, digits"), "{err}");
        let err = vars_arg("no value").unwrap_err();
        assert!(err.contains("name = value"), "{err}");
        let err = vars_arg("a = 1\na = 2").unwrap_err();
        assert!(err.contains("written again"), "{err}");
        // Reserved names, as the field refuses them.
        for name in ["args", "device", "user", "1", "22"] {
            let err = vars_arg(&format!("{name} = x")).unwrap_err();
            assert!(err.contains(&format!("`{name} = x`")), "{name}: {err}");
        }
    }
}
