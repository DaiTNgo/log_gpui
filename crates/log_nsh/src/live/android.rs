//! "Android devices" in the Open picker (openspec adb-logcat, decision 9):
//! the devices adb sees, live, each with its App and "Follow logcat". One
//! press reuses the saved ADB Device of that serial or saves one named
//! after the model, connects it (its steps on the row, waiting for Allow),
//! and follows its Logcat into the picker's target.

use super::logcat_advanced_ui::{self as adv_ui, AdvState, Reads};
use crate::device::{Device, Follow, Kind, LogcatSpec, Store};
use crate::devices::Conn;
use crate::kit::*;
use crate::state::*;
use log_core::adb::advanced::LogcatAdvanced;
use log_core::adb::{DeviceState, Found};
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::collections::HashMap;

/// The Android part of the picker.
#[derive(Clone, Copy)]
pub struct AndroidState {
    /// What adb sees (None: not asked yet; Err: no server and no program).
    pub found: Signal<Option<Result<Vec<Found>, String>>>,
    /// The App typed on each row (several, separated by commas), by serial.
    pub apps: Signal<HashMap<String, String>>,
    /// The Advanced options typed on each row, and whether its Advanced… part
    /// is unfolded, by serial (what a row starts with: its Device's defaults).
    pub advanced: Signal<HashMap<String, (LogcatAdvanced, bool)>>,
    /// A Logcat waiting for its Device to connect: (Device, Logcat, into).
    pub waiting: Signal<Option<(String, LogcatSpec, Option<u64>)>>,
    /// The picker's discovery runs (one at a time).
    tracking: Signal<bool>,
}

impl AndroidState {
    pub fn new() -> Self {
        AndroidState { found: signal(None), apps: signal(HashMap::new()), advanced: signal(HashMap::new()), waiting: signal(None), tracking: signal(false) }
    }
}

impl Default for AndroidState {
    fn default() -> Self {
        Self::new()
    }
}

/// The saved ADB Device of `serial`: the same serial, or a Wi-Fi device
/// adb names by mDNS (`adb-<serial>-xxxx._adb-tls-connect._tcp`).
pub fn saved_of<'a>(devices: &'a [Device], serial: &str) -> Option<&'a Device> {
    devices.iter().filter(|d| d.kind == Kind::Adb).find(|d| {
        let s = d.adb_serial.trim();
        !s.is_empty() && (s == serial || serial.starts_with(&format!("adb-{s}-")))
    })
}

/// Starts following what adb sees while the picker is open, and follows
/// a waiting Logcat once its Device is connected.
pub fn install(w: Ws) {
    let a = w.live.android;
    effect(move || {
        if !w.pk.open.get() || a.tracking.get_untracked() {
            return;
        }
        let Some(mut rx) = crate::device::remote().discover() else { return };
        a.tracking.set(true);
        spawn(async move {
            while let Some(list) = rx.recv().await {
                if !w.pk.open.get_untracked() {
                    break;
                }
                a.found.set(Some(list));
            }
            a.tracking.set(false);
        });
    });
    // The Device of a waiting Logcat connected: follow it; it failed: stop waiting.
    effect(move || {
        let Some((device, spec, into)) = a.waiting.get() else { return };
        let conn = w.dev.rt.with(|m| m.get(&device).map(|r| r.conn)).unwrap_or_default();
        match conn {
            Conn::On => {
                a.waiting.set(None);
                crate::live::follow(w, &device, vec![Follow::Logcat(spec)], into, None);
                w.close_picker();
            }
            Conn::Off if !w.dev.rt_with(&device, |rt| rt.error.is_empty()) => a.waiting.set(None),
            _ => {}
        }
    });
}

/// "Follow logcat" on the row of `f`: the saved Device (or a new one),
/// connected, then its Logcat with the row's App.
pub fn follow_logcat(w: Ws, f: &Found) {
    let devices = w.dev.list.get_untracked();
    let name = match saved_of(&devices, &f.serial) {
        Some(d) => d.name.clone(),
        None => match save_new(f) {
            Ok(n) => {
                w.dev.reload();
                n
            }
            Err(e) => return w.say(format!("Could not save the device: {e}")),
        },
    };
    let Some(d) = w.dev.get(&name) else { return };
    let app = w.live.android.apps.with_untracked(|m| m.get(&f.serial).cloned()).unwrap_or_else(|| d.app().to_string());
    // The row's Advanced options, else the Device's: with apps, a layout that has no pid is not followed.
    let advanced = w.live.android.advanced.with_untracked(|m| m.get(&f.serial).map(|(a, _)| a.clone())).unwrap_or_else(|| d.logcat_advanced.clone());
    let packages = crate::device::adb::parse_packages(&app);
    if let Some(why) = adv_ui::blocked_by(&advanced, "", &packages) {
        return w.say(format!("Not followed: {why}"));
    }
    let spec = LogcatSpec { buffers: d.logcat_buffers.clone(), packages, advanced };
    let into = w.pk.into.get_untracked().filter(|id| crate::live::spaces(w).iter().any(|(i, _)| i == id));
    if w.dev.rt_of(&name).conn == Conn::On {
        crate::live::follow(w, &name, vec![Follow::Logcat(spec)], into, None);
        w.close_picker();
        return;
    }
    w.live.android.waiting.set(Some((name.clone(), spec, into)));
    crate::devices::connect_quiet(w, &name);
}

