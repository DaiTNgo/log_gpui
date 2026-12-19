//! What an ADB Device's Files share with its Logcat (openspec adb-files):
//! the App field (the apps a Logcat reads, found among the apps installed on
//! the device as typed), the apps asked of the device once, and the Logcat
//! as the Logcat row of Files chooses it. The tab itself is the SSH one
//! (`tab`): Device Files beside the Device Shell.

use crate::device::{Device, LogcatSpec, adb::DEFAULT_BUFFERS};
use crate::kit::*;
use crate::state::*;
use nsh_core::element::input;
use nsh_core::prelude::*;

/// The buffers a Logcat can read, in the order shown.
pub const BUFFERS: [&str; 6] = ["main", "system", "crash", "events", "radio", "kernel"];
/// How many apps the App field suggests at once.
const SUGGESTED: usize = 8;

/// What the Logcat row of an ADB Device's Files holds: the apps typed in its
/// App field, and the apps of the device.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct AdbRt {
    /// The apps typed (`com.a, com.b`; empty: every app); starts as the Device's default.
    pub app: String,
    /// The apps installed, third-party first (None: not asked yet).
    pub apps: Option<Result<Vec<String>, String>>,
    /// The Device's default app was taken once.
    pub seeded: bool,
}

/// What `typed` (several apps, `com.a, com.b`) is split into: the text up to
/// and with its last separator, and the app being typed after it.
fn split_last(typed: &str) -> (&str, &str) {
    let at = typed.rfind(|c: char| c == ',' || c == ';' || c.is_whitespace()).map(|i| i + typed[i..].chars().next().map_or(1, char::len_utf8)).unwrap_or(0);
    typed.split_at(at)
}

/// The apps of `apps` that the app being typed in `typed` finds (any part of
/// the name, any case), in their order (third-party first), at most `n`;
/// the ones already in `typed` are not offered again.
pub fn suggestions(apps: &[String], typed: &str, n: usize) -> Vec<String> {
    let t = split_last(typed).1.trim().to_lowercase();
    let have = crate::device::adb::parse_packages(typed);
    apps.iter().filter(|a| t.is_empty() || a.to_lowercase().contains(&t)).filter(|a| !have.contains(a)).take(n).cloned().collect()
}

/// `typed` with the app being typed in it taken as `app`, and a separator
/// after it for the next one (`com.a, ` + `com.b` → `com.a, com.b, `).
pub fn with_app(typed: &str, app: &str) -> String {
    format!("{}{app}, ", split_last(typed).0)
}

/// The App field (decision 10, 15): the apps typed (several, separated by
/// commas or spaces; none: every app), and the apps the one being typed finds
/// under it; a press on one takes it. One widget for the picker's row, this tab
/// and Edit… of a Logcat.
pub fn app_field(value: Signal<String>, apps: Signal<Vec<String>>, id: &'static str, changed: impl Fn(String) + Clone + 'static) -> View {
    let c = changed.clone();
    let field = input()
        .flex_1()
        .h(px(size::SMALL_BAR_H))
        .px(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .font_family(crate::kit::mono_family())
        .text_size(px(font::MD))
        .placeholder("Every app")
        .label("App")
        .value(value)
        .on_change(move |s: &str| {
            value.set(s.to_string());
            c(s.to_string());
        })
        .test_id(id);
    let list = dynamic(move || {
        let typed = value.get();
        let found = apps.with(|a| suggestions(a, &typed, SUGGESTED));
        let mut chips = view().flex_row().flex_wrap().gap(px(sp::XS));
        for app in found {
            let changed = changed.clone();
            let a = app.clone();
            chips = chips.child(
                row_btn()
                    .h(px(size::BTN_SM))
                    .px(px(sp::MD))
                    .rounded(px(radius::MD))
                    .bg(soft_ground(false))
                    .label(format!("Read {app}"))
                    .test_id(&format!("{id}-app-{app}"))
                    .on_press(move || {
                        let now = with_app(&value.get_untracked(), &a);
                        value.set(now.clone());
                        changed(now);
                    })
                    .child(mono(app).text_size(px(font::CAP)).text_color(rgb(pal::FG2.get()))),
            );
        }
        chips
    });
    view().gap(px(sp::XS)).child(view().flex_row().items_center().gap(px(sp::MD)).child(ui("App").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get()))).child(field)).child(list)
}

/// The Device's default app the first time its Files show connected; the
/// apps of the device asked once.
pub fn seed(w: Ws, d: &Device) {
    let name = d.name.clone();
    if !w.dev.rt_with(&name, |rt| rt.adb.seeded) {
        let spec = d.logcat();
        w.dev.update(&name, |rt| {
            rt.adb.seeded = true;
            rt.adb.app = crate::device::adb::packages_text(&spec.packages);
        });
    }
    if w.dev.rt_with(&name, |rt| rt.adb.apps.is_none()) {
        w.dev.update(&name, |rt| rt.adb.apps = Some(Ok(Vec::new())));
        let d = d.clone();
        w.root.run(|| {
            spawn(async move {
                let apps = blocking(move || crate::device::remote().packages(&d)).await.unwrap_or_else(|e| Err(e.to_string()));
                w.dev.update(&name, |rt| rt.adb.apps = Some(apps));
            })
        });
    }
}

