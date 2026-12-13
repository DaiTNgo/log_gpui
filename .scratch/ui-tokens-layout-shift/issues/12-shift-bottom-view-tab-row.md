# 12: Layout shift in the Bottom View's tab row

**What to build:** The tab row of the Bottom View keeps every tab and button in place when the open group, the current line or a list's content changes.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `bottom/view.rs:187-190` | Another group's tab is pressed (also ⌘I, ⇧⌘B, ⌃\`) | The open group's actions leave its box and join the new one: every box to the right slides, about 81 pt from Focus, including the tab just pressed | See the decision below | sure |
| 2 | `bottom/view.rs:125` | The Bookmarks list goes empty ↔ not empty | Copy and ⋯ come and go: the place button and the Terminal and Inspector boxes move 46 pt | Always draw both, dimmed and inert when empty | sure |
| 3 | `bottom/view.rs:137-146` (text from `inspector.rs:27-41`) | The current line changes (digits or file name) | Pretty and the place button move about 7 pt a character | Fixed or min width with right-aligned text, or the buttons before the text | sure |
| 4 | `bottom/view.rs:266-268` | Find Filter starts to narrow a Focus Tab | The funnel joins the tab: it grows 14 pt, later tabs and groups shift | Keep a 10 pt slot, toggle opacity | likely |
| 5 | `bottom/view.rs:520`, `bottom/layout.rs:103-109` | Another group opens while a part sits on a side and the row is tight | The centre's minimum goes 220 / 260 / 360, the side parts give way | One minimum (360) | likely |
| 6 | `bottom/view.rs:225`, `:269`, `:316-320`, `focus_pane.rs:537-539` | A second Focus Tab or Bookmarks list is made, or one of two is closed | "Focus Tab" → "Focus Tab 1" and the × slot appears: the first tab grows about 24 pt | Always number, always keep the 16 pt slot | sure, low |
| 7 | `bottom/view.rs:26-41` | A Bookmarks list is renamed | The name becomes a 140 pt field: what follows moves about 80 pt and back | Field as wide as the tab, or laid over it | sure, low |
| 8 | `bottom/view.rs:238` | A tab opens | Only the open tab has `mb(-1)`: its label may sit half a point lower | Same margin on all, cover the line with an absolute child | unsure |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

**Decision needed for row 1.** Two rules set on 2026-12-13 pull against each other: "a group's actions show only on the open group, inside its box" and "no layout shift on switching tabs". With the actions inside the box, the boxes must move. Options: (a, recommended) the open group's actions sit in one fixed slot at the right end of the row, after a spacer, so the boxes hold tabs only; (b) every group keeps the room of its actions and shows them only when open (wide, mostly empty boxes); (c) accept the shift.

## Comments

2026-12-13, owner: row 1 is accepted, keep it as it is (option c). The open group's actions stay inside its box; the boxes moving when another group opens is not to be fixed. Rows 2 to 8 stand.

2026-12-13, agent: Rows 2, 3, 6, 7 fixed (9106c29); row 1 accepted. Open, need a look in the app: 4, 5, 8. Row 6 now numbers a lone Focus Tab ("Focus Tab 1") — CONTEXT.md not updated.
