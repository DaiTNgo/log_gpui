//! The tab of an ADB Device before Device Files (openspec adb-logcat,
//! decision 11): what to read, chosen here. The Logcat (its buffers, the
//! app, Follow) and a Remote Command (a command box, the recent ones,
//! Follow), then the Live Log Space they go into. Its Logcat starts with
//! what Device Settings › Logcat holds, Advanced options included.

use super::{Conn, View as DView};
use crate::device::{Device, Follow, LogcatSpec, adb::DEFAULT_BUFFERS};
use crate::kit::*;
use crate::state::*;
use nsh_core::element::input;
use nsh_core::prelude::*;

const ROW_PY: f32 = 6.0;
const LIST_PAD_X: f32 = 14.0;
/// The buffers a Logcat can read, in the order shown.
pub const BUFFERS: [&str; 6] = ["main", "system", "crash", "events", "radio", "kernel"];
/// How many apps the App field suggests at once.
const SUGGESTED: usize = 8;
/// How many commands Follow keeps to offer again.
const RECENT: usize = 8;

/// What the tab of an ADB Device holds: the Logcat's buffers and app as
/// chosen here, the apps of the device, the command typed and those followed.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct AdbRt {
    /// The buffers ticked (empty until the tab first shows: the Device's).
    pub buffers: Vec<String>,
    /// The apps typed (`com.a, com.b`; empty: every app); starts as the Device's default.
    pub app: String,
    /// The apps installed, third-party first (None: not asked yet).
    pub apps: Option<Result<Vec<String>, String>>,
    pub command: String,
    pub recent: Vec<String>,
    /// The Live Log Space chosen for Follow (None: a new one).
    pub into: Option<u64>,
    /// The tab took the Device's buffers and app once.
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
        .font_family(MONO)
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

/// The tab: off, connecting (its steps), or what to read.
pub fn tab(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    let stage = computed(move || devs.rt_with(&n, |rt| rt.conn));
    // Only the stage makes the tab again: what each part reads as it is made
    // is not tracked here (a keystroke in the App field writes `rt`).
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG.get())).test_id("dev-reads").child(dynamic(move || match stage.get() {
        Conn::Off => untracked(|| off(w, name.clone())),
        Conn::Connecting => untracked(|| connecting(w, name.clone())),
        Conn::On | Conn::Lost => untracked(|| connected(w, name.clone())),
    }))
}

fn off(w: Ws, name: String) -> View {
    let error = w.dev.rt_with(&name, |rt| rt.error.clone());
    let (a, b) = (name.clone(), name.clone());
    let mut c = super::tab::card().test_id("dev-adb-off").child(ui(format!("{name} · ADB")).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get()))).child(
        text("Not connected. Its Logcat and commands are read once it is: plug the device in with USB debugging on, or turn on Wireless debugging.")
            .font_family(SANS)
            .text_size(px(font::MD))
            .text_color(rgb(pal::FG2.get())),
    );
    if !error.is_empty() {
        c = c.child(text(format!("Last try: {error}")).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).test_id("dev-error"));
    }
    super::tab::centered(
        c.child(
            view()
                .flex_row()
                .gap(px(sp::MD))
                .child(super::tab::button("Connect", "dev-connect", true, move || super::connect(w, &a)))
                .child(super::tab::button("Settings", "dev-open-settings", false, move || w.dev.update(&b, |rt| rt.view = DView::Settings))),
        ),
    )
}

