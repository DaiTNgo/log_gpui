# 07: main does not compile: `SpaceRow` has no `made_by`

**What to build:** `crates/log_nsh` builds again at main.

**Blocked by:** None

**Status:** resolved

At b86cc40 `cargo test --lib` fails: `error[E0609]: no field made_by on type SpaceRow` at
`src/left_dock.rs:354`. The agent mark (agent-group-mcp 8.2/8.3, 2ae9872) reads `e.made_by`, but
reactive-overlay-close 03 (1e35da6) made the rows a `SpaceRow` built from `SpaceEntry`, which
does not carry it. Each merge was fine alone; together they break.

Fix checked in a throwaway worktree (all of `--lib` and the Commands/Terminal tests pass with it):
add `made_by: Option<String>` to `SpaceRow` (`left_dock.rs:192`) and `made_by: e.made_by.clone()`
where it is built (`left_dock.rs:265`).

- [ ] The two lines in, `cargo test --lib` builds

## Comments

2026-12-14, review: fixed in 33cd589 (`made_by` on `SpaceRow`). `--lib` and the Commands/Terminal/MCP tests build and pass at 369a7f8.
