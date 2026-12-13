# 02: Heights that must agree come from one token

**What to build:** Several heights are written again in each part that needs them. When one copy changes, parts stop lining up (the ruler against the Column Header, the dock footers against the status bar, the drop places against the status bar).

**Blocked by:** 01

**Status:** resolved

Copies found:

- Title bar 34: `title.rs:30`, `lib.rs:320` (the window's own title bar height), `devices/files.rs:159`
- Small bar 28 (status bar and the bars in line with it): `status_bar.rs:35`, `:78`, `right_dock.rs:89`, `:302`, `left_dock.rs:348`, `commands/dock.rs:438`, `devices/dock.rs:79`, `devices/tab.rs:284`, `:434`, `devices/files.rs:88`, and `bottom/dnd.rs:18` (`STATUS_H`, used for hit geometry)
- Column Header 26: the header at `grid.rs:475` and the band over the ruler at `lib.rs:243`
- List row 26: `left_dock.rs:41` (`ROW`), `right_dock.rs:754` (`RULE_ROW`), and 30 more `.h(px(26.0))` in 15 files
- Bottom View: `bottom/view.rs:156-157` (`ROW_H` 36, `TAB_H` 29), `:481` (`GAP` 6)
- Text metrics tied to a font size by hand: `grid.rs:559` (`CHAR_W` 7.3 for the 12 pt mono), `grid.rs:88` (7.2 per header cell), `inspector.rs:68` (`INDENT = 2.0 * 12.5 * 0.6`)

- [ ] Each height above is one token in `kit::size`; every copy reads it
- [ ] `CHAR_W`, the header cell width and the Inspector's indent are worked out from the font token they depend on (or sit beside it in `kit` with the reason), so changing the mono size cannot leave column widths behind
- [ ] The local constants (`ROW`, `RULE_ROW`, `STATUS_H`) are gone or are aliases of the token

## Comments

2026-12-13, agent: Done in 05–10: every copy listed reads `kit::size` / `kit::font` (STATUS_H, ROW, RULE_ROW, ROW_H/TAB_H/GAP, CHAR_W, header cell, INDENT).