/// A new ADB Device for `f`: named after its model (`pixel-7`, `pixel-7 2`
/// when taken), its serial, the Logcat's defaults. Its name.
fn save_new(f: &Found) -> Result<String, String> {
    let mut store = Store::load();
    let base = log_core::adb::devices::device_name_from_model(&f.display_model());
    let name = store.free_name(if base.is_empty() { "android" } else { &base });
    let mut d = Device::new(&name, Kind::Adb);
    d.adb_serial = f.serial.clone();
    store.put(&name, &d)?;
    crate::commands::android::device_saved(Kind::Adb);
    Ok(name)
}

/// The picker's "Android devices" part: shown when adb answers or an ADB
/// Device is saved.
pub fn part(w: Ws) -> View {
    let a = w.live.android;
    let found = a.found.get();
    let saved: Vec<Device> = w.dev.list.get().into_iter().filter(|d| d.kind == Kind::Adb).collect();
    let list = match &found {
        Some(Ok(l)) => l.clone(),
        _ => Vec::new(),
    };
    if !matches!(found, Some(Ok(_))) && saved.is_empty() {
        // No server and nothing saved: the part says why only once adb was looked for.
        return match found {
            Some(Err(e)) => view().child(crate::picker_ui::head("Android devices".into())).child(line(e, pal::HINT.get(), "pk-android-none")),
            _ => view(),
        };
    }
    let mut v = view().test_id("pk-android").child(crate::picker_ui::head("Android devices".into()));
    if let Some(Err(e)) = &found {
        v = v.child(line(e.clone(), pal::HINT.get(), "pk-android-none"));
    } else if list.is_empty() {
        v = v.child(line("adb sees no device. Plug one in with USB debugging on, or pair one over Wi-Fi.".into(), pal::HINT.get(), "pk-android-empty"));
    }
    for f in list {
        v = v.child(row(w, f, &saved));
    }
    // Saved Devices adb does not see now: greyed.
    let seen: Vec<String> = match &found {
        Some(Ok(l)) => l.iter().map(|f| f.serial.clone()).collect(),
        _ => Vec::new(),
    };
    for d in saved.iter().filter(|d| !seen.iter().any(|s| saved_of(std::slice::from_ref(*d), s).is_some())) {
        v = v.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .px(px(sp::XL2))
                .h(px(size::FIELD_H))
                .opacity(alpha::DIM)
                .test_id(&format!("pk-android-saved-{}", d.name))
                .child(icon(crate::devices::dock::kind_icon(Kind::Adb), size::ICON).text_color(rgb(pal::HINT.get())))
                .child(mono(d.name.clone()).text_size(px(font::MD)).text_color(rgb(pal::FG.get())))
                .child(ui("not plugged in").text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
        );
    }
    v
}

fn line(t: String, color: u32, id: &str) -> View {
    view().px(px(sp::XL2)).py(px(sp::XS)).test_id(id).child(text(t).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(color)))
}

