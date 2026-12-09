//! The Device tab: laid out like a log tab. Its Shell is the middle (where
//! a log tab has its log); the right dock (Files / Transfers) runs the full
//! height beside it; its own status bar (state, address, transfers,
//! Disconnect, the gear of Device Settings) replaces the Log Space's. No
//! thin bar on top: the Device's name is on its tab.
//!
//! Before it is connected, the middle shows where connecting is (each step,
//! a question the Device asks, a new host key), or Connect.

use super::dock::{col, dot_color};
use super::{Conn, DPanel, View as DView};
use crate::device::{Kind, ShellIn};
use crate::kit::*;
use crate::state::*;
use nsh_base::{Terminal, TerminalEvent, TerminalProps};
use nsh_core::element::input;
use nsh_core::prelude::*;

/// What the middle shows; it is made again only when this changes (the Terminal stays).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Missing,
    Unsupported,
    Settings,
    Off,
    Connecting,
    Shell,
}

pub fn center(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    let mode = computed(move || {
        let Some(d) = devs.get(&n) else { return Mode::Missing };
        let rt = devs.rt_of(&n);
        if rt.view == DView::Settings {
            return Mode::Settings;
        }
        if !d.supported() {
            return Mode::Unsupported;
        }
        match rt.conn {
            Conn::Off => Mode::Off,
            Conn::Connecting => Mode::Connecting,
            Conn::On | Conn::Lost => Mode::Shell,
        }
    });
    // ⌘⌥1 Files, ⌘⌥2 Transfers, ⌘⌥B hides or shows the dock, while this tab shows.
    for (key, f) in [("mod+alt+1", 1), ("mod+alt+2", 2), ("mod+alt+b", 3)] {
        let n = name.clone();
        on_key(key, move |_| {
            if super::shown(w).as_deref() != Some(n.as_str()) {
                return;
            }
            devs.update(&n, |rt| match f {
                1 => {
                    rt.dock = true;
                    rt.panel = DPanel::Files;
                }
                2 => {
                    rt.dock = true;
                    rt.panel = DPanel::Transfers;
                }
                _ => rt.dock = !rt.dock,
            });
        });
    }
    // Files follows the Shell's folder.
    let n = name.clone();
    set_interval(std::time::Duration::from_millis(1500), move || super::sync_cwd(w, &n, false));
    let n = name.clone();
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG)).test_id("device-tab").child(dynamic(move || match mode.get() {
        Mode::Missing => note_view(format!("{n} is not a saved Device any more.")),
        Mode::Settings => super::settings::form(w, n.clone()),
        Mode::Unsupported => unsupported(w, n.clone()),
        Mode::Off => off(w, n.clone()),
        Mode::Connecting => connecting(w, n.clone()),
        Mode::Shell => shell(w, n.clone()),
    }))
}

fn note_view(t: String) -> View {
    view().flex_1().p(px(24.0)).child(text(t).font_family(SANS).text_size(px(13.0)).text_color(rgb(pal::MUTED)))
}

pub(crate) fn button(label: impl Into<SharedString>, id: &str, primary: bool, go: impl Fn() + 'static) -> View {
    view()
        .h(px(26.0))
        .px(px(12.0))
        .flex_row()
        .items_center()
        .justify_center()
        .rounded(px(5.0))
        .border_1()
        .border_color(rgb(if primary { pal::ACCENT } else { pal::LINE }))
        .bg(rgb(if primary { pal::ACCENT } else { pal::BG }))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(if primary { 0x174BB0 } else { pal::HOVER })))
        .test_id(id)
        .on_press(go)
        .child(ui(label.into()).text_color(rgb(if primary { pal::BG } else { pal::FG2 })).font_weight(FontWeight(500)))
}

fn card() -> View {
    view().w(px(420.0)).max_w(percentage(0.9)).p(px(18.0)).gap(px(10.0)).rounded(px(8.0)).border_1().border_color(rgb(pal::LINE)).bg(rgb(pal::BG))
}

fn centered(c: View) -> View {
    view().flex_1().items_center().justify_center().bg(rgb(pal::DOCK)).child(c)
}

fn off(w: Ws, name: String) -> View {
    let rt = w.dev.rt_of(&name);
    let n = name.clone();
    let mut c = card().child(ui(format!("Not connected. Files show once {name} is connected.")).text_color(rgb(pal::FG2)));
    if !rt.error.is_empty() {
        c = c.child(text(format!("Last try: {}", rt.error)).font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::ERROR)).test_id("dev-error"));
    }
    centered(c.child(view().flex_row().child(button("Connect", "dev-connect", true, move || super::connect(w, &n)))))
}

