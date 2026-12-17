//! Edit… of a Logcat in a Live Log Space (openspec adb-logcat, decision 10):
//! its buffers and its App, changed in place. The lines read so far stay;
//! a Break marks where the Logcat read again with the new values.

use crate::device::{Follow, LogcatSpec};
use crate::kit::*;
use crate::picker_ui::go_button;
use crate::saved::SourceSpec;
use crate::state::*;
use nsh_core::keymap::When;
use nsh_core::prelude::*;

const CARD_W: f32 = 520.0; // token-ok: the same width as Edit Remote File's card
const CARD_PAD: f32 = 18.0; // token-ok: the card's own padding, as Edit Remote File's
const BACKDROP_TOP: f32 = 120.0; // token-ok: card sits in the upper third, as Edit…'s

/// The Logcat being edited: its Live Log Space, its place there, its Device and what it reads.
#[derive(Clone, PartialEq, Debug)]
pub struct Editing {
    pub id: u64,
    pub ix: usize,
    pub device: String,
    pub was: LogcatSpec,
}

#[derive(Clone, Copy)]
pub struct LogcatEdit {
    pub editing: Signal<Option<Editing>>,
    pub buffers: Signal<Vec<String>>,
    pub app: Signal<String>,
    pub error: Signal<Option<String>>,
}

impl LogcatEdit {
    pub fn new() -> Self {
        LogcatEdit { editing: signal(None), buffers: signal(Vec::new()), app: signal(String::new()), error: signal(None) }
    }
}

impl Default for LogcatEdit {
    fn default() -> Self {
        Self::new()
    }
}

/// The buffers shown ticked for `spec` (none chosen: the defaults).
fn ticked(buffers: &[String]) -> Vec<String> {
    if buffers.is_empty() { crate::device::adb::DEFAULT_BUFFERS.iter().map(|s| s.to_string()).collect() } else { buffers.to_vec() }
}

/// What is typed, as a Logcat: buffers in their usual order (the defaults kept as none)
/// and the apps (`com.a, com.b`, separated by commas or spaces) as a list.
pub fn spec_of(buffers: &[String], app: &str) -> LogcatSpec {
    use crate::devices::adb_tab::BUFFERS;
    let ordered: Vec<String> = BUFFERS.iter().filter(|b| buffers.iter().any(|x| x == *b)).map(|s| s.to_string()).collect();
    let defaults = ticked(&[]);
    LogcatSpec { buffers: if ordered == defaults { Vec::new() } else { ordered }, packages: crate::device::adb::parse_packages(app) }
}

/// Edit… on the Logcat `ix` of the Live Log Space `id`.
pub fn edit(w: Ws, id: u64, ix: usize) {
    let Some((device, what)) = w.live.info.with_untracked(|m| m.get(&id).and_then(|i| i.files.get(ix).map(|f| (f.device.clone(), f.what.clone())))) else { return };
    let Follow::Logcat(was) = what else { return };
    let e = w.live.logcat_edit;
    e.buffers.set(ticked(&was.buffers));
    e.app.set(crate::device::adb::packages_text(&was.packages));
    e.error.set(None);
    e.editing.set(Some(Editing { id, ix, device, was }));
}

fn cancel(w: Ws) {
    w.live.logcat_edit.editing.set(None);
}

/// Save: the Logcat reads the new values from now on, in its place.
fn save(w: Ws) {
    let e = w.live.logcat_edit;
    let Some(ed) = e.editing.get_untracked() else { return };
    let new = spec_of(&e.buffers.get_untracked(), &e.app.get_untracked());
    if new == ed.was {
        return e.editing.set(None);
    }
    let Some(d) = w.dev.get(&ed.device) else { return e.error.set(Some(format!("No Device called {}", ed.device))) };
    let window = super::limits(w).window;
    // The Device is reached for the Replace: off the UI thread.
    w.root.run(|| {
        spawn(async move {
            let spec = new.clone();
            let r = blocking(move || crate::device::remote().logcat_replace(&d, &spec, window)).await.unwrap_or_else(|e| Err(e.to_string()));
            match r.and_then(|cmd| apply(w, &ed, new, cmd)) {
                Ok(()) => e.editing.set(None),
                Err(why) => e.error.set(Some(why)),
            }
        })
    });
}

/// The Logcat of `ed` is told `cmd` (a Replace: it reads `new` from now
/// on; the lines read stay, a Break before the new ones); its name and
/// saved source follow.
pub fn apply(w: Ws, ed: &Editing, new: LogcatSpec, cmd: log_core::live::SourceCommand) -> Result<(), String> {
    let old = Follow::Logcat(ed.was.clone());
    let what = Follow::Logcat(new.clone());
    let name = new.name(&ed.device);
    let done = super::with_space(ed.id, |ls| {
        let f = ls.files.iter_mut().find(|f| f.device == ed.device && f.what == old)?;
        f.send(cmd);
        f.what = what.clone();
        f.processes.clear();
        Some(())
    })
    .flatten();
    if done.is_none() {
        return Err(format!("The Logcat of {} is no longer in {}", ed.device, w.name_of(ed.id).unwrap_or_default()));
    }
    let spec = SourceSpec::Logcat { device: ed.device.clone(), buffers: new.buffers.clone(), packages: new.apps() };
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == ed.id) {
            match e.sources.iter().position(|s| super::is_source_of(s, &ed.device, &old)) {
                Some(k) => e.sources[k] = spec.clone(),
                None => e.sources.push(spec.clone()),
            }
        }
    });
    super::tick_space(w, ed.id, true);
    w.say(format!("{name} reads from here on; the lines before stay"));
    Ok(())
}

