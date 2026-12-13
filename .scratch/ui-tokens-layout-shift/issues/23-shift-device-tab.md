# 23: Layout shift in the Device tab

**What to build:** The Shell, the Files dock and the Device's status bar keep their layout through connecting, losing the connection and transfers.

**Blocked by:** none

**Status:** ready-for-human

Found by reading the code on 46c9d5d; nothing was run, so sizes are worked out from the numbers in the builders. "Sure" means the cause is certain in the code; "likely" and "unsure" need a look in the app first.

| # | Where | When | What moves | Smallest fix | |
|---|---|---|---|---|---|
| 1 | `devices/tab.rs:230`, shown at `:332` | The connection is lost, and comes back | A banner of about 58 pt joins the flow above the Shell: the Shell drops and loses about 4 rows (a resize goes to the remote shell) | Absolute over the top of the `dev-shell` box | sure |
| 2 | `devices/tab.rs:427` | The gear is pressed while the dock is hidden; Connecting → Connected with the dock hidden | "Show the right dock" comes or goes beside the gear: the gear jumps 30 pt from under the pointer | Keep the node (opacity 0, inert), or the gear in the last slot | sure |
| 3 | `devices/tab.rs:367-379` | "Not connected" / "Connecting…" / "Connected · 12 ms" / "Connection lost · retrying" | The address after it shifts 40 to 80 pt | A min width for the state, or the address first | sure |
| 4 | `devices/files.rs:39` | Connecting → Connected with the dock on; an attempt ends | The dock appears by itself: the Shell narrows and its output reflows | Show the dock whenever it is on, with "Files show once connected" inside | sure |
| 5 | `devices/files.rs:779-781` | Each progress tick; the end of a transfer | The state text has no width and the bar is `flex_1`: the bar's length jitters, then shrinks when "Show in Finder" is added | The bar on the full row, the text on its own line with a slot for the link | sure |
| 6 | `devices/files.rs:457-499` | The first file is ticked, the last unticked | The selection bar (about 65 pt) appears at the foot: a row ticked near the bottom goes under it | Keep the bar, a hint and disabled buttons when nothing is ticked (today's comment says it is intended) | sure |
| 7 | `devices/files.rs:424-453`, `:442` | After Follow / Open a copy; any tick or listing clears it | A green banner of 36 pt or more comes, re-wraps when its button is added, and goes | A toast, or absolute over the list's foot | sure |
| 8 | `devices/files.rs:235` | The folder becomes `/` or leaves it (also by itself, following the Shell every 1.5 s) | "Up one folder" comes or goes: the path field and its text move 30 pt | Keep it, disabled | sure |
| 9 | `devices/files.rs:287` | `*`, `?` or `[` is typed in the path | A hint line of 18 pt: the list moves while the user types | Reserve the line, or a tooltip | sure |
| 10 | `devices/files.rs:293`, `:322` | New folder, Delete | A row of 32 pt or a block of 70 pt and more joins the flow above the list | An overlay anchored to the toolbar button (or accept: the user asked) | sure, low |
| 11 | `devices/mod.rs:685` | A transfer starts | It is put first: rows move 52 pt each, with a "Show in Finder" about to be pressed | Append, or a fixed order | sure, low |
| 12 | `devices/settings.rs:173-181`, `:195` | Agent / Key / Password is chosen; the "asks more" switch | The block under "Sign in" is 22 or 75 pt, the warning line 22 pt: what follows moves | Reserve the taller height; keep the line, muted | sure, low |
| 13 | `lib.rs:282-286` | A switch between a Device tab and a log tab | Each has its own right dock: the centre's width can change on a tab switch | Owner's call (written as intended) | unsure |

- [ ] Each row above is fixed, or closed with the reason it is accepted
- [ ] The "likely" and "unsure" rows are looked at in the app before any change
- [ ] A test holds the rule for the "sure" rows where the harness can measure a box (same bounds before and after the state change)

## Comments

2026-12-13, agent: Rows 1–9, 11, 12 fixed (1f9c222). Open: 10 (owner), 13 (lib.rs, unsure). Look changes: transfer row one line taller, permanent path hint and selection bar, Files dock shows before connect.
