//! The view bar: Search, which takes all the room Go to time leaves, then Go to time.

use crate::file::{fmt_clock, GoTo};
use crate::kit::*;
use crate::state::*;
use nsh_core::element::input;
use nsh_core::prelude::*;
use crate::search::{Bad, Compiled};
use std::rc::Rc;
use std::sync::Arc;

/// Go to time's width: room for `2026-12-08 10:42:07`.
const GO_TO_W: f32 = 186.0;
/// The least Search gets, before Go to time gives way.
const SEARCH_MIN_W: f32 = 350.0;
/// The Search History list's width.
const HISTORY_W: f32 = 420.0;

/// A field's box: `FIELD_INSET` on both ends, so the leading icon's slot and
/// the last button sit the same distance from the border.
fn field() -> View {
    view()
        .relative()
        .h(px(size::FIELD_H))
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .px(px(size::FIELD_INSET))
        .rounded(px(radius::LG))
        .border_1()
        .bg(rgb(pal::BG.get()))
}

/// The leading icon of a field, in a `BTN_SM` slot like the buttons at its
/// other end. The icon sits `ICON_BEARING` left of the slot's middle, so its
/// stroke (not its box) is as far from the border as the last button's glyph
/// or the key cap is at the other end.
fn lead_slot(icon: nsh_core::element::Svg) -> View {
    view()
        .w(px(size::BTN_SM))
        .h(px(size::BTN_SM))
        .flex_none()
        .flex_row()
        .items_center()
        .pl(px((size::BTN_SM - size::ICON) / 2.0 - size::ICON_BEARING))
        .child(icon)
}

/// A button inside a field.
/// Shift+Enter as the running platform writes it: `⇧Enter` on macOS,
/// `Shift+Enter` on Windows and Linux.
fn shift_enter() -> String {
    crate::palette_ui::mods_label(&[crate::palette_ui::Mod::Shift], crate::picker::Platform::current()) + "Enter"
}

fn field_btn() -> View {
    view()
        .w(px(size::BTN_SM))
        .h(px(size::BTN_SM))
        .flex_none()
        .rounded(px(radius::MD))
        .items_center()
        .justify_center()
        .cursor_pointer()
}

/// The dark tooltip of a field.
fn tip_box(tip: impl IntoReactive<SharedString>) -> View {
    view()
        .px(px(sp::MD))
        .py(px(sp::XS))
        .rounded(px(radius::MD))
        .bg(rgb(pal::FG.get()))
        .child(
            ui(tip)
                .text_size(px(font::SM))
                .text_color(rgb(pal::BG.get())),
        )
}

