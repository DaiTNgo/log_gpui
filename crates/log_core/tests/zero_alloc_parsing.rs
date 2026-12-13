//! The hot parsing helpers allocate nothing on ASCII input
//! (nsh-core-performance 02): level words, cell widths, case folding and
//! the usual timestamp layouts.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use log_core::model::LogLevel;
use log_core::parser::read_timestamp;
use log_core::text_metrics::text_cells;
use log_core::unicode_text::folded;

/// Counts the allocations of the current thread.
struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = ALLOCATIONS.try_with(|n| n.set(n.get() + 1));
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// How many allocations `f` makes on this thread.
fn allocations<T>(f: impl FnOnce() -> T) -> (usize, T) {
    let before = ALLOCATIONS.with(Cell::get);
    let out = f();
    (ALLOCATIONS.with(Cell::get) - before, out)
}

#[test]
fn level_words_allocate_nothing() {
    for (word, level) in [("E", LogLevel::Error), (" warning ", LogLevel::Warn), ("INFO", LogLevel::Info), ("Critical", LogLevel::Fatal), ("notalevel", LogLevel::Unknown), ("", LogLevel::Unknown)] {
        assert_eq!(allocations(|| LogLevel::from_token(word)), (0, level), "{word:?}");
    }
    assert_eq!(LogLevel::from_token("ﬀ"), LogLevel::Unknown, "not ASCII: no level word");
}

#[test]
fn ascii_cell_widths_allocate_nothing() {
    assert_eq!(allocations(|| text_cells("2026-09-05 12:34:56.789 [INFO] message\t")), (0, 39));
    assert_eq!(text_cells("日本"), 4, "wide characters still count two");
}

#[test]
fn ascii_folding_allocates_nothing_without_capitals() {
    assert_eq!(allocations(|| folded("already lower case").len()), (0, 18));
    let (n, text) = allocations(|| folded("MiXeD").into_owned());
    assert_eq!((n, text.as_str()), (1, "mixed"), "one copy for the folded text");
    assert_eq!(folded("ÉCOLE"), "école");
}

#[test]
fn usual_timestamps_allocate_nothing() {
    // Warm up the lazily built statics of the slower path first.
    let _ = read_timestamp("x");
    for text in [
        "2026-09-05 12:34:56.789",
        "2026-09-05T12:34:56.123456Z",
        "2026/09/05 12:34:56,789 +02:00",
        "20/Oct/2026:10:00:01 +0000",
        "09-05 12:34:56.789",
        "Sep  5 12:34:56",
    ] {
        let (n, t) = allocations(|| read_timestamp(text));
        assert!(t.is_some(), "{text:?} reads");
        assert_eq!(n, 0, "{text:?} allocates");
    }
}
