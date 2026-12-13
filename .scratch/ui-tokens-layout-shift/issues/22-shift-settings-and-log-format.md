# 22: Layout shift in the Settings and Log Format pages

**What to build:** Error and note lines on these pages have their room kept, so fields do not move while the user types.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `settings.rs:546`, cleared at `:594` | A shortcut is recorded; a row is clicked to record | A note line of about 24 pt appears above the table and goes on the next click: the rows move up under the pointer | One line of fixed height | sure |
| 2 | `settings.rs:279-282`, row at `:346` | Blur or Enter with a non-number | An error line of 17 pt: rows below move, and the row's own field and ↺ move 8 pt (the row is centered) | Reserve the line or show it in place of the help text; align the row to its top | sure |
| 3 | `log_format_ui.rs:769`, `:782`, `:807-810` | Each keystroke that makes the template bad or good (`%{` until `}`); the echo line wrapping | The help text, the Fields table and the Preview move about 22 pt each time | A fixed line for the error; the echo line on one line | sure |
| 4 | `log_format_ui.rs:878-880` | Same | "Showing last valid pattern" adds 22 pt more above the preview | Put it in the Preview's heading row | sure |
| 5 | `log_format_ui.rs:618-660`, placed at `:668` | The tab is closed with changes; Cancel | The unsaved-changes bar is in flow: the editor moves 41 pt (the module doc says "over the editor") | Absolute over the editor's top | sure |
| 6 | `log_format_ui.rs:560-615` | The first edit, a save, a bad template | "Saved" / "Save" / "Save · re-reads N files" and the state text change width: Revert moves up to 90 pt | `min_w` on Save, the state text in a fixed slot | sure |
| 7 | `log_format_ui.rs:1024` | The "Custom token" link is pressed | The form opens above the link: the link jumps about 90 pt up | The form above the link, or an overlay | sure, low |
| 8 | `log_format_ui.rs:741-752` | A save or re-read changes the users | The "Used by" chips change the file-names field's width | A fixed or max slot | likely, low |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Rows 1–7 fixed (72e00cc). Row 8 open (likely). Main's range-aware number error kept in the new overlay line at merge.
