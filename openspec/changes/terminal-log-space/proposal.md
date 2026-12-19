## Why

To read a program's output today the user runs it in their own terminal with `2>&1 | tee -a file` and follows that file (ADR-0032). It works, but it is the slowest part of the daily loop: listening to service A, stopping it, then listening to service B means two windows and a file per program. The market research (`docs/research/log-access-paths-by-connection-type.md`, `connection-type-coverage-vs-log-nsh.md`) shows the paths the app has no Device for (`docker logs`, `kubectl logs`, cloud CLIs, dev servers, `flutter run`) all run as commands on the user's own computer. One general entry, a Log Space with a terminal whose output is the log, reaches every one of them without an integration per tool. The user decided on 2026-12-19 that this is worth reversing ADR-0032 for.

## What Changes

- **Terminal Log Space.** A new entry in the this-computer section of the Open picker, "Terminal…", makes at once, with no question and in the home folder, a Live Log Space with a **Log Terminal**: a shell on This Computer whose commands' output becomes the log lines of the Log Space. Typing `npm run dev`, `docker logs -f api`, `flutter run`, `kubectl logs -f …` or `ssh host tail -F …` shows its output in the Main View, with Filter, Search, Bookmarks and everything else.
- **A "Terminal" button and a floating panel.** The top bar has a "Terminal" button where a Live Log Space has Sources (Sources appears beside it once a file is added). It opens a panel that drops down over the top of the Main View and covers it, in a normal or a maximized size (maximized is only bigger, for typing). Collapsed, only the button is left; it blinks while the program waits for input. The Log Space is named after the command it runs; the user can rename it.
- **The Log Terminal shows no log.** The panel shows only: the prompt and the line being typed (input shared with the Device Terminal: history, Tab completion, pinned chips), history with ↑ ↓, the state of the running command ("npm run dev · running · 1,234 lines · ⌃C to stop", "exit 0", "stopped · exit 130"), and the last line the program printed with no newline yet (`Password:`, `(y/n)`, `Press r to hot reload`).
- **Keys go straight to the program.** While a command runs and the Log Terminal has the focus, every key is sent to it through a pty: ⌃C, `r`, `R`, `q`, `y`, Enter. Esc gives the focus back to the Main View.
- **Each command is a Run, and stopping it never clears.** A command starts a new Generation with a Break naming it ("▶ npm run dev · ~/app"); its end adds a Break with its exit ("exit 0", "stopped · exit 130"). The lines stay. Only Clear removes them, with Undo.
- **Output only.** Shell integration (OSC 133 prompt marks) tells the prompt and the typed line apart from the output, so only the output reaches the log. ANSI codes are removed, a line rewritten with `\r` keeps its last form, and a full-screen program (alternate screen: `vim`, `htop`) is not logged: the strip says to use a terminal of the user's own.
- **Two terminals, two jobs.** The Terminal of the Bottom View stays what it is: a shell for working with a Device, whose output is not log. The Log Terminal is a source of the Log Space. They look different and are opened differently.
- **Device stays the full way in.** The Log Terminal is the general entry; SSH, ADB and Docker Devices keep history, Load more, reconnect, several files merged by time and Clock Offset. Running `ssh` in the Log Terminal offers "Save prod-2 as an SSH Device".
- **Nothing is kept across restarts.** Lines and command history last for this run of the app; closing the last tab or quitting stops the command at once, without asking. A Terminal Log Space may also follow Local Live Files.
- **Agents cannot type into it.** The MCP server reads the lines of a Terminal Log Space but cannot start, type into, restart or stop its commands. Nothing runs by itself when the app opens.
- **BREAKING (domain):** ADR-0032's "the app runs no command on this computer" is replaced by a new ADR (0039, draft): the app runs on this computer only the commands the user types into a Log Terminal. This Computer is still not a Device. "Follow output of a program…" is removed (2026-12-19): "Terminal…" replaces it.

## Capabilities

### New Capabilities
- `terminal-log-space`: making a Terminal Log Space from the Open picker; the Terminal button and floating panel (two sizes, blinking, focus and keys), the name, the input shared with the Device Terminal, state and pending line; one shell per Terminal Log Space through a pty with shell integration; output only (OSC 133, ANSI, `\r`, alternate screen, shells without integration); Runs, Breaks, Arrival Time, Clear; lifecycle (never starts by itself, closing and quitting stop at once, Dormant, nothing kept across restarts); Local Live Files beside the Log Terminal; agents; the "Save as SSH Device" hint.

### Modified Capabilities
- None in `openspec/specs/`. The `this-computer` capability (still in the unarchived `this-computer` change) says the app runs no command on This Computer; its "Follow output of a program" requirement was replaced on 2026-12-19 by a requirement about the source waiting for a file, and the sentence about running no command is replaced when this change is archived (task 7.2).

## Impact

- **Domain:** new ADR-0039 superseding ADR-0032 for commands typed into a Log Terminal; `CONTEXT.md` gets Terminal Log Space and Log Terminal, and This Computer, Arrival Time, Terminal, Run and rule 44 / ADR-0026 exceptions change.
- **ADR-0025:** an explicit exception to "an agent may do what the user can": the Log Terminal is out of the MCP server's reach.
- **Code (later, by tasks):** a local pty session in `crates/log_core` (`portable-pty`, ConPTY on Windows), a VT/OSC filter that turns a pty byte stream into log lines and markers, shell-integration scripts for zsh, bash and PowerShell, a new Live source kind beside `RemoteCommandSource` and Local Live File, the Terminal button and Log Terminal panel in `crates/log_nsh`, the Open picker entry, MCP exclusions.
- **Dependency:** `portable-pty` (or an equivalent) is new.
- **Platforms:** macOS, Linux, Windows 10/11 including the user's Cloud PC (no GPU); the panel is plain text rows, nothing GPU-specific.
