# 05: One grid frame and one set of row memos for both lists

Status: resolved

**What to build:** The Main View (`lib.rs` log view + `grid::grid`) and the Focus Tab (`focus_pane::focus_tab` + `line_list`) build the same frame around their rows, and the same per-row memos, twice. Pull both out so each list says only what differs.

## Duplicated (code, 2026-12-15)

**The frame** (`lib.rs` ~L253-308 vs `focus_pane::focus_tab`): a horizontal `scroll()` with `.scrollbar(false)`, `on_layout` writing its width, a view `content_width(w)` wide with `min_w(100%)`, the Column Header as a `computed((view_cols, cols_hidden))` + `dynamic`, a box holding the list and `grid::col_rules(w, rows × row_h)`, then `grid::bar(.., Horizontal, ..)`. Only ids, the row count and the list differ. The Main View adds the overview ruler + vertical bar beside it (see 04).

**Per-row memos** in the list's item closure, built the same way in both:

| Memo | Main View (`grid::grid`) | Focus Tab (`line_list`) |
|---|---|---|
| current line | `selected == Some(at)` | `selected == line` |
| in a Bookmark | `marks.kept.with(.. in_bookmark(at))` | `in_bookmark(line)` (tracked another way) |
| Highlight Rule paint | `fh.paints … p.color(b.key, at)` | same, with `line` |
| Search to paint | `SameSearch(search.found.compiled)` | same, gated by `search_highlight(w)` |
| layout | `computed(view_cols)` | same |
| "no build yet" guard | `build.get().is_none()` → empty row | same |

**Row ground:** the `match paint { Some(c) if !current => row_ground(c) + hover }` block is the same in both.

## Shape (suggestion)

- `grid::frame(w, FrameIds, rows_len, list) -> View` for the sideways scroll + header + rules + bar.
- `grid::RowMemos::new(w, line: impl Fn() -> Option<usize>)` giving `current`, `kept`, `paint`; the Main View passes `Some(at.index())`, the Focus Tab its `shown[at]`.
- `grid::with_ground(row, paint, current)` for the Highlight Rule background.

Keep apart on purpose: the row caches (`grid::Cache` reads aligned blocks of all rows; `focus_pane::LinesRead` reads sparse listed lines, see its doc comment), Breaks and Time Gaps (Main View only), the press handler (the Main View sets only `selected`; the Focus Tab also scrolls the view and marks `from_pane`).

## Acceptance

- [x] The frame is built by one function, called from `lib.rs` and `focus_pane.rs`
- [x] The per-row memos and the row ground come from `grid`, not written in `focus_pane.rs`
- [x] The Focus Tab's Bookmark tracking uses the same memo as the Main View (no `untracked` + side read)
- [x] Test ids (`hscroll`, `fp-hscroll`, `columns`, `fp-columns`, `hbar`, `fp-hbar`, `col-rules`) unchanged
- [x] Row draw cost unchanged (`row-draw-cost` probes)

## Answer

`grid::frame`, `ListMemos`, `RowMemos` and `with_ground` serve both lists (commit 185f5270); the frame also carries the Column Resize hooks (`scrolled`, `guide`, `pane`) after merging main. Tests and the running app checked by the owner 2026-12-15.
