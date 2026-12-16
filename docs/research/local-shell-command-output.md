# Running a program through the user's shell on This Computer and reading its output

## Question

Is it sound for log_nsh to start a program through the shell that is already on this computer (`$SHELL` on macOS and Linux, PowerShell or `cmd` on Windows) and read its stdout and stderr as a live log source, the way a Remote Command is read on an SSH Device?

This asks for the thing [ADR-0032](../adr/0032-the-app-runs-no-command-on-this-computer-program-output-is-followed-through-a-file.md) removed on 2026-12-15. The note weighs the question against that decision. It does not assume the decision is right or wrong.

Conventions:

- Sources were read on 2026-12-16. Each claim links its source.
- **[Inference]** marks what I conclude, not what a source says.
- Capitalised terms (This Computer, Local Live File, Arrival Time, Remote Command, Run, Generation, Terminal, Terminal Command, Live Log Space) come from `CONTEXT.md`. "Local Command" is the removed term from ADR-0027; I use it here for the idea under discussion.
- Adjacent notes: `docs/research/devices-sources-commands-concept-model.md` §10.5 and §11 (where the user chose "the app runs no command here").

## Verdict

**Feasible, yes. Cheap, no. And it reverses ADR-0032, so it needs a new ADR, not a code change.**

- Starting `$SHELL -l -c '<command>'` and reading two pipes is about a hundred lines of Rust; the repo already has the pieces (`spawn_detached` with `process_group(0)` and Windows creation flags in `crates/log_nsh/src/device/browser_launch.rs`; the stdout/stderr split and Runs in `crates/log_core/src/live/command.rs` and `remote/session.rs`).
- What costs more is everything around it, and it is the same list ADR-0032 gave as its reasons:
  1. **Environment.** An app opened from the Dock does not have the terminal's `PATH`. Running through a login shell fixes most of it, but the user's profile files then run on every Run, can be slow, can print, and differ between zsh, bash, fish and PowerShell (§1).
  2. **Pipes are not a terminal.** Many programs hold back output and drop colours when stdout is a pipe, and a pipe gives no keyboard: `flutter run` loses `r`/`R`. Fixing that means a pty (ConPTY on Windows), which is a terminal emulator's worth of work (§2).
  3. **Stopping everything it started** needs a process group on Unix and a Job Object on Windows; if the app crashes, children can be left running (§3).
  4. **Windows** adds quoting rules per shell and UTF-16 from PowerShell 5.1 (§4).
  5. **Agents.** A command the app can start is something an agent with "Allow control" (ADR-0025) can start; ADR-0032 removed that hole on purpose (§5).
- The tee-to-file way (ADR-0032) already gives most of the value: live lines, Arrival Time, the program living on after the app quits, and hot reload kept in the user's terminal. What it lacks is one-click start and a Stream column for stderr (§6).

**Recommendation (§7):** keep ADR-0032. If one-click start becomes a real need, the cheapest step that keeps ADR-0032's reasons is a small wrapper CLI (`logviewer run -- flutter run`) that the user runs in their own terminal: it passes the terminal through to the program and writes a copy of the output, with stream and time, to a file the app follows. Only if that is not enough, write a new ADR for a user-started, pty-backed Local Command that no agent can start.

## 1. Starting a program through the user's shell

### 1.1 What login and interactive shells read

