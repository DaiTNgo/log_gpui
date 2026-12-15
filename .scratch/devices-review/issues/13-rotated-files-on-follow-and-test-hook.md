# 13: Rotated Files on Follow: offered? and testable

**Status:** needs-triage

**Blocked by:** None

## What happens

Found while writing tests for ticket 10:

1. The picker offers Rotated Files only for Copy whole (`rotated_of` is used only in the Copy path, `live/picker.rs` ~282). For Follow, reading older Generations depends on log_core's Remote File source doing it by itself. CONTEXT.md **Rotated File** / **Generation** say the older Generations "can also be read from its Rotated Files": is that meant to be offered on Follow too (a choice in the picker), or only through Load more?
2. A FakeRemote cannot send `SourceEvent::Earlier { start: Some(EarlierStart) }` or `EarlierAvailable(Some(EarlierFile))`: those log_core types have crate-private fields (`modified`, `compressed`) and no public constructor, so reading Rotated Files live has no log_nsh test.

## To decide / build

- Decide 1 (product question).
- Add a small public constructor in log_core for `EarlierStart` / `EarlierFile` (or a `testing` feature), then a FakeRemote hook and a test in `tests/live_rotated_files.rs` that Load more reads `app.log.1` above `app.log` as an older Generation.
