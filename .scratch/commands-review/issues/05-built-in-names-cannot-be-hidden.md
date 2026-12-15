# 05: A built-in's name cannot be taken, CONTEXT.md says it can

**What to build:** Code and CONTEXT.md agree on whether a user or Project command may replace `/launch`, `/bookmark`, `/clear`, `/help`.

**Blocked by:** None

**Status:** resolved

- CONTEXT.md: commands come from built-in, user's, Project's, "a later one hiding an earlier one of the same name".
- `commands/model.rs` `load()`: a command named like a built-in is an error ("/launch is already a command") and is dropped. A Project that wants its own `/launch` script must use the `launch = "…"` key instead.

Probably the code is right (built-ins have a meaning only the app gives) and the glossary needs one line. Owner's call.

- [ ] One of the two changed to match the other

## Comments

2026-12-14, review at 369a7f8: not changed (code and CONTEXT.md as before).

2026-12-15, agent: kept the code (built-ins cannot be replaced) and changed CONTEXT.md (**Terminal Command**): built-in names cannot be taken, a Project changes `/launch` through its `launch` script, and of the same name the Project's hides a Command Set's, which hides the user's. In the working copy, not committed (CONTEXT.md also holds other uncommitted edits).