fn connecting(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    let steps = dynamic(move || {
        let rt = devs.rt_of(&n);
        let mut v = view().gap(px(5.0)).test_id("dev-steps");
        let count = rt.steps.len();
        for (i, s) in rt.steps.into_iter().enumerate() {
            let last = i + 1 == count && rt.ask.is_none() && rt.host_key.is_none();
            v = v.child(
                view()
                    .flex_row()
                    .gap(px(8.0))
                    .child(text(if last { "…" } else { "✓" }).font_family(SANS).text_size(px(12.0)).text_color(rgb(if last { pal::FG } else { col::ON_TEXT })))
                    .child(ui(s).text_size(px(12.0)).text_color(rgb(pal::FG))),
            );
        }
        v
    });
    let n = name.clone();
    let ask = dynamic(move || {
        let rt = devs.rt_of(&n);
        let n2 = n.clone();
        if let Some(fp) = rt.host_key {
            let (a, b) = (n.clone(), n.clone());
            return view()
                .gap(px(6.0))
                .test_id("dev-host-key")
                .child(ui(format!("First time on {n2}: is this its key?")).text_color(rgb(pal::FG)))
                .child(mono(fp).text_size(px(11.5)).text_color(rgb(pal::MUTED)))
                .child(view().flex_row().gap(px(8.0)).child(button("Trust", "dev-trust", true, move || super::trust(w, &a, true))).child(button("Don’t trust", "dev-distrust", false, move || super::trust(w, &b, false))));
        }
        let Some(q) = rt.ask else { return view() };
        let answer = devs.rt.with_untracked(|m| m.get(&n).map(|r| r.answer.clone()).unwrap_or_default());
        let answer = signal(answer);
        let (p0, shown) = q.prompts.first().cloned().unwrap_or_else(|| ("Answer".into(), true));
        let go = {
            let n = n.clone();
            move || {
                let v = answer.get_untracked();
                super::answer(w, &n, Some(vec![v]));
            }
        };
        let go2 = go.clone();
        view()
            .gap(px(5.0))
            .test_id("dev-ask")
            .child(ui(format!("{p0} (asked by {n2})")).text_size(px(12.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FG)))
            .child(ui(q.title).text_size(px(11.5)).text_color(rgb(pal::HINT)))
            .child(
                view()
                    .flex_row()
                    .gap(px(8.0))
                    .child(
                        input()
                            .flex_1()
                            .h(px(26.0))
                            .px(px(8.0))
                            .rounded(px(5.0))
                            .border_1()
                            .border_color(rgb(pal::ACCENT_BORDER))
                            .font_family(MONO)
                            .text_size(px(12.0))
                            .masked(!shown)
                            .placeholder(if shown { "6 digits" } else { "" })
                            .label(p0.clone())
                            .value(answer)
                            .on_change(move |s: &str| answer.set(s.to_string()))
                            .on_submit(move |_: &str| go())
                            .test_id("dev-answer"),
                    )
                    .child(button("Continue", "dev-answer-go", true, go2)),
            )
            .child(text("Answers are never stored.").font_family(SANS).text_size(px(11.0)).text_color(rgb(pal::FAINT)))
    });
    let n = name.clone();
    centered(
        card()
            .test_id("dev-connecting")
            .child(ui(format!("Connecting to {name}…")).font_weight(FontWeight(600)).text_color(rgb(pal::FG)))
            .child(steps)
            .child(ask)
            .child(view().flex_row().child(button("Cancel", "dev-cancel", false, move || super::disconnect(w, &n)))),
    )
}

fn unsupported(w: Ws, name: String) -> View {
    let kind = w.dev.get(&name).map(|d| d.kind).unwrap_or(Kind::Ssh);
    let what = match kind {
        Kind::Adb => "Reading logcat and files over ADB",
        Kind::Serial => "Reading a serial port",
        Kind::Telnet => "Signing in over Telnet and running its Log command",
        Kind::Ssh => "",
    };
    let n = name.clone();
    centered(
        card()
            .test_id("dev-unsupported")
            .child(ui(format!("{name} · {}", kind.label())).font_weight(FontWeight(600)).text_color(rgb(pal::FG)))
            .child(text(format!("{what} is not built yet. This Device is saved: its Settings can be edited.")).font_family(SANS).text_size(px(12.5)).text_color(rgb(pal::FG2)))
            .child(view().flex_row().child(button("Settings", "dev-open-settings", false, move || w.dev.update(&n, |rt| rt.view = DView::Settings)))),
    )
}

