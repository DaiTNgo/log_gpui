# 10: "Run /x on prod-2?" is answered by keys pressed elsewhere, and says too little

**What to build:** The question of a command marked "Ask before running" is answered only on purpose, and tells the user what they are agreeing to.

**Blocked by:** None

**Status:** resolved

Found by reading the code at 6766d54.

- `terminal.rs` `confirm_row` binds Enter and Esc with `When::Always`. A Shortcut asks from anywhere in a Log Space, "without taking the focus from where the user is reading", so the question sits in the Terminal while the user goes on reading: the next Enter on the log (outside a text field) runs the very command marked to be asked about; Esc meant for a popup or the Find bar cancels it instead.
- The question stays up while the user does other things; nothing says it is waiting.
- It names the command and the Device, not why it asks nor what runs. A command that asks only because a step runs `/restart` (which asks) shows "Run /deploy on prod-2?" with no word about `/restart`.
- The Commands tab's card (`tab.rs` `confirm_run`) has the same keys and text, but goes when the tab is not shown.

Smallest fix: Enter answers only while the question has the focus (take the focus to its Run button, give it back after); say "asks before running" and the script's first step (or the nested command that asks).

- [ ] Enter/Esc outside the question do not answer it
- [ ] The question says why it is asked and what runs
- [ ] A headless test: a Shortcut asks, Enter on the log does not run it

## Comments

2026-12-15, agent: merged in c7c5d2be. No global Enter/Esc: the question's Run takes the keyboard focus once its row is up, and Enter/Esc answer only while it has it; elsewhere it says "Waiting for an answer"; a click on the row gives Run the focus again. It says why and what runs ("/deploy asks before running (via /restart) · runs: …"). Same in the Commands tab card. Test: `tests/terminal_ask_stop.rs`.
Left open: in the real app, a click on a view that takes no focus (the log grid) may leave the focus on Run (headless cannot show it; check in the app); the focus goes back only to the Terminal field, not to Search; while a question shows, Stop is hidden (⌃C still works).
