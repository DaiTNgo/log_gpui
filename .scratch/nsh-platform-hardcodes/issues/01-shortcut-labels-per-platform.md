# 01: Shortcut labels show ⌘⌥⇧ on Windows/Linux

Status: resolved (merged into main; not built or tested yet)

**Problem:** The bindings work on Windows (`mod` = Ctrl), but every label is written for macOS, so the
Cloud PC user sees `⌘K`, `⌘⌥1`, `⇧Enter` and has to translate them to Ctrl/Alt/Shift.

Where:
- `crates/log_nsh/src/palette_ui.rs:474` `key_label`: `mod`/`cmd` -> `⌘`, `alt` -> `⌥`, `shift` -> `⇧`,
  `ctrl` -> `⌃` always (used by the palette and `kit` key caps).
- `crates/log_nsh/src/settings.rs:509` `glyphs`: Keymap page, same mapping.
- Literal strings, not going through either helper:
  - `start.rs:105,111,124,125` (`⌘O`, `⌘⇧O`, `⌘K`, `⌘,`)
  - `status_bar.rs:148,150,228` (`⌘J`, `⌘⌥B`, `⌘Z`)
  - `state.rs:261-263` Panel tooltips (`⌘⌥1/2/3`)
  - `picker_ui.rs:592,1041` (`Options (⌘.)`, `⌘⇧O`)
  - `title.rs:70` (`⌘K`)
  - `view_bar.rs:194,195,337` (`⇧Enter`)

**What to build:** One helper that turns a stroke (`mod+alt+b`) into the label of the running platform:
`⌘⌥B` on macOS, `Ctrl+Alt+B` on Windows/Linux (Enter/arrows can stay as glyphs). `key_label` and
`glyphs` both go through it; the literal strings above are built from the stroke instead of typed.
Pick the platform the same way `picker::Platform::current()` does, and keep it testable
(platform as a parameter, like `config_dir_for`).

- [ ] On Windows no label in the UI shows ⌘, ⌥, ⇧ or ⌃
- [ ] macOS labels unchanged
- [ ] Unit tests for both platforms of the one helper (`palette_ui.rs:837` test updated)
- [ ] Doc comments that say `⌘X` may stay (they describe the stroke), only shown text changes

## Comments

2026-12-14 — done by a parallel agent, commit e998d91, 7d7d790, merged into main. One helper in palette_ui.rs (`stroke_label`/`shortcut_label`, platform as a parameter); `key_label` and `settings::glyphs` go through it. Widened beyond the listed lines: every shown label in log_nsh/src (marks, bottom view, right dock, devices, settings, prefs, view bar, toasts). Off macOS: `Ctrl+Alt+Shift+Key`, Enter reads `Enter`. macOS unchanged except rare keys now read `⌘Esc`/`⌘Space` instead of `⌘ESCAPE`.
Not compiled, tests not run (parallel agents: code only): checkboxes left open until a test run.
