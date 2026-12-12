//! The tab bar: ← → go back and forward through the tabs shown, the tabs of
//! Log Spaces and File Views (`Ws::tabs`: a Log Space and each of its files
//! shown alone have tabs of their own) then one per page, and + (Open
//! Files…, ⌘O) at the end. ✕ closes a tab; its Log Space stays in the sidebar.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

/// A tab shown, for ← and →.
#[derive(Clone, PartialEq, Debug)]
pub enum Spot {
    /// A Log Space's tab, or (`Some(file)`) a File View's.
    Tab(u64, Option<usize>),
    Page(Page),
}

/// The tabs shown, oldest first, and where ← → stand in it.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct History {
    pub spots: Vec<Spot>,
    pub at: usize,
}

impl History {
    /// A tab shown by a press: what was ahead of `at` is dropped.
    pub fn visit(&mut self, s: Spot) {
        if self.spots.get(self.at) == Some(&s) {
            return;
        }
        if !self.spots.is_empty() {
            self.spots.truncate(self.at + 1);
        }
        self.spots.push(s);
        self.at = self.spots.len() - 1;
    }

    /// The next place back (or forward) whose tab is still open; moves there.
    pub fn step(&mut self, back: bool, open: impl Fn(&Spot) -> bool) -> Option<Spot> {
        let mut i = self.at;
        loop {
            i = if back { i.checked_sub(1)? } else { i + 1 };
            let s = self.spots.get(i)?;
            if open(s) {
                self.at = i;
                return Some(s.clone());
            }
        }
    }

    pub fn can(&self, back: bool, open: impl Fn(&Spot) -> bool) -> bool {
        self.clone().step(back, open).is_some()
    }
}

fn is_open(w: Ws, s: &Spot) -> bool {
    match s {
        Spot::Tab(id, part) => w.tabs.with(|v| v.iter().any(|t| t.space == *id && t.part == *part)),
        Spot::Page(p) => w.pages.with(|v| v.contains(p)),
    }
}

fn go(w: Ws, hist: Signal<History>, moving: Signal<bool>, back: bool) {
    let mut h = hist.get_untracked();
    let Some(s) = h.step(back, |s| is_open(w, s)) else { return };
    hist.set(h);
    moving.set(true);
    match s {
        Spot::Tab(id, part) => {
            if w.file.with_untracked(|f| f.as_ref().map(|f| (f.id, f.part))) == Some((id, part)) {
                w.page.set(None);
            } else if let Some(i) = w.tabs.with_untracked(|v| v.iter().position(|t| t.space == id && t.part == part)) {
                w.activate_tab(i);
            }
        }
        Spot::Page(p) => w.show_page(p),
    }
    moving.set(false);
}

