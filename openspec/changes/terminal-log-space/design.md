## Context

ADR-0032 (2026-12-15) removed the Local Command: the app runs no command on This Computer, and a program's output is followed through a file the user writes with `tee`. Its four reasons were per-OS shell and stop code, `flutter run` needing stdin, the agent hole of ADR-0025, and the program living on its own. `docs/research/local-shell-command-output.md` (2026-12-16) confirmed all four and named the conditions for a new ADR: user-started only, not visible to the MCP server, the user's shell environment, a process group / Job Object, and a pty if keys are wanted.

On 2026-12-19 the user chose a different shape from the old Local Command: not one command per source, but a **Log Space with a terminal**. The user types any command into it; its output is the log; ⌃C stops it and the next command follows below. The terminal itself shows no log. This design keeps every decision the user made that day (listed in the proposal) and answers the open questions.

Facts checked on official pages on 2026-12-19 are marked **[Checked]** with their source; conclusions of mine are **[Inference]**.

## Goals / Non-Goals

**Goals:**
- One general way to make any command's output on this computer a log: dev servers, `docker logs`, `kubectl logs`, cloud CLIs, `flutter run`, `ssh host cmd`, `adb logcat`.
- Switching from one command to the next in a second: ⌃C, type, Enter.
- Keys reach the running program (hot reload, y/n, `q`).
- Only the program's output is logged, clean: no prompt, no typed line, no ANSI codes, no progress-bar redraws.
- No line is lost when a command stops; only Clear removes lines.
- The two terminals are told apart at a glance.

**Non-Goals:**
- A terminal emulator. Full-screen programs (`vim`, `htop`, `less`, `top`) are refused with a note; the user's own terminal is for them.
- Replacing Devices. An interactive `ssh` session in the Log Terminal is logged as text, without what an SSH Device gives.
- Tab completion, job control (`&`, `fg`, `bg`), several commands running at once in one Log Terminal.
- A Stream column: a pty merges stdout and stderr.
- Terminal Commands (`/…`) in the Log Terminal, and any command from a Project's `commands.toml` running on this computer.
- Starting a program by itself, ever: on app open, on tab choose, on agent request.

## Decisions

### D1. Naming: Terminal Log Space and Log Terminal

The Log Space is a **Terminal Log Space**: a Live Log Space whose source is a **Log Terminal**. The word "Terminal" alone stays the Bottom View group of a Device (CONTEXT.md); the new surface is always called "Log Terminal" in the UI and the docs. *Alternatives:* "Run Console", "Command Strip" (do not say "its output is log"), reusing "Terminal" (the user asked for two clearly separate ideas).

### D2. The Log Terminal is a floating panel opened from a "Terminal" button on the top bar

Decided with the user on 2026-12-19 (grilling, Q4, Q9–Q11, Q15–Q18).