- zsh reads `.zshenv` always, `.zprofile` for a login shell, `.zshrc` for an interactive shell, then `.zlogin` for a login shell ([zsh manual §5.1 Startup/Shutdown Files](https://zsh.sourceforge.io/Doc/Release/Files.html)). So `zsh -l -c cmd` reads `.zshenv` and `.zprofile` but **not** `.zshrc`; `zsh -i -c cmd` reads `.zshrc` but not `.zprofile`.
- bash as a login shell reads `/etc/profile` then the first of `~/.bash_profile`, `~/.bash_login`, `~/.profile`; an interactive non-login shell reads `~/.bashrc`; a non-interactive shell reads only `$BASH_ENV` ([Bash Reference Manual §6.2 Bash Startup Files](https://www.gnu.org/software/bash/manual/html_node/Bash-Startup-Files.html)).
- **Consequence:** where the user put `PATH` changes decides whether `-l` alone is enough. Tools such as nvm, pyenv or Homebrew setup are often in `.zshrc`, so editors use `-l -i` (below). [Inference] `-i` without a terminal also runs prompt setup and plugins written for a human, and some print or wait for input.

### 1.2 Apps opened from the Dock do not have the terminal's environment

- An app started from the Dock, Finder or Spotlight is started by launchd, not by a shell, so it gets launchd's environment, not what `.zshrc` sets ([`launchctl(1)`, `setenv` subcommand](https://keith.github.io/xcode-man-pages/launchctl.1.html); Zed docs below say the same in plain words).
- **VS Code** solves it by starting the user's shell as a login, interactive shell once and reading the environment it prints, with a timeout (setting `application.shellEnvironmentResolutionTimeout`, 10 s by default) and an error "Unable to resolve your shell environment" when the profile is slow or fails ([source `src/vs/platform/shell/node/shellEnv.ts`](https://github.com/microsoft/vscode/blob/main/src/vs/platform/shell/node/shellEnv.ts); [VS Code FAQ, "Resolving shell environment fails"](https://code.visualstudio.com/docs/supporting/faq#_resolving-shell-environment-fails)).
- **Zed** does the same: started from the Dock it runs a login shell in the home folder, takes its environment for the whole app, and runs a second login shell in each project's folder so that `direnv`, `asdf` and `mise` hooks apply; started from the `zed` CLI it takes the CLI's environment instead ([Zed docs, Environment Variables](https://zed.dev/docs/environment)).
- [Inference] So "use the shell on this computer" is the right way to get the user's `PATH`, and both editors show it works. Both also show the cost: a timeout, an error state, and per-project environment. A command typed into the app would run in an environment that can differ from the user's terminal (other folder, no `direnv`), and "it works in my terminal but not in the app" becomes a support question the tee way never has.

### 1.3 Which shell

- macOS and Linux: `$SHELL`, else the login shell from the user database. fish and nushell do not take `-l -c` text written for sh; the command has to be written in the user's shell's language or run through `/bin/sh -c` (losing the user's setup).
- Windows: there is no `$SHELL`. The choice is `cmd.exe /d /s /c`, Windows PowerShell 5.1 (`powershell.exe -NoProfile -Command`) or PowerShell 7 (`pwsh`), each with its own quoting (§4).

## 2. Pipes against a pty

### 2.1 Output held back on a pipe

- C stdio makes stdout line-buffered when it refers to a terminal and fully buffered otherwise ([`setvbuf(3)`, Linux man-pages](https://man7.org/linux/man-pages/man3/setvbuf.3.html); [glibc manual §12.20.1 Buffering Concepts](https://www.gnu.org/software/libc/manual/html_node/Buffering-Concepts.html)). Any C, C++ or libc-based tool that does not flush shows its lines in 4–8 KiB bursts or at exit.
- Python's stdout is line-buffered when interactive and block-buffered otherwise; `-u` or `PYTHONUNBUFFERED` turns that off ([Python docs, command line `-u`](https://docs.python.org/3/using/cmdline.html#cmdoption-u); [`sys.stdout`](https://docs.python.org/3/library/sys.html#sys.stdout)).
- Node writes stdout asynchronously to pipes on POSIX and synchronously to files and terminals ([Node.js docs, "A note on process I/O"](https://nodejs.org/api/process.html#a-note-on-process-io)); output is not held back, but `process.stdout.isTTY` is false, so colour libraries turn colour off.
- [Inference] The tee way has the same problem: `prog | tee file` is a pipe too. Here the two ways are equal; only a pty makes the program believe it writes to a terminal.

### 2.2 Colours and terminal checks

- Programs check `isatty(1)` ([`isatty(3)`](https://man7.org/linux/man-pages/man3/isatty.3.html)) to decide on colours, progress bars and prompts. On a pipe most drop ANSI colours; on a pty they emit them and the app must strip or draw them. [Inference] For a log viewer, no colour on a pipe is mostly fine.

### 2.3 stdin: the `flutter run` case

- Hot reload in `flutter run` is pressing `r` (and `R` for hot restart) in the terminal that runs it ([Flutter docs, Hot reload](https://docs.flutter.dev/tools/hot-reload)). A child with stdin closed or a pipe the app never writes to cannot take those keys.
- Flutter has a machine mode, `flutter run --machine`, that speaks JSON on stdin and stdout and takes `app.restart` (hot reload or restart) as a request; IDE plugins use it ([flutter_tools `doc/daemon.md`](https://github.com/flutter/flutter/blob/master/packages/flutter_tools/doc/daemon.md)). [Inference] An app could drive `--machine` for Flutter only, but that is a Flutter-specific integration, not "run a command".

### 2.4 pty options in Rust

- `std::process::Command` and `tokio::process::Command` give pipes only ([std `Command`](https://doc.rust-lang.org/std/process/struct.Command.html); [tokio `process`](https://docs.rs/tokio/latest/tokio/process/index.html)).
- `portable-pty` (from WezTerm) opens a pty on Unix and a ConPTY on Windows behind one API, and spawns a `CommandBuilder` in it ([docs.rs `portable-pty`](https://docs.rs/portable-pty/latest/portable_pty/)).
- Windows ConPTY (`CreatePseudoConsole`, Windows 10 1809 and later) gives a console to a child over two pipes; the host must read and draw VT sequences and resize it ([Microsoft Learn, Creating a Pseudoconsole session](https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session)).
- [Inference] With a pty, stdout and stderr arrive mixed in one stream (no Stream column), lines carry cursor moves and colour codes, and the app needs a VT parser to show them as log lines. The app already has a terminal view for the Device Shell over SSH (`ShellInput::resize` in `crates/log_core/src/remote/session.rs`), so the drawing part is not new; the local pty part and Windows ConPTY are.

## 3. Stopping the program and everything it started

- **Unix.** A shell running `npm run dev` starts children of its own. Killing the shell's pid leaves them running. The usual way is to start the child in its own process group (`CommandExt::process_group(0)`, or `setsid`) and stop the group with `kill(-pgid, SIGTERM)` then `SIGKILL` ([std `CommandExt::process_group`](https://doc.rust-lang.org/std/os/unix/process/trait.CommandExt.html#tymethod.process_group); [`killpg(3)`](https://man7.org/linux/man-pages/man3/killpg.3.html); [`setsid(2)`](https://man7.org/linux/man-pages/man2/setsid.2.html)). A child that makes its own group or session (some dev servers, `docker compose`) escapes it.
- **Windows.** The way is a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: every process in the job ends when the last handle to the job closes, which also covers the app crashing ([Microsoft Learn, `JOBOBJECT_BASIC_LIMIT_INFORMATION`](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_basic_limit_information); [Job Objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects)). The browser launch code already handles the opposite case, breaking out of a job with `CREATE_BREAKAWAY_FROM_JOB` and falling back when it is not allowed (`browser_launch.rs`, `spawn_detached`).
- **When the app crashes on macOS.** There is no kill-on-close for a process group. Children re-parent to launchd and keep running holding their ports. [Inference] Linux has `PR_SET_PDEATHSIG` ([`prctl(2)`](https://man7.org/linux/man-pages/man2/prctl.2.html)) but macOS has no equal, so a crash-proof stop needs a watchdog or a check on next start.
- **`kill_on_drop`.** In tokio, dropping a `Child` does not stop the process unless `kill_on_drop(true)` is set, and reaping of exited children is best effort with no guarantee of when ([tokio `Command::kill_on_drop`](https://docs.rs/tokio/latest/tokio/process/struct.Command.html#method.kill_on_drop); [tokio `Child`](https://docs.rs/tokio/latest/tokio/process/struct.Child.html)). It kills only the direct child (the shell), not its group, and does nothing if the app is killed.
- [Inference] ADR-0027's "closing its last tab or quitting the app stops the command and every process it started" is doable for a clean quit on all three systems and for a crash on Windows only.

## 4. Windows details

- **Quoting.** `cmd.exe` parses `/c` text with its own rules and `^` escaping ([Microsoft Learn, `cmd`](https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/cmd)). Rust's `Command` quotes arguments for the C runtime, not for `cmd`, and gives `CommandExt::raw_arg` for the cases where that is wrong ([std `os::windows::process::CommandExt::raw_arg`](https://doc.rust-lang.org/std/os/windows/process/trait.CommandExt.html#tymethod.raw_arg)). PowerShell's `-Command` has a third set of rules ([about_Pwsh](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_pwsh)).
- **Encoding.** Windows PowerShell 5.1 writes `>`, `Out-File` and `Tee-Object` as UTF-16 LE ("Unicode"); PowerShell 7 writes UTF-8 without BOM ([about_Character_Encoding](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_character_encoding)). A native program's bytes on a pipe are in whatever code page it uses (often the OEM code page, not UTF-8), set by `chcp`/`SetConsoleOutputCP` ([Microsoft Learn, Code Pages](https://learn.microsoft.com/en-us/windows/console/console-code-pages)).
- [Inference] Reading pipes directly avoids the PowerShell file-writing UTF-16 problem that ADR-0032 has to report, but brings the code-page problem instead: the bytes from a native program may not be UTF-8 either.

## 5. Security

- **Agents.** ADR-0023 put an MCP server in the app; ADR-0025 lets an agent do what the user can, at three levels of permission. Under ADR-0027 an agent with "Allow control" could Run and Restart a Local Command the user added but never add one with text of its own. ADR-0032 notes that a command an agent can start on this computer is "the widest hole in ADR-0025" and removed it.
- [Inference] Even "only Run what the user added" is risky: the agent decides *when* a build, migration or `docker compose up` runs. A Local Command that the MCP server cannot see or start at all removes that, at the cost of an exception in ADR-0025's "may do what the user can".
- **macOS sandbox.** A process started by a sandboxed app inherits its sandbox ([Apple, Enabling App Sandbox Inheritance](https://developer.apple.com/documentation/xcode/enabling-app-sandbox-inheritance); [App Sandbox](https://developer.apple.com/documentation/security/app-sandbox)). A Mac App Store build is sandboxed, so `flutter`, `cargo` or `npm` would run without access to the user's projects and toolchains; running the user's tools this way does not fit the App Store. Outside the App Store, the hardened runtime required for notarization does not stop spawning processes ([Apple, Hardened Runtime](https://developer.apple.com/documentation/security/hardened-runtime)). [Inference] The app already spawns processes (browser launch, `zstd` in `crates/log_core/src/remote/estimate.rs`), so it is not sandboxed today; a Local Command does not change that, but it closes the App Store door further.

## 6. Comparison with ADR-0032

| | Tee to a file, app follows it (ADR-0032, today) | App runs the command through the user's shell (pipes) | App runs it in a pty | Wrapper CLI `logviewer run -- cmd` in the user's terminal |
|---|---|---|---|---|
| Start | User types in their terminal | One click / Run in the app | One click | User types in their terminal |
| `PATH` and project environment | The user's own, always right | Login shell; may differ (§1) | Same as pipes | The user's own |
| `flutter run` keys | Kept | Lost | Kept, typed in the app | Kept (terminal passed through) |
| Output held back | Yes on a pipe (Python `-u`) | Yes | No | No, if the wrapper uses a pty |
| stdout/stderr apart (Stream column) | No (`2>&1`) | Yes | No | Yes with pipes; no with a pty |
| Timestamps | Arrival Time, ~250 ms (file is polled) | Read time, exact | Read time | Written by the wrapper per line, exact |
| Program outlives the app | Yes | No (stopped with the app) | No | Yes |
| Stopping its children | User's terminal does it | Process group / Job Object, crash leaks on macOS | Same | User's terminal does it |
| Windows | UTF-16 from PS 5.1 reported | Quoting per shell, code pages | ConPTY | Wrapper writes UTF-8 itself |
| Agent can start it | No | Unless excluded | Unless excluded | No |
| Cost in the app | Done | Medium (per-OS spawn, stop, env) | High (pty, VT, ConPTY) | Small binary; app side unchanged |
| Reverses ADR-0032 | No | Yes, new ADR | Yes, new ADR | No; amends its "sample command" |

## 7. Recommendation

1. **Keep ADR-0032 as it stands.** Its four reasons are confirmed by the sources above: per-OS shell and stop code (§1, §3, §4), stdin for `flutter run` (§2.3), the agent hole (§5), and the program living on its own (§3).
2. **If one click to start is wanted, try a wrapper CLI first.** `logviewer run [--file app.log] -- flutter run` would: run the command in a pty attached to the user's terminal (so keys, colours and line-buffering work), write each line to a file with the stream and the time it was read, in UTF-8, and let the app follow that file as a Local Live File. The app still runs nothing, the agent still has nothing to start, and Arrival Time becomes exact time from the wrapper. [Inference] It fits the existing model; the open points are the file format (a prefix the Log Format can read, or JSON lines) and shipping a second binary.
3. **Only if the app itself must start programs, write a new ADR** that supersedes ADR-0032 for this case and states at least: user-started only (never on open, as ADR-0027); not visible to the MCP server; login shell environment resolved per project with a timeout and an error, as VS Code and Zed do; process group on Unix and Job Object with kill-on-close on Windows, with a note that a crash on macOS can leave children running; pipes first (Stream column, no keys), with a pty as a later step; and `CONTEXT.md` gets Local Command back with its own rules apart from Remote Command.
4. **Small wins either way:** set `PYTHONUNBUFFERED=1` and `FORCE_COLOR=0` in the sample command text, and point Flutter users at `flutter run` in their own terminal (or `--machine` if a Flutter-specific integration is ever wanted).

## Sources

All read on 2026-12-16. Some were read through search summaries of the official page rather than the full page; none is used beyond what the official page states.

**Repo**
- `docs/adr/0032-the-app-runs-no-command-on-this-computer-program-output-is-followed-through-a-file.md`, `0027-a-local-command-never-starts-by-itself.md`, `0025-…`, `0023-…`
- `CONTEXT.md` (This Computer, Local Live File, Arrival Time, Remote Command, Terminal, Terminal Command)
- `docs/research/devices-sources-commands-concept-model.md` §10.5, §11
- `crates/log_nsh/src/device/browser_launch.rs` (`spawn_detached`, `windows_flags`)
- `crates/log_core/src/remote/session.rs` (`ExecStream`, `ExecEvent`, `TERMINATE_GRACE`), `crates/log_core/src/live/command.rs` (`RemoteCommandSource`), `crates/log_core/src/live/local.rs` (`LOCAL_POLL_INTERVAL`), `crates/log_core/src/remote/estimate.rs`

**Shells and environment**
- zsh Startup/Shutdown Files: https://zsh.sourceforge.io/Doc/Release/Files.html
- Bash Startup Files: https://www.gnu.org/software/bash/manual/html_node/Bash-Startup-Files.html
- `launchctl(1)`: https://keith.github.io/xcode-man-pages/launchctl.1.html
- VS Code `shellEnv.ts`: https://github.com/microsoft/vscode/blob/main/src/vs/platform/shell/node/shellEnv.ts
- VS Code FAQ: https://code.visualstudio.com/docs/supporting/faq#_resolving-shell-environment-fails
- Zed Environment Variables: https://zed.dev/docs/environment

**Buffering, terminals, ptys**
- `setvbuf(3)`: https://man7.org/linux/man-pages/man3/setvbuf.3.html
- glibc Buffering Concepts: https://www.gnu.org/software/libc/manual/html_node/Buffering-Concepts.html
- Python `-u`: https://docs.python.org/3/using/cmdline.html#cmdoption-u ; `sys.stdout`: https://docs.python.org/3/library/sys.html#sys.stdout
- Node.js process I/O: https://nodejs.org/api/process.html#a-note-on-process-io
- `isatty(3)`: https://man7.org/linux/man-pages/man3/isatty.3.html
- Flutter hot reload: https://docs.flutter.dev/tools/hot-reload
- Flutter daemon / `--machine`: https://github.com/flutter/flutter/blob/master/packages/flutter_tools/doc/daemon.md
- std `Command`: https://doc.rust-lang.org/std/process/struct.Command.html
- tokio `process`: https://docs.rs/tokio/latest/tokio/process/index.html
- `portable-pty`: https://docs.rs/portable-pty/latest/portable_pty/
- ConPTY: https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session

**Process lifecycle**
- std `CommandExt::process_group`: https://doc.rust-lang.org/std/os/unix/process/trait.CommandExt.html#tymethod.process_group
- `killpg(3)`: https://man7.org/linux/man-pages/man3/killpg.3.html ; `setsid(2)`: https://man7.org/linux/man-pages/man2/setsid.2.html ; `prctl(2)`: https://man7.org/linux/man-pages/man2/prctl.2.html
- Job Objects: https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects
- `JOBOBJECT_BASIC_LIMIT_INFORMATION`: https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-jobobject_basic_limit_information
- tokio `kill_on_drop`: https://docs.rs/tokio/latest/tokio/process/struct.Command.html#method.kill_on_drop ; `Child`: https://docs.rs/tokio/latest/tokio/process/struct.Child.html

**Windows**
- `cmd`: https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/cmd
- std `raw_arg`: https://doc.rust-lang.org/std/os/windows/process/trait.CommandExt.html#tymethod.raw_arg
- about_Pwsh: https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_pwsh
- about_Character_Encoding: https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_character_encoding
- Console code pages: https://learn.microsoft.com/en-us/windows/console/console-code-pages

**macOS security**
- Enabling App Sandbox Inheritance: https://developer.apple.com/documentation/xcode/enabling-app-sandbox-inheritance
- App Sandbox: https://developer.apple.com/documentation/security/app-sandbox
- Hardened Runtime: https://developer.apple.com/documentation/security/hardened-runtime
