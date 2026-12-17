//! The three levels an agent works at over MCP, checked in one place
//! (openspec `agent-group-mcp`, design decision 8; ADR-0025).
//!
//! [`gate`] is called before every MCP call that changes something: it
//! reads Settings › Agents (Allow control, Allow devices) and, for a call on
//! a Device, that Device's "Agents may use this Device" box. Each refusal
//! says which switch or box is off. [`Level`] is the one definition of the
//! levels; Commands say which they need with it (`needs` in
//! `list_commands`).
//!
//! Agents never grant themselves more: the keys of the Agents page
//! ([`blocked_pref`]) and the Device's `agents` box
//! ([`BLOCKED_DEVICE_FIELDS`], [`device_change_allowed`]) are refused when
//! a Command that changes settings or edits a Device runs over MCP.

use crate::device::Device;
use crate::prefs::{self, Prefs, SetPage};
use crate::state::Ws;

/// What a call over MCP needs turned on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum Level {
    /// MCP Server on: read only (`get_state`, `read_rows`…).
    Read,
    /// Allow control: open and close Agent Tabs, run Commands.
    Control,
    /// Allow devices: connect a Device, Transfer, Terminal Commands, a Live
    /// Log Space on a Device; only on Devices marked for agents.
    Devices,
}

impl Level {
    /// As `list_commands` writes it in `needs`.
    pub fn word(self) -> &'static str {
        match self {
            Level::Read => "read",
            Level::Control => "control",
            Level::Devices => "devices",
        }
    }
}

/// Why a call that changes something is refused while Allow control is off.
pub const CONTROL_OFF: &str = "running commands is off: turn on \"Allow control\" in Settings > Agents > MCP Server";

/// Why a call on a Device is refused while Allow devices is off.
pub const DEVICES_OFF: &str = "using Devices is off: turn on \"Allow devices\" in Settings > Agents (it needs \"Allow control\")";

/// Why an agent cannot change a switch of the Agents page or a Device's box.
pub const USER_ONLY: &str = "only the user can change this, in the app";

/// The fields of a Device agents never change (the "Agents may use this Device" box).
pub const BLOCKED_DEVICE_FIELDS: &[&str] = &["agents"];

/// Why a call on the Device `name` is refused: its box is not ticked.
pub fn not_marked(name: &str) -> String {
    format!("Device \"{name}\" is not allowed for agents: the user can tick \"Agents may use this Device\" in its Settings")
}

/// Whether a call at `level` may run, `device` being the Device it acts on
/// (its name) and `devices` the saved ones. `Err` says which switch or box
/// is off. Pure: the same check [`gate`] makes, for tests and callers that
/// hold the settings already.
pub fn check(p: &Prefs, level: Level, device: Option<&str>, devices: &[Device]) -> Result<(), String> {
    if level == Level::Read {
        return Ok(());
    }
    if !p.switch(prefs::MCP_CONTROL) {
        return Err(CONTROL_OFF.to_string());
    }
    if level == Level::Control {
        return Ok(());
    }
    if !p.switch(prefs::MCP_DEVICES) {
        return Err(DEVICES_OFF.to_string());
    }
    let Some(name) = device else { return Ok(()) };
    match devices.iter().find(|d| d.name == name) {
        None => Err(format!("there is no Device \"{name}\"")),
        Some(d) if !d.agents => Err(not_marked(name)),
        Some(_) => Ok(()),
    }
}

/// [`check`] on the window's settings and Devices now (on the UI thread).
/// Called before every MCP call that changes something.
pub fn gate(w: Ws, level: Level, device: Option<&str>) -> Result<(), String> {
    let p = w.set.prefs.get_untracked();
    w.dev.list.with_untracked(|l| check(&p, level, device, l))
}

/// The settings agents never change: every key of Settings › Agents (MCP
/// Server, Allow control, Allow devices, Port).
pub fn blocked_pref(key: &str) -> bool {
    prefs::def_of(key).is_some_and(blocked)
}

/// The Agents page, and a program the app runs (the ADB program, the Editor).
fn blocked(d: &prefs::Def) -> bool {
    d.page == SetPage::Agents || matches!(d.kind, prefs::Kind::Path { .. } | prefs::Kind::Command { .. })
}

/// The keys [`blocked_pref`] refuses, in the page's order.
pub fn blocked_prefs() -> Vec<&'static str> {
    prefs::DEFS.iter().filter(|d| blocked(d)).map(|d| d.key).collect()
}

