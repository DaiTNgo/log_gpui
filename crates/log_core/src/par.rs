//! Scans over every row of a log, split across the cores of rayon's global
//! thread pool. A log of a million lines takes tens of milliseconds to scan
//! on one core, which is felt on every keystroke; small logs are scanned in
//! place.

use rayon::prelude::*;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};

/// Configures rayon's global pool once so scans leave CPU headroom for UI work.
pub fn init_pool() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get().saturating_sub(1).max(1));
        let _ = rayon::ThreadPoolBuilder::new().num_threads(threads).build_global();
    });
}

/// Below this many rows a scan is not worth the threads.
const MIN_PARALLEL: usize = 20_000;

/// Rows per task: one part per thread of the pool, never under a quarter of
/// `MIN_PARALLEL`.
fn chunk_len(len: usize) -> usize {
    len.div_ceil(rayon::current_num_threads().max(1)).max(MIN_PARALLEL / 4)
}

/// `rows` in parts of `chunk_len` rows, in order.
fn parts(rows: Range<usize>) -> impl IndexedParallelIterator<Item = Range<usize>> {
    let chunk = chunk_len(rows.len());
    let end = rows.end;
    rows.into_par_iter().step_by(chunk).map(move |start| start..(start + chunk).min(end))
}

/// `f(row)` for every row in `0..len`, in order.
#[cfg(test)]
pub(crate) fn map_rows<T: Send>(len: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    if len < MIN_PARALLEL {
        return (0..len).map(f).collect();
    }
    (0..len).into_par_iter().with_min_len(chunk_len(len)).map(&f).collect()
}

/// The items of `items` for which `keep` holds, in order.
#[cfg(test)]
fn filter<T: Copy + Send + Sync>(items: &[T], keep: impl Fn(T) -> bool + Sync) -> Vec<T> {
    if items.len() < MIN_PARALLEL {
        return items.iter().copied().filter(|&i| keep(i)).collect();
    }
    let parts: Vec<Vec<T>> = items
        .par_chunks(chunk_len(items.len()))
        .map(|part| part.iter().copied().filter(|&i| keep(i)).collect())
        .collect();
    parts.concat()
}

/// How many of `items` `keep` holds for.
#[cfg(test)]
fn count<T: Copy + Send + Sync>(items: &[T], keep: impl Fn(T) -> bool + Sync) -> usize {
    if items.len() < MIN_PARALLEL {
        return items.iter().filter(|&&i| keep(i)).count();
    }
    items.par_chunks(chunk_len(items.len())).map(|part| part.iter().filter(|&&i| keep(i)).count()).sum()
}

/// The rows of `rows` satisfying `keep`, ascending, with no list of the rows
/// to start from.
pub fn filter_range(rows: Range<usize>, keep: impl Fn(usize) -> bool + Sync) -> Vec<usize> {
    if rows.len() < MIN_PARALLEL {
        return rows.filter(|&i| keep(i)).collect();
    }
    let parts: Vec<Vec<usize>> = parts(rows).map(|part| part.filter(|&i| keep(i)).collect()).collect();
    parts.concat()
}

/// Rows per part of a cancellable scan: small enough that rayon's idle
/// threads steal parts from busy ones (a part of a stack trace or of rows
/// read from disk costs far more than the others), and that a cancelled
/// scan stops within one part per thread.
pub const PART_ROWS: usize = 4096;

/// `part(range)` for each part of [`PART_ROWS`] rows of `rows`, in order,
/// the parts spread over rayon's pool (in place below `MIN_PARALLEL`
/// rows). Gives up with `None` soon after `cancel` is set: it is looked at
/// before each part. A part walks its rows in order, so it can carry what
/// it learnt of one row to the next (a Continuation Line's Parent Line).
pub fn map_parts<T: Send>(
    rows: Range<usize>,
    cancel: &AtomicBool,
    part: impl Fn(Range<usize>) -> T + Sync,
) -> Option<Vec<T>> {
    let end = rows.end;
    let one = |start: usize| -> Option<T> {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        Some(part(start..(start + PART_ROWS).min(end)))
    };
    if rows.len() < MIN_PARALLEL {
        return rows.step_by(PART_ROWS).map(one).collect();
    }
    // A part that saw `cancel` gives `None`, which stops the collect.
    rows.into_par_iter().step_by(PART_ROWS).with_max_len(1).map(one).collect()
}

/// The rows of `rows` satisfying `keep`, ascending, or `None` when `cancel`
/// was set before the end. `keep` is given a [`map_parts`] part at a time.
pub fn filter_parts(
    rows: Range<usize>,
    cancel: &AtomicBool,
    keep: impl Fn(Range<usize>, &mut Vec<usize>) + Sync,
) -> Option<Vec<usize>> {
    let parts = map_parts(rows, cancel, |part| {
        let mut out = Vec::new();
        keep(part, &mut out);
        out
    })?;
    Some(parts.concat())
}

/// How many rows a cancellable scan looks at between two looks at its flag.
#[cfg(test)]
const CANCEL_CHECK_ROWS: usize = 4096;

#[cfg(test)]
fn filter_part<T: Copy>(part: &[T], keep: &(impl Fn(T) -> bool + Sync), cancel: &AtomicBool) -> Option<Vec<T>> {
    let mut out = Vec::new();
    for block in part.chunks(CANCEL_CHECK_ROWS) {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        out.extend(block.iter().copied().filter(|&i| keep(i)));
    }
    Some(out)
}

