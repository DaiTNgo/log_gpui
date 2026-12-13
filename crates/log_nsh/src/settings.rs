//! The Settings tab: a left list of pages with "Search settings" on top, and
//! on the right the page (or every setting the search finds, each with its
//! page). A row has the setting's name, where it applies, one sentence of
//! help, ↺ back to the default, and its control: a switch, a number with its
//! unit, or a row of choices. Changes apply at once and are kept in the
//! config folder (`prefs`). Keymap lists every Command with its Shortcuts
//! (`log_core::keymap`); Log Formats lists the library with Edit…; Terminal
//! commands lists the built-in / commands.

use crate::formats;
use crate::kit::*;
use crate::prefs::{self, Def, Kind, Prefs, SetPage};
use crate::state::*;
use log_core::keymap::{Command, Keymap, Shortcut};
use nsh_core::element::input;
use nsh_core::keyboard::{KeyCapture, KeyEvent};
use nsh_core::prelude::*;
use nsh_core::{AccessibilityRole, AccessibilityState, Checked};
use nsh_core::element::ElementRef;

/// The state of the Settings tab, one field of `Ws`.
#[derive(Clone, Copy)]
pub struct SettingsState {
    pub prefs: Signal<Prefs>,
    pub page: Signal<SetPage>,
    pub q: Signal<String>,
    /// Number fields whose typed text was not a number: (setting, what was typed).
    pub bad: Signal<Vec<(String, String)>>,
    pub keymap: Signal<Keymap>,
    pub keys_q: Signal<String>,
    pub only_changed: Signal<bool>,
    /// The Command waiting for a key press, and what the last one did.
    pub recording: Signal<Option<Command>>,
    pub key_note: Signal<String>,
    pub recorder: ElementRef,
    pub keys_field: ElementRef,
}

fn keymap_file() -> std::path::PathBuf {
    crate::picker::config_dir().join("keymap.json")
}

impl SettingsState {
    pub fn new() -> Self {
        SettingsState {
            prefs: signal(Prefs::load()),
            page: signal(SetPage::LogView),
            q: signal(String::new()),
            bad: signal(Vec::new()),
            keymap: signal(Keymap::load(&keymap_file()).unwrap_or_default()),
            keys_q: signal(String::new()),
            only_changed: signal(false),
            recording: signal(None),
            key_note: signal(String::new()),
            recorder: element_ref(),
            keys_field: element_ref(),
        }
    }
}

/// What the saved settings set when the window opens: the SOURCE column
/// (unless the view shown switched SOURCE itself in Columns).
pub fn apply_at_start(w: Ws) {
    let p = w.set.prefs.get_untracked();
    w.cols.update(|c| {
        if !c.source_own {
            c.source = p.switch("sourceCol");
        }
    });
}

/// Sets `key`, keeps it, and does what it does now.
pub fn set_value(w: Ws, key: &str, value: String) {
    let mut p = w.set.prefs.get_untracked();
    p.set(key, value);
    apply(w, key, &p);
    p.save();
    w.set.prefs.set(p);
}

fn reset(w: Ws, key: &str) {
    let mut p = w.set.prefs.get_untracked();
    p.reset(key);
    apply(w, key, &p);
    p.save();
    w.set.prefs.set(p);
    w.set.bad.update(|v| v.retain(|(k, _)| k != key));
}

fn apply(w: Ws, key: &str, p: &Prefs) {
    if key == "theme" {
        crate::theme_ui::chosen_changed(w, &p.choice("theme"));
    }
    // Source Column is the default of SOURCE: a new Log Space's, and the
    // one shown unless it switched SOURCE itself in Columns (the others
    // take it when shown again: `ViewState::apply`).
    if key == "sourceCol" {
        let on = p.switch("sourceCol");
        w.cols.update(|c| {
            if !c.source_own {
                c.source = on;
            }
        });
    }
}

/// Shows Settings on `page` (its tab opens if it is not open).
pub fn open(w: Ws, page: SetPage) {
    w.set.page.set(page);
    w.set.q.set(String::new());
    w.show_page(Page::Settings);
}

