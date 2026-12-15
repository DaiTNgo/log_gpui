# 11: Smoke checks on a real sshd still open

**Status:** ready-for-agent (automated part); GUI part ready-for-human

**Blocked by:** 01

## What is open

All Devices tests run on FakeRemote. These checks against a real SSH server were never ticked:

- `openspec/changes/remote-clear-and-load-more` 7.4: Clear, Load more three times, Back to Live Window on a two-file Remote space; the reading place does not jump.
- `openspec/changes/remote-command-source` 8.1: a Remote Command (`journalctl -f` or a `date` loop) merged with a Remote File, Pause, Restart, pulled network.
- `openspec/changes/remote-local-cache` 9.4: `perf_probe` / `mem_probe` with a 1,000,000-line Remote File: RSS, tab reopen time, reindex on insert/cut.

Those tasks were written against log_gpui; redo them in log_nsh. Setup: `SSH_TEST_DIR=<dir> SSH_TEST_PORT=2233 scripts/ssh-test-env.sh start` (own dir and port, other sessions share the default one). GUI part by hand: a person runs the app.

## Comments

2026-12-15, decided by the user: Claude runs the automated parts on its own sshd (`SSH_TEST_DIR`, its own port) and the measurements; the user does the GUI part by hand from a checklist Claude writes.
