//! The Performance Monitor of nsh (Settings › Appearance, the Palette's
//! toggle): Off, Frame rate (the collapsed pill) or Panel (the whole panel).
//! It follows the `perfMonitor` setting at once, through nsh's runtime
//! monitor API; while it is on, nsh logs one `nsh::fps` line a second, which
//! the app's own log keeps (`mcp::logbuf`). `NSH_FPS` at launch wins for that
//! run: the platform has turned the monitor on, so the saved value is not
//! applied at start.

use crate::palette_ui::Command;
use crate::prefs::Prefs;
use crate::state::*;
use nsh_core::FpsMode;
use std::sync::Mutex;

/// The setting's key.
pub const KEY: &str = "perfMonitor";

/// The mode last shown this run, for the Palette's toggle to come back to;
/// none yet: Panel.
static LAST_SHOWN: Mutex<Option<&'static str>> = Mutex::new(None);

/// The nsh mode of a value of the setting; `None`: off.
fn mode_of(value: &str) -> Option<FpsMode> {
    match value {
        "fps" => Some(FpsMode::Collapsed),
        "panel" => Some(FpsMode::Expanded),
        _ => None,
    }
}

/// Does what `value` says: sets how the monitor shows, then turns it on, or off.
pub fn apply(value: &str) {
    match mode_of(value) {
        Some(mode) => {
            *LAST_SHOWN.lock().unwrap() = Some(if value == "fps" { "fps" } else { "panel" });
            nsh_core::prelude::set_fps_mode(mode);
            nsh_core::prelude::set_fps_enabled(true);
        }
        None => nsh_core::prelude::set_fps_enabled(false),
    }
}

/// `NSH_FPS` asks for the monitor: set to anything but empty, `0` or `false`
/// (as nsh-engine reads it, which this app links in tests only).
fn by_env() -> bool {
    std::env::var_os("NSH_FPS").is_some_and(|v| !matches!(v.to_str(), Some("" | "0" | "false")))
}

/// What the saved setting sets when the window opens, unless `NSH_FPS` already turned the monitor on.
pub fn apply_at_start(p: &Prefs) {
    if by_env() {
        return;
    }
    apply(&p.choice(KEY));
}

/// The value the Palette's toggle sets, given the one now: off when shown,
/// else the mode last shown (Panel the first time).
pub fn toggled(now: &str) -> &'static str {
    if mode_of(now).is_some() {
        "off"
    } else {
        LAST_SHOWN.lock().unwrap().unwrap_or("panel")
    }
}

fn on(w: Ws) -> bool {
    w.set.prefs.with(|p| mode_of(&p.choice(KEY)).is_some())
}

fn toggle(w: Ws) {
    let next = toggled(&w.set.prefs.with_untracked(|p| p.choice(KEY)));
    crate::settings::set_value(w, KEY, next.to_string());
}

/// The Palette command.
pub fn commands() -> Vec<Command> {
    // A setting: whatever the View.
    vec![Command { on: Some(on), ..Command::shared("workspace.toggle_performance_monitor", "Workspace", "Toggle Performance Monitor", toggle) }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_goes_off_and_back_to_the_last_shown_mode() {
        *LAST_SHOWN.lock().unwrap() = None;
        assert_eq!(toggled("off"), "panel", "Panel the first time");
        *LAST_SHOWN.lock().unwrap() = Some("fps");
        assert_eq!(toggled("off"), "fps");
        assert_eq!(toggled("fps"), "off");
        assert_eq!(toggled("panel"), "off");
    }

    #[test]
    fn values_map_to_nsh_modes() {
        assert_eq!(mode_of("fps"), Some(FpsMode::Collapsed));
        assert_eq!(mode_of("panel"), Some(FpsMode::Expanded));
        assert_eq!(mode_of("off"), None);
    }
}