/// The Shell: a terminal on the Device's login shell. Right-click: Clear, New Shell.
fn shell(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    let lost = when(move || devs.rt_of(&n).conn == Conn::Lost, {
        let n = name.clone();
        move || {
            let rt = devs.rt_of(&n);
            let asks = devs.get(&n).is_some_and(|d| d.asks);
            let n2 = n.clone();
            let what = if asks {
                format!("Connection lost at {} — {n} asks questions when signing in, so it waits for you.", rt.lost_at)
            } else {
                format!("Connection lost at {} — retrying ({}). Files shows what was there then.", rt.lost_at, rt.retries + 1)
            };
            view()
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .mx(px(14.0))
                .my(px(8.0))
                .px(px(12.0))
                .py(px(7.0))
                .rounded(px(6.0))
                .bg(rgb(0xFDF3E3))
                .border_1()
                .border_color(rgb(0xF0D3A6))
                .test_id("dev-lost")
                .child(ui(what).flex_1().truncate().text_size(px(12.0)).text_color(rgb(col::LOST_TEXT)))
                .child(button("Retry now", "dev-retry", false, move || super::connect(w, &n2)))
        }
    });
    let tref = component_ref::<Terminal>();
    super::attach_term(&name, tref);
    let (n1, n2) = (name.clone(), name.clone());
    let term = Terminal::element(TerminalProps { font_family: Some(SharedString::from(MONO)).into(), font_size: Points(12.5).into(), ..Default::default() })
        .component_ref(&tref)
        .on_event(move |e: &TerminalEvent| match e {
            TerminalEvent::Data(s) => super::shell_input(&n1, ShellIn::Data(s.as_bytes().to_vec())),
            TerminalEvent::Resize(c, r) => super::shell_input(&n1, ShellIn::Resize(*c, *r)),
            _ => {}
        });
    let menu_at = signal((0.0f32, 0.0f32));
    let n3 = name.clone();
    let menu = when(move || devs.rt_of(&n3).shell_menu, {
        let n = name.clone();
        move || {
            let (x, y) = menu_at.get();
            let item = |label: &'static str, id: &'static str, go: Box<dyn Fn()>| {
                view()
                    .h(px(28.0))
                    .px(px(12.0))
                    .flex_row()
                    .items_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .test_id(id)
                    .on_press(move || go())
                    .child(ui(label).text_color(rgb(pal::FG)))
            };
            let (a, b, c) = (n.clone(), n.clone(), n.clone());
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .on_press(move || devs.update(&c, |rt| rt.shell_menu = false))
                .child(
                    view()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .w(px(180.0))
                        .py(px(4.0))
                        .rounded(px(7.0))
                        .border_1()
                        .border_color(rgb(pal::LINE))
                        .bg(rgb(pal::BG))
                        .test_id("dev-shell-menu")
                        .child(item("Copy all", "dev-shell-copy", Box::new(move || {
                            let _ = set_clipboard(super::shell_text(&a));
                            devs.update(&a, |rt| rt.shell_menu = false);
                        })))
                        .child(item("Clear", "dev-shell-clear", Box::new(move || {
                            super::clear_shell(&b);
                            devs.update(&b, |rt| rt.shell_menu = false);
                        })))
                        .child(item("New Shell", "dev-shell-new", Box::new({
                            let n = n.clone();
                            move || super::start_shell(w, &n)
                        }))),
                )
        }
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(lost)
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .relative()
                .px(px(10.0))
                .py(px(6.0))
                .label("Shell — right-click: Copy all, Clear, New Shell")
                .test_id("dev-shell")
                .on_context_menu(move |e: &ContextMenuEvent| {
                    let p = e.position;
                    menu_at.set((p.x.0, p.y.0));
                    devs.update(&n2, |rt| rt.shell_menu = true);
                })
                .child(term.flex_1())
                .child(menu),
        )
}

/// The Device tab's status bar: the dock icons, then ● state and address,
/// the transfers chip, Connect / Cancel / Disconnect, the gear of Device
/// Settings, and (while the right dock is hidden) the button that shows it.
pub fn status_bar(w: Ws, name: String) -> View {
    let Ws { left, toast, dev: devs, .. } = w;
    let dock = |p: LeftPanel, path: &'static str, label: &'static str, id: &'static str| {
        icon_btn(path, label, id, move || left.get() == Some(p), move || left.set(if left.get() == Some(p) { None } else { Some(p) }))
    };
    let n = name.clone();
    let state = dynamic(move || {
        let Some(d) = devs.get(&n) else { return view() };
        let rt = devs.rt_of(&n);
        let (t, c) = match (d.supported(), rt.conn) {
            (false, _) => (format!("{} · not built yet", d.kind.label()), col::OFF_TEXT),
            (_, Conn::On) => (rt.latency.map_or("Connected".to_string(), |l| format!("Connected · {l} ms")), col::ON_TEXT),
            (_, Conn::Lost) => ("Connection lost · retrying".to_string(), col::LOST_TEXT),
            (_, Conn::Connecting) => ("Connecting…".to_string(), col::OFF_TEXT),
            (_, Conn::Off) => ("Not connected".to_string(), col::OFF_TEXT),
        };
        view()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .min_w(px(0.0))
            .child(dot(dot_color(rt.conn), 8.0))
            .child(ui(t).text_size(px(12.0)).text_color(rgb(c)).test_id("dev-state"))
            .child(mono(d.address()).text_size(px(11.5)).truncate().text_color(rgb(pal::FAINT)).label("Address and user of this Device").test_id("dev-addr"))
    });
    let n = name.clone();
    let right = dynamic(move || {
        let Some(d) = devs.get(&n) else { return view() };
        let rt = devs.rt_of(&n);
        let ready = matches!(rt.conn, Conn::On | Conn::Lost);
        let settings = rt.view == DView::Settings;
        let running = rt.running();
        let mut v = view().flex_row().items_center().gap(px(6.0));
        if settings {
            v = v.child(ui("Changes apply on the next connect").text_size(px(12.0)).text_color(rgb(pal::FAINT)).mr(px(6.0)));
        }
        // Uploads do not take over the dock: this chip says they run, and opens Transfers.
        let transfers_shown = rt.dock && rt.panel == DPanel::Transfers && !settings && ready;
        if running > 0 && !transfers_shown {
            let n2 = n.clone();
            v = v.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .px(px(7.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .label("Show Transfers")
                    .test_id("dev-xchip")
                    .on_press(move || {
                        devs.update(&n2, |rt| {
                            rt.dock = true;
                            rt.panel = DPanel::Transfers;
                            rt.view = DView::Shell;
                        })
                    })
                    .child(ui(format!("↑↓ {running} transfer{}", if running == 1 { "" } else { "s" })).text_size(px(12.0)).text_color(rgb(pal::ACCENT))),
            );
        }
        if d.supported() {
            let n2 = n.clone();
            let (label, primary) = match rt.conn {
                Conn::On | Conn::Lost => ("Disconnect", false),
                Conn::Connecting => ("Cancel", false),
                Conn::Off => ("Connect", true),
            };
            v = v.child(
                view()
                    .h(px(20.0))
                    .px(px(9.0))
                    .rounded(px(4.0))
                    .items_center()
                    .justify_center()
                    .border_1()
                    .border_color(rgb(if primary { pal::ACCENT } else { pal::LINE }))
                    .bg(rgb(if primary { pal::ACCENT } else { pal::BG }))
                    .cursor_pointer()
                    .test_id("dev-conn-btn")
                    .on_press(move || if primary { super::connect(w, &n2) } else { super::disconnect(w, &n2) })
                    .child(ui(label).text_size(px(12.0)).text_color(rgb(if primary { pal::BG } else { pal::FG2 }))),
            );
        }
        let n3 = n.clone();
        v = v.child(icon_btn(
            ic::GEAR,
            if settings { "Back to the Shell and Files" } else { "Settings of this Device" },
            "dev-gear",
            move || settings,
            move || devs.update(&n3, |rt| rt.view = if rt.view == DView::Settings { DView::Shell } else { DView::Settings }),
        ));
        // In the corner where the dock's own hide button sits while it shows.
        if !rt.dock && ready && !settings && d.supported() {
            let n4 = n.clone();
            v = v.child(icon_btn(ic::RIGHT_DOCK, "Show the right dock: Files, Transfers  ⌘⌥B", "dev-show-dock", || false, move || devs.update(&n4, |rt| rt.dock = true)));
        }
        v
    });
    view()
        .h(px(28.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .bg(rgb(pal::CHROME))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE))
        .test_id("statusbar-device")
        .child(dock(LeftPanel::Spaces, ic::SPACES, "Log Spaces", "dock-spaces"))
        .child(dock(LeftPanel::Devices, ic::DEVICES, "Devices", "dock-devices"))
        .child(dock(LeftPanel::Contents, ic::CONTENTS, "Contents", "dock-contents"))
        .child(vsep())
        .child(view().flex_1().min_w(px(0.0)).flex_row().items_center().child(state))
        .child(when(move || !toast.get().is_empty(), move || ui(move || SharedString::from(toast.get())).text_size(px(12.0)).text_color(rgb(pal::FG2)).mr(px(10.0)).test_id("toast")))
        .child(right)
}