- **The button.** In a Terminal Log Space the top bar has a **Terminal** button where a Live Log Space has its **Sources** button. The **Sources** button appears beside it only once a Local Live File has been added (D16). Collapsed, the button is all there is of the Log Terminal: the word "Terminal", no command, no state.
- **The panel.** Pressing the button (or ⌃`) drops a panel down from under it, floating over the top of the Main View. It **covers the rows under it**; to read them the user collapses it again. Because it hangs from the top, the newest rows at the bottom of a following view stay visible. It is not a Bottom View group, cannot be dragged, resized by hand, moved to a column or opened in a window of its own; ⌘J does not touch it.
- **One size (decided 2026-12-19).** About 640 px wide, a screen of 3 rows (the prompt and two lines of a completion list) and, only when there is something to say or a command runs, the status row with Stop; small margins. There was a maximized size (⌃⇧` and a button); it is gone: it showed nothing more, and its width came out wrong when the rows were wider than the window. The pty is as high as the screen, so a program sees 3 rows.
- **What it shows.** The shell's screen (D3): its prompt and the line being edited, then the state of the running command ("npm run dev · running · 1,234 lines"), its pending line (`Password:`, `(y/n)`), Stop and the size. It never shows output lines.
- **It stays open** until the button or ⌃` collapses it. Making a Terminal Log Space opens it with the keys in its screen (D4).
- **Blinking.** While collapsed, the button blinks when the program waits for input: a pending line is there and no output came for 1 s. It stops when the panel is opened or the program prints again. With Reduce Motion on, the button turns amber and stays still instead. It shows nothing for "running" or "idle".

**An exception to "nothing floats over the window"** (CONTEXT.md, Bottom View; Inspector "never floating"), chosen on purpose: the Log Terminal is used in short bursts (type, ⌃C, `r`) and should not take room from the log in between. Recorded in ADR-0039.

The Device Terminal is unchanged: a Bottom View group (ADR-0034), with its prompt naming the Device. The two differ in place, shape and how they take input: the Device Terminal has the app's own input (so the app can suggest); the Log Terminal takes keys straight to the shell (D3). A Terminal Log Space has no Bottom View Terminal: it follows no Device (unchanged rule of the `terminal` spec).

*Alternatives:* a fixed strip between the Main View and the Bottom View (the first draft of this change; takes room from the log all the time); a Bottom View group (confuses the two terminals); anchored at the bottom of the Main View (covers the newest rows); draggable or a window of its own (the panel is the source of this Log Space and belongs beside it).

### D3. Keys go straight to the shell (changed 2026-12-19)

*Before:* the app drew its own line editor at the prompt (history, Tab, pinned chips) and sent keys raw only while a command ran. *Now* (the user's decision): the Log Terminal works as the Device tab's Shell does: what is typed goes **straight to the shell**, at the prompt and while a command runs. The app's own suggestions belong to the Bottom View Terminal, which keeps its app-owned input.

- **The screen.** The panel holds a terminal (`nsh_base::Terminal`, the one the Device tab uses). It shows only what the shell draws **outside a command**: from the start of the prompt (OSC 133 `A`) to the start of the output (`C`). That is the shell's own prompt (Powerlevel10k and Starship included), its line editor, its history and its completion menu. Everything from `C` to `D` is the log and is never drawn there. The screen is cleared at each `A`. The shell's greeting is drawn before the first prompt.
- **While a command runs** the screen keeps what was typed at the prompt, and keys go on to the shell: `r` to `flutter run`, ⌃C, ⌃D, a password at `Password:`. The pending line (`Password:`, `(y/n)`) is still told in the status row.
- **How it is built.** `log_core` has the actor feed the pty bytes to the filter one by one and keep those read while the filter is outside a command in a screen buffer (`DisplayBuf`, cleared at `A`); the app reads it with `TerminalLink::read_display` and writes it to the screen, and sends the screen's `Data` as `Control::Keys` and its `Resize` as `Control::Resize` (the pty is as big as the screen: 8 rows, as wide as the panel).
- **The command line comes with the mark.** Keys do not pass through the app, so the shell integration puts the line in the C mark (`OSC 133;C;<percent-coded line>`; zsh `preexec $1`, PowerShell's Enter handler, bash `history 1` in PS0 — bash ≥ 4.4 is still not tried here). The Run's name, the Log Space's name, the `ssh` hint and `waits_for_input` all use it.
- **A stopped shell** starts on Enter (any other key does nothing); the line typed before it was up is not kept.
- **A shell without marks** (macOS bash 3.2) cannot say where the prompt ends, so the app edits the line itself (typing, Backspace, ⌃C, Enter; no arrows, history or Tab), draws `This Mac ~ ›`, and runs each line on its own as before.
- **Gone with this change:** the app's input field, its raw mode (`new_text`, `FIELD_LAG`), ↑↓ history, Tab completion through `/bin/sh`, pinned chips (the `pins` of the saved source stay in the file, unused), Esc and ⌃Z handling (they are the shell's: ⌃Z suspends the command as in any shell). Full-screen programs (`vim`, `htop`) still do not draw: their output is the log's, and the status row says so.

### D4. Focus and keys

- ⌃` in a Terminal Log Space: collapsed → opens the panel with the keys in its screen; open → collapses it. (Elsewhere ⌃` opens the Device Terminal; a Terminal Log Space has none, so there is no clash.) The screen has no focus signal to ask, so there is no "open without the focus" step: a click in the screen takes the keys, a click in the Main View gives them back.
- Esc is the shell's (vi mode, a completion menu). The app keeps ⌘-shortcuts and ⌃`.
- One-letter Keymap shortcuts (`u`, `w`, `r`, `M`, `H`, `B`) work only while no text field has the cursor (Keymap rule); the screen counts as a text field, so `r` goes to the program, and in the Main View `r` keeps jumping to the next Break.
- The Open picker (a dialog) hides the panel while it is open.

### D5. One shell per Terminal Log Space, in a pty, with shell integration

The shell is the user's login shell (`$SHELL`, else the user database) on macOS and Linux, PowerShell 7 (`pwsh`) or else Windows PowerShell 5.1 on Windows, started in a pty (`portable-pty`; ConPTY on Windows) of 120×40 that follows the panel's width (the maximized width while maximized). It starts in the user's home folder, with no question asked when the Terminal Log Space is made (decided 2026-12-19); the user `cd`s from there. It runs as an interactive login shell, so `PATH`, nvm, pyenv, direnv and aliases are the user's own (the VS Code / Zed way the research describes).

**Shell integration** marks the regions of the stream with OSC 133 **[Checked: Windows Terminal, "Shell integration"]**: `A` prompt start, `B` command line start (end of prompt), `C` output start (end of command line), `D;<exit>` command end with its exit code. The app also asks for OSC 7 (current folder). The app adds the marks itself, without editing the user's files **[Inference, modelled on VS Code's "injecting arguments and/or environment variables" — Checked: VS Code, "Automatic script injection"; the exact mechanisms below are not stated on that page]**:
- zsh: `ZDOTDIR` set to an app folder whose `.zshenv`/`.zshrc` source the user's own and then add `precmd`/`preexec` hooks emitting A/B/C/D (the hooks of the Windows Terminal zsh snippet).
- bash ≥ 4.4: `--rcfile` an app file that sources `~/.bashrc` (and the profile for a login shell) and then sets `PROMPT_COMMAND`, `PS0` (C) and `PS1` (A, B, D) as in the Windows Terminal bash snippet, which needs bash 4.4 for C **[Checked]**. macOS's `/bin/bash` 3.2 has no `PS0`: treated as a shell without integration.
- PowerShell: `-NoExit -Command ". '<app script>'"`, a `prompt` function that emits D (exit from `$?`/`$LASTEXITCODE`), A and B, as in the Windows Terminal PowerShell snippet **[Checked]**; C from a PSReadLine `Enter` key handler **[Inference; the Windows Terminal page does not mention PSReadLine]**. The script also sets UTF-8 output (`[Console]::OutputEncoding`).
- fish ≥ 4.0 marks the prompt and output itself **[Checked: fish release notes 4.0.0, read as a summary]**; nothing is added but OSC 7 if missing.

