//! The Compare picker ("Compare…"): a card over the window that chooses the
//! two sides. Each side is a Log Space (the one open, for both, at first),
//! a Start Keyword (the right one follows the left until it is edited) and
//! the Run chosen in the list that keyword makes, each with its start time,
//! length, lines and an ERROR mark. Without a choice, the right side is the
//! latest Run with an ERROR and the left the latest without one. The keyword
//! used is kept with the Log Space and filled in next time.

use super::build::{self, RunRow};
use crate::filter_hl::Latest;
use crate::kit::*;
use crate::picker_ui::{DIALOG_RADIUS, DIALOG_TOP, DIALOG_W};
use crate::saved::{CompareSide, CompareSpec, StartKeyword};
use crate::state::*;
use log_core::compare::{RunInfo, default_left, default_right};
use nsh_core::element::{input, list};
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// How tall a side's list of Runs is.
const RUNS_H: f32 = 240.0; // token-ok: the card's own list height
/// How long the first field waits before it takes the focus (the card must be built).
const FOCUS_MS: u64 = 30; // token-ok: the card is built by then

/// What one side's list of Runs is.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Runs {
    /// No Start Keyword yet.
    #[default]
    Idle,
    /// The Log Space is read, or its Runs are cut.
    Reading,
    /// Why they cannot be (a regex that does not compile, a Log Space that cannot be read).
    Bad(String),
    /// No line contains the keyword.
    Empty(String),
    List(Arc<Vec<RunRow>>),
}

/// One side of the card.
#[derive(Clone, Copy)]
pub struct SideState {
    pub space: Signal<u64>,
    pub keyword: Signal<String>,
    pub regex: Signal<bool>,
    pub runs: Signal<Runs>,
    /// The Run chosen (its place in the list).
    pub chosen: Signal<Option<usize>>,
    /// The Run was chosen by hand: the defaults leave it.
    pub touched: Signal<bool>,
    work: Latest,
    field: ElementRef,
    list: ElementRef,
}

impl SideState {
    fn new() -> Self {
        SideState {
            space: signal(0),
            keyword: signal(String::new()),
            regex: signal(false),
            runs: signal(Runs::Idle),
            chosen: signal(None),
            touched: signal(false),
            work: Latest::new(),
            field: element_ref(),
            list: element_ref(),
        }
    }
}

/// The card: open or not, and its two sides.
#[derive(Clone, Copy)]
pub struct Picker {
    pub open: Signal<bool>,
    pub left: SideState,
    pub right: SideState,
    /// The right keyword is the left one, as typed, until it is edited.
    pub follow: Signal<bool>,
}

impl Picker {
    pub fn new() -> Self {
        Picker { open: signal(false), left: SideState::new(), right: SideState::new(), follow: signal(true) }
    }
}

impl Default for Picker {
    fn default() -> Self {
        Self::new()
    }
}

/// The Start Keyword kept for the Log Space `id`.
fn remembered(w: Ws, id: u64) -> Option<StartKeyword> {
    w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).and_then(|e| e.compare_start.clone()))
}

/// Opens the card with `space` (None: the Log Space of the tab shown, else the first) on both sides.
pub fn open(w: Ws, space: Option<u64>) {
    let Some(id) = space.or_else(|| w.view_key().map(|k| k.0)).or_else(|| w.spaces.with_untracked(|v| v.first().map(|e| e.id))) else {
        w.say("Open a log first: Compare sets two Runs of a Log Space side by side".to_string());
        return;
    };
    let p = w.cmp.picker;
    w.close_picker();
    crate::palette_ui::close(w);
    let k = remembered(w, id).unwrap_or_default();
    for s in [p.left, p.right] {
        s.space.set(id);
        s.keyword.set(k.text.clone());
        s.regex.set(k.regex);
        s.chosen.set(None);
        s.touched.set(false);
        s.runs.set(Runs::Idle);
    }
    p.follow.set(true);
    p.open.set(true);
    let f = p.left.field;
    w.root.run(|| set_timeout(std::time::Duration::from_millis(FOCUS_MS), move || f.focus()));
}

fn close(w: Ws) {
    w.cmp.picker.open.set(false);
}

