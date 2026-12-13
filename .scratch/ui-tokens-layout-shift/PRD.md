# UI review: design tokens everywhere, no layout shift

Review of `crates/log_nsh` on 46c9d5d (2026-12-13). Research only: no code was changed. Asked by the owner: list the parts of the app, then check each for hard-coded values in place of design tokens and for layout shift.

## The parts of the app

| # | Part | Files |
|---|---|---|
| 1 | Title bar | `title.rs` |
| 2 | Left dock: Log Spaces, Devices, Commands | `left_dock.rs`, `devices/dock.rs`, `commands/dock.rs` |
| 3 | Tab bar | `tab_bar.rs` |
| 4 | View bar: Search, Go to time, Search History, Pause / Clear | `view_bar.rs`, `history.rs`, `live/ui.rs` |
| 5 | Main View: Column Header, rows, gutter, ruler, scroll bars, Breaks | `grid.rs`, `layers.rs`, `view_nav.rs`, `live/ui.rs` |
| 6 | Bottom View: tab row, Focus Tabs, Bookmarks, Terminal, Inspector, drag and own windows | `bottom/*`, `focus_pane.rs`, `bookmarks.rs`, `terminal.rs`, `inspector.rs` |
| 7 | Right dock: Filter, Highlights, Columns | `right_dock.rs`, `filter_hl.rs` |
| 8 | Status bar | `status_bar.rs` |
| 9 | Pages: Start, Settings, Log Format editor | `start.rs`, `settings.rs`, `log_format_ui.rs` |
| 10 | Device tab: Shell, Files dock, Device settings, its status bar | `devices/tab.rs`, `devices/files.rs`, `devices/settings.rs` |
| 11 | Command tab | `commands/tab.rs` |
| 12 | Overlays: Open picker (local and on a Device), Command Palette, theme list, sign-in, the Log Space question | `picker_ui.rs`, `live/picker.rs`, `palette_ui.rs`, `theme_ui.rs`, `live/ui.rs`, `space_ask.rs` |

`crates/log_gpui` is left out (ADR 0018).

## Design tokens: what was found

Colors are done. Every part reads `pal::X.get()`; the hex values in `ansi.rs` are test fixtures. Left over: six Highlight Rule swatches, a few alpha values, and the "no ground" toggle written by hand (ticket 03).

Lengths are not. `kit` got `sp`, `radius`, `size` and `font` in a63d845, but only the view bar was moved to them.

| Part | Literal lengths (0 and 1 not counted) | Token uses |
|---|---|---|
| Title bar | 17 | 0 |
| Tab bar | 16 | 0 |
| Left dock (three panels) | 213 | 0 |
| View bar, history, navigation | 24 | 38 |
| Main View and the app frame | 36 | 0 |
| Right dock | 190 | 0 |
| Status bar | 38 | 0 |
| Bottom View frame | 61 | 0 |
| Focus, Bookmarks, Inspector, Terminal | 197 | 0 |
| Overlays | 320 | 2 |
| Start, Settings, Log Format | 301 | 0 |
| Device and Command tabs | 360 | 0 |
| `kit` itself | 13 | 8 |
| **All** | **1,786** | **48** |

Three causes, in the order to fix them:

1. The scale lacks the most used values: text 12 (124 uses) and 11 (83), radius 4 and 6 (87), every font weight (66), row height 26 (38) and bar height 28 (33). Ticket 01.
2. Heights that must agree are copied (title bar 34 in three files, the 28 pt bar in eleven places, the Column Header's 26 in two). Ticket 02.
3. Each part builds its own bars, rows, buttons and fields from `view()`. Tickets 04, then 05 to 10 per part, and 11 to keep it so.

## Layout shift: what was found

86 places, each read in the code (none was run; sizes come from the numbers in the builders, and a few line numbers may be off by a line or two). They fall into six patterns:

| Pattern | Examples | Tickets |
|---|---|---|
| A line, banner or strip joins the flow and pushes what is below | "Adding to" strip (28 pt over the Main View), Connection lost banner, error lines under fields, the Commands banner | 13, 16, 18, 22, 23, 24 |
| A button exists only in one state | ⋯ on hover in Log Spaces rows, Pause / Clear on Live tabs only, Back in the picker, Time Range ×, "Up one folder" | 15, 16, 18, 20, 23 |
| Text that ticks has no reserved width | Follow chip, error and warning counts, Find count before its arrows, Inspector "file · line", transfer progress | 12, 14, 19, 23 |
| A box sized by its content | Command Palette and theme list height, the picker's Options panel, the Inspector's time band, column widths on a Live Log Space | 17, 19, 20, 21 |
| Heavier weight when chosen | Log Space name, Device name, segments, Settings page list | 25 |
| Order changes under the pointer | Filter values re-sorted as lines arrive, a new transfer put first, Load more's buttons | 17, 18, 23 |

Breaches of rules the owner has already set (no shift on hover, none on a tab switch, one weight):

- Hover: the ⋯ of a Log Spaces row (16, row 1).
- Tab switch: Pause / Clear in the view bar (15), the Follow chip in the status bar (14, row 1), a Log Space's name weight (25), the Bottom View's group actions (12, row 1).
- The Bottom View's group actions: the owner chose on 2026-12-13 to keep them inside the open group's box and accept the shift on switching group (ticket 12, row 1).

Found stable (checked, nothing to do): the tab bar (one weight, × keeps its room), bar heights (title 34, tabs 32, view bar 44, status 28), the view bar's fields, row height and gutter width of the Main View, the ruler and scroll bars (absolute), Search History, the Start page, the right dock's footer and rule rows, the picker's rows and foot.

## Tickets

Tokens:

- 01 Complete the length token scale in `kit` (decisions on radius 4 / 6 and gaps 5 / 7)
- 02 Heights that must agree come from one token
- 03 The last colors outside `pal`
- 04 `kit` builders for the controls every part builds by hand
- 05 to 10 Tokens per part (shell chrome; Main View and right dock; Bottom View; overlays; Start / Settings / Log Format; Device and Command tabs)
- 11 A check that keeps literals out (a ratchet)

Layout shift:

- 12 Bottom View's tab row
- 13 "Adding to" strip and Bookmark cards
- 14 Status bar
- 15 View bar on a tab switch
- 16 Left docks
- 17 Main View
- 18 Right dock
- 19 Inspector and the Focus Pane's Find
- 20 Open picker
- 21 Command Palette and theme list
- 22 Settings and Log Format pages
- 23 Device tab
- 24 Command tab and Terminal
- 25 One font weight whether chosen or not

Suggested order: 15, 16 (row 1), 14 and 13 first (seen all day, small fixes); 12 after its decision; 01, 02, 04 before any of 05 to 10. A layout-shift ticket and the token ticket of the same part touch the same files: do them one after the other, not in two worktrees at once.

## Not covered

- Nothing was looked at in the running app. Rows marked "likely" or "unsure" need that first.
- Dark themes, and whether IBM Plex Sans has tabular digits (it decides how much ticket 14 jitters within one digit count).
- `devices/mod.rs`, `live/held.rs`, `live/mod.rs`, `marks.rs`, `filter_hl.rs` build no UI and were read only where a finding depends on them.
