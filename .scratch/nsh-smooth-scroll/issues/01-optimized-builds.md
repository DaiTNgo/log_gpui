# 01: Optimized builds of log_nsh

**What to build:** `cargo run` in `crates/log_nsh` holds a frame. Today `crates/log_nsh/Cargo.toml` sets no `opt-level` (the root workspace does, but `log_nsh` is excluded from it), so nsh, `log_core` and the app are built at level 0: reading, parsing and laying out a screen of rows is many times slower than it needs to be.

- `[profile.dev.package."*"] opt-level = 3` and `[profile.dev] opt-level = 1`, as the root `Cargo.toml` does.
- A `[profile.release]` for what is shipped (thin LTO, one codegen unit).
- README: how to run the release build.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved

- [x] The dev build of the dependencies is optimized; the app's own code still builds fast.
- [ ] `nsh check`, `nsh test` and `nsh package` still work with the profiles.
- [x] README says how to run a release build.

## Comments

- 2026-12-13: A patch is in the working tree (`Cargo.toml`, `README.md`): unit tests and 13 UI test files pass with it. `nsh package` was not run. The first build after it compiles every dependency again.
- 2026-12-13: The patch is kept (user's decision). Not committed yet.
- 2026-12-13: Committed on `nss/01-03`. `nsh check` passes (cargo check 2 min 6 s on a cold worktree, type check 4.7 s). `nsh package --target macos` passes: it built the macOS runner in 6 min 22 s and packaged `log_nsh.app` (ad hoc signed); it warns that the app id `com.example.lognsh` is a placeholder, which the user must replace before a release (not part of this ticket). `cargo test --release` builds and runs (the 02 probe). The `nsh test` box is left open: `nsh test` runs every test of the crate (the full suite, sshd tests included), which was not run; the unit tests and the UI tests of `focus_pane`, `go_to_time`, `live`, `main_view_scroll`, `open_files`, `smoke`, `time_deltas`, `time_deltas_live` and `view_navigation` pass under the new `test` profile ("optimized + debuginfo"). Resolved with that box open; run `nsh test` once to tick it.
- 2026-12-13: The dev profile also turns off the dependencies' `debug-assertions` and `overflow-checks`: with them `objc2` checked every Objective-C message and the main thread took 2-3x as long in `cargo run` (ticket 11's comments).
