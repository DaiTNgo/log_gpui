//! The section index of the Device form: a column at the left of the Add Device card and of a
//! Device's Settings, listing the sections its kind shows. A click scrolls the form to one; the
//! one in view is marked. Nothing is hidden or collapsed: the index only points.
//!
//! `settings::section` registers each section it builds (by title, while `Nav::collect` runs the
//! body), so the index follows what the body really made; [`entries`] says which of them the index
//! lists for a kind, and the sections between two entries belong to the first.

use crate::device::Kind;
use crate::kit::*;
use crate::state::*;
use nsh_core::element::ElementRef;
use nsh_core::prelude::*;
use nsh_core::{AccessibilityRole, AccessibilityState};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The index column's width.
pub const INDEX_W: f32 = 140.0; // token-ok: the index column's own width
/// A section whose top lies no more than this below the top of the view is the one in view.
const SLACK: f32 = 24.0; // token-ok: a section's top margin, with room over
/// How long a click's choice holds against the scroll events its own scrolling raises.
const PIN_MS: u64 = 600; // token-ok: longer than the scroll a click makes

/// What the index lists: its label, the title of the section it scrolls to, where that one is among
/// the sections the body made.
type Entry = (&'static str, &'static str, usize);

/// The index's entries for a Device of `kind`: label and section title. The one place that says
/// which sections the index lists per kind; an entry whose section the body did not make is left out.
pub fn entries(kind: Kind) -> &'static [(&'static str, &'static str)] {
    match kind {
        Kind::Ssh => &[("Connection", "Connect with"), ("Sign in", "Sign in"), ("Route", "Route"), ("Default Logs", "Default Logs"), ("Variables", "Variables"), ("Tags", "Tags"), ("Agents", "Agents")],
        Kind::Telnet => &[("Connection", "Connect with"), ("Log command", "Log command"), ("Default Logs", "Default Logs"), ("Variables", "Variables"), ("Tags", "Tags"), ("Agents", "Agents")],
        Kind::Serial => &[("Connection", "Connect with"), ("Default Logs", "Default Logs"), ("Variables", "Variables"), ("Tags", "Tags"), ("Agents", "Agents")],
        Kind::Browser => &[("Connection", "Connect with"), ("Browser", "Browser program"), ("Tags", "Tags"), ("Agents", "Agents")],
        Kind::Adb => &[("Connection", "Connect with"), ("Logcat", "Logcat"), ("Default Logs", "Default Logs"), ("Variables", "Variables"), ("Tags", "Tags"), ("Agents", "Agents")],
    }
}

struct Anchor {
    title: String,
    /// Its frame's top in the body, `f32::MAX` until laid out.
    top: f32,
}

struct Inner {
    scroller: ElementRef,
    /// How far the body starts below the top of the scroll's content (the host's padding).
    inset: f32,
    anchors: RefCell<Vec<Anchor>>,
    at: Cell<f32>,
    /// The scroll view's height and its content's, from their layout: the end of the body is where
    /// its last sections cannot reach the top.
    view_h: Cell<f32>,
    content_h: Cell<f32>,
    /// Until when a click's choice holds (on the engine's clock, which a test moves by hand).
    pinned_until: Cell<Option<nsh_core::time::Instant>>,
    /// The section in view: its place among `anchors`.
    current: Signal<usize>,
    /// Counts the bodies made: the index is made again after each.
    built: Signal<u32>,
}

/// One form's index state: its scroll, its sections and the one in view. Made by the host (the
/// dialog's card, a Device's Settings), given to `settings::sections` and to [`Nav::index`].
#[derive(Clone)]
pub struct Nav(Rc<Inner>);

thread_local! {
    static COLLECTING: RefCell<Option<Nav>> = RefCell::new(None);
}

/// Registers the section `title` built as `v` with the body being made, if one is.
pub fn anchor(title: &str, v: View) -> View {
    let Some(nav) = COLLECTING.with(|c| c.borrow().clone()) else { return v };
    let i = nav.0.anchors.borrow().len();
    nav.0.anchors.borrow_mut().push(Anchor { title: title.to_string(), top: f32::MAX });
    v.on_layout(move |b: &Bounds<Points>| nav.laid(i, b.origin.y.0))
}

impl Nav {
    /// A form whose body starts `inset` below the top of its scroll's content.
    pub fn new(inset: f32) -> Nav {
        Nav(Rc::new(Inner { scroller: element_ref(), inset, anchors: RefCell::new(Vec::new()), at: Cell::new(0.0), view_h: Cell::new(0.0), content_h: Cell::new(0.0), pinned_until: Cell::new(None), current: signal(0), built: signal(0) }))
    }

    /// The scroll view the host puts the body in.
    pub fn scroller(&self) -> ElementRef {
        self.0.scroller
    }

    /// The host's scroll view moved.
    pub fn scrolled(&self, e: &ScrollEvent) {
        self.0.at.set(e.offset.y.0);
        self.refresh();
    }

    /// The scroll view's height changed.
    pub fn viewport(&self, height: f32) {
        self.0.view_h.set(height);
        self.refresh();
    }

