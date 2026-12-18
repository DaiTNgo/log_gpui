//! The Device tab: laid out like a log tab. Its Shell is the middle (where
//! a log tab has its log); the right dock (Files / Transfers) runs the full
//! height beside it; its own status bar (state, address, transfers, the
//! gear of Device Settings) replaces the Log Space's. No thin bar on top:
//! the Device's name is on its tab.
//!
//! Before it is connected, the middle shows where connecting is (each step,
//! a question the Device asks, a new host key, and Cancel), or Connect.
//! There is no Disconnect: closing the tab disconnects (`devices::tab_closed`).

use super::dock::dot_color;
use crate::kit::pal;
use super::{Conn, DPanel, View as DView};
use crate::device::{Kind, ShellIn};
use crate::kit::*;
use crate::state::*;
use nsh_base::{Terminal, TerminalEvent, TerminalProps};
use nsh_core::element::input;
use nsh_core::prelude::*;

/// Width of the centred card (connect, unsupported); wider than any dock row, so it is its own length.
const CARD_W: f32 = 420.0;
/// Width of the Shell's right-click menu: fits "New Shell" with its padding, like no other menu.
const MENU_W: f32 = 180.0;
/// The centred card's padding: a little more than a dialog's `sp::XXL`, kept as it was.
const CARD_PAD: f32 = 18.0;
/// The status bar's connection dot, a notch bigger than `size::DOT` so its color reads at a glance.
const STATE_DOT: f32 = 8.0;
/// The connection state's slot in the status bar, wide enough for its longest
/// text ("Connection lost · retrying", 172 pt measured headless, with a
/// little room): the address after it holds still through connecting,
/// connected and lost (ticket 23, row 3).
const STATE_W: f32 = 176.0;

/// What the middle shows; it is made again only when this changes (the Terminal stays).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Missing,
    Unsupported,
    Settings,
    Off,
    Shell,
    /// A Device with no Shell (Serial, Telnet, Browser): what to read takes the whole tab.
    Reads,
}

pub fn center(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    let mode = computed(move || {
        let Some(d) = devs.get(&n) else { return Mode::Missing };
        let (shows, conn, log) = devs.rt_with(&n, |rt| (rt.view, rt.conn, rt.log));
        if shows == DView::Settings {
            return Mode::Settings;
        }
        if !d.supported() {
            return Mode::Unsupported;
        }
        // Only SSH and ADB have a Shell (and Device Files): Serial, Telnet and Browser show what
        // to read in its place, and print their connecting steps and errors there.
        if !d.kind.has_shell() {
            return Mode::Reads;
        }
        // Connecting prints its steps and questions in the Shell, as `ssh` does in a terminal;
        // after a failure the Shell stays, with why and "Press Enter to try again".
        match conn {
            Conn::Off if !log => Mode::Off,
            _ => Mode::Shell,
        }
    });
    // ⌘⌥1 Files, ⌘⌥2 Transfers, ⌘⌥B hides or shows the dock, while this tab shows.
    for (key, f) in [("mod+alt+1", 1), ("mod+alt+2", 2), ("mod+alt+b", 3)] {
        let n = name.clone();
        on_key(key, move |_| {
            if super::shown(w).as_deref() != Some(n.as_str()) {
                return;
            }
            // Only a Device with Files has the dock.
            if !devs.get(&n).is_some_and(|d| d.kind.has_files()) {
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
    view().flex_1().min_h(px(0.0)).bg(rgb(pal::BG.get())).test_id("device-tab").child(dynamic(move || match mode.get() {
        Mode::Missing => note_view(format!("{n} is not a saved Device any more.")),
        Mode::Settings => super::settings::form(w, n.clone()),
        Mode::Unsupported => unsupported(w, n.clone()),
        Mode::Off => off(w, n.clone()),
        Mode::Shell => shell(w, n.clone()),
        Mode::Reads => reads(w, n.clone()),
    }))
}

fn note_view(t: String) -> View {
    view().flex_1().p(px(sp::SECTION)).child(text(t).font_family(SANS).text_size(px(font::LG)).text_color(rgb(pal::MUTED.get())))
}

pub(crate) fn button(label: impl Into<SharedString>, id: &str, primary: bool, go: impl Fn() + 'static) -> View {
    view()
        .h(px(size::ROW_H))
        .px(px(sp::XL))
        .flex_row()
        .items_center()
        .justify_center()
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(if primary { pal::ACCENT.get() } else { pal::LINE.get() }))
        .bg(rgb(if primary { pal::ACCENT.get() } else { pal::BG.get() }))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(if primary { pal::ACCENT_HOVER.get() } else { pal::HOVER.get() })))
        .test_id(id)
        .on_press(go)
        .child(ui(label.into()).text_color(rgb(if primary { pal::BG.get() } else { pal::FG2.get() })).font_weight(font::weight::medium()))
}

pub(super) fn card() -> View {
    view().w(px(CARD_W)).max_w(percentage(0.9)).p(px(CARD_PAD)).gap(px(sp::LG)).rounded(px(radius::XL)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::BG.get()))
}

