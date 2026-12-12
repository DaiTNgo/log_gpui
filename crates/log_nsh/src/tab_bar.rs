//! The tab bar: ← → go back and forward through the tabs shown, one tab per
//! open Log Space then one per page, and + (Open Files…, ⌘O) at the end.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

/// A tab shown, for ← and →.
#[derive(Clone, PartialEq, Debug)]
pub enum Spot {
    Space(u64),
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
        Spot::Space(id) => w.spaces.with(|v| v.iter().any(|x| x.id == *id)),
        Spot::Page(p) => w.pages.with(|v| v.contains(p)),
    }
}

fn go(w: Ws, hist: Signal<History>, moving: Signal<bool>, back: bool) {
    let mut h = hist.get_untracked();
    let Some(s) = h.step(back, |s| is_open(w, s)) else { return };
    hist.set(h);
    moving.set(true);
    match s {
        Spot::Space(id) => {
            if w.file.with_untracked(|f| f.as_ref().map(|f| f.id)) == Some(id) {
                w.page.set(None);
            } else if let Some(sp) = w.spaces.with_untracked(|v| v.iter().find(|x| x.id == id).cloned()) {
                w.activate(Some(sp));
            }
        }
        Spot::Page(p) => w.show_page(p),
    }
    moving.set(false);
}

pub fn tab_bar(w: Ws) -> View {
    let Ws { spaces, file, status, .. } = w;
    let activate = move |sp: Option<SharedSpace>| w.activate(sp);
    let close_space = move |id: u64| w.close_space(id);
    let hist = signal(History::default());
    let moving = signal(false);
    // Every tab shown joins the history, unless ← or → showed it.
    effect(move || {
        let spot = match w.page.get() {
            Some(p) => Some(Spot::Page(p)),
            None => file.with(|f| f.as_ref().map(|f| Spot::Space(f.id))),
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
            spaces.with(|_| ());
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
        .child(when(move || !spaces.with(|v| v.is_empty()) || !w.pages.with(|v| v.is_empty()), move || {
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
        // One tab per open Log Space; × closes it.
        .child(dynamic(move || {
            // A space's tab is current only while no page shows over it.
            let shown = if w.page.with(|p| p.is_some()) { None } else { file.with(|f| f.as_ref().map(|f| f.id)) };
            let mut row = view().flex_row().items_stretch().overflow_hidden();
            for sp in spaces.get() {
                let on = shown == Some(sp.id);
                let (pick, id) = (sp.clone(), sp.id);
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
                        .test_id(&format!("tab-{id}"))
                        .on_press(move || {
                            // Back from a page to the space it covered: keep its line and scroll.
                            if w.file.with(|f| f.as_ref().map(|f| f.id)) == Some(pick.id) {
                                w.page.set(None);
                            } else {
                                activate(Some(pick.clone()));
                            }
                        })
                        .child(dot(if on { pal::ACCENT } else { pal::GHOST }, 7.0))
                        .child(ui(sp.space.name.clone()).max_w(px(180.0)).truncate().text_color(rgb(if on { pal::FG } else { pal::MUTED })))
                        .child(
                            view()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(4.0))
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(rgb(pal::HOVER)))
                                .label("Close Log Space")
                                .test_id(&format!("close-tab-{id}"))
                                .on_press(move || close_space(id))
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
            h.visit(Spot::Space(i));
        }
        let open = |s: &Spot| *s != Spot::Space(2);
        assert_eq!(h.step(true, open), Some(Spot::Space(1)));
        assert_eq!(h.step(true, open), None);
        assert_eq!(h.step(false, open), Some(Spot::Space(3)));
        // A new tab shown after going back drops what was ahead.
        h.step(true, |_| true);
        h.visit(Spot::Page(Page::Settings));
        assert_eq!(h.spots, vec![Spot::Space(1), Spot::Space(2), Spot::Page(Page::Settings)]);
    }
}