/// The buffers the Logcat of `d` reads, as Files says them (`main, system, crash`).
pub fn buffers_text(d: &Device) -> String {
    let b = d.logcat().buffers;
    if b.is_empty() { DEFAULT_BUFFERS.join(", ") } else { b.join(", ") }
}

/// The Logcat the Logcat row of Files follows: the Device's buffers and the apps typed in its App field.
pub fn logcat_of(d: &Device, app: &str) -> LogcatSpec {
    let buffers: Vec<String> = if d.logcat_buffers.is_empty() { DEFAULT_BUFFERS.iter().map(|s| s.to_string()).collect() } else { d.logcat_buffers.clone() };
    chosen_logcat(d, &buffers, app)
}

/// The Logcat as chosen in the tab: its buffers (the Device's default
/// buffers when they are the same) and apps (the App field's text, read as a list).
pub fn chosen_logcat(d: &Device, buffers: &[String], app: &str) -> LogcatSpec {
    let defaults: Vec<String> = DEFAULT_BUFFERS.iter().map(|s| s.to_string()).collect();
    let mut b: Vec<String> = BUFFERS.iter().filter(|x| buffers.iter().any(|y| y == *x)).map(|s| s.to_string()).collect();
    if b == defaults && d.logcat_buffers.is_empty() {
        b.clear();
    }
    LogcatSpec { buffers: b, packages: crate::device::adb::parse_packages(app), advanced: d.logcat_advanced.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Kind;

    #[test]
    fn the_app_field_finds_apps_in_their_order() {
        let apps: Vec<String> = ["com.example.shop", "com.example.maps", "com.android.settings"].iter().map(|s| s.to_string()).collect();
        assert_eq!(suggestions(&apps, "", 2), vec!["com.example.shop", "com.example.maps"]);
        assert_eq!(suggestions(&apps, "SET", 8), vec!["com.android.settings"]);
        // The app already typed whole is not offered again.
        assert_eq!(suggestions(&apps, "com.example.shop", 8), Vec::<String>::new());
    }

    #[test]
    fn the_app_field_finds_the_app_being_typed_among_several() {
        let apps: Vec<String> = ["com.example.shop", "com.example.maps", "com.android.settings"].iter().map(|s| s.to_string()).collect();
        // The first is typed: the next is found by what follows the comma.
        assert_eq!(suggestions(&apps, "com.example.shop, set", 8), vec!["com.android.settings"]);
        // Nothing after the separator yet: every app not already there.
        assert_eq!(suggestions(&apps, "com.example.shop, ", 8), vec!["com.example.maps", "com.android.settings"]);
        // A press takes the one being typed, and leaves room for the next.
        assert_eq!(with_app("com.example.shop, set", "com.android.settings"), "com.example.shop, com.android.settings, ");
        assert_eq!(with_app("", "com.example.shop"), "com.example.shop, ");
        assert_eq!(with_app("sho", "com.example.shop"), "com.example.shop, ");
    }

    #[test]
    fn the_chosen_logcat_keeps_the_default_buffers_empty() {
        let d = Device::new("pixel-7", Kind::Adb);
        let three: Vec<String> = ["crash", "main", "system"].iter().map(|s| s.to_string()).collect();
        assert_eq!(chosen_logcat(&d, &three, " com.x "), LogcatSpec { buffers: vec![], packages: vec!["com.x".into()], advanced: Default::default() });
        assert_eq!(chosen_logcat(&d, &three, "com.x, com.y ").packages, vec!["com.x", "com.y"]);
        assert!(chosen_logcat(&d, &three, " , ").packages.is_empty());
        let events: Vec<String> = ["events", "main"].iter().map(|s| s.to_string()).collect();
        assert_eq!(chosen_logcat(&d, &events, "").buffers, vec!["main", "events"]);
    }

    #[test]
    fn the_chosen_logcat_starts_with_the_devices_advanced_options() {
        use log_core::adb::advanced::{LogcatAdvanced, LogcatLayout};
        let mut d = Device::new("pixel-7", Kind::Adb);
        assert!(chosen_logcat(&d, &[], "").advanced.is_default());
        d.logcat_advanced = LogcatAdvanced { layout: LogcatLayout::Tag, ..Default::default() };
        let spec = chosen_logcat(&d, &[], "com.x");
        assert_eq!(spec.advanced.layout, LogcatLayout::Tag);
        // Apps with a layout that has no pid are not followed.
        assert!(crate::live::logcat_advanced_ui::blocked_by(&spec.advanced, "", &spec.packages).is_some());
    }
}