pub fn settings_page(w: Ws) -> View {
    let s = w.set;
    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_row()
        .bg(rgb(pal::BG.get()))
        .test_id("page")
        .child(nav(w))
        .child(dynamic(move || {
            // Typing a search shows every match; else the page picked on the left.
            let searching = s.q.with(|q| !q.trim().is_empty());
            let page = s.page.get();
            let (title, about) = if searching { ("Search".to_string(), "Settings of every page that match.".to_string()) } else { (page.label().to_string(), page.about().to_string()) };
            let body = if searching {
                rows(w, None)
            } else {
                match page {
                    SetPage::Keymap => keymap_page(w),
                    SetPage::Formats => formats_page(w),
                    SetPage::Terminal => crate::terminal::settings_page(w),
                    SetPage::Appearance => view().child(rows(w, Some(SetPage::Appearance))).child(dynamic(move || crate::theme_ui::notes(w))),
                    SetPage::Agents => view().child(rows(w, Some(SetPage::Agents))).child(dynamic(move || mcp_server(w))),
                    p => rows(w, Some(p)),
                }
            };
            scroll().flex_1().min_w(px(0.0)).child(
                view()
                    .w_full()
                    .max_w(px(780.0))
                    .px(px(40.0))
                    .pt(px(26.0))
                    .pb(px(48.0))
                    .child(text(title).font_family(SANS).text_size(px(20.0)).font_weight(FontWeight(600)).test_id("settings-title"))
                    .child(ui(about).mt(px(4.0)).mb(px(14.0)).text_color(rgb(pal::HINT.get())).whitespace_normal())
                    .child(body),
            )
        }))
}