/// The Runs of a side are cut again whenever its Log Space or keyword changes
/// (off the UI thread, like Search), and the defaults are chosen. Called once.
pub fn install(w: Ws) {
    let p = w.cmp.picker;
    for side in [p.left, p.right] {
        effect(move || {
            if !p.open.get() {
                side.work.stop();
                return;
            }
            let (space, text, regex) = (side.space.get(), side.keyword.get(), side.regex.get());
            untracked(|| read_runs(w, side, space, StartKeyword { text, regex }));
        });
    }
    // The defaults: the right is the latest Run with an ERROR, the left the latest without one.
    effect(move || {
        let (l, r) = (p.left.runs.get(), p.right.runs.get());
        let (lt, rt) = (p.left.touched.get(), p.right.touched.get());
        untracked(|| {
            let infos = |s: &Runs| match s {
                Runs::List(v) => Some(v.iter().map(|x| x.info.clone()).collect::<Vec<RunInfo>>()),
                _ => None,
            };
            let (li, ri) = (infos(&l), infos(&r));
            if !rt {
                let at = ri.as_deref().and_then(default_right);
                p.right.chosen.set(at);
                if let Some(i) = at {
                    p.right.list.scroll_to_index(i as u32, percentage(0.5), px(0.0), false);
                }
            }
            if !lt {
                // The same list on both sides: the left leaves the right's Run alone.
                let same = p.left.space.get_untracked() == p.right.space.get_untracked() && p.left.keyword.get_untracked() == p.right.keyword.get_untracked() && p.left.regex.get_untracked() == p.right.regex.get_untracked();
                let avoid = if same { p.right.chosen.get_untracked() } else { None };
                let at = li.as_deref().and_then(|v| default_left(v, avoid));
                p.left.chosen.set(at);
                if let Some(i) = at {
                    p.left.list.scroll_to_index(i as u32, percentage(0.5), px(0.0), false);
                }
            }
        });
    });
}

/// Cuts the Log Space `space` into Runs at `kw` for `side`.
fn read_runs(w: Ws, side: SideState, space: u64, kw: StartKeyword) {
    let flag = side.work.start();
    if kw.text.trim().is_empty() {
        side.runs.set(Runs::Idle);
        return;
    }
    if let Err(bad) = build::compile(&kw) {
        side.runs.set(Runs::Bad(bad.message));
        return;
    }
    side.runs.set(Runs::Reading);
    super::with_space(w, space, move |w, sp| {
        if flag.load(Ordering::Relaxed) {
            return;
        }
        let sp = match sp {
            Ok(sp) => sp,
            Err(e) => return side.runs.set(Runs::Bad(e)),
        };
        w.root.run(|| {
            spawn(async move {
                let (f, k) = (flag.clone(), kw.clone());
                let done = blocking(move || build::compile(&k).ok().flatten().and_then(|c| build::list_runs(&sp, &c, &f))).await;
                if flag.load(Ordering::Relaxed) {
                    return;
                }
                match done {
                    Ok(Some(rows)) if rows.is_empty() => side.runs.set(Runs::Empty(kw.text)),
                    Ok(Some(rows)) => side.runs.set(Runs::List(Arc::new(rows))),
                    _ => side.runs.set(Runs::Bad("The Log Space could not be read".to_string())),
                }
            });
        });
    });
}

// ----- the card's own actions ---------------------------------------------------------------

fn choose_space(w: Ws, is_left: bool, id: u64) {
    let p = w.cmp.picker;
    let (side, other) = if is_left { (p.left, p.right) } else { (p.right, p.left) };
    side.space.set(id);
    side.touched.set(false);
    if let Some(k) = remembered(w, id) {
        side.keyword.set(k.text.clone());
        side.regex.set(k.regex);
        if is_left && p.follow.get_untracked() {
            other.keyword.set(k.text);
            other.regex.set(k.regex);
            other.touched.set(false);
        } else if !is_left {
            p.follow.set(other.keyword.get_untracked() == side.keyword.get_untracked() && other.regex.get_untracked() == side.regex.get_untracked());
        }
    }
}

