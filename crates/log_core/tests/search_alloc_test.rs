//! Search evaluation allocates nothing per line: a boolean match, and span
//! collection into a buffer that has already grown. One test only, so no
//! other test allocates while the counter is read.

use log_core::search_expr::{Matcher, PhraseRange, parse};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn allocations(f: impl FnOnce()) -> usize {
    let before = ALLOCS.load(Ordering::Relaxed);
    f();
    ALLOCS.load(Ordering::Relaxed) - before
}

#[test]
fn search_evaluation_allocates_nothing_per_line() {
    let lines = [
        "2024-05-01 10:22:07.123 ERROR [worker-7] com.acme.payment.Gateway: charged user=u42 took=5ms",
        "2024-05-01 10:22:08.000 INFO  [worker-3] payment timeout for user=u42 client=Café Größe",
        "2024-05-01 10:22:09.000 WARN  [worker-1] payment REFUSED cafe\u{301} o\u{212A}",
        "no match here at all",
    ];
    let queries = ["user=u42 || ERROR worker-7", "payment && (timeout || refused)", "café || größe", "\"charged user=u42\""];
    let matchers: Vec<Matcher> = queries.iter().map(|q| Matcher::compile(&parse(q).unwrap().unwrap())).collect();

    let mut hits = 0;
    let n = allocations(|| {
        for m in &matchers {
            for l in lines {
                hits += m.is_match(l) as usize;
            }
        }
    });
    assert!(hits >= 6, "the lines do match: {hits}");
    assert_eq!(n, 0, "is_match allocated");

    let mut buf: Vec<PhraseRange> = Vec::with_capacity(64);
    let mut ranges = 0;
    let n = allocations(|| {
        for m in &matchers {
            for l in lines {
                buf.clear();
                m.find_phrase_ranges_into(l, &mut buf);
                ranges += buf.len();
            }
        }
    });
    assert!(ranges >= 6, "the lines hold ranges: {ranges}");
    assert_eq!(n, 0, "find_phrase_ranges_into allocated");
}
