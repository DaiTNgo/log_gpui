# `bottom_no_shift` fails: `id:bm-card-1` matches 5 views

Status: resolved
Found: 2026-12-14, while running the related tests of the `fewer-views-per-row` change (not caused by it).

## Problem

`cargo test --test bottom_no_shift` panicked at `tests/bottom_no_shift.rs`, in the `bx` helper:

```
called `Result::unwrap()` on an `Err` value: "`id:bm-card-1` matches 5 views"
```

It failed the same way with the `fewer-views-per-row` changes stashed (HEAD b86cc40 plus the `made_by` build fix), so it was already failing.

## Cause

Since `687abe9` ("virtualize Bookmarks and Terminal"), a Bookmark card is drawn as one view per row of the list (`bookmarks::item_view`, `Part::{Head, Gone, Above, Line, Gap, Below, End}`), and its doc comment says "Every row of a card is `bm-card-{k}`" (the card's right click and drag go on every row). The test's `bx(app, "bm-card-1")` asks the engine for one view with that id; with a card of a head, three lines and an end it is five.

## Fix applied (in the working tree, not committed)

`tests/bottom_no_shift.rs`: a `first_bx` helper that takes the first view with the id by top edge (the card's head), used for the three `bm-card-1` comparisons ("the card holds still" when "+ Add lines" goes on and off). The test passes (`cargo test --test bottom_no_shift`, 1 passed). No source file changed.

## To do

- [ ] Review and commit the test change (`crates/log_nsh/tests/bottom_no_shift.rs`).
- [x] Decide whether the test id is right (closed 2026-12-15 by the user: the fix is enough, no `-head` id for now): every row of a card sharing `bm-card-{k}` is deliberate for the right-click and drag (see the doc comment), but a test that wants "the card" must pick the head. If other tests need the card as a whole, a `bm-card-{k}-head` id on the `Part::Head` row (or a wrapper) would say it without a helper in each test. Only `tests/bottom_no_shift.rs` and `tests/bookmarks.rs` (which counts with `shows`, so it is not affected) use `bm-card-*` today.

## Comments

- 2026-12-15: closed at the user's request. The fix is the `first_bx` helper in `crates/log_nsh/tests/bottom_no_shift.rs`; it is in the working tree and not committed yet, so the "Review and commit" box above stays open until it is.
