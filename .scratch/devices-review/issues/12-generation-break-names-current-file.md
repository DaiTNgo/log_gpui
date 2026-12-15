# 12: A Generation Break names the current file, not the one above

**Status:** resolved

**Blocked by:** None

## What happens

Found while writing tests for ticket 10, by reading only. `src/live/ui.rs` ~142: the text of a Generation Break says "this is line 1 of {f.name}" with the name of the current file. Once an earlier Generation (for example from the Rotated File `app.log.1`) is held above, the line under the Break may belong to that earlier file, so the text names the wrong file.

## What to find out / build

- Check which file each Break sits under (the Generation's own file), and name that file.
- A test once ticket 13 lets a FakeRemote send earlier Generations.

## Comments

2026-12-15, decided by the user: fix it: a Generation Break names the file of its own Generation.

2026-12-15, resolved: `LiveFile` keeps where each earlier Generation read from a Rotated File ends, with its file's name (`held.rs` `generations`, `top_file`). The top Break (`Top::Generation { top, next }`, `ui.rs`) says "this is line 1 of {top}" with the file of the oldest line held, and the Break between two Generations says "{Rotated File} ends here; the lines below are {file of the Generation below}" (app.log.1, not app.log, under app.log.2). Tested in `held.rs` (`load_more_goes_on_into_rotated_files_and_breaks_name_their_own_file`) and `tests/live_rotated_files.rs` (with the FakeRemote hook of ticket 13). Not run (code only).
