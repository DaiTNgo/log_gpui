# 01: HEAD does not compile: `made_by` on `SpaceRow`

**Status:** resolved (33cd589, by another session)

**Blocked by:** None

## What happens

On `main` at `b86cc40`, `cargo test` on any log_nsh binary stops with:

```
error[E0609]: no field `made_by` on type `SpaceRow`
```

`src/left_dock.rs` ~354 (`if let Some(agent) = &e.made_by { outer = outer.child(agent_mark(id, agent)); }`) reads `made_by` from the sidebar's `SpaceRow`, but the struct (~192) and where it is made (~267) have no such field. It came in with the agent-group-mcp wave 1 merges (`2ae9872` "Log Spaces record the agent that made them", merged with `5d90edd`'s rewrite of the Log Spaces dock rows).

Note: on 2026-12-14 the working tree had an uncommitted 3-line change to `left_dock.rs` that adds the field (another session). Check whether it was committed before picking this up.

## What to build

- `SpaceRow` carries `made_by: Option<String>`, filled from the `SpaceEntry` where the rows are made.
- `cargo test --test spaces_sidebar --test spaces_sidebar_live_batch` compile and pass.

Also seen: commit `405d3ad` (a side branch, not on main's first-parent line) has an unclosed delimiter in `src/probe.rs` (`mod counts`, ~98–220). Nothing to do if main is fine.

## Comments

2026-12-14: fixed on main in 33cd589 ("SpaceRow carries made_by, so the Log Spaces tree compiles again").
