# 03: A Live tab open but not shown keeps reading

**Status:** resolved (merged 87653594, live-tab-watch group 0)

**Blocked by:** None

## What happens

CONTEXT.md, **Live Log Space**: "keep receiving new lines while one of its tabs is the open tab; leaving the tab stops them but keeps the connection to the Device."

The code does otherwise. `live/mod.rs` `tick` (~533) stops only a space with **no tab open**; every other space is pumped and built again on each tick (`tick_space` → `pump` + `plan().build(...)` on a worker), shown or not. So with five Live tabs open, five spaces are read, indexed and rebuilt all the time.

Good side: the open question from 2026-12-13 ("do Remote Commands lose lines while their tab is not shown?") is answered: they do not, they keep reading.

Cost side: the memory/CPU worry that led to replacing "background following" with the opt-in Watch (`openspec/changes/live-tab-watch`).

## To decide

1. Make the code match CONTEXT.md: a hidden tab stops reading (files catch up on return; a Remote Command's lines meanwhile need a choice: buffer cheaply, or accept a gap with a Break).
2. Keep reading but skip the build while hidden (pump + index only; build on show). Cheaper, no lost lines.
3. Change CONTEXT.md to say what the code does.

Whichever is chosen is what `live-tab-watch` builds on. Measure first: CPU and RSS with 1, 3, 5 hidden Live tabs at ~100 lines/s each.

## Comments

2026-12-14: the user chose option 3. The code is kept (a Live tab open but not shown keeps reading and building); CONTEXT.md **Live Log Space** now says so. `openspec/changes/live-tab-watch` was written on the opposite premise (a hidden tab reads nothing): its proposal needs a look before it is built.

2026-12-15: reversed. The user updated `openspec/changes/live-tab-watch` to keep rule 44 (only the open tab reads, Watch the one exception), so the CONTEXT.md change above was undone and the code must change instead: a Live tab left stops reading and catches up when chosen, Warm Tab Budget applies. The work is group 0 of live-tab-watch's tasks.md.

2026-12-15: built in live-tab-watch group 0 (`live::watch::reads_now`, `src/warm.rs`), tests `live_rule44`, `live_watch` pass. Not merged into main yet.