pub(super) fn centered(c: View) -> View {
    view().flex_1().items_center().justify_center().bg(rgb(pal::DOCK.get())).child(c)
}

fn off(w: Ws, name: String) -> View {
    let error = w.dev.rt_with(&name, |rt| rt.error.clone());
    let n = name.clone();
    let mut c = card().child(ui(format!("Not connected. Files show once {name} is connected.")).text_color(rgb(pal::FG2.get())));
    if !error.is_empty() {
        c = c.child(text(format!("Last try: {error}")).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).test_id("dev-error"));
    }
    centered(c.child(view().flex_row().child(button("Connect", "dev-connect", true, move || super::connect(w, &n)))))
}

/// The steps of connecting to `name`, then its Sign-in Prompt or a host key
/// to trust, when it asks: where a Terminal Command waits for the Device to
/// run on. (The Device's own tab asks in its Shell: `super::term_input`.)
pub(crate) fn sign_in(w: Ws, name: String) -> View {
    let devs = w.dev;
    // Both read the Device's runtime state through a memo of just what they show: a write of
    // `w.dev.rt` that changes neither (a transfer chunk, a cwd tick, another Device) runs
    // neither of them, so what is typed into the question's field stays.
    let n = name.clone();
    let steps_of = computed(move || devs.rt.with(|m| m.get(&n).map(|r| (r.steps.clone(), r.ask.is_none() && r.host_key.is_none()))).unwrap_or_default());
    let steps = dynamic(move || {
        let (list, idle) = steps_of.get();
        let mut v = view().gap(px(sp::SM)).test_id("dev-steps");
        let count = list.len();
        for (i, s) in list.into_iter().enumerate() {
            let last = i + 1 == count && idle;
            v = v.child(
                view()
                    .flex_row()
                    .gap(px(sp::MD))
                    .child(text(if last { "…" } else { "✓" }).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(if last { pal::FG.get() } else { pal::OK_TEXT.get() })))
                    .child(ui(s).text_size(px(font::MONO)).text_color(rgb(pal::FG.get()))),
            );
        }
        v
    });
    let n = name.clone();
    let asked = computed(move || devs.rt.with(|m| m.get(&n).map(|r| (r.host_key.clone(), r.ask.clone()))).unwrap_or_default());
    let n = name.clone();
    let ask = dynamic(move || {
        let (host_key, ask) = asked.get();
        let n2 = n.clone();
        if let Some(fp) = host_key {
            let (a, b) = (n.clone(), n.clone());
            return view()
                .gap(px(sp::SM))
                .test_id("dev-host-key")
                .child(ui(format!("First time on {n2}: is this its key?")).text_color(rgb(pal::FG.get())))
                .child(mono(fp).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
                .child(view().flex_row().gap(px(sp::MD)).child(button("Trust", "dev-trust", true, move || super::trust(w, &a, true))).child(button("Don’t trust", "dev-distrust", false, move || super::trust(w, &b, false))));
        }
        let Some(q) = ask else { return view() };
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
        // Typed into at once, wherever it is asked.
        let field = element_ref();
        set_timeout(std::time::Duration::from_millis(30), move || field.focus());
        view()
            .gap(px(sp::SM))
            .test_id("dev-ask")
            .child(ui(format!("{p0} (asked by {n2})")).text_size(px(font::MONO)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(ui(q.title).text_size(px(font::SM)).text_color(rgb(pal::HINT.get())))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::MD))
                    .child(
                        input()
                            .flex_1()
                            .h(px(size::ROW_H))
                            .px(px(sp::MD))
                            .rounded(px(radius::MD))
                            .border_1()
                            .border_color(rgb(pal::ACCENT_BORDER.get()))
                            .font_family(crate::kit::mono_family())
                            .text_size(px(font::MONO))
                            .masked(!shown)
                            .placeholder(if shown { "6 digits" } else { "" })
                            .label(p0.clone())
                            .value(answer)
                            .on_change(move |s: &str| answer.set(s.to_string()))
                            .on_submit(move |_: &str| go())
                            .element_ref(&field)
                            .test_id("dev-answer"),
                    )
                    .child(button("Continue", "dev-answer-go", true, go2)),
            )
            .child(text("Answers are never stored.").font_family(SANS).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
    });
    view().gap(px(sp::LG)).child(steps).child(ask)
}

