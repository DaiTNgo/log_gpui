# 01: Optimized builds of log_nsh

**What to build:** `cargo run` in `crates/log_nsh` holds a frame. Today `crates/log_nsh/Cargo.toml` sets no `opt-level` (the root workspace does, but `log_nsh` is excluded from it), so nsh, `log_core` and the app are built at level 0: reading, parsing and laying out a screen of rows is many times slower than it needs to be.

- `[profile.dev.package."*"] opt-level = 3` and `[profile.dev] opt-level = 1`, as the root `Cargo.toml` does.
- A `[profile.release]` for what is shipped (thin LTO, one codegen unit).
- README: how to run the release build.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** needs-triage

- [ ] The dev build of the dependencies is optimized; the app's own code still builds fast.
- [ ] `nsh check`, `nsh test` and `nsh package` still work with the profiles.
- [ ] README says how to run a release build.

## Comments

- 2026-12-13: A patch is in the working tree (`Cargo.toml`, `README.md`): unit tests and 13 UI test files pass with it. `nsh package` was not run. The first build after it compiles every dependency again.
- 2026-12-13: The patch is kept (user's decision). Not committed yet.
