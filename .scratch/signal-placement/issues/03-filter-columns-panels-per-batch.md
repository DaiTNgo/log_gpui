# 03: Filter and Columns panels: a Live batch remakes the column list

**Status:** ready-for-agent

**Blocked by:** None

## What happens

`right_dock.rs:339` (Filter panel column list):

```rust
dynamic(move || {
    let shown = fh.shown.get();
    let merged = w.merged();          // reads w.file: every Live batch
    … untracked(|| column_row(w, key)) …
})
```

`w.merged()` is `self.file.with(..)`, so each batch runs the body again and makes **every `column_row` again**. Each row holds a header `dynamic`, a `when(is_open)` and `expanded()`, and `expanded()` holds the "Find or add value" `input` (`ffind-*`) and a values `dynamic`. With the Filter panel open on a Live tab: the caret and focus of that field are lost every batch, and value-row hover, a press under way and header tooltips are lost too.

Same cause, smaller effect:

- `right_dock.rs:47-106` (Columns panel body) and `detected_columns` (~166): `w.merged()`, `w.fmt_fields()` (`w.file`) and `fh.columns`. `fh.columns` is written per batch by the effect at `filter_hl.rs:339` and differs whenever a count moved (`ColInfo` holds per-value row counts). `untracked(detected_columns)` makes a new region per run; each row has its own `dynamic(switch(on()))`.
- `right_dock.rs:598-615` (Highlights rules): `w.column_gone()` is read in the tracked body (`w.file`, `fmt_fields`, `fh.columns`); the edit row's `why_line` `dynamic` and its `input` (`auto_focus`) are made again.
- `right_dock.rs:411`, `:526`, `:363`, `:930` (`filter_chip`): header, values list ("most frequent first, take(6)", so rows can reorder under the pointer on Live), pick menu: plain elements, patched in place. Low.
- `filter_hl.rs:339` effect runs a blocking `columns_in_use` scan per batch even while no panel shows counts (low-medium). `filter_hl.rs:359` effect restarts a full filter run on every keystroke in a Time field, no debounce (low).

## What to build

1. `let merged = computed(move || w.merged());` (and `fields = computed(fmt_fields)`) outside the `dynamic`s; read the memos inside. The list then runs again only when the answer changes.
2. Better for the Filter list: `each(shown, key, row)` so a row that stays keeps its nodes and its `input`.
3. In `detected_columns`, key a `computed` on the ordered column names only, not on the counts; show counts in leaf bindings.
4. `column_gone`: a leaf binding (`.opacity(move || ..)`, `.label(move || ..)`) or a memo of the gone rule ids.
5. `filter_hl.rs:339`: skip or throttle the scan while no panel needs counts. `:359`: debounce the time signals.

## Done when

- [ ] A test: Live tab, Filter panel open with a column expanded and text in "Find or add value"; a batch arrives; the field is the same node with the same text and focus.
- [ ] Columns / Highlights panels keep row hover and an edit field through a batch.
- [ ] Only the related tests run (`cargo test --test filter_hl`-style: `filter_highlights`, `filter_values`, `columns`).