pub fn tab_bar(w: Ws) -> View {
    let Ws { spaces, tabs, file, status, .. } = w;
    let hist = signal(History::default());
    let moving = signal(false);
    // Every tab shown joins the history, unless ← or → showed it.
    effect(move || {
        let spot = match w.page.get() {
            Some(p) => Some(Spot::Page(p)),
            None => file.with(|f| f.as_ref().map(|f| Spot::Tab(f.id, f.part))),
        };
        if let Some(s) = spot {
            if !moving.get_untracked() {
                hist.update(|h| h.visit(s));
            }
        }
    });
    let arrow = move |back: bool| {
        let can = move || {
            // Read the tabs open, so the arrow updates when one closes.
            tabs.with(|_| ());
            w.pages.with(|_| ());
            hist.with(|h| h.can(back, |s| is_open(w, s)))
        };
        view()
            .w(px(24.0))
            .h(px(22.0))
            .rounded(px(4.0))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER)))
            .label(if back { "Go back" } else { "Go forward" })
            .test_id(if back { "tab-back" } else { "tab-forward" })
            .on_press(move || go(w, hist, moving, back))
            .child(ui(if back { "←" } else { "→" }).text_color(move || rgb(if can() { pal::MUTED } else { pal::GHOST })))
    };
    view()
        .h(px(32.0))
        .flex_none()
        .flex_row()
        .items_stretch()
        .bg(rgb(pal::CHROME))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE))
        .test_id("tabbar")
        // ← → only once a tab is open: the start page has nowhere to go.
        .child(when(move || !tabs.with(|v| v.is_empty()) || !w.pages.with(|v| v.is_empty()), move || {
            view()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .px(px(6.0))
                .border_r(px(1.0))
                .border_color(rgb(pal::LINE))
                .child(arrow(true))
                .child(arrow(false))
        }))
        // The tabs of Log Spaces and File Views; × closes one (its Log Space stays).
        .child(dynamic(move || {
            // A tab is current only while no page shows over it.
            let shown = if w.page.with(|p| p.is_some()) { None } else { file.with(|f| f.as_ref().map(|f| (f.id, f.part))) };
            let mut row = view().flex_row().items_stretch().overflow_hidden();
            for (i, t) in tabs.get().into_iter().enumerate() {
                let (id, part) = (t.space, t.part);
                let on = shown == Some((id, part));
                // A File View's tab is its file's name.
                let name = spaces
                    .with(|v| {
                        v.iter().find(|e| e.id == id).map(|e| match part {
                            None => e.name.clone(),
                            Some(p) => e.loaded.as_ref().and_then(|sp| sp.files.get(p).map(|f| f.name.clone())).or_else(|| e.names.get(p).cloned()).unwrap_or_default(),
                        })
                    })
                    .unwrap_or_default();
                let key = match part {
                    None => id.to_string(),
                    Some(p) => format!("{id}-{p}"),
                };
                row = row.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .pl(px(12.0))
                        .pr(px(8.0))
                        .cursor_pointer()
                        .bg(rgb(if on { pal::BG } else { pal::CHROME }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .test_id(&format!("tab-{key}"))
                        .on_press(move || {
                            // Back from a page to the tab it covered: keep its line and scroll.
                            if w.file.with(|f| f.as_ref().map(|f| (f.id, f.part))) == Some((id, part)) {
                                w.page.set(None);
                            } else {
                                w.activate_tab(i);
                            }
                        })
                        .child(match part {
                            None => dot(if on { pal::ACCENT } else { pal::GHOST }, 7.0),
                            Some(_) => view().flex_none().child(icon(ic::FILE, 11.0).text_color(rgb(if on { pal::ACCENT } else { pal::GHOST }))),
                        })
                        .child(ui(name).max_w(px(180.0)).truncate().text_color(rgb(if on { pal::FG } else { pal::MUTED })))
                        .child(
                            view()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(4.0))
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(rgb(pal::HOVER)))
                                .label("Close Tab")
                                .test_id(&format!("close-tab-{key}"))
                                .on_press(move || w.close_tab(i))
                                .child(icon(ic::CLOSE, 8.0).text_color(rgb(pal::FAINT))),
                        ),
                );
            }
            // Then one tab per open page (Settings, a Log Format, a Device).
            let current = w.page.get();
            for p in w.pages.get() {
                let on = current.as_ref() == Some(&p);
                let (show, close) = (p.clone(), p.clone());
                row = row.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .pl(px(12.0))
                        .pr(px(8.0))
                        .cursor_pointer()
                        .bg(rgb(if on { pal::BG } else { pal::CHROME }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .test_id(&format!("tab-{}", p.test_id()))
                        .on_press(move || w.show_page(show.clone()))
                        .child(ui(p.label()).max_w(px(180.0)).truncate().text_color(rgb(if on { pal::FG } else { pal::MUTED })))
                        .child(
                            view()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(4.0))
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(rgb(pal::HOVER)))
                                .label("Close")
                                .test_id(&format!("close-tab-{}", p.test_id()))
                                .on_press(move || w.close_page(&close))
                                .child(icon(ic::CLOSE, 8.0).text_color(rgb(pal::FAINT))),
                        ),
                );
            }
            let msg = status.get();
            if !msg.is_empty() && msg != "No Log Space" {
                row = row.child(view().flex_row().items_center().px(px(12.0)).child(ui(msg).text_color(rgb(pal::FAINT))));
            }
            row
        }))
        .child(spacer())
        .child(
            view()
                .flex_row()
                .items_center()
                .px(px(6.0))
                .border_l(px(1.0))
                .border_color(rgb(pal::LINE))
                .child(
                    view()
                        .w(px(24.0))
                        .h(px(22.0))
                        .rounded(px(4.0))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(pal::HOVER)))
                        .label("Open Files…  ⌘O — one file is one Log Space; several at once make one Log Space with a row per file")
                        .test_id("tab-open-files")
                        .on_press(move || w.open_picker())
                        .child(icon(ic::PLUS, 11.0).text_color(rgb(pal::MUTED))),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward_skip_closed_tabs() {
        let mut h = History::default();
        for i in 1..=3 {
            h.visit(Spot::Tab(i, None));
        }
        let open = |s: &Spot| *s != Spot::Tab(2, None);
        assert_eq!(h.step(true, open), Some(Spot::Tab(1, None)));
        assert_eq!(h.step(true, open), None);
        assert_eq!(h.step(false, open), Some(Spot::Tab(3, None)));
        // A new tab shown after going back drops what was ahead.
        h.step(true, |_| true);
        h.visit(Spot::Page(Page::Settings));
        assert_eq!(h.spots, vec![Spot::Tab(1, None), Spot::Tab(2, None), Spot::Page(Page::Settings)]);
    }
}
