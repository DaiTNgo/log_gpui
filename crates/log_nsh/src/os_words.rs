//! Words of the UI that name the platform: its file manager (Finder,
//! Explorer, a folder) and this computer (This Mac, This PC, This
//! Computer). Each takes the [`Platform`] so tests can ask for every one;
//! the `*_here` forms are for [`Platform::current`].
//!
//! The local machine's Device key ([`LOCAL_DEVICE`]) stays "This Mac" on
//! every platform: Live Log Spaces keep it in their sources
//! (`SourceSpec::RemoteFile { device: "This Mac", .. }`), so saved ones
//! still follow their local files. Only what is shown changes.

use crate::picker::Platform;

/// The Device key of files on this computer, as stored and compared (not shown).
pub const LOCAL_DEVICE: &str = "This Mac";

/// The menu item that shows a file in the file manager.
pub fn reveal_label(p: Platform) -> &'static str {
    match p {
        Platform::MacOs => "Reveal in Finder",
        Platform::Windows => "Show in Explorer",
        Platform::Linux => "Show in Folder",
    }
}

/// The button that shows a saved file in the file manager.
pub fn show_in_label(p: Platform) -> &'static str {
    match p {
        Platform::MacOs => "Show in Finder",
        Platform::Windows => "Show in Explorer",
        Platform::Linux => "Show in Folder",
    }
}

/// The toast after the file `name` was shown in the file manager.
pub fn revealed(p: Platform, name: &str) -> String {
    match p {
        Platform::MacOs => format!("Showed {name} in Finder"),
        Platform::Windows => format!("Showed {name} in Explorer"),
        Platform::Linux => format!("Showed {name} in its folder"),
    }
}

/// This computer, as a heading or a Device: "This Mac".
pub fn this_computer(p: Platform) -> &'static str {
    match p {
        Platform::MacOs => "This Mac",
        Platform::Windows => "This PC",
        Platform::Linux => "This Computer",
    }
}

/// This computer inside a sentence: "this Mac".
pub fn this_computer_lower(p: Platform) -> &'static str {
    match p {
        Platform::MacOs => "this Mac",
        Platform::Windows => "this PC",
        Platform::Linux => "this computer",
    }
}

/// The picker's row for the system's open dialog: "Browse this Mac…".
pub fn browse_label(p: Platform) -> String {
    format!("Browse {}…", this_computer_lower(p))
}

/// A Device as shown: [`LOCAL_DEVICE`] is this computer's word, any other its name.
pub fn shown_device(p: Platform, device: &str) -> String {
    if device == LOCAL_DEVICE { this_computer(p).to_string() } else { device.to_string() }
}

/// A source label (`<device>:<path>`, `<device>$ <command>`) as shown: a
/// leading [`LOCAL_DEVICE`] becomes this computer's word.
pub fn shown_source(p: Platform, label: &str) -> String {
    match label.strip_prefix(LOCAL_DEVICE) {
        Some(rest) if rest.starts_with(':') || rest.starts_with('$') => format!("{}{rest}", this_computer(p)),
        _ => label.to_string(),
    }
}

pub fn reveal_label_here() -> &'static str {
    reveal_label(Platform::current())
}

pub fn show_in_label_here() -> &'static str {
    show_in_label(Platform::current())
}

pub fn revealed_here(name: &str) -> String {
    revealed(Platform::current(), name)
}

pub fn this_computer_here() -> &'static str {
    this_computer(Platform::current())
}

pub fn this_computer_lower_here() -> &'static str {
    this_computer_lower(Platform::current())
}

pub fn browse_label_here() -> String {
    browse_label(Platform::current())
}

pub fn shown_device_here(device: &str) -> String {
    shown_device(Platform::current(), device)
}

pub fn shown_source_here(label: &str) -> String {
    shown_source(Platform::current(), label)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Platform; 3] = [Platform::MacOs, Platform::Windows, Platform::Linux];

    #[test]
    fn reveal_words() {
        assert_eq!(reveal_label(Platform::MacOs), "Reveal in Finder");
        assert_eq!(reveal_label(Platform::Windows), "Show in Explorer");
        assert_eq!(reveal_label(Platform::Linux), "Show in Folder");
        assert_eq!(show_in_label(Platform::MacOs), "Show in Finder");
        assert_eq!(show_in_label(Platform::Windows), "Show in Explorer");
        assert_eq!(show_in_label(Platform::Linux), "Show in Folder");
        assert_eq!(revealed(Platform::MacOs, "a.log"), "Showed a.log in Finder");
        assert_eq!(revealed(Platform::Windows, "a.log"), "Showed a.log in Explorer");
        assert_eq!(revealed(Platform::Linux, "a.log"), "Showed a.log in its folder");
    }

    #[test]
    fn this_computer_words() {
        assert_eq!(this_computer(Platform::MacOs), "This Mac");
        assert_eq!(this_computer(Platform::Windows), "This PC");
        assert_eq!(this_computer(Platform::Linux), "This Computer");
        assert_eq!(browse_label(Platform::MacOs), "Browse this Mac…");
        assert_eq!(browse_label(Platform::Windows), "Browse this PC…");
        assert_eq!(browse_label(Platform::Linux), "Browse this computer…");
    }

    #[test]
    fn no_mac_or_finder_off_macos() {
        for p in [Platform::Windows, Platform::Linux] {
            let words = [reveal_label(p).to_string(), show_in_label(p).to_string(), revealed(p, "x"), this_computer(p).to_string(), this_computer_lower(p).to_string(), browse_label(p), shown_device(p, LOCAL_DEVICE), shown_source(p, "This Mac:/a.log")];
            for w in words {
                assert!(!w.contains("Mac") && !w.contains("Finder"), "{p:?}: {w}");
            }
        }
    }

    #[test]
    fn local_key_is_stable_and_shown_per_platform() {
        // Saved Live Log Spaces keep this key: it must not change.
        assert_eq!(LOCAL_DEVICE, "This Mac");
        for p in ALL {
            assert_eq!(shown_device(p, LOCAL_DEVICE), this_computer(p));
            assert_eq!(shown_device(p, "prod-2"), "prod-2");
        }
    }

    #[test]
    fn source_labels() {
        assert_eq!(shown_source(Platform::Windows, "This Mac:C:\\logs\\a.log"), "This PC:C:\\logs\\a.log");
        assert_eq!(shown_source(Platform::Linux, "This Mac$ tail -f x"), "This Computer$ tail -f x");
        assert_eq!(shown_source(Platform::MacOs, "This Mac:/a.log"), "This Mac:/a.log");
        assert_eq!(shown_source(Platform::Windows, "prod-2:/var/log/a.log"), "prod-2:/var/log/a.log");
        assert_eq!(shown_source(Platform::Windows, "This Machine:/a"), "This Machine:/a");
    }
}
