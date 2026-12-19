## 1. Spike (answer before building; write results into design.md)

- [ ] 1.1 OSC 133 on zsh: inject through `ZDOTDIR` (app `.zshenv`/`.zshrc` sourcing the user's own), check A/B/C/D and OSC 7 with plain zsh, oh-my-zsh, Powerlevel10k (instant prompt) and Starship — zsh: plain and oh-my-zsh pass on macOS (`tests/terminal_shell.rs`); `PROMPT_SP` found and switched off; Powerlevel10k and Starship not installed, not tried
- [ ] 1.2 OSC 133 on bash ≥ 4.4 through `--rcfile` (PROMPT_COMMAND, PS0, PS1), with a user `PROMPT_COMMAND` already set; confirm macOS `/bin/bash` 3.2 falls back — macOS `/bin/bash` 3.2 falls back as designed; bash ≥ 4.4 script written, no such bash on this machine, not run
- [ ] 1.3 `portable-pty` on macOS and on Windows 10/11 (confirm it uses ConPTY; else pick another crate): spawn, resize, read, write, `try_wait`, `kill`, `process_id` — macOS verified (spawn, read, write, resize, kill, `process_id`, foreground group); Windows backend is ConPTY by its source, not run on Windows
- [ ] 1.4 PowerShell 7 and 5.1: prompt function for A/B/D, PSReadLine Enter handler for C, UTF-8 output; native program output code page — script `shell/pwsh.ps1` written, no PowerShell on this machine: not run
- [ ] 1.5 ⌃C as `0x03`: SIGINT to the foreground group on macOS/Linux; Ctrl+C event through ConPTY on Windows; exit code seen at D (130 on Unix) — macOS: `D;130`, forced kill `D;137`; Windows not run
- [ ] 1.6 Raw keys: `flutter run` takes `r`/`R` written to the pty without Enter; `npm`/`vite` `q`/`h` keys — `read -k 1` gets `r` without Enter; `flutter run` and `npm`/`vite` not run
- [ ] 1.7 Alternate screen detection with `htop`, `less`, `vim`; fish ≥ 4.0 native marks (check they are on by default) — `less` verified; `htop`, `vim` not run; fish not installed
- [ ] 1.8 Run on the Cloud PC (Windows 11, no GPU): panel drawing and ConPTY

## 2. Domain docs

- [x] 2.1 Finish ADR-0039 from the draft with the spike results; mark ADR-0032 superseded for the Log Terminal
- [x] 2.2 `CONTEXT.md`: add Terminal Log Space and Log Terminal (with _Avoid_), change This Computer ("runs only what is typed into a Log Terminal"), Arrival Time (also Log Terminal lines), Terminal (_Avoid_ Log Terminal), Run, the ADR-0026 exception, Keymap (focused Log Terminal counts as a text field)
- [x] 2.3 ADR-0025 note: the Log Terminal is out of the MCP server's reach

## 3. Core: pty session and stream filter (`crates/log_core`)

- [x] 3.1 Local pty session: start the login shell in a folder with injected integration, resize, write keys, stop (⌃C, then group kill / Job Object after 2 s, restart in the same folder)
- [x] 3.2 Stream filter: OSC 133 regions, OSC 7 folder, drop outside C…D, strip ANSI, `\r` rewrite, Backspace, pending line, alternate screen on/off, UTF-8 replace, Line Size Limit; unit tests with recorded byte streams per shell
- [x] 3.3 Fallback for shells without marks: each line as `<shell> -c` in its own pty, `cd` tracking, one-time note
- [x] 3.4 Terminal Log Space source: Runs as Generations, start and exit Breaks, Arrival Time per Generation rule, Received Row Order — core (`terminal/source.rs`) and app: `Follow::Terminal`, `SourceSpec::Terminal` (round trip tested), `held.rs` Breaks (tested), a Terminal's lines never leave on `sleep()`
- [x] 3.5 Cache file per Terminal Log Space, Live Window cap dropping whole Runs, deleted on quit, at start (crash leftovers), by Clear and by removal; Clear with Undo — the Remote Cache of a Remote Command is reused (`CacheTarget::Command`), so quit/start deletion is its existing mechanism (not tested for a Terminal in particular); `whole_runs` and Clear + ⌘Z (`Undo::Cleared`) unit-tested in `held.rs`; Arrival Times of lines put back by Undo are not restored
- [x] 3.6 Per-Log-Space command history (100, this run of the app only, never written) and pinned lines (kept across restarts) — core (`terminal/history.rs`) and app: history per Log Space in `live/terminal.rs`, pins in `SourceSpec::Terminal` (round trip tested; pin and chip run tested in `tests/terminal_log_space.rs`) — SUPERSEDED 2026-12-19 (D3, D10): the app keeps no history and has no pins; `History` is unused, the saved `pins` stay in the file unread

## 4. App: Terminal button and Log Terminal panel (`crates/log_nsh`)

- [x] 4.1 "Terminal…" in the this-computer section of the Open picker: no question, home folder, panel open with the focus; extra line in "Follow output of a program…" — picker entry tested; the extra line (`prog-terminal`) is written, not pressed in a test
- [x] 4.2 "Terminal" button in place of Sources (Sources only once a file is added); floating panel dropping from it over the Main View, normal and maximized sizes (⌃⇧`), size remembered app-wide, stays open on clicks in the Main View — button, panel, collapse and the size toggle run in the headless test; the maximized panel's measured size, ⌃⇧` itself and "Sources beside it once a file is added" are not tested
- [x] 4.2a Extract the Device Terminal's input into one component used by both terminals — DROPPED 2026-12-19: the Log Terminal now takes keys straight to the shell (D3) and has no input of the app's; only Stop (`term_input::stop_button`) is shared
- [x] 4.2b Panel content: the shell's screen (prompt and line drawn by the shell), state, pending line, Stop; no output lines — changed 2026-12-19 (D3): no chips, the prompt is the shell's
- [x] 4.2c Blinking button while collapsed and the program waits for input (pending line, 1 s quiet); amber and still with Reduce Motion — the blink/amber rule is `terminal_ui::amber`, unit-tested (blink halves, Reduce Motion), `waits_for_input` unit-tested in core; the timer and the drawn button were not watched in a GUI test (6.2)
- [x] 4.2d Name after the running command, "Terminal" before the first, kept when idle, never changed after a rename — named after the command tested; `name_by_hand` after a hand rename is written, not tested
- [x] 4.3 Keys straight to the shell at the prompt and while a command runs; ⌘-shortcuts and ⌃` kept by the app — changed 2026-12-19 (D3): Esc and ⌃Z are the shell's; typed text and ⌃D tested with `cat`, Tab, ⌃U and Esc tested at the prompt
- [x] 4.4 Focus: ⌃` opens with the keys in the screen and collapses an open panel; the Open picker hides the panel — changed 2026-12-19 (D4): no Esc rule, no "open without the focus" step; tested
- [x] 4.5 Full-screen note; "no command marks" note; "Save <host> as an SSH Device" hint opening Add Device prefilled — hint chip tested in the GUI (appears for an unknown host, opens Add Device, closes without saving, offered once per host); the words of the full-screen / no-marks / stopped / note texts are unit-tested (`status_text`, `note_text`); a real full-screen program and a shell without marks were not run in a GUI test; "prefilled" is checked by `ssh_target` parsing in core, not by reading the dialog's fields
- [x] 4.6 Stop button; "Shell stopped · Enter to start" after reopen — Stop tested (Run ends, lines stay, Break says stopped); a Terminal Log Space that went Dormant shows the stopped status when chosen again and its next command runs in the folder it was in (`terminal_log_space_lifecycle`); reopening after an app restart (saved file) is covered by the `saved.rs` round trip, not by a restart test
- [x] 4.7 "Add source…" on a Terminal Log Space offers this computer's files with Follow on; one Log Terminal per Log Space — a file followed into a Terminal Log Space shows its line beside the Runs, Sources shows beside the Terminal button, the one Log Terminal stays (tested through Open Files → Follow, into this Log Space)
- [x] 4.8 (2026-12-19) Keys straight to the shell: `log_core` screen buffer (what is read outside C…D, cleared at A) with `TerminalLink::read_display`, `Control::Keys` at the prompt too, the command line with the C mark (zsh, PowerShell, bash untried), app editing of the line in no-marks mode; app: the panel's screen is `nsh_base::Terminal`, `Data` → `Control::Keys`, `Resize` → `Control::Resize`; input field, raw mode, pins, history and the `/bin/sh` Tab completion removed — core tests `keys_go_straight_to_the_shell_and_only_the_prompt_reaches_the_screen`, `the_screen_shows_what_was_typed_…`, `a_stopped_shell_starts_on_enter_…`, `a_shell_without_marks_has_its_line_edited_by_the_app`, filter test for the C payload; GUI `terminal_log_space` and `terminal_log_space_lifecycle` retyped through the screen. NOT tried: the bash ≥ 4.4 `history 1` in PS0, PowerShell, the screen on a real window (6.2), a wide completion menu in 8 rows, `Resize` when the panel is maximized (the pty follows the screen, not measured)


## 5. Lifecycle and agents

- [x] 5.1 Running command: reads while a tab is open, never Warm/Dormant, Watch sign with tooltip; idle shell follows rule 44 and ends when Dormant — tested: an idle shell ends when its tab goes Dormant (process gone, lines stay), a running command is not stopped when its tab is left and the tab shows the Watch sign (`Reason::Terminal` with its own tooltip text, `tab_bar.rs`); the tooltip text itself is not read by a test
- [x] 5.2 Closing the last tab and quitting stop the shell and command at once, no question; stop group / Job Object; report a leftover process at next start (macOS crash) — closing a tab ends a running program: tested (pid gone). A note (shell pid, line) is kept in `terminal-running/` while a command runs and goes when it ends (tested); at next start a note of a dead app whose shell still lives is said with its process id and taken away (tested with a real leftover process). Quit calls the same `stop_now` through `quit_caches` — the headless platform does not run quit hooks, so quit itself is not tested; Windows Job Object not done (1.8/6.3)
- [x] 5.3 MCP: no Command reaches the Log Terminal; test that fails if one is registered; read access to lines unchanged — test in `mcp/cmds.rs` (`list_and_run_commands`): the `log_terminal.` Commands equal `terminal::COMMANDS`, none is listed, none and `terminal.toggle` runs, the shell is untouched; reading lines is not changed by this work

## 6. Verify

- [x] 6.1 Run the tests related to the new modules (`cargo test --test <name>`), never a full build — `log_core` `terminal::` (39), `log_nsh` lib: held, saved, palette, mcp cmds; `terminal_log_space`, `this_computer`, `terminal`, `terminal_ask_stop`, `live_rule44`, `live_dormant_cache`, `live_watch`, `live_sources_ui_logic`, `open_picker`, `bottom_view`, `commands`: all passed
- [ ] 6.2 GUI smoke on macOS: `npm run dev`, ⌃C, `docker logs -f`, `flutter run` with `r`, `htop` refused, `ssh` hint
- [ ] 6.3 GUI smoke on the Windows Cloud PC with PowerShell 7 and 5.1

## 7. Archive

- [ ] 7.1 Sync the `terminal-log-space` spec into `openspec/specs/`
- [ ] 7.2 Replace "the app runs no command on This Computer" in the `this-computer` capability (or its archived spec) with the Log Terminal exception; keep "Follow output of a program"
