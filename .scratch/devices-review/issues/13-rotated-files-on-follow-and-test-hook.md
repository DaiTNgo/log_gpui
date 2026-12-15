# 13: Rotated Files on Follow: offered? and testable

**Status:** resolved

**Blocked by:** None

## What happens

Found while writing tests for ticket 10:

1. The picker offers Rotated Files only for Copy whole (`rotated_of` is used only in the Copy path, `live/picker.rs` ~282). For Follow, reading older Generations depends on log_core's Remote File source doing it by itself. CONTEXT.md **Rotated File** / **Generation** say the older Generations "can also be read from its Rotated Files": is that meant to be offered on Follow too (a choice in the picker), or only through Load more?
2. A FakeRemote cannot send `SourceEvent::Earlier { start: Some(EarlierStart) }` or `EarlierAvailable(Some(EarlierFile))`: those log_core types have crate-private fields (`modified`, `compressed`) and no public constructor, so reading Rotated Files live has no log_nsh test.

## To decide / build

- Decide 1 (product question).
- Add a small public constructor in log_core for `EarlierStart` / `EarlierFile` (or a `testing` feature), then a FakeRemote hook and a test in `tests/live_rotated_files.rs` that Load more reads `app.log.1` above `app.log` as an older Generation.

## Comments

2026-12-15, decided by the user: 1: no new choice in the picker; on Follow, Load more at the top of app.log goes on into app.log.1 (an older Generation). 2: add the log_core constructor (or `testing` feature) and the FakeRemote hook and test.

2026-12-15, resolved: log_core's Remote File source read the newest Rotated File on its own once (when the current file was held from its first line and there was room, plain files only) and otherwise only offered it (`EarlierAvailable`); a later Load more did not read it, a Rotated File read in part could not be read on, and log_nsh drew the offered file with no Load more. Now: `SetWindow` (Load more) reads on into the Rotated Files, newest first and compressed ones too, until the window is full, and reads on in a file read in part (`remote.rs` `Ctl::more`, `Memory::earlier_part`, `earlier_offered`); log_nsh shows Load more on the top Break when a Rotated File is offered and while one is held in part, and Load more reads it. No choice in the picker; CONTEXT.md L4 says so. 2: `EarlierFile::new` / `EarlierStart::new` in log_core, `FakeRemote::read_rotated(true)` (its Rotated Files are the files put in the same folder), and the test in `tests/live_rotated_files.rs`. Not run (code only).