fn type_keyword(w: Ws, is_left: bool, text: String) {
    let p = w.cmp.picker;
    let (side, other) = if is_left { (p.left, p.right) } else { (p.right, p.left) };
    side.keyword.set(text.clone());
    side.touched.set(false);
    if is_left && p.follow.get_untracked() {
        other.keyword.set(text);
        other.touched.set(false);
    } else if !is_left {
        p.follow.set(false);
    }
}

fn flip_regex(w: Ws, is_left: bool) {
    let p = w.cmp.picker;
    let (side, other) = if is_left { (p.left, p.right) } else { (p.right, p.left) };
    let on = !side.regex.get_untracked();
    side.regex.set(on);
    side.touched.set(false);
    if is_left && p.follow.get_untracked() {
        other.regex.set(on);
        other.touched.set(false);
    } else if !is_left {
        p.follow.set(false);
    }
}

/// Whether Open can run: both sides have a Run chosen in a list that is there.
fn ready(p: Picker) -> bool {
    let ok = |s: SideState| matches!(s.runs.get(), Runs::List(_)) && s.chosen.get().is_some();
    ok(p.left) && ok(p.right)
}

/// Open: the keywords are kept with their Log Spaces, and the Compare tab opens.
fn commit(w: Ws) {
    let p = w.cmp.picker;
    let (Some(l), Some(r)) = (p.left.chosen.get_untracked(), p.right.chosen.get_untracked()) else { return };
    let side = |s: SideState, run: usize| CompareSide {
        space: s.space.get_untracked(),
        keyword: StartKeyword { text: s.keyword.get_untracked(), regex: s.regex.get_untracked() },
        run,
    };
    let spec = CompareSpec { id: super::next_id(w), left: side(p.left, l), right: side(p.right, r) };
    for s in [&spec.left, &spec.right] {
        w.spaces.update(|v| {
            if let Some(e) = v.iter_mut().find(|e| e.id == s.space) {
                e.compare_start = Some(s.keyword.clone());
            }
        });
    }
    close(w);
    super::open(w, spec);
}

// ----- the card ------------------------------------------------------------------------------

/// The card's layer, mounted beside the other dialogs'.
pub fn overlay(w: Ws) -> impl IntoElement {
    let p = w.cmp.picker;
    when(move || p.open.get(), move || {
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| close(w));
        on_key_with("mod+enter", always, move |_| {
            if ready(p) {
                commit(w)
            }
        });
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(DIALOG_TOP))
            .test_id("compare-overlay")
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(pal::BACKDROP_STRONG.get())).test_id("compare-backdrop").on_press(move || close(w)))
            .child(card(w))
    })
}