pub fn overlay(w: Ws) -> impl IntoElement {
    let e = w.live.logcat_edit;
    when(move || e.editing.with(|x| x.is_some()), move || {
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| cancel(w));
        let Some(ed) = e.editing.get_untracked() else { return view() };
        let ticks = dynamic(move || {
            let now = e.buffers.get();
            let mut row = view().flex_row().flex_wrap().gap(px(sp::SM)).test_id("logcat-edit-buffers");
            for b in crate::devices::adb_tab::BUFFERS {
                let on = now.iter().any(|x| x == b);
                row = row.child(
                    row_btn()
                        .gap(px(sp::XS))
                        .px(px(sp::SM))
                        .py(px(sp::XS))
                        .label(format!("Read the {b} buffer"))
                        .test_id(&format!("logcat-edit-buffer-{b}"))
                        .on_press(move || {
                            e.error.set(None);
                            e.buffers.update(|v| match v.iter().position(|x| x == b) {
                                // At least one buffer stays ticked.
                                Some(i) if v.len() > 1 => {
                                    v.remove(i);
                                }
                                Some(_) => {}
                                None => v.push(b.to_string()),
                            });
                        })
                        .child(checkbox(on, size::ICON, pal::ACCENT.get(), ic::CHECK))
                        .child(mono(b).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get()))),
                );
            }
            row
        });
        // The apps of the Device, as its tab listed them when it connected.
        let listed = w.dev.rt_with(&ed.device, |rt| match &rt.adb.apps {
            Some(Ok(v)) => v.clone(),
            _ => Vec::new(),
        });
        let app = crate::devices::adb_tab::app_field(e.app, signal(listed), "logcat-edit-app", move |_s: String| e.error.set(None));
        let was = ed.was.clone();
        let foot = dynamic(move || {
            if let Some(why) = e.error.get() {
                return view().child(ui(why).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).test_id("logcat-edit-error"));
            }
            let same = spec_of(&e.buffers.get(), &e.app.get()) == was;
            view().child(
                ui(if same { "Change the buffers or the apps to save".to_string() } else { "The lines read so far stay; a Break shows where the new Logcat starts".to_string() })
                    .text_size(px(font::MONO))
                    .text_color(rgb(if same { pal::FAINT.get() } else { pal::FG2.get() }))
                    .test_id("logcat-edit-note"),
            )
        });
        let was2 = ed.was.clone();
        let card = dialog_surface(CARD_W)
            .p(px(CARD_PAD))
            .gap(px(sp::LG))
            .test_id("logcat-edit")
            .on_press(|| {})
            .child(ui("Edit Logcat").text_size(px(font::TITLE)).font_weight(weight::semibold()).text_color(rgb(pal::FG.get())))
            .child(mono(ed.was.name(&ed.device)).truncate().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("logcat-edit-was"))
            .child(crate::picker_ui::orow("Buffers", ticks))
            .child(crate::picker_ui::orow("App", app))
            .child(foot)
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::MD))
                    .pt(px(sp::XS))
                    .child(spacer())
                    .child(crate::devices::tab::button("Cancel", "logcat-edit-cancel", false, move || cancel(w)))
                    .child(dynamic(move || {
                        let can = spec_of(&e.buffers.get(), &e.app.get()) != was2 && e.error.with(Option::is_none);
                        go_button("Save", "logcat-edit-save", can, move || save(w))
                    })),
            );
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(BACKDROP_TOP))
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(pal::BACKDROP.get())).test_id("logcat-edit-backdrop").on_press(move || cancel(w)))
            .child(card)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_kept_as_none_and_buffers_in_their_order() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(spec_of(&s(&["crash", "main", "system"]), " com.x "), LogcatSpec { buffers: Vec::new(), packages: vec!["com.x".into()] });
        assert_eq!(spec_of(&s(&["events", "main"]), "").buffers, s(&["main", "events"]));
        assert_eq!(ticked(&[]), s(&["main", "system", "crash"]));
    }

    #[test]
    fn the_apps_typed_are_a_list_and_none_is_every_app() {
        assert_eq!(spec_of(&[], "com.a, com.b  com.c,").packages, vec!["com.a", "com.b", "com.c"]);
        assert!(spec_of(&[], " , ").packages.is_empty());
        // The same list in another writing is not a change.
        assert_eq!(spec_of(&[], "com.a com.b"), spec_of(&[], "com.a,com.b"));
        assert_ne!(spec_of(&[], "com.a"), spec_of(&[], "com.a, com.b"));
    }
}