/// What to read from a Device with no Shell and no Device Files: the port
/// (Serial), the Log Command (Telnet) or the tabs (Browser, `browser::tab`).
/// An ADB Device is not here: it has Device Files beside a Device Shell, as
/// SSH does (Logcat is the first row of its Files). The
/// part takes the whole tab: no Shell, no dock, no Transfers. Each type fills
/// it when it is built; until then it says what is there.
fn reads(w: Ws, name: String) -> View {
    let kind = w.dev.get(&name).map(|d| d.kind).unwrap_or(Kind::Serial);
    if kind == Kind::Browser {
        return super::browser::tab(w, name);
    }
    let n = name.clone();
    centered(
        card()
            .test_id("dev-reads")
            .child(ui(format!("{name} · {}", kind.label())).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(text("What to read is chosen here: the tab has no Shell and no Files.").font_family(SANS).text_size(px(font::MD)).text_color(rgb(pal::FG2.get())))
            .child(view().flex_row().child(button("Settings", "dev-open-settings", false, move || w.dev.update(&n, |rt| rt.view = DView::Settings)))),
    )
}

fn unsupported(w: Ws, name: String) -> View {
    let kind = w.dev.get(&name).map(|d| d.kind).unwrap_or(Kind::Ssh);
    let what = match kind {
        Kind::Adb => "Reading logcat and files over ADB",
        Kind::Serial => "Reading a serial port",
        Kind::Telnet => "Signing in over Telnet and running its Log command",
        Kind::Browser => "Reading the Console of a browser's tabs",
        Kind::Ssh => "",
    };
    let n = name.clone();
    centered(
        card()
            .test_id("dev-unsupported")
            .child(ui(format!("{name} · {}", kind.label())).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(text(format!("{what} is not built yet. This Device is saved: its Settings can be edited.")).font_family(SANS).text_size(px(font::MD)).text_color(rgb(pal::FG2.get())))
            .child(view().flex_row().child(button("Settings", "dev-open-settings", false, move || w.dev.update(&n, |rt| rt.view = DView::Settings)))),
    )
}

/// The Shell: a terminal on the Device's login shell. Right-click: Clear, New Shell.
fn shell(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    let lost = when(move || devs.rt_with(&n, |rt| rt.conn) == Conn::Lost, {
        let n = name.clone();
        move || {
            let asks = devs.get(&n).is_some_and(|d| d.asks);
            let n2 = n.clone();
            // The text is a leaf binding: the banner is built once (this body is untracked), and
            // the retry count and the time go on changing while it shows.
            let what = {
                let n = n.clone();
                move || {
                    SharedString::from(devs.rt_with(&n, |rt| {
                        if asks {
                            format!("Connection lost at {} — {n} asks questions when signing in, so it waits for you.", rt.lost_at)
                        } else {
                            format!("Connection lost at {} — retrying ({}). Files shows what was there then.", rt.lost_at, rt.retries + 1)
                        }
                    }))
                }
            };
            view()
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(sp::LG))
                .mx(px(sp::XL2))
                .my(px(sp::MD))
                .px(px(sp::XL))
                .py(px(sp::MD))
                .rounded(px(radius::MD))
                .bg(rgb(pal::WARN_SOFT.get()))
                .border_1()
                .border_color(rgb(pal::WARN_EDGE.get()))
                .test_id("dev-lost")
                .child(ui(what).flex_1().truncate().text_size(px(font::MONO)).text_color(rgb(pal::WARN_TEXT.get())))
                .child(button("Retry now", "dev-retry", false, move || super::connect(w, &n2)))
        }
    });
    let tref = component_ref::<Terminal>();
    super::attach_term(&name, tref);
    let (n1, n2) = (name.clone(), name.clone());
    // The cursor in the palette's text color: the theme's would follow a dark appearance onto this light page.
    let cursor = nsh_core::element::Style::from(nsh_core::element::StyleRefinement::default().bg(rgba((pal::FG.get() << 8) | 0x99)));
    let term = Terminal::element(TerminalProps {
        font_family: Some(SharedString::from(MONO)).into(),
        font_size: Points(font::MD).into(),
        cursor_style: cursor.into(),
        ..Default::default()
    })
        .component_ref(&tref)
        .on_event(move |e: &TerminalEvent| match e {
            TerminalEvent::Data(s) => super::term_input(w, &n1, s),
            TerminalEvent::Resize(c, r) => super::shell_input(&n1, ShellIn::Resize(*c, *r)),
            _ => {}
        });
    let menu_at = signal((0.0f32, 0.0f32));
    let n3 = name.clone();
    let menu = when(move || devs.rt_with(&n3, |rt| rt.shell_menu), {
        let n = name.clone();
        move || {
            let (x, y) = menu_at.get();
            let item = |label: &'static str, id: &'static str, go: Box<dyn Fn()>| {
                row_btn()
                    .h(px(size::SMALL_BAR_H))
                    .px(px(sp::XL))
                    .test_id(id)
                    .on_press(move || go())
                    .child(ui(label).text_color(rgb(pal::FG.get())))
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
                        .w(px(MENU_W))
                        .py(px(sp::XS))
                        .rounded(px(radius::LG))
                        .border_1()
                        .border_color(rgb(pal::LINE.get()))
                        .bg(rgb(pal::BG.get()))
                        .test_id("dev-shell-menu")
                        .child(item("Copy all", "dev-shell-copy", Box::new(move || {
                            let _ = set_clipboard_text(super::shell_text(&a));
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
    // The banner lies over the Shell's top, not above it: the Shell keeps its
    // rows (and the remote shell is not resized) when the connection drops
    // and comes back (ticket 23, row 1).
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .relative()
                .px(px(sp::LG))
                .py(px(sp::SM))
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
        .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).child(lost))
}

/// The Device tab's status bar: the dock icons, then ● state and address,
/// the transfers chip, the gear of Device Settings, and (while the right
/// dock is hidden) the button that shows it. Connect and Cancel are in the
/// middle of the tab; closing the tab disconnects.
pub fn status_bar(w: Ws, name: String) -> View {
    let Ws { left, toast, dev: devs, .. } = w;
    let dock = |p: LeftPanel, path: &'static str, label: &'static str, id: &'static str| {
        bar_btn(path, label, id, move || left.get() == Some(p), move || left.set(if left.get() == Some(p) { None } else { Some(p) }))
    };
    // The bar reads the Device's runtime state through memos of what it shows: a transfer chunk,
    // a cwd tick or another Device's write runs neither of its two regions.
    let n = name.clone();
    let linked = computed(move || devs.rt_with(&n, |rt| (rt.conn, rt.latency)));
    let n = name.clone();
    let state = dynamic(move || {
        let Some(d) = devs.get(&n) else { return view() };
        let (conn, latency) = linked.get();
        let (t, c) = match (d.supported(), conn) {
            (false, _) => (format!("{} · not built yet", d.kind.label()), pal::HINT.get()),
            (_, Conn::On) => (latency.map_or("Connected".to_string(), |l| format!("Connected · {l} ms")), pal::OK_TEXT.get()),
            (_, Conn::Lost) => ("Connection lost · retrying".to_string(), pal::WARN_TEXT.get()),
            (_, Conn::Connecting) => ("Connecting…".to_string(), pal::HINT.get()),
            (_, Conn::Off) => ("Not connected".to_string(), pal::HINT.get()),
        };
        view()
            .flex_row()
            .items_center()
            .gap(px(sp::MD))
            .min_w(px(0.0))
            .child(dot(dot_color(conn), STATE_DOT))
            .child(ui(t).min_w(px(STATE_W)).flex_none().text_size(px(font::MONO)).text_color(rgb(c)).test_id("dev-state"))
            .child(mono(d.address()).text_size(px(font::SM)).truncate().text_color(rgb(pal::FAINT.get())).label("Address and user of this Device").test_id("dev-addr"))
    });
    let n = name.clone();
    let shape = computed(move || devs.rt_with(&n, |rt| (rt.view, rt.running(), rt.dock, rt.panel)));
    let n = name.clone();
    let right = dynamic(move || {
        let Some(d) = devs.get(&n) else { return view() };
        let (vw, running, dock_on, panel) = shape.get();
        let settings = vw == DView::Settings;
        let mut v = view().flex_row().items_center().gap(px(sp::SM));
        if settings {
            v = v.child(ui("Changes apply on the next connect").text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).mr(px(sp::SM)));
        }
        // Uploads do not take over the dock: this chip says they run, and opens Transfers.
        let transfers_shown = dock_on && panel == DPanel::Transfers && !settings && d.supported() && d.kind.has_files();
        if running > 0 && !transfers_shown {
            let n2 = n.clone();
            v = v.child(
                row_btn()
                    .gap(px(sp::SM))
                    .px(px(sp::MD))
                    .py(px(sp::XXS))
                    .rounded(px(radius::MD))
                    .label("Show Transfers")
                    .test_id("dev-xchip")
                    .on_press(move || {
                        devs.update(&n2, |rt| {
                            rt.dock = true;
                            rt.panel = DPanel::Transfers;
                            rt.view = DView::Shell;
                        })
                    })
                    .child(ui(format!("↑↓ {}", plural(running, "transfer"))).text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get()))),
            );
        }
        let n3 = n.clone();
        v = v.child(bar_btn(
            ic::GEAR,
            if !settings {
                "Settings of this Device"
            } else if d.kind.has_shell() {
                "Back to the Shell and Files"
            } else {
                "Back to what is read"
            },
            "dev-gear",
            move || settings,
            move || devs.update(&n3, |rt| rt.view = if rt.view == DView::Settings { DView::Shell } else { DView::Settings }),
        ));
        // In the corner where the dock's own hide button sits while it shows.
        // The slot is always kept, empty when there is nothing to show, so the
        // gear never moves under the pointer (ticket 23, row 2).
        if !dock_on && !settings && d.supported() && d.kind.has_files() {
            let n4 = n.clone();
            v = v.child(bar_btn(ic::RIGHT_DOCK, format!("Show the right dock: Files, Transfers  {}", crate::palette_ui::key_label("mod+alt+b")), "dev-show-dock", || false, move || devs.update(&n4, |rt| rt.dock = true)));
        } else {
            v = v.child(view().w(px(size::BTN)).h(px(size::BTN)).flex_none().test_id("dev-show-dock-slot"));
        }
        v
    });
    view()
        .h(px(size::SMALL_BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .px(px(sp::MD))
        .bg(rgb(pal::CHROME.get()))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("statusbar-device")
        .child(dock(LeftPanel::Spaces, ic::SPACES, "Log Spaces", "dock-spaces"))
        .child(dock(LeftPanel::Devices, ic::DEVICES, "Devices", "dock-devices"))
        .child(dock(LeftPanel::Commands, ic::COMMANDS, "Commands", "dock-commands"))
        .child(vsep())
        .child(view().flex_1().min_w(px(0.0)).flex_row().items_center().child(state))
        .child(when(move || toast.with(|t| t.is_some()), move || ui(move || SharedString::from(toast.with(|t| t.as_ref().map(|t| t.text.clone()).unwrap_or_default()))).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())).mr(px(sp::LG)).test_id("toast")))
        .child(right)
}
