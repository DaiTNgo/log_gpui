# log_nsh

The log viewer's UI in Rust on Native Shell (nsh 0.9.0), next to `log_gpui` (ADR 0018, task 4.1 of
`openspec/changes/migrate-to-native-shell`). So far: the workspace of the redesign canvas ("01b"): title bar, left
dock, tab bar, view bar (Search, Go to time), Open files (⌘O: the app's own picker with Recent,
folder browsing with ticks, globs and "Browse this Mac…"), one tab per Static Log Space whose files are
merged by timestamp with a SOURCE column, a Parsed grid (through `log_core`, a `virtual_list` and
Syntax Color), Inspector, Focus Pane, status bar, and the right dock
(Filter / Highlights / Columns) at full height with its footer. Search, Filter and the other
screens are not wired yet.

```sh
cd crates/log_nsh
./bench/make-qjs-patch.sh          # FIRST, before any cargo or nsh command (see below)
cargo run -- path/to/file.log      # the native window (macOS / Linux / Windows backend)
cargo run --release -- file.log    # as shipped: thin LTO (dev builds optimize the dependencies too, see Cargo.toml)
nsh check                          # cargo check of the crate and its tests
nsh test                           # unit tests and tests/*.rs (nsh-testing, headless)
cargo test --test smoke            # only the smoke test
nsh package --target macos         # (not run for this crate yet)
```

`nsh` is the CLI (`nsh --version`: 0.9.0). Keep the `nsh-*` crates in `Cargo.toml` at its version.

**Build dir.** Cargo builds into `crates/log_nsh/target` unless told otherwise; the tracked
`.cargo/config.toml` sets no `target-dir` (it must work on CI and other machines). To share one
build dir between git worktrees, set `CARGO_TARGET_DIR` (it overrides every Cargo config file):

```sh
source ../../scripts/cargo-env.sh                  # exports LOG_NSH_TARGET_DIR
CARGO_TARGET_DIR="$LOG_NSH_TARGET_DIR" nsh test
```

If the repo root's git-ignored `.cargo/config.toml` sets `[build] target-dir`, Cargo applies it here
too (it reads config files of parent folders), so log_nsh would share the root workspace's dir;
`CARGO_TARGET_DIR` avoids that.

## Connecting an agent to the app

The app can run an **MCP Server** so that an AI agent (Claude Code or any MCP client) reads what the
running app has open (ADR 0023). It is off by default.

1. Open Settings (⌘,) › **Agents** and switch on **MCP Server**. It listens on `127.0.0.1` at the
   **Port** set there (47821 by default); change the port if another program uses it.
2. Press the button that copies the connection config: it holds the address
   (`http://127.0.0.1:47821/mcp`) and an `Authorization: Bearer <token>` header. The token is made
   once, kept in the config folder (`mcp-token`) and used again at every start, so the config is
   pasted once. For Claude Code, for example:

   ```sh
   claude mcp add --transport http log_nsh http://127.0.0.1:47821/mcp \
     --header "Authorization: Bearer <token>"
   ```

The six tools:

| Tool | What it does |
|---|---|
| `get_state` | Log Spaces, tabs and the one shown, row count, Search, selected row, Follow/Pause, docks, status bar message |
| `read_rows` | Rows of a Log Space by number (split into columns, with Source File and line), at most 500 a call |
| `search_rows` | Text or regex search in a Log Space, as Search finds; the total and at most 200 matching rows |
| `list_commands` | Every Command of the Command Palette: `id`, name, Shortcut, on/off, runnable in the current tab |
| `run_command` | Runs a Command by `id`; only with **Allow control** on |
| `app_logs` | The app's own latest log lines, by level and module |

Security:

- Only this computer can connect (`127.0.0.1`), and every request needs the token (else 401). A
  request with an `Origin` header (a web page in a browser) is refused (403).
