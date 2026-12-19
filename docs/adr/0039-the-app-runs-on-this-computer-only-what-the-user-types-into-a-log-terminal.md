# 0039. The App Runs On This Computer Only What The User Types Into A Log Terminal

> **Status: accepted (2026-12-19), spike partly done.** Decided with the OpenSpec change `terminal-log-space`; the spike ran on macOS only (see Spike results); the Windows and bash ≥ 4.4 parts are written and not yet run. Supersedes [ADR-0032](0032-the-app-runs-no-command-on-this-computer-program-output-is-followed-through-a-file.md) for commands typed into a Log Terminal; ADR-0032's Arrival Time stays; its "Follow output of a program…" was removed 2026-12-19.

## Context

ADR-0032 made the app run no command on this computer: a program's output is followed through a file the user writes with `tee`. Its reasons were per-OS shell and stop code, `flutter run` needing stdin, the agent hole of ADR-0025, and the program living on its own. `docs/research/local-shell-command-output.md` confirmed them and named the conditions for undoing it.

The daily loop it leaves is slow: listen to service A, stop, listen to service B, each in a second window with a file of its own. The research of 2026-12-19 (`log-access-paths-by-connection-type.md`, `connection-type-coverage-vs-log-nsh.md`) found that the paths the app has no Device for (`docker logs`, `kubectl logs`, cloud CLIs, dev servers, `flutter run`) all run as commands on the user's computer. On 2026-12-19 the user chose to reverse ADR-0032 in one shape: a Log Space with a terminal whose output is the log.

## Decision

**A Terminal Log Space has a Log Terminal, and only there does the app run commands on this computer.** "Terminal…" in the Open picker makes, with no question, a Live Log Space with one shell of the user's, in a pty, in their home folder. What the user types there runs; the output of each command is the log of the Log Space.