/// Go to time, right of Search: jumps to the first line at or after a moment, never narrows.
pub fn go_to_field(w: Ws) -> View {
    let Ws { gt_q, gt_field, .. } = w;
    // Enter, or ↵: Go to Time's Command with what was typed (one way to go there).
    let go_to_time = move || {
        let cx = crate::cmd_ctx::Ctx::shown(w).with_args(serde_json::json!({ "time": gt_q.get_untracked() }));
        let _ = crate::palette_ui::go_to_time(&cx);
    };
    let gt_read = move || w.gt_read();
    let gt_target = move || w.gt_target();
    // Red while the text is no time, or a time outside the file; blue while it is one.
    let wrong = move || {
        let (g, span) = gt_read();
        match g {
            GoTo::Bad => true,
            GoTo::At(t) => span.is_some_and(|(a, b)| t < a || t > b),
            GoTo::Empty => false,
        }
    };
    let has = move || !gt_q.get().trim().is_empty();
    let tip = move || {
        let (g, span) = gt_read();
        let spans = span
            .map(|(a, b)| format!("{} – {}", fmt_clock(a), fmt_clock(b)))
            .unwrap_or_else(|| "no times".to_string());
        SharedString::from(match g {
            GoTo::Empty => format!("Go to time  {} — the first line at or after it. 10:42, 10:42:07, 2026-12-08 10:42, -15m", crate::palette_ui::key_label("ctrl+g")),
            GoTo::Bad => "Not a time: try 10:42, 10:42:07, 2026-12-08 10:42 or -15m".to_string(),
            GoTo::At(t) if gt_target().is_some() => format!("Enter goes to the first line at or after {}", fmt_clock(t)),
            GoTo::At(_) => format!("Outside this view: it spans {spans}"),
        })
    };
    // For the "↵" button below, as memos: the button is not made again on each keystroke
    // (`has` flips once) nor on each Live batch (`gt_target` reads the counts).
    let typed = computed(has);
    let ok = computed(move || gt_target().is_some());
    field()
        .w(px(GO_TO_W))
        .flex_none()
        .border_color(move || {
            rgb(if wrong() {
                pal::ERROR_EDGE.get()
            } else if has() {
                pal::ACCENT_RING.get()
            } else {
                pal::LINE.get()
            })
        })
        .test_id("go-to-time")
        .tooltip(tip_box(tip))
        .child(lead_slot(icon(ic::CLOCK, size::ICON).text_color(
            move || {
                rgb(if wrong() {
                    pal::ERROR.get()
                } else if has() {
                    pal::ACCENT.get()
                } else {
                    pal::MUTED.get()
                })
            },
        )))
        .child(
            input()
                .flex_1()
                .min_w(px(0.0))
                .font_family(crate::kit::mono_family())
                .text_size(px(font::MD))
                .placeholder("Go to time")
                .label("Go to time")
                .value(gt_q)
                .on_change(move |s: &str| gt_q.set(s.to_string()))
                .on_submit(move |_: &str| go_to_time())
                .element_ref(&gt_field)
                .test_id("go-to-time-input"),
        )
        .child(dynamic(move || {
            if typed.get() {
                let ok = ok.get();
                field_btn()
                    .hover_bg()
                    .opacity(if ok { 1.0 } else { 0.6 })
                    .label("Go to time")
                    .test_id("go-to-time-go")
                    .on_press(move || go_to_time())
                    .child(ui("↵").text_size(px(font::MD)).text_color(rgb(if ok {
                        pal::ACCENT.get()
                    } else {
                        pal::ERROR.get()
                    })))
            } else {
                // A `BTN_SM`-high slot, the key cap in its middle: its edge as far
                // from the border as the clock's stroke at the other end.
                view()
                    .h(px(size::BTN_SM))
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .px(px((size::BTN_SM - size::ICON) / 2.0))
                    .child(
                        view()
                            .px(px(sp::XS))
                            .rounded(px(radius::SM))
                            .border_1()
                            .border_color(rgb(pal::LINE.get()))
                            .child(
                                mono(crate::palette_ui::key_label("ctrl+g"))
                                    .text_size(px(font::XS))
                                    .text_color(rgb(pal::FAINT.get())),
                            ),
                    )
            }
        }))
}
/// The text size of a Search-like field (its input and the backdrop under it).
pub(crate) const FIELD_TEXT: f32 = font::LG;

/// What a Search-like field binds to: Search's signals or Focus Find's. The
/// look is one (`query_field`); only what it reads and what its buttons do
/// differ.
pub(crate) struct QueryField {
    /// The field's text, its Regex switch, and why the text is no valid search.
    pub text: Signal<String>,
    pub regex: Signal<bool>,
    pub error: Signal<Option<Bad>>,
    /// The search in use, read tracked: it colors the Phrases while it was
    /// compiled from the very text in the field.
    pub compiled: Rc<dyn Fn() -> Option<Arc<Compiled>>>,
    /// The tooltip: the error's message while the text is wrong.
    pub tip: Rc<dyn Fn() -> SharedString>,
    /// What the arrows do (`true`: the next one).
    pub step: Rc<dyn Fn(bool)>,
    pub prev_label: String,
    pub next_label: String,
    pub prev_id: &'static str,
    pub next_id: &'static str,
    pub regex_label: &'static str,
    pub regex_id: &'static str,
    /// Optional determinate loading progress (`Some(0..=100)`) drawn as a bottom bar.
    pub loading: Signal<Option<u8>>,
    pub loading_id: &'static str,
}