- Read only by default: the tools read and never change the tab, selection, Search, Filter or scroll
  you see. **Allow control** lets the agent run Commands of the Command Palette as you would.
  Terminal Commands, which run on a Device, are never run through the server.
- Rows returned are log content: treat what they say as data, not instructions to the agent.
- The token is never shown on screen or written to the app's log. To revoke it, switch the server
  off, delete `mcp-token` from the config folder and start the app again.

## Why it has a workspace of its own

`log_nsh` is not a member of the repo's root workspace (the root `Cargo.toml` lists it under `exclude`,
and its `Cargo.toml` has its own `[workspace]`, as `nsh init --template rust` writes it). Reasons:

- The nsh CLI generates a workspace of runners under `crates/log_nsh/.nsh/rust/` and builds the app
  from the crate's own manifest, which has to be a workspace root.
- `nsh-platform-macos` and `nsh-testing` pull `nsh-engine` -> `quickjs-jit-stdlib`, which needs the
  patch below. In the root workspace every `cargo` command of `log_gpui` would need it, and the
  root `Cargo.lock` would take in hundreds of nsh crates (`cargo build --workspace` would build the
  native backend of the OS too).
- `log_core` keeps no `gpui` or `nsh` crate in its tree: `scripts/check_core_deps.sh` (root
  workspace) still passes. `log_nsh` depends on `log_core` by path; its own `Cargo.lock` pins the
  versions of everything it builds with (`log_core`'s pins hold: `russh =0.65.1`, tokio `=1.54.1`).

## russh with RSA: the `quickjs-jit-stdlib` patch (task 1.11)

`quickjs-jit-stdlib 0.14.2` (always in an nsh build, through `nsh-engine`) asks for
`rsa ^0.10.0-rc.19` with the feature `rsa/sha2`. `log_core` pins `russh =0.65.1`, which asks for
`rsa =0.10.0-rc.18` (default features, RSA on). Cargo cannot unify them: without the patch nothing
resolves.

`bench/make-qjs-patch.sh` copies the crate from the cargo registry to `.patch/quickjs-jit-stdlib`
(git-ignored), asks it for `rsa =0.10.0-rc.18` without the feature, and drops a type parameter of
7 call sites in its WebCrypto code that `pkcs1 0.8.0-rc.4` no longer has. `.cargo/config.toml` of
this crate has the `[patch.crates-io]` that points at it. It must run before the first cargo or nsh
command (cargo refuses a patch path that does not exist), on CI too: `.github/workflows/nsh.yml`.
Set `RSA_REQ=0.10` to patch for `russh >= 0.65.4` (final `rsa 0.10`; then the 7-site edit is
skipped).

Verified here (macOS, rustc stable, cargo 1.99): with the patch `cargo check`, `cargo build`,
`nsh check` and `nsh test` pass, and `cargo tree -i rsa` shows `russh 0.65.1` and
`quickjs-jit-stdlib` on the one `rsa 0.10.0-rc.18`. NOT verified: SSH authentication, channels and
sftp in this app (nothing here calls them); the patched crate's own RSA (WebCrypto) behaviour,
which a pure Rust app never calls. The patch is fragile: it breaks when `quickjs-jit-stdlib` or
`rsa` change (it is written for exactly `quickjs-jit-stdlib 0.14.2`). Other
options if it becomes a burden: drop RSA (`russh` without default features: no RSA keys), wait for
nsh to move to the final `rsa 0.10`, or put SSH in a helper process.

## Tests

`tests/smoke.rs` opens `crates/log_gpui/tests/fixtures/formats/log4j_ttcc.log` (there is no root
`tests/fixtures`; the path moves when `log_gpui` goes) through the same `set_open_path` the command
line uses, and checks the left dock, the tab, the row numbers and texts, then the docks and panels.
The TTCC fixture has no timestamp the Auto-detect understands, so the Parsed cells of that file are
empty; the cell split is covered by `src/file.rs` unit tests.