/// One device adb sees: model, how it is reached, its state, the App, Follow logcat.
fn row(w: Ws, f: Found, saved: &[Device]) -> View {
    let a = w.live.android;
    let serial = f.serial.clone();
    let mine = saved_of(saved, &serial).map(|d| d.name.clone());
    let start = a.apps.with_untracked(|m| m.get(&serial).cloned()).or_else(|| mine.as_ref().and_then(|n| saved.iter().find(|d| &d.name == n)).map(|d| d.app().to_string())).unwrap_or_default();
    let app = signal(start);
    // The Advanced… part (folded): what the row typed, else its Device's defaults.
    let saved_dev = saved_of(saved, &serial);
    let (start_adv, open) = a.advanced.with_untracked(|m| m.get(&serial).cloned()).unwrap_or_else(|| (saved_dev.map(|d| d.logcat_advanced.clone()).unwrap_or_default(), false));
    let adv = AdvState::new();
    adv.load(&start_adv);
    adv.open.set(open);
    let s2 = serial.clone();
    let make_field = move || {
        let s2 = s2.clone();
        view().child(
            input()
            .w(px(220.0))
            .h(px(size::BTN_SM))
            .px(px(sp::SM))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(pal::LINE.get()))
            .bg(rgb(pal::BG.get()))
            .font_family(crate::kit::mono_family())
            .text_size(px(font::SM))
            .placeholder("Every app")
            .label("App")
            .value(app)
            .on_change({
                let s2 = s2.clone();
                move |s: &str| {
                    app.set(s.to_string());
                    let (k, v) = (s2.clone(), s.to_string());
                    a.apps.update(|m| {
                        m.insert(k, v);
                    });
                }
            })
            .test_id(&format!("pk-android-app-{s2}")),
        )
    };
    // Greyed, never hidden, while the layout has no pid on its lines.
    let field = adv_ui::app_greyed(adv, &format!("pk-android-app-{serial}"), make_field);
    let ready = f.state == DeviceState::Device;
    // Follow logcat is off (dimmed, its tooltip says why) while an option is refused or apps have no pid to go by.
    let (f3, s3) = (f.clone(), serial.clone());
    let can_press = ready || matches!(f.state, DeviceState::Unauthorized);
    let follow = dynamic(move || {
        let why = adv.blocked(&crate::device::adb::parse_packages(&app.get()));
        let (f4, press_why, id) = (f3.clone(), why.clone(), format!("pk-android-follow-{s3}"));
        let mut v = view().opacity(if why.is_none() && can_press { 1.0 } else { alpha::DIM });
        if let Some(why) = why {
            v = v.label(why.clone()).tooltip(crate::start::tip(why)).test_id(&format!("{id}-greyed"));
        }
        v.child(crate::devices::tab::button(
            "Follow logcat",
            &id,
            true,
            move || match &press_why {
                Some(why) => w.say(format!("Not followed: {why}")),
                None => follow_logcat(w, &f4),
            },
        ))
    });
    // The part's own row, under the device's: Advanced… and its fields.
    let buffers = saved_dev.map(|d| LogcatSpec { buffers: d.logcat_buffers.clone(), ..Default::default() }.buffers_arg()).unwrap_or_else(|| LogcatSpec::default().buffers_arg());
    let window = crate::live::limits(w).window.min(u32::MAX as usize) as u32;
    let reads = mine.as_ref().map(|n| Reads::of(w, n)).unwrap_or_default();
    let s4 = serial.clone();
    let advanced = view().px(px(sp::XL2)).pb(px(sp::XS)).child(adv_ui::part(
        adv,
        &format!("pk-android-adv-{serial}"),
        reads,
        move |x: &LogcatAdvanced| adv_ui::runs_line(&buffers, window, x),
        move || {
            let k = s4.clone();
            a.advanced.update(|m| {
                m.insert(k, (adv.get_untracked(), adv.open.get_untracked()));
            });
        },
    ));
    let state = if ready { f.reach.label().to_string() } else { format!("{} · {}", f.reach.label(), f.state.words()) };
    // Its Device connecting for a Follow: the steps under the row.
    let steps = dynamic(move || {
        let waiting = a.waiting.get();
        let Some(n) = mine.clone().filter(|n| waiting.as_ref().is_some_and(|(d, _, _)| d == n)) else { return view() };
        let (steps, error) = w.dev.rt_with(&n, |rt| (rt.steps.clone(), rt.error.clone()));
        let mut col = view().px(px(sp::XL2)).pb(px(sp::XS)).gap(px(sp::XXS)).test_id(&format!("pk-android-steps-{n}"));
        if let Some(last) = steps.last() {
            col = col.child(mono(last.clone()).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get())));
        }
        if !error.is_empty() {
            col = col.child(mono(error).text_size(px(font::CAP)).text_color(rgb(pal::ERROR.get())));
        }
        col
    });
    view()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .px(px(sp::XL2))
                .h(px(size::FIELD_H))
                .test_id(&format!("pk-android-{serial}"))
                .child(icon(crate::devices::dock::kind_icon(Kind::Adb), size::ICON).text_color(rgb(pal::HINT.get())))
                .child(ui(f.display_model()).text_size(px(font::MD)).text_color(rgb(pal::FG.get())))
                .child(mono(state).flex_1().min_w(px(0.0)).truncate().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())))
                .child(field)
                .child(follow),
        )
        .child(advanced)
        .child(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_found_again_by_serial_or_its_mdns_name() {
        let mut usb = Device::new("pixel-7", Kind::Adb);
        usb.adb_serial = "R58N12".into();
        let mut ssh = Device::new("box", Kind::Ssh);
        ssh.adb_serial = "R58N12".into();
        let list = vec![ssh, usb];
        assert_eq!(saved_of(&list, "R58N12").map(|d| d.name.as_str()), Some("pixel-7"));
        assert_eq!(saved_of(&list, "adb-R58N12-AbCd._adb-tls-connect._tcp").map(|d| d.name.as_str()), Some("pixel-7"));
        assert!(saved_of(&list, "emulator-5554").is_none());
    }
}
