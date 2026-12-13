# 24: Layout shift in the Command tab and the Terminal

**What to build:** The Command tab's form and result, and the Terminal's prompt, hold still when a note, a card or a state word shows.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `commands/tab.rs:208` (note built near `:772`, cause at `:64-70`, `:119`) | Blur of the Name field with a bad or taken name (clicking into Script is that blur); the first key in Script clears it | A banner of about 46 pt joins the top of the form: every field moves down, then back up under the caret | Say it in the 44 pt head beside the name; do not clear it on other edits | sure |
| 2 | `commands/tab.rs:308-340`, placed at `:378` | Run again, "on dev", Connecting | The Run-on card (about 160 pt), the values row (36 pt) or the sign-in card joins the flow: the last run's output drops and jumps back | Lay them over the console's top, or a popup on the head | sure |
| 3 | `commands/tab.rs:624-625` | Edit ↔ Result | The label changes: the button's left edge moves about 14 pt | Fixed width | likely |
| 4 | `commands/tab.rs:251` | `{name}` is typed in the script | A value row of 24 pt (38 for the first): the Pinned box below moves | Leave, or Pinned above the script | sure, low |
| 5 | `terminal.rs:944`, text at `:101` | The connection drops or returns | "prod-2 ›" ↔ "prod-2 (offline) ›": the input and what is typed move about 72 pt | Say offline by color or in the right-hand hint | sure |
| 6 | `terminal.rs:856` | A pin that wraps the chips to a second line; a pinned command gone on reload | The pinned row has no fixed height: the field block grows 28 pt a line | One line, clipped or scrolled | likely |
| 7 | `terminal.rs:577-620` | "Save as command", Save or × | A 42 pt form joins the console: later lines move down and back | An overlay on the link | sure, low |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Command tab rows 1, 2 and Terminal row 5 fixed (1f9c222, 9106c29). Open: 3, 6, 7 (need the app); 4 left as is — owner to confirm.
