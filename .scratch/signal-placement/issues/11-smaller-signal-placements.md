# 11: Smaller placements, low severity

**Status:** ready-for-agent (do any one on its own; none blocks the others)

**Blocked by:** None

Each is a plain tree patched in place unless said otherwise: cost and flicker, not lost state.

| Where | What | Fix |
|---|---|---|
| `settings.rs:158` | The outer `dynamic` reads `s.q` (every keystroke), so while already searching each key rebuilds the scroll, title, body and diagnostics block, then the `rows` `dynamic` (`:261`). The scroll offset resets. The search input is in `nav`, so focus is safe. | `let searching = computed(|| !q.trim().is_empty())` in the outer one |
| `settings.rs:654` | Keymap list: reads `keymap`, `keys_q`, `only_changed`, `recording`. Starting or stopping a recording remakes 100+ command rows, the pressed one included. | a leaf binding per row for its editing state |
| `settings.rs:751` | Formats list reads `w.loaded()` (`w.spaces`, every batch) while that page is open. | `computed` of the users per format |
| `theme_ui.rs:218` | The whole theme list is rebuilt per arrow key (`sel`) and per preview (`generation`). | a leaf `bg` binding on `sel` |
| `bottom/dnd.rs:224`, `:258` | During a ⋮⋮ drag, `drop_hint` runs on every pointer move and calls `target_at` about 7 times. | `computed(drag.map(kind))`, `computed(target)` (`Target` is `PartialEq`) |
| `log_format_ui.rs:817`, `:590`, `:781` | Fields table, preview and "Used by" run per template keystroke and per batch; `sample()` does `File::open` and reads 20 lines **on the UI thread** every run. | `computed` of the files the format reads; cache the sample lines per path |
| `picker_ui.rs:337`, `:715`, `:1374` | With the picker open, a batch remakes the foot and the Into row; with `pk.into` set it also remakes the Name panel body (the `pk-name-*` inputs; the code's own comment says a rebuild loses the caret). | `computed(local_into)`; `local_into_opts` should not read `w.spaces.get()` unconditionally |
| `palette_ui.rs:760`, `:729` | With the palette open on a Live tab, the ranked list and count are recomputed per batch (`shows_live` reads `w.file` and `live.info`). | a `computed` bool for `shows_live`, like `has_terminal` |
| `live/picker.rs:755`, `:813`, `:847` | `device_chips` and `into_row` rebuild per keystroke in the picker field (`typed_parts` reads `pk.q`). | `computed` of the typed Device name |
| `view_bar.rs:144` | The Go-to "↵" button reads `gt_q` (keystroke) and `stats` (every batch) through `gt_target()`. | compute `ok` in a memo |
| `focus_pane.rs:358` | Find's `Listed` contains `seq`, which `list_lines` bumps every batch, so `same_lines` is false and a typed Find rescans each batch. CPU only. | leave `seq` out of the comparison |
| `devices/tab.rs:244` | The "Connection lost" banner text is built once (the `when` body is `untracked`), so `retries` and `lost_at` do not update while it shows. A correctness gap. | leaf bindings for those two |

## Done when

- [ ] Whichever rows are taken have a test or a count of runs, and only the related tests run.
