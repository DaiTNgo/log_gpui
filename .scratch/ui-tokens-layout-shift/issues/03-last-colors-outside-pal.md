# 03: The last colors outside `pal`

**What to build:** Colors are in good shape: every part reads `pal::X.get()`, and the hex values left in `ansi.rs` are test fixtures. Three things remain.

**Blocked by:** none

**Status:** claimed

- `filter_hl.rs:21` `RULE_COLORS`: six fixed swatches of a new Highlight Rule. They do not follow the Theme; a dark Theme only lowers their alpha (`ROW_ALPHA_DARK`). `log_core::palette` already has hues, shades and a `Tone`.
- Alpha values passed to `pal::tint` / `pal::blend` as literals (0.55, 0.4, 0.35, 0.12) and `filter_hl.rs:26-27`.
- `rgba(0)` as "no ground" in 15 places (`kit.rs:254`, `grid.rs:259`, `inspector.rs:91`, `:173`, `history.rs:303`, `focus_pane.rs:978`, `left_dock.rs:387`, `settings.rs:200`, `:334`, `:529`, `right_dock.rs:290`, `:481`, `bottom/dnd.rs:394`, `view_bar.rs:202`, `:240`): the same "soft accent when on, nothing when off" toggle written by hand each time.

Note: `file.rs:213-214` `ERROR_MARK` / `WARN_MARK` look like colors but are ids that `mark_color` maps to `pal`. No change needed; a rename away from a hex value would make that plain.

- [ ] A new Highlight Rule's swatches come from the Highlight Palette for the Theme's tone (or are tokens of the Theme)
- [ ] The tint alphas are named tokens
- [ ] One `kit` helper for "no ground" and one builder for the soft-accent toggle; the 15 places use them