    /// The scroll view's content's height changed.
    pub fn content(&self, height: f32) {
        self.0.content_h.set(height);
        self.refresh();
    }

    /// Runs `build` (a body) with its sections registered here.
    pub fn collect<R>(&self, build: impl FnOnce() -> R) -> R {
        self.0.anchors.borrow_mut().clear();
        let before = COLLECTING.with(|c| c.replace(Some(self.clone())));
        let made = build();
        COLLECTING.with(|c| *c.borrow_mut() = before);
        self.0.built.update(|n| *n += 1);
        made
    }

    fn laid(&self, i: usize, top: f32) {
        if let Some(a) = self.0.anchors.borrow_mut().get_mut(i) {
            a.top = top;
        }
        self.refresh();
    }

    /// The section in view: the last whose top is at or above the top of the view; at the end of the
    /// body, the last section.
    fn refresh(&self) {
        if self.0.pinned_until.get().is_some_and(|until| nsh_core::time::now() < until) {
            return;
        }
        let edge = self.0.at.get() + SLACK;
        let anchors = self.0.anchors.borrow();
        let (at, room) = (self.0.at.get(), self.0.content_h.get() - self.0.view_h.get());
        let at_end = at > 1.0 && room > 0.0 && room - at <= 1.0;
        let seen = if at_end { anchors.len().saturating_sub(1) } else { anchors.iter().rposition(|a| self.0.inset + a.top <= edge).unwrap_or(0) };
        drop(anchors);
        if self.0.current.get_untracked() != seen {
            self.0.current.set(seen);
        }
    }

    /// Scrolls the body to the section `title` and marks it. The scroll the click raises does not
    /// move the mark off it (a section at the end cannot reach the top).
    pub fn go(&self, title: &str) {
        let found = self.0.anchors.borrow().iter().enumerate().find(|(_, a)| a.title == title).map(|(i, a)| (i, a.top));
        let Some((i, top)) = found else { return };
        if top == f32::MAX {
            return;
        }
        self.0.pinned_until.set(nsh_core::time::now().checked_add(Duration::from_millis(PIN_MS)));
        self.0.current.set(i);
        // The first section goes to the very top: what is above it (Settings' Save and Revert) shows.
        let y = if i == 0 { 0.0 } else { (self.0.inset + top).max(0.0) };
        self.0.scroller.scroll_to(nsh_core::geometry::point(Points(0.0), Points(y)), false);
    }

    fn listed(&self, kind: Kind) -> Vec<Entry> {
        let anchors = self.0.anchors.borrow();
        entries(kind).iter().filter_map(|&(label, title)| anchors.iter().position(|a| a.title == title).map(|i| (label, title, i))).collect()
    }

    /// The entry of `listed` that holds the section in view: the last one at or before it.
    fn marked(&self, listed: &[Entry]) -> Option<usize> {
        let at = self.0.current.get();
        listed.iter().rposition(|e| e.2 <= at).or((!listed.is_empty()).then_some(0))
    }

    /// The column: an entry per section the kind of `name`'s draft shows, made again with the body.
    /// Its entries' test ids are `add-dialog-index-<label>` in the dialog and `set-index-<label>` on a
    /// Device's Settings (lower case, dashes for spaces); the marked one says `selected`.
    pub fn index(&self, w: Ws, name: &str) -> View {
        let prefix = if name == super::settings::ADDING { "add-dialog-index" } else { "set-index" };
        let (nav, n) = (self.clone(), name.to_string());
        let kind = computed(move || super::settings::draft(w, &n).map(|d| d.kind));
        view()
            .flex_none()
            .w(px(INDEX_W))
            .px(px(sp::MD))
            .py(px(sp::LG))
            .border_r(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .test_id(prefix)
            .child(dynamic(move || {
                let _ = nav.0.built.get();
                let Some(kind) = kind.get() else { return view() };
                let listed = Rc::new(nav.listed(kind));
                let mut col = view().gap(px(sp::XXS)).role(AccessibilityRole::Tablist).label("Sections");
                for pos in 0..listed.len() {
                    col = col.child(item(&nav, &listed, pos, prefix));
                }
                col
            }))
    }
}

/// The entry `pos` of `listed`: its label, marked while it holds the section in view.
fn item(nav: &Nav, listed: &Rc<Vec<Entry>>, pos: usize, prefix: &str) -> View {
    let (label, title, _) = listed[pos];
    let on: Rc<dyn Fn() -> bool> = {
        let (nav, listed) = (nav.clone(), listed.clone());
        Rc::new(move || nav.marked(&listed) == Some(pos))
    };
    let (on_row, on_state, on_text) = (on.clone(), on.clone(), on);
    let go = nav.clone();
    list_row_on(move || on_row())
        .rounded(px(radius::MD))
        .role(AccessibilityRole::Tab)
        .label(label)
        .accessibility_state(move || AccessibilityState { selected: on_state(), ..AccessibilityState::default() })
        .test_id(&format!("{prefix}-{}", label.to_lowercase().replace(' ', "-")))
        .on_press(move || go.go(title))
        .child(ui(label).text_size(px(font::MD)).text_color(move || rgb(if on_text() { pal::ACCENT.get() } else { pal::MUTED.get() })))
}
