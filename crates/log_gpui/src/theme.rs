//! How the gpui app draws the color themes `log_core::theme` names: each one
//! is a gpui-component mode plus an optional lift of the dark palette.

use gpui::{App, Hsla};
use gpui_component::{theme::ThemeMode, Theme};

pub use log_core::theme::AppTheme;

/// What the gpui app does with an `AppTheme`.
pub trait AppThemeExt {
    /// Switch the whole app to this theme.
    fn apply(self, cx: &mut App);
}

impl AppThemeExt for AppTheme {
    fn apply(self, cx: &mut App) {
        let mode = if self == AppTheme::Light { ThemeMode::Light } else { ThemeMode::Dark };
        Theme::change(mode, None, cx);
        if self == AppTheme::DarkBright {
            brighten(cx);
        }
        cx.refresh_windows();
    }
}

/// Lift the dark palette a notch: lighter surfaces and borders, brighter text.
fn brighten(cx: &mut App) {
    let colors = &mut Theme::global_mut(cx).colors;
    let lift = |c: &mut Hsla, by: f32| c.l = (c.l + by).min(0.95);
    for c in [
        &mut colors.background,
        &mut colors.status_bar,
        &mut colors.title_bar,
        &mut colors.sidebar,
        &mut colors.popover,
        &mut colors.muted,
        &mut colors.secondary,
        &mut colors.table,
        &mut colors.table_head,
        &mut colors.border,
        &mut colors.title_bar_border,
        &mut colors.status_bar_border,
        &mut colors.input,
    ] {
        lift(c, 0.07);
    }
    lift(&mut colors.muted_foreground, 0.12);
    lift(&mut colors.foreground, 0.05);
}
