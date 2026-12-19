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
- [ ] 3.4 Terminal Log Space source: Runs as Generations, start and exit Breaks, Arrival Time per Generation rule, Received Row Order — core done (`terminal/source.rs`: Marker Breaks, Generations, Arrival Time per read); the app side (Follow, SourceSpec, held.rs rules) is open
- [ ] 3.5 Cache file per Terminal Log Space, Live Window cap dropping whole Runs, deleted on quit, at start (crash leftovers), by Clear and by removal; Clear with Undo
- [ ] 3.6 Per-Log-Space command history (100, this run of the app only, never written) and pinned lines (kept across restarts) — core done (`terminal/history.rs`: History, Pins); the app side (per-Log-Space state, saving pins) is open

## 4. App: Terminal button and Log Terminal panel (`crates/log_nsh`)

- [ ] 4.1 "Terminal…" in the this-computer section of the Open picker: no question, home folder, panel open with the focus; extra line in "Follow output of a program…"
- [ ] 4.2 "Terminal" button in place of Sources (Sources only once a file is added); floating panel dropping from it over the Main View, normal and maximized sizes (⌃⇧`), size remembered app-wide, stays open on clicks in the Main View
- [ ] 4.2a Extract the Device Terminal's input (prompt, line editor, ↑↓ history, Tab completion, pinned chips) into one component used by both terminals
- [ ] 4.2b Panel content: prompt from OSC 7, state, pending line, Stop, chips; no output lines
- [ ] 4.2c Blinking button while collapsed and the program waits for input (pending line, 1 s quiet); amber and still with Reduce Motion
- [ ] 4.2d Name after the running command, "Terminal" before the first, kept when idle, never changed after a rename
- [ ] 4.3 Raw key mode while a command runs; Esc, ⌘-shortcuts and ⌃` kept by the app; ⌃Z refused with a note; nothing typed in raw mode stored
- [ ] 4.4 Focus: ⌃` opens / focuses / collapses; Esc gives the focus back and leaves the panel open; the focused input counts as a text field for one-letter shortcuts
- [ ] 4.5 Full-screen note; "no command marks" note; "Save <host> as an SSH Device" hint opening Add Device prefilled
- [ ] 4.6 Stop button; "Shell stopped · Enter to start" after reopen
- [ ] 4.7 "Add source…" on a Terminal Log Space offers this computer's files with Follow on; one Log Terminal per Log Space

## 5. Lifecycle and agents

- [ ] 5.1 Running command: reads while a tab is open, never Warm/Dormant, Watch sign with tooltip; idle shell follows rule 44 and ends when Dormant
- [ ] 5.2 Closing the last tab and quitting stop the shell and command at once, no question; stop group / Job Object; report a leftover process at next start (macOS crash)
- [ ] 5.3 MCP: no Command reaches the Log Terminal; test that fails if one is registered; read access to lines unchanged

## 6. Verify

- [ ] 6.1 Run the tests related to the new modules (`cargo test --test <name>`), never a full build
- [ ] 6.2 GUI smoke on macOS: `npm run dev`, ⌃C, `docker logs -f`, `flutter run` with `r`, `htop` refused, `ssh` hint
- [ ] 6.3 GUI smoke on the Windows Cloud PC with PowerShell 7 and 5.1

## 7. Archive

- [ ] 7.1 Sync the `terminal-log-space` spec into `openspec/specs/`
- [ ] 7.2 Replace "the app runs no command on This Computer" in the `this-computer` capability (or its archived spec) with the Log Terminal exception; keep "Follow output of a program"
