# 12: A Generation Break names the current file, not the one above

**Status:** ready-for-agent

**Blocked by:** None

## What happens

Found while writing tests for ticket 10, by reading only. `src/live/ui.rs` ~142: the text of a Generation Break says "this is line 1 of {f.name}" with the name of the current file. Once an earlier Generation (for example from the Rotated File `app.log.1`) is held above, the line under the Break may belong to that earlier file, so the text names the wrong file.

## What to find out / build

- Check which file each Break sits under (the Generation's own file), and name that file.
- A test once ticket 13 lets a FakeRemote send earlier Generations.

## Comments

2026-12-15, decided by the user: fix it: a Generation Break names the file of its own Generation.