**A shell without integration** (no marks seen within 2 s of the first prompt: nushell, csh, bash 3.2, an rc file that breaks the hooks) falls back to the rule the Terminal already has for non-POSIX shells: each line runs on its own as `<shell> -c '<line>'` in its own pty, in the folder of the last `cd` the app saw, and the panel says once "Your shell gives no command marks: each line runs on its own; `cd` is kept, `export` and aliases are not." Output, exit code and Runs then come from the process itself. *Alternative rejected:* logging everything between two Enters, which puts prompts in the log.

### D6. From pty bytes to log lines

A filter between the pty and the source, in `log_core`:
- Bytes outside C…D (prompt, typed line, rc output) are dropped, except that a line printed by the rc file at start is shown once in the panel.
- Inside C…D: CSI, OSC (other than 133/7), DCS and single ESC sequences are removed; SGR colours are dropped (the Syntax Highlight of the app colours lines). `\r\n` and `\n` end a line. A bare `\r` (progress bars, spinners) restarts the current line, so only its last form is kept. Backspace removes a character. Tabs stay. Invalid UTF-8 is replaced, as for files.
- A line becomes a log line when its newline arrives. The **pending line** (bytes after the last newline) is shown in the panel, not in the log; it is flushed into the log at D, or when the next newline comes. So `Password:` shows in the panel and becomes a log line only if the program ends the line.
- **Alternate screen:** `CSI ? 1049 h`, `? 1047 h` or `? 47 h` **[Checked: xterm ctlseqs, read as a summary]** stops logging; the panel says "Full-screen program (not drawn here) · Stop ends it" and keys still pass; the matching `l` resumes. Nothing drawn in the alternate screen is logged. **The app never ends the program by itself** (decided 2026-12-19, after trying it for an hour: killing is the user's call; the Stop button is there, ⌃C may not leave vim). The shell starts with `PAGER`, `GIT_PAGER` and `MANPAGER` set to `cat` (decided 2026-12-19), so `git log` and `man` print their text, which is the log, instead of opening `less`; `GIT_PAGER` wins over git's `core.pager`, and the user's rc file may still set its own.
- A line longer than the Line Size Limit is cut as file lines are.

### D7. Runs, Generations, Breaks, time

- A command (C to D) is a **Run** and starts a **Generation**: line numbers start at 1, like a Remote Command's Run (CONTEXT.md "Run").
- Its first row is preceded by a Break "▶ `<command line>` · `<folder>`"; its end adds a Break "exit 0", "exit 1", or "stopped · exit 130" when the user's ⌃C or Stop ended it. A command with no output still gets both Breaks, so every Run is visible.
- **Time:** each line gets an **Arrival Time** taken when the line is completed (exact to the read, no 250 ms polling), decided once per Generation at its first batch as ADR-0032 already says: a Generation whose first batch has recognised timestamps keeps them, and a line without one is a Continuation Line. `docker logs --timestamps`, `kubectl logs --timestamps` and frameworks with their own time thus keep the program's clock.
- Row Order: Received by default, as every Live Log Space (ADR-0036).
- Compare can cut a Terminal Log Space by its Runs (each Run is a natural candidate) **[Inference; Compare uses a Start Keyword today, so this is a later addition, not part of this change]**.

### D8. Stop, Clear, Undo

- ⌃C in raw mode sends `0x03`; on Unix the pty's line discipline turns it into SIGINT for the foreground process group **[Inference: standard termios ISIG behaviour; to confirm in the spike]**; on Windows ConPTY turns `0x03` into a Ctrl+C event **[Not stated on the Microsoft page read; spike]**.
- A **Stop** button shows on the panel while a command runs (removed on 2026-12-19, put back the same day: `vim` does not leave on ⌃C and the screen is not drawn for it). It sends `Control::Stop`: ⌃C, and if the command was still running 2 s later, Stop kills the foreground process group (Unix) or the shell's Job Object (Windows) and starts the shell again in the same folder, saying so in the panel; this is the Terminal's existing rule.
- Nothing about stopping removes lines. **Clear** (the Log Space's Clear, from its menu and the Command Palette) removes all lines and Breaks of the Terminal Log Space, with ⌘Z bringing them back; the shell and a running command are not touched.

### D9. Where the lines live

Lines are written to a cache file in the app's data folder, as a Remote Command's lines are written to its Remote Cache, so a chatty `docker logs -f` does not grow memory. The Live Window setting caps them per Terminal Log Space; when the cap is passed, the oldest Runs go first, whole. The cache lasts for this run of the app only (decided by the user, 2026-12-19): quitting deletes it, and the app deletes any left after a crash when it starts, so a reopened Terminal Log Space is empty. Not clearing on ⌃C keeps what was seen while the app runs; a restart is a clean start. Clear and removing the Log Space delete it too. *Alternative rejected by the user:* keep it across restarts.

### D10. History and saved commands (changed 2026-12-19)

The shell keeps its own history (its rc file says where). The app keeps none, and has **no pinned chips** any more: the `pins` of the saved Terminal source are kept in the file for older versions to read and not shown. *Why:* with the keys going straight to the shell there is no app line to pin, and the app's own suggestions are the Bottom View Terminal's.

### D11. Lifecycle

- **Nothing starts by itself.** Making a Terminal Log Space starts its shell (the user asked for it). Reopening the app or the Log Space does not: the panel says "Shell stopped · Enter to start" and the first Enter starts the shell and runs the line typed. ADR-0027's rule, kept.
- **While a command runs** the Terminal Log Space reads while any of its tabs is open and is never Warm or Dormant, as a Remote Command (ADR-0026's exception), showing the Watch sign with a tooltip.
- **Idle shell:** the tab follows rule 44; going Dormant ends the shell, keeping its folder for the next start.
- **Closing the last tab** of a Terminal Log Space and **quitting** the app stop the shell and any running command at once, without asking (decided by the user, 2026-12-19). Stopping uses the process group (Unix) or a Job Object with kill-on-close (Windows). After a crash on macOS children can be left running **[Checked in the research: no kill-on-parent-death on macOS]**; on the next start the panel says which command was running and its process id, if it still runs.

### D12. Agents and the MCP server

An agent with read permission reads a Terminal Log Space's lines like any Log Space. No permission level lets an agent make a Terminal Log Space, type into a Log Terminal, start, restart or stop its commands, or read its history. This is an explicit exception to ADR-0025's "within them it may do what the user can", recorded in ADR-0039; a test fails if a Command reaching the Log Terminal is registered for the MCP server. *Why:* log lines can read like instructions, and a command on this computer cannot be undone.

### D13. "Save as SSH Device" hint

When a command line starts with `ssh` and names a host that no saved Device has, the panel offers "Save `prod-2` as an SSH Device" as a small chip once per host and Log Space; it opens Add Device with the host, user and port from the line (and from `~/.ssh/config` through the existing import) and saves only on the user's OK. It says why in its tooltip: an SSH Device reads files with history, reconnects and has its own Terminal. Interactive `ssh` sessions in the Log Terminal are logged as plain text, remote prompts included (the remote shell has no marks); `ssh host 'tail -F …'` logs cleanly.

### D14. "Follow output of a program…" is gone

Removed 2026-12-19 (change `this-computer`): "Terminal…" does the same job in the app. A program that must outlive the app, or needs a full terminal, is run outside it with `… | tee -a <file>`, and its path is typed in the picker with Follow on; the tab waits for the file if it is not there yet.

### D15. Windows and the Cloud PC

ConPTY needs Windows 10 1809 or later **[From the research note, not stated on the Microsoft page read]**. The injected PowerShell script sets UTF-8 output; native programs writing another code page show as replaced characters, with a panel note the first time. Nothing is drawn with the GPU: the panel is text rows like the Terminal's console, so the Cloud PC (WARP) is not a concern beyond the usual.

### D18. The name of a Terminal Log Space

Its name on the sidebar and its tab is the command it runs ("npm run dev"), changed when another command starts; while the shell is idle it keeps the last command's name, and a new one with no command yet is "Terminal". The user can rename it; a name set by hand is never changed by the app again (decided 2026-12-19).

### D17. Libraries

What the repo already has (checked in the `Cargo.toml` files and lock files on 2026-12-19):
- `vte` 0.15 (direct dependency of `log_nsh`, used by `src/ansi.rs`): the escape-sequence parser. Its `Perform` trait gets every CSI, OSC and ESC, so the D6 filter (OSC 133, OSC 7, alternate screen, `\r`, stripping) is written on it. The filter lives in `log_core`, which adds `vte` at the same version: no new crate in the tree.
- `nsh-base`'s `VtEmulator` (a full emulator for the Device Shell) handles the alternate screen but reports only the title among OSCs, and emulates a screen; not used here (no emulator, D3).
- `tokio` for reading the pty off the UI thread; `libc` and `windows-sys` are in both lock files (through other crates) for `killpg` and Job Objects.

What is new: **`portable-pty`** (from WezTerm) for the pty on Unix and, to confirm in spike 1.3, ConPTY on Windows. Its `Child::kill` stops the direct child only, so stopping the whole group uses `libc::killpg` on Unix and a Job Object (`windows-sys`, Job Object features) on Windows, both made direct dependencies of `log_core`. If the spike finds its Windows backend unfit, the fallback is calling ConPTY through `windows-sys` directly. Nothing else is added: no terminal emulator crate (`alacritty_terminal`, `vt100`, `termwiz`).

## Risks / Trade-offs

- [Shell integration breaks on unusual rc files (prompt frameworks that overwrite `PROMPT_COMMAND`, Powerlevel10k instant prompt)] → fall back to D5's "each line on its own" with the note; spike tests oh-my-zsh, Powerlevel10k, Starship.
- [Environment differs from the user's terminal: a different folder means no direnv] → start in the home folder through a login interactive shell; "works in my terminal, not here" is still possible and is shown by the rc output line in the panel.
- [A chatty command floods the cache] → Live Window cap, oldest Runs dropped whole, as Remote Commands.
- [Secrets in output end up in a file on disk] → the cache lives in the app's data folder only while the app runs; quitting, Clear and removing the Log Space delete it; command history is never written; raw-mode keys are never stored.
- [A dev server is stopped by closing a tab or quitting without a question] → accepted by the user; the program can be run outside the app with `tee` and its file followed when it must outlive it.
- [macOS crash leaves children running] → shown at next start; documented.
- [`portable-pty` Windows backend not named on its docs page] → spike task 1.3 confirms ConPTY or picks another crate.
- [Users try full-screen programs] → refused with a clear note; their own terminal remains one ⌘Tab away.
- [The floating panel covers log rows] → accepted by the user; it hangs from the top so the newest rows stay visible, and it collapses with one key.
- [A blinking button is noise] → it blinks only while the program waits for input with the panel collapsed; Reduce Motion gives a still amber button.
- [Agent exception weakens ADR-0025's simple rule] → accepted on purpose; recorded in the ADR.

## Migration Plan

New feature; nothing to migrate. ADR-0032 is marked superseded for the Log Terminal and for "Follow output of a program…" (removed 2026-12-19); its Arrival Time part stays. `CONTEXT.md` is updated when the change is archived (tasks 7.x).

## Spike Results (2026-12-19, macOS)

Run against the code in `crates/log_core/src/terminal` with real shells in a pty (`tests/terminal_shell.rs`, `tests/terminal_session.rs`). Full list in ADR-0039. In short:

- zsh through `ZDOTDIR` works, with a clean rc file and with the user's oh-my-zsh. zsh's `PROMPT_SP` padding landed inside the output and is switched off by the injected `.zshrc`. Powerlevel10k and Starship: not installed, not tried.
- `/bin/bash` 3.2 gives no marks and falls back, as D5 says. bash ≥ 4.4: script written, no such bash here, untried.
- `portable-pty` 0.9 works for what D5/D8 need on macOS; on Windows its backend is ConPTY (read in the source, not run).
- ⌃C gives `D;130`; an ignored ⌃C is killed after 2 s (`D;137`) and the shell stays. The tty echoes `^C` into the output, so the source drops a `^C` line after Stop (D8 addition).
- Raw keys and the alternate screen (`less`) work. `htop`, `vim`, `flutter run`, `npm` not run; fish not installed.
- **D5 changed:** "no marks" is told by 2 s without any byte (10 s at most), not by 2 s after spawn, so a slow rc file is not taken for a shell without marks.
- PowerShell 7 and 5.1, ConPTY, the Job Object and the Cloud PC: not run.

## Decided Questions (user, 2026-12-19)

1. **Lines across restarts:** not kept; a restart empties every Terminal Log Space (D9).
2. **Quit and closing the last tab:** stop at once, no question (D11).
3. **Local Live Files in a Terminal Log Space:** allowed with "Add source…"; one Log Terminal per Log Space (D16).
4. **Default folder:** the user's home folder (D5).

### D16. A Terminal Log Space may also follow Local Live Files

"Add source…" on a Terminal Log Space offers this computer's files, Follow on, as for any Live Log Space of This Computer. The files and the Log Terminal's Runs share one timeline, in the Log Space's Row Order. A Terminal Log Space has exactly one Log Terminal; "Terminal…" always makes a new Log Space, and no Log Terminal is added to an existing Live Log Space.

## App representation (as built, 2026-12-19)

The representation did not change what the decisions above say; this is how the app holds them.

- **A Terminal Log Space is a Live Log Space of This Computer** whose source is `Follow::Terminal` (`device/remote.rs`), saved as `SourceSpec::Terminal { pins, folder }` (`saved.rs`). It sits beside Local Live Files (D16) in one `LiveSpace`; `LiveFile.terminal` holds the `TerminalLink`, and `FileInfo.terminal` hands the panel its `TerminalState`. Pins and the last folder are what `spaces.json` keeps; no line is.
- **Cache (D9):** the Remote Cache of a Remote Command is used as it is (`CacheTarget::Command`, key `…$terminal`), so "this run of the app only" comes with it: deleted at quit and swept at start. Clear empties it; removing the Log Space deletes it.
- **Live Window:** `LiveFile::keep_window` drops a Log Terminal's oldest lines up to the next Break (`whole_runs`), so Runs go whole; the Run that runs now goes by lines only if it is all that is left.
- **Clear and Undo (D8):** `LiveSpace::text_to_keep` takes the lines, Breaks and Generations before Clear, and `put_back` prepends them above what the command that still runs wrote since (`Undo::Cleared`). **Arrival Times of the lines put back are not restored.**
- **Idle shell and rule 44 (D11):** `watch::reads_while_open` is true for a Log Terminal only while a command runs; Dormant ends the shell (`terminal::end`) and keeps the folder, the lines stay in the cache. `sleep()` never drops a Terminal's lines (it sends no Checkpoint).
- **Name (D18):** `terminal::sync_name` renames after the running command from every new Info; `SpaceEntry.name_by_hand` (set by `actions::rename`) stops it for good.
- **Keys (D4):** ⌃` stays the Command `terminal.toggle`; on a Terminal Log Space it opens, focuses or collapses the Log Terminal (`bottom/mod.rs`). `log_terminal.toggle` is its palette entry (the user's only, below); there is no maximize Command any more.
- **Agents (D12):** `mcp::cmds` refuses every `log_terminal.*` Command and `terminal.toggle` while it would reach a Log Terminal, and `list_commands` does not list the former. A test over the whole registry fails when a `log_terminal.` Command is not in `terminal::COMMANDS` or is reachable.
- **(Superseded 2026-12-19 by D3) Shared input (4.2a), partly:** only the field with its look, Stop and the prompt row's height are shared (`term_input.rs`). The Device Terminal keeps its own history and chip state; the Log Terminal has its own history (`terminal::History`), pins and chips, written beside them.
- **(Superseded 2026-12-19 by D3) Tab completion:** Tab completes the last word with `term_shell::complete_local`, which runs the Device Terminal's `complete_alone` through `/bin/sh` in the Log Terminal's folder (a Terminal Log Space of This Computer has no ssh to ask). One name completes whole (a folder ends in `/`, a file gets a space); several put what they share in the line and open a list under the field (↑↓ move, Tab or a click takes one, Esc closes it, Enter runs the line). *Why:* the live shell is busy rendering marks and has no safe side channel; the cost is that aliases and functions defined in the user's rc file are not offered.
- **Leftover process (5.2):** while a command runs, `terminal-running/<app pid>-<space id>.txt` in the cache folder holds the shell's process id and the line; it goes when the command ends or the app quits. At the next start a note whose app is dead and whose shell is still alive is said once ("A command of the last run may still be running: … (process N)") and removed. The process id is the shell's (the pty's child), not the foreground program's.
