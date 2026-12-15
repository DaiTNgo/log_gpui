# 12: The Variables field drops a bad line without saying it is not kept

**What to build:** A line the user typed in a Device's Variables is either kept or clearly not kept.

**Blocked by:** None

**Status:** resolved

`devices/settings.rs` `variables`: each keystroke saves only the lines `parse_vars` accepts; the field still shows the bad line, and the line under it names only the first problem. Close and open the Device again: the bad line is gone. `log dir = /x` (a space in the name) or `user = root` (a name kept for the Device) vanish this way.

Smallest fix: the warning says "not kept: <line>" for each dropped line (or keeps the text as typed and marks the line), and reserved names are named in the hint.

- [ ] A line that will not be saved says so, every one of them
- [ ] Reopening shows what was saved, nothing the user did not see warned

## Comments

2026-12-15, agent: merged in c7c5d2be. Each line not kept is named under the field ("Not kept: `log dir = /x` (…)", 3 shown, then "and N more"); reserved names say why; the hint names them. A name written twice warns on the earlier line ("written again below").
Left open: the warnings grow the form by a line each (only while typing); no integration test of the lines.