**The Log Terminal shows no log, and it floats.** A "Terminal" button on the top bar (where Sources is) opens a panel that drops over the top of the Main View: the prompt and the line being typed, history, Tab completion, the state of the running command, the last line printed without a newline, and Stop. It has a normal and a maximized size and stays open until the button or ⌃` collapses it; collapsed, only the button is left, blinking while the program waits for input. While a command runs, keys go straight to it (⌃C, `r`, `q`, `y`); Esc gives the focus back. This is a deliberate exception to "nothing floats over the window" (Bottom View, Inspector): the Log Terminal is used in short bursts and should not take room from the log in between. Its input is the same component as the Device Terminal's.

**Only the output is log.** OSC 133 shell-integration marks, added by the app at the shell's start without editing the user's files, separate prompt and typed line from output. ANSI codes are removed, `\r` rewrites keep the last form, and full-screen programs are not logged. A shell that gives no marks runs each line on its own.

**Each command is a Run and stopping never clears.** A Break names each command and its exit; ⌃C adds "stopped · exit 130" and the lines stay. Only Clear removes them, with Undo.

**Nothing starts by itself, and no agent reaches it.** Reopening the app or the Log Space starts no shell and no command (ADR-0027's rule). No MCP permission level lets an agent make a Terminal Log Space, type into a Log Terminal or start, restart or stop its commands. This is a stated exception to ADR-0025's "may do what the user can". Terminal Commands, and a Project's `commands.toml`, never run on this computer.

**This Computer is still not a Device.** It has no Connection Type, Settings or Bottom View Terminal. The Bottom View Terminal stays a shell for working with a Device, whose output is not log. Devices stay the full way in (history, Load more, reconnect, merged files, Clock Offset); the Log Terminal is the general one.

## Reasons

- **One entry reaches every local path** without an integration per tool, which no Device can.
- **The switch A → ⌃C → B is the daily loop**; in one panel it takes a second.
- **ADR-0032's reasons are answered, not ignored:** per-OS code is one pty crate plus three integration scripts; `flutter run` gets its keys through the pty; the agent hole stays closed by excluding the Log Terminal from the MCP server; a program that must outlive the app is run outside it with `tee` (the "Follow output of a program…" box was removed 2026-12-19).

## Considered Options

- **Keep ADR-0032 and add a wrapper CLI** (`logviewer run -- cmd`, the research's recommendation): keeps the app command-free but keeps two windows and a typed prefix per command. Rejected by the user for the daily loop.
- **The old Local Command, one per source** (ADR-0027): a source per command, no keys, no quick switch. Rejected.
- **A small terminal per command source**: superseded by one Log Terminal per Log Space, which covers it.
- **A full terminal emulator**: full-screen programs are not log; the user's own terminal does them better.
- **This Computer as a Device with a Bottom View Terminal**: mixes the two terminals the user wanted apart.
- **Let agents run saved commands**: rejected; a log line can read like an instruction, and a command on this computer cannot be undone.

## Consequences

- `CONTEXT.md` gets Terminal Log Space and Log Terminal; This Computer, Arrival Time, Terminal, Run, Keymap and the ADR-0026 exception change.
- A running command keeps its Terminal Log Space reading while a tab is open, like a Remote Command (ADR-0026).
- Lines are cached on disk for this run of the app only, capped by the Live Window; quitting, Clear and removing the Log Space delete them. Command history is never written.
- Closing the last tab or quitting stops the shell and its command at once, without asking; a program that must outlive the app is run outside it with `tee` and its file followed (the picker takes a path that is not there yet).
- A Terminal Log Space may also follow Local Live Files; it has exactly one Log Terminal.
- macOS gives no kill-on-parent-death: after a crash a program can be left running; the app reports it at the next start.
- stdout and stderr arrive merged through the pty: no Stream column.
- An interactive `ssh` session in the Log Terminal is logged as text, remote prompts included; the panel offers to save the host as an SSH Device.

## Spike results (2026-12-19, macOS arm64, zsh 5.9, `/bin/bash` 3.2)

What ran for real, in a pty, through the code of `log_core::terminal` (`tests/terminal_shell.rs`, `tests/terminal_session.rs`):

- **zsh through `ZDOTDIR`:** the marks A/B/C/D and OSC 7 arrive, with a clean rc file and with the user's own oh-my-zsh (robbyrussell); output is exactly the command's. *Found:* zsh prints its `%` end-of-line padding (`PROMPT_SP`) before the `precmd` hooks when output did not end in a newline, which lands inside the output; the injected `.zshrc` unsets `PROMPT_SP`. Powerlevel10k and Starship are not installed here: not tried.
- **bash:** `/bin/bash` 3.2 reads the app's `--rcfile`, adds no marks (no `PS0`), and the session falls back to one line per process. The bash ≥ 4.4 script (`PROMPT_COMMAND`, `PS0` with the assignment before the C mark, `PS1`) is written but there is no bash ≥ 4.4 on this machine: untried.
- **`portable-pty` 0.9:** spawn, read, write, resize, `process_group_leader`, `kill` and `process_id` work on macOS. Its Windows backend is ConPTY (`win/conpty.rs`) and its `Child::as_raw_handle` gives the handle the Job Object needs (read in the source); not run on Windows.
- **⌃C:** `0x03` on the pty is SIGINT to the foreground group; the shell then reports `D;130`. A command that ignores it is killed with `killpg(SIGKILL)` after 2 s (`D;137`) and the shell stays. *Found:* the tty echoes the key as `^C` into the output; the source drops a `^C` line after Stop.
- **Raw keys:** a key written without Enter reaches the program (`read -k 1`). `flutter run` and `npm` were not run.
- **Alternate screen:** `less` sets `?1049h`, nothing it draws is logged, `q` leaves it. `htop` and `vim` were not run; fish is not installed.
- **No marks:** told by quiet, not by a fixed 2 s after spawn: a shell with no mark after 2 s without any byte (10 s at most) gives none. A slow rc file that keeps printing is not mistaken for one.
- **Typed echo:** the tty echoes what is typed while a command runs, which ends the line of a question (`Continue? (y/n) y`); it is kept, as in a terminal window.
- **Not done:** PowerShell 7 and 5.1 (the script is written, untried), ConPTY and the Job Object on Windows, the Cloud PC.

## Amendment 2026-12-19: keys go straight to the shell

The first version drew the app's own line editor at the prompt and sent raw keys only while a command ran. The user decided the Log Terminal should work as the Device tab's Shell does: **keys go straight to the shell**, at the prompt too. The panel's screen is a terminal that shows only what the shell draws outside a command (the prompt and the line being edited); what a command prints is the log and is never drawn there. "No terminal emulator" in the Consequences above holds for the log (the filter still strips escapes and rewrites lines); the panel's screen uses the emulator the Device tab already has. The app's custom suggestions stay in the Bottom View Terminal. See design D3, D4 and D10.

