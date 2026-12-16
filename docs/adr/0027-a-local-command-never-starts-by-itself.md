# 0027. A Local Command Never Starts By Itself

> **Status: no longer applies (2026-12-15).** Superseded by [ADR-0032](0032-the-app-runs-no-command-on-this-computer-program-output-is-followed-through-a-file.md) for this computer: the app runs no command there, so there is no Local Command. The text below is kept as the record of the earlier decision.

## Context

A Local Command runs a command on this computer (`npm run dev`, `cargo run`, `docker compose up`) and reads its stdout and stderr in a Live Log Space, as a Remote Command does on an SSH Device. In everything else it follows the same rules as a Remote Command: Runs, a Generation for each Run, Restart, Restart on exit, the Stream column, no terminal, nothing typed into it, and it keeps reading while a tab of it is open. There is one exception. When the app opens again, a Remote Command whose tab was open runs again by itself. A Local Command does not.

## Decision

Opening the app never starts a Local Command. Its tab says the command is stopped and shows no lines, because the Remote Cache is emptied when the app quits. A Live Log Space with a Local Command is never Warm or Dormant (ADR-0026), so choosing its tab never has to start it either. It runs again only when the user presses Run. Closing its last tab or quitting the app stops the command and every process it started (a process group on macOS, a Job Object on Windows), so nothing it spawned is left running.

The difference comes from what the two kinds of command usually do. A Remote Command is nearly always a reader (`tail -f`, `journalctl -f`, `kubectl logs -f`), so running it again changes nothing. A Local Command is usually the program itself. Running it again takes ports, builds, writes files, and can fail against a copy the user already started by hand.

## Considered Options

- **Run again on open, like a Remote Command**: rejected. Starting a program on the user's computer without being asked is a surprise, and it may clash with a copy the user is already running.
- **A per-command "run on open" switch**: left out for now. It can be added later without changing this default.

## Consequences

- An agent follows ADR-0025's "no shell text of the agent's own". With read permission it reads a Local Command's lines. With "Allow control" it may Run, Restart and Stop a Local Command the user added. It never adds one with a command it wrote.
- A Browser Console reads and changes nothing, so it reconnects by itself when the app opens, as a Remote File does. Only Local Commands wait for Run.
