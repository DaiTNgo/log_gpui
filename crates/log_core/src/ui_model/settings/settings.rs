//! The pages of the Settings dialog, and the log text size.

use crate::density::{Density, TextScale};

/// A page of the Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    General,
    Appearance,
    RawView,
    /// The Log Format library, shared by every Project.
    LogFormats,
    Keymap,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 5] = [
        SettingsSection::General,
        SettingsSection::Appearance,
        SettingsSection::RawView,
        SettingsSection::LogFormats,
        SettingsSection::Keymap,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::General => "General",
            SettingsSection::Appearance => "Appearance",
            SettingsSection::RawView => "Raw View",
            SettingsSection::LogFormats => "Log Formats",
            SettingsSection::Keymap => "Keymap",
        }
    }
}

/// The zoom a change leads to: `wanted` kept within bounds. `None` when it
/// is the zoom already in use (nothing to do, nothing to save).
pub fn zoom_change(density: Density, current: i8, wanted: i8) -> Option<i8> {
    let zoom = TextScale::new(density, wanted).zoom;
    (zoom != current).then_some(zoom)
}

/// The zoom `steps` larger (or smaller) than `current`.
pub fn zoom_steps(current: i8, steps: i8) -> i8 {
    current.saturating_add(steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::density::{ZOOM_MAX, ZOOM_MIN};

    #[test]
    fn zoom_stops_at_its_bounds() {
        let mut zoom = 0;
        for _ in 0..30 {
            if let Some(z) = zoom_change(Density::Compact, zoom, zoom_steps(zoom, 1)) {
                zoom = z;
            }
        }
        assert_eq!(zoom, ZOOM_MAX);
        assert_eq!(zoom_change(Density::Compact, zoom, zoom_steps(zoom, 1)), None, "no change at the bound");
        assert_eq!(zoom_change(Density::Compact, 0, -100), Some(ZOOM_MIN));
    }

    #[test]
    fn the_same_zoom_is_not_a_change() {
        assert_eq!(zoom_change(Density::Compact, 2, 2), None);
        assert_eq!(zoom_change(Density::Compact, 2, 0), Some(0));
    }
}
