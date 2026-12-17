//! The Android Command Set (openspec adb-logcat, decision 12): three
//! commands written into the user's own commands, limited to ADB, when the
//! first ADB Device is saved. They are the user's from then on (edit,
//! rename, delete); a mark in the config folder keeps them from being
//! written again, even after they are deleted.

use super::store::{self, CmdText};
use crate::device::Kind;
use std::path::Path;

/// The file whose presence says the commands were written once.
pub const MADE_MARK: &str = "android-commands-made";

/// What the Set holds.
pub fn commands() -> Vec<CmdText> {
    let adb = |name: &str, about: &str, run: &str, ask: bool| CmdText {
        name: name.into(),
        about: about.into(),
        run: vec![run.into()],
        types: vec![Kind::Adb],
        ask,
        ..CmdText::default()
    };
    vec![
        adb("app-restart", "Stop the app and start it again", "am force-stop {package} && monkey -p {package} -c android.intent.category.LAUNCHER 1", false),
        adb("app-stop", "Stop the app", "am force-stop {package}", false),
        adb("logcat-clear", "Empty the device's log buffers (for every reader)", "logcat -c", true),
    ]
}

/// Writes the commands into `user` unless `mark` is there; a command of
/// the same name already there is left as it is. True: they were written.
pub fn write_once(user: &Path, mark: &Path) -> Result<bool, String> {
    if mark.exists() {
        return Ok(false);
    }
    let have = std::fs::read_to_string(user).unwrap_or_default();
    for c in commands() {
        let taken = have.lines().any(|l| {
            let l = l.trim();
            l.starts_with("name") && l.split_once('=').is_some_and(|(_, v)| v.trim().trim_matches('"').trim_start_matches('/') == c.name)
        });
        if !taken {
            store::put(user, None, &c)?;
        }
    }
    if let Some(d) = mark.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(mark, b"").map_err(|e| format!("{}: {e}", mark.display()))?;
    Ok(true)
}

/// An ADB Device was saved: the Android commands, once.
pub fn device_saved(kind: Kind) {
    if kind != Kind::Adb {
        return;
    }
    let mark = crate::picker::config_dir().join(MADE_MARK);
    if let Err(e) = write_once(&super::model::user_file(), &mark) {
        log::warn!("write the Android commands failed: {e}");
    }
}

/// Why a step that still has `{package}` cannot run on `device`.
pub fn no_package(device: &str) -> String {
    format!("{device} has no package: set the app in its Logcat settings")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_once_and_never_again() {
        let d = std::env::temp_dir().join(format!("log_nsh_android_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (user, mark) = (d.join("commands.toml"), d.join(MADE_MARK));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&user, "# mine\n[[command]]\nname = \"app-stop\"\nrun = \"echo mine\"\n").unwrap();
        assert!(write_once(&user, &mark).unwrap());
        let text = std::fs::read_to_string(&user).unwrap();
        assert!(text.starts_with("# mine"), "{text}");
        assert!(text.contains("echo mine") && !text.contains("am force-stop {package}\""), "the user's /app-stop stays: {text}");
        assert!(text.contains("app-restart") && text.contains("logcat-clear") && text.contains("types = [\"adb\"]"), "{text}");
        // Deleted since: not written again.
        std::fs::write(&user, "").unwrap();
        assert!(!write_once(&user, &mark).unwrap());
        assert_eq!(std::fs::read_to_string(&user).unwrap(), "");
        let _ = std::fs::remove_dir_all(&d);
    }
}
