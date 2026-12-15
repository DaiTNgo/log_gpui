# 14: The same command behaves differently in the Terminal and in its Commands tab

**What to build:** One rule per behaviour, wherever the command is run.

**Blocked by:** None

**Status:** resolved

Found by reading the code at 6766d54.

- Hidden or refused: the Terminal's `/` list hides a command of another Connection Type, but shows one whose Command Set does not run on this Device, which then fails with an error.
- Optional values: the Commands tab asks for `[n]` (ticket 04); the Terminal's pin or Shortcut runs it at once without asking.
- Cancel: the Terminal writes "Did not run /x"; the Commands tab goes back to "Not run yet".

- [ ] The / list hides (or shows greyed, with why) both kinds alike
- [ ] Optional values are asked, or not, the same in both places
- [ ] Cancel says the same thing in both places

## Comments

2026-12-15, agent: merged in c7c5d2be. One rule (`engine::not_on`): a command not for this Device (other Connection Type or a Set for other Devices) is listed greyed and last with why, in the `/` list, pins and `/help`, and says why when run. A pin or Shortcut of a command with only optional values types `/name ` in the prompt, as the tab asks. Cancel says "Did not run /x" in both places (the tab: status "did not run").
