# 16: Layout shift in the left docks

**What to build:** Rows of the Log Spaces, Devices and Commands docks keep their layout on hover, on a tab switch and when a note shows.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `left_dock.rs:125` | The pointer enters or leaves a row | The ⋯ is in the tree only on hover: 26 pt comes off the row, the connected dot and the ⚠ mark jump 26 pt, the faint text re-truncates | Keep the slot, show the ⋯ on hover (as `history.rs:375-377` does for its ×) | sure |
| 2 | `left_dock.rs:224-226` | A Live Log Space connects or drops | The dot (13 pt with its gap) joins the row: the faint text's cut point moves | A 7 pt slot always | sure, low |
| 3 | `commands/dock.rs:77-114` | A command is made or a Set imported; Undo or OK | A banner of about 65 pt (more when it wraps) joins the flow: the whole list goes down and back | The status bar's toast (it has Undo), or absolute over the list's foot | sure |
| 4 | `commands/dock.rs:521-528` | Each keystroke that makes the Set name clash or stop clashing | A line of 14 to 28 pt appears: "Runs on", the chips and Create Set jump | A fixed slot, or the field's border color and a tooltip | sure |
| 5 | `commands/dock.rs:383-385` | Pin / Unpin | The pin button is there only when pinned: the shortcut label moves 26 pt and does not line up between rows | A 20 pt slot always | sure, low |
| 6 | `devices/dock.rs:212-214`, `:266-299` | Delete Device…, Cancel | The 26 pt row becomes a block of about 80 pt: rows below move 55 pt | Ask in an overlay anchored to the row (or accept: it was designed "on the row itself") | sure |
| 7 | `title.rs:42`, `:53` | A tab of another Project or name | The breadcrumb's parts shift; a very long name may run under ⌘K | A max width and truncation | sure, low |
| 8 | `tab_bar.rs:83` | A Log Space tab opens or closes while a page tab is open | Page tabs come after all Log Space tabs, so they move one tab | Owner's call on tab order | sure, low |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Rows 1–5, 7 fixed (ee19fa3). Open: 6 (Delete Device… as overlay goes against asking on the row) and 8 (tab order) — owner to decide.