fn card(w: Ws) -> View {
    let p = w.cmp.picker;
    view()
        .w(px(DIALOG_W))
        .rounded(px(DIALOG_RADIUS))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .overflow_hidden()
        .test_id("compare-card")
        .on_press(|| {})
        .child(
            view()
                .flex_none()
                .px(px(sp::SECTION))
                .py(px(sp::LG))
                .border_b(px(1.0))
                .border_color(rgb(pal::LINE.get()))
                .child(ui("Compare Runs").text_size(px(font::TITLE)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
                .child(ui("A Run is the stretch of a log from a line that contains the Start Keyword to the next one.").text_size(px(font::MD)).text_color(rgb(pal::MUTED.get()))),
        )
        .child(
            view()
                .flex_row()
                .gap(px(sp::XL))
                .px(px(sp::SECTION))
                .py(px(sp::LG))
                .child(side_view(w, true))
                .child(side_view(w, false)),
        )
        .child(
            view()
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .px(px(sp::SECTION))
                .py(px(sp::LG))
                .border_t(px(1.0))
                .border_color(rgb(pal::LINE.get()))
                .child(spacer())
                .child(action_btn_state("Cancel", "compare-cancel", false, true, move || close(w)))
                .child(dynamic(move || action_btn_state("Compare", "compare-open", true, ready(p), move || commit(w)).into_element())),
        )
}

/// One side: its Log Space, keyword, regex switch and list of Runs.
fn side_view(w: Ws, is_left: bool) -> View {
    let p = w.cmp.picker;
    let side = if is_left { p.left } else { p.right };
    let tag = if is_left { "left" } else { "right" };
    let title = if is_left { "Left" } else { "Right" };
    let rows = computed(move || match side.runs.get() {
        Runs::List(v) => v,
        _ => Arc::new(Vec::new()),
    });
    let runs_list = list(move || rows.with(|v| v.len()), move |at| {
        let i = at.index();
        let row = computed(move || rows.with(|v| v.get(i).cloned()));
        view().child(dynamic(move || match row.get() {
            Some(r) => run_row(side, i, &r, tag).into_element(),
            None => view().into_element(),
        }))
    })
    .estimated_item_size(px(size::ROW_H))
    .element_ref(&side.list)
    // With no Run to list it says why.
    .empty(dynamic(move || note(&side.runs.get(), tag).into_element()))
    .flex_1()
    .min_h(px(0.0));
    view()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(sp::MD))
        .test_id(&format!("compare-{tag}"))
        .child(ui(title).text_size(px(font::SM)).font_weight(font::weight::semibold()).text_color(rgb(pal::MUTED.get())))
        .child(dynamic(move || {
            let current = side.space.get();
            let mut chips = view().flex_row().flex_wrap().gap(px(sp::XS));
            for e in w.spaces.get() {
                let id = e.id;
                chips = chips.child(soft_toggle(e.name.clone(), format!("compare-{tag}-space-{id}"), move || side.space.get() == id, move || choose_space(w, is_left, id)));
            }
            let _ = current;
            chips.into_element()
        }))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                .child(
                    field_box_on(|| false).flex_1().min_w(px(0.0)).child(
                        input()
                            .flex_1()
                            .min_w(px(0.0))
                            .font_family(SANS)
                            .text_size(px(font::MD))
                            .label(format!("{title} Start Keyword"))
                            .placeholder("Start Keyword")
                            .value(side.keyword)
                            .on_change(move |s: &str| type_keyword(w, is_left, s.to_string()))
                            .element_ref(&side.field)
                            .test_id(&format!("compare-{tag}-keyword")),
                    ),
                )
                .child(soft_toggle("Regex", format!("compare-{tag}-regex"), move || side.regex.get(), move || flip_regex(w, is_left))),
        )
        .child(
            view()
                .h(px(RUNS_H))
                .flex_none()
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .overflow_hidden()
                .child(runs_list),
        )
}

/// What a side says when it has no list.
fn note(r: &Runs, tag: &str) -> View {
    let (text, bad) = match r {
        Runs::Idle => ("Type a Start Keyword: a Run starts at each line that contains it".to_string(), false),
        Runs::Reading => ("Reading…".to_string(), false),
        Runs::Bad(e) => (e.clone(), true),
        Runs::Empty(k) => (format!("No line contains \"{k}\""), true),
        Runs::List(_) => (String::new(), false),
    };
    view()
        .p(px(sp::LG))
        .child(ui(text).whitespace_normal().text_size(px(font::MD)).text_color(rgb(if bad { pal::ERROR.get() } else { pal::FAINT.get() })).test_id(&format!("compare-{tag}-note")))
}

/// One Run of a list: its place, start time, length, lines and ERROR mark.
fn run_row(side: SideState, i: usize, r: &RunRow, tag: &str) -> View {
    let duration = r.info.duration.map(|s| crate::duration_fmt::format_duration((s * 1000.0).round() as i64, true));
    let mut row = list_row_on(move || side.chosen.get() == Some(i))
        .test_id(&format!("compare-{tag}-run-{}", i + 1))
        .on_press(move || {
            side.chosen.set(Some(i));
            side.touched.set(true);
        })
        .child(mono(format!("#{}", i + 1)).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
        .child(mono(if r.start_text.is_empty() { "no time".to_string() } else { r.start_text.clone() }).text_size(px(font::SM)).text_color(rgb(pal::FG.get())));
    if let Some(d) = duration {
        row = row.child(ui(d).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())));
    }
    row = row.child(ui(plural(r.info.lines(), "line")).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())));
    if r.info.has_error {
        row = row.child(chip("ERROR", pal::ERROR.get(), pal::ERROR_SOFT.get()));
    }
    row
}