/// Connecting: the steps (waiting for Allow, offline) above Cancel.
fn connecting(w: Ws, name: String) -> View {
    let n = name.clone();
    let devs = w.dev;
    let n2 = name.clone();
    let steps = dynamic(move || {
        let steps = devs.rt_with(&n2, |rt| rt.steps.clone());
        let mut v = view().gap(px(sp::XS)).test_id("dev-adb-steps");
        let last = steps.len().saturating_sub(1);
        for (i, s) in steps.into_iter().enumerate() {
            v = v.child(mono(s).text_size(px(font::MONO)).text_color(rgb(if i == last { pal::FG.get() } else { pal::HINT.get() })));
        }
        v
    });
    super::tab::centered(
        super::tab::card()
            .test_id("dev-adb-connecting")
            .child(ui(format!("Connecting to {name}…")).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(steps)
            .child(view().flex_row().child(super::tab::button("Cancel", "dev-cancel", false, move || super::disconnect(w, &n)))),
    )
}

/// The Device's own Logcat (its buffers and default app) the first time
/// the tab shows connected; the apps asked once.
fn seed(w: Ws, d: &Device) {
    let name = d.name.clone();
    if !w.dev.rt_with(&name, |rt| rt.adb.seeded) {
        let spec = d.logcat();
        w.dev.update(&name, |rt| {
            rt.adb.seeded = true;
            rt.adb.buffers = if spec.buffers.is_empty() { DEFAULT_BUFFERS.iter().map(|s| s.to_string()).collect() } else { spec.buffers };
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

fn connected(w: Ws, name: String) -> View {
    let devs = w.dev;
    if let Some(d) = devs.get(&name) {
        seed(w, &d);
    }
    let n = name.clone();
    let model = computed(move || devs.rt_with(&n, |rt| (rt.conn, rt.lost_at.clone(), rt.latency, rt.adb.clone())));

    // The head: the device, Android version, how it is reached.
    let n = name.clone();
    let head = dynamic(move || {
        let (_, _, ms, _) = model.get();
        let d = devs.get(&n);
        let info = d.as_ref().and_then(|d| crate::device::remote().adb_info(d)).unwrap_or_default();
        let mut what = vec![if info.reach.is_empty() { "ADB".to_string() } else { info.reach.clone() }];
        if !info.android.is_empty() {
            what.insert(0, format!("Android {}", info.android));
        }
        if let Some(ms) = ms {
            what.push(format!("{ms} ms"));
        }
        view()
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::MD))
            .px(px(LIST_PAD_X))
            .py(px(sp::MD))
            .child(icon(super::dock::kind_icon(crate::device::Kind::Adb), size::ICON_LG).text_color(rgb(pal::MUTED.get())))
            .child(ui(n.clone()).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(spacer())
            .child(mono(what.join(" · ")).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("dev-adb-head"))
    });

    let lost = dynamic(move || {
        let (conn, at, _, _) = model.get();
        if conn != Conn::Lost {
            return view();
        }
        view()
            .flex_none()
            .mx(px(LIST_PAD_X))
            .mb(px(sp::SM))
            .px(px(sp::XL))
            .py(px(sp::MD))
            .rounded(px(radius::MD))
            .bg(rgb(pal::WARN_SOFT.get()))
            .border_1()
            .border_color(rgb(pal::WARN_EDGE.get()))
            .test_id("dev-adb-lost")
            .child(ui(format!("The device left at {at} — it carries on when it is back (plug it in again, or turn Wireless debugging on).")).truncate().text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())))
    });

    // LOGCAT: the buffers, the app, Follow.
    let n = name.clone();
    let buffers = dynamic(move || {
        let (_, _, _, a) = model.get();
        let mut row = view().flex_row().flex_wrap().gap(px(sp::SM)).test_id("dev-adb-buffers");
        for b in BUFFERS {
            let on = a.buffers.iter().any(|x| x == b);
            let n = n.clone();
            row = row.child(
                row_btn()
                    .gap(px(sp::XS))
                    .px(px(sp::SM))
                    .py(px(ROW_PY))
                    .label(format!("Read the {b} buffer"))
                    .test_id(&format!("dev-adb-buffer-{b}"))
                    .on_press(move || {
                        devs.update(&n, |rt| {
                            if let Some(i) = rt.adb.buffers.iter().position(|x| x == b) {
                                // At least one buffer is read.
                                if rt.adb.buffers.len() > 1 {
                                    rt.adb.buffers.remove(i);
                                }
                            } else {
                                rt.adb.buffers.push(b.to_string());
                            }
                        })
                    })
                    .child(checkbox(on, size::ICON, pal::ACCENT.get(), ic::CHECK))
                    .child(mono(b).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get()))),
            );
        }
        row
    });
    let app = signal(devs.rt_with(&name, |rt| rt.adb.app.clone()));
    let n = name.clone();
    let apps = signal(Vec::<String>::new());
    let apps_note = dynamic(move || {
        let (_, _, _, a) = model.get();
        match &a.apps {
            Some(Ok(list)) => {
                apps.set(list.clone());
                view()
            }
            Some(Err(e)) => view().child(mono(format!("The apps could not be listed: {e}")).text_size(px(font::CAP)).text_color(rgb(pal::HINT.get()))),
            None => view(),
        }
    });
    let app_row = app_field(app, apps, "dev-adb-app", move |s| devs.update(&n, |rt| rt.adb.app = s));
    let n = name.clone();
    let logcat = view()
        .gap(px(sp::MD))
        .px(px(LIST_PAD_X))
        .py(px(sp::MD))
        .test_id("dev-adb-logcat")
        .child(cap("LOGCAT"))
        .child(buffers)
        .child(app_row)
        .child(apps_note)
        .child(view().flex_row().child(super::tab::button("Follow logcat", "dev-adb-follow-logcat", true, move || follow_logcat(w, &n))));

    // COMMAND: a box, the recent ones, Follow.
    let typed = signal(devs.rt_with(&name, |rt| rt.adb.command.clone()));
    let n = name.clone();
    let cmd_field = input()
        .flex_1()
        .h(px(size::SMALL_BAR_H))
        .px(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .font_family(MONO)
        .text_size(px(font::MD))
        .placeholder("dumpsys battery")
        .label("Command")
        .value(typed)
        .on_change(move |s: &str| {
            typed.set(s.to_string());
            let s = s.to_string();
            devs.update(&n, move |rt| rt.adb.command = s);
        })
        .on_submit({
            let n = name.clone();
            move |_: &str| follow_command(w, &n, typed)
        })
        .test_id("dev-adb-command");
    let n = name.clone();
    let recent = dynamic(move || {
        let (_, _, _, a) = model.get();
        let mut chips = view().flex_row().flex_wrap().gap(px(sp::XS));
        for c in a.recent {
            let n = n.clone();
            let c2 = c.clone();
            chips = chips.child(
                row_btn()
                    .h(px(size::BTN_SM))
                    .px(px(sp::MD))
                    .rounded(px(radius::MD))
                    .bg(soft_ground(false))
                    .label(format!("Type {c}"))
                    .on_press(move || {
                        typed.set(c2.clone());
                        let c = c2.clone();
                        devs.update(&n, move |rt| rt.adb.command = c);
                    })
                    .child(mono(c).text_size(px(font::CAP)).text_color(rgb(pal::FG2.get()))),
            );
        }
        chips
    });
    let n = name.clone();
    let command = view()
        .gap(px(sp::MD))
        .px(px(LIST_PAD_X))
        .py(px(sp::MD))
        .test_id("dev-adb-command-part")
        .child(cap("COMMAND"))
        .child(view().flex_row().items_center().gap(px(sp::MD)).child(cmd_field).child(super::tab::button("Follow", "dev-adb-follow-command", false, move || follow_command(w, &n, typed))))
        .child(recent);

    // The foot: which Live Log Space.
    let n = name.clone();
    let spaces = dynamic(move || {
        let (_, _, _, a) = model.get();
        let mut chips = view().flex_row().flex_wrap().items_center().gap(px(sp::SM)).child(ui("Into").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())));
        let mut options: Vec<(Option<u64>, String, String)> = vec![(None, format!("New Log Space “{n}”"), "dev-into-new".to_string())];
        for (id, sname) in crate::live::spaces(w) {
            options.push((Some(id), sname, format!("dev-into-{id}")));
        }
        let chosen = if options.iter().any(|(id, _, _)| *id == a.into) { a.into } else { None };
        for (id, label, test) in options {
            let on = chosen == id;
            let n = n.clone();
            chips = chips.child(
                row_btn()
                    .h(px(size::BTN_SM))
                    .px(px(sp::MD))
                    .rounded(px(radius::MD))
                    .bg(soft_ground(on))
                    .label(label.clone())
                    .test_id(&test)
                    .on_press(move || devs.update(&n, |rt| rt.adb.into = id))
                    .child(ui(label).text_size(px(font::MONO)).text_color(rgb(if on { pal::ACCENT.get() } else { pal::FG2.get() }))),
            );
        }
        chips
    });
    let foot = view().flex_none().px(px(LIST_PAD_X)).py(px(sp::MD)).border_t(px(1.0)).border_color(rgb(pal::LINE.get())).bg(rgb(pal::BG.get())).test_id("dev-adb-foot").child(spaces);
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(head)
        .child(lost)
        .child(scroll().flex_1().min_h(px(0.0)).child(logcat).child(command))
        .child(foot)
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

