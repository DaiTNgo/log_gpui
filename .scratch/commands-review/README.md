# Commands review (2026-12-14)

Scope: Terminal Commands and Command Sets in `crates/log_nsh` — `src/commands/` (dock, tab, run,
engine, model, store), what the Terminal does with them (`src/terminal.rs`: `/`, `!`, pins,
Shortcut), the Command Palette entries (`terminal./<name>`), and `mcp/cmds.rs`. Measured against
CONTEXT.md (**Terminal Command**, **Command Set**, **Device Variable**, **Terminal**). Read at b86cc40.

## Works (no ticket)

Covered by `tests/commands.rs`, `tests/terminal.rs`, `tests/palette.rs` and unit tests in
`commands/*.rs` (results at the end).

- `commands.toml` read and written: `[[command]]` with `name`, `args`, `about` (old `description`),
  `run` one step or a list, `key`; `launch = "…{screen}…"`. Edits keep comments and order
  (`toml_edit`); files read again when they change.
- Three places, in order Project → named Sets used here → My commands; a name taken twice is the
  first's, the dock says "Hidden here by …".
- Named Command Sets: create, Projects they are used in, "Runs on" Devices or `#tags`, Delete;
  Move to another Set, Delete of a command; ⌘Z undoes. Export file…, Import… / drop a `.toml`
  are in the code (`dock.rs:300`, `:574`) but no test presses them: not checked.
- Steps: `/other` nested (depth 4), shell steps, `{args}`, `{1}`…`{9}`, `{name}` values,
  `{device}`, `{user}`; a failing step stops the rest; output streamed, colors carried.
- Commands dock: click edits, double click runs in the Commands tab; Pin/Unpin.
- Commands tab: form saves as you type, bad name said in the head; result view with Run again,
  Copy, Copy all; "Run on" (connected first, Esc runs nothing), one Device runs at once, a Set's
  Runs on limits the list, none says why; a Device not connected is connected quietly, sign-in
  asked in the result view, let go when the tab closes; Run again keeps Device and values;
  `/bookmark` `/clear` `/help` skipped with a note.
- Terminal: `/` list filtered by letters, `/help`, `/clear`, `/launch`, project commands,
  `!shell`, "N new lines in …" link, pins above the prompt and their menu, a command's Shortcut,
  history ↑↓ for the run only; runs on the Log Space's own Device, not the dock's.
- Command Palette lists Terminal Commands with their Shortcut; MCP `run_command` refuses them
  (by design until agent-group-mcp 6.4).

## Not working / not there (tickets)

| # | Ticket | Kind |
|---|---|---|
| 01 | Stop does not stop the command on the Device | **resolved** |
| 02 | Device Variables not implemented | **resolved** |
| 03 | Per-command Connection Types and "ask before running" not implemented | **resolved** |
| 04 | Required values not checked, optional never asked, `{user}` asked as a value | **resolved** |
| 05 | Built-in names cannot be taken, CONTEXT.md says they can | **resolved** |
| 06 | Agent values must be shell-quoted before Terminal Commands run over MCP | **resolved** (agent-group-mcp 6.4, `safe_word`) |
| 07 | main does not compile: `SpaceRow` has no `made_by` | **resolved** (33cd589) |
| 08 | An agent's word at the start of a step can still pick what runs | **resolved** |
| 09 | Two different "Runs on"; Connection Type boxes that do nothing | **resolved** |
| 10 | "Run /x?" answered by Enter/Esc pressed elsewhere; says too little | **resolved** |
| 11 | A Device Variable takes a value's place: typed words land elsewhere | **resolved** |
| 12 | The Variables field drops a bad line without saying so | **resolved** |
| 13 | A step that never ends locks the Terminal (no Stop) | **resolved** |
| 14 | Same command, different behaviour in Terminal and Commands tab | **resolved** |
| 15 | list_commands says a command that asks is runnable | **resolved** |
| 16 | An agent may set a Device's Variables (Allow devices) | **resolved** |
| 17 | The form warns on a value after sh -c / sudo | **resolved** |

Already ticketed elsewhere: `.scratch/ui-tokens-layout-shift/issues/24` rows 3–7 (Edit/Result
button width, value rows, Terminal "(offline)" prompt, pins wrapping, Save as command form) are
still open; rows 1–2 fixed in 1f9c222. agent-group-mcp 6.4 and 7.5 (Terminal Commands over
MCP, `list_commands` with `args`) are not done.

## Test run

Run on 2026-12-14 in a throwaway worktree at b86cc40, with ticket 07's two-line fix applied there
only (main does not compile without it):

- `--lib`: 291 passed, 3 ignored (probes)
- `tests/commands.rs`, `tests/terminal.rs`, `tests/palette.rs`, `tests/terminal_live_batch.rs`: all pass

Not run: the sshd tests, the full suite. Not tested anywhere: Stop, Export file…, Import….

### Re-check 2026-12-14 at 369a7f8

- `--lib`: 297 passed, 3 ignored, 1 failed: `picker::tests::lists_folders_first_and_keeps_recent`
  (not Commands; passes twice alone, so it looks like an env race: it sets `LOG_NSH_CONFIG_DIR`
  while other tests run).
- `tests/commands.rs`, `terminal.rs`, `palette.rs`, `terminal_live_batch.rs`, `mcp_agent_group.rs`,
  `mcp_server.rs`: all pass.
- 06 and 07 fixed. 01–05 not changed; 01 and 04 matter more now that agents run Terminal Commands.

### Implemented 2026-12-15 (merged 6766d54)

Four agents in parallel (01; 04+08; 02; 03), merged in `claude/commands-review`, 05 in CONTEXT.md
(5b44422). Tests at the merge: `--lib` 310 passed; `commands`, `device_variables`, `devices`,
`terminal`, `palette`, `settings`, `mcp_agent_group`, `mcp_server` pass. `no_literals` fails on
`diagnostics.rs:575` and `mcp/state.rs:129, :359`, files these branches do not touch (already on
main). What each left open is in its ticket's Comments.

### UX tickets implemented 2026-12-15 (merged c7c5d2be)

Three agents in parallel (10+13; 11+14; 09+12), merged in `claude/commands-ux`. Fixed at the merge:
two expectations of 14 met 09's "runs nowhere"; `gen` (reserved in edition 2024) renamed; the
question's Run asks for the focus when its row is built (Enter in the Terminal's field asked while
the field was going); the focus test moves on with Tab. Tests: `--lib` 317 passed; `commands`,
`terminal`, `terminal_ask_stop`, `terminal_live_batch`, `device_variables`, `devices`, `palette`,
`settings`, `mcp_agent_group`, `mcp_server` pass; `no_literals` fails only on `diagnostics.rs`
and `mcp/state.rs` (as on main before). Not checked in the real app.

### Decisions 2026-12-15 (user)

- Kept as built: built-in names cannot be hidden; a Device Variable wins over a typed value; `ask` asks every time (Run again too) and agents never run such a command; MCP past `timeout_s` stops the command.
- Stop and ⌃C stop every Terminal run in flight (kept).
- New tickets: 15 (list_commands marks `ask` not runnable), 16 (agents set Device Variables with Allow devices), 17 (form warns on a value after `sh -c` / `sudo` …; agents still run it).

### Tickets 15-17 (2026-12-15, merged 8c1cab50)

Built by one agent with devices-review 04, 12-14 in `claude/round-1215`. Per the user, not built or tested
before the merge and push: run `--lib`, `agent_commands`, `commands`, `mcp_server` to check.
