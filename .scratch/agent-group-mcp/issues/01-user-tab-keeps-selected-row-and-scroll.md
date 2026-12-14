Status: needs-triage

# The user's tab keeps its selected row and scroll position across tab switches

## Parent

openspec change `agent-group-mcp` (design, Non-Goals; task 9.4). ADR-0025.

## What to build

Today a user tab's view lives in the window's signals and only part of it is
kept when another tab shows: `ViewState::capture` stores Search, Regex,
Filter, Time Range, columns, Focus Tab and the Bottom View, then `apply` puts
them back. The selected row (`selected`), the scroll position and the Gutter's
Line Selection are cleared on every switch.

Agent Tabs (agent-group-mcp) already keep all of that: each has its own
`TabView` with its own signals, and the window mirrors the shown one. Move the
user's tabs onto the same model, so switching back to a tab finds the row
selected and the list scrolled where the user left it.

## Notes from agent-group-mcp

- `TabView` exists (state.rs); user tabs all share View 0 = the window's own
  signals, captured into `SpaceEntry.view` / `part_views` when another tab
  shows. Agent Tabs show by `show_view`, mirrored both ways.
- While an Agent Tab shows, a Command with target `user` cannot reach the
  user's view (`USER_HIDDEN` in `cmd_ctx.rs`): giving each user tab a
  `TabView` removes that limit too.
- Line Selection (`w.marks.lines`) is the window's: `navigate.select_rows`
  on a hidden Agent Tab selects only one row. A per-View Line Selection
  belongs in the same move.
- `Undo::Cols` / `Undo::Filter` key by `(space, part)` only; with a View per
  tab they should key by View.
- The scroll position is the window list's (`w.list`); a View would keep the
  first row shown and restore it on show (`scroll_to_index` is a no-op while
  the list is not mounted, see mcp/NOTES.md 1.1).

## Acceptance criteria

- [ ] Switching from tab A to B and back: A's selected row, Line Selection
      and scroll position are as left
- [ ] `spaces.json` still reads and writes as before (what is saved across a
      restart does not change unless decided)
- [ ] A Command with target `user` works while an Agent Tab shows
- [ ] Undo of a Filter or columns change applies to the View it was made on

## Comments
