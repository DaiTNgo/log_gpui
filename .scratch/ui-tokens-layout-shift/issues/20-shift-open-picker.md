# 20: Layout shift in the Open picker

**What to build:** The Open picker (local files and on a Device) keeps its field, list and Options in place while the user types and ticks.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `picker_ui.rs:1160-1173`, `:1195-1206` | In Quick Connect, typing before `user@host` is whole | The Quick Connect list and foot are replaced by the Device branch, then come back 30 pt lower | While Quick Connect is on always show its list and foot; reserve the "Connect to" row | sure |
| 2 | `picker_ui.rs:324`, `:326-345`, `:349` | An open Log Space is picked in "Into"; a file is ticked or unticked | The Options panel grows upward: Read and Into move 29 pt a row (up to 150), with the segment just clicked | A fixed height for the names; keep the Name row, disabled | sure |
| 3 | `live/picker.rs:873-876` | "Into" an open space, or "Copy whole once" | The Name row leaves: the rows above move 28 pt, with the segment just clicked | Keep the row, disabled | sure |
| 4 | `picker_ui.rs:1189`, `:622` | The last file is unticked or the first ticked; a glob starts or stops matching | The whole Options panel (120 pt or more) and its button come and go | Once Options is on, keep the panel, rows disabled | likely |
| 5 | `picker_ui.rs:1232` | The first character is typed, or the field is cleared | Back is added: the field and the typed text shift about 72 pt | Always keep the button, disabled on the start list | sure |
| 6 | `picker_ui.rs:769-774`, `:996`, `:1020-1022`; `live/picker.rs:538-543`, `:205` | A pattern character is typed after a folder | The `..` row (30 pt) goes and the heading (26 pt) comes; on a Device the list is not filtered, so the same rows jump | Show both whenever a folder is listed | sure |
| 7 | `picker_ui.rs:1198` | The first character; clearing | The 48 pt foot appears: the list loses 48 pt | Always draw the foot | sure, low |
| 8 | `picker_ui.rs:1291-1303` | The first tick, a new digit, the last untick | "N ticked" has no width: the field's right edge moves 50 to 60 pt | Fixed width, right-aligned | sure, low |
| 9 | `picker_ui.rs:807` vs `:815-836` | Open ↔ Follow | The archive chevron's slot is dropped: sizes move 28 pt and do not line up | A 28 pt trailing slot on every file row | sure, low |
| 10 | `picker_ui.rs:473-494` | Open ↔ Follow ↔ Copy | The go button follows its label: Options moves 10 to 15 pt | `min_w` | sure, low |
| 11 | `picker_ui.rs:319`, `:343` | A name becomes taken or empty | The note pushes the path text | A fixed slot for the note | sure, low |
| 12 | `live/picker.rs:442-487`, `devices/tab.rs:126-205`, `live/ui.rs:371-398` | Each connection step, a prompt, a failure | The card grows: Cancel / Try again walk down | A min height for steps and prompt, or the buttons in the title row | likely |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Rows 1–3, 5–11 fixed (be2c6c0). Open, need the app: 4, 12. Go button min width 92 is estimated.