/// The left list: Search settings, then one button per page (a blue dot when it has changed values).
fn nav(w: Ws) -> View {
    let s = w.set;
    let mut list = view()
        .w(px(216.0))
        .flex_none()
        .bg(rgb(pal::SUNK.get()))
        .border_r(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .px(px(8.0))
        .py(px(12.0))
        .gap(px(2.0))
        .child(
            view()
                .h(px(28.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .px(px(8.0))
                .mb(px(8.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .bg(rgb(pal::BG.get()))
                .child(icon(ic::SEARCH, 12.0).text_color(rgb(pal::FAINT.get())))
                .child(
                    input()
                        .flex_1()
                        .min_w(px(0.0))
                        .font_family(SANS)
                        .text_size(px(12.5))
                        .placeholder("Search settings")
                        .label("Search settings")
                        .value(s.q)
                        .on_change(move |t: &str| s.q.set(t.to_string()))
                        .test_id("settings-search"),
                ),
        );
    for p in SetPage::ALL {
        list = list.child(
            row_btn()
                .h(px(28.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .bg(move || if s.q.with(|q| q.trim().is_empty()) && s.page.get() == p { rgb(pal::ACCENT_ROW.get()) } else { rgba(0) })
                .test_id(&format!("set-page-{}", p.id()))
                .on_press(move || {
                    s.page.set(p);
                    s.q.set(String::new());
                })
                .child(dynamic(move || {
                    let on = s.q.with(|q| q.trim().is_empty()) && s.page.get() == p;
                    ui(p.label()).text_color(rgb(if on { pal::ACCENT_TEXT.get() } else { pal::FG2.get() })).font_weight(FontWeight(if on { 500 } else { 400 }))
                }))
                .child(spacer())
                .child(dot(pal::ACCENT.get(), 6.0).opacity(move || if s.prefs.with(|v| v.page_changed(p)) { 1.0_f32 } else { 0.0 })),
        );
    }
    list.child(spacer()).child(
        ui("Changes apply at once and are kept across restarts. A blue dot marks a value you changed; ↺ puts the default back.")
            .whitespace_normal()
            .text_size(px(11.5))
            .text_color(rgb(pal::FAINT.get()))
            .px(px(10.0))
            .py(px(8.0)),
    )
}

/// The rows of `page`, or (None) every setting the search finds.
fn rows(w: Ws, page: Option<SetPage>) -> View {
    let s = w.set;
    view().child(dynamic(move || {
        let q = s.q.get();
        let defs: Vec<&'static Def> = match page {
            Some(p) => prefs::DEFS.iter().filter(|d| d.page == p).collect(),
            None => prefs::search(&q),
        };
        let mut out = view().test_id("settings-rows");
        if defs.is_empty() {
            return out.child(
                ui(format!("No setting matches “{}”. Try a Keymap command name in the Keymap page.", q.trim()))
                    .whitespace_normal()
                    .py(px(24.0))
                    .text_color(rgb(pal::HINT.get()))
                    .test_id("settings-empty"),
            );
        }
        for d in defs {
            if page.is_some() && !d.group.is_empty() {
                out = out.child(cap(d.group).pt(px(18.0)).pb(px(6.0)));
            }
            // A search names each setting's page where the page shows its place.
            let place = if page.is_none() { d.page.label() } else { d.place };
            out = out.child(row(w, d, place));
        }
        out
    }))
}

fn row(w: Ws, d: &'static Def, place: &'static str) -> View {
    let s = w.set;
    let key = d.key;
    let changed = move || s.prefs.with(|p| p.is_changed(key));
    let mut info = view()
        .flex_1()
        .min_w(px(0.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .child(dot(pal::ACCENT.get(), 6.0).opacity(move || if changed() { 1.0_f32 } else { 0.0 }))
                .child(ui(d.label).text_size(px(13.0)).font_weight(FontWeight(500)))
                .child(mono(place).text_size(px(11.0)).text_color(rgb(pal::GHOST.get()))),
        )
        .child(ui(d.help).whitespace_normal().text_size(px(11.5)).text_color(rgb(pal::HINT.get())).mt(px(3.0)).pl(px(13.0)));
    if !d.live {
        info = info.child(ui("Kept now; this build does not use it yet.").text_size(px(11.0)).text_color(rgb(pal::WARN_TEXT.get())).mt(px(2.0)).pl(px(13.0)));
    }
    if key == crate::archives::LIMIT_KEY {
        info = info.child(cache_use(w));
    }
    info = info.child(dynamic(move || match s.bad.with(|v| v.iter().find(|(k, _)| k == key).map(|(_, t)| t.clone())) {
        Some(t) => view().mt(px(2.0)).pl(px(13.0)).child(ui(match prefs::range(key) {
            Some(r) => format!("“{t}” is not a whole number from {} to {} — kept the value before.", r.start(), r.end()),
            None => format!("“{t}” is not a whole number — kept the value before."),
        }).text_size(px(11.5)).text_color(rgb(pal::ERROR.get())).test_id(&format!("set-{key}-error"))),
        None => view(),
    }));
    let control: View = match d.kind {
        Kind::Switch(_) => {
            let on = move || s.prefs.with(|p| p.switch(key));
            view()
                .cursor_pointer()
                .label(d.label)
                .role(AccessibilityRole::Switch)
                .accessibility_state(move || AccessibilityState { checked: Some(if on() { Checked::True } else { Checked::False }), ..AccessibilityState::default() })
                .test_id(&format!("set-{key}"))
                .on_press(move || set_value(w, key, (!on()).to_string()))
                .child(dynamic(move || switch(on()).w(px(28.0)).h(px(16.0))))
        }
        Kind::Number { unit, .. } => {
            let typed = signal(prefs::shown(key, s.prefs.get_untracked().number(key)));
            // The field follows the value (a reset, another window's change).
            effect(move || typed.set(prefs::shown(key, s.prefs.with(|p| p.number(key)))));
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    input()
                        .w(px(110.0))
                        .h(px(26.0))
                        .px(px(8.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(move || rgb(if s.bad.with(|v| v.iter().any(|(k, _)| k == key)) { pal::ERROR_EDGE.get() } else { pal::LINE.get() }))
                        .font_family(MONO)
                        .text_size(px(12.5))
                        .label(d.label)
                        .value(typed)
                        .on_change(move |t: &str| typed.set(t.to_string()))
                        .on_submit(move |t: &str| commit_number(w, key, t, typed))
                        .on_blur(move || commit_number(w, key, &typed.get_untracked(), typed))
                        .test_id(&format!("set-{key}-input")),
                )
                .child(ui(unit).w(px(38.0)).text_size(px(12.0)).text_color(rgb(pal::HINT.get())))
        }
        Kind::Theme => crate::theme_ui::control(w),
        Kind::Choice { opts, .. } => {
            let mut seg = view().flex_row().p(px(2.0)).rounded(px(6.0)).bg(rgb(pal::CHROME.get()));
            for &(id, label) in opts {
                let on = move || s.prefs.with(|p| p.choice(key) == id);
                seg = seg.child(
                    view()
                        .h(px(22.0))
                        .px(px(10.0))
                        .rounded(px(4.0))
                        .justify_center()
                        .cursor_pointer()
                        .bg(move || if on() { rgb(pal::BG.get()) } else { rgba(0) })
                        .test_id(&format!("set-{key}-{id}"))
                        .on_press(move || set_value(w, key, id.to_string()))
                        .child(ui(label).text_size(px(12.0)).text_color(move || rgb(if on() { pal::FG.get() } else { pal::MUTED.get() }))),
                );
            }
            seg
        }
    };
    let tip = prefs::default_text(d);
    view()
        .flex_row()
        .items_center()
        .gap(px(20.0))
        .py(px(13.0))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .test_id(&format!("row-{key}"))
        .child(info)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    box_btn(22.0, 22.0, 4.0)
                        .opacity(move || if changed() { 1.0_f32 } else { 0.0 })
                        .label("Reset to default")
                        .tooltip(view().px(px(8.0)).py(px(4.0)).rounded(px(5.0)).bg(rgb(pal::FG.get())).child(ui(tip).text_size(px(11.5)).text_color(rgb(pal::BG.get()))))
                        .test_id(&format!("reset-{key}"))
                        .on_press(move || {
                            if changed() {
                                reset(w, key)
                            }
                        })
                        .child(ui("↺").text_size(px(13.0)).text_color(rgb(pal::MUTED.get()))),
                )
                .child(control),
        )
}

/// Under the Archive Cache Limit: the disk space the archive cache takes
/// now, measured (off the UI thread) each time the row is shown.
fn cache_use(w: Ws) -> View {
    let used: Signal<Option<u64>> = signal(None);
    w.root.run(|| {
        spawn(async move {
            if let Ok(n) = blocking(crate::archives::cache_size).await {
                used.set(Some(n));
            }
        })
    });
    view().mt(px(2.0)).pl(px(13.0)).child(dynamic(move || {
        let t = match used.get() {
            Some(n) => format!("The archive cache takes {} now.", log_core::units::format_bytes(n)),
            None => "Measuring the archive cache…".to_string(),
        };
        ui(t).text_size(px(11.5)).text_color(rgb(pal::HINT.get())).test_id("set-archiveCache-used")
    }))
}

/// Under the Agents settings: the MCP Server's address while it runs, with
/// a button that copies the config an agent needs (the token goes to the
/// clipboard only, never on the page); why it could not start; or, when it
/// is off, a hint.
fn mcp_server(w: Ws) -> View {
    use crate::mcp::status::{self, Status};
    let note = |t: String, color: u32, id: &str| ui(t).whitespace_normal().text_size(px(font::SM)).text_color(rgb(color)).test_id(id);
    let v = view().pt(px(sp::MD)).border_t(px(1.0)).border_color(rgb(pal::LINE_SOFT.get())).test_id("mcp-server");
    match status::status(w) {
        Status::Off => v.child(note("The MCP Server is off. Turn it on to see its address and copy the config for your agent.".to_string(), pal::HINT.get(), "mcp-server-off")),
        Status::Failed(why) => v.child(note(format!("The MCP Server is not running: {why}"), pal::WARN_TEXT.get(), "mcp-server-failed")),
        Status::Running { port } => v.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::XXXL))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(sp::SM))
                        .child(ui("Server:").text_size(px(font::LG)).font_weight(font::weight::medium()))
                        .child(mono(format!("http://127.0.0.1:{port}/mcp")).selectable(true).text_size(px(font::MONO)).test_id("mcp-server-url")),
                )
                .child(action_btn("Copy connection config", "mcp-copy-config", false, move || {
                    if let Some(config) = status::connect_config(w) {
                        let _ = set_clipboard(config);
                        w.say("Copied the MCP connection config (with its token)".to_string());
                    }
                })),
        ),
    }
}

/// A number field was left or Enter pressed: a whole number applies; anything else is kept out and said.
fn commit_number(w: Ws, key: &'static str, typed: &str, field: Signal<String>) {
    let s = w.set;
    // The field still shows the value it has: nothing was typed (a blur after a wrong number).
    if typed.trim() == prefs::shown(key, s.prefs.get_untracked().number(key)) {
        return;
    }
    match prefs::parse_number(typed).filter(|n| prefs::range(key).is_none_or(|r| r.contains(n))) {
        Some(n) => {
            s.bad.update(|v| v.retain(|(k, _)| k != key));
            if n != s.prefs.get_untracked().number(key) {
                set_value(w, key, n.to_string());
            }
        }
        None => {
            let t = typed.trim().to_string();
            s.bad.update(|v| {
                v.retain(|(k, _)| k != key);
                v.push((key.to_string(), t));
            });
            // The field shows the value that stays.
            field.set(prefs::shown(key, s.prefs.get_untracked().number(key)));
        }
    }
}

// ----- Keymap ---------------------------------------------------------------

/// `cmd-shift-f` as the design writes it: ⌘⇧F.
pub fn glyphs(sc: &Shortcut) -> String {
    let mut out = String::new();
    if sc.alt {
        out.push('⌥');
    }
    if sc.shift {
        out.push('⇧');
    }
    if sc.cmd {
        out.push('⌘');
    }
    let key = match sc.key.as_str() {
        "enter" => "↵".to_string(),
        "escape" => "Esc".to_string(),
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        "space" => "Space".to_string(),
        "backspace" => "⌫".to_string(),
        "tab" => "⇥".to_string(),
        k if k.len() == 1 => k.to_uppercase(),
        k => {
            let mut c = k.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    };
    out + &key
}

/// A key press as a Shortcut (Control counts as ⌘, as the Keymap reads it).
fn shortcut_of(e: &KeyEvent) -> Shortcut {
    let m = e.modifiers;
    Shortcut { cmd: m.cmd || m.ctrl, alt: m.alt, shift: m.shift, key: log_core::keymap::normalize_key(&e.key.to_lowercase()) }
}

fn record(w: Ws, e: &KeyEvent) {
    let s = w.set;
    let Some(cmd) = s.recording.get_untracked() else { return };
    let sc = shortcut_of(e);
    if sc.key == "escape" && !sc.cmd && !sc.alt && !sc.shift {
        s.recording.set(None);
        s.key_note.set(String::new());
        return;
    }
    if sc.is_modifier_only() {
        return;
    }
    let mut km = s.keymap.get_untracked();
    match km.add(cmd, sc.clone()) {
        Ok(moved) => {
            let _ = km.save_to(&keymap_file());
            s.keymap.set(km);
            s.recording.set(None);
            s.key_note.set(match moved {
                Some(other) => format!("{} now runs {} — {} no longer has it.", glyphs(&sc), cmd.name(), other.name()),
                None => format!("{} now runs {}.", glyphs(&sc), cmd.name()),
            });
        }
        Err(_) => s.key_note.set(format!("{} is a Fixed Key and cannot be given to a command.", glyphs(&sc))),
    }
}

fn keymap_page(w: Ws) -> View {
    let s = w.set;
    let head = |t: &'static str| ui(t).text_size(px(11.0)).text_color(rgb(pal::FAINT.get()));
    view()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .mb(px(10.0))
                .child(
                    input()
                        .flex_1()
                        .h(px(28.0))
                        .px(px(8.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(rgb(pal::LINE.get()))
                        .font_family(SANS)
                        .text_size(px(12.5))
                        .placeholder("Search commands, or a shortcut like ⌘O")
                        .label("Search commands")
                        .value(s.keys_q)
                        .on_change(move |t: &str| s.keys_q.set(t.to_string()))
                        .element_ref(&s.keys_field)
                        .test_id("keys-search"),
                )
                .child(
                    view()
                        .h(px(28.0))
                        .px(px(12.0))
                        .rounded(px(5.0))
                        .justify_center()
                        .border_1()
                        .border_color(move || rgb(if s.only_changed.get() { pal::ACCENT.get() } else { pal::LINE.get() }))
                        .bg(move || if s.only_changed.get() { rgb(pal::ACCENT_SOFT.get()) } else { rgba(0) })
                        .cursor_pointer()
                        .test_id("keys-only-changed")
                        .on_press(move || s.only_changed.set(!s.only_changed.get_untracked()))
                        .child(ui("Only changed").text_color(rgb(pal::FG2.get()))),
                ),
        )
        // Takes the key presses while a row waits for its new Shortcut.
        .child(
            view()
                .focusable(true)
                .capture_keys(move || if s.recording.get().is_some() { KeyCapture::All } else { KeyCapture::None })
                .element_ref(&s.recorder)
                .on_key_down(move |e: &KeyEvent| record(w, e))
                .test_id("keys-recorder")
                .child(dynamic(move || {
                    let note = s.key_note.get();
                    if note.is_empty() { view() } else { view().py(px(4.0)).child(ui(note).text_color(rgb(pal::ACCENT.get())).test_id("keys-note")) }
                })),
        )
        .child(
            view()
                .flex_row()
                .px(px(8.0))
                .py(px(6.0))
                .border_b(px(1.0))
                .border_color(rgb(pal::LINE_SOFT.get()))
                .child(head("Command").flex_1())
                .child(head("Shortcut").w(px(150.0)))
                .child(head("Source").w(px(70.0))),
        )
        .child(dynamic(move || {
            let km = s.keymap.get();
            let q = s.keys_q.get().trim().to_lowercase();
            let only = s.only_changed.get();
            let rec = s.recording.get();
            let mut list = view().test_id("keys-list");
            let mut n = 0;
            for c in Command::ALL {
                let keys: Vec<String> = km.shortcuts(c).iter().map(glyphs).collect();
                let user = !km.is_default(c);
                let hay = format!("{} {} {}", c.name(), c.id(), keys.join(" ")).to_lowercase();
                if (only && !user) || (!q.is_empty() && !hay.contains(&q)) {
                    continue;
                }
                n += 1;
                let editing = rec == Some(c);
                let keys_text = if keys.is_empty() { "none".to_string() } else { keys.join(", ") };
                list = list.child(
                    view()
                        .flex_row()
                        .items_center()
                        .px(px(8.0))
                        .py(px(6.0))
                        .border_b(px(1.0))
                        .border_color(rgb(pal::LINE_FAINT.get()))
                        .bg(rgb(if editing { pal::SELECTED.get() } else { pal::BG.get() }))
                        .hover(|st| st.bg(rgb(pal::ROW_HOVER.get())))
                        .cursor_pointer()
                        .test_id(&format!("key-{}", c.id()))
                        .on_press(move || {
                            if s.recording.get_untracked() == Some(c) {
                                s.recording.set(None);
                            } else {
                                s.recording.set(Some(c));
                                s.key_note.set(String::new());
                                // After the press settles, the recorder takes the keys.
                                // After the press settles, the recorder takes the keys (under the
                                // window's owner: this row is drawn anew as the recording starts).
                                let (r, f) = (s.recorder, s.keys_field);
                                w.root.run(|| {
                                    set_timeout(std::time::Duration::from_millis(30), move || {
                                        f.blur();
                                        r.focus();
                                    })
                                });
                            }
                        })
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(ui(c.name()))
                                .child(mono(c.id()).text_size(px(11.0)).text_color(rgb(pal::GHOST.get())).truncate()),
                        )
                        .child(view().w(px(150.0)).child(if editing {
                            ui("Press keys…  Esc cancels").text_size(px(11.5)).text_color(rgb(pal::ACCENT.get()))
                        } else {
                            mono(keys_text).text_size(px(11.5)).text_color(rgb(if keys.is_empty() { pal::GHOST.get() } else { pal::FG2.get() }))
                        }))
                        .child(ui(if user { "User" } else { "Default" }).w(px(70.0)).text_size(px(11.5)).text_color(rgb(if user { pal::ACCENT.get() } else { pal::FAINT.get() }))),
                );
            }
            if n == 0 {
                list = list.child(ui("No command matches.").py(px(16.0)).text_color(rgb(pal::HINT.get())));
            }
            list
        }))
        .child(
            ui("Click a row, then press the new shortcut. Giving a shortcut another command has moves it, and that command shows the change. Only changed commands are kept, in keymap.json. This build still runs its own fixed keys (⌘O, ⌃G, ⌘,).")
                .whitespace_normal()
                .mt(px(10.0))
                .text_size(px(11.5))
                .text_color(rgb(pal::FAINT.get())),
        )
}

// ----- Log Formats ----------------------------------------------------------

fn formats_page(w: Ws) -> View {
    view()
        .child(
            view().flex_row().child(spacer()).mb(px(8.0)).child(
                view()
                    .h(px(28.0))
                    .px(px(12.0))
                    .rounded(px(5.0))
                    .justify_center()
                    .bg(rgb(pal::ACCENT.get()))
                    .cursor_pointer()
                    .test_id("format-new")
                    .on_press(move || crate::log_format_ui::new_format(w))
                    .child(ui("+ New Log Format").text_color(rgb(pal::BG.get())).font_weight(FontWeight(500))),
            ),
        )
        .child(dynamic(move || {
            w.fmt.lib.get();
            let spaces = w.loaded();
            let mut list = view().test_id("formats-list");
            for f in formats::library() {
                let users = crate::log_format_ui::users(&spaces, &f.id);
                let files: usize = users.iter().map(|u| u.1).sum();
                let (tag, tag_c, tag_bg) = match users.first() {
                    Some((name, _)) => (format!("used by {name}"), pal::OK_TEXT.get(), pal::OK_SOFT.get()),
                    None if formats::is_built_in(&f.id) => ("built-in".to_string(), pal::MUTED.get(), pal::CHROME.get()),
                    None => ("yours".to_string(), pal::MUTED.get(), pal::CHROME.get()),
                };
                let used = match files {
                    0 => "not used now".to_string(),
                    1 => "1 file open".to_string(),
                    n => format!("{n} files open"),
                };
                let globs = if f.globs.is_empty() { "no file names".to_string() } else { f.globs.join(", ") };
                let name = f.name.clone();
                list = list.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .py(px(12.0))
                        .border_t(px(1.0))
                        .border_color(rgb(pal::LINE_SOFT.get()))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(ui(f.name.clone()).text_size(px(13.0)).font_weight(FontWeight(500)))
                                        .child(view().px(px(6.0)).py(px(1.0)).rounded(px(4.0)).bg(rgb(tag_bg)).child(ui(tag).text_size(px(11.0)).text_color(rgb(tag_c)))),
                                )
                                .child(mono(f.template.clone()).truncate().mt(px(3.0)).text_size(px(11.5)).text_color(rgb(pal::HINT.get())))
                                .child(ui(format!("Applies to {globs} · {used}")).mt(px(2.0)).text_size(px(11.5)).text_color(rgb(pal::FAINT.get()))),
                        )
                        .child(
                            view()
                                .h(px(26.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .justify_center()
                                .border_1()
                                .border_color(rgb(pal::ACCENT_BORDER.get()))
                                .cursor_pointer()
                                .test_id(&format!("format-edit-{}", f.id))
                                .on_press(move || crate::log_format_ui::open(w, &name))
                                .child(ui("Edit…").text_color(rgb(pal::ACCENT.get()))),
                        ),
                );
            }
            list
        }))
}