fn follow_logcat(w: Ws, name: &str) {
    let Some(d) = w.dev.get(name) else { return };
    let (buffers, app, into) = w.dev.rt_with(name, |rt| (rt.adb.buffers.clone(), rt.adb.app.clone(), rt.adb.into));
    let spec = chosen_logcat(&d, &buffers, &app);
    // The Device's Logcat defaults (Advanced…) with apps and a layout that has no pid on its lines: not followed, and why.
    if let Some(why) = crate::live::logcat_advanced_ui::blocked_by(&spec.advanced, "", &spec.packages) {
        return w.say(format!("Not followed: {why}"));
    }
    crate::live::follow(w, name, vec![Follow::Logcat(spec)], into, None);
}

fn follow_command(w: Ws, name: &str, typed: Signal<String>) {
    let command = typed.get_untracked().trim().to_string();
    if command.is_empty() {
        return w.say("Type a command to follow its output".into());
    }
    let into = w.dev.rt_with(name, |rt| rt.adb.into);
    w.dev.update(name, |rt| {
        rt.adb.recent.retain(|c| c != &command);
        rt.adb.recent.insert(0, command.clone());
        rt.adb.recent.truncate(RECENT);
    });
    crate::live::follow(w, name, vec![Follow::Command(command)], into, None);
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
