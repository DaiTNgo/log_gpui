//! In-app frame driver for a REAL window (`NSH_GRID_BENCH=1`): scrolls the grid
//! once per display frame (a held Page Down at its worst, and big jumps as a
//! scrollbar drag does) and records the gaps between frames
//! (`request_animation_frame`). Prints p50/p95/p99/max per phase to stderr.
//!
//! The gap between display frames is the frame time the user sees: it equals
//! the refresh period while the app keeps up and grows when the main thread or
//! the engine thread overruns.

use crate::SharedCore;
use crate::{grid_h, row_h};
use nsh_core::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub fn enabled() -> bool {
    std::env::var_os("NSH_GRID_BENCH").is_some()
}

fn frames_per_phase() -> usize {
    std::env::var("NSH_GRID_BENCH_FRAMES").ok().and_then(|s| s.parse().ok()).unwrap_or(300)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    WaitIndex,
    Warmup,
    PageDown,
    Jump,
    PageDownTerms,
    JumpTerms,
    Hist,
    Done,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Phase::WaitIndex => "wait",
            Phase::Warmup => "warmup",
            Phase::PageDown => "pagedown",
            Phase::Jump => "jump",
            Phase::PageDownTerms => "pagedown_terms",
            Phase::JumpTerms => "jump_terms",
            Phase::Hist => "histogram_drag",
            Phase::Done => "done",
        }
    }
    fn next(self) -> Phase {
        match self {
            Phase::WaitIndex => Phase::Warmup,
            Phase::Warmup => Phase::PageDown,
            Phase::PageDown => Phase::Jump,
            Phase::Jump => Phase::PageDownTerms,
            Phase::PageDownTerms => Phase::JumpTerms,
            Phase::JumpTerms => Phase::Hist,
            Phase::Hist | Phase::Done => Phase::Done,
        }
    }
}

fn pct(xs: &mut [f64], p: f64) -> f64 {
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    xs[((p / 100.0 * (xs.len() - 1) as f64).round() as usize).min(xs.len() - 1)]
}

struct State {
    phase: Cell<Phase>,
    n_in_phase: Cell<usize>,
    last: Cell<Option<nsh_core::time::Instant>>,
    gaps: RefCell<Vec<f64>>,
    offset: Rc<Cell<f32>>,
    k: Cell<u64>,
}

pub fn start(
    list: ElementRef,
    offset: Rc<Cell<f32>>,
    core: Signal<Option<SharedCore>>,
    search: Signal<String>,
    highlight: Signal<String>,
    hover_bin: Signal<i32>,
    sel_bins: Signal<Option<(u32, u32)>>,
) {
    let st = Rc::new(State {
        phase: Cell::new(Phase::WaitIndex),
        n_in_phase: Cell::new(0),
        last: Cell::new(None),
        gaps: RefCell::new(Vec::new()),
        offset,
        k: Cell::new(0),
    });
    let frames = frames_per_phase();
    let tick: Rc<RefCell<Option<Rc<dyn Fn(nsh_core::time::Instant)>>>> = Rc::new(RefCell::new(None));
    let tick2 = tick.clone();
    let f: Rc<dyn Fn(nsh_core::time::Instant)> = Rc::new(move |at| {
        let n = core.with(|c| c.as_ref().map_or(0, |c| c.0.len())) as u64;
        let mut phase = st.phase.get();
        if phase == Phase::WaitIndex && n > 0 {
            phase = Phase::Warmup;
            st.phase.set(phase);
            st.last.set(None);
        }
        if phase != Phase::WaitIndex && phase != Phase::Done {
            if let Some(prev) = st.last.get() {
                st.gaps.borrow_mut().push(at.duration_since(prev).as_secs_f64() * 1000.0);
            }
            st.last.set(Some(at));
            let i = st.n_in_phase.get();
            st.n_in_phase.set(i + 1);
            match phase {
                Phase::Warmup | Phase::PageDown | Phase::PageDownTerms => {
                    let mut o = st.offset.get() + grid_h();
                    if o > (n as f32) * row_h() - grid_h() {
                        o = 0.0;
                    }
                    st.offset.set(o);
                    list.scroll_to_offset(px(o), false);
                }
                Phase::Hist => {
                    // a drag-select sweeping the 2000 bins back and forth: the canvas redraws
                    // (4000 ops) once per frame
                    let i = st.n_in_phase.get() as u32;
                    let x = (i * 13) % 2000;
                    hover_bin.set(x as i32);
                    sel_bins.set(Some((300.min(x), 300.max(x))));
                }
                _ => {
                    let k = st.k.get();
                    st.k.set(k + 1);
                    let o = (((k * 99991 + 12345) % n) as f32) * row_h();
                    st.offset.set(o);
                    list.scroll_to_offset(px(o), false);
                }
            }
            let limit = if phase == Phase::Warmup { 60 } else { frames };
            if i + 1 >= limit {
                let mut g = std::mem::take(&mut *st.gaps.borrow_mut());
                if phase != Phase::Warmup && !g.is_empty() {
                    let mean = g.iter().sum::<f64>() / g.len() as f64;
                    eprintln!(
                        "BENCH phase={} n={} gap_ms mean={:.2} p50={:.2} p95={:.2} p99={:.2} max={:.2}",
                        phase.name(),
                        g.len(),
                        mean,
                        pct(&mut g, 50.0),
                        pct(&mut g, 95.0),
                        pct(&mut g, 99.0),
                        pct(&mut g, 100.0)
                    );
                }
                let next = phase.next();
                if next == Phase::PageDownTerms {
                    highlight.set("took".into());
                    search.set("error".into());
                }
                st.phase.set(next);
                st.n_in_phase.set(0);
                st.last.set(None);
                if next == Phase::Done {
                    eprintln!("BENCH done");
                    if std::env::var_os("NSH_GRID_BENCH_QUIT").is_some() {
                        nsh_core::element::desktop::quit();
                    }
                    return;
                }
            }
        }
        if let Some(t) = tick2.borrow().clone() {
            // `NSH_GRID_BENCH_PERIOD_MS`: one step every N ms instead of every frame
            // (the first spike's harness did about one step per 150 ms).
            match std::env::var("NSH_GRID_BENCH_PERIOD_MS").ok().and_then(|s| s.parse::<u64>().ok()) {
                Some(ms) if ms > 0 => {
                    set_timeout(std::time::Duration::from_millis(ms), move || t(nsh_core::time::Instant::now()));
                }
                _ => {
                    request_animation_frame(move |at| t(at));
                }
            }
        }
    });
    *tick.borrow_mut() = Some(f.clone());
    request_animation_frame(move |at| f(at));
}