/// A setting change asked over MCP: refused for the Agents page's keys.
pub fn pref_change_allowed(key: &str) -> Result<(), String> {
    if blocked_pref(key) { Err(format!("\"{key}\": {USER_ONLY}")) } else { Ok(()) }
}

/// A Device edit asked over MCP (`old` as saved, `new` as asked): refused
/// when it would change the "Agents may use this Device" box, or make a new
/// Device (`old` None) with it ticked.
pub fn device_change_allowed(old: Option<&Device>, new: &Device) -> Result<(), String> {
    if new.agents != old.is_some_and(|o| o.agents) {
        return Err(format!("\"Agents may use this Device\" of \"{}\": {USER_ONLY}", new.name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Kind;

    fn dev(name: &str, agents: bool) -> Device {
        let mut d = Device::new(name, Kind::Ssh);
        d.agents = agents;
        d
    }

    fn prefs(control: bool, devices: bool) -> Prefs {
        let mut p = Prefs::default();
        p.set(prefs::MCP_SERVER, "true".into());
        p.set(prefs::MCP_CONTROL, control.to_string());
        p.set(prefs::MCP_DEVICES, devices.to_string());
        p
    }

    #[test]
    fn read_needs_no_switch_but_the_server() {
        let list = [dev("prod-2", false)];
        assert_eq!(check(&prefs(false, false), Level::Read, None, &list), Ok(()));
        assert_eq!(check(&prefs(false, false), Level::Read, Some("prod-2"), &list), Ok(()));
    }

    #[test]
    fn control_needs_allow_control() {
        let err = check(&prefs(false, false), Level::Control, None, &[]).unwrap_err();
        assert!(err.contains("Allow control"), "{err}");
        assert_eq!(check(&prefs(true, false), Level::Control, None, &[]), Ok(()));
    }

    #[test]
    fn devices_needs_both_switches_and_the_box() {
        let list = [dev("prod-2", false), dev("test-gw", true)];
        // Allow control off: that is the switch named (Allow devices cannot be on without it).
        let err = check(&prefs(false, false), Level::Devices, Some("test-gw"), &list).unwrap_err();
        assert!(err.contains("Allow control"), "{err}");
        let err = check(&prefs(true, false), Level::Devices, Some("test-gw"), &list).unwrap_err();
        assert!(err.contains("Allow devices"), "{err}");
        assert_eq!(check(&prefs(true, true), Level::Devices, Some("test-gw"), &list), Ok(()));
        assert_eq!(check(&prefs(true, true), Level::Devices, None, &list), Ok(()));
    }

    #[test]
    fn an_unmarked_device_is_refused_by_name() {
        let list = [dev("prod-2", false), dev("test-gw", true)];
        let err = check(&prefs(true, true), Level::Devices, Some("prod-2"), &list).unwrap_err();
        assert!(err.contains("\"prod-2\"") && err.contains("not allowed for agents"), "{err}");
        let err = check(&prefs(true, true), Level::Devices, Some("nope"), &list).unwrap_err();
        assert!(err.contains("no Device") && err.contains("nope"), "{err}");
    }

    #[test]
    fn agents_never_change_their_own_switches_or_a_devices_box() {
        // The ADB program and the Editor are programs the app runs: the user's too.
        assert_eq!(blocked_prefs(), [prefs::EDITOR, prefs::ADB_PROGRAM, prefs::MCP_SERVER, prefs::MCP_CONTROL, prefs::MCP_DEVICES, prefs::MCP_PORT]);
        for k in blocked_prefs() {
            let err = pref_change_allowed(k).unwrap_err();
            assert!(err.contains("only the user"), "{err}");
        }
        assert_eq!(pref_change_allowed("syntaxColor"), Ok(()));
        assert!(BLOCKED_DEVICE_FIELDS.contains(&"agents"));
        let (off, on) = (dev("prod-2", false), dev("prod-2", true));
        assert!(device_change_allowed(Some(&off), &on).is_err());
        assert!(device_change_allowed(Some(&on), &off).is_err());
        assert!(device_change_allowed(None, &on).is_err());
        let mut renamed = off.clone();
        renamed.host = "10.0.0.2".into();
        assert_eq!(device_change_allowed(Some(&off), &renamed), Ok(()));
        assert_eq!(device_change_allowed(None, &off), Ok(()));
    }
}
