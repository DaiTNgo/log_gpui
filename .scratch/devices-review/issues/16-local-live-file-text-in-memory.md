# 16: A Local Live File holds its text in memory

**Status:** needs-triage

**Blocked by:** None

## What happens

CONTEXT.md rule 43 ("Text Stays On Disk"): the app never holds the text of every line in memory. Since `live-remote-cache` (issue 15), Remote File and Remote Command lines go through the Remote Cache, but a Local Live File still keeps every line it received in a `BytesSource` (`Text::Memory` in `crates/log_nsh/src/live/held.rs`).

It also means a Live Log Space that follows a Local Live File cannot sleep on disk: when it goes Dormant it lets all its lines go and follows again when chosen (`LiveSpace::can_sleep`).

## What to build

Read a Local Live File through a Line Index straight over the file on disk, as a Static Log Space does: new bytes extend the index, the Live Window trims the index rather than the text. Rotation and truncation give a Break as they do now. A Dormant tab of local files then shows its lines again at once and reads only what was written meanwhile.

## Comments

2026-12-18, decided by the user (live-remote-cache Open Question 4): a ticket of its own, not part of live-remote-cache.