/// Like `filter`, but gives up with `None` soon after `cancel` is set (it is
/// looked at between blocks of rows) instead of running to the end.
#[cfg(test)]
fn filter_cancellable<T: Copy + Send + Sync>(
    items: &[T],
    keep: impl Fn(T) -> bool + Sync,
    cancel: &AtomicBool,
) -> Option<Vec<T>> {
    if items.len() < MIN_PARALLEL {
        return filter_part(items, &keep, cancel);
    }
    // A part that saw `cancel` gives `None`, which stops the collect.
    let parts: Option<Vec<Vec<T>>> =
        items.par_chunks(chunk_len(items.len())).map(|part| filter_part(part, &keep, cancel)).collect();
    parts.map(|parts| parts.concat())
}

#[cfg(test)]
mod bench {
    //! Not a gate: prints what Filter and Search cost on a large log.
    //! `cargo test --release -p log_core --lib par::bench -- --ignored --nocapture`
    use crate::index::scan::{Found, ScanTexts, scan_blocks, scan_in_steps};
    use std::ops::Range;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    const ROWS: usize = 2_000_000;

    fn lines(n: usize) -> Vec<String> {
        let levels = ["INFO", "DEBUG", "WARN", "ERROR"];
        (0..n)
            .map(|i| {
                format!(
                    "2024-05-01 10:22:{:02}.{:03} {} [worker-{}] com.acme.payment.Gateway: charged user=u{} order={} took={}ms",
                    i % 60,
                    i % 1000,
                    levels[i % 4],
                    i % 16,
                    i % 997,
                    i,
                    i % 113
                )
            })
            .collect()
    }

    struct Texts(Vec<String>);

    impl ScanTexts for Texts {
        fn read(&self, block: Range<usize>, each: &mut dyn FnMut(&[&str])) -> Result<(), String> {
            let texts: Vec<&str> = self.0[block].iter().map(String::as_str).collect();
            each(&texts);
            Ok(())
        }
    }

    /// The best of `runs` timings of `f`.
    fn best<T>(runs: usize, mut f: impl FnMut() -> T) -> (Duration, T) {
        let mut out = None;
        let mut best = Duration::MAX;
        for _ in 0..runs {
            let t = Instant::now();
            let r = f();
            best = best.min(t.elapsed());
            out = Some(r);
        }
        (best, out.unwrap())
    }

    #[test]
    #[ignore]
    fn filter_and_search_probe() {
        let lines = lines(ROWS);
        let expr = crate::search_expr::parse("user=u42 || ERROR worker-7").unwrap().unwrap();
        let matcher = std::sync::Arc::new(crate::search_expr::Matcher::compile(&expr));
        let rows: Vec<usize> = (0..ROWS).collect();
        let small: Vec<usize> = (0..50_000).collect();
        let cancel = AtomicBool::new(false);
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get());

        let (t, n) = best(10, || super::filter(&rows, |r| matcher.is_match(&lines[r])).len());
        println!("Search, in memory (par::filter, {ROWS} rows):        {t:>10.2?}  [{n}]");
        let (t, n) = best(10, || super::filter_range(0..ROWS, |r| matcher.is_match(&lines[r])).len());
        println!("Search, in memory (par::filter_range, {ROWS} rows):  {t:>10.2?}  [{n}]");
        let (t, n) = best(50, || super::filter(&small, |r| matcher.is_match(&lines[r])).len());
        println!("Search, in memory (par::filter, 50,000 rows):         {t:>10.2?}  [{n}]");
        let (t, n) = best(10, || super::count(&rows, |r| lines[r].contains("ERROR")));
        println!("Count (par::count, {ROWS} rows):                     {t:>10.2?}  [{n}]");
        let (t, n) = best(10, || {
            super::filter_cancellable(&rows, |r| lines[r].contains("WARN"), &cancel).map(|v| v.len())
        });
        println!("Filter, in memory (filter_cancellable, {ROWS} rows): {t:>10.2?}  [{n:?}]");
        let (t, n) = best(10, || super::map_rows(ROWS, |r| lines[r].len() as u32).len());
        println!("map_rows ({ROWS} rows):                              {t:>10.2?}  [{n}]");

        let texts = Texts(lines);
        let (t, f): (_, Found) = best(5, || {
            let m = matcher.clone();
            let look = move |first: usize, ls: &[&str]| -> Vec<u32> {
                ls.iter().enumerate().filter(|(_, l)| m.is_match(l)).map(|(i, _)| (first + i) as u32).collect()
            };
            scan_in_steps(&texts, 0..ROWS, ROWS / 2, &look, workers, &cancel, |_| {})
        });
        println!("Search, Scan (scan_in_steps, {ROWS} rows):           {t:>10.2?}  [{}]", f.count());
        let (t, f): (_, Found) = best(5, || {
            let look = |block: &Range<usize>| -> Result<Vec<u32>, String> {
                Ok(block.clone().filter(|&r| texts.0[r].contains("WARN")).map(|r| r as u32).collect())
            };
            scan_blocks(0..ROWS, ROWS / 2, workers, &cancel, look, |_| {})
        });
        println!("Filter, Scan (scan_blocks, {ROWS} rows):             {t:>10.2?}  [{}]", f.count());

        let content: String = texts.0.iter().flat_map(|l| [l.as_str(), "\n"]).collect();
        let (t, n) = best(3, || crate::parser::text::parse_entries(&content, None, 4 << 20, |_| true).unwrap().len());
        println!("parse_entries ({} MB):                                 {t:>10.2?}  [{n}]", content.len() >> 20);
    }
}