/// A button of a field that steps to the previous or the next one.
fn arrow_btn(glyph: &'static str, label: String, id: &'static str, step: Rc<dyn Fn(bool)>, forward: bool) -> View {
    field_btn()
        .hover_bg()
        .label(label)
        .test_id(id)
        .on_press(move || step(forward))
        .child(ui(glyph).text_color(rgb(pal::MUTED.get())))
}

/// The `.*` button of a field: the whole text is one regex while it is on.
fn regex_btn(regex: Signal<bool>, label: &'static str, id: &'static str) -> View {
    field_btn()
        .bg(move || {
            if regex.get() {
                rgb(pal::ACCENT_SOFT.get())
            } else {
                rgba(0)
            }
        })
        .label(label)
        .test_id(id)
        .on_press(move || regex.set(!regex.get()))
        .child(mono(".*").font_weight(weight::semibold()).text_color(move || {
            rgb(if regex.get() {
                pal::ACCENT.get()
            } else {
                pal::MUTED.get()
            })
        }))
}

/// The look of Search, for Search and for Focus Find alike: the field's box
/// (red edge while the text is wrong, the accent ring while Regex is on), the
/// search icon, `input` with each Phrase on its color under it and the wrong
/// part underlined, the error as the tooltip, then `count` (if any), ↑ ↓,
/// `history` (the clock) and Regex. The caller sizes the field, names it
/// (`element_ref`, `test_id`) and adds its History list.
pub(crate) fn query_field(q: QueryField, input: impl IntoElement, count: Option<Text>, history: View) -> View {
    let QueryField { text: query, regex, error, compiled, tip, step, prev_label, next_label, prev_id, next_id, regex_label, regex_id, loading, loading_id } = q;
    let bad = move || error.with(|e| e.is_some());
    // The text again, under the input: each Phrase on its color, the wrong part underlined.
    let backdrop = dynamic(move || {
        let q = query.get();
        // The search compiled from this text (the install of the field sets
        // it in the same effect run): reused, never compiled again here.
        let compiled = compiled();
        let segs = crate::search::field_segments(&q, regex.get(), error.get().as_ref(), compiled.as_deref());
        let mut t = mono("").text_size(px(FIELD_TEXT)).text_color(rgba(0));
        for (r, bg, ud) in segs {
            let mut s = text(SharedString::from(q[r].to_string()));
            if let Some(c) = bg {
                s = s.bg(rgb(c)).rounded(px(sp::XXS));
            }
            if ud {
                s = s
                    .underline()
                    .text_decoration_wavy()
                    .text_decoration_color(rgb(pal::ERROR.get()))
                    .test_id("search-wrong");
            }
            t = t.child(s);
        }
        view()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .justify_center()
            .pointer_events(PointerEvents::None)
            .child(t)
    });
    let mut f = field()
        .border_color(move || {
            rgb(if bad() {
                pal::ERROR_EDGE.get()
            } else if regex.get() {
                pal::ACCENT_RING.get()
            } else {
                pal::LINE.get()
            })
        })
        .tooltip(tip_box(move || tip()))
        .child(lead_slot(icon(ic::SEARCH, size::ICON).text_color(
            move || {
                rgb(if bad() {
                    pal::ERROR.get()
                } else {
                    pal::MUTED.get()
                })
            },
        )))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .h_full()
                .relative()
                .justify_center()
                .child(backdrop)
                .child(input),
        );
    if let Some(count) = count {
        f = f.child(count);
    }
    // The buttons at the end, close together as one group.
    f.child(
        view()
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::XXS))
            .child(arrow_btn("↑", prev_label, prev_id, step.clone(), false))
            .child(arrow_btn("↓", next_label, next_id, step, true))
            .child(history)
            .child(regex_btn(regex, regex_label, regex_id)),
    )
    .child(dynamic(move || {
        let Some(pct) = loading.get() else {
            return view().absolute().pointer_events(PointerEvents::None);
        };
        let fill = f32::from(pct.clamp(8, 100)) / 100.0;
        view()
            .absolute()
            .left(px(radius::SM))
            .right(px(radius::SM))
            .bottom(px(0.0))
            .h(px(sp::XXS))
            .rounded(px(radius::XS))
            .bg(rgb(pal::LINE_SOFT.get()))
            .pointer_events(PointerEvents::None)
            .test_id(loading_id)
            .child(
                view()
                    .h_full()
                    .w(percentage(fill))
                    .rounded(px(radius::XS))
                    .bg(rgb(pal::ACCENT.get())),
            )
    }))
}

