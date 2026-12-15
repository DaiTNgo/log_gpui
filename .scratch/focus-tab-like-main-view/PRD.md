# Focus Tab looks and behaves like the Main View

Status: needs-triage

## Problem

The Focus Tab's Find bar and its lines ("canvas") do not look like the Main View's Search field and rows. Reading the code (2026-12-15) shows why: only the small building blocks are shared; the Find field and the row are each written a second time in `focus_pane.rs`, and the copies have drifted.

### What is already shared

| Piece | Main View | Focus Tab |
|---|---|---|
| Column header | `grid::column_header` | same |
| Gutter (+, selection, triangle, number) | `grid::gutter` | same, `Gutter { pane: true }` |
| Cell, MESSAGE cell, selectable cell | `grid::cell`, `message_cell`, `text_cell` | same |
| Markers / Text Highlights in a cell | `grid::cell_paint` | same |
| TIMESTAMP rule, horizontal bar, room under last row | `grid::col_rules`, `grid::bar`, `grid::hbar_room` | same |
| Highlight Rule row ground | `filter_hl::row_ground` | same |
| History button and list | `history::button`, `history::list` | same |

### What is written twice

- **Find field** — `focus_pane::find_field` / `find_bar` re-build the field instead of reusing `view_bar::search_field` (whose parts `field`, `lead_slot`, `field_btn`, `tip_box` are private to `view_bar.rs`).
- **Row** — `focus_pane::row` re-builds `grid::parsed_row` column by column.
- **Painter** — `focus_pane::painted` re-builds `search::painted_spans`, only to add a Find layer.
- **Frame and row memos** — the sideways scroll + header + rules + bar, and each row's current / Bookmark / Highlight Rule memos, are built in both `lib.rs`/`grid::grid` and `focus_pane::focus_tab`/`line_list`.
- **Search logic** — compile, pause, cancellable scan, wrap-around ↑↓ and the "N of M" count exist in `search.rs` and again in `focus_pane.rs`.

### Kept apart on purpose

- Row caches: `grid::Cache` reads aligned blocks of all rows; `focus_pane::LinesRead` reads the sparse lines a tab lists.
- Breaks and Time Gaps: Main View only.
- The Find Filter funnel and the count after the arrows: Focus Find only.
- The overview ruler: Main View only (whether the Focus Tab gets one is a product question).

## Issues

- [01](issues/01-find-field-shares-search-field.md) Find field built from the Search field's parts
- [02](issues/02-focus-row-shares-parsed-row.md) Focus row built from the Main View's row
- [03](issues/03-focus-find-phrase-colors.md) Focus Find colors each Phrase, as CONTEXT.md says
- [04](issues/04-focus-list-scroll-bar-and-look.md) Focus list: the Main View's scroll bar, and redrawn on Density / Syntax Color / Value Colors
- [05](issues/05-one-grid-frame-and-row-memos.md) One grid frame and one set of row memos for both lists
- [06](issues/06-search-and-focus-find-share-logic.md) Search and Focus Find share their logic

Order: 05 then 02 (row on top of the shared frame/memos); 01 then 03 (colors need the field backdrop); 06 any time; 04 with 05.