/// Search, left of Go to time: a Search Expression (or one regex with `.*`), each
/// Phrase on its color; red with a wavy underline while it is wrong, the
/// Matches of the last valid Search staying. ↑↓, Enter and ⇧Enter move between
/// the Matches. The clock before `.*` opens its Search History.
pub fn search_field(w: Ws) -> View {
    use crate::history::{self, Which};
    let Ws {
        regex,
        query,
        search,
        ..
    } = w;
    let me = element_ref();
    let bad = move || search.error.with(|e| e.is_some());
    let step: Rc<dyn Fn(bool)> = Rc::new(move |forward: bool| {
        let _ = crate::search::step(&crate::cmd_ctx::Ctx::shown(w), forward);
    });
    let tip = move || {
        let shift_enter = shift_enter();
        SharedString::from(match search.error.get() {
            Some(b) => b.message,
            None if regex.get() => format!("Search — one regex over the whole line. ↑↓ or Enter / {shift_enter} for the next / previous match"),
            None => format!("Search — && and || combine, ( ) group, \"quotes\" keep a phrase. ↑↓ or Enter / {shift_enter} for the next / previous match"),
        })
    };
    let on_enter = step.clone();
    let field_input = input()
        .font_family(crate::kit::mono_family())
        .text_size(px(FIELD_TEXT))
        .placeholder(move || {
            if regex.get() {
                "Regex — e.g. timeout|refused".to_string()
            } else {
                "Search — use && and || to combine".to_string()
            }
        })
        .label("Search")
        .value(query)
        .on_change(move |s: &str| query.set(s.to_string()))
        // Enter goes to the next Match and the field keeps the focus, for the next Enter.
        .submit_behavior(nsh_core::SubmitBehavior::Submit)
        // Enter (and the focus leaving) writes the Search History entry.
        .on_submit(move |_: &str| {
            on_enter(true);
            history::note(w, Which::Search);
        })
        .on_focus(move || search.focused.set(true))
        .on_blur(move || {
            search.focused.set(false);
            history::note(w, Which::Search);
        })
        .element_ref(&search.field)
        .test_id("search");
    let count = mono(move || SharedString::from(crate::search::position(w).unwrap_or_default()))
        .text_size(px(font::SM))
        .text_color(move || {
            rgb(if bad() {
                pal::GHOST.get()
            } else {
                pal::MUTED.get()
            })
        })
        .test_id("search-count");
    let q = QueryField {
        text: query,
        regex,
        error: search.error,
        compiled: Rc::new(move || search.found.with(|m| m.compiled.clone())),
        tip: Rc::new(tip),
        step,
        prev_label: format!("Previous match  {}", shift_enter()),
        next_label: "Next match  Enter".to_string(),
        prev_id: "search-prev",
        next_id: "search-next",
        regex_label: "Regex",
        regex_id: "regex",
        loading: search.progress,
        loading_id: "search-loading",
    };
    query_field(q, field_input, Some(count), history::button(w, Which::Search))
        .flex_1()
        .min_w(px(SEARCH_MIN_W))
        .element_ref(&me)
        .test_id("search-field")
        .child(history::list(w, Which::Search, me, HISTORY_W))
}

/// No `gap` between the parts: each brings its own `sp::LG` on its left. The
/// live buttons' holder keeps its room on a tab that is not live (empty), so
/// Search and Go to time do not move on a tab switch (ticket 15).
pub fn view_bar(w: Ws) -> View {
    view()
        .h(px(size::BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .px(px(sp::LG))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("viewbar")
        .child(search_field(w))
        .child(go_to_field(w).ml(px(sp::LG)))
        .child(crate::live::ui::top_buttons(w))
}
